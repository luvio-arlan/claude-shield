//! Event-driven gate supervisor and mandatory pre-restore proxy exit verification.
//!
//! Eliminates the radar polling gap by running inside `gate-daemon` itself:
//! - Reacts immediately to `utun` changes (`PF_ROUTE`), proxy backend exit (`EVFILT_PROC NOTE_EXIT`),
//!   backend PID/socket/port rebuilds, and Clash/Mihomo `direct` / `DIRECT` switches;
//! - Enforces a live exit-IP check through the selected proxy or bound VPN before any `gate_restore`;
//! - Populates full forensic audit records (`gate-audit.jsonl`) off the 0ms data path.

use crate::config::ShieldConfig;
use crate::gate_audit::{ProxyBackendInfo, SourceProcessInfo};
use crate::gate_net_watch::{
    find_tcp_listener_process, lookup_tcp_client_process, pid_identity,
    BackendListenerIdentity, KernelEventPump,
};
use crate::gate_policy::GateMode;
use crate::gate_sentinel::{
    build_warm_direct_client, build_warm_proxy_client, fetch_trace, heartbeat_interval,
    proxy_config_watch_paths, refresh_lease_async, wait_and_auto_reverify, ExitFingerprint,
    SentinelProbePool, SentinelVerdict, DIRECT_SAFE_TRACE_URL,
};
use crate::mihomo_ctl::{self, Controller, MihomoControlState};
use crate::profiles::active_profile;
use crate::proxy_gate::GateRuntime;
use crate::purity_score::is_region_supported;
use std::collections::{BTreeMap, BTreeSet};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::TcpStream;

const RESTORE_VERIFY_TIMEOUT: Duration = Duration::from_millis(4500);
const BACKEND_TCP_PROBE_TIMEOUT: Duration = Duration::from_millis(300);
const PEER_LOOKUP_TIMEOUT: Duration = Duration::from_millis(60);

pub type UtunSnapshotFn = Arc<dyn Fn() -> BTreeMap<String, Vec<Ipv4Addr>> + Send + Sync>;

#[derive(Clone)]
pub struct GateVerifierConfig {
    pub home_dir: PathBuf,
    pub trace_url_override: Option<String>,
    pub mihomo_override: Option<Controller>,
    pub utun_override: Option<UtunSnapshotFn>,
}

impl GateVerifierConfig {
    pub fn live(cfg: ShieldConfig) -> Self {
        Self {
            home_dir: cfg.home_dir,
            trace_url_override: None,
            mihomo_override: None,
            utun_override: None,
        }
    }

    pub fn fresh_config(&self) -> ShieldConfig {
        ShieldConfig::from_home_cached(self.home_dir.clone())
    }

    pub(crate) fn snapshot_interfaces(&self) -> (BTreeMap<String, Vec<Ipv4Addr>>, BTreeMap<String, Vec<Ipv4Addr>>) {
        if let Some(ref f) = self.utun_override {
            let u = f();
            (u.clone(), u)
        } else {
            crate::pcb_watch::snapshot_interfaces_ipv4()
        }
    }
}

#[derive(Debug, Clone)]
pub struct VerifiedExit {
    pub(crate) verified_utun: crate::vpn::Route,
    pub exit_ip: String,
    pub expected_ip: String,
    pub loc: Option<String>,
    pub colo: Option<String>,
    pub backend: ProxyBackendInfo,
    pub(crate) observed_at: u64,
    pub(crate) lease_epoch: u64,
}

