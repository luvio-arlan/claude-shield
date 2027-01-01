use crate::config::ShieldConfig;
#[cfg(unix)]
use crate::guard::current_uid;
#[cfg(unix)]
use crate::setup::xml_escape;
use serde::{Deserialize, Serialize};
use std::fs;
#[cfg(unix)]
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::process::{Command, Stdio};
use std::time::Duration;
#[cfg(windows)]
pub use crate::platform::windows::ipc_win::{
    install_gate_launch_agent, is_gate_launch_agent_installed, remove_gate_launch_agent,
    resolve_core_binary_for_daemon,
};
#[cfg(windows)]
pub(crate) use crate::platform::windows::ipc_win::{enable_tcp_keepalive, ipc_roundtrip};

pub const GATE_AGENT_LABEL: &str = "com.local.claude.shield.gate";
pub const GATE_AGENT_PLIST: &str = "com.local.claude.shield.gate.plist";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GateAuditEntry {
    pub timestamp: String,
    pub host: String,
    pub port: u16,
    pub proto: String,
    pub action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyGateStatus {
    pub running: bool,
    pub mode: String,
    pub reason: Option<String>,
    pub gate_port: u16,
    pub upstream_port: u16,
    pub active_tunnels: usize,
    pub total_allowed: u64,
    pub blocked_telemetry: u64,
    pub blocked_fail_closed: u64,
    pub telemetry_block_enabled: bool,
    pub daemon_pid: Option<u32>,
    #[serde(default)]
    pub status_revision: Option<u64>,
    /// Changes on every cut, even if repeated holds have identical reasons.
    #[serde(default)]
    pub cut_revision: Option<u64>,
    pub recent_audit: Vec<GateAuditEntry>,
    /// Claude connections the upstream proxy refused or could not reach (lifetime counter).
    #[serde(default)]
    pub upstream_errors: u64,
    /// The latest upstream dial failed and no tunnel has succeeded since: the node looks down.
    #[serde(default)]
    pub upstream_failing: bool,
    #[serde(default)]
    pub core_version: Option<String>,
    /// Latest exit IP observed during a trip or failed re-verify (cleared once the gate reopens).
    #[serde(default)]
    pub observed_exit_ip: Option<String>,
    /// Remaining anti-flap auto-reopen cooldown seconds (`FlapGuard`, 3+ protective trips in 120s).
    #[serde(default)]
    pub cooldown_remaining_secs: Option<u32>,
}

impl ProxyGateStatus {
    pub(crate) fn desktop_launch_port(&self, cfg: &ShieldConfig) -> Result<u16, String> {
        if self.mode == "paused" { return Err("保护已暂停，请先恢复保护再启动".into()); }
        if !self.running || self.mode != "open" || self.gate_port == 0 {
            return Err("保护闸门尚未放行，请重新检测出口".into());
        }
        if self.upstream_failing { return Err("代理后端异常，请等待线路重新通过核验".into()); }
        if self.core_version.as_deref() != Some(env!("CARGO_PKG_VERSION")) {
            return Err("保护服务版本未同步，请重新打开 Claude Shield 后再启动".into());
        }
        if self.upstream_port != cfg.proxy_port || !crate::vpn::valid_upstream(self.upstream_port, self.gate_port) {
            return Err("代理端口与当前空间不一致，请检查端口后重新检测".into());
        }
        Ok(self.gate_port)
    }

    pub fn stopped(cfg: &ShieldConfig) -> Self {
        Self {
            running: false,
            mode: "stopped".to_string(),
            reason: None,
            gate_port: cfg.gate_port,
            upstream_port: cfg.proxy_port,
            active_tunnels: 0,
            total_allowed: 0,
            blocked_telemetry: 0,
            blocked_fail_closed: 0,
            telemetry_block_enabled: cfg.gate_block_telemetry,
            daemon_pid: None,
            status_revision: None,
            cut_revision: None,
            recent_audit: Vec::new(),
            upstream_errors: 0,
            upstream_failing: false,
            core_version: None,
            observed_exit_ip: None,
            cooldown_remaining_secs: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateControlRequest {
    pub cmd: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub upstream_port: Option<u16>,
    #[serde(default)]
    pub telemetry_block_enabled: Option<bool>,
    #[serde(default)]
    pub observed_exit_ip: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateControlResponse {
    pub ok: bool,
    pub error: Option<String>,
    pub status: ProxyGateStatus,
}

#[cfg(unix)]
fn exchange(mut stream: UnixStream, req: &GateControlRequest) -> Result<GateControlResponse, String> {
    let read_timeout = if matches!(req.cmd.as_str(), "open" | "resume" | "resume_manual" | "open_auto" | "open_switch" | "verify_now") {
        Duration::from_millis(9000)
    } else {
        Duration::from_millis(800)
    };
    let _ = stream.set_read_timeout(Some(read_timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));

    let line = serde_json::to_string(req).map_err(|e| format!("序列化指令失败: {}", e))?;
    stream
        .write_all(format!("{}\n", line).as_bytes())
        .map_err(|e| format!("发送指令失败: {}", e))?;
    let _ = stream.flush();

    let mut reader = BufReader::new(stream.take(128 * 1024));
    let mut resp_line = String::new();
    loop {
        match reader.read_line(&mut resp_line) {
            Ok(_) if resp_line.ends_with('\n') => break,
            Ok(_) => return Err("断线保护响应不完整".into()),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("读取响应失败: {}", e)),
        }
    }
    serde_json::from_str::<GateControlResponse>(resp_line.trim())
        .map_err(|e| format!("解析响应失败: {}", e))
}

#[cfg(unix)]
pub(crate) fn ipc_roundtrip(socket_path: &Path, req: &GateControlRequest) -> Result<GateControlResponse, String> {
    // A failed connect cannot have delivered the command. After connecting, only reads
    // are safe to replay: a lost reply does not mean a transition wasn't applied.
    let connect = || UnixStream::connect(socket_path)
        .map_err(|e| format!("无法连接本地断线保护 IPC ({}): {}", socket_path.display(), e));
    let first = match connect() {
        Ok(stream) => exchange(stream, req),
        Err(e) if socket_path.exists() => {
            std::thread::sleep(Duration::from_millis(25));
            return exchange(connect().map_err(|_| e)?, req);
        }
        Err(e) => return Err(e),
    };
    if first.is_err() && matches!(req.cmd.as_str(), "status" | "status_brief") && socket_path.exists() {
        std::thread::sleep(Duration::from_millis(25));
        return exchange(connect()?, req);
    }
    first
}

pub fn query_gate_status(cfg: &ShieldConfig) -> ProxyGateStatus {
    let req = GateControlRequest {
        cmd: "status".to_string(),
        reason: None,
        upstream_port: None,
        telemetry_block_enabled: None,
        observed_exit_ip: None,
    };
    match ipc_roundtrip(&cfg.gate_socket_path(), &req) {
        Ok(resp) => resp.status,
        Err(_) => ProxyGateStatus::stopped(cfg),
    }
}

/// Lightweight IPC status query for 3s radar / 4s Aegis ticks (skips recent_audit formatting).
/// Only falls back to full `status` if a legacy daemon explicitly rejected `status_brief`.
pub fn query_gate_status_brief(cfg: &ShieldConfig) -> ProxyGateStatus {
    let req = GateControlRequest {
        cmd: "status_brief".to_string(),
        reason: None,
        upstream_port: None,
        telemetry_block_enabled: None,
        observed_exit_ip: None,
    };
    match ipc_roundtrip(&cfg.gate_socket_path(), &req) {
        Ok(resp) if resp.ok => resp.status,
        Ok(_) => query_gate_status(cfg),
        Err(_) => ProxyGateStatus::stopped(cfg),
    }
}

/// Push subscription to the gate daemon (`watch`): `next_status` blocks (no polling, no wakeups)
/// until the daemon pushes a mode change, an upstream health flip, or its 20s heartbeat.
/// Any `Err` means the daemon is gone or restarted; the caller reconnects with backoff.
pub struct GateWatch {
    #[cfg(unix)]
    reader: BufReader<UnixStream>,
    #[cfg(windows)]
    inner: crate::platform::windows::ipc_win::WatchPipe,
}

/// Read deadline: well past the daemon's 20s heartbeat, so silence means a hung or dead peer.
pub const GATE_WATCH_STALE_AFTER: Duration = Duration::from_secs(45);
const GATE_WATCH_LINE_CAP: u64 = 64 * 1024;

fn watch_request() -> GateControlRequest {
    GateControlRequest { cmd: "watch".to_string(), reason: None, upstream_port: None, telemetry_block_enabled: None, observed_exit_ip: None }
}

impl GateWatch {
    #[cfg(unix)]
    pub fn open(cfg: &ShieldConfig) -> Result<Self, String> {
        let path = cfg.gate_socket_path();
        let mut stream = UnixStream::connect(&path).map_err(|e| format!("无法连接本地断线保护 IPC ({}): {}", path.display(), e))?;
        let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));
        let _ = stream.set_read_timeout(Some(GATE_WATCH_STALE_AFTER));
        let line = serde_json::to_string(&watch_request()).map_err(|e| e.to_string())?;
        stream.write_all(format!("{}\n", line).as_bytes()).map_err(|e| format!("发送指令失败: {}", e))?;
        Ok(Self { reader: BufReader::new(stream) })
    }

    #[cfg(windows)]
    pub fn open(cfg: &ShieldConfig) -> Result<Self, String> {
        crate::platform::windows::ipc_win::WatchPipe::open(&cfg.gate_socket_path(), &watch_request()).map(|inner| Self { inner })
    }

    pub fn next_status(&mut self) -> Result<ProxyGateStatus, String> {
        #[cfg(unix)]
        let line = {
            let mut line = String::new();
            let n = loop {
                match (&mut self.reader).take(GATE_WATCH_LINE_CAP).read_line(&mut line) {
                    Ok(n) => break n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e.to_string()),
                }
            };
            if n == 0 || !line.ends_with('\n') {
                return Err("断线保护推送通道已关闭".into());
            }
            line
        };
        #[cfg(windows)]
        let line = self.inner.next_line(GATE_WATCH_LINE_CAP as usize)?;
        parse_watch_line(&line)
    }
}

fn parse_watch_line(line: &str) -> Result<ProxyGateStatus, String> {
    serde_json::from_str::<GateControlResponse>(line.trim())
        .map(|r| r.status)
        .map_err(|e| format!("解析推送失败: {}", e))
}

/// Enable OS TCP keepalive (30s idle, 10s × 3 probes ≈ 60s dead-peer cleanup) + SO_NOSIGPIPE
/// so half-open WebSocket / HTTP2 tunnels after proxy restarts reclaim permits cleanly.
#[cfg(unix)]
pub(crate) fn enable_tcp_keepalive(stream: &tokio::net::TcpStream) {
    use std::os::unix::io::AsRawFd;
    extern "C" {
        fn setsockopt(socket: i32, level: i32, option_name: i32, option_value: *const core::ffi::c_void, option_len: u32) -> i32;
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    const SOL_SOCKET: i32 = 0xffff;
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    const SOL_SOCKET: i32 = 1;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    const SO_KEEPALIVE: i32 = 0x0008;
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    const SO_KEEPALIVE: i32 = 9;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    const SO_NOSIGPIPE: i32 = 0x1022;
    const IPPROTO_TCP: i32 = 6;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    const TCP_KEEPIDLE_OPT: i32 = 0x10; // TCP_KEEPALIVE on macOS/iOS
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    const TCP_KEEPIDLE_OPT: i32 = 4;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    const TCP_KEEPINTVL_OPT: i32 = 0x101;
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    const TCP_KEEPINTVL_OPT: i32 = 5;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    const TCP_KEEPCNT_OPT: i32 = 0x102;
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    const TCP_KEEPCNT_OPT: i32 = 6;

    let fd = stream.as_raw_fd();
    let on: i32 = 1;
    let idle_secs: i32 = 30;
    let intvl_secs: i32 = 10;
    let probe_cnt: i32 = 3;
    unsafe {
        let _ = setsockopt(fd, SOL_SOCKET, SO_KEEPALIVE, (&on as *const i32).cast(), 4);
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let _ = setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, (&on as *const i32).cast(), 4);
        let _ = setsockopt(fd, IPPROTO_TCP, TCP_KEEPIDLE_OPT, (&idle_secs as *const i32).cast(), 4);
        let _ = setsockopt(fd, IPPROTO_TCP, TCP_KEEPINTVL_OPT, (&intvl_secs as *const i32).cast(), 4);
        let _ = setsockopt(fd, IPPROTO_TCP, TCP_KEEPCNT_OPT, (&probe_cnt as *const i32).cast(), 4);
    }
}

pub(crate) struct PersistModeJob {
    pub(crate) path: PathBuf,
    pub(crate) bytes: Vec<u8>,
    pub(crate) clear_lease: bool,
    pub(crate) done: tokio::sync::oneshot::Sender<std::io::Result<()>>,
}

impl PersistModeJob {
    fn finish(self) {
        let mut cleared = Ok(());
        if self.clear_lease {
            if let Some(dir) = self.path.parent() {
                cleared = crate::exit_lease::invalidate_verified_exit_lease_in_dir(dir);
            }
        }
        let written = crate::gate_policy::persist_mode_atomic(&self.path, &self.bytes);
        let _ = self.done.send(written.and(cleared));
    }
}

/// Single FIFO background persistence worker so APFS `fsync()` never stalls the single-threaded
/// Tokio gate reactor while preserving strict disk-order == memory-CAS-order.
pub(crate) struct ModePersistWorker {
    tx: Option<std::sync::mpsc::Sender<PersistModeJob>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl ModePersistWorker {
    pub(crate) fn spawn() -> Option<Self> {
        let (tx, rx) = std::sync::mpsc::channel::<PersistModeJob>();
        let handle = std::thread::Builder::new()
            .name("shield-gate-persist".to_string())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    job.finish();
                }
            })
            .ok()?;
        Some(Self { tx: Some(tx), handle: Some(handle) })
    }

    pub(crate) fn drain_slot(slot: &std::sync::Mutex<Option<Self>>) {
        let worker = slot.lock().ok().and_then(|mut g| g.take());
        if let Some(mut w) = worker {
            drop(w.tx.take());
            if let Some(h) = w.handle.take() {
                let _ = h.join();
            }
        }
    }

    pub(crate) fn enqueue_or_sync(
        slot: &std::sync::Mutex<Option<Self>>,
        path: &Path,
        bytes: Vec<u8>,
        clear_lease: bool,
    ) -> tokio::sync::oneshot::Receiver<std::io::Result<()>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let job = PersistModeJob { path: path.to_path_buf(), bytes, clear_lease, done: tx };
        let mut w = slot.lock().unwrap_or_else(|p| p.into_inner());
        if w.is_none() {
            *w = Self::spawn();
        }
        if let Some(tx) = w.as_ref().and_then(|worker| worker.tx.as_ref()) {
            if let Err(e) = tx.send(job) {
                *w = None;
                e.0.finish();
            }
        } else {
            job.finish();
        }
        rx
    }
}

