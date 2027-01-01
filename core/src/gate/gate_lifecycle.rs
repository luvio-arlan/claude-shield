//! Gate daemon process lifecycle helpers: bounded in-place log trimming, handoff-safe
//! loopback TCP binding, and graceful Unix termination (`SIGTERM`/`SIGINT` -> exit 0).

use crate::config::ShieldConfig;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
#[cfg(unix)]
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::time::Duration;
#[cfg(unix)]
use tokio::net::UnixListener as ControlListener;
#[cfg(windows)]
use crate::platform::windows::ipc_win::ControlListener;

pub const GATE_LOG_MAX_BYTES: u64 = 256 * 1024;
pub const GATE_LOG_KEEP_BYTES: usize = 64 * 1024;
pub const DEFAULT_GATE_PORT: u16 = 17897;
const GATE_PORT_FALLBACK_END: u16 = 17927;

/// Truncate `gate.log` in place when it exceeds `max_bytes`, keeping the trailing `keep_bytes`
/// aligned to a newline while preserving the inode so launchd's `O_APPEND` fd remains valid.
pub fn trim_gate_log_in_place(log_path: &Path, max_bytes: u64, keep_bytes: usize) {
    let mut options = fs::OpenOptions::new();
    options.read(true).write(true);
    #[cfg(unix)]
    let opened = crate::platform::open_private_regular(log_path, &mut options);
    #[cfg(not(unix))]
    let opened = options.open(log_path);
    let Ok(mut file) = opened else { return };
    let Ok(meta) = file.metadata() else { return };
    if !meta.is_file() || meta.len() <= max_bytes || meta.len() <= keep_bytes as u64 {
        return;
    }
    // Include the preceding byte so a complete first line is not mistaken for a fragment.
    let start = meta.len() - keep_bytes as u64 - 1;
    let mut tail = vec![0; keep_bytes + 1];
    if file.seek(SeekFrom::Start(start)).is_err() || file.read_exact(&mut tail).is_err()
        || !file.metadata().is_ok_and(|current| current.len() == meta.len()) {
        return;
    }
    let kept = tail.splitn(2, |&b| b == b'\n').nth(1).unwrap_or_default();
    if file.rewind().is_ok() && file.write_all(kept).is_ok() {
        let _ = file.set_len(kept.len() as u64);
    }
}

/// Returns `true` when any local listener (including `0.0.0.0` / `[::]` wildcard binds) accepts on `127.0.0.1:<port>`.
pub fn is_loopback_port_listening(port: u16) -> bool {
    if port < 1024 {
        return true;
    }
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(25)).is_ok()
}

/// Returns `true` when `127.0.0.1:<port>` is free (no loopback/wildcard listener and OS allows binding).
pub fn is_loopback_port_available(port: u16) -> bool {
    if port < 1024 || is_loopback_port_listening(port) {
        return false;
    }
    std::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))).is_ok()
}

pub(crate) fn pick_available_gate_port_with<F: Fn(u16) -> bool>(
    preferred: u16,
    avoid_port: u16,
    is_free: F,
) -> Option<u16> {
    if preferred >= 1024 && preferred != avoid_port && is_free(preferred) {
        return Some(preferred);
    }
    (DEFAULT_GATE_PORT..=GATE_PORT_FALLBACK_END)
        .find(|&port| port != avoid_port && port != preferred && is_free(port))
}

/// Pick a conflict-free loopback port for the 0ms gate: keep `preferred` when valid and free,
/// otherwise scan `17897..=17927`, then fall back to an OS-assigned ephemeral loopback port.
pub fn pick_available_gate_port(preferred: u16, avoid_port: u16) -> u16 {
    if let Some(port) = pick_available_gate_port_with(preferred, avoid_port, is_loopback_port_available) {
        return port;
    }
    if let Ok(listener) = std::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))) {
        if let Ok(addr) = listener.local_addr() {
            let port = addr.port();
            if port >= 1024 && port != avoid_port {
                return port;
            }
        }
    }
    if avoid_port == DEFAULT_GATE_PORT { DEFAULT_GATE_PORT + 1 } else { DEFAULT_GATE_PORT }
}

