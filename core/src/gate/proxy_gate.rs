use crate::config::ShieldConfig;
#[path = "gate_transition.rs"]
mod transition;
use crate::http_single::{await_first_reply, http_request_body_len, read_http_head, relay_until_cut, single_request_payload, FirstReply, HttpHead, RelayOutcome};
use crate::gate_ipc::{
    enable_tcp_keepalive, GateControlRequest, GateControlResponse, ModePersistWorker,
    ProxyGateStatus,
};
pub use crate::gate_policy::GateMode;
use crate::gate_policy::{
    abort_tcp_stream, dial_upstream_connect, extract_http_target_host_port, format_mode_state_line,
    format_recent_audit, push_audit, is_blocked_telemetry_host, is_claude_service_host, is_forbidden_local_target, is_valid_proxy_host,
    pack_ctrl, parse_socks5_connect_request, persist_mode_atomic,
    sanitize_header_value, send_socks5_reply, unpack_ctrl,
    write_all_or_cut, RawAuditEntry,
};
use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
#[cfg(unix)] use tokio::net::UnixStream as ControlStream;
#[cfg(windows)] use crate::platform::windows::ipc_win::ControlStream;
use tokio::sync::{watch, Notify, Semaphore};

const MAX_HTTP_HEAD_BYTES: usize = 16 * 1024;
const MAX_IPC_LINE_BYTES: usize = 8 * 1024;
const MAX_AUDIT_ENTRIES: usize = 120;
const STATUS_AUDIT_RETURN_LIMIT: usize = 30;
pub(crate) const MAX_CONCURRENT_TUNNELS: usize = 512;
pub(crate) const MAX_CONCURRENT_IPC: usize = 32;
const MAX_CONCURRENT_PEER_LOOKUPS: usize = 4;
/// Aligned with TLS 1.3 max record size (16 KiB) for low per-tunnel RAM and tight L1/L2 cache locality on real-time WS frames.
const COPY_BUF_SIZE: usize = 16 * 1024;
const UPSTREAM_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const CLIENT_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const HTTP_HEAD_DEADLINE: Duration = Duration::from_secs(10);

const IPC_WRITE_TIMEOUT: Duration = Duration::from_secs(2);
const ERROR_REPLY_TIMEOUT: Duration = Duration::from_secs(2);

async fn write_error_reply(client: &mut TcpStream, bytes: &[u8]) {
    let _ = tokio::time::timeout(ERROR_REPLY_TIMEOUT, client.write_all(bytes)).await;
}

pub struct GateRuntime {
    gate_port: u16,
    packed_ctrl: AtomicU64,
    mode_seq: AtomicU64,
    reason: RwLock<Option<String>>,
    observed_exit_ip: RwLock<Option<String>>,
    mode_state_path: Option<PathBuf>,
    mode_write: Mutex<()>,
    persist_worker: Mutex<Option<ModePersistWorker>>,
    cut_tx: watch::Sender<u64>,
    pub(crate) shutdown_tx: watch::Sender<bool>,
    event_notify: Arc<Notify>,
    supervisor_wake: Arc<Notify>,
    active_tunnels: AtomicUsize,
    total_allowed: AtomicU64,
    blocked_telemetry: AtomicU64,
    blocked_fail_closed: AtomicU64,
    upstream_errors: AtomicU64,
    upstream_failing: AtomicBool,
    signal_tx: watch::Sender<u64>,
    watchers: AtomicUsize,
    audit_log: Mutex<VecDeque<RawAuditEntry>>,
    audit_ring: Arc<crate::gate_audit::GateAuditRing>,
    verified_route: RwLock<Option<crate::gate_supervisor::VerifiedRoute>>,
    verifier: RwLock<Option<Arc<crate::gate_supervisor::GateVerifierConfig>>>,
    peer_lookup_sem: Arc<Semaphore>,
    pre_connect_lock: tokio::sync::Mutex<Option<(u64, std::time::Instant)>>,
    anomaly: crate::gate_sentinel::UpstreamAnomalyTracker,
    flap_guard: crate::gate_sentinel::FlapGuard,
}

impl GateRuntime {
    pub fn new(gate_port: u16, upstream_port: u16, telemetry_block_enabled: bool) -> Arc<Self> {
        Self::new_with_state(gate_port, upstream_port, telemetry_block_enabled, GateMode::Open, None, None)
    }