pub fn send_gate_control(
    cfg: &ShieldConfig,
    cmd: &str,
    reason: Option<&str>,
) -> Result<ProxyGateStatus, String> {
    let (clean_reason, observed_exit_ip) = match reason.and_then(|r| r.split_once('|')) {
        Some((base, ip)) if ip.trim().parse::<std::net::IpAddr>().is_ok() => {
            (Some(base.to_string()), Some(ip.trim().to_string()))
        }
        _ => (reason.map(String::from), None),
    };
    let req = GateControlRequest {
        cmd: cmd.to_string(),
        reason: clean_reason,
        upstream_port: Some(cfg.proxy_port),
        telemetry_block_enabled: Some(cfg.gate_block_telemetry),
        observed_exit_ip,
    };
    if matches!(cmd, "freeze" | "freeze_sleep" | "freeze_if_open" | "trip" | "trip_drift" | "trip_if_open" | "pause" | "pause_switch" | "trip_switch" | "shutdown") {
        crate::aegis::invalidate_verified_exit_lease(cfg);
    }
    let resp = ipc_roundtrip(&cfg.gate_socket_path(), &req)?;
    if resp.ok {
        return Ok(resp.status);
    }
    if cmd == "open_auto"
        && resp.error.as_deref().is_some_and(|e| e.contains("未知控制指令"))
        && resp.status.mode != "paused"
    {
        let compat = GateControlRequest { cmd: "open".to_string(), ..req };
        let retry = ipc_roundtrip(&cfg.gate_socket_path(), &compat)?;
        if retry.ok {
            return Ok(retry.status);
        }
        return Err(retry.error.unwrap_or_else(|| "闸门执行控制指令失败".to_string()));
    }
    Err(resp.error.unwrap_or_else(|| "闸门执行控制指令失败".to_string()))
}

