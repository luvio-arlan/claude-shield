//! Event-driven gate supervisor and mandatory pre-restore proxy exit verification.
//!
//! Eliminates the radar polling gap by running inside `gate-daemon` itself:
//! - Reacts immediately to `utun` changes (`PF_ROUTE`), proxy backend exit (`EVFILT_PROC NOTE_EXIT`),
//!   backend PID/socket/port rebuilds, and Clash/Mihomo `direct` / `DIRECT` switches;
//! - Enforces a live exit-IP check strictly through `127.0.0.1:proxy_port` before any `gate_restore`;
//! - Populates full forensic audit records (`gate-audit.jsonl`) off the 0ms data path.

use crate::config::ShieldConfig;
use crate::gate_audit::{ProxyBackendInfo, SourceProcessInfo};
use crate::gate_net_watch::{
    find_tcp_listener_process, lookup_tcp_client_process, pid_identity, snapshot_utun_ipv4,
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
const POST_TRIP_OBSERVE_TIMEOUT: Duration = Duration::from_millis(1800);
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
        ShieldConfig::from_home(self.home_dir.clone())
    }

    fn snapshot_utun(&self) -> BTreeMap<String, Vec<Ipv4Addr>> {
        if let Some(ref f) = self.utun_override {
            f()
        } else {
            snapshot_utun_ipv4()
        }
    }

    fn snapshot_topology(&self) -> BTreeMap<String, Vec<Ipv4Addr>> {
        if let Some(ref f) = self.utun_override {
            f()
        } else {
            crate::pcb_watch::snapshot_network_topology_ipv4()
        }
    }
}

#[derive(Debug, Clone)]
pub struct VerifiedExit {
    pub exit_ip: String,
    pub expected_ip: String,
    pub loc: Option<String>,
    pub colo: Option<String>,
    pub backend: ProxyBackendInfo,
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
    s.trim().eq_ignore_ascii_case("direct")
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
        "claude", "anthropic", "openai", "proxy", "proxies",
        "节点选择", "手动切换", "选择节点", "默认代理", "代理",
    ];
    included.iter().any(|k| lower.contains(k))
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
    if state.mode != "global" && bound_group.filter(|g| !g.is_empty()).is_none() {
        for group in state.selections.keys() {
            if is_primary_proxy_group(group) {
                let g_chain = resolve_leaf_chain(&state.selections, group);
                if chain_hits_direct(&g_chain) {
                    return Some("direct_mode");
                }
            }
        }
    }
    if let Some(prev) = baseline {
        if state.mode != prev.mode {
            return Some("route_changed");
        }
        if !chain.is_empty() && !prev.chain.is_empty() && chain != prev.chain {
            return Some("route_changed");
        }
    }
    None
}

fn format_selected_node(state: &MihomoControlState, bound_group: Option<&str>) -> Option<String> {
    let chain = active_mihomo_chain(state, bound_group);
    if !chain.is_empty() {
        return Some(chain.join(" -> "));
    }
    state
        .selections
        .get("GLOBAL")
        .map(|n| format!("GLOBAL={}", n))
}

fn port_only_backend(upstream_port: u16, mihomo_mode: Option<String>) -> ProxyBackendInfo {
    ProxyBackendInfo { upstream_port, pid: None, process: None, mihomo_mode, selected_node: None }
}

