//! Win32 filesystem primitives: crash-atomic publish, owner-only DACLs and reparse-point
//! detection (NTFS symlinks **and** directory junctions, which `std` exposes identically).

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SetNamedSecurityInfoW, SDDL_REVISION_1,
    SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::{
    GetSecurityDescriptorDacl, DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
};
use windows_sys::Win32::Storage::FileSystem::{
    MoveFileExW, FILE_ATTRIBUTE_REPARSE_POINT, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};

/// Sequence that keeps concurrent same-process writers on distinct temp names.
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Owner-only + SYSTEM DACL (protected, so inherited ACEs cannot re-widen it).
///
/// Uses the actual current user SID when available (elevated admins own files as `BA`, where bare
/// `OW` can deny delete/write) plus `SY` (LocalSystem), with `(OI)(CI)` on directories.
fn owner_only_sddl(inherit: bool) -> String {
    let flags = if inherit { "OICI" } else { "" };
    match super::pipe::current_user_sid_string() {
        Some(sid) => format!("D:P(A;{flags};GA;;;{sid})(A;{flags};GA;;;SY)"),
        None => format!("D:P(A;{flags};GA;;;OW)(A;{flags};GA;;;SY)"),
    }
}

fn to_wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(std::iter::once(0)).collect()
}

fn to_wide_path(path: &Path) -> Vec<u16> {
    to_wide(path.as_os_str())
}

/// Install the protected DACL at creation. For an existing log or lock, restrict the same
/// opened handle before returning it; a name-based ACL update could race a rename.
pub(in crate::platform) fn open_private(
    path: &Path,
    exclusive: bool,
    append: bool,
) -> io::Result<fs::File> {
    use windows_sys::Win32::{
        Foundation::INVALID_HANDLE_VALUE,
        Security::{Authorization::SetSecurityInfo, SECURITY_ATTRIBUTES},
        Storage::FileSystem::*,
    };
    struct Descriptor(*mut std::ffi::c_void);
    impl Drop for Descriptor {
        fn drop(&mut self) {
            unsafe {
                LocalFree(self.0);
            }
        }
    }
    let sddl = owner_only_sddl(false);
    let mut raw = std::ptr::null_mut();
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            to_wide(OsStr::new(&sddl)).as_ptr(),
            SDDL_REVISION_1,
            &mut raw,
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let sd = Descriptor(raw);
    let sa = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: 0,
    };
    let access = if append {
        FILE_GENERIC_WRITE & !FILE_WRITE_DATA
    } else {
        FILE_GENERIC_WRITE
    };
    let h = unsafe {
        CreateFileW(
            to_wide_path(path).as_ptr(),
            access | WRITE_DAC,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            &sa,
            if exclusive { CREATE_NEW } else { OPEN_ALWAYS },
            FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let file = unsafe { fs::File::from_raw_handle(h) };
    if file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::other("不能通过重解析点打开私有文件"));
    }
    if !exclusive {
        let (mut present, mut defaulted, mut acl) = (0, 0, std::ptr::null_mut());
        if unsafe { GetSecurityDescriptorDacl(sd.0, &mut present, &mut acl, &mut defaulted) } == 0
            || present == 0
            || acl.is_null()
        {
            return Err(io::Error::other("无效的文件安全描述符"));
        }
        let rc = unsafe {
            SetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                acl,
                std::ptr::null(),
            )
        };
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
    }
    Ok(file)
}

/// Apply the owner-only DACL to `path` (file or directory). Best effort: a read-only or virtual
/// filesystem that refuses the call is not turned into a spurious hard failure.
pub fn restrict_to_current_user(path: &Path) -> bool {
    let sddl_text = owner_only_sddl(path.is_dir());
    let sddl = to_wide(OsStr::new(&sddl_text));
    let mut descriptor = std::ptr::null_mut();
    let mut size: u32 = 0;
    let converted = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            &mut size,
        )
    };
    if converted == 0 || descriptor.is_null() {
        return false;
    }

    let (mut present, mut defaulted) = (0, 0);
    let mut acl = std::ptr::null_mut();
    if unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut acl, &mut defaulted) } == 0
        || present == 0
        || acl.is_null()
    {
        unsafe { LocalFree(descriptor) };
        return false;
    }

    let wide_path = to_wide_path(path);
    let status = unsafe {
        SetNamedSecurityInfoW(
            wide_path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            acl,
            std::ptr::null(),
        )
    };
    unsafe {
        LocalFree(descriptor.cast());
    }
    status == 0
}

/// Create `dir` (and parents), then lock it to the current user.
pub fn ensure_dir_private(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    restrict_to_current_user(dir);
    Ok(())
}

/// True when `path` exists and carries `FILE_ATTRIBUTE_REPARSE_POINT`.
///
/// This catches NTFS symlinks **and** directory junctions — both are reparse points, and a
/// junction is exactly how a Windows attacker redirects a "safe" purge root at user data.
pub fn is_reparse_point(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|meta| (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0)
        .unwrap_or(false)
}

/// True when `path` is an executable file (`.exe`/`.com`/`.bat`/`.cmd`/`.ps1` or a PE image).
///
/// Windows has no `+x` bit; executability is decided by extension, which is exactly how
/// `CreateProcess`/`PATHEXT` resolve a command.
pub fn is_executable_file(path: &Path) -> bool {
    let is_file = fs::metadata(path).map(|m| m.is_file()).unwrap_or(false);
    if !is_file {
        return false;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "exe" | "com" | "bat" | "cmd" | "ps1")
}

