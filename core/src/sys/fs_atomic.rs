//! Single-source crash-atomic file persistence (unique PID + sequence temp file, strict POSIX
//! permissions, atomic rename) and global-IP validation shared across core modules.

use std::fs;
#[cfg(unix)]
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static ATOMIC_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Create `dir` (and parents) and lock its leaf permissions to `0o700`.
pub(crate) fn ensure_dir_private(dir: &Path) -> std::io::Result<()> {
    crate::platform::ensure_dir_private(dir)
}

/// Open a regular file once, without following Unix symlinks or waiting on FIFOs.
pub(crate) fn open_regular_file(path: &Path) -> std::io::Result<(fs::File, u64)> {
    #[cfg(unix)]
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    #[cfg(not(unix))]
    let file = {
        if fs::symlink_metadata(path)?.file_type().is_symlink() {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "refusing symlink"));
        }
        fs::File::open(path)?
    };
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a regular file"));
    }
    Ok((file, meta.len()))
}

/// Treat only a missing file as absent when taking an exact UTF-8 snapshot.
pub(crate) fn read_optional_text(path: &Path) -> std::io::Result<Option<String>> {
    match open_regular_file(path) {
        Ok((file, _)) => std::io::read_to_string(file).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub(crate) fn read_bounded_regular_file_io(path: &Path, max_bytes: u64) -> std::io::Result<Vec<u8>> {
    let (file, len) = open_regular_file(path)?;
    if len > max_bytes {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "file exceeds size limit"));
    }
    let mut buf = Vec::with_capacity((len as usize).min(max_bytes as usize));
    file.take(max_bytes.saturating_add(1)).read_to_end(&mut buf)?;
    if buf.len() as u64 > max_bytes {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "file exceeds size limit"));
    }
    Ok(buf)
}

/// Read a regular file (never following symlinks on Unix) up to `max_bytes`.
pub(crate) fn read_bounded_regular_file(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    read_bounded_regular_file_io(path, max_bytes).ok()
}

/// Read a UTF-8 regular file (no symlink follow) up to `max_bytes`.
pub(crate) fn read_bounded_string(path: &Path, max_bytes: u64) -> Option<String> {
    String::from_utf8(read_bounded_regular_file(path, max_bytes)?).ok()
}

/// Fd-relative symlink-safe recursive removal (`openat(O_NOFOLLOW | O_DIRECTORY)` + `fstatat` + `unlinkat`).
#[cfg(unix)]
pub(crate) fn remove_path_fd_safe(path: &Path) -> Result<(u64, u32), String> {
    use std::ffi::CString;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    let parent = path.parent().ok_or_else(|| "目标路径缺少父目录".to_string())?;
    let fname = path.file_name().ok_or_else(|| "目标路径缺少文件名".to_string())?;
    let c_parent = CString::new(parent.as_os_str().as_bytes()).map_err(|_| "父目录路径含非法字节".to_string())?;
    let c_name = CString::new(fname.as_bytes()).map_err(|_| "文件名含非法字节".to_string())?;
    // SAFETY: valid NUL-terminated path passed to open(2); result checked before wrapping in OwnedFd.
    let pfd = unsafe { libc::open(c_parent.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC) };
    if pfd < 0 {
        let e = std::io::Error::last_os_error();
        return if e.kind() == std::io::ErrorKind::NotFound { Ok((0, 0)) } else { Err(format!("打开父目录失败：{e}")) };
    }
    let pfd = unsafe { OwnedFd::from_raw_fd(pfd) };
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstatat(pfd.as_raw_fd(), c_name.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) } != 0 {
        let e = std::io::Error::last_os_error();
        return if e.kind() == std::io::ErrorKind::NotFound { Ok((0, 0)) } else { Err(format!("无法读取元数据：{e}")) };
    }
    if (st.st_mode & libc::S_IFMT) == libc::S_IFDIR {
        return remove_dir_fd_safe(pfd.as_raw_fd(), &c_name);
    }
    let sz = if (st.st_mode & libc::S_IFMT) == libc::S_IFREG { st.st_size.max(0) as u64 } else { 0 };
    if unsafe { libc::unlinkat(pfd.as_raw_fd(), c_name.as_ptr(), 0) } != 0 {
        let e = std::io::Error::last_os_error();
        return if e.kind() == std::io::ErrorKind::NotFound { Ok((0, 0)) } else { Err(format!("删除文件失败：{e}")) };
    }
    Ok((sz, 1))
}

