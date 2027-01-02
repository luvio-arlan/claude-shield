//! Cross-platform primitives shared by the macOS-native subsystems and the Windows port.
//!
//! macOS keeps its exact historical behaviour (POSIX `0o600` modes, `kern.bootsessionuuid`,
//! `launchctl`, `pfctl`, …). Windows resolves the same *contracts* through Win32 — current-user
//! DACLs instead of modes, `MoveFileExW` instead of `rename(2)`, Named Pipes instead of Unix
//! sockets, WFP instead of pf — so one Rust core serves both platforms with zero fake-green
//! status on either.

#[cfg(unix)]
use std::fs::OpenOptions;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

#[cfg(windows)]
pub mod windows;

#[cfg(unix)]
pub(crate) const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";

#[cfg(unix)]
pub(crate) fn lsregister(action: &str, path: &Path) {
    use std::process::{Command, Stdio};
    if Path::new(LSREGISTER).exists() {
        let _ = Command::new(LSREGISTER)
            .arg(action)
            .arg(path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PfGuardStatus {
    pub anchor_name: String,
    pub anchor_file_exists: bool,
    pub pf_conf_hooked: bool,
    pub launch_daemon_installed: bool,
    pub kernel_verified: bool,
    pub active_rules_count: usize,
    pub active: bool,
    pub loaded_rules: String,
    pub verified_at: Option<String>,
    pub note: String,
}

#[cfg(any(test, windows))]
mod firewall_response;
#[cfg(any(test, windows))]
mod windows_contract;

/// Environment variables that name the account's home directory, most specific first.
#[cfg(unix)]
const HOME_ENV_VARS: &[&str] = &["HOME"];
#[cfg(windows)]
const HOME_ENV_VARS: &[&str] = &["USERPROFILE", "HOME"];

/// Last-resort home when no environment variable is usable.
#[cfg(unix)]
const HOME_FALLBACK: &str = "/Users/Shared";
#[cfg(windows)]
const HOME_FALLBACK: &str = r"C:\Users\Public";

/// The account's real home directory: `$HOME` on Unix, `%USERPROFILE%` on Windows.
///
/// Readings never invent a plausible directory: an unset/empty variable falls through to the
/// platform's shared fallback so hermetic tests can never accidentally target a real account.
pub fn default_home_dir() -> PathBuf {
    HOME_ENV_VARS
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .find(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from(HOME_FALLBACK))
}

/// Windows compares paths case-insensitively; Unix keeps the exact bytes.
#[cfg(windows)]
fn fold_path_text(text: &str) -> String {
    text.to_ascii_lowercase()
}
#[cfg(unix)]
fn fold_path_text(text: &str) -> String {
    text.to_string()
}

/// Normalised comparison key: canonicalised when possible, separators unified, case folded on
/// Windows. Both sides of an `is_real_home` comparison go through this so a symlinked `$HOME`
/// (e.g. `/home/u` → `/Users/u`) still matches.
pub fn normalize_path_key(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = resolved.to_string_lossy().replace('\\', "/");
    let trimmed = text.trim_end_matches('/');
    let base = if trimmed.is_empty() { "/" } else { trimmed };
    fold_path_text(base)
}

/// True only when `home_dir` is this account's real home directory.
///
/// Every launchctl task, `/Applications` move, registry write and Dock mutation is gated on this,
/// so unit tests rooted in a temp directory stay 100% hermetic on both platforms.
pub fn is_real_home_path(home_dir: &Path) -> bool {
    let Some(real) = HOME_ENV_VARS
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .find(|p| p.is_absolute())
    else {
        return false;
    };
    #[cfg(unix)]
    {
        home_dir == real
    }
    #[cfg(windows)]
    {
        home_dir.is_absolute() && normalize_path_key(home_dir) == normalize_path_key(&real)
    }
}

/// Open `path` for appending with owner-only access (`0o600`; current-user DACL on Windows).
pub fn open_private_append(path: &Path) -> io::Result<File> {
    private_open(path, true)
}

pub fn open_private_lock(path: &Path) -> io::Result<File> {
    private_open(path, false)
}

/// Release an operation's lock at scope exit, not on close of the last file
/// description. Concurrent process creation can temporarily duplicate that
/// description, even for descriptors marked close-on-exec.
pub(crate) struct OperationLock(File);

impl OperationLock {
    pub(crate) fn acquire(file: File) -> io::Result<Self> {
        file.lock()?;
        Ok(Self(file))
    }

    pub(crate) fn try_acquire(file: File) -> Result<Self, fs::TryLockError> {
        file.try_lock()?;
        Ok(Self(file))
    }
}

impl Drop for OperationLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn private_open(path: &Path, append: bool) -> io::Result<File> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    #[cfg(windows)]
    {
        windows::fs_win::open_private(path, false, append)
    }
    #[cfg(unix)]
    {
        open_private_regular(path, OpenOptions::new().create(true).write(true).append(append))
    }
}

#[cfg(unix)]
pub(crate) fn open_private_regular(path: &Path, options: &mut OpenOptions) -> io::Result<File> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let file = options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).mode(0o600).open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected a single private file"));
    }
    restrict_owned(&file, &meta, 0o600)?;
    Ok(file)
}

