//! In-process 0ms Fail-Closed Local Proxy Gate (`127.0.0.1:0`) for Mobile Aegis WebView.
//!
//! - Starts strictly FAIL-CLOSED in `GateMode::FrozenSleep("mobile_unverified")`.
//! - Reuses `gate_policy` (`GateMode`, `abort_tcp_stream`, telemetry firewall, host/self-loop
//!   validation, SOCKS5 parser, `write_all_or_cut`) and `http_single::relay_single_http_request`.
//! - `rebind_upstream(upstream, space_id)` atomically freezes the gate, fires a 0ms TCP RST cut
//!   across every live tunnel, swaps the upstream slot, and keeps the gate closed until the
//!   caller verifies the new space's exit and explicitly opens it.

use crate::gate_ipc::{enable_tcp_keepalive, GateAuditEntry};
use crate::gate_policy::{
    abort_tcp_stream, accept_error_backoff, extract_http_target_host_port, format_recent_audit,
    is_blocked_telemetry_host, is_self_loop_target, is_valid_proxy_host,
    parse_socks5_connect_request, sanitize_header_value, send_socks5_reply, write_all_or_cut,
    GateMode, RawAuditEntry,
};
use crate::http_single::{http_request_body_len, relay_single_http_request, single_request_payload};
use crate::mobile::upstream::{
    dial_mobile_upstream, is_private_or_local_destination, MobileUpstream,
};
#[cfg(test)]
use crate::mobile::upstream::dial_mobile_upstream_allow_local_for_test;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, Semaphore};

const MAX_HTTP_HEAD_BYTES: usize = 16 * 1024;
const MAX_AUDIT_ENTRIES: usize = 80;
const STATUS_AUDIT_RETURN_LIMIT: usize = 25;
const MAX_CONCURRENT_TUNNELS: usize = 256;
const COPY_BUF_SIZE: usize = 32 * 1024;
const CLIENT_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const HTTP_HEAD_DEADLINE: Duration = Duration::from_secs(10);
const UPSTREAM_WRITE_TIMEOUT: Duration = Duration::from_secs(8);

/// Process-wide strictly monotonic generation token across ALL gate instances, rebinds, trips,
/// and stops so a delayed verification bound to a replaced gate can never match a new gate.
static GLOBAL_GATE_GENERATION: AtomicU64 = AtomicU64::new(1);