#[derive(Debug, Clone)]
pub struct ExitVerifyFailure {
    pub reason: &'static str,
    pub observed_exit_ip: Option<String>,
    pub expected_ip: Option<String>,
    pub backend: ProxyBackendInfo,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MihomoBaseline {
    pub mode: String,
    pub chain: Vec<String>,
}

fn is_direct_token(s: &str) -> bool {
    let t = s.trim();
    t.eq_ignore_ascii_case("direct") || t.eq_ignore_ascii_case("pass") || t.eq_ignore_ascii_case("compatible")
}

/// Selector group names that typically steer Claude / main proxy traffic in rule mode when no
/// explicit `mihomo_group` is bound on the active profile.
fn is_primary_proxy_group(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    let excluded = ["direct", "直连", "国内", "reject", "广告", "apple", "苹果", "局域网", "lan"];
    if excluded.iter().any(|k| lower.contains(k)) {
        return false;
    }
    let included = [
        "claude", "anthropic", "openai", "chatgpt", "aigc", "proxy", "proxies",
        "节点选择", "手动切换", "选择节点", "默认代理", "代理", "国外", "境外", "漏网之鱼", "自动选择",
    ];
    let exact = ["ai", "final", "match", "fallback"];
    exact.contains(&lower.as_str()) || included.iter().any(|k| lower.contains(k))
}

fn resolve_leaf_chain(selections: &BTreeMap<String, String>, start: &str) -> Vec<String> {
    let mut chain = Vec::new();
    let mut seen = BTreeSet::new();
    let mut cur = start;
    while let Some(next) = selections.get(cur).filter(|n| !n.is_empty()) {
        if !seen.insert(cur) || chain.len() >= 8 {
            break;
        }
        chain.push(format!("{}={}", cur, next));
        cur = next;
    }
    chain
}

fn chain_hits_direct(chain: &[String]) -> bool {
    chain
        .iter()
        .filter_map(|hop| hop.split_once('=').map(|(_, target)| target))
        .any(is_direct_token)
}

pub fn active_mihomo_chain(state: &MihomoControlState, bound_group: Option<&str>) -> Vec<String> {
    if state.mode == "rule" && bound_group.is_none_or(str::is_empty) {
        return state.selections.keys().filter(|name| is_primary_proxy_group(name))
            .flat_map(|name| resolve_leaf_chain(&state.selections, name)).collect();
    }
    mihomo_ctl::route_chain(&state.selections, bound_group, state.mode == "global")
}

/// Evaluate mihomo mode/selections against fail-closed anti-DIRECT and route-change invariants.
pub fn check_mihomo_violation(
    state: &MihomoControlState,
    bound_group: Option<&str>,
    baseline: Option<&MihomoBaseline>,
) -> Option<&'static str> {
    if state.mode == "direct" || state.direct_claude_connection {
        return Some("direct_mode");
    }
    let chain = active_mihomo_chain(state, bound_group);
    if chain_hits_direct(&chain) {
        return Some("direct_mode");
    }
    if chain.is_empty() && (state.mode == "global" || bound_group.is_some_and(|s| !s.is_empty())) {
        return Some("network_unverified");
    }
    if let Some(prev) = baseline {
        if state.mode != prev.mode {
            return Some("route_changed");
        }
        if chain != prev.chain {
            return Some("route_changed");
        }
    }
    None
}

fn format_selected_node(state: &MihomoControlState, bound_group: Option<&str>) -> Option<String> {
    let chain = active_mihomo_chain(state, bound_group);
    (!chain.is_empty()).then(|| chain.join(" -> "))
}

// Real-home workspaces inspect discovered local controllers (catching `direct` mode & `global` switches
// even without a bound group); temp-dir tests without `ctl` stay strictly hermetic.
/// Absence is expected for other proxy clients. A known controller failing
/// mid-switch must never silently downgrade to verification without policy.
fn bound_control_state(cfg: &ShieldConfig, ctl: Option<&Controller>, active: bool) -> Result<Option<MihomoControlState>, ()> {
    if cfg.proxy_port == 0 { return Ok(None); }
    if ctl.is_none() && !crate::aegis_install::is_real_home(cfg) { return Ok(None); }
    let required = ctl.is_some() || mihomo_ctl::verge_socket_present(cfg) || mihomo_ctl::discover(cfg).is_some();
    if !required { return Ok(None); }
    mihomo_ctl::fetch_control_state(cfg, ctl, active).map(Some).ok_or(())
}

pub(crate) fn port_only_backend(upstream_port: u16, mihomo_mode: Option<String>) -> ProxyBackendInfo {
    ProxyBackendInfo { upstream_port, pid: None, process: None, mihomo_mode, selected_node: None }
}

fn capture_backend_snapshot(
    upstream_port: u16,
    mihomo_state: Option<&MihomoControlState>,
    bound_group: Option<&str>,
) -> (ProxyBackendInfo, Option<BackendListenerIdentity>) {
    if upstream_port == 0 { return (port_only_backend(0, None), None); }
    let mut listener = find_tcp_listener_process(upstream_port);
    if listener.is_none() {
        if let Some(pid) = mihomo_state.and_then(|s| s.peer_pid) {
            let (sec, usec, process) = pid_identity(pid).unwrap_or_else(|| (0, 0, format!("pid:{}", pid)));
            listener = Some(BackendListenerIdentity { pid, process, start_tvsec: sec, start_tvusec: usec, socket_id: 0 });
        }
    }
    let info = ProxyBackendInfo {
        upstream_port,
        pid: listener.as_ref().map(|l| l.pid),
        process: listener.as_ref().map(|l| l.process.to_owned()),
        mihomo_mode: mihomo_state.map(|s| s.mode.to_owned()),
        selected_node: mihomo_state.and_then(|s| format_selected_node(s, bound_group)),
    };
    (info, listener)
}