    pub fn new_for_config(cfg: &ShieldConfig) -> Arc<Self> {
        let state_path = cfg.config_dir.join("gate_mode.state");
        let boot_uuid = crate::pf_guard::current_boot_session_uuid();
        let (mode, reason) = match crate::fs_atomic::read_bounded_regular_file_io(&state_path, 8192).and_then(|b| String::from_utf8(b).map_err(std::io::Error::other)) {
            Ok(raw) => GateMode::from_persisted_for_boot(&raw, &boot_uuid),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (GateMode::FrozenSleep, Some("boot_unverified".to_string())),
            Err(_) => (GateMode::TrippedDrift, Some("state_corrupt".to_string())),
        };
        let (mode, reason) = if cfg.proxy_port == 0 && mode.is_open() { (GateMode::FrozenSleep, Some("exit_verifying".into())) } else { (mode, reason) };
        Self::new_with_state(cfg.gate_port, cfg.proxy_port, cfg.gate_block_telemetry, mode, reason, Some(state_path))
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
        let (signal_tx, _) = watch::channel(0u64);
        Arc::new(Self {
            gate_port,
            packed_ctrl: AtomicU64::new(pack_ctrl(initial_mode, upstream_port, telemetry_block_enabled)),
            mode_seq: AtomicU64::new(0),
            reason: RwLock::new(initial_reason),
            observed_exit_ip: RwLock::new(None),
            mode_state_path,
            mode_write: Mutex::new(()),
            persist_worker: Mutex::new(None),
            cut_tx,
            shutdown_tx,
            event_notify: Arc::new(Notify::new()),
            supervisor_wake: Arc::new(Notify::new()),
            active_tunnels: AtomicUsize::new(0),
            total_allowed: AtomicU64::new(0),
            blocked_telemetry: AtomicU64::new(0),
            blocked_fail_closed: AtomicU64::new(0),
            upstream_errors: AtomicU64::new(0),
            upstream_failing: AtomicBool::new(false),
            signal_tx,
            watchers: AtomicUsize::new(0),
            audit_log: Mutex::new(VecDeque::with_capacity(MAX_AUDIT_ENTRIES)),
            audit_ring: Arc::new(crate::gate_audit::GateAuditRing::new()),
            verified_route: RwLock::new(None),
            verifier: RwLock::new(None),
            peer_lookup_sem: Arc::new(Semaphore::new(MAX_CONCURRENT_PEER_LOOKUPS)),
            pre_connect_lock: tokio::sync::Mutex::new(None),
            anomaly: crate::gate_sentinel::UpstreamAnomalyTracker::new(),
            flap_guard: crate::gate_sentinel::FlapGuard::new(),
        })
    }

    pub fn gate_port(&self) -> u16 { self.gate_port }
    pub fn audit_ring(&self) -> &Arc<crate::gate_audit::GateAuditRing> { &self.audit_ring }
    pub fn set_verifier(&self, v: Arc<crate::gate_supervisor::GateVerifierConfig>) {
        // A persisted Open describes the previous process, not the current network.
        if self.mode_state_path.is_some() && self.fast_control().0.is_open() {
            self.set_mode(GateMode::FrozenSleep, Some("exit_verifying".into()));
        }
        if let Ok(mut g) = self.verifier.write() { *g = Some(v); }
    }
    pub(crate) fn verifier(&self) -> Option<Arc<crate::gate_supervisor::GateVerifierConfig>> {
        self.verifier.read().ok().and_then(|g| g.clone())
    }
    pub(crate) fn current_mode_seq(&self) -> u64 { self.mode_seq.load(Ordering::Acquire) }
    pub(crate) fn supervisor_wake(&self) -> Arc<Notify> { Arc::clone(&self.supervisor_wake) }
    pub(crate) fn peer_lookup_sem(&self) -> &Arc<Semaphore> { &self.peer_lookup_sem }
    pub(crate) fn pre_connect_lock(&self) -> &tokio::sync::Mutex<Option<(u64, std::time::Instant)>> { &self.pre_connect_lock }
    pub fn anomaly(&self) -> &crate::gate_sentinel::UpstreamAnomalyTracker { &self.anomaly }
    pub(crate) fn flap_guard(&self) -> &crate::gate_sentinel::FlapGuard { &self.flap_guard }

    #[inline]
    pub(crate) fn fast_control(&self) -> (GateMode, u16, bool) {
        unpack_ctrl(self.packed_ctrl.load(Ordering::Acquire))
    }

    pub(crate) fn current_reason(&self) -> Option<String> {
        self.reason.read().ok().and_then(|g| g.clone())
    }

    pub(crate) fn current_observed_exit_ip(&self) -> Option<String> {
        self.observed_exit_ip.read().ok().and_then(|g| g.clone())
    }

    /// Update the latest observed exit IP while closed, pushing over `watch` only when it changes.
    pub(crate) fn set_observed_exit_ip_if_closed(&self, seq: u64, observed: Option<String>) {
        let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        if self.current_mode_seq() != seq || self.fast_control().0.is_open() {
            return;
        }
        let changed = self.observed_exit_ip.write().map(|mut g| {
            if *g == observed { false } else { *g = observed; true }
        }).unwrap_or(false);
        if changed {
            self.bump_signal();
        }
    }