#[cfg(unix)]
fn restrict_owned(file: &File, meta: &fs::Metadata, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    if meta.uid() != unsafe { libc::geteuid() } {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "unexpected owner"));
    }
    if meta.mode() & 0o7777 != mode {
        file.set_permissions(fs::Permissions::from_mode(mode))?;
    }
    Ok(())
}

/// Open `path` for reading + writing, creating it exclusively (`create_new`), owner-only.
pub fn create_private_new(path: &Path, mode: u32) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(mode)
            .open(path)
    }
    #[cfg(windows)]
    {
        let _ = mode;
        windows::fs_win::open_private(path, true, false)
    }
}

/// Apply owner-only permissions: `chmod` on Unix, current-user DACL on Windows.
pub fn set_file_private_mode(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    {
        let _ = mode;
        windows::fs_win::restrict_to_current_user(path);
    }
}

/// Create `dir` (and parents) and lock it to owner-only access.
pub fn ensure_dir_private(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        let file = OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW).open(dir)?;
        restrict_owned(&file, &file.metadata()?, 0o700)?;
    }
    #[cfg(windows)]
    {
        fs::create_dir_all(dir)?;
        windows::fs_win::ensure_dir_private(dir)?;
    }
    Ok(())
}

/// Publish `tmp` over `dst` atomically.
///
/// Unix uses `rename(2)`; Windows uses `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)` because
/// `rename` fails over an existing or briefly locked destination there.
pub fn publish_atomic(tmp: &Path, dst: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        fs::rename(tmp, dst)
    }
    #[cfg(windows)]
    {
        windows::fs_win::publish_atomic(tmp, dst)
    }
}

/// True when `path` is a file the current account may execute.
pub fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .map(|m| m.is_file() && (m.permissions().mode() & 0o111) != 0)
            .unwrap_or(false)
    }
    #[cfg(windows)]
    {
        windows::fs_win::is_executable_file(path)
    }
}

/// Platform-native executable file name (`claude` / `claude.exe`).
pub fn exe_name(stem: &str) -> String {
    #[cfg(windows)]
    {
        format!("{}.exe", stem)
    }
    #[cfg(not(windows))]
    {
        stem.to_string()
    }
}

/// Platform PATH separator (`:` / `;`).
pub fn path_list_separator() -> char {
    #[cfg(windows)]
    {
        ';'
    }
    #[cfg(not(windows))]
    {
        ':'
    }
}

