use crate::config::ShieldConfig;
use crate::http_single::{http_request_body_len, relay_single_http_request, single_request_payload};
use crate::gate_ipc::{
    enable_tcp_keepalive, GateControlRequest, GateControlResponse, ModePersistWorker,
    ProxyGateStatus,
};
pub use crate::gate_policy::GateMode;
use crate::gate_policy::{
    abort_tcp_stream, accept_error_backoff, dial_upstream_connect, extract_http_target_host_port, format_mode_state_line,
    format_recent_audit, is_blocked_telemetry_host, is_self_loop_target, is_valid_proxy_host,
    pack_ctrl, parse_socks5_connect_request, persist_mode_atomic,
    sanitize_header_value, send_socks5_reply, unpack_ctrl,
    write_all_or_cut, RawAuditEntry,
};
use std::collections::VecDeque;
use std::fs;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
#[cfg(unix)] use tokio::net::{UnixListener as ControlListener, UnixStream as ControlStream};
#[cfg(windows)] use crate::platform::windows::ipc_win::{ControlListener, ControlStream};
use tokio::sync::{watch, Notify, Semaphore};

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

pub struct GateRuntime {
    gate_port: u16,
    packed_ctrl: AtomicU64,
    reason: RwLock<Option<String>>,
    mode_state_path: Option<PathBuf>,
    /// Serialises `set_mode` (CAS + reason + disk) so disk order == memory order; hot path stays lock-free.
    mode_write: Mutex<()>,
    persist_worker: Mutex<Option<ModePersistWorker>>,
    cut_tx: watch::Sender<u64>,
    shutdown_tx: watch::Sender<bool>,
    event_notify: Arc<Notify>,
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
        let boot_uuid = crate::pf_guard::current_boot_session_uuid();
        let (mode, reason) = match fs::read_to_string(&state_path) {
            Ok(raw) => GateMode::from_persisted_for_boot(&raw, &boot_uuid),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                (GateMode::FrozenSleep, Some("boot_unverified".to_string()))
            }
            Err(_) => (GateMode::TrippedDrift, Some("state_corrupt".to_string())),
        };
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
            mode_write: Mutex::new(()),
            persist_worker: Mutex::new(None),
            cut_tx,
            shutdown_tx,
            event_notify: Arc::new(Notify::new()),
            active_tunnels: AtomicUsize::new(0),
            total_allowed: AtomicU64::new(0),
            blocked_telemetry: AtomicU64::new(0),
            blocked_fail_closed: AtomicU64::new(0),
            audit_log: Mutex::new(VecDeque::with_capacity(MAX_AUDIT_ENTRIES)),
        })
    }

    /// Lock-free, allocation-free hot-path control snapshot.
    #[inline]
    pub(crate) fn fast_control(&self) -> (GateMode, u16, bool) {
        unpack_ctrl(self.packed_ctrl.load(Ordering::Acquire))
    }

    pub(crate) fn current_reason(&self) -> Option<String> {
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
        let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        let prev = self.update_ctrl(|_, up, tb| (mode, up, tb));
        if !mode.is_open() {
            self.cut_tx.send_modify(|gen| *gen = gen.wrapping_add(1));
        }
        let stored_reason = if mode.is_open() { None } else { reason };
        if let Ok(mut g) = self.reason.write() {
            g.clone_from(&stored_reason);
        }
        if let Some(ref path) = self.mode_state_path {
            let boot = crate::pf_guard::current_boot_session_uuid();
            let line = format_mode_state_line(&boot, mode, stored_reason.as_deref());
            let _ = persist_mode_atomic(path, line.as_bytes());
            if !mode.is_open() {
                if let Some(dir) = path.parent() {
                    let _ = fs::remove_file(dir.join("verified_exit_lease.json"));
                }
            }
        }
        crate::shield_events::record_gate_transition(prev.is_open(), mode.is_open(), stored_reason.as_deref());
        self.event_notify.notify_one();
    }

    pub fn reload_policy(&self, upstream_port: Option<u16>, telemetry_block: Option<bool>) {
        let gate_port = self.gate_port;
        let _ = self.update_ctrl(|mode, cur_up, cur_tb| {
            let next_up = upstream_port.filter(|&p| p > 0 && p != gate_port).unwrap_or(cur_up);
            (mode, next_up, telemetry_block.unwrap_or(cur_tb))
        });
    }

    /// Async mode transition for the single-threaded gate reactor: publishes CAS + broadcasts
    /// 0ms TCP RST, yields so live tunnels abort immediately, then awaits FIFO off-thread `fsync`.
    pub async fn set_mode_async(&self, mode: GateMode, reason: Option<String>) -> std::io::Result<()> {
        let rx = {
            let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
            let prev = self.update_ctrl(|_, up, tb| (mode, up, tb));
            if !mode.is_open() {
                self.cut_tx.send_modify(|gen| *gen = gen.wrapping_add(1));
            }
            let stored_reason = if mode.is_open() { None } else { reason };
            if let Ok(mut g) = self.reason.write() { g.clone_from(&stored_reason); }
            crate::shield_events::record_gate_transition(prev.is_open(), mode.is_open(), stored_reason.as_deref());
            self.event_notify.notify_one();
            self.mode_state_path.as_ref().map(|path| {
                let boot = crate::pf_guard::current_boot_session_uuid();
                let bytes = format_mode_state_line(&boot, mode, stored_reason.as_deref()).into_bytes();
                ModePersistWorker::enqueue_or_sync(&self.persist_worker, path, bytes, !mode.is_open())
            })
        };
        if !mode.is_open() {
            tokio::task::yield_now().await;
        }
        if let Some(rx) = rx {
            rx.await.map_err(std::io::Error::other)??;
        }
        Ok(())
    }

    pub(crate) fn event_notify(&self) -> Arc<Notify> { Arc::clone(&self.event_notify) }

    #[inline]
    fn inc_fail_closed(&self) { self.blocked_fail_closed.fetch_add(1, Ordering::Relaxed); self.event_notify.notify_one(); }

    #[inline]
    fn inc_telemetry_blocked(&self) { self.blocked_telemetry.fetch_add(1, Ordering::Relaxed); self.event_notify.notify_one(); }

    /// Tear down live tunnels immediately without overwriting `gate_mode.state` with `paused:shutdown`
    /// (which would permanently lock out the gate on next restart since radar never auto-opens `Paused`).
    pub fn trigger_shutdown(&self) {
        let _ = self.update_ctrl(|_, up, tb| (GateMode::Paused, up, tb));
        self.cut_tx.send_modify(|gen| *gen = gen.wrapping_add(1));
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
        self.build_status(true)
    }

    pub fn status_brief(&self) -> ProxyGateStatus {
        self.build_status(false)
    }

    fn build_status(&self, include_audit: bool) -> ProxyGateStatus {
        let (mode, upstream_port, telemetry_block_enabled) = self.fast_control();
        let reason = self.current_reason();
        let recent_audit = if include_audit {
            self.audit_log
                .lock()
                .map(|q| format_recent_audit(&q, STATUS_AUDIT_RETURN_LIMIT))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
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

    fn finish_write_err(&self, cut: bool, client: TcpStream, upstream: TcpStream) {
        if cut {
            self.inc_fail_closed();
            abort_tcp_stream(client);
            abort_tcp_stream(upstream);
        }
    }
}

async fn relay_with_zero_ms_cut(
    rt: Arc<GateRuntime>,
    mut client: TcpStream,
    mut upstream: TcpStream,
    mut cut_rx: watch::Receiver<u64>,
    single_request_body: Option<u64>,
) {
    if !rt.fast_control().0.is_open() {
        abort_tcp_stream(client);
        abort_tcp_stream(upstream);
        return;
    }

    rt.active_tunnels.fetch_add(1, Ordering::Relaxed);
    let was_cut = if let Some(body) = single_request_body {
        relay_single_http_request(&mut client, &mut upstream, body, &mut cut_rx, COPY_BUF_SIZE).await
    } else {
        tokio::select! {
            biased;
            _ = cut_rx.changed() => true,
            _ = tokio::io::copy_bidirectional_with_sizes(&mut client, &mut upstream, COPY_BUF_SIZE, COPY_BUF_SIZE) => false,
        }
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
            let _ = client.write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\nConnection: close\r\n\r\n").await;
            return;
        }
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() { return; }
        let n = match tokio::time::timeout(rem, client.read(&mut chunk)).await {
            Ok(Ok(n)) if n > 0 => n,
            _ => return,
        };
        head.extend_from_slice(&chunk[..n]);
    };

    let head_str = String::from_utf8_lossy(&head[..header_end]);
    let first_line = head_str.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    if method.is_empty() || target.is_empty() {
        let _ = client.write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n").await;
        return;
    }

    let (host, port) = extract_http_target_host_port(method, target, &head_str);
    let protocol: &'static str = if method.eq_ignore_ascii_case("CONNECT") { "CONNECT" } else { "HTTP" };

    if !is_valid_proxy_host(&host) || is_self_loop_target(&host, port, rt.gate_port) {
        rt.record_audit(&host, port, protocol, "blocked_invalid");
        let _ = client.write_all(b"HTTP/1.1 403 Forbidden\r\nX-Claude-Shield: invalid-target\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
        return;
    }

    let mut cut_rx = rt.subscribe_cut();
    let (mode, upstream_port, telemetry_block) = rt.fast_control();
    if !mode.is_open() {
        rt.inc_fail_closed();
        rt.record_audit(&host, port, protocol, mode.as_str());
        let why = sanitize_header_value(&rt.current_reason().unwrap_or_else(|| mode.as_str().to_string()));
        let resp = format!("HTTP/1.1 503 Service Unavailable\r\nX-Claude-Shield: {}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n", why);
        let _ = client.write_all(resp.as_bytes()).await;
        return;
    }

    if telemetry_block && is_blocked_telemetry_host(&host) {
        rt.inc_telemetry_blocked();
        rt.record_audit(&host, port, protocol, "blocked_telemetry");
        let _ = client.write_all(b"HTTP/1.1 403 Forbidden\r\nX-Claude-Shield: telemetry-blocked\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
        return;
    }

    if method.eq_ignore_ascii_case("CONNECT") {
        let dial_res = tokio::select! {
            r = dial_upstream_connect(upstream_port, &host, port) => Some(r),
            _ = cut_rx.changed() => None,
        };
        match dial_res {
            None => {
                rt.inc_fail_closed();
                abort_tcp_stream(client);
            }
            Some(Ok((mut upstream, trailing))) => {
                if !rt.fast_control().0.is_open() {
                    rt.inc_fail_closed();
                    abort_tcp_stream(client);
                    abort_tcp_stream(upstream);
                    return;
                }
                enable_tcp_keepalive(&upstream);
                let ok_hdr = b"HTTP/1.1 200 Connection Established\r\n\r\n";
                let write_client = if trailing.is_empty() {
                    write_all_or_cut(&mut client, ok_hdr, &mut cut_rx, CLIENT_HANDSHAKE_TIMEOUT).await
                } else {
                    let mut combined = Vec::with_capacity(ok_hdr.len() + trailing.len());
                    combined.extend_from_slice(ok_hdr);
                    combined.extend_from_slice(&trailing);
                    write_all_or_cut(&mut client, &combined, &mut cut_rx, CLIENT_HANDSHAKE_TIMEOUT).await
                };
                if let Err(cut) = write_client {
                    rt.finish_write_err(cut, client, upstream);
                    return;
                }
                if head.len() > header_end {
                    if let Err(cut) = write_all_or_cut(&mut upstream, &head[header_end..], &mut cut_rx, UPSTREAM_CONNECT_TIMEOUT).await {
                        rt.finish_write_err(cut, client, upstream);
                        return;
                    }
                }
                rt.total_allowed.fetch_add(1, Ordering::Relaxed);
                rt.record_audit(&host, port, "CONNECT", "allowed");
                relay_with_zero_ms_cut(rt, client, upstream, cut_rx, None).await;
            }
            Some(Err(_)) => {
                rt.record_audit(&host, port, "CONNECT", "upstream_error");
                let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nX-Claude-Shield: upstream-unreachable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
            }
        }
    } else {
        let Some(body_len) = http_request_body_len(&head_str) else {
            rt.record_audit(&host, port, "HTTP", "blocked_invalid");
            let _ = client.write_all(b"HTTP/1.1 501 Not Implemented\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
            return;
        };
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, upstream_port));
        let connect_res = tokio::select! {
            r = tokio::time::timeout(UPSTREAM_CONNECT_TIMEOUT, TcpStream::connect(addr)) => Some(r),
            _ = cut_rx.changed() => None,
        };
        let mut upstream = match connect_res {
            None => { rt.inc_fail_closed(); abort_tcp_stream(client); return; }
            Some(Ok(Ok(s))) => s,
            _ => {
                rt.record_audit(&host, port, "HTTP", "upstream_error");
                let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nX-Claude-Shield: upstream-unreachable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
                return;
            }
        };
        if !rt.fast_control().0.is_open() {
            rt.inc_fail_closed();
            abort_tcp_stream(client);
            abort_tcp_stream(upstream);
            return;
        }
        let _ = upstream.set_nodelay(true);
        enable_tcp_keepalive(&upstream);
        let (rewritten, body_left) = single_request_payload(&head, header_end, body_len);
        if let Err(cut) = write_all_or_cut(&mut upstream, &rewritten, &mut cut_rx, UPSTREAM_CONNECT_TIMEOUT).await {
            if !cut {
                rt.record_audit(&host, port, "HTTP", "upstream_error");
            }
            rt.finish_write_err(cut, client, upstream);
            return;
        }
        rt.total_allowed.fetch_add(1, Ordering::Relaxed);
        rt.record_audit(&host, port, "HTTP", "allowed");
        relay_with_zero_ms_cut(rt, client, upstream, cut_rx, Some(body_left)).await;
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
        rt.inc_fail_closed();
        rt.record_audit(&host, port, "SOCKS5", mode.as_str());
        send_socks5_reply(&mut client, 0x02).await;
        return;
    }
    if telemetry_block && is_blocked_telemetry_host(&host) {
        rt.inc_telemetry_blocked();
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
            rt.inc_fail_closed();
            abort_tcp_stream(client);
        }
        Some(Ok((mut upstream, trailing))) => {
            if !rt.fast_control().0.is_open() {
                rt.inc_fail_closed();
                abort_tcp_stream(client);
                abort_tcp_stream(upstream);
                return;
            }
            enable_tcp_keepalive(&upstream);
            let mut reply = Vec::with_capacity(10 + trailing.len());
            reply.extend_from_slice(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0]);
            reply.extend_from_slice(&trailing);
            if let Err(cut) = write_all_or_cut(&mut client, &reply, &mut cut_rx, CLIENT_HANDSHAKE_TIMEOUT).await {
                rt.finish_write_err(cut, client, upstream);
                return;
            }
            if !client_trailing.is_empty() {
                if let Err(cut) = write_all_or_cut(&mut upstream, &client_trailing, &mut cut_rx, UPSTREAM_CONNECT_TIMEOUT).await {
                    rt.finish_write_err(cut, client, upstream);
                    return;
                }
            }
            rt.total_allowed.fetch_add(1, Ordering::Relaxed);
            rt.record_audit(&host, port, "SOCKS5", "allowed");
            relay_with_zero_ms_cut(rt, client, upstream, cut_rx, None).await;
        }
        Some(Err(_)) => {
            rt.record_audit(&host, port, "SOCKS5", "upstream_error");
            send_socks5_reply(&mut client, 0x04).await;
        }
    }
}

