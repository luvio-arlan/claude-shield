use crate::config::ShieldConfig;
use crate::gate_ipc::{GateAuditEntry, GateControlRequest, GateControlResponse, ProxyGateStatus};
pub use crate::gate_policy::GateMode;
use crate::gate_policy::{
    abort_tcp_stream, pack_ctrl, persist_mode_atomic, unpack_ctrl, dial_upstream_connect, extract_http_target_host_port,
    is_blocked_telemetry_host, is_self_loop_target, is_valid_proxy_host,
    parse_socks5_connect_request, rewrite_http_head_connection_close, sanitize_header_value,
    send_socks5_reply, verify_ipc_peer_uid,
};
use chrono::{Local, TimeZone};
use std::collections::VecDeque;
use std::fs;
use std::net::{Ipv4Addr, SocketAddr};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UnixListener, UnixStream};
use tokio::sync::{watch, Semaphore};

const MAX_HTTP_HEAD_BYTES: usize = 16 * 1024;
const MAX_IPC_LINE_BYTES: usize = 8 * 1024;
const MAX_AUDIT_ENTRIES: usize = 120;
const STATUS_AUDIT_RETURN_LIMIT: usize = 30;
const MAX_CONCURRENT_TUNNELS: usize = 512;
const MAX_CONCURRENT_IPC: usize = 32;
const COPY_BUF_SIZE: usize = 64 * 1024;
const UPSTREAM_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const CLIENT_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const HTTP_HEAD_DEADLINE: Duration = Duration::from_secs(10);

struct RawAuditEntry {
    unix_secs: i64,
    host: String,
    port: u16,
    proto: &'static str,
    action: &'static str,
}

pub struct GateRuntime {
    gate_port: u16,
    packed_ctrl: AtomicU64,
    reason: RwLock<Option<String>>,
    mode_state_path: Option<PathBuf>,
    cut_tx: watch::Sender<u64>,
    shutdown_tx: watch::Sender<bool>,
    active_tunnels: AtomicUsize,
    total_allowed: AtomicU64,
    blocked_telemetry: AtomicU64,
    blocked_fail_closed: AtomicU64,
    audit_log: Mutex<VecDeque<RawAuditEntry>>,
}

impl GateRuntime {
    pub fn new(gate_port: u16, upstream_port: u16, telemetry_block_enabled: bool) -> Arc<Self> {
        Self::new_with_state(gate_port, upstream_port, telemetry_block_enabled, GateMode::Open, None, None)
    }

    pub fn new_for_config(cfg: &ShieldConfig) -> Arc<Self> {
        let state_path = cfg.config_dir.join("gate_mode.state");
        let (mode, reason) = fs::read_to_string(&state_path)
            .ok()
            .map(|raw| GateMode::from_persisted(&raw))
            .unwrap_or((GateMode::Open, None));
        Self::new_with_state(
            cfg.gate_port,
            cfg.proxy_port,
            cfg.gate_block_telemetry,
            mode,
            reason,
            Some(state_path),
        )
    }

    fn new_with_state(
        gate_port: u16,
        upstream_port: u16,
        telemetry_block_enabled: bool,
        initial_mode: GateMode,
        initial_reason: Option<String>,
        mode_state_path: Option<PathBuf>,
    ) -> Arc<Self> {
        let (cut_tx, _) = watch::channel(0u64);
        let (shutdown_tx, _) = watch::channel(false);
        Arc::new(Self {
            gate_port,
            packed_ctrl: AtomicU64::new(pack_ctrl(initial_mode, upstream_port, telemetry_block_enabled)),
            reason: RwLock::new(initial_reason),
            mode_state_path,
            cut_tx,
            shutdown_tx,
            active_tunnels: AtomicUsize::new(0),
            total_allowed: AtomicU64::new(0),
            blocked_telemetry: AtomicU64::new(0),
            blocked_fail_closed: AtomicU64::new(0),
            audit_log: Mutex::new(VecDeque::with_capacity(MAX_AUDIT_ENTRIES)),
        })
    }

    /// Lock-free, allocation-free hot-path control snapshot.
    #[inline]
    fn fast_control(&self) -> (GateMode, u16, bool) {
        unpack_ctrl(self.packed_ctrl.load(Ordering::Acquire))
    }