#[path = "gate_restore.rs"]
mod restore;
pub use restore::{observe_exit_ip_after_trip, verify_exit_for_restore};
pub(crate) use restore::{block_service_probe, verify_exit_for_restore_with_client};

pub async fn record_leak_blocked_for_peer(
    rt: &Arc<GateRuntime>,
    host: &str,
    port: u16,
    protocol: &'static str,
    peer_addr: Option<SocketAddr>,
    reason: Option<String>,
) {
    let target = crate::gate_policy::format_connect_authority(host, port);
    let gate_port = rt.gate_port();
    let fallback_peer = |addr: SocketAddr| SourceProcessInfo { pid: 0, process: "unknown".into(), peer_addr: Some(addr.to_string()) };
    let source = match peer_addr {
        Some(addr) => match rt.peer_lookup_sem().try_acquire() {
            Ok(_permit) => {
                let client_port = addr.port();
                tokio::time::timeout(
                    PEER_LOOKUP_TIMEOUT,
                    tokio::task::spawn_blocking(move || lookup_tcp_client_process(client_port, gate_port, Some(addr))),
                )
                .await
                .ok()
                .and_then(|r| r.ok())
                .flatten()
                .or_else(|| Some(fallback_peer(addr)))
            }
            Err(_) => Some(fallback_peer(addr)),
        },
        None => None,
    };
    rt.audit_ring().record_leak_blocked(reason.as_deref(), target, protocol, source);
    rt.event_notify().notify_one();
}

pub fn spawn_post_trip_audit(
    rt: Arc<GateRuntime>,
    _closed_seq: u64,
    raw_reason: Option<String>,
    provided_observed_ip: Option<String>,
) {
    tokio::spawn(async move {
        let (_, upstream_port, _) = rt.fast_control();
        let verifier = rt.verifier();
        let (expected_ip, backend, observed) = if let Some(v) = verifier {
            let v_snap = Arc::clone(&v);
            let (expected, backend) = tokio::task::spawn_blocking(move || {
                let cfg = v_snap.fresh_config();
                let expected = cfg.is_ip_configured().then_some(cfg.expected_ip.clone());
                let bg = active_profile(&cfg).mihomo_group;
                let m = if upstream_port == 0 { None } else { bound_control_state(&cfg, v_snap.mihomo_override.as_ref(), false).ok().flatten() };
                let b = capture_backend_snapshot(upstream_port, m.as_ref(), bg.as_deref()).0;
                (expected, Some(b))
            })
            .await
            .unwrap_or((None, None));
            let is_sleep = raw_reason.as_deref() == Some("system_sleep");
            let observed = if provided_observed_ip.is_some() || is_sleep {
                provided_observed_ip
            } else {
                observe_exit_ip_after_trip(&v, upstream_port).await
            };
            (expected, backend, observed)
        } else {
            (None, None, provided_observed_ip)
        };
        // Neutral post-cut samples are audit evidence only, never the live service IP.
        rt.audit_ring()
            .record_trip(raw_reason.as_deref(), observed, expected_ip, backend);
        rt.event_notify().notify_one();
    });
}

pub(crate) async fn tcp_port_reachable(port: u16) -> bool {
    if port == 0 { return crate::vpn::interface().is_ok(); }
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    matches!(tokio::time::timeout(BACKEND_TCP_PROBE_TIMEOUT, TcpStream::connect(addr)).await, Ok(Ok(_)))
}

struct OpenBaseline {
    upstream_port: u16,
    listener: Option<BackendListenerIdentity>,
    utun: BTreeMap<String, Vec<Ipv4Addr>>,
    topology: BTreeMap<String, Vec<Ipv4Addr>>,
    mihomo: Option<MihomoBaseline>,
    exit: Option<ExitFingerprint>,
    last_sentinel_check: Instant,
}

async fn trip_from_supervisor(
    rt: &Arc<GateRuntime>, verifier: &Arc<GateVerifierConfig>, expected_seq: Option<u64>,
    reason: &'static str, upstream_port: u16, backend: ProxyBackendInfo, known_observed: Option<String>,
) {
    let Ok(Some(_)) = rt.cut_checked_with_observed(GateMode::TrippedDrift, Some(reason.to_string()), None, expected_seq, true, known_observed.clone()).await else {
        return;
    };
    // Keep autonomous recovery independent of post-cut audit network latency.
    let (rt, verifier) = (Arc::clone(rt), Arc::clone(verifier));
    tokio::spawn(async move {
        let v_cfg = Arc::clone(&verifier);
        let expected = tokio::task::spawn_blocking(move || {
            let cfg = v_cfg.fresh_config();
            cfg.is_ip_configured().then_some(cfg.expected_ip)
        }).await.ok().flatten();
        let observed = match known_observed {
            Some(ip) => Some(ip),
            None => observe_exit_ip_after_trip(&verifier, upstream_port).await,
        };
        rt.audit_ring().record_trip(Some(reason), observed, expected, Some(backend));
        rt.event_notify().notify_one();
    });
}