#[inline]
fn next_gate_generation() -> u64 {
    GLOBAL_GATE_GENERATION.fetch_add(1, Ordering::AcqRel)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileGateStatus {
    pub running: bool,
    pub port: u16,
    pub mode: String,
    pub reason: Option<String>,
    pub active_space_id: String,
    pub upstream_kind: String,
    pub generation: u64,
    pub active_tunnels: usize,
    pub total_allowed: u64,
    pub blocked_telemetry: u64,
    pub blocked_fail_closed: u64,
    pub recent_audit: Vec<GateAuditEntry>,
}

impl MobileGateStatus {
    pub fn stopped() -> Self {
        Self {
            running: false,
            port: 0,
            mode: "stopped".to_string(),
            reason: None,
            active_space_id: String::new(),
            upstream_kind: "none".to_string(),
            generation: 0,
            active_tunnels: 0,
            total_allowed: 0,
            blocked_telemetry: 0,
            blocked_fail_closed: 0,
            recent_audit: Vec::new(),
        }
    }
}

pub struct MobileProxyGate {
    gate_port: u16,
    mode: AtomicU8,
    generation: AtomicU64,
    telemetry_block: AtomicBool,
    running: AtomicBool,
    #[cfg(test)]
    allow_local_dest_for_test: AtomicBool,
    reason: RwLock<Option<String>>,
    active_space_id: RwLock<String>,
    upstream: RwLock<MobileUpstream>,
    mode_write: Mutex<()>,
    cut_tx: watch::Sender<u64>,
    shutdown_tx: watch::Sender<bool>,
    active_tunnels: AtomicUsize,
    total_allowed: AtomicU64,
    blocked_telemetry: AtomicU64,
    blocked_fail_closed: AtomicU64,
    audit_log: Mutex<VecDeque<RawAuditEntry>>,
}

impl MobileProxyGate {
    /// Start an in-process 0ms fail-closed gate on `127.0.0.1:0` (ephemeral OS-assigned port).
    /// Always boots in `GateMode::FrozenSleep("mobile_unverified")` with a unique process-wide
    /// generation token (never reused across replacement gates).
    pub async fn start(
        space_id: String,
        upstream: MobileUpstream,
    ) -> Result<(Arc<Self>, tokio::task::JoinHandle<()>), String> {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .await
            .map_err(|e| format!("无法绑定本地移动端安全闸门端口: {}", e))?;
        let gate_port = listener
            .local_addr()
            .map_err(|e| format!("无法读取移动端闸门监听端口: {}", e))?
            .port();
        upstream.validate(gate_port)?;

        let (cut_tx, _) = watch::channel(0u64);
        let (shutdown_tx, _) = watch::channel(false);
        let gate = Arc::new(Self {
            gate_port,
            mode: AtomicU8::new(GateMode::FrozenSleep as u8),
            generation: AtomicU64::new(next_gate_generation()),
            telemetry_block: AtomicBool::new(true),
            running: AtomicBool::new(true),
            #[cfg(test)]
            allow_local_dest_for_test: AtomicBool::new(false),
            reason: RwLock::new(Some("mobile_unverified".to_string())),
            active_space_id: RwLock::new(space_id),
            upstream: RwLock::new(upstream),
            mode_write: Mutex::new(()),
            cut_tx,
            shutdown_tx,
            active_tunnels: AtomicUsize::new(0),
            total_allowed: AtomicU64::new(0),
            blocked_telemetry: AtomicU64::new(0),
            blocked_fail_closed: AtomicU64::new(0),
            audit_log: Mutex::new(VecDeque::with_capacity(MAX_AUDIT_ENTRIES)),
        });

        let gate_srv = Arc::clone(&gate);
        let handle = tokio::spawn(async move {
            run_accept_loop(listener, gate_srv).await;
        });
        Ok((gate, handle))
    }

    #[cfg(test)]
    pub(crate) fn set_allow_local_dest_for_test(&self, allow: bool) {
        self.allow_local_dest_for_test.store(allow, Ordering::Release);
    }

    pub fn port(&self) -> u16 {
        self.gate_port
    }

    #[inline]
    pub fn current_mode(&self) -> GateMode {
        GateMode::from_u8(self.mode.load(Ordering::Acquire))
    }

    #[inline]
    pub fn current_generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    pub fn current_reason(&self) -> Option<String> {
        self.reason.read().ok().and_then(|g| g.clone())
    }

    pub fn set_telemetry_block(&self, enabled: bool) {
        self.telemetry_block.store(enabled, Ordering::Release);
    }

    fn is_destination_blocked(&self, host: &str) -> bool {
        #[cfg(test)]
        if self.allow_local_dest_for_test.load(Ordering::Acquire) {
            return false;
        }
        is_private_or_local_destination(host)
    }

    async fn dial_upstream_for_gate(
        &self,
        upstream_cfg: &MobileUpstream,
        host: &str,
        port: u16,
    ) -> Result<(TcpStream, Vec<u8>), String> {
        #[cfg(test)]
        if self.allow_local_dest_for_test.load(Ordering::Acquire) {
            return dial_mobile_upstream_allow_local_for_test(
                upstream_cfg,
                host,
                port,
                self.gate_port,
            )
            .await;
        }
        dial_mobile_upstream(upstream_cfg, host, port, self.gate_port).await
    }

    /// Close/freeze/trip transition + 0ms TCP RST broadcast + generation increment so any
    /// in-flight probe started prior to this freeze cannot later reopen the gate.
    /// Rejects unguarded `GateMode::Open` — use `open_if_generation` or `set_mode_guarded`.
    pub fn set_mode(&self, next: GateMode, reason: Option<String>) {
        if next.is_open() {
            return;
        }
        let _ = self.set_mode_guarded(next, reason.as_deref(), None, None);
    }

    /// Generation-guarded mode transition:
    /// - When `mode == GateMode::Open`, REQUIRES `expected_generation` to match current generation
    ///   (and `expected_space_id` if provided); unguarded `Open` is rejected and gate stays closed.
    /// - Any non-open transition increments `generation` inside `mode_write` and fires 0ms TCP RST.
    pub fn set_mode_guarded(
        &self,
        mode: GateMode,
        reason: Option<&str>,
        expected_space_id: Option<&str>,
        expected_generation: Option<u64>,
    ) -> Result<MobileGateStatus, String> {
        let _guard = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        if mode.is_open() {
            if !self.running.load(Ordering::Acquire) {
                return Err("移动端安全闸门未运行，拒绝放行".to_string());
            }
            let Some(exp_gen) = expected_generation else {
                return Err("放行闸门必须提供已绑定的世代号（请使用 open_if_generation）".to_string());
            };
            let cur_gen = self.generation.load(Ordering::Acquire);
            if exp_gen == 0 || cur_gen != exp_gen {
                return Err("闸门世代已变化，拒绝用过期校验重新放行".to_string());
            }
            if let Some(exp_space) = expected_space_id {
                let cur_space = self
                    .active_space_id
                    .read()
                    .map(|s| s.clone())
                    .unwrap_or_default();
                if cur_space != exp_space.trim() {
                    return Err("闸门世代已变化，拒绝用过期校验重新放行".to_string());
                }
            }
        }
        let mut cur = self.mode.load(Ordering::Acquire);
        let prev = loop {
            match self.mode.compare_exchange_weak(
                cur,
                mode as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break GateMode::from_u8(cur),
                Err(actual) => cur = actual,
            }
        };
        if !mode.is_open() {
            self.generation.store(next_gate_generation(), Ordering::Release);
            self.cut_tx.send_modify(|gen| *gen = gen.wrapping_add(1));
        }
        let stored_reason = if mode.is_open() {
            None
        } else {
            reason.map(String::from)
        };
        if let Ok(mut g) = self.reason.write() {
            g.clone_from(&stored_reason);
        }
        crate::shield_events::record_gate_transition(
            prev.is_open(),
            mode.is_open(),
            stored_reason.as_deref(),
        );
        Ok(self.status())
    }

    /// Atomically open the gate ONLY if it is running AND `active_space_id` and `generation`
    /// still match the snapshot captured before the probe started. Otherwise stays closed.
    pub fn open_if_generation(
        &self,
        expected_space_id: &str,
        expected_generation: u64,
        reason: Option<&str>,
    ) -> Result<MobileGateStatus, String> {
        let trimmed = expected_space_id.trim();
        if trimmed.is_empty() {
            return Err("空间 ID 不能为空，拒绝放行".to_string());
        }
        self.set_mode_guarded(
            GateMode::Open,
            reason,
            Some(trimmed),
            Some(expected_generation),
        )
    }

    /// Atomically freeze the gate -> increment generation -> fire 0ms TCP RST on every active
    /// tunnel -> replace the upstream transport & active space id -> stay strictly frozen
    /// (`space_rebind_unverified`) until the caller verifies the new space's exit and explicitly
    /// calls `open_if_generation(new_space_id, new_generation, None)`.
    pub fn rebind_upstream(
        &self,
        upstream: MobileUpstream,
        space_id: String,
    ) -> Result<MobileGateStatus, String> {
        upstream.validate(self.gate_port)?;
        let _guard = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        let mut cur = self.mode.load(Ordering::Acquire);
        let prev = loop {
            match self.mode.compare_exchange_weak(
                cur,
                GateMode::FrozenSleep as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break GateMode::from_u8(cur),
                Err(actual) => cur = actual,
            }
        };
        self.generation.store(next_gate_generation(), Ordering::Release);
        self.cut_tx.send_modify(|gen| *gen = gen.wrapping_add(1));
        if let Ok(mut u) = self.upstream.write() {
            *u = upstream;
        }
        if let Ok(mut s) = self.active_space_id.write() {
            *s = space_id;
        }
        if let Ok(mut r) = self.reason.write() {
            *r = Some("space_rebind_unverified".to_string());
        }
        crate::shield_events::record_gate_transition(prev.is_open(), false, Some("space_switch"));
        Ok(self.status())
    }

    pub fn stop(&self) {
        let _guard = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        self.running.store(false, Ordering::Release);
        let _ = self.mode.swap(GateMode::Paused as u8, Ordering::AcqRel);
        self.generation.store(next_gate_generation(), Ordering::Release);
        self.cut_tx.send_modify(|gen| *gen = gen.wrapping_add(1));
        let _ = self.shutdown_tx.send(true);
    }

    pub fn status(&self) -> MobileGateStatus {
        let running = self.running.load(Ordering::Acquire);
        let mode = if running {
            self.current_mode().as_str().to_string()
        } else {
            "stopped".to_string()
        };
        let upstream_kind = self
            .upstream
            .read()
            .map(|u| u.kind_name().to_string())
            .unwrap_or_else(|_| "unknown".to_string());
        let active_space_id = self
            .active_space_id
            .read()
            .map(|s| s.clone())
            .unwrap_or_default();
        let recent_audit = self
            .audit_log
            .lock()
            .map(|q| format_recent_audit(&q, STATUS_AUDIT_RETURN_LIMIT))
            .unwrap_or_default();
        MobileGateStatus {
            running,
            port: self.gate_port,
            mode,
            reason: self.current_reason(),
            active_space_id,
            upstream_kind,
            generation: self.current_generation(),
            active_tunnels: self.active_tunnels.load(Ordering::Relaxed),
            total_allowed: self.total_allowed.load(Ordering::Relaxed),
            blocked_telemetry: self.blocked_telemetry.load(Ordering::Relaxed),
            blocked_fail_closed: self.blocked_fail_closed.load(Ordering::Relaxed),
            recent_audit,
        }
    }

    fn current_upstream(&self) -> MobileUpstream {
        self.upstream
            .read()
            .map(|u| u.clone())
            .unwrap_or(MobileUpstream::SystemTunDirect)
    }

    fn subscribe_cut(&self) -> watch::Receiver<u64> {
        self.cut_tx.subscribe()
    }

    fn record_audit(&self, host: &str, port: u16, proto: &'static str, action: &'static str) {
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
                proto,
                action,
            });
        }
    }

    fn finish_write_err(&self, cut: bool, client: TcpStream, upstream: TcpStream) {
        if cut {
            self.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
            abort_tcp_stream(client);
            abort_tcp_stream(upstream);
        }
    }
}