#[cfg(unix)]
fn remove_dir_fd_safe(parent_fd: libc::c_int, name: &std::ffi::CStr) -> Result<(u64, u32), String> {
    use std::ffi::{CStr, CString};
    struct DirGuard(*mut libc::DIR);
    impl Drop for DirGuard {
        fn drop(&mut self) { unsafe { libc::closedir(self.0); } }
    }
    let fd = unsafe {
        libc::openat(parent_fd, name.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
    };
    if fd < 0 {
        let e = std::io::Error::last_os_error();
        return if e.kind() == std::io::ErrorKind::NotFound { Ok((0, 0)) } else { Err(format!("打开目录失败：{e}")) };
    }
    let dirp = unsafe { libc::fdopendir(fd) };
    if dirp.is_null() {
        let e = std::io::Error::last_os_error();
        unsafe { libc::close(fd); }
        return Err(format!("读取目录失败：{e}"));
    }
    let guard = DirGuard(dirp);
    let mut children = Vec::new();
    loop {
        let ent = unsafe { libc::readdir(guard.0) };
        if ent.is_null() { break; }
        let raw = unsafe { CStr::from_ptr((*ent).d_name.as_ptr()) };
        if raw.to_bytes() == b"." || raw.to_bytes() == b".." { continue; }
        children.push(CString::from(raw));
    }
    let dir_fd = unsafe { libc::dirfd(guard.0) };
    let (mut freed, mut count) = (0u64, 0u32);
    for child in children {
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstatat(dir_fd, child.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) } != 0 {
            let e = std::io::Error::last_os_error();
            if e.kind() == std::io::ErrorKind::NotFound { continue; }
            return Err(format!("读取子项元数据失败：{e}"));
        }
        if (st.st_mode & libc::S_IFMT) == libc::S_IFDIR {
            let (sb, sc) = remove_dir_fd_safe(dir_fd, &child)?;
            freed = freed.saturating_add(sb);
            count = count.saturating_add(sc);
        } else {
            let sz = if (st.st_mode & libc::S_IFMT) == libc::S_IFREG { st.st_size.max(0) as u64 } else { 0 };
            if unsafe { libc::unlinkat(dir_fd, child.as_ptr(), 0) } != 0 {
                let e = std::io::Error::last_os_error();
                if e.kind() != std::io::ErrorKind::NotFound { return Err(format!("删除文件失败：{e}")); }
            } else {
                freed = freed.saturating_add(sz);
                count = count.saturating_add(1);
            }
        }
    }
    drop(guard);
    if unsafe { libc::unlinkat(parent_fd, name.as_ptr(), libc::AT_REMOVEDIR) } != 0 {
        let e = std::io::Error::last_os_error();
        if e.kind() != std::io::ErrorKind::NotFound { return Err(format!("删除目录失败：{e}")); }
    }
    Ok((freed, count.saturating_add(1)))
}

/// Write `bytes` atomically to `path` via a unique same-directory `create_new` temp file + rename.
/// Safe across concurrent threads in the same process (PID + atomic sequence) and never leaves a
/// truncated destination file or follows an existing symlink target.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "path has no parent directory")
    })?;
    fs::create_dir_all(parent)?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let (tmp, mut file) = loop {
        let seq = ATOMIC_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = parent.join(format!(".{}.{}.{}.tmp", file_name, std::process::id(), seq));
        #[cfg(unix)]
        let opened = OpenOptions::new().write(true).create_new(true).mode(mode).open(&tmp);
        #[cfg(windows)]
        let opened = crate::platform::create_private_new(&tmp, mode);
        match opened {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };

    let result = (|| {
        file.write_all(bytes)?;
        #[cfg(unix)]
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        file.sync_all()?;
        drop(file);
        #[cfg(unix)]
        {
            fs::rename(&tmp, path)?;
            if let Ok(dir) = fs::File::open(parent) {
                let _ = dir.sync_all();
            }
            Ok(())
        }
        #[cfg(windows)]
        { crate::platform::publish_atomic(&tmp, path) }
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    } else if matches!(
        file_name,
        "expected_ip"
            | "proxy_port"
            | "target_tz"
            | "hide_original"
            | "gate_port"
            | "gate_enabled"
            | "gate_keep_alive"
            | "gate_block_telemetry"
            | "oauth_browser_mode"
            | "profiles.json"
            | "profile-rollback.json"
    ) {
        crate::config::ShieldConfig::invalidate_cache();
    }
    result
}

/// Atomically copy `src` to `dst` without overwriting an existing `dst` (cross-device fallback for
/// `fs::hard_link`). Writes into a unique same-directory temp file, calls `sync_all`, publishes via
/// `fs::hard_link(&tmp, dst)` (returning `AlreadyExists` if `dst` appeared concurrently), and removes `tmp`.
pub(crate) fn copy_file_exclusive(src: &Path, dst: &Path) -> std::io::Result<()> {
    let parent = dst.parent().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "destination has no parent directory")
    })?;
    fs::create_dir_all(parent)?;
    let file_name = dst.file_name().and_then(|n| n.to_str()).unwrap_or("asset");
    let (tmp, mut out) = loop {
        let seq = ATOMIC_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = parent.join(format!(".{}.{}.{}.restore.tmp", file_name, std::process::id(), seq));
        #[cfg(unix)]
        let opened = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp);
        #[cfg(windows)]
        let opened = crate::platform::create_private_new(&tmp, 0o600);
        match opened {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        let mut inp = fs::File::open(src)?;
        std::io::copy(&mut inp, &mut out)?;
        #[cfg(unix)]
        if let Ok(meta) = inp.metadata() {
            let _ = out.set_permissions(meta.permissions());
        }
        out.sync_all()?;
        drop(out);
        fs::hard_link(&tmp, dst)
    })();
    let _ = fs::remove_file(&tmp);
    result
}