pub(crate) async fn trip_from_supervisor_pub(
    rt: &Arc<GateRuntime>, verifier: &Arc<GateVerifierConfig>, expected_seq: Option<u64>,
    reason: &'static str, upstream_port: u16, backend: ProxyBackendInfo,
) {
    trip_from_supervisor(rt, verifier, expected_seq, reason, upstream_port, backend, None).await;
}

pub(crate) async fn trip_from_supervisor_observed(
    rt: &Arc<GateRuntime>, verifier: &Arc<GateVerifierConfig>, expected_seq: Option<u64>,
    reason: &'static str, upstream_port: u16, backend: ProxyBackendInfo, observed: Option<String>,
) {
    trip_from_supervisor(rt, verifier, expected_seq, reason, upstream_port, backend, observed).await;
}

struct SupervisorSample {
    bound_group: Option<String>,
    expected_ip: Option<String>,
    utun: BTreeMap<String, Vec<Ipv4Addr>>,
    topology: BTreeMap<String, Vec<Ipv4Addr>>,
    mihomo: Option<mihomo_ctl::MihomoControlState>,
    control_failed: bool,
    backend: ProxyBackendInfo,
    listener: Option<BackendListenerIdentity>,
}

async fn sample_supervisor_state(verifier: &Arc<GateVerifierConfig>, upstream_port: u16, active_tunnels: usize) -> SupervisorSample {
    let (ctl_override, v_utun) = (verifier.mihomo_override.clone(), Arc::clone(verifier));
    tokio::task::spawn_blocking(move || {
        let cfg_snap = v_utun.fresh_config();
        let bg_snap = active_profile(&cfg_snap).mihomo_group;
        let expected_ip = (cfg_snap.is_ip_configured() && cfg_snap.proxy_port == upstream_port)
            .then_some(cfg_snap.expected_ip.clone());
        let (utun, topology) = v_utun.snapshot_interfaces();
        let state = if upstream_port == 0 { Ok(None) } else { bound_control_state(&cfg_snap, ctl_override.as_ref(), active_tunnels > 0) };
        let control_failed = state.is_err();
        let m = state.ok().flatten();
        let (backend, listener) = capture_backend_snapshot(upstream_port, m.as_ref(), bg_snap.as_deref());
        SupervisorSample { bound_group: bg_snap, expected_ip, utun, topology, mihomo: m, control_failed, backend, listener }
    }).await.unwrap_or_else(|_| SupervisorSample {
        bound_group: None, expected_ip: None, utun: BTreeMap::new(), topology: BTreeMap::new(),
        mihomo: None, control_failed: true, backend: port_only_backend(upstream_port, None), listener: None,
    })
}