async fn run_accept_loop(listener: TcpListener, gate: Arc<MobileProxyGate>) {
    let sem = Arc::new(Semaphore::new(MAX_CONCURRENT_TUNNELS));
    let mut shutdown_rx = gate.shutdown_tx.subscribe();
    loop {
        if *shutdown_rx.borrow() || !gate.running.load(Ordering::Acquire) {
            break;
        }
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, _)) => {
                        if let Ok(permit) = Arc::clone(&sem).try_acquire_owned() {
                            let g = Arc::clone(&gate);
                            tokio::spawn(async move {
                                let _permit = permit;
                                dispatch_client(stream, g).await;
                            });
                        } else {
                            gate.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
                            abort_tcp_stream(stream);
                        }
                    }
                    Err(_) => accept_error_backoff().await,
                }
            }
        }
    }
    gate.running.store(false, Ordering::Release);
}

async fn dispatch_client(mut client: TcpStream, gate: Arc<MobileProxyGate>) {
    let _ = client.set_nodelay(true);
    enable_tcp_keepalive(&client);
    let mut first = [0u8; 2048];
    match tokio::time::timeout(CLIENT_HANDSHAKE_TIMEOUT, client.read(&mut first)).await {
        Ok(Ok(n)) if n > 0 && first[0] == 0x05 => handle_socks5(client, gate, &first[..n]).await,
        Ok(Ok(n)) if n > 0 => handle_http_proxy(client, gate, &first[..n]).await,
        _ => {}
    }
}