async fn dispatch_client(mut client: TcpStream, rt: Arc<GateRuntime>) {
    let _ = client.set_nodelay(true);
    enable_tcp_keepalive(&client);
    let mut first = [0u8; 2048];
    match tokio::time::timeout(CLIENT_HANDSHAKE_TIMEOUT, client.read(&mut first)).await {
        Ok(Ok(n)) if n > 0 && first[0] == 0x05 => handle_socks5(client, rt, &first[..n]).await,
        Ok(Ok(n)) if n > 0 => handle_http_proxy(client, rt, &first[..n]).await,
        _ => {}
    }
}

async fn handle_ipc_client(stream: ControlStream, rt: Arc<GateRuntime>) {
    #[cfg(unix)]
    if !crate::gate_policy::verify_ipc_peer_uid(&stream) {
        return;
    }
    let (read_half, mut write_half) = tokio::io::split(stream);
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
            let brief = req.cmd == "status_brief";
            let mut persisted = Ok(());
            match req.cmd.as_str() {
                "status" | "status_brief" => {}
                "freeze" | "freeze_sleep" => persisted = rt.set_mode_async(GateMode::FrozenSleep, Some(req.reason.unwrap_or_else(|| "system_sleep".to_string()))).await,
                "trip" | "trip_drift" => persisted = rt.set_mode_async(GateMode::TrippedDrift, Some(req.reason.unwrap_or_else(|| "ip_drift".to_string()))).await,
                "pause" => persisted = rt.set_mode_async(GateMode::Paused, Some(req.reason.unwrap_or_else(|| "manual_pause".to_string()))).await,
                "open" | "resume" => {
                    rt.reload_policy(req.upstream_port, req.telemetry_block_enabled);
                    persisted = rt.set_mode_async(GateMode::Open, None).await;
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
            if let Err(e) = persisted {
                ok = false;
                err = Some(format!("断线保护状态已切换，但本地状态未完整保存：{}", e));
            }
            GateControlResponse {
                ok,
                error: err,
                status: if brief { rt.status_brief() } else { rt.status() },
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
    ipc_listener: ControlListener,
    socket_path: &Path,
    rt: Arc<GateRuntime>,
) {
    #[cfg(unix)] let sock_ino = {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(socket_path).ok().map(|m| (m.dev(), m.ino()))
    };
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
                        rt.inc_fail_closed();
                        abort_tcp_stream(stream);
                    }
                } else {
                    accept_error_backoff().await;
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
                } else {
                    accept_error_backoff().await;
                }
            }
        }
    }
    #[cfg(windows)] let _ = socket_path;
    #[cfg(unix)] if let Some(bound_id) = sock_ino {
        use std::os::unix::fs::MetadataExt;
        let cur_id = fs::metadata(socket_path).ok().map(|m| (m.dev(), m.ino()));
        if cur_id == Some(bound_id) {
            let _ = fs::remove_file(socket_path);
        }
    }
}