    #[inline]
    fn update_ctrl(&self, f: impl Fn(GateMode, u16, bool) -> (GateMode, u16, bool)) -> (GateMode, u16, bool) {
        let mut cur = self.packed_ctrl.load(Ordering::Acquire);
        loop {
            let (m, up, tb) = unpack_ctrl(cur);
            let (nm, nup, ntb) = f(m, up, tb);
            match self.packed_ctrl.compare_exchange_weak(cur, pack_ctrl(nm, nup, ntb), Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return (m, up, tb),
                Err(actual) => cur = actual,
            }
        }
    }

    pub fn set_mode(&self, mode: GateMode, reason: Option<String>) {
        let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        self.mode_seq.fetch_add(1, Ordering::AcqRel);
        let (prev, _, _) = self.update_ctrl(|_, up, tb| (mode, up, tb));
        if !mode.is_open() {
            self.cut_tx.send_modify(|gen| *gen = gen.wrapping_add(1));
        }
        let stored_reason = if mode.is_open() { None } else { reason };
        if let Ok(mut g) = self.reason.write() { g.clone_from(&stored_reason); }
        if mode.is_open() { if let Ok(mut g) = self.observed_exit_ip.write() { *g = None; } }
        if let Some(ref path) = self.mode_state_path {
            let line = format_mode_state_line(&crate::pf_guard::current_boot_session_uuid(), mode, stored_reason.as_deref());
            let _ = persist_mode_atomic(path, line.as_bytes());
            if !mode.is_open() { if let Some(dir) = path.parent() { let _ = crate::exit_lease::invalidate_verified_exit_lease_in_dir(dir); } }
        }
        if mode.is_open() { self.anomaly.reset(); } else { self.anomaly.clear_verified(); if prev.is_open() { self.flap_guard.record_trip(stored_reason.as_deref()); } }
        crate::shield_events::record_gate_transition(prev.is_open(), mode.is_open(), stored_reason.as_deref());
        self.event_notify.notify_one();
        self.bump_signal();
    }

    pub fn reload_policy(&self, upstream_port: Option<u16>, telemetry_block: Option<bool>) {
        let gate_port = self.gate_port;
        let (_, _, old_block) = self.update_ctrl(|mode, cur_up, cur_tb| {
            let next_up = upstream_port.filter(|&p| crate::vpn::valid_upstream(p, gate_port)).unwrap_or(cur_up);
            (mode, next_up, telemetry_block.unwrap_or(cur_tb))
        });
        if telemetry_block.is_some_and(|block| block != old_block) { self.bump_signal(); }
    }

    /// Async mode transition for the single-threaded gate reactor: publishes CAS + broadcasts
    /// 0ms TCP RST, yields so live tunnels abort immediately, then awaits FIFO off-thread `fsync`.
    pub async fn set_mode_async(&self, mode: GateMode, reason: Option<String>) -> std::io::Result<()> {
        if mode.is_open() {
            return self.try_open_checked_async(None, false, None, None).await.map(|_| ());
        }
        self.cut_checked(mode, reason, None, None, false).await.map(|_| ())
    }

    pub(crate) fn owned_pause_seq(&self, owner: &str) -> Option<u64> {
        let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        (self.fast_control().0 == GateMode::Paused && self.current_reason().as_deref() == Some(owner))
            .then(|| self.current_mode_seq())
    }

    pub(crate) async fn cut_checked(&self, mode: GateMode, reason: Option<String>, owner: Option<&str>, expected_seq: Option<u64>, refuse_paused: bool) -> std::io::Result<bool> {
        self.cut_checked_with_observed(mode, reason, owner, expected_seq, refuse_paused, None).await.map(|seq| seq.is_some())
    }

    pub(crate) async fn cut_checked_with_observed(
        &self, mode: GateMode, reason: Option<String>, owner: Option<&str>,
        expected_seq: Option<u64>, refuse_paused: bool, observed_ip: Option<String>,
    ) -> std::io::Result<Option<u64>> {
        let pending = {
            let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
            if *self.shutdown_tx.borrow() || expected_seq.is_some_and(|s| self.mode_seq.load(Ordering::Acquire) != s)
                || (refuse_paused && self.fast_control().0 == GateMode::Paused)
            { return Ok(None); }
            if let Some(owner) = owner {
                let paused = self.fast_control().0 == GateMode::Paused;
                if mode == GateMode::Paused {
                    if paused { return Ok(None); }
                } else if !paused || self.current_reason().as_deref() != Some(owner) {
                    return Ok(None);
                }
            }
            self.begin_cut_locked(mode, reason, observed_ip, None, None)
        };
        pending.finish().await.map(Some)
    }