/// Stream-compare two files in bounded 16 KiB chunks (no full-file heap allocations).
pub(crate) fn files_identical_streaming(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (fs::metadata(a), fs::metadata(b)) else {
        return false;
    };
    if !ma.is_file() || !mb.is_file() || ma.len() != mb.len() {
        return false;
    }
    let (Ok(mut fa), Ok(mut fb)) = (fs::File::open(a), fs::File::open(b)) else {
        return false;
    };
    let mut ba = [0u8; 16 * 1024];
    let mut bb = [0u8; 16 * 1024];
    loop {
        let Ok(na) = fa.read(&mut ba) else { return false };
        if na == 0 {
            let Ok(nb) = fb.read(&mut bb[..1]) else { return false };
            return nb == 0;
        }
        if fb.read_exact(&mut bb[..na]).is_err() || ba[..na] != bb[..na] {
            return false;
        }
    }
}

/// Returns `true` only for globally routable unicast IPv4 / IPv6 addresses (blocks loopback,
/// RFC1918, link-local, CGNAT, documentation, multicast, unspecified, and IPv4-mapped private IPv6).
pub(crate) fn is_public_global_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_global_v4(v4),
        IpAddr::V6(v6) => is_public_global_v6(v6),
    }
}

fn is_public_global_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    if ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
    {
        return false;
    }
    if a == 0 || (a == 100 && (64..=127).contains(&b)) {
        return false; // 0.0.0.0/8, CGNAT 100.64.0.0/10
    }
    if a == 192 && b == 0 && c == 0 {
        return false; // 192.0.0.0/24 IETF protocol assignments
    }
    if a == 198 && (b == 18 || b == 19) {
        return false; // 198.18.0.0/15 benchmark / Fake-IP
    }
    if a >= 240 {
        return false; // reserved
    }
    true
}

fn is_public_global_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_global_v4(v4);
    }
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
        return false;
    }
    let segs = ip.segments();
    if (segs[0] & 0xfe00) == 0xfc00 {
        return false; // fc00::/7 ULA
    }
    if (segs[0] & 0xffc0) == 0xfe80 {
        return false; // fe80::/10 link-local
    }
    if segs[0] == 0x2001 && segs[1] == 0x0db8 {
        return false; // documentation
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_global_ip_rejects_local_private_cgnat_and_mapped_v6() {
        assert!(is_public_global_ip("1.1.1.1".parse().unwrap()));
        assert!(is_public_global_ip("2606:4700:4700::1111".parse().unwrap()));
        for bad in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.1.1",
            "100.64.0.1",
            "198.18.0.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:127.0.0.1",
            "::ffff:192.168.1.1",
        ] {
            assert!(!is_public_global_ip(bad.parse().unwrap()), "should reject {}", bad);
        }
    }

    #[test]
    fn write_atomic_handles_concurrent_same_pid_writes() {
        let dir = std::env::temp_dir().join(format!("cs-atomic-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let dst = dir.join("state.json");
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let p = dst.clone();
                std::thread::spawn(move || {
                    for j in 0..10 {
                        write_atomic(&p, format!("{}-{}", i, j).as_bytes(), 0o600).expect("write");
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().expect("join");
        }
        assert!(dst.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn files_identical_streaming_checks_size_and_content_without_full_load() {
        let dir = std::env::temp_dir().join(format!("cs-stream-cmp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let a = dir.join("a.bin");
        let b = dir.join("b.bin");
        let c = dir.join("c.bin");
        let payload = vec![0x5Au8; 40_000];
        fs::write(&a, &payload).expect("write a");
        fs::write(&b, &payload).expect("write b");
        let mut diff = payload.clone();
        diff[39_999] = 0x5B;
        fs::write(&c, &diff).expect("write c");
        assert!(files_identical_streaming(&a, &b));
        assert!(!files_identical_streaming(&a, &c));
        assert!(!files_identical_streaming(&a, &dir.join("missing.bin")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_file_exclusive_publishes_and_never_overwrites_existing_dst() {
        let dir = std::env::temp_dir().join(format!("cs-copy-excl-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let src = dir.join("src.md");
        let dst = dir.join("dst.md");
        fs::write(&src, b"restored-content").expect("write src");
        copy_file_exclusive(&src, &dst).expect("first restore");
        assert_eq!(fs::read(&dst).expect("read dst"), b"restored-content");

        fs::write(&dst, b"newer-user-edit").expect("edit dst");
        let err = copy_file_exclusive(&src, &dst).expect_err("must not overwrite");
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&dst).expect("preserve dst"), b"newer-user-edit");
        let _ = fs::remove_dir_all(&dir);
    }
}