    fn current_reason(&self) -> Option<String> {
        self.reason.read().ok().and_then(|g| g.clone())
    }

    /// Lock-free read-modify-write of the packed control word. Every mutation goes through a
    /// single CAS loop so a concurrent `reload` can never resurrect `Open` over a `trip`.
    #[inline]
    fn update_ctrl(&self, f: impl Fn(GateMode, u16, bool) -> (GateMode, u16, bool)) -> GateMode {
        let mut cur = self.packed_ctrl.load(Ordering::Acquire);
        loop {
            let (m, up, tb) = unpack_ctrl(cur);
            let (nm, nup, ntb) = f(m, up, tb);
            match self.packed_ctrl.compare_exchange_weak(cur, pack_ctrl(nm, nup, ntb), Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return m,
                Err(actual) => cur = actual,
            }
        }
    }

    /// Switch gate mode. Ordering is latency-critical: (1) atomically publish the new mode so
    /// every new handshake is refused, (2) broadcast the cut so live tunnels get TCP RST in the
    /// same instant, and only then (3) persist atomically (tmp + rename, 0600) so a crash
    /// mid-write can never leave an empty file that would re-open as `Open`.
    pub fn set_mode(&self, mode: GateMode, reason: Option<String>) {
        let prev = self.update_ctrl(|_, up, tb| (mode, up, tb));
        if !mode.is_open() {
            self.cut_tx.send_modify(|gen| *gen = gen.wrapping_add(1));
        }
        let stored_reason = if mode.is_open() { None } else { reason };
        if let Ok(mut g) = self.reason.write() {
            g.clone_from(&stored_reason);
        }
        if let Some(ref path) = self.mode_state_path {
            let line = match (&mode, &stored_reason) {
                (GateMode::Open, _) => "open\n".to_string(),
                (_, Some(r)) => format!("{}:{}\n", mode.as_str(), sanitize_header_value(r)),
                (_, None) => format!("{}\n", mode.as_str()),
            };
            persist_mode_atomic(path, line.as_bytes());
        }
        crate::shield_events::record_gate_transition(prev.is_open(), mode.is_open(), stored_reason.as_deref());
    }

    pub fn reload_policy(&self, upstream_port: Option<u16>, telemetry_block: Option<bool>) {
        let gate_port = self.gate_port;
        let _ = self.update_ctrl(|mode, cur_up, cur_tb| {
            let next_up = upstream_port.filter(|&p| p > 0 && p != gate_port).unwrap_or(cur_up);
            (mode, next_up, telemetry_block.unwrap_or(cur_tb))
        });
    }

    pub fn trigger_shutdown(&self) {
        self.set_mode(GateMode::Paused, Some("shutdown".to_string()));
        let _ = self.shutdown_tx.send(true);
    }

    pub fn record_audit(&self, host: &str, port: u16, protocol: &'static str, action: &'static str) {
        let unix_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if let Ok(mut q) = self.audit_log.lock() {
            if q.len() >= MAX_AUDIT_ENTRIES {
                q.pop_front();
            }
            q.push_back(RawAuditEntry {
                unix_secs,
                host: host.to_string(),
                port,
                proto: protocol,
                action,
            });
        }
    }