/// Spawn the event-driven, proxy-agnostic fail-closed supervisor inside `gate-daemon`.
pub fn spawn_gate_supervisor(
    rt: Arc<GateRuntime>,
    verifier: Arc<GateVerifierConfig>,
    poll_interval: Duration,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let wake = rt.supervisor_wake();
        let mut shutdown_rx = rt.subscribe_shutdown();
        let mut signal_rx = rt.subscribe_signal();
        let v_init = Arc::clone(&verifier);
        let vnode_paths = tokio::task::spawn_blocking(move || proxy_config_watch_paths(&v_init.fresh_config()))
            .await
            .unwrap_or_default();
        let pump = KernelEventPump::start(Arc::clone(&wake), vnode_paths);

        let mut baseline: Option<OpenBaseline> = None;
        let mut cuts = rt.subscribe_cut();
        let mut sentinel = SentinelProbePool::new(rt.fast_control().1);
        let mut reverify_attempt: usize = 0;

        loop {
            if *shutdown_rx.borrow() { break; }
            let open_seq = rt.current_mode_seq();
            let (mode, upstream_port, _) = rt.fast_control();
            // A cut and verified reopen can coalesce into one wake. Never compare the new
            // route against the previous generation's listener or controller.
            if !mode.is_open() || cuts.has_changed().unwrap_or(true) {
                cuts.borrow_and_update();
                baseline = None;
                sentinel.reset();
                if let Some(ref p) = pump { p.watch_pid(None); }
            }
            if !mode.is_open() {
                if wait_and_auto_reverify(&rt, &verifier, &mut sentinel, &wake, &mut signal_rx, &mut shutdown_rx, &mut reverify_attempt).await { break; }
                continue;
            }
            reverify_attempt = 0;

            let active_tunnels = rt.active_tunnels();
            let sample = sample_supervisor_state(&verifier, upstream_port, active_tunnels).await;
            if rt.current_mode_seq() != open_seq {
                baseline = None;
                continue;
            }
            if rt.utun_changed_since_open(&sample.utun) {
                trip_from_supervisor(&rt, &verifier, Some(open_seq), "utun_changed", upstream_port, sample.backend, None).await;
                continue;
            }
            if sample.expected_ip.is_none() {
                trip_from_supervisor(&rt, &verifier, Some(open_seq), "unknown_exit", upstream_port, sample.backend, None).await;
                continue;
            }

            if sample.control_failed || (sample.mihomo.is_none() && baseline.as_ref().is_some_and(|b| b.mihomo.is_some())) {
                trip_from_supervisor(&rt, &verifier, Some(open_seq), "network_unverified", upstream_port, sample.backend, None).await;
                baseline = None;
                sentinel.reset();
                continue;
            }
            if let Some(ref state) = sample.mihomo {
                let prev_m = baseline.as_ref().and_then(|b| b.mihomo.as_ref());
                if let Some(reason) = check_mihomo_violation(state, sample.bound_group.as_deref(), prev_m) {
                    trip_from_supervisor(&rt, &verifier, Some(open_seq), reason, upstream_port, sample.backend, None).await;
                    baseline = None;
                    sentinel.reset();
                    continue;
                }
            }

            if let Some(ref mut prev) = baseline {
                if prev.mihomo.is_none() && sample.mihomo.is_some() {
                    trip_from_supervisor(&rt, &verifier, Some(open_seq), "route_changed", upstream_port, sample.backend, None).await;
                    baseline = None;
                    sentinel.reset();
                    continue;
                }
                if prev.exit.as_ref().is_some_and(|e| Some(&e.claude_ip) != sample.expected_ip.as_ref()) {
                    trip_from_supervisor(&rt, &verifier, Some(open_seq), "route_changed", upstream_port, sample.backend, None).await;
                    baseline = None;
                    sentinel.reset();
                    continue;
                }
                if prev.upstream_port != upstream_port {
                    trip_from_supervisor(&rt, &verifier, Some(open_seq), "backend_restart", upstream_port, sample.backend, None).await;
                    baseline = None;
                    sentinel.reset();
                    continue;
                }
                if sample.utun != prev.utun {
                    trip_from_supervisor(&rt, &verifier, Some(open_seq), "utun_changed", upstream_port, sample.backend, None).await;
                    baseline = None;
                    sentinel.reset();
                    continue;
                }
                if sample.topology != prev.topology {
                    trip_from_supervisor(&rt, &verifier, Some(open_seq), "network_changed", upstream_port, sample.backend, None).await;
                    baseline = None;
                    sentinel.reset();
                    continue;
                }
                let backend_broken = match (&prev.listener, &sample.listener) {
                    (Some(a), Some(b)) => {
                        if a != b { true }
                        else if a.socket_id == 0 { !tcp_port_reachable(upstream_port).await }
                        else { false }
                    }
                    (Some(_), None) => true,
                    (None, _) => !tcp_port_reachable(upstream_port).await,
                };
                if backend_broken {
                    trip_from_supervisor(&rt, &verifier, Some(open_seq), "backend_restart", upstream_port, sample.backend, None).await;
                    baseline = None;
                    sentinel.reset();
                    continue;
                }

                // Autonomous proxy-agnostic live exit-IP + transit-hop + TUN-leak heartbeat.
                let cadence = heartbeat_interval(poll_interval, active_tunnels, rt.anomaly().has_recent_claude_activity());
                let due = rt.anomaly().take_reverify_requested()
                    || prev.exit.is_none()
                    || prev.last_sentinel_check.elapsed() >= cadence;
                if due {
                    if let Some(ref exp_ip) = sample.expected_ip {
                        let has_tun = !sample.utun.is_empty();
                        let lease_epoch = crate::exit_lease::current_lease_epoch();
                        let observed_at = crate::exit_lease::current_unix_ms();
                        let probe_verdict = tokio::select! {
                            biased;
                            _ = shutdown_rx.changed() => { if *shutdown_rx.borrow() { break; } None }
                            _ = cuts.changed() => None,
                            _ = wake.notified() => { rt.anomaly().request_reverify(); None }
                            v = sentinel.verify_live(&verifier, upstream_port, exp_ip, has_tun, prev.exit.as_ref()) => Some(v),
                        };
                        match probe_verdict {
                            Some(SentinelVerdict::Ok { loc, colo, fingerprint, .. }) => {
                                if !rt.mark_verified_if_open(open_seq) { continue; }
                                prev.exit = Some(fingerprint);
                                prev.last_sentinel_check = Instant::now();
                                refresh_lease_async(&verifier, exp_ip, upstream_port, lease_epoch, observed_at, loc, colo).await;
                            }
                            Some(SentinelVerdict::Trip { reason, observed_ip }) => {
                                trip_from_supervisor(&rt, &verifier, Some(open_seq), reason, upstream_port, sample.backend, observed_ip).await;
                                baseline = None;
                                sentinel.reset();
                                continue;
                            }
                            None => continue,
                        }
                    }
                }
            } else {
                let reachable = sample.listener.as_ref().is_some_and(|l| l.socket_id != 0)
                    || tcp_port_reachable(upstream_port).await;
                if !reachable {
                    trip_from_supervisor(&rt, &verifier, Some(open_seq), "backend_restart", upstream_port, sample.backend, None).await;
                    baseline = None;
                    sentinel.reset();
                    continue;
                }
                if let Some(ref p) = pump { p.watch_pid(sample.listener.as_ref().map(|l| l.pid)); }
                let mihomo_base = sample.mihomo.as_ref().map(|s| MihomoBaseline {
                    mode: s.mode.to_owned(),
                    chain: active_mihomo_chain(s, sample.bound_group.as_deref()),
                });
                baseline = Some(OpenBaseline {
                    upstream_port,
                    listener: sample.listener,
                    utun: sample.utun,
                    topology: sample.topology,
                    mihomo: mihomo_base,
                    exit: None,
                    last_sentinel_check: Instant::now(),
                });
            }

            let idle_kqueue = pump.is_some() && poll_interval >= Duration::from_secs(1)
                && active_tunnels == 0 && !rt.anomaly().has_recent_claude_activity();
            let sleep_for = if idle_kqueue { poll_interval.max(Duration::from_secs(4)) }
                else if active_tunnels > 0 { poll_interval.min(Duration::from_millis(250)) }
                else { poll_interval };
            tokio::select! {
                _ = shutdown_rx.changed() => if *shutdown_rx.borrow() { break; },
                _ = cuts.changed() => {}
                _ = wake.notified() => { rt.anomaly().request_reverify(); }
                _ = tokio::time::sleep(sleep_for) => {}
            }
        }
    })
}

