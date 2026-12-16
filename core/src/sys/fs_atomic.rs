//! Single-source crash-atomic file persistence (unique PID + sequence temp file, strict POSIX
//! permissions, atomic rename) and global-IP validation shared across core modules.

use std::fs;
#[cfg(unix)]
use std::fs::OpenOptions;
#[cfg(any(not(unix), test))]
use std::io::Read;
use std::io::Write;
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
        { fs::rename(&tmp, path) }
        #[cfg(windows)]
        { crate::platform::publish_atomic(&tmp, path) }
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    } else {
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
#[cfg(any(not(unix), test))]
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