pub async fn run_gate_daemon(cfg: &ShieldConfig) -> Result<(), String> {
    let _ = fs::create_dir_all(&cfg.config_dir);
    crate::platform::set_file_private_mode(&cfg.config_dir, 0o700);
    let bind_addr = SocketAddr::from((Ipv4Addr::LOCALHOST, cfg.gate_port));
    let tcp_listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|e| format!("无法绑定本地保护端口 127.0.0.1:{}: {}", cfg.gate_port, e))?;

    let sock_path = cfg.gate_socket_path();
    #[cfg(unix)] if sock_path.exists() {
        let _ = fs::remove_file(&sock_path);
    }
    let ipc_listener = ControlListener::bind(&sock_path)
        .map_err(|e| format!("无法创建控制套接字 {}: {}", sock_path.display(), e))?;
    #[cfg(unix)] crate::platform::set_file_private_mode(&sock_path, 0o600);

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

    async fn spawn_gate_for_test(tag: &str) -> (u16, Arc<GateRuntime>, tokio::task::JoinHandle<()>) {
        let upstream_port = spawn_mock_upstream_proxy().await;
        let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gate_port = tcp_listener.local_addr().unwrap().port();
        let sock_path = unique_sock(tag);
        let ipc_listener = ControlListener::bind(&sock_path).unwrap();
        let rt = GateRuntime::new(gate_port, upstream_port, true);
        let rt_srv = Arc::clone(&rt);
        let srv = tokio::spawn(async move {
            run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &sock_path, rt_srv).await;
        });
        (gate_port, rt, srv)
    }

    #[tokio::test]
    async fn http_connect_tunnel_forwards_blocks_telemetry_and_cuts_in_zero_ms() {
        let (gate_port, rt, srv) = spawn_gate_for_test("connect").await;

        let mut t = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        t.write_all(b"CONNECT statsig.anthropic.com:443 HTTP/1.1\r\nHost: statsig.anthropic.com:443\r\n\r\n").await.unwrap();
        let mut resp = [0u8; 256];
        let n = t.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("403 Forbidden"));

        let mut lp = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        let req = format!("CONNECT 127.0.0.1:{} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n", gate_port, gate_port);
        lp.write_all(req.as_bytes()).await.unwrap();
        let n = lp.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("403 Forbidden"));

        let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        c.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n").await.unwrap();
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
        let (gate_port, rt, srv) = spawn_gate_for_test("socks5").await;
        let (mut mrep, mut srep) = ([0u8; 2], [0u8; 10]);

        let mut bad = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        bad.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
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
}