/// Sync lease & record forensic `gate_restore` after mandatory exit verification succeeded.
pub fn commit_verified_restore(
    rt: &GateRuntime,
    verifier: &GateVerifierConfig,
    verified: VerifiedExit,
    reason: Option<&str>,
) {
    if let Some(ref loc) = verified.loc {
        let cfg = verifier.fresh_config();
        if is_region_supported(loc) && cfg.expected_ip == verified.exit_ip
            && cfg.proxy_port == verified.backend.upstream_port && rt.fast_control().0.is_open()
        {
            crate::exit_lease::record_verified_exit_lease_checked(
                &cfg, Some(loc), verified.colo.as_deref(), verified.observed_at, Some(verified.lease_epoch),
            );
        }
    }
    rt.audit_ring().record_restore(reason, verified.exit_ip, verified.expected_ip, verified.backend);
    rt.event_notify().notify_one();
}

/// Returns true ONLY when local loopback `TcpStream::connect` to `127.0.0.1:upstream_port` failed.
/// Post-connect `CONNECT` EOF (`"上游代理提前关闭连接"`) happens normally in Mihomo/Clash when a
/// remote target fails to dial and must wake the supervisor rather than tripping all live tunnels.
pub fn is_local_backend_connect_error(err: &str) -> bool {
    err.contains("无法连接上游代理") || err.contains("上游代理连接超时")
}

/// Immediate 0ms fail-closed trip triggered from the data plane when local `proxy_port` refuses/drops TCP.
pub async fn trip_on_backend_connect_loss(rt: &Arc<GateRuntime>, upstream_port: u16) {
    let Some(v) = rt.verifier() else { return };
    let open_seq = rt.current_mode_seq();
    if !rt.fast_control().0.is_open() { return; }
    trip_from_supervisor(rt, &v, Some(open_seq), "backend_restart", upstream_port, port_only_backend(upstream_port, None), None).await;
}