    pub async fn try_open_auto_async(&self, upstream_port: Option<u16>, telemetry_block: Option<bool>) -> std::io::Result<bool> {
        self.try_open_checked_async(None, true, upstream_port, telemetry_block).await
    }

    pub(crate) fn event_notify(&self) -> Arc<Notify> { Arc::clone(&self.event_notify) }

    pub(crate) fn subscribe_shutdown(&self) -> watch::Receiver<bool> { self.shutdown_tx.subscribe() }

    pub(crate) fn subscribe_signal(&self) -> watch::Receiver<u64> { self.signal_tx.subscribe() }

    pub(crate) fn watcher_slots(&self) -> &AtomicUsize { &self.watchers }

    #[inline]
    fn bump_signal(&self) { self.signal_tx.send_modify(|g| *g = g.wrapping_add(1)); }

    fn note_upstream_error(&self) {
        self.upstream_errors.fetch_add(1, Ordering::Relaxed);
        self.upstream_failing.store(true, Ordering::Relaxed);
        self.supervisor_wake.notify_one();
        self.bump_signal();
    }

    #[inline]
    fn note_upstream_ok(&self) {
        if self.upstream_failing.swap(false, Ordering::Relaxed) { self.bump_signal(); }
    }

    #[inline]
    pub(crate) fn inc_fail_closed(&self) { self.blocked_fail_closed.fetch_add(1, Ordering::Relaxed); self.event_notify.notify_one(); }

    #[inline]
    fn inc_telemetry_blocked(&self) { self.blocked_telemetry.fetch_add(1, Ordering::Relaxed); self.event_notify.notify_one(); }

    // Tear down live tunnels without overwriting `gate_mode.state` with `paused:shutdown`.
    pub fn trigger_shutdown(&self) {
        let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        self.mode_seq.fetch_add(1, Ordering::AcqRel);
        let _ = self.update_ctrl(|_, up, tb| (GateMode::Paused, up, tb));
        self.cut_tx.send_modify(|gen| *gen = gen.wrapping_add(1));
        self.bump_signal();
        self.shutdown_tx.send_replace(true);
    }

    pub fn record_audit(&self, host: &str, port: u16, protocol: &'static str, action: &'static str) {
        if action == "upstream_error" && is_claude_service_host(host) {
            self.note_upstream_error();
        }
        push_audit(&self.audit_log, MAX_AUDIT_ENTRIES, host, port, protocol, action);
    }

    pub fn status(&self) -> ProxyGateStatus { self.build_status(true) }
    pub fn status_brief(&self) -> ProxyGateStatus { self.build_status(false) }

    fn build_status(&self, include_audit: bool) -> ProxyGateStatus {
        let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        let (mode, upstream_port, telemetry_block_enabled) = self.fast_control();
        let recent_audit = if include_audit {
            self.audit_log.lock().map(|q| format_recent_audit(&q, STATUS_AUDIT_RETURN_LIMIT)).unwrap_or_default()
        } else {
            Vec::new()
        };
        ProxyGateStatus {
            running: true,
            mode: mode.as_str().to_string(),
            reason: self.current_reason(),
            gate_port: self.gate_port,
            upstream_port,
            active_tunnels: self.active_tunnels.load(Ordering::Relaxed),
            total_allowed: self.total_allowed.load(Ordering::Relaxed),
            blocked_telemetry: self.blocked_telemetry.load(Ordering::Relaxed),
            blocked_fail_closed: self.blocked_fail_closed.load(Ordering::Relaxed),
            telemetry_block_enabled,
            daemon_pid: Some(std::process::id()),
            status_revision: Some(*self.signal_tx.borrow()),
            cut_revision: Some(*self.cut_tx.borrow()),
            recent_audit,
            upstream_errors: self.upstream_errors.load(Ordering::Relaxed),
            upstream_failing: self.upstream_failing.load(Ordering::Relaxed),
            core_version: Some(env!("CARGO_PKG_VERSION").to_string()),
            observed_exit_ip: self.current_observed_exit_ip(),
            cooldown_remaining_secs: if mode.is_open() {
                None
            } else {
                self.flap_guard
                    .auto_reopen_cooldown_remaining()
                    .map(|d| d.as_secs().saturating_add(u64::from(d.subsec_nanos() > 0)).max(1) as u32)
            },
        }
    }

    pub(crate) fn active_tunnels(&self) -> usize { self.active_tunnels.load(Ordering::Relaxed) }
    pub(crate) fn drain_persist_worker(&self) { crate::gate_ipc::ModePersistWorker::drain_slot(&self.persist_worker); }
    pub(crate) fn subscribe_cut(&self) -> watch::Receiver<u64> { self.cut_tx.subscribe() }