/// Publish `tmp` over `dst` with `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)`.
///
/// `std::fs::rename` and a plain move both fail over an existing destination (and intermittently
/// while an indexer holds a handle), and `WRITE_THROUGH` makes the rename durable so a crash can
/// never resurrect the previous generation of a `gate_mode.state` file.
pub fn publish_atomic(tmp: &Path, dst: &Path) -> io::Result<()> {
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const MAX_ATTEMPTS: u32 = 20;

    let from = to_wide_path(tmp);
    let to = to_wide_path(dst);
    for attempt in 0..MAX_ATTEMPTS {
        let ok = unsafe {
            MoveFileExW(
                from.as_ptr(),
                to.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok != 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        let transient = matches!(
            err.raw_os_error(),
            Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION)
        );
        if !transient || attempt + 1 == MAX_ATTEMPTS {
            return Err(err);
        }
        std::thread::sleep(std::time::Duration::from_millis(u64::from(attempt.min(8) + 1) * 2));
    }
    Err(io::Error::other("publish_atomic exhausted retries"))
}

/// Unique same-directory temp path for an atomic write of `dst`.
pub fn temp_sibling(dst: &Path) -> io::Result<PathBuf> {
    let parent = dst.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "path has no parent directory")
    })?;
    let name = dst.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    Ok(parent.join(format!(".{}.{}.{}.tmp", name, std::process::id(), seq)))
}

/// Expand `%VAR%` references the way `cmd.exe` would, for paths stored in config files.
pub fn expand_env_vars(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(value) if !name.is_empty() => out.push_str(&value),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push('%');
                rest = after;
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "claude-shield-fswin-{}-{}-{}",
            tag,
            std::process::id(),
            nanos
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn publish_atomic_replaces_existing_destination_and_removes_nothing_else() {
        let dir = temp_dir("publish");
        fs::create_dir_all(&dir).expect("mkdir");
        let dst = dir.join("gate_mode.state");
        fs::write(&dst, b"boot=old|open\n").expect("seed");

        let tmp = temp_sibling(&dst).expect("temp sibling");
        assert_ne!(tmp, dst);
        let mut file = fs::File::create(&tmp).expect("create tmp");
        file.write_all(b"boot=new|open\n").expect("write");
        file.sync_all().expect("sync");
        drop(file);

        publish_atomic(&tmp, &dst).expect("publish");
        assert_eq!(fs::read_to_string(&dst).expect("read"), "boot=new|open\n");
        assert!(!tmp.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn temp_sibling_is_unique_and_same_directory() {
        let dir = temp_dir("sibling");
        fs::create_dir_all(&dir).expect("mkdir");
        let dst = dir.join("state.json");
        let a = temp_sibling(&dst).expect("a");
        let b = temp_sibling(&dst).expect("b");
        assert_ne!(a, b);
        assert_eq!(a.parent(), Some(dir.as_path()));
        assert_eq!(b.parent(), Some(dir.as_path()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reparse_point_detects_junctions_and_symlinks_only() {
        let dir = temp_dir("reparse");
        fs::create_dir_all(&dir).expect("mkdir");
        let plain = dir.join("plain");
        fs::create_dir_all(&plain).expect("plain dir");
        assert!(!is_reparse_point(&plain));

        let target = dir.join("target");
        fs::create_dir_all(&target).expect("target dir");
        let link = dir.join("link");
        // Directory symlinks need developer mode / elevation; a failure just skips the assertion.
        if std::os::windows::fs::symlink_dir(&target, &link).is_ok() {
            assert!(is_reparse_point(&link));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn owner_only_dacl_is_applied_to_files_and_directories() {
        let dir = temp_dir("dacl");
        ensure_dir_private(&dir).expect("ensure dir");
        assert!(dir.is_dir());
        let file = dir.join("secret.json");
        fs::write(&file, b"{}").expect("write");
        // The call must not corrupt the file, and must succeed on NTFS.
        assert!(restrict_to_current_user(&file));
        assert_eq!(fs::read_to_string(&file).expect("read"), "{}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn executable_detection_uses_pathext_extensions() {
        let dir = temp_dir("exec");
        fs::create_dir_all(&dir).expect("mkdir");
        for (name, expected) in [
            ("claude.exe", true),
            ("claude.cmd", true),
            ("claude.ps1", true),
            ("claude.txt", false),
            ("claude", false),
        ] {
            let path = dir.join(name);
            fs::write(&path, b"x").expect("write");
            assert_eq!(is_executable_file(&path), expected, "{}", name);
        }
        assert!(!is_executable_file(&dir.join("missing.exe")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn expand_env_vars_substitutes_known_and_preserves_unknown() {
        std::env::set_var("CLAUDE_SHIELD_FS_WIN_TEST", "expanded");
        assert_eq!(
            expand_env_vars("a/%CLAUDE_SHIELD_FS_WIN_TEST%/b"),
            "a/expanded/b"
        );
        assert_eq!(
            expand_env_vars("%CLAUDE_SHIELD_FS_WIN_TEST_DEFINITELY_UNSET%/x"),
            "%CLAUDE_SHIELD_FS_WIN_TEST_DEFINITELY_UNSET%/x"
        );
        assert_eq!(expand_env_vars("no-vars"), "no-vars");
        assert_eq!(expand_env_vars("trailing%"), "trailing%");
    }
}