/// Enforce mandatory proxy-port exit IP verification and execute `"open"` / `"resume"` / `"open_auto"`.
pub async fn apply_ipc_open(
    rt: &Arc<GateRuntime>,
    req: &crate::gate_ipc::GateControlRequest,
    is_auto: bool,
) -> (bool, Option<String>, std::io::Result<()>) {
    let refuse_paused = is_auto || req.cmd == "verify_now";
    if refuse_paused && rt.fast_control().0 == GateMode::Paused {
        return (false, Some("已暂停，未更改保护状态".into()), Ok(()));
    }
    let owned_seq = if req.cmd == "open_switch" {
        let Some(seq) = req.reason.as_deref().and_then(|owner| rt.owned_pause_seq(owner)) else {
            return (false, Some("暂停状态已变化，未自动恢复".into()), Ok(()));
        };
        Some(seq)
    } else { None };
    match verify_before_ipc_open(rt, req.upstream_port, is_auto).await {
        Ok(Some((seq, target_port, v, verified))) => match rt.open_with_route(owned_seq.or(Some(seq)), refuse_paused, Some(target_port), req.telemetry_block_enabled, Some(verified.verified_utun.clone())).await {
            Ok(true) => {
                if !is_auto { rt.flap_guard().clear_cooldown(); }
                let rt_c = Arc::clone(rt);
                let v_c = Arc::clone(&v);
                let reason_c = req.reason.clone();
                let _ = tokio::task::spawn_blocking(move || commit_verified_restore(&rt_c, &v_c, verified, reason_c.as_deref())).await;
                (true, None, Ok(()))
            }
            Ok(false) => {
                let msg = if is_auto { "断线保护当前处于暂停或已切换状态，未自动恢复" } else { "出口校验期间保护状态已变化，已中止恢复放行" };
                (false, Some(msg.to_string()), Ok(()))
            }
            Err(e) => (true, None, Err(e)),
        },
        Ok(None) if refuse_paused => match rt.try_open_auto_async(req.upstream_port, req.telemetry_block_enabled).await {
            Ok(true) => (true, None, Ok(())),
            Ok(false) => (false, Some("断线保护当前处于暂停或已切换状态，未自动恢复".to_string()), Ok(())),
            Err(e) => (true, None, Err(e)),
        },
        Ok(None) => match rt.try_open_checked_async(owned_seq, false, req.upstream_port, req.telemetry_block_enabled).await {
            Ok(true) => (true, None, Ok(())),
            Ok(false) => (false, Some("保护状态已变化，未恢复放行".into()), Ok(())),
            Err(e) => (true, None, Err(e)),
        },
        Err(msg) => (false, Some(msg), Ok(())),
    }
}