    fn finish_write_err(&self, cut: bool, client: TcpStream, upstream: TcpStream) {
        if cut {
            self.inc_fail_closed();
            abort_tcp_stream(client);
            abort_tcp_stream(upstream);
        }
    }
}

/// `health_probe`: a Claude-host tunnel whose node has not answered yet (`trailing` was empty).
/// Its first reply is the cheapest, fastest node-health signal there is: real Claude traffic.
async fn relay_with_zero_ms_cut(
    rt: Arc<GateRuntime>, mut client: TcpStream, mut upstream: TcpStream, mut cut_rx: watch::Receiver<u64>,
    single_request_body: Option<u64>, health_probe: bool, claude: bool,
) {
    let (mode, upstream_port, _) = rt.fast_control();
    if !mode.is_open() {
        abort_tcp_stream(client);
        abort_tcp_stream(upstream);
        return;
    }
    if health_probe {
        let _probe_guard = crate::http_single::ActiveTunnelGuard::enter(&rt.active_tunnels);
        match await_first_reply(&mut client, &mut upstream, &mut cut_rx).await {
            FirstReply::Answered => { rt.note_upstream_ok(); if claude { rt.anomaly.mark_claude_activity(); } }
            FirstReply::DiedReset => {
                rt.note_upstream_error();
                if claude && rt.anomaly.record_upstream_anomaly(true) { crate::gate_sentinel::trip_on_upstream_wave(&rt, upstream_port).await; }
                return;
            }
            FirstReply::DiedSilentEof => {
                rt.note_upstream_error();
                if claude && rt.anomaly.record_upstream_anomaly(false) { crate::gate_sentinel::trip_on_upstream_wave(&rt, upstream_port).await; }
                else if claude { rt.supervisor_wake.notify_one(); }
                return;
            }
            FirstReply::Cut => { abort_tcp_stream(client); abort_tcp_stream(upstream); return; }
            FirstReply::Unknown => {}
        }
    }
    let out = relay_until_cut(client, upstream, cut_rx, single_request_body, &rt.active_tunnels, COPY_BUF_SIZE).await;
    if claude && matches!(out, RelayOutcome::UpstreamReset | RelayOutcome::UpstreamEarlyEof) && rt.fast_control().0.is_open() {
        if rt.anomaly.record_upstream_anomaly(out == RelayOutcome::UpstreamReset) {
            crate::gate_sentinel::trip_on_upstream_wave(&rt, upstream_port).await;
        } else {
            rt.supervisor_wake.notify_one();
        }
    }
}

async fn handle_upstream_dial_err(rt: &Arc<GateRuntime>, host: &str, port: u16, proto: &'static str, upstream_port: u16, err: &str) {
    let local_err = crate::gate_supervisor::is_local_backend_connect_error(err);
    if local_err && !is_claude_service_host(host) { rt.note_upstream_error(); }
    rt.record_audit(host, port, proto, "upstream_error");
    if local_err { crate::gate_supervisor::trip_on_backend_connect_loss(rt, upstream_port).await; }
    else if err.contains("上游代理提前关闭连接") {
        rt.supervisor_wake().notify_one();
        if is_claude_service_host(host) && rt.anomaly.record_upstream_anomaly(false) {
            crate::gate_sentinel::trip_on_upstream_wave(rt, upstream_port).await;
        }
    }
}