/// Resolve the gate port during `setup`: preserve our own live gate port if already running,
/// otherwise keep `cfg.gate_port` when free or select the first unoccupied fallback port.
pub fn choose_gate_port_for_setup(cfg: &ShieldConfig, proxy_port: u16) -> u16 {
    let live = crate::gate_ipc::query_gate_status_brief(cfg);
    if live.running && live.gate_port >= 1024 && live.gate_port != proxy_port {
        return live.gate_port;
    }
    pick_available_gate_port(cfg.gate_port, proxy_port)
}

fn sync_profile_settings_for_gate_port(old_port: u16, updated: &ShieldConfig) {
    if !updated.gate_enabled || !updated.is_ip_configured() {
        return;
    }
    let old_needle = format!("127.0.0.1:{}", old_port);
    let setup_done = updated.config_dir.join("setup_complete").is_file();
    let store = crate::profiles::load_profiles(updated);
    for profile in &store.profiles {
        let cli_dir = crate::space_purify_scan::cli_dir_for_profile(updated, profile);
        let settings_path = cli_dir.join("settings.json");
        if !settings_path.is_file() {
            continue;
        }
        let matches_old = fs::read_to_string(&settings_path)
            .map(|raw| raw.contains(&old_needle))
            .unwrap_or(false);
        if !matches_old && !(setup_done && profile.id == store.active_profile_id) {
            continue;
        }
        let _ = crate::profiles::ensure_profile_cli_settings(&cli_dir, updated, profile);
        #[cfg(windows)]
        {
            let applied = updated.config_dir.join("backup").join(format!("settings-{}.applied", profile.id));
            if applied.is_file() {
                if let Ok(bytes) = fs::read(&settings_path) {
                    let _ = crate::fs_atomic::write_atomic(&applied, &bytes, 0o600);
                }
            }
        }
    }
    #[cfg(windows)]
    sync_windows_gate_port_artifacts(updated);
}

#[cfg(windows)]
fn sync_windows_gate_port_artifacts(updated: &ShieldConfig) {
    let wsl_helper = updated.config_dir.join("wsl2-proxy.sh");
    if wsl_helper.is_file() {
        let body = format!(
            "# Source this file inside WSL2. Shield's gate only listens on loopback.\nif [ \"$(wslinfo --networking-mode 2>/dev/null)\" != mirrored ]; then\n  echo '需要 WSL2 镜像网络模式' >&2\n  return 1\nfi\nexport HTTP_PROXY={} HTTPS_PROXY={} ALL_PROXY={} NO_PROXY=localhost,127.0.0.1,::1\n",
            updated.client_proxy_http_url(),
            updated.client_proxy_http_url(),
            updated.client_proxy_socks_url()
        );
        let _ = crate::fs_atomic::write_atomic(&wsl_helper, body.as_bytes(), 0o600);
    }
    if crate::aegis_install::is_real_home(updated)
        && crate::platform::windows::wfp_client::is_pf_kernel_verified()
    {
        let _ = crate::platform::windows::wfp_client::boot_reload_pf_guard(updated);
    }
}

/// Atomically persist a relocated `gate_port` and sync dependent CLI settings / platform helpers.
pub fn persist_relocated_gate_port(cfg: &ShieldConfig, new_port: u16) -> Result<ShieldConfig, String> {
    crate::fs_atomic::ensure_dir_private(&cfg.config_dir)
        .map_err(|e| format!("无法准备配置目录: {}", e))?;
    crate::fs_atomic::write_atomic(
        &cfg.config_dir.join("gate_port"),
        format!("{}\n", new_port).as_bytes(),
        0o600,
    )
    .map_err(|e| format!("无法保存本地保护端口: {}", e))?;
    let mut updated = cfg.clone();
    updated.gate_port = new_port;
    sync_profile_settings_for_gate_port(cfg.gate_port, &updated);
    Ok(updated)
}

fn lock_gate_port_file(cfg: &ShieldConfig) -> Option<fs::File> {
    crate::fs_atomic::ensure_dir_private(&cfg.config_dir).ok()?;
    let lock = crate::platform::open_private_lock(&cfg.config_dir.join(".gate-port.lock")).ok()?;
    lock.lock().ok()?;
    Some(lock)
}