/// After a fresh live exit check passes (`gate.ok`), lift an automatic `frozen_sleep`/`tripped_drift`
/// cut via `open_auto` (atomically refusing `paused`) before launching Claude.
pub fn ensure_gate_open_after_verified_exit(cfg: &ShieldConfig, reason: &str) -> Result<ProxyGateStatus, String> {
    let st = ensure_gate_daemon_started(cfg)?;
    if st.running && matches!(st.mode.as_str(), "frozen_sleep" | "tripped_drift") {
        return send_gate_control(cfg, "open_auto", Some(reason));
    }
    Ok(st)
}

pub fn gate_plist_path(home_dir: &Path) -> PathBuf {
    home_dir.join("Library/LaunchAgents").join(GATE_AGENT_PLIST)
}

#[cfg(unix)]
pub fn is_gate_launch_agent_installed(cfg: &ShieldConfig) -> bool {
    gate_plist_path(&cfg.home_dir).exists()
}

#[cfg(unix)]
pub fn resolve_core_binary_for_daemon(cfg: &ShieldConfig) -> Option<PathBuf> {
    let installed = cfg.home_dir.join(".local/bin/claude-shield-core");
    if installed.exists() {
        return Some(installed);
    }
    if let Ok(cur) = std::env::current_exe() {
        if cur
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n == "claude-shield-core")
            .unwrap_or(false)
        {
            return Some(cur);
        }
        if let Some(parent) = cur.parent() {
            let sibling = parent.join("claude-shield-core");
            if sibling.exists() {
                return Some(sibling);
            }
        }
    }
    let app_bundled = PathBuf::from("/Applications/Claude Shield.app/Contents/MacOS/claude-shield-core");
    if app_bundled.exists() {
        return Some(app_bundled);
    }
    None
}

