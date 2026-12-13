//! Gate daemon process lifecycle helpers: bounded in-place log trimming, handoff-safe
//! loopback TCP binding, and graceful Unix termination (`SIGTERM`/`SIGINT` -> exit 0).

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
#[cfg(unix)]
use std::sync::atomic::{AtomicI32, Ordering};
#[cfg(unix)]
use std::sync::Arc;
use std::time::Duration;

pub const GATE_LOG_MAX_BYTES: u64 = 256 * 1024;
pub const GATE_LOG_KEEP_BYTES: usize = 64 * 1024;

/// Truncate `gate.log` in place when it exceeds `max_bytes`, keeping the trailing `keep_bytes`
/// aligned to a newline while preserving the inode so launchd's `O_APPEND` fd remains valid.
pub fn trim_gate_log_in_place(log_path: &Path, max_bytes: u64, keep_bytes: usize) {
    let Ok(meta) = fs::metadata(log_path) else { return; };
    if !meta.is_file() || meta.len() <= max_bytes {
        return;
    }
    let Ok(mut file) = fs::OpenOptions::new().read(true).write(true).open(log_path) else {
        return;
    };
    let take = (keep_bytes as u64).min(meta.len()) as usize;
    let mut tail = Vec::with_capacity(take);
    if file.seek(SeekFrom::End(-(take as i64))).is_err() || file.read_to_end(&mut tail).is_err() {
        return;
    }
    let kept = match tail.iter().position(|&b| b == b'\n') {
        Some(pos) if pos + 1 < tail.len() => &tail[pos + 1..],
        _ => &[],
    };
    if file.seek(SeekFrom::Start(0)).is_ok() && file.set_len(0).is_ok() {
        let _ = file.write_all(kept);
        let _ = file.flush();
    }
}

/// Bind `127.0.0.1:<port>` with brief `AddrInUse` retries to absorb clean daemon restarts.
pub async fn bind_gate_tcp_with_retry(port: u16) -> Result<tokio::net::TcpListener, String> {
    let bind_addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    for attempt in 0..10 {
        match tokio::net::TcpListener::bind(bind_addr).await {
            Ok(listener) => return Ok(listener),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && attempt < 9 => {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(e) => return Err(format!("无法绑定本地保护端口 127.0.0.1:{}: {}", port, e)),
        }
    }
    Err(format!("无法绑定本地保护端口 127.0.0.1:{}", port))
}

#[cfg(unix)]
extern "C" {
    fn pipe(fds: *mut i32) -> i32;
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn signal(sig: i32, handler: usize) -> usize;
    fn write(fd: i32, buf: *const core::ffi::c_void, count: usize) -> isize;
    fn close(fd: i32) -> i32;
}

#[cfg(unix)]
static SIGNAL_PIPE_WR: AtomicI32 = AtomicI32::new(-1);

#[cfg(unix)]
extern "C" fn on_term_signal(_sig: i32) {
    let fd = SIGNAL_PIPE_WR.load(Ordering::Relaxed);
    if fd >= 0 {
        let b = 1u8;
        // Safety: POSIX `write(2)` on a non-blocking pipe fd is async-signal-safe.
        unsafe {
            let _ = write(fd, (&b as *const u8).cast(), 1);
        }
    }
}

#[cfg(unix)]
pub struct TermSignalGuard {
    task: tokio::task::JoinHandle<()>,
}

#[cfg(unix)]
impl Drop for TermSignalGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = signal(15, 0);
            let _ = signal(2, 0);
        }
        let wr = SIGNAL_PIPE_WR.swap(-1, Ordering::AcqRel);
        self.task.abort();
        if wr >= 0 {
            unsafe {
                let _ = close(wr);
            }
        }
    }
}

/// Bridge POSIX `SIGTERM`/`SIGINT` into `GateRuntime::trigger_shutdown` via a non-blocking
/// self-pipe + `AsyncFd` (0 idle wakeups; daemon exits 0 cleanly instead of launchd `-15`).
#[cfg(unix)]
pub fn install_term_signal_bridge(rt: Arc<crate::proxy_gate::GateRuntime>) -> Option<TermSignalGuard> {
    use std::os::fd::{FromRawFd, OwnedFd};
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    const O_NONBLOCK: i32 = 0x0004;
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    const O_NONBLOCK: i32 = 0x0800;

    let mut fds = [-1i32; 2];
    if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
        return None;
    }
    for fd in fds {
        unsafe {
            let flags = fcntl(fd, 3);
            if flags >= 0 {
                let _ = fcntl(fd, 4, flags | O_NONBLOCK);
            }
            let _ = fcntl(fd, 2, 1);
        }
    }
    // Safety: `fds[0]` is a fresh, non-blocking descriptor owned solely by `read_fd` for `AsyncFd`'s lifetime.
    let read_fd = unsafe { OwnedFd::from_raw_fd(fds[0]) };
    let Ok(async_rd) = (unsafe { tokio::io::unix::AsyncFd::register(read_fd) }) else {
        unsafe {
            let _ = close(fds[1]);
        }
        return None;
    };
    let prev = SIGNAL_PIPE_WR.swap(fds[1], Ordering::AcqRel);
    if prev >= 0 {
        unsafe {
            let _ = close(prev);
        }
    }
    let handler = on_term_signal as *const () as usize;
    unsafe {
        let _ = signal(15, handler);
        let _ = signal(2, handler);
    }
    let task = tokio::spawn(async move {
        if async_rd.readable().await.is_ok() {
            rt.trigger_shutdown();
        }
    });
    Some(TermSignalGuard { task })
}