fn capture_backend_snapshot(
    upstream_port: u16,
    mihomo_state: Option<&MihomoControlState>,
    bound_group: Option<&str>,
) -> (ProxyBackendInfo, Option<BackendListenerIdentity>) {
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

/// Mandatory live exit-IP check strictly through `127.0.0.1:<upstream_port>` before `gate_restore`.
pub async fn verify_exit_for_restore(verifier: &GateVerifierConfig, upstream_port: u16) -> Result<VerifiedExit, Box<ExitVerifyFailure>> {
    verify_exit_for_restore_with_client(verifier, upstream_port, None).await
}
pub(crate) async fn verify_exit_for_restore_with_client(
    verifier: &GateVerifierConfig, upstream_port: u16, warm_client: Option<&reqwest::Client>,
) -> Result<VerifiedExit, Box<ExitVerifyFailure>> {
    let cfg = verifier.fresh_config();
    let bound_group = active_profile(&cfg).mihomo_group;
    let ctl_override = verifier.mihomo_override.clone();
    let cfg_bg = cfg.clone();
    let mihomo_state = tokio::task::spawn_blocking(move || {
        mihomo_ctl::fetch_control_state(&cfg_bg, ctl_override.as_ref(), false)
    })
    .await
    .ok()
    .flatten();

    let bg = bound_group.clone();
    let m_clone = mihomo_state.clone();
    let (backend, _) = tokio::task::spawn_blocking(move || {
        capture_backend_snapshot(upstream_port, m_clone.as_ref(), bg.as_deref())
    })
    .await
    .unwrap_or_else(|_| (port_only_backend(upstream_port, mihomo_state.as_ref().map(|s| s.mode.to_owned())), None));

    let fail = |reason: &'static str, observed: Option<String>, exp: Option<String>, msg: String| {
        Err(Box::new(ExitVerifyFailure { reason, observed_exit_ip: observed, expected_ip: exp, backend: backend.clone(), message: msg }))
    };
    if !cfg.is_ip_configured() {
        return fail("unknown_exit", None, None, "未配置期望出口 IP，拒绝恢复放行".to_string());
    }
    if let Some(ref state) = mihomo_state {
        if check_mihomo_violation(state, bound_group.as_deref(), None) == Some("direct_mode") {
            let observed = observe_exit_ip_after_trip(verifier, upstream_port).await;
            return fail("direct_mode", observed, Some(cfg.expected_ip), "代理当前处于直连模式或指向 DIRECT，拒绝恢复放行".to_string());
        }
    }

    let deadline = Instant::now() + RESTORE_VERIFY_TIMEOUT;
    let built;
    let client = match warm_client {
        Some(c) => c,
        None => match build_warm_proxy_client(upstream_port, RESTORE_VERIFY_TIMEOUT) {
            Ok(c) => { built = c; &built }
            Err(_) => return fail("unknown_exit", None, Some(cfg.expected_ip), "无法初始化代理出口校验客户端，拒绝恢复放行".to_string()),
        },
    };
    let probed = fetch_trace(
        client,
        verifier.trace_url_override.as_deref(),
        &["https://claude.ai/cdn-cgi/trace", "https://claude.com/cdn-cgi/trace", "https://1.1.1.1/cdn-cgi/trace"],
        deadline,
    )
    .await;
    let Some((exit_ip, loc, colo)) = probed else {
        return fail("offline", Some("unreachable".into()), Some(cfg.expected_ip), format!("无法经由本地代理 127.0.0.1:{} 校验真实出口 IP，拒绝恢复放行", upstream_port));
    };
    if exit_ip != cfg.expected_ip {
        let msg = format!("出口 IP 校验未通过（实际: {}，期望: {}），拒绝恢复放行", exit_ip, cfg.expected_ip);
        return fail("drift", Some(exit_ip), Some(cfg.expected_ip), msg);
    }
    if let Some(ref country) = loc {
        if !is_region_supported(country) {
            return fail("drift", Some(exit_ip), Some(cfg.expected_ip), format!("代理出口地区 ({}) 不受支持，拒绝恢复放行", country));
        }
    }
    Ok(VerifiedExit { exit_ip, expected_ip: cfg.expected_ip, loc, colo, backend })
}