#[cfg(unix)]
fn bootout_gate_launch_agent(cfg: &ShieldConfig) {
    if !crate::aegis_install::is_real_home(cfg) {
        return;
    }
    let gui = format!("gui/{}", current_uid());
    let p = gate_plist_path(&cfg.home_dir).to_string_lossy().to_string();
    let _ = Command::new("/bin/launchctl")
        .args(["bootout", &gui, &p])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub(crate) fn wait_until_gate_stopped(cfg: &ShieldConfig, max_wait: Duration) -> bool {
    let deadline = std::time::Instant::now() + max_wait;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, cfg.gate_port));
    loop {
        if !query_gate_status_brief(cfg).running && std::net::TcpListener::bind(addr).is_ok() {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(unix)]
pub fn install_gate_launch_agent(cfg: &ShieldConfig, keep_alive: bool) -> bool {
    let Some(core_bin) = resolve_core_binary_for_daemon(cfg) else {
        return false;
    };
    let plist_path = gate_plist_path(&cfg.home_dir);
    if let Some(parent) = plist_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let log_path = cfg.config_dir.join("gate.log");
    if crate::fs_atomic::ensure_dir_private(&cfg.config_dir).is_err()
        || crate::platform::open_private_append(&log_path).is_err() {
        return false;
    }
    let keep_alive_tag = if keep_alive { "<true/>" } else { "<false/>" };
    let plist_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{label}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{core}</string>
    <string>gate-daemon</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key>{keep_alive}
  <key>ProcessType</key><string>Interactive</string>
  <key>StandardOutPath</key><string>{log}</string>
  <key>StandardErrorPath</key><string>{log}</string>
</dict>
</plist>
"#,
        label = GATE_AGENT_LABEL,
        core = xml_escape(&core_bin.display().to_string()),
        keep_alive = keep_alive_tag,
        log = xml_escape(&log_path.display().to_string()),
    );
    if crate::fs_atomic::write_atomic(&plist_path, plist_xml.as_bytes(), 0o644).is_err() {
        return false;
    }
    if !crate::aegis_install::is_real_home(cfg) {
        return true;
    }
    bootout_gate_launch_agent(cfg);
    if query_gate_status_brief(cfg).running {
        let _ = send_gate_control(cfg, "shutdown", Some("reinstall_agent"));
    }
    let _ = wait_until_gate_stopped(cfg, Duration::from_millis(1500));
    let gui = format!("gui/{}", current_uid());
    let p = plist_path.to_string_lossy().to_string();
    for attempt in 0..5 {
        if Command::new("/bin/launchctl")
            .args(["bootstrap", &gui, &p])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return true;
        }
        if attempt < 4 {
            std::thread::sleep(Duration::from_millis(120));
        }
    }
    false
}