/// Absolute path to this process's own executable, if the OS will tell us.
pub fn current_exe() -> Option<PathBuf> {
    std::env::current_exe().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "claude-shield-platform-{}-{}-{}",
            tag,
            std::process::id(),
            nanos
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn default_home_dir_matches_the_account_not_a_temp_dir() {
        let home = default_home_dir();
        assert!(!home.as_os_str().is_empty());
        assert!(is_real_home_path(&home));
        assert!(!is_real_home_path(Path::new("")));
        assert!(!is_real_home_path(&temp_dir("not-home")));
        // A path that merely shares a prefix must not be mistaken for the real home.
        let nested = home.join("claude-shield-not-the-home");
        assert!(!is_real_home_path(&nested));
    }

    #[test]
    fn normalize_path_key_folds_separators_and_trailing_slashes() {
        let home = temp_dir("normalize");
        fs::create_dir_all(&home).expect("mkdir");
        let plain = normalize_path_key(&home);
        assert!(!plain.contains('\\'));
        assert!(!plain.ends_with('/'));
        let with_slash = normalize_path_key(&PathBuf::from(format!("{}/", home.display())));
        assert_eq!(plain, with_slash);
        let _ = fs::remove_dir_all(&home);
    }

    #[cfg(unix)]
    #[test]
    fn private_paths_reject_directory_aliases_and_multiply_linked_files_before_chmod() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let home = crate::TestTempPath(temp_dir("private-paths"));
        let target = home.join("target");
        fs::create_dir_all(&target).expect("fixture");
        fs::set_permissions(&target, fs::Permissions::from_mode(0o750)).expect("set access");
        let alias = home.join("link");
        symlink(&target, &alias).expect("link");
        assert!(ensure_dir_private(&alias).is_err());
        assert_eq!(fs::metadata(&target).expect("metadata").permissions().mode() & 0o777, 0o750);
        let file = home.join("data");
        fs::write(&file, b"private").expect("data");
        let log = home.join("log");
        fs::hard_link(file, &log).expect("alias");
        assert!(open_private_append(&log).is_err());
        assert!(open_private_lock(&log).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn operation_guard_releases_even_with_another_descriptor_still_open() {
        let home = crate::TestTempPath(temp_dir("op-lock"));
        let path = home.join("route-op.lock");
        let file = open_private_lock(&path).unwrap();
        let duplicate = file.try_clone().unwrap();
        let guard = OperationLock::try_acquire(file).unwrap();
        let next = open_private_lock(&path).unwrap();
        assert!(matches!(next.try_lock(), Err(fs::TryLockError::WouldBlock)));
        drop(guard);
        let _next_guard = OperationLock::try_acquire(next).expect("scope exit must release the lock");
        drop(duplicate);
    }

    #[test]
    fn private_helpers_create_owner_only_files_that_append() {
        use std::io::Write;
        let home = temp_dir("private");
        let path = home.join("nested").join("events.jsonl");

        let mut file = open_private_append(&path).expect("open append");
        file.write_all(b"one\n").expect("write");
        drop(file);

        let mut again = open_private_append(&path).expect("reopen append");
        again.write_all(b"two\n").expect("write");
        drop(again);

        assert_eq!(fs::read_to_string(&path).expect("read"), "one\ntwo\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("meta").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        set_file_private_mode(&path, 0o600);
        assert!(path.exists());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn create_private_new_refuses_an_existing_destination() {
        let home = temp_dir("exclusive");
        fs::create_dir_all(&home).expect("mkdir");
        let path = home.join("marker");
        assert!(create_private_new(&path, 0o600).is_ok());
        let second = create_private_new(&path, 0o600);
        assert_eq!(
            second.map(|_| ()).map_err(|e| e.kind()),
            Err(io::ErrorKind::AlreadyExists)
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn publish_atomic_replaces_an_existing_file_and_leaves_no_temp() {
        let home = temp_dir("publish");
        fs::create_dir_all(&home).expect("mkdir");
        let dst = home.join("state.json");
        fs::write(&dst, b"old").expect("seed");
        let tmp = home.join(".state.tmp");
        fs::write(&tmp, b"new").expect("tmp write");

        publish_atomic(&tmp, &dst).expect("publish");
        assert_eq!(fs::read_to_string(&dst).expect("read"), "new");
        assert!(!tmp.exists());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn ensure_dir_private_and_exe_helpers_agree_with_the_platform() {
        let home = temp_dir("dir");
        let dir = home.join("a").join("b");
        ensure_dir_private(&dir).expect("ensure_dir_private");
        assert!(dir.is_dir());
        assert!(!is_executable(&dir));

        let file = dir.join(exe_name("claude"));
        fs::write(&file, b"#!/bin/sh\n").expect("write");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).expect("chmod");
            assert!(is_executable(&file));
        }
        #[cfg(windows)]
        assert!(is_executable(&file));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn exe_name_and_path_separator_follow_the_target_platform() {
        #[cfg(windows)]
        {
            assert_eq!(exe_name("claude"), "claude.exe");
            assert_eq!(path_list_separator(), ';');
        }
        #[cfg(not(windows))]
        {
            assert_eq!(exe_name("claude"), "claude");
            assert_eq!(path_list_separator(), ':');
        }
    }
}