async fn handle_http_proxy(mut client: TcpStream, rt: Arc<GateRuntime>, first_bytes: &[u8], mut cut_rx: watch::Receiver<u64>) {
    let request = tokio::select! {
        biased;
        _ = cut_rx.changed() => return abort_tcp_stream(client),
        head = read_http_head(&mut client, first_bytes, MAX_HTTP_HEAD_BYTES, HTTP_HEAD_DEADLINE) => head,
    };
    let Some(HttpHead { bytes: head, end: header_end, method, target }) = request else { return };
    let head_str = String::from_utf8_lossy(&head[..header_end]);

    let (host, port) = extract_http_target_host_port(&method, &target, &head_str);
    let protocol: &'static str = if method.eq_ignore_ascii_case("CONNECT") { "CONNECT" } else { "HTTP" };

    let (mode, mut upstream_port, telemetry_block) = rt.fast_control();
    if !is_valid_proxy_host(&host) || is_forbidden_local_target(&host, port, rt.gate_port, upstream_port) {
        rt.record_audit(&host, port, protocol, "blocked_invalid");
        write_error_reply(&mut client, b"HTTP/1.1 403 Forbidden\r\nX-Claude-Shield: invalid-target\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
        return;
    }

    if !mode.is_open() {
        rt.inc_fail_closed();
        rt.record_audit(&host, port, protocol, mode.as_str());
        let why_raw = rt.current_reason();
        crate::gate_supervisor::record_leak_blocked_for_peer(&rt, &host, port, protocol, client.peer_addr().ok(), why_raw.clone()).await;
        let why = sanitize_header_value(&why_raw.unwrap_or_else(|| mode.as_str().to_string()));
        let resp = format!("HTTP/1.1 503 Service Unavailable\r\nX-Claude-Shield: {}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n", why);
        write_error_reply(&mut client, resp.as_bytes()).await;
        return;
    }

    if telemetry_block && is_blocked_telemetry_host(&host) {
        rt.inc_telemetry_blocked();
        rt.record_audit(&host, port, protocol, "blocked_telemetry");
        write_error_reply(&mut client, b"HTTP/1.1 403 Forbidden\r\nX-Claude-Shield: telemetry-blocked\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
        return;
    }

    if method.eq_ignore_ascii_case("CONNECT") {
        let claude = is_claude_service_host(&host);
        if claude {
            if !crate::gate_sentinel::fence_claude_pre_connect(&rt, upstream_port).await {
                rt.inc_fail_closed();
                let cur_mode = rt.fast_control().0;
                rt.record_audit(&host, port, "CONNECT", cur_mode.as_str());
                let why_raw = rt.current_reason();
                crate::gate_supervisor::record_leak_blocked_for_peer(&rt, &host, port, "CONNECT", client.peer_addr().ok(), why_raw.clone()).await;
                if why_raw.as_deref() == Some("backend_restart") {
                    return write_error_reply(&mut client, b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
                }
                let why = sanitize_header_value(&why_raw.unwrap_or_else(|| cur_mode.as_str().to_string()));
                let resp = format!("HTTP/1.1 503 Service Unavailable\r\nX-Claude-Shield: {}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n", why);
                write_error_reply(&mut client, resp.as_bytes()).await;
                return;
            }
            let (post_mode, post_up, _) = rt.fast_control();
            if !post_mode.is_open() {
                rt.inc_fail_closed();
                abort_tcp_stream(client);
                return;
            }
            upstream_port = post_up;
        }
        let dial_res = tokio::select! {
            biased;
            _ = cut_rx.changed() => None,
            r = rt.connect_selected(upstream_port, &host, port) => Some(r),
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
                if claude { rt.anomaly.mark_claude_activity(); if !trailing.is_empty() { rt.note_upstream_ok(); } }
                relay_with_zero_ms_cut(rt, client, upstream, cut_rx, None, claude && trailing.is_empty(), claude).await;
            }
            Some(Err(err)) => {
                handle_upstream_dial_err(&rt, &host, port, "CONNECT", upstream_port, &err).await;
                write_error_reply(&mut client, b"HTTP/1.1 502 Bad Gateway\r\nX-Claude-Shield: upstream-unreachable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
            }
        }
    } else {
        if upstream_port == 0 { return write_error_reply(&mut client, b"HTTP/1.1 403 HTTPS Required\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await; }
        let Some(body_len) = http_request_body_len(&head_str) else {
            rt.record_audit(&host, port, "HTTP", "blocked_invalid");
            write_error_reply(&mut client, b"HTTP/1.1 501 Not Implemented\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
            return;
        };
        let claude = is_claude_service_host(&host);
        if claude {
            if !crate::gate_sentinel::fence_claude_pre_connect(&rt, upstream_port).await {
                rt.inc_fail_closed();
                let cur_mode = rt.fast_control().0;
                rt.record_audit(&host, port, "HTTP", cur_mode.as_str());
                let why_raw = rt.current_reason();
                crate::gate_supervisor::record_leak_blocked_for_peer(&rt, &host, port, "HTTP", client.peer_addr().ok(), why_raw.clone()).await;
                let why = sanitize_header_value(&why_raw.unwrap_or_else(|| cur_mode.as_str().to_string()));
                let resp = format!("HTTP/1.1 503 Service Unavailable\r\nX-Claude-Shield: {}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n", why);
                write_error_reply(&mut client, resp.as_bytes()).await;
                return;
            }
            let (post_mode, post_up, _) = rt.fast_control();
            if !post_mode.is_open() || post_up == 0 {
                rt.inc_fail_closed();
                abort_tcp_stream(client);
                return;
            }
            upstream_port = post_up;
        }
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, upstream_port));
        let connect_res = tokio::select! {
            biased;
            _ = cut_rx.changed() => None,
            r = tokio::time::timeout(UPSTREAM_CONNECT_TIMEOUT, TcpStream::connect(addr)) => Some(r),
        };
        let mut upstream = match connect_res {
            None => { rt.inc_fail_closed(); abort_tcp_stream(client); return; }
            Some(Ok(Ok(s))) => s,
            _ => {
                if !is_claude_service_host(&host) { rt.note_upstream_error(); }
                rt.record_audit(&host, port, "HTTP", "upstream_error");
                crate::gate_supervisor::trip_on_backend_connect_loss(&rt, upstream_port).await;
                write_error_reply(&mut client, b"HTTP/1.1 502 Bad Gateway\r\nX-Claude-Shield: upstream-unreachable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await;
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
        if claude { rt.anomaly.mark_claude_activity(); }
        relay_with_zero_ms_cut(rt, client, upstream, cut_rx, Some(body_left), false, claude).await;
    }
}

async fn handle_socks5(mut client: TcpStream, rt: Arc<GateRuntime>, first_bytes: &[u8], mut cut_rx: watch::Receiver<u64>) {
    let deadline = Instant::now() + CLIENT_HANDSHAKE_TIMEOUT;
    let request = tokio::select! {
        biased;
        _ = cut_rx.changed() => return abort_tcp_stream(client),
        head = parse_socks5_connect_request(&mut client, first_bytes, deadline) => head,
    };
    let Some((host, port, client_trailing)) = request else { return };

    let (mode, mut upstream_port, telemetry_block) = rt.fast_control();
    if !is_valid_proxy_host(&host) || is_forbidden_local_target(&host, port, rt.gate_port, upstream_port) {
        rt.record_audit(&host, port, "SOCKS5", "blocked_invalid");
        send_socks5_reply(&mut client, 0x02).await;
        return;
    }

    if !mode.is_open() {
        rt.inc_fail_closed();
        rt.record_audit(&host, port, "SOCKS5", mode.as_str());
        crate::gate_supervisor::record_leak_blocked_for_peer(&rt, &host, port, "SOCKS5", client.peer_addr().ok(), rt.current_reason()).await;
        send_socks5_reply(&mut client, 0x02).await;
        return;
    }
    if telemetry_block && is_blocked_telemetry_host(&host) {
        rt.inc_telemetry_blocked();
        rt.record_audit(&host, port, "SOCKS5", "blocked_telemetry");
        send_socks5_reply(&mut client, 0x02).await;
        return;
    }
    let claude = is_claude_service_host(&host);
    if claude {
        if !crate::gate_sentinel::fence_claude_pre_connect(&rt, upstream_port).await {
            rt.inc_fail_closed();
            rt.record_audit(&host, port, "SOCKS5", rt.fast_control().0.as_str());
            crate::gate_supervisor::record_leak_blocked_for_peer(&rt, &host, port, "SOCKS5", client.peer_addr().ok(), rt.current_reason()).await;
            send_socks5_reply(&mut client, 0x02).await;
            return;
        }
        let (post_mode, post_up, _) = rt.fast_control();
        if !post_mode.is_open() {
            rt.inc_fail_closed();
            abort_tcp_stream(client);
            return;
        }
        upstream_port = post_up;
    }

    let dial_res = tokio::select! {
        biased;
        _ = cut_rx.changed() => None,
        r = rt.connect_selected(upstream_port, &host, port) => Some(r),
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
                if let Err(cut) = write_all_or_cut(&mut upstream, &client_trailing, &mut cut_rx, UPSTREAM_CONNECT_TIMEOUT).await { rt.finish_write_err(cut, client, upstream); return; }
            }
            rt.total_allowed.fetch_add(1, Ordering::Relaxed);
            rt.record_audit(&host, port, "SOCKS5", "allowed");
            if claude { rt.anomaly.mark_claude_activity(); if !trailing.is_empty() { rt.note_upstream_ok(); } }
            relay_with_zero_ms_cut(rt, client, upstream, cut_rx, None, claude && trailing.is_empty(), claude).await;
        }
        Some(Err(err)) => {
            handle_upstream_dial_err(&rt, &host, port, "SOCKS5", upstream_port, &err).await;
            send_socks5_reply(&mut client, 0x04).await;
        }
    }
}

pub(crate) async fn dispatch_client(mut client: TcpStream, rt: Arc<GateRuntime>, mut cut_rx: watch::Receiver<u64>) {
    let _ = client.set_nodelay(true);
    enable_tcp_keepalive(&client);
    let mut first = [0u8; 2048];
    let first_read = tokio::select! {
        biased;
        _ = cut_rx.changed() => return abort_tcp_stream(client),
        read = tokio::time::timeout(CLIENT_HANDSHAKE_TIMEOUT, client.read(&mut first)) => read,
    };
    match first_read {
        Ok(Ok(n)) if n > 0 && first[0] == 0x05 => handle_socks5(client, rt, &first[..n], cut_rx).await,
        Ok(Ok(n)) if n > 0 => handle_http_proxy(client, rt, &first[..n], cut_rx).await,
        _ => {}
    }
}

pub(crate) async fn handle_ipc_client(stream: ControlStream, rt: Arc<GateRuntime>) {
    #[cfg(unix)]
    if !crate::gate_policy::verify_ipc_peer_uid(&stream) {
        return;
    }
    let (read_half, mut write_half) = tokio::io::split(stream);
    let mut limited = read_half.take(MAX_IPC_LINE_BYTES as u64);
    let mut reader = BufReader::new(&mut limited);
    let mut line = String::new();
    match tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut line)).await {
        Ok(Ok(_)) if line.ends_with('\n') && !line.trim().is_empty() => {}
        _ => return,
    }

    let resp = match serde_json::from_str::<GateControlRequest>(line.trim()) {
        Ok(req) if req.cmd == "watch" => {
            crate::gate_watch::serve_watch(reader, write_half, &rt).await;
            return;
        }
        Ok(req) => {
            let mut ok = true;
            let mut err = None;
            let brief = req.cmd == "status_brief";
            let mut persisted = Ok(());
            match req.cmd.as_str() {
                "status" | "status_brief" => {}
                "freeze" | "freeze_sleep" | "freeze_if_open" | "trip" | "trip_drift" | "trip_if_open" => {
                    let is_freeze = req.cmd.starts_with("freeze");
                    let mode = if is_freeze { GateMode::FrozenSleep } else { GateMode::TrippedDrift };
                    let rsn = req.reason.unwrap_or_else(|| (if is_freeze { "system_sleep" } else { "ip_drift" }).to_string());
                    let obs = req.observed_exit_ip.clone();
                    match rt.cut_checked_with_observed(mode, Some(rsn.clone()), None, None, req.cmd.ends_with("_if_open"), obs).await {
                        Ok(Some(seq)) => crate::gate_supervisor::spawn_post_trip_audit(Arc::clone(&rt), seq, Some(rsn), req.observed_exit_ip),
                        Ok(None) => { ok = false; err = Some("断线保护已暂停，未更改暂停状态".into()); }
                        Err(e) => persisted = Err(e),
                    }
                }
                "pause" => persisted = rt.set_mode_async(GateMode::Paused, Some(req.reason.unwrap_or_else(|| "manual_pause".to_string()))).await,
                "pause_switch" | "trip_switch" | "open_switch" => {
                    match req.reason.as_deref() {
                        Some(owner @ (crate::space_switch::PAUSE_REASON | crate::node_switch_exec::PAUSE_REASON
                            | crate::space_purify_exec::PAUSE_REASON | crate::space_exit::PROBE_REASON)) => {
                            if req.cmd == "open_switch" {
                                (ok, err, persisted) = crate::gate_supervisor::apply_ipc_open(&rt, &req, false).await;
                            } else {
                                let (mode, reason) = if req.cmd == "pause_switch" { (GateMode::Paused, owner) }
                                    else if owner == crate::space_purify_exec::PAUSE_REASON { (GateMode::TrippedDrift, "space_purify_done") }
                                    else { (GateMode::TrippedDrift, "switch_interrupted") };
                                match rt.cut_checked_with_observed(mode, Some(reason.into()), Some(owner), None, false, None).await {
                                    Ok(Some(seq)) if mode == GateMode::TrippedDrift =>
                                        crate::gate_supervisor::spawn_post_trip_audit(Arc::clone(&rt), seq, Some(reason.into()), req.observed_exit_ip),
                                    Ok(Some(_)) => (),
                                    Ok(None) => { ok = false; err = Some("断线保护已暂停，未更改暂停状态".into()); }
                                    Err(e) => persisted = Err(e),
                                }
                            }
                        }
                        _ => { ok = false; err = Some("无法确认暂停来源".into()); }
                    }
                }
                "open" | "resume" | "resume_manual" | "verify_now" => (ok, err, persisted) = crate::gate_supervisor::apply_ipc_open(&rt, &req, false).await,
                "open_auto" => (ok, err, persisted) = crate::gate_supervisor::apply_ipc_open(&rt, &req, true).await,
                "reload" => persisted = rt.reload_checked(&req).await,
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
            GateControlResponse { ok, error: err, status: if brief { rt.status_brief() } else { rt.status() } }
        }
        Err(e) => GateControlResponse { ok: false, error: Some(format!("无效 IPC JSON: {}", e)), status: rt.status() },
    };

    if let Ok(json) = serde_json::to_string(&resp) {
        let payload = format!("{}\n", json);
        let _ = tokio::time::timeout(IPC_WRITE_TIMEOUT, async {
            let _ = write_half.write_all(payload.as_bytes()).await;
            let _ = write_half.flush().await;
        }).await;
    }
}

pub use crate::gate_lifecycle::{run_gate_daemon, run_gate_daemon_with_listeners};

#[cfg(test)]
#[path = "proxy_gate_tests.rs"]
pub(crate) mod tests;