/// Enforce mandatory proxy-port exit IP verification before `"open"` / `"resume"` / `"open_auto"`.
pub async fn verify_before_ipc_open(
    rt: &Arc<GateRuntime>,
    req_upstream_port: Option<u16>,
    is_auto: bool,
) -> Result<Option<(u64, u16, Arc<GateVerifierConfig>, VerifiedExit)>, String> {
    if req_upstream_port.is_some_and(|p| !crate::vpn::valid_upstream(p, rt.gate_port())) {
        return Err("无效上游端口".into());
    }
    let Some(verifier) = rt.verifier() else {
        return Ok(None);
    };
    let (mode, cur_up, _) = rt.fast_control();
    if is_auto && mode == GateMode::Paused {
        return Err("断线保护当前处于暂停或已切换状态，未自动恢复".to_string());
    }
    if is_auto {
        if let Some(rem) = rt.flap_guard().auto_reopen_cooldown_remaining() {
            return Err(format!(
                "检测到短时间内频繁切节点或网络抖动，已锁定自动放行（剩余 {}s，稳定后自动恢复或手动确认恢复）",
                rem.as_secs().max(1)
            ));
        }
    }
    let start_seq = rt.current_mode_seq();
    let v_port = Arc::clone(&verifier);
    let fresh_port = tokio::task::spawn_blocking(move || v_port.fresh_config().proxy_port)
        .await
        .unwrap_or(cur_up);
    let target_port = req_upstream_port.unwrap_or(fresh_port);
    if !crate::vpn::valid_upstream(target_port, rt.gate_port()) { return Err("无效上游端口".into()); }
    let start_seq = if mode.is_open() && target_port != cur_up {
        rt.cut_checked_with_observed(
            GateMode::FrozenSleep, Some("exit_verifying".into()), None, Some(start_seq), true, None,
        ).await.map_err(|err| err.to_string())?
            .ok_or_else(|| "上游端口切换期间保护状态已变化".to_string())?
    } else {
        start_seq
    };
    let reason = rt.current_reason();
    let verify = verify_exit_for_restore_with_client(&verifier, target_port, None, reason.as_deref());
    // Bound the entire recovery inside the IPC deadline. A late result must not reopen the gate.
    match tokio::time::timeout(Duration::from_secs(8), verify).await
        .unwrap_or_else(|_| Err(Box::new(ExitVerifyFailure {
            reason: "network_unverified", observed_exit_ip: None, expected_ip: None,
            backend: port_only_backend(target_port, None), message: "出口核验超时，未恢复放行".into(),
        }))) {
        Ok(verified) => {
            if rt.current_mode_seq() != start_seq {
                return Err("出口校验期间保护状态已变化，已中止恢复放行".to_string());
            }
            Ok(Some((start_seq, target_port, verifier, verified)))
        }
        Err(fail) => {
            if rt.fast_control().0.is_open() {
                let _ = rt.cut_checked_with_observed(GateMode::TrippedDrift, Some(fail.reason.to_string()), None, Some(start_seq), true, fail.observed_exit_ip.clone()).await;
            } else if mode != GateMode::Paused {
                rt.set_observed_exit_ip_if_closed(start_seq, fail.observed_exit_ip.clone());
            }
            if fail.reason == "direct_mode" {
                spawn_post_trip_audit(Arc::clone(rt), start_seq, Some(fail.reason.into()), None);
            } else {
                rt.audit_ring().record_trip(Some(fail.reason), fail.observed_exit_ip, fail.expected_ip, Some(fail.backend));
                rt.event_notify().notify_one();
            }
            Err(fail.message)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(mode: &str, pairs: &[(&str, &str)], direct_conn: bool) -> MihomoControlState {
        MihomoControlState {
            mode: mode.to_string(),
            selections: pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            peer_pid: None,
            direct_claude_connection: direct_conn,
        }
    }

    #[test]
    fn vpn_backend_ignores_stale_controller() {
        let mut stale = state("direct", &[], true);
        stale.peer_pid = Some(std::process::id());
        let (backend, listener) = capture_backend_snapshot(0, Some(&stale), None);
        assert!(listener.is_none());
        assert_eq!(backend, port_only_backend(0, None));
    }

    #[test]
    fn mihomo_violation_catches_direct_mode_selected_direct_and_route_change() {
        assert_eq!(check_mihomo_violation(&state("direct", &[], false), None, None), Some("direct_mode"));
        assert_eq!(
            check_mihomo_violation(&state("global", &[("GLOBAL", "DIRECT")], false), None, None),
            Some("direct_mode")
        );
        assert_eq!(
            check_mihomo_violation(&state("rule", &[("Claude", "DIRECT")], false), Some("Claude"), None),
            Some("direct_mode")
        );
        // Unbound rule mode ignores unrelated domestic DIRECT groups, catches Claude/Proxy DIRECT.
        assert_eq!(
            check_mihomo_violation(
                &state("rule", &[("🎯 全球直连", "DIRECT"), ("PROXY", "US-LA-01")], false),
                None,
                None
            ),
            None
        );
        assert_eq!(
            check_mihomo_violation(
                &state("rule", &[("🎯 全球直连", "DIRECT"), ("PROXY", "DIRECT")], false),
                None,
                None
            ),
            Some("direct_mode")
        );
        assert_eq!(
            check_mihomo_violation(&state("rule", &[("PROXY", "US-LA-01")], true), Some("PROXY"), None),
            Some("direct_mode")
        );
        let base = MihomoBaseline { mode: "rule".into(), chain: vec!["PROXY=US-LA-01".into()] };
        assert_eq!(
            check_mihomo_violation(&state("rule", &[("PROXY", "HK-02")], false), Some("PROXY"), Some(&base)),
            Some("route_changed")
        );
    }

    #[test]
    fn route_guard_rejects_missing_global_and_detects_unbound_rule_switch() {
        assert_eq!(check_mihomo_violation(&state("global", &[], false), None, None), Some("network_unverified"));
        let rule = state("rule", &[("GLOBAL", "DIRECT"), ("PROXY", "A")], false);
        assert_eq!(format_selected_node(&rule, None).as_deref(), Some("PROXY=A"));
        let prev = MihomoBaseline { mode: "rule".into(), chain: active_mihomo_chain(&rule, None) };
        let changed = state("rule", &[("GLOBAL", "DIRECT"), ("PROXY", "B")], false);
        assert_eq!(check_mihomo_violation(&changed, None, Some(&prev)), Some("route_changed"));
    }

    #[test]
    fn remote_connect_eof_is_not_classified_as_local_backend_crash() {
        assert!(is_local_backend_connect_error("无法连接上游代理 127.0.0.1:7897: Connection refused"));
        assert!(is_local_backend_connect_error("上游代理连接超时"));
        assert!(!is_local_backend_connect_error("上游代理提前关闭连接"));
        assert!(!is_local_backend_connect_error("读取上游 CONNECT 响应超时"));
        assert!(!is_local_backend_connect_error("上游代理拒绝隧道: HTTP/1.1 502 Bad Gateway"));
    }
}