/// Best-effort post-cut observation of the real exit IP (always called AFTER 0ms TCP RST).
/// Direct (no-proxy) fallback NEVER touches `claude.ai`, querying only `1.1.1.1`.
pub async fn observe_exit_ip_after_trip(
    verifier: &GateVerifierConfig,
    upstream_port: u16,
) -> Option<String> {
    let deadline = Instant::now() + POST_TRIP_OBSERVE_TIMEOUT;
    let proxy_urls = ["https://claude.ai/cdn-cgi/trace", DIRECT_SAFE_TRACE_URL];
    if let Ok(pc) = build_warm_proxy_client(upstream_port, Duration::from_millis(1000)) {
        if let Some((ip, _, _)) = fetch_trace(&pc, verifier.trace_url_override.as_deref(), &proxy_urls, deadline).await {
            return Some(ip);
        }
    }
    if let Ok(dc) = build_warm_direct_client(Duration::from_millis(900)) {
        if let Some((ip, _, _)) = fetch_trace(&dc, verifier.trace_url_override.as_deref(), &[DIRECT_SAFE_TRACE_URL], deadline).await {
            return Some(ip);
        }
    }
    Some("unreachable".to_string())
}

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
    raw_reason: Option<String>,
    provided_observed_ip: Option<String>,
) {
    tokio::spawn(async move {
        let (_, upstream_port, _) = rt.fast_control();
        let verifier = rt.verifier();
        let (expected_ip, backend, observed) = if let Some(v) = verifier {
            let cfg = v.fresh_config();
            let expected = cfg.is_ip_configured().then_some(cfg.expected_ip.clone());
            let prof = active_profile(&cfg);
            let bg = prof.mihomo_group;
            let ctl_ov = v.mihomo_override.clone();
            let cfg_snap = cfg.clone();
            let backend = tokio::task::spawn_blocking(move || {
                let m = mihomo_ctl::fetch_control_state(&cfg_snap, ctl_ov.as_ref(), false);
                capture_backend_snapshot(upstream_port, m.as_ref(), bg.as_deref()).0
            })
            .await
            .ok();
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
        if observed.is_some() { rt.set_observed_exit_ip_if_closed(observed.clone()); }
        rt.audit_ring()
            .record_trip(raw_reason.as_deref(), observed, expected_ip, backend);
        rt.event_notify().notify_one();
    });
}

async fn tcp_port_reachable(port: u16) -> bool {
    if port == 0 { return false; }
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
    if !rt.cut_checked_with_observed(GateMode::TrippedDrift, Some(reason.to_string()), None, expected_seq, true, known_observed.clone()).await.unwrap_or(false) {
        return;
    }
    let v_cfg = Arc::clone(verifier);
    let expected = tokio::task::spawn_blocking(move || {
        let cfg = v_cfg.fresh_config();
        cfg.is_ip_configured().then_some(cfg.expected_ip)
    }).await.ok().flatten();
    let observed = match known_observed {
        Some(ip) => Some(ip),
        None => {
            let obs = observe_exit_ip_after_trip(verifier, upstream_port).await;
            rt.set_observed_exit_ip_if_closed(obs.clone());
            obs
        }
    };
    rt.audit_ring().record_trip(Some(reason), observed, expected, Some(backend));
    rt.event_notify().notify_one();
}

pub(crate) async fn trip_from_supervisor_pub(
    rt: &Arc<GateRuntime>, verifier: &Arc<GateVerifierConfig>, expected_seq: Option<u64>,
    reason: &'static str, upstream_port: u16, backend: ProxyBackendInfo,
) {
    trip_from_supervisor(rt, verifier, expected_seq, reason, upstream_port, backend, None).await;
}

struct SupervisorSample {
    bound_group: Option<String>,
    expected_ip: Option<String>,
    utun: BTreeMap<String, Vec<Ipv4Addr>>,
    topology: BTreeMap<String, Vec<Ipv4Addr>>,
    mihomo: Option<mihomo_ctl::MihomoControlState>,
    backend: ProxyBackendInfo,
    listener: Option<BackendListenerIdentity>,
}

async fn sample_supervisor_state(verifier: &Arc<GateVerifierConfig>, upstream_port: u16, active_tunnels: usize) -> SupervisorSample {
    let (ctl_override, v_utun) = (verifier.mihomo_override.clone(), Arc::clone(verifier));
    tokio::task::spawn_blocking(move || {
        let cfg_snap = v_utun.fresh_config();
        let bg_snap = active_profile(&cfg_snap).mihomo_group;
        let expected_ip = cfg_snap.is_ip_configured().then_some(cfg_snap.expected_ip.clone());
        let utun = v_utun.snapshot_utun();
        let topology = v_utun.snapshot_topology();
        let m = mihomo_ctl::fetch_control_state(&cfg_snap, ctl_override.as_ref(), active_tunnels > 0);
        let (backend, listener) = capture_backend_snapshot(upstream_port, m.as_ref(), bg_snap.as_deref());
        SupervisorSample { bound_group: bg_snap, expected_ip, utun, topology, mihomo: m, backend, listener }
    }).await.unwrap_or_else(|_| SupervisorSample {
        bound_group: None, expected_ip: None, utun: BTreeMap::new(), topology: BTreeMap::new(),
        mihomo: None, backend: port_only_backend(upstream_port, None), listener: None,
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
        let mut sentinel = SentinelProbePool::new(rt.fast_control().1);
        let mut reverify_attempt: usize = 0;

        loop {
            if *shutdown_rx.borrow() { break; }
            let open_seq = rt.current_mode_seq();
            let (mode, upstream_port, _) = rt.fast_control();
            if !mode.is_open() {
                baseline = None;
                if let Some(ref p) = pump { p.watch_pid(None); }
                if wait_and_auto_reverify(&rt, &verifier, &mut sentinel, &wake, &mut signal_rx, &mut shutdown_rx, &mut reverify_attempt).await { break; }
                continue;
            }
            reverify_attempt = 0;

            let active_tunnels = rt.status_brief().active_tunnels;
            let sample = sample_supervisor_state(&verifier, upstream_port, active_tunnels).await;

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
                        let probe_verdict = tokio::select! {
                            biased;
                            _ = shutdown_rx.changed() => { if *shutdown_rx.borrow() { break; } None }
                            _ = signal_rx.changed() => None,
                            _ = wake.notified() => { rt.anomaly().request_reverify(); None }
                            v = sentinel.verify_live(&verifier, upstream_port, exp_ip, has_tun, prev.exit.as_ref()) => Some(v),
                        };
                        match probe_verdict {
                            Some(SentinelVerdict::Ok { loc, colo, fingerprint, .. }) => {
                                prev.exit = Some(fingerprint);
                                prev.last_sentinel_check = Instant::now();
                                refresh_lease_async(&verifier, loc, colo).await;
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

            tokio::select! {
                _ = shutdown_rx.changed() => if *shutdown_rx.borrow() { break; },
                _ = signal_rx.changed() => {}
                _ = wake.notified() => { rt.anomaly().request_reverify(); }
                _ = tokio::time::sleep(poll_interval) => {}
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
        if is_region_supported(loc) {
            crate::exit_lease::record_verified_exit_lease(&verifier.fresh_config(), Some(loc.as_str()), verified.colo.as_deref());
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
    let Some(v) = rt.verifier() else {
        return;
    };
    let open_seq = rt.current_mode_seq();
    if !rt.fast_control().0.is_open() {
        return;
    }
    let backend = port_only_backend(upstream_port, None);
    trip_from_supervisor(rt, &v, Some(open_seq), "backend_restart", upstream_port, backend, None).await;
}

/// Enforce mandatory proxy-port exit IP verification and execute `"open"` / `"resume"` / `"open_auto"`.
pub async fn apply_ipc_open(
    rt: &Arc<GateRuntime>,
    req: &crate::gate_ipc::GateControlRequest,
    is_auto: bool,
) -> (bool, Option<String>, std::io::Result<()>) {
    let owned_seq = if req.cmd == "open_switch" {
        let Some(seq) = req.reason.as_deref().and_then(|owner| rt.owned_pause_seq(owner)) else {
            return (false, Some("暂停状态已变化，未自动恢复".into()), Ok(()));
        };
        Some(seq)
    } else { None };
    match verify_before_ipc_open(rt, req.upstream_port, is_auto).await {
        Ok(Some((seq, target_port, v, verified))) => match rt.try_open_checked_async(owned_seq.or(Some(seq)), is_auto, Some(target_port), req.telemetry_block_enabled).await {
            Ok(true) => {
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
        Ok(None) if is_auto => match rt.try_open_auto_async(req.upstream_port, req.telemetry_block_enabled).await {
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
    let target_port = req_upstream_port
        .filter(|&p| p > 0 && p != rt.gate_port())
        .or_else(|| (fresh_port > 0 && fresh_port != rt.gate_port()).then_some(fresh_port))
        .unwrap_or(cur_up);
    match verify_exit_for_restore(&verifier, target_port).await {
        Ok(verified) => {
            if rt.current_mode_seq() != start_seq {
                return Err("出口校验期间保护状态已变化，已中止恢复放行".to_string());
            }
            if !is_auto {
                rt.flap_guard().clear_cooldown();
            }
            Ok(Some((start_seq, target_port, verifier, verified)))
        }
        Err(fail) => {
            if rt.fast_control().0.is_open() {
                let _ = rt.cut_checked_with_observed(GateMode::TrippedDrift, Some(fail.reason.to_string()), None, Some(start_seq), true, fail.observed_exit_ip.clone()).await;
            }
            rt.audit_ring().record_trip(Some(fail.reason), fail.observed_exit_ip, fail.expected_ip, Some(fail.backend));
            rt.event_notify().notify_one();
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
    fn remote_connect_eof_is_not_classified_as_local_backend_crash() {
        assert!(is_local_backend_connect_error("无法连接上游代理 127.0.0.1:7897: Connection refused"));
        assert!(is_local_backend_connect_error("上游代理连接超时"));
        assert!(!is_local_backend_connect_error("上游代理提前关闭连接"));
        assert!(!is_local_backend_connect_error("读取上游 CONNECT 响应超时"));
        assert!(!is_local_backend_connect_error("上游代理拒绝隧道: HTTP/1.1 502 Bad Gateway"));
    }
}