    pub fn status(&self) -> ProxyGateStatus {
        let (mode, upstream_port, telemetry_block_enabled) = self.fast_control();
        let reason = self.current_reason();
        let recent_audit = self
            .audit_log
            .lock()
            .map(|q| {
                q.iter()
                    .rev()
                    .take(STATUS_AUDIT_RETURN_LIMIT)
                    .map(|e| {
                        let ts = Local
                            .timestamp_opt(e.unix_secs, 0)
                            .single()
                            .map(|dt| dt.format("%H:%M:%S").to_string())
                            .unwrap_or_default();
                        GateAuditEntry {
                            timestamp: ts,
                            host: e.host.clone(),
                            port: e.port,
                            proto: e.proto.to_string(),
                            action: e.action.to_string(),
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        ProxyGateStatus {
            running: true,
            mode: mode.as_str().to_string(),
            reason,
            gate_port: self.gate_port,
            upstream_port,
            active_tunnels: self.active_tunnels.load(Ordering::Relaxed),
            total_allowed: self.total_allowed.load(Ordering::Relaxed),
            blocked_telemetry: self.blocked_telemetry.load(Ordering::Relaxed),
            blocked_fail_closed: self.blocked_fail_closed.load(Ordering::Relaxed),
            telemetry_block_enabled,
            daemon_pid: Some(std::process::id()),
            recent_audit,
        }
    }

    fn subscribe_cut(&self) -> watch::Receiver<u64> {
        self.cut_tx.subscribe()
    }
}

async fn relay_with_zero_ms_cut(
    rt: Arc<GateRuntime>,
    mut client: TcpStream,
    mut upstream: TcpStream,
    mut cut_rx: watch::Receiver<u64>,
) {
    if !rt.fast_control().0.is_open() {
        abort_tcp_stream(client);
        abort_tcp_stream(upstream);
        return;
    }

    rt.active_tunnels.fetch_add(1, Ordering::Relaxed);
    let was_cut = tokio::select! {
        _ = tokio::io::copy_bidirectional_with_sizes(&mut client, &mut upstream, COPY_BUF_SIZE, COPY_BUF_SIZE) => false,
        _ = cut_rx.changed() => true,
    };
    rt.active_tunnels.fetch_sub(1, Ordering::Relaxed);
    if was_cut {
        abort_tcp_stream(client);
        abort_tcp_stream(upstream);
    }
}

async fn handle_http_proxy(mut client: TcpStream, rt: Arc<GateRuntime>, first_bytes: &[u8]) {
    let mut head = Vec::with_capacity(first_bytes.len().max(512));
    head.extend_from_slice(first_bytes);
    let deadline = Instant::now() + HTTP_HEAD_DEADLINE;
    let mut chunk = [0u8; 1024];
    let mut scan_from = 0usize;
    let header_end = loop {
        // Incremental scan: only re-check the new tail (+3 overlap bytes), never O(n^2) rescans.
        if let Some(pos) = head[scan_from..].windows(4).position(|w| w == b"\r\n\r\n") {
            break scan_from + pos + 4;
        }
        scan_from = head.len().saturating_sub(3);
        if head.len() >= MAX_HTTP_HEAD_BYTES {
            let _ = client
                .write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\nConnection: close\r\n\r\n")
                .await;
            return;
        }
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return;
        }
        let n = match tokio::time::timeout(rem, client.read(&mut chunk)).await {
            Ok(Ok(n)) if n > 0 => n,
            _ => return,
        };
        head.extend_from_slice(&chunk[..n]);
    };

    let head_str = String::from_utf8_lossy(&head[..header_end]).to_string();
    let first_line = head_str.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    if method.is_empty() || target.is_empty() {
        let _ = client
            .write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }

    let (host, port) = extract_http_target_host_port(method, target, &head_str);
    let protocol: &'static str = if method.eq_ignore_ascii_case("CONNECT") {
        "CONNECT"
    } else {
        "HTTP"
    };

    if !is_valid_proxy_host(&host) || is_self_loop_target(&host, port, rt.gate_port) {
        rt.record_audit(&host, port, protocol, "blocked_invalid");
        let _ = client
            .write_all(b"HTTP/1.1 403 Forbidden\r\nX-Claude-Shield: invalid-target\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
            .await;
        return;
    }

    let mut cut_rx = rt.subscribe_cut();
    let (mode, upstream_port, telemetry_block) = rt.fast_control();
    if !mode.is_open() {
        rt.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
        rt.record_audit(&host, port, protocol, mode.as_str());
        let why = sanitize_header_value(&rt.current_reason().unwrap_or_else(|| mode.as_str().to_string()));
        let resp = format!(
            "HTTP/1.1 503 Service Unavailable\r\nX-Claude-Shield: {}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
            why
        );
        let _ = client.write_all(resp.as_bytes()).await;
        return;
    }

    if telemetry_block && is_blocked_telemetry_host(&host) {
        rt.blocked_telemetry.fetch_add(1, Ordering::Relaxed);
        rt.record_audit(&host, port, protocol, "blocked_telemetry");
        let _ = client
            .write_all(
                b"HTTP/1.1 403 Forbidden\r\nX-Claude-Shield: telemetry-blocked\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
            )
            .await;
        return;
    }

    if method.eq_ignore_ascii_case("CONNECT") {
        let dial_res = tokio::select! {
            r = dial_upstream_connect(upstream_port, &host, port) => Some(r),
            _ = cut_rx.changed() => None,
        };
        match dial_res {
            None => {
                rt.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
                abort_tcp_stream(client);
            }
            Some(Ok((mut upstream, trailing))) => {
                if !rt.fast_control().0.is_open() {
                    rt.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
                    abort_tcp_stream(client);
                    abort_tcp_stream(upstream);
                    return;
                }
                let ok_hdr = b"HTTP/1.1 200 Connection Established\r\n\r\n";
                if trailing.is_empty() {
                    if client.write_all(ok_hdr).await.is_err() {
                        return;
                    }
                } else {
                    let mut combined = Vec::with_capacity(ok_hdr.len() + trailing.len());
                    combined.extend_from_slice(ok_hdr);
                    combined.extend_from_slice(&trailing);
                    if client.write_all(&combined).await.is_err() {
                        return;
                    }
                }
                if head.len() > header_end && upstream.write_all(&head[header_end..]).await.is_err() {
                    return;
                }
                rt.total_allowed.fetch_add(1, Ordering::Relaxed);
                rt.record_audit(&host, port, "CONNECT", "allowed");
                relay_with_zero_ms_cut(rt, client, upstream, cut_rx).await;
            }
            Some(Err(_)) => {
                rt.record_audit(&host, port, "CONNECT", "upstream_error");
                let _ = client
                    .write_all(b"HTTP/1.1 502 Bad Gateway\r\nX-Claude-Shield: upstream-unreachable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
                    .await;
            }
        }
    } else {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, upstream_port));
        let connect_res = tokio::select! {
            r = tokio::time::timeout(UPSTREAM_CONNECT_TIMEOUT, TcpStream::connect(addr)) => Some(r),
            _ = cut_rx.changed() => None,
        };
        let mut upstream = match connect_res {
            None => {
                rt.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
                abort_tcp_stream(client);
                return;
            }
            Some(Ok(Ok(s))) => s,
            _ => {
                rt.record_audit(&host, port, "HTTP", "upstream_error");
                let _ = client
                    .write_all(b"HTTP/1.1 502 Bad Gateway\r\nX-Claude-Shield: upstream-unreachable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
                    .await;
                return;
            }
        };
        if !rt.fast_control().0.is_open() {
            rt.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
            abort_tcp_stream(client);
            abort_tcp_stream(upstream);
            return;
        }
        let _ = upstream.set_nodelay(true);
        let rewritten = rewrite_http_head_connection_close(&head, header_end);
        if upstream.write_all(&rewritten).await.is_err() {
            rt.record_audit(&host, port, "HTTP", "upstream_error");
            return;
        }
        rt.total_allowed.fetch_add(1, Ordering::Relaxed);
        rt.record_audit(&host, port, "HTTP", "allowed");
        relay_with_zero_ms_cut(rt, client, upstream, cut_rx).await;
    }
}

async fn handle_socks5(mut client: TcpStream, rt: Arc<GateRuntime>, first_bytes: &[u8]) {
    let deadline = Instant::now() + CLIENT_HANDSHAKE_TIMEOUT;
    let Some((host, port, client_trailing)) =
        parse_socks5_connect_request(&mut client, first_bytes, deadline).await
    else {
        return;
    };

    if !is_valid_proxy_host(&host) || is_self_loop_target(&host, port, rt.gate_port) {
        rt.record_audit(&host, port, "SOCKS5", "blocked_invalid");
        send_socks5_reply(&mut client, 0x02).await;
        return;
    }

    let mut cut_rx = rt.subscribe_cut();
    let (mode, upstream_port, telemetry_block) = rt.fast_control();
    if !mode.is_open() {
        rt.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
        rt.record_audit(&host, port, "SOCKS5", mode.as_str());
        send_socks5_reply(&mut client, 0x02).await;
        return;
    }
    if telemetry_block && is_blocked_telemetry_host(&host) {
        rt.blocked_telemetry.fetch_add(1, Ordering::Relaxed);
        rt.record_audit(&host, port, "SOCKS5", "blocked_telemetry");
        send_socks5_reply(&mut client, 0x02).await;
        return;
    }

    let dial_res = tokio::select! {
        r = dial_upstream_connect(upstream_port, &host, port) => Some(r),
        _ = cut_rx.changed() => None,
    };
    match dial_res {
        None => {
            rt.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
            abort_tcp_stream(client);
        }
        Some(Ok((mut upstream, trailing))) => {
            if !rt.fast_control().0.is_open() {
                rt.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
                abort_tcp_stream(client);
                abort_tcp_stream(upstream);
                return;
            }
            send_socks5_reply(&mut client, 0x00).await;
            if !trailing.is_empty() && client.write_all(&trailing).await.is_err() {
                return;
            }
            if !client_trailing.is_empty() && upstream.write_all(&client_trailing).await.is_err() {
                return;
            }
            rt.total_allowed.fetch_add(1, Ordering::Relaxed);
            rt.record_audit(&host, port, "SOCKS5", "allowed");
            relay_with_zero_ms_cut(rt, client, upstream, cut_rx).await;
        }
        Some(Err(_)) => {
            rt.record_audit(&host, port, "SOCKS5", "upstream_error");
            send_socks5_reply(&mut client, 0x04).await;
        }
    }
}

async fn dispatch_client(mut client: TcpStream, rt: Arc<GateRuntime>) {
    let _ = client.set_nodelay(true);
    let mut first = [0u8; 2048];
    match tokio::time::timeout(CLIENT_HANDSHAKE_TIMEOUT, client.read(&mut first)).await {
        Ok(Ok(n)) if n > 0 && first[0] == 0x05 => handle_socks5(client, rt, &first[..n]).await,
        Ok(Ok(n)) if n > 0 => handle_http_proxy(client, rt, &first[..n]).await,
        _ => {}
    }
}

async fn handle_ipc_client(stream: UnixStream, rt: Arc<GateRuntime>) {
    if !verify_ipc_peer_uid(&stream) {
        return;
    }
    let (read_half, mut write_half) = stream.into_split();
    let mut limited = read_half.take(MAX_IPC_LINE_BYTES as u64);
    let mut reader = BufReader::new(&mut limited);
    let mut line = String::new();
    match tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut line)).await {
        Ok(Ok(n)) if n > 0 && !line.trim().is_empty() => {}
        _ => return,
    }

    let resp = match serde_json::from_str::<GateControlRequest>(line.trim()) {
        Ok(req) => {
            let mut ok = true;
            let mut err = None;
            match req.cmd.as_str() {
                "status" => {}
                "freeze" | "freeze_sleep" => rt.set_mode(GateMode::FrozenSleep, Some(req.reason.unwrap_or_else(|| "system_sleep".to_string()))),
                "trip" | "trip_drift" => rt.set_mode(GateMode::TrippedDrift, Some(req.reason.unwrap_or_else(|| "ip_drift".to_string()))),
                "pause" => rt.set_mode(GateMode::Paused, Some(req.reason.unwrap_or_else(|| "manual_pause".to_string()))),
                "open" | "resume" => {
                    rt.reload_policy(req.upstream_port, req.telemetry_block_enabled);
                    rt.set_mode(GateMode::Open, None);
                }
                "reload" => {
                    let fresh = tokio::task::spawn_blocking(ShieldConfig::load).await.unwrap_or_else(|_| ShieldConfig::load());
                    rt.reload_policy(
                        Some(req.upstream_port.unwrap_or(fresh.proxy_port)),
                        Some(req.telemetry_block_enabled.unwrap_or(fresh.gate_block_telemetry)),
                    );
                }
                "telemetry_on" => rt.reload_policy(None, Some(true)),
                "telemetry_off" => rt.reload_policy(None, Some(false)),
                "shutdown" => rt.trigger_shutdown(),
                other => {
                    ok = false;
                    err = Some(format!("未知控制指令: {}", other));
                }
            }
            GateControlResponse {
                ok,
                error: err,
                status: rt.status(),
            }
        }
        Err(e) => GateControlResponse {
            ok: false,
            error: Some(format!("无效 IPC JSON: {}", e)),
            status: rt.status(),
        },
    };

    if let Ok(json) = serde_json::to_string(&resp) {
        let _ = write_half.write_all(format!("{}\n", json).as_bytes()).await;
        let _ = write_half.flush().await;
    }
}

pub async fn run_gate_daemon_with_listeners(
    tcp_listener: TcpListener,
    ipc_listener: UnixListener,
    socket_path: &Path,
    rt: Arc<GateRuntime>,
) {
    let tcp_sem = Arc::new(Semaphore::new(MAX_CONCURRENT_TUNNELS));
    let ipc_sem = Arc::new(Semaphore::new(MAX_CONCURRENT_IPC));
    let mut shutdown_rx = rt.shutdown_tx.subscribe();
    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            accept_tcp = tcp_listener.accept() => {
                if let Ok((stream, _)) = accept_tcp {
                    if let Ok(permit) = Arc::clone(&tcp_sem).try_acquire_owned() {
                        let rt_clone = Arc::clone(&rt);
                        tokio::spawn(async move {
                            let _permit = permit;
                            dispatch_client(stream, rt_clone).await;
                        });
                    } else {
                        abort_tcp_stream(stream);
                    }
                }
            }
            accept_ipc = ipc_listener.accept() => {
                if let Ok((stream, _)) = accept_ipc {
                    if let Ok(permit) = Arc::clone(&ipc_sem).try_acquire_owned() {
                        let rt_clone = Arc::clone(&rt);
                        tokio::spawn(async move {
                            let _permit = permit;
                            handle_ipc_client(stream, rt_clone).await;
                        });
                    }
                }
            }
        }
    }
    let _ = fs::remove_file(socket_path);
}