/// Before spawning a stopped gate daemon, absorb transient restarts and relocate `gate_port` if
/// another process (e.g. a proxy client) persistently holds it. Returns `Some(status)` if our
/// daemon came online during the grace window.
pub(crate) fn resolve_gate_port_before_start(
    cfg: &mut ShieldConfig,
) -> Option<crate::gate_ipc::ProxyGateStatus> {
    if is_loopback_port_available(cfg.gate_port) {
        return None;
    }
    for _ in 0..10 {
        let st = crate::gate_ipc::query_gate_status_brief(cfg);
        if st.running {
            return Some(st);
        }
        if is_loopback_port_available(cfg.gate_port) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let _lock = lock_gate_port_file(cfg);
    let st = crate::gate_ipc::query_gate_status_brief(cfg);
    if st.running {
        return Some(st);
    }
    let disk_port = ShieldConfig::from_home(cfg.home_dir.clone()).gate_port;
    if disk_port != cfg.gate_port
        && disk_port >= 1024
        && disk_port != cfg.proxy_port
        && is_loopback_port_available(disk_port)
    {
        cfg.gate_port = disk_port;
        return None;
    }
    if !is_loopback_port_available(cfg.gate_port) {
        let new_port = pick_available_gate_port(cfg.gate_port, cfg.proxy_port);
        if new_port != cfg.gate_port {
            if let Ok(updated) = persist_relocated_gate_port(cfg, new_port) {
                *cfg = updated;
            }
        }
    }
    None
}

fn try_bind_tokio_loopback(port: u16) -> Option<tokio::net::TcpListener> {
    if port != 0 && (port < 1024 || is_loopback_port_listening(port)) {
        return None;
    }
    let std_listener = std::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))).ok()?;
    std_listener.set_nonblocking(true).ok()?;
    tokio::net::TcpListener::from_std(std_listener).ok()
}

/// Bind a free fallback gate port when `cfg.gate_port` is occupied by a foreign process (never
/// relocates when our own gate daemon is already running on the IPC socket).
pub async fn relocate_gate_port_on_conflict(
    cfg: &ShieldConfig,
    bind_err: String,
) -> Result<(tokio::net::TcpListener, ShieldConfig), String> {
    if crate::gate_ipc::query_gate_status_brief(cfg).running {
        return Err(bind_err);
    }
    let _lock = lock_gate_port_file(cfg).ok_or_else(|| bind_err.clone())?;
    if crate::gate_ipc::query_gate_status_brief(cfg).running {
        return Err(bind_err);
    }
    let disk_port = ShieldConfig::from_home(cfg.home_dir.clone()).gate_port;
    if disk_port != cfg.gate_port && disk_port >= 1024 && disk_port != cfg.proxy_port {
        if let Some(listener) = try_bind_tokio_loopback(disk_port) {
            let mut effective = cfg.clone();
            effective.gate_port = disk_port;
            return Ok((listener, effective));
        }
    }
    let bound = (DEFAULT_GATE_PORT..=GATE_PORT_FALLBACK_END)
        .filter(|&p| p != cfg.gate_port && p != cfg.proxy_port)
        .find_map(|p| try_bind_tokio_loopback(p).map(|l| (l, p)))
        .or_else(|| {
            let l = try_bind_tokio_loopback(0)?;
            let p = l.local_addr().ok()?.port();
            (p >= 1024 && p != cfg.proxy_port).then_some((l, p))
        });
    let Some((listener, new_port)) = bound else {
        return Err(bind_err);
    };
    let updated = persist_relocated_gate_port(cfg, new_port).map_err(|_| bind_err)?;
    eprintln!(
        "[{}] ⚠️ 本地保护端口 127.0.0.1:{} 已被其他程序占用，已自动切换至 127.0.0.1:{}",
        crate::local_time::local_timestamp(),
        cfg.gate_port,
        new_port
    );
    Ok((listener, updated))
}