#[cfg(unix)]
pub fn remove_gate_launch_agent(cfg: &ShieldConfig) -> bool {
    let plist_path = gate_plist_path(&cfg.home_dir);
    let mut removed = false;
    if plist_path.exists() {
        bootout_gate_launch_agent(cfg);
        removed = fs::remove_file(&plist_path).is_ok();
    }
    if query_gate_status_brief(cfg).running {
        let _ = send_gate_control(cfg, "shutdown", Some("uninstall"));
        let _ = wait_until_gate_stopped(cfg, Duration::from_millis(1500));
    }
    crate::gate_lifecycle::remove_orphaned_socket(cfg);
    removed
}

/// Ensure the 0ms local Fail-Closed Proxy Gate daemon is listening and aligned with current config.
pub fn ensure_gate_daemon_started(cfg: &ShieldConfig) -> Result<ProxyGateStatus, String> {
    let mut effective_cfg = cfg.clone();
    let current = query_gate_status_brief(&effective_cfg);
    if current.running {
        if current.gate_port != effective_cfg.gate_port {
            let disk = ShieldConfig::from_home(effective_cfg.home_dir.clone());
            if disk.gate_port == current.gate_port {
                effective_cfg.gate_port = current.gate_port;
            }
        }
        if current.gate_port == effective_cfg.gate_port {
            if current.upstream_port != effective_cfg.proxy_port
                || current.telemetry_block_enabled != effective_cfg.gate_block_telemetry
            {
                let reloaded = send_gate_control(&effective_cfg, "reload", None)?;
                if reloaded.upstream_port != effective_cfg.proxy_port {
                    return Err("保护闸门未切换至当前上游，请重启保护服务".into());
                }
                return Ok(reloaded);
            }
            return Ok(current);
        }
    } else if let Some(ready) = crate::gate_lifecycle::resolve_gate_port_before_start(&mut effective_cfg) {
        return Ok(ready);
    }

    #[cfg(unix)]
    if effective_cfg.gate_keep_alive
        && crate::aegis_install::is_real_home(&effective_cfg)
        && install_gate_launch_agent(&effective_cfg, true)
    {
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(25));
            let st = query_gate_status_brief(&effective_cfg);
            if st.running {
                return Ok(st);
            }
        }
        bootout_gate_launch_agent(&effective_cfg);
        let _ = wait_until_gate_stopped(&effective_cfg, Duration::from_millis(500));
    }

    if current.running {
        let _ = send_gate_control(&effective_cfg, "shutdown", Some("port_change"));
        let _ = wait_until_gate_stopped(&effective_cfg, Duration::from_millis(1000));
    }

    let Some(core_bin) = resolve_core_binary_for_daemon(&effective_cfg) else {
        return Err("未找到 claude-shield-core 可执行文件，无法启动本地 0ms 安全闸门".to_string());
    };
    let _ = fs::create_dir_all(&effective_cfg.config_dir);
    #[cfg(windows)]
    crate::platform::windows::ipc_win::spawn_gate_daemon_detached(&core_bin, &effective_cfg.home_dir)
        .map_err(|e| format!("拉起本地安全闸门守护进程失败: {}", e))?;
    #[cfg(not(windows))]
    {
        let mut child = Command::new(&core_bin)
            .arg("gate-daemon")
            .env("HOME", &effective_cfg.home_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("拉起本地安全闸门守护进程失败: {}", e))?;
        // Reap fallback child asynchronously so ClaudeShield never accumulates zombie processes.
        let _ = std::thread::Builder::new()
            .name("shield-gate-reaper".into())
            .spawn(move || {
                let _ = child.wait();
            });
    }

    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(25));
        let st = query_gate_status(&effective_cfg);
        if st.running {
            return Ok(st);
        }
    }
    Err(format!(
        "本地安全闸门在 127.0.0.1:{} 未能在超时内就绪",
        effective_cfg.gate_port
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_launch_requires_live_open_gate_on_verified_upstream() {
        let cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-gate-ipc-test"));
        let mut st = ProxyGateStatus::stopped(&cfg);
        st.running = true;
        for mode in ["paused", "tripped_drift", "frozen_sleep", "unknown"] {
            st.mode = mode.into();
            assert!(st.desktop_launch_port(&cfg).is_err());
        }
        st.mode = "open".into();
        assert!(st.desktop_launch_port(&cfg).is_err());
        st.core_version = Some(env!("CARGO_PKG_VERSION").into());
        assert_eq!(st.desktop_launch_port(&cfg), Ok(cfg.gate_port));
        st.upstream_failing = true;
        assert!(st.desktop_launch_port(&cfg).is_err());
        st.upstream_failing = false;
        st.running = false;
        assert!(st.desktop_launch_port(&cfg).is_err());
        st.running = true;
        st.upstream_port = 7890;
        assert!(st.desktop_launch_port(&cfg).is_err());
    }

    #[test]
    fn stopped_status_reflects_config_ports() {
        let cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-gate-ipc-test"));
        let st = ProxyGateStatus::stopped(&cfg);
        assert!(!st.running);
        assert_eq!(st.mode, "stopped");
        assert_eq!(st.gate_port, 17897);
        assert_eq!(st.upstream_port, 7897);
    }

    #[test]
    #[cfg(unix)]
    fn lost_open_reply_does_not_replay_command() {
        use std::os::unix::net::UnixListener;
        let path = crate::TestTempPath(std::env::temp_dir().join(format!("cs-ack-{}.sock", std::process::id())));
        let listener = UnixListener::bind(&path).unwrap();
        let peer = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line).unwrap(); // closes without reply
            assert_eq!(serde_json::from_str::<GateControlRequest>(&line).unwrap().cmd, "open");
            listener
        });
        let req = GateControlRequest { cmd: "open".into(), reason: None, upstream_port: None, telemetry_block_enabled: None, observed_exit_ip: None };
        assert!(ipc_roundtrip(&path, &req).is_err());
        let listener = peer.join().unwrap();
        listener.set_nonblocking(true).unwrap();
        assert_eq!(listener.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
    }

    #[test]
    #[cfg(unix)]
    fn legacy_open_auto_falls_back_for_drift_but_never_reopens_paused() {
        use std::os::unix::net::UnixListener;
        let home = crate::TestTempPath(PathBuf::from(format!("/tmp/cs-lg-{}", std::process::id())));
        let _ = fs::remove_dir_all(&home);
        let cfg = ShieldConfig::from_home(home.0.clone());
        fs::create_dir_all(&cfg.config_dir).unwrap();
        let sock = cfg.gate_socket_path();

        for (initial_mode, expect_open) in [("tripped_drift", true), ("paused", false)] {
            let _ = fs::remove_file(&sock);
            let listener = UnixListener::bind(&sock).unwrap();
            let cfg_srv = cfg.clone();
            let mode_owned = initial_mode.to_string();
            let srv = std::thread::spawn(move || {
                let mut seen = Vec::new();
                for _ in 0..(if expect_open { 2 } else { 1 }) {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut line = String::new();
                    BufReader::new(&stream).read_line(&mut line).unwrap();
                    let req: GateControlRequest = serde_json::from_str(line.trim()).unwrap();
                    seen.push(req.cmd.clone());
                    let mut st = ProxyGateStatus::stopped(&cfg_srv);
                    st.running = true;
                    let resp = match req.cmd.as_str() {
                        "open" => {
                            st.mode = "open".into();
                            GateControlResponse { ok: true, error: None, status: st }
                        }
                        other => {
                            st.mode = mode_owned.clone();
                            GateControlResponse {
                                ok: false,
                                error: Some(format!("未知控制指令: {}", other)),
                                status: st,
                            }
                        }
                    };
                    let out = format!("{}\n", serde_json::to_string(&resp).unwrap());
                    stream.write_all(out.as_bytes()).unwrap();
                }
                seen
            });
            let res = send_gate_control(&cfg, "open_auto", None);
            let seen = srv.join().unwrap();
            if expect_open {
                assert_eq!(res.unwrap().mode, "open");
                assert_eq!(seen, vec!["open_auto", "open"]);
            } else {
                assert!(res.is_err());
                assert_eq!(seen, vec!["open_auto"]);
            }
        }
    }
}