pub async fn run_gate_daemon(cfg: &ShieldConfig) -> Result<(), String> {
    let _ = fs::create_dir_all(&cfg.config_dir);
    let _ = fs::set_permissions(&cfg.config_dir, fs::Permissions::from_mode(0o700));
    let bind_addr = SocketAddr::from((Ipv4Addr::LOCALHOST, cfg.gate_port));
    let tcp_listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|e| format!("无法绑定本地保护端口 127.0.0.1:{}: {}", cfg.gate_port, e))?;

    let sock_path = cfg.gate_socket_path();
    if sock_path.exists() {
        let _ = fs::remove_file(&sock_path);
    }
    let ipc_listener = UnixListener::bind(&sock_path)
        .map_err(|e| format!("无法创建控制套接字 {}: {}", sock_path.display(), e))?;
    let _ = fs::set_permissions(&sock_path, fs::Permissions::from_mode(0o600));

    let rt = GateRuntime::new_for_config(cfg);
    crate::shield_events::spawn_gate_flusher(cfg.clone(), Arc::clone(&rt));
    run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &sock_path, rt).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_sock(tag: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("claude-shield-gate-{}-{}.sock", tag, nanos))
    }

    async fn spawn_mock_upstream_proxy() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    if matches!(s.read(&mut buf).await, Ok(n) if n > 0) {
                        let _ = s.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await;
                        let mut echo = [0u8; 256];
                        while let Ok(m) = s.read(&mut echo).await {
                            if m == 0 || s.write_all(&echo[..m]).await.is_err() { break; }
                        }
                    }
                });
            }
        });
        port
    }

    #[tokio::test]
    async fn http_connect_tunnel_forwards_blocks_telemetry_and_cuts_in_zero_ms() {
        let upstream_port = spawn_mock_upstream_proxy().await;
        let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gate_port = tcp_listener.local_addr().unwrap().port();
        let sock_path = unique_sock("connect");
        let ipc_listener = UnixListener::bind(&sock_path).unwrap();
        let rt = GateRuntime::new(gate_port, upstream_port, true);

        let rt_srv = Arc::clone(&rt);
        let sock_srv = sock_path.clone();
        let srv = tokio::spawn(async move {
            run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &sock_srv, rt_srv).await;
        });

        // 1. Telemetry host blocked with 403
        let mut t = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        t.write_all(b"CONNECT statsig.anthropic.com:443 HTTP/1.1\r\nHost: statsig.anthropic.com:443\r\n\r\n")
            .await
            .unwrap();
        let mut resp = [0u8; 256];
        let n = t.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("403 Forbidden"));

        // 2. Self-loop blocked with 403
        let mut lp = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        let req = format!("CONNECT 127.0.0.1:{} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n", gate_port, gate_port);
        lp.write_all(req.as_bytes()).await.unwrap();
        let n = lp.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("403 Forbidden"));

        // 3. Allowed host establishes tunnel, echoes data, then 0ms RST cut severs it immediately
        let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        c.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n")
            .await
            .unwrap();
        let n = c.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("200 Connection Established"));

        c.write_all(b"ping-claude").await.unwrap();
        let mut echo = [0u8; 32];
        let m = c.read(&mut echo).await.unwrap();
        assert_eq!(&echo[..m], b"ping-claude");
        rt.set_mode(GateMode::TrippedDrift, Some("ip_drift".to_string()));
        let cut_res = tokio::time::timeout(Duration::from_millis(250), c.read(&mut echo)).await;
        assert!(matches!(cut_res, Ok(Ok(0)) | Ok(Err(_))));
        rt.trigger_shutdown();
        let _ = srv.await;
    }

    #[tokio::test]
    async fn socks5_blocks_crlf_smuggling_and_forwards_clean_domains() {
        let upstream_port = spawn_mock_upstream_proxy().await;
        let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gate_port = tcp_listener.local_addr().unwrap().port();
        let sock_path = unique_sock("socks5");
        let ipc_listener = UnixListener::bind(&sock_path).unwrap();
        let rt = GateRuntime::new(gate_port, upstream_port, true);
        let (rt_srv, sock_srv) = (Arc::clone(&rt), sock_path.clone());
        let srv = tokio::spawn(async move {
            run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &sock_srv, rt_srv).await;
        });

        let mut bad = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        bad.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
        let (mut mrep, mut srep) = ([0u8; 2], [0u8; 10]);
        bad.read_exact(&mut mrep).await.unwrap();
        let smuggled = b"evil.com\r\nX-Smuggle: 1";
        let mut req = vec![0x05, 0x01, 0x00, 0x03, smuggled.len() as u8];
        req.extend_from_slice(smuggled);
        req.extend_from_slice(&443u16.to_be_bytes());
        bad.write_all(&req).await.unwrap();
        bad.read_exact(&mut srep).await.unwrap();
        assert_eq!(srep[1], 0x02);

        let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        c.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
        c.read_exact(&mut mrep).await.unwrap();
        let dom = b"claude.ai";
        let mut req = vec![0x05, 0x01, 0x00, 0x03, dom.len() as u8];
        req.extend_from_slice(dom);
        req.extend_from_slice(&443u16.to_be_bytes());
        c.write_all(&req).await.unwrap();
        c.read_exact(&mut srep).await.unwrap();
        assert_eq!(srep[1], 0x00);

        rt.trigger_shutdown();
        let _ = srv.await;
    }

    #[test]
    fn gate_runtime_restores_persisted_fail_closed_state_across_restart() {
        let dir = std::env::temp_dir().join(format!(
            "claude-shield-gate-persist-{}",
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        let mut cfg = ShieldConfig::from_home(dir.clone());
        cfg.config_dir = dir.clone();
        let _ = fs::create_dir_all(&dir);
        let rt1 = GateRuntime::new_for_config(&cfg);
        assert!(rt1.fast_control().0.is_open());
        rt1.set_mode(GateMode::TrippedDrift, Some("ip_drift".to_string()));
        drop(rt1);
        let rt2 = GateRuntime::new_for_config(&cfg);
        assert_eq!(rt2.fast_control().0, GateMode::TrippedDrift);
        assert_eq!(rt2.current_reason().as_deref(), Some("ip_drift"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gate_cas_never_lets_concurrent_reload_resurrect_open_and_corrupt_state_fails_closed() {
        let rt = GateRuntime::new(17991, 7897, true);
        let reloader = {
            let rt = Arc::clone(&rt);
            std::thread::spawn(move || {
                for i in 0..20_000u32 {
                    rt.reload_policy(Some(7890 + (i % 7) as u16), Some(i % 2 == 0));
                }
            })
        };
        rt.set_mode(GateMode::TrippedDrift, Some("ip_drift".to_string()));
        let _ = reloader.join();
        let (mode, port, _) = rt.fast_control();
        assert_eq!(mode, GateMode::TrippedDrift);
        assert!((7890..7897).contains(&port));

        assert_eq!(GateMode::from_persisted("").0, GateMode::Open);
        assert_eq!(GateMode::from_persisted("open\n").0, GateMode::Open);
        let (m, r) = GateMode::from_persisted("\u{0}garbage");
        assert_eq!(m, GateMode::TrippedDrift);
        assert_eq!(r.as_deref(), Some("state_corrupt"));
    }
}