async fn relay_with_zero_ms_cut(
    gate: Arc<MobileProxyGate>,
    mut client: TcpStream,
    mut upstream: TcpStream,
    mut cut_rx: watch::Receiver<u64>,
    single_request_body: Option<u64>,
) {
    if !gate.current_mode().is_open() {
        abort_tcp_stream(client);
        abort_tcp_stream(upstream);
        return;
    }
    gate.active_tunnels.fetch_add(1, Ordering::Relaxed);
    let was_cut = if let Some(body) = single_request_body {
        relay_single_http_request(&mut client, &mut upstream, body, &mut cut_rx, COPY_BUF_SIZE).await
    } else {
        tokio::select! {
            biased;
            _ = cut_rx.changed() => true,
            _ = tokio::io::copy_bidirectional_with_sizes(&mut client, &mut upstream, COPY_BUF_SIZE, COPY_BUF_SIZE) => false,
        }
    };
    gate.active_tunnels.fetch_sub(1, Ordering::Relaxed);
    if was_cut {
        abort_tcp_stream(client);
        abort_tcp_stream(upstream);
    }
}

async fn handle_http_proxy(mut client: TcpStream, gate: Arc<MobileProxyGate>, first_bytes: &[u8]) {
    let mut head = Vec::with_capacity(first_bytes.len().max(512));
    head.extend_from_slice(first_bytes);
    let deadline = Instant::now() + HTTP_HEAD_DEADLINE;
    let mut chunk = [0u8; 1024];
    let mut scan_from = 0usize;
    let header_end = loop {
        if let Some(pos) = head[scan_from..].windows(4).position(|w| w == b"\r\n\r\n") {
            break scan_from + pos + 4;
        }
        scan_from = head.len().saturating_sub(3);
        if head.len() >= MAX_HTTP_HEAD_BYTES {
            let _ = client.write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\nConnection: close\r\n\r\n").await;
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
    let proto: &'static str = if method.eq_ignore_ascii_case("CONNECT") { "CONNECT" } else { "HTTP" };

    if !is_valid_proxy_host(&host)
        || is_self_loop_target(&host, port, gate.gate_port)
        || gate.is_destination_blocked(&host)
    {
        gate.record_audit(&host, port, proto, "blocked_invalid");
        let _ = client.write_all(b"HTTP/1.1 403 Forbidden\r\nX-Claude-Shield: invalid-target\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
        return;
    }

    let mut cut_rx = gate.subscribe_cut();
    let mode = gate.current_mode();
    if !mode.is_open() {
        gate.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
        gate.record_audit(&host, port, proto, mode.as_str());
        let why = sanitize_header_value(&gate.current_reason().unwrap_or_else(|| mode.as_str().to_string()));
        let resp = format!("HTTP/1.1 503 Service Unavailable\r\nX-Claude-Shield: {}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n", why);
        let _ = client.write_all(resp.as_bytes()).await;
        return;
    }
    if gate.telemetry_block.load(Ordering::Acquire) && is_blocked_telemetry_host(&host) {
        gate.blocked_telemetry.fetch_add(1, Ordering::Relaxed);
        gate.record_audit(&host, port, proto, "blocked_telemetry");
        let _ = client.write_all(b"HTTP/1.1 403 Forbidden\r\nX-Claude-Shield: telemetry-blocked\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
        return;
    }

    let upstream_cfg = gate.current_upstream();
    if method.eq_ignore_ascii_case("CONNECT") {
        let dial_res = tokio::select! {
            r = gate.dial_upstream_for_gate(&upstream_cfg, &host, port) => Some(r),
            _ = cut_rx.changed() => None,
        };
        match dial_res {
            None => {
                gate.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
                abort_tcp_stream(client);
            }
            Some(Ok((mut upstream, trailing))) => {
                if !gate.current_mode().is_open() {
                    gate.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
                    abort_tcp_stream(client);
                    abort_tcp_stream(upstream);
                    return;
                }
                enable_tcp_keepalive(&upstream);
                let ok_hdr = b"HTTP/1.1 200 Connection Established\r\n\r\n";
                let payload = if trailing.is_empty() {
                    ok_hdr.to_vec()
                } else {
                    let mut v = Vec::with_capacity(ok_hdr.len() + trailing.len());
                    v.extend_from_slice(ok_hdr);
                    v.extend_from_slice(&trailing);
                    v
                };
                if let Err(cut) = write_all_or_cut(&mut client, &payload, &mut cut_rx, CLIENT_HANDSHAKE_TIMEOUT).await {
                    gate.finish_write_err(cut, client, upstream);
                    return;
                }
                if head.len() > header_end {
                    if let Err(cut) = write_all_or_cut(&mut upstream, &head[header_end..], &mut cut_rx, UPSTREAM_WRITE_TIMEOUT).await {
                        gate.finish_write_err(cut, client, upstream);
                        return;
                    }
                }
                gate.total_allowed.fetch_add(1, Ordering::Relaxed);
                gate.record_audit(&host, port, "CONNECT", "allowed");
                relay_with_zero_ms_cut(gate, client, upstream, cut_rx, None).await;
            }
            Some(Err(_)) => {
                gate.record_audit(&host, port, "CONNECT", "upstream_error");
                let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nX-Claude-Shield: upstream-unreachable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
            }
        }
    } else {
        let Some(body_len) = http_request_body_len(&head_str) else {
            gate.record_audit(&host, port, "HTTP", "blocked_invalid");
            let _ = client.write_all(b"HTTP/1.1 501 Not Implemented\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
            return;
        };
        let dial_res = tokio::select! {
            r = gate.dial_upstream_for_gate(&upstream_cfg, &host, port) => Some(r),
            _ = cut_rx.changed() => None,
        };
        let mut upstream = match dial_res {
            None => {
                gate.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
                abort_tcp_stream(client);
                return;
            }
            Some(Ok((s, _))) => s,
            Some(Err(_)) => {
                gate.record_audit(&host, port, "HTTP", "upstream_error");
                let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nX-Claude-Shield: upstream-unreachable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
                return;
            }
        };
        if !gate.current_mode().is_open() {
            gate.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
            abort_tcp_stream(client);
            abort_tcp_stream(upstream);
            return;
        }
        enable_tcp_keepalive(&upstream);
        let (rewritten, body_left) = single_request_payload(&head, header_end, body_len);
        if let Err(cut) = write_all_or_cut(&mut upstream, &rewritten, &mut cut_rx, UPSTREAM_WRITE_TIMEOUT).await {
            if !cut {
                gate.record_audit(&host, port, "HTTP", "upstream_error");
            }
            gate.finish_write_err(cut, client, upstream);
            return;
        }
        gate.total_allowed.fetch_add(1, Ordering::Relaxed);
        gate.record_audit(&host, port, "HTTP", "allowed");
        relay_with_zero_ms_cut(gate, client, upstream, cut_rx, Some(body_left)).await;
    }
}

async fn handle_socks5(mut client: TcpStream, gate: Arc<MobileProxyGate>, first_bytes: &[u8]) {
    let deadline = Instant::now() + CLIENT_HANDSHAKE_TIMEOUT;
    let Some((host, port, client_trailing)) =
        parse_socks5_connect_request(&mut client, first_bytes, deadline).await
    else {
        return;
    };
    if !is_valid_proxy_host(&host)
        || is_self_loop_target(&host, port, gate.gate_port)
        || gate.is_destination_blocked(&host)
    {
        gate.record_audit(&host, port, "SOCKS5", "blocked_invalid");
        send_socks5_reply(&mut client, 0x02).await;
        return;
    }

    let mut cut_rx = gate.subscribe_cut();
    let mode = gate.current_mode();
    if !mode.is_open() {
        gate.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
        gate.record_audit(&host, port, "SOCKS5", mode.as_str());
        send_socks5_reply(&mut client, 0x02).await;
        return;
    }
    if gate.telemetry_block.load(Ordering::Acquire) && is_blocked_telemetry_host(&host) {
        gate.blocked_telemetry.fetch_add(1, Ordering::Relaxed);
        gate.record_audit(&host, port, "SOCKS5", "blocked_telemetry");
        send_socks5_reply(&mut client, 0x02).await;
        return;
    }

    let upstream_cfg = gate.current_upstream();
    let dial_res = tokio::select! {
        r = gate.dial_upstream_for_gate(&upstream_cfg, &host, port) => Some(r),
        _ = cut_rx.changed() => None,
    };
    match dial_res {
        None => {
            gate.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
            abort_tcp_stream(client);
        }
        Some(Ok((mut upstream, trailing))) => {
            if !gate.current_mode().is_open() {
                gate.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
                abort_tcp_stream(client);
                abort_tcp_stream(upstream);
                return;
            }
            enable_tcp_keepalive(&upstream);
            let mut reply = Vec::with_capacity(10 + trailing.len());
            reply.extend_from_slice(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0]);
            reply.extend_from_slice(&trailing);
            if let Err(cut) = write_all_or_cut(&mut client, &reply, &mut cut_rx, CLIENT_HANDSHAKE_TIMEOUT).await {
                gate.finish_write_err(cut, client, upstream);
                return;
            }
            if !client_trailing.is_empty() {
                if let Err(cut) = write_all_or_cut(&mut upstream, &client_trailing, &mut cut_rx, UPSTREAM_WRITE_TIMEOUT).await {
                    gate.finish_write_err(cut, client, upstream);
                    return;
                }
            }
            gate.total_allowed.fetch_add(1, Ordering::Relaxed);
            gate.record_audit(&host, port, "SOCKS5", "allowed");
            relay_with_zero_ms_cut(gate, client, upstream, cut_rx, None).await;
        }
        Some(Err(_)) => {
            gate.record_audit(&host, port, "SOCKS5", "upstream_error");
            send_socks5_reply(&mut client, 0x04).await;
        }
    }
}

#[cfg(test)]
#[path = "gate_tests.rs"]
mod tests;