/// Bind `127.0.0.1:<port>` with brief retries to absorb clean daemon restarts and avoid
/// shadowing wildcard (`0.0.0.0` / `[::]`) listeners on macOS.
pub async fn bind_gate_tcp_with_retry(port: u16) -> Result<tokio::net::TcpListener, String> {
    let bind_addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    for attempt in 0..10 {
        let occupied = matches!(
            tokio::time::timeout(Duration::from_millis(25), tokio::net::TcpStream::connect(bind_addr)).await,
            Ok(Ok(_))
        );
        if occupied {
            if attempt < 9 {
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
            return Err(format!("无法绑定本地保护端口 127.0.0.1:{}: 端口已被占用", port));
        }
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

pub async fn run_gate_daemon_with_listeners(
    tcp_listener: tokio::net::TcpListener,
    ipc_listener: ControlListener,
    socket_path: &Path,
    rt: Arc<crate::proxy_gate::GateRuntime>,
) {
    #[cfg(unix)]
    let socket_id = || {
        use std::os::unix::fs::{FileTypeExt, MetadataExt};
        fs::symlink_metadata(socket_path).ok().filter(|m| m.file_type().is_socket()).map(|m| (m.dev(), m.ino()))
    };
    #[cfg(unix)]
    let sock_ino = socket_id();
    let tcp_sem = Arc::new(tokio::sync::Semaphore::new(crate::proxy_gate::MAX_CONCURRENT_TUNNELS));
    let ipc_sem = Arc::new(tokio::sync::Semaphore::new(crate::proxy_gate::MAX_CONCURRENT_IPC));
    let mut shutdown_rx = rt.shutdown_tx.subscribe();
    while !*shutdown_rx.borrow() {
        tokio::select! {
            _ = shutdown_rx.changed() => if *shutdown_rx.borrow() { break; },
            accept_tcp = tcp_listener.accept() => {
                if let Ok((stream, _)) = accept_tcp {
                    if let Ok(permit) = Arc::clone(&tcp_sem).try_acquire_owned() {
                        let rt_clone = Arc::clone(&rt);
                        let cut = rt.subscribe_cut();
                        tokio::spawn(async move { let _permit = permit; crate::proxy_gate::dispatch_client(stream, rt_clone, cut).await; });
                    } else {
                        rt.inc_fail_closed();
                        crate::gate_policy::abort_tcp_stream(stream);
                    }
                } else {
                    crate::gate_policy::accept_error_backoff().await;
                }
            }
            accept_ipc = ipc_listener.accept() => {
                if let Ok((stream, _)) = accept_ipc {
                    if let Ok(permit) = Arc::clone(&ipc_sem).try_acquire_owned() {
                        let rt_clone = Arc::clone(&rt);
                        tokio::spawn(async move { let _permit = permit; crate::proxy_gate::handle_ipc_client(stream, rt_clone).await; });
                    }
                } else {
                    crate::gate_policy::accept_error_backoff().await;
                }
            }
        }
    }
    #[cfg(windows)]
    let _ = socket_path;
    #[cfg(unix)]
    if sock_ino.is_some() && socket_id() == sock_ino {
        let _ = fs::remove_file(socket_path);
    }
}

#[cfg(unix)]
fn try_acquire_daemon_lock(config_dir: &Path) -> Result<crate::platform::OperationLock, String> {
    let file = crate::platform::open_private_lock(&config_dir.join(".gate-daemon.lock"))
        .map_err(|e| format!("无法打开断线保护进程锁: {}", e))?;
    crate::platform::OperationLock::try_acquire(file).map_err(|e| match e {
        fs::TryLockError::WouldBlock => "已有运行中的断线保护守护进程".into(),
        fs::TryLockError::Error(e) => format!("无法锁定断线保护进程: {e}"),
    })
}

#[cfg(unix)]
pub(crate) fn remove_orphaned_socket(cfg: &ShieldConfig) {
    let path = cfg.gate_socket_path();
    if path.exists() {
        if let Ok(_lock) = try_acquire_daemon_lock(&cfg.config_dir) {
            let _ = remove_stale_socket(&path);
        }
    }
}

#[cfg(unix)]
fn remove_stale_socket(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::FileTypeExt;
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_socket() => fs::remove_file(path),
        Ok(_) => Err(std::io::ErrorKind::AlreadyExists.into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

pub async fn run_gate_daemon(cfg: &ShieldConfig) -> Result<(), String> {
    crate::fs_atomic::ensure_dir_private(&cfg.config_dir)
        .map_err(|e| format!("无法确认断线保护目录权限: {e}"))?;
    #[cfg(unix)]
    let _daemon_lock = try_acquire_daemon_lock(&cfg.config_dir)?;
    trim_gate_log_in_place(&cfg.config_dir.join("gate.log"), GATE_LOG_MAX_BYTES, GATE_LOG_KEEP_BYTES);
    let (tcp_listener, cfg) = match bind_gate_tcp_with_retry(cfg.gate_port).await {
        Ok(l) => (l, cfg.clone()),
        Err(e) => relocate_gate_port_on_conflict(cfg, e).await?,
    };
    let sock_path = cfg.gate_socket_path();
    #[cfg(unix)]
    remove_stale_socket(&sock_path).map_err(|e| format!("无法清理旧控制套接字: {e}"))?;
    let ipc_listener = ControlListener::bind(&sock_path)
        .map_err(|e| format!("无法创建控制套接字 {}: {}", sock_path.display(), e))?;
    #[cfg(unix)]
    crate::platform::set_file_private_mode(&sock_path, 0o600);
    let rt = crate::proxy_gate::GateRuntime::new_for_config(&cfg);
    #[cfg(unix)]
    let _sig_guard = install_term_signal_bridge(Arc::clone(&rt));
    let verifier = Arc::new(crate::gate_supervisor::GateVerifierConfig::live(cfg.clone()));
    rt.set_verifier(Arc::clone(&verifier));
    #[cfg(target_os = "macos")]
    if crate::aegis_install::is_real_home(&cfg) {
        tokio::spawn(crate::selection_watch::watch(Arc::clone(&rt), cfg.home_dir.clone()));
    }
    let _supervisor = crate::gate_supervisor::spawn_gate_supervisor(Arc::clone(&rt), verifier, Duration::from_secs(1));
    let flusher = crate::shield_events::spawn_gate_flusher(cfg.clone(), Arc::clone(&rt));
    run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &sock_path, Arc::clone(&rt)).await;
    let _ = tokio::time::timeout(Duration::from_millis(500), flusher).await;
    rt.drain_persist_worker();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn shutdown_preserves_a_replacement_file_at_the_socket_path() {
        let sock = crate::TestTempPath(std::env::temp_dir().join(format!("cs-swapped-{}", std::process::id())));
        let listener = ControlListener::bind(&sock).expect("bind");
        fs::remove_file(&sock).expect("unlink");
        fs::write(&sock, b"replacement").expect("file");
        let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("tcp");
        let rt = crate::proxy_gate::GateRuntime::new(17897, 7897, true);
        rt.trigger_shutdown();
        run_gate_daemon_with_listeners(tcp, listener, &sock, rt).await;
        assert_eq!(fs::read(&sock).expect("preserved"), b"replacement");
    }

    #[cfg(unix)]
    #[test]
    fn uninstall_does_not_unlink_a_socket_still_owned_by_the_daemon() {
        let dir = crate::TestTempPath(std::env::temp_dir().join(format!("cs-sock-{}", std::process::id())));
        let mut cfg = ShieldConfig::from_home(dir.to_path_buf());
        cfg.config_dir = dir.to_path_buf();
        let lock = try_acquire_daemon_lock(&dir).expect("daemon lock");
        let sock = cfg.gate_socket_path();
        drop(std::os::unix::net::UnixListener::bind(&sock).expect("socket"));
        crate::gate_ipc::remove_gate_launch_agent(&cfg);
        assert!(sock.exists());
        drop(lock);
        crate::gate_ipc::remove_gate_launch_agent(&cfg);
        assert!(!sock.exists());
    }

    #[test]
    fn pick_available_gate_port_skips_occupied_and_proxy_ports() {
        assert_eq!(pick_available_gate_port_with(17897, 7897, |p| p != 17897), Some(17898));
        assert_eq!(
            pick_available_gate_port_with(17897, 7897, |p| !matches!(p, 17897 | 17898)),
            Some(17899)
        );
        assert_eq!(
            pick_available_gate_port_with(17897, 17898, |p| p != 17897),
            Some(17899)
        );
        assert_eq!(pick_available_gate_port_with(17905, 7897, |_| true), Some(17905));
        assert_eq!(pick_available_gate_port_with(80, 7897, |_| true), Some(17897));
    }

    #[test]
    fn loopback_port_probe_detects_real_bound_listener() {
        let holder = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral test listener");
        let busy_port = holder.local_addr().expect("read local addr").port();
        assert!(!is_loopback_port_available(busy_port));
        let picked = pick_available_gate_port(busy_port, 7897);
        assert_ne!(picked, busy_port);
        assert_ne!(picked, 7897);
        drop(holder);
    }
}
