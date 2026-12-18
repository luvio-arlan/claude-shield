//! v8.0 Proxy-Agnostic Zero-Trust Network Sentinel & Anti-Flap Circuit Breaker.
//!
//! Runs autonomously inside `gate-daemon` with zero dependency on any specific proxy client:
//! - Tracks data-plane upstream reset/disconnect waves across Claude tunnels (catches in-process
//!   hot-reload / node switches where backend PID, socket generation, and `utun` stay unchanged).
//! - Runs a warm-socket continuous exit-IP + split-egress transit-hop + TUN-leak verifier.
//! - Latches a 30s auto-reopen cooldown (`FlapGuard`) on rapid repeated protective trips (3+/120s).

use crate::gate_audit::ProxyBackendInfo;
use crate::gate_supervisor::GateVerifierConfig;
use crate::probe::{is_valid_ip_str, parse_cf_trace, read_bounded_text, MAX_TRACE_BODY_BYTES};
use crate::purity_score::is_region_supported;
use reqwest::{Client, Proxy};
use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const WAVE_WINDOW: Duration = Duration::from_millis(1500);
const WAVE_THRESHOLD: usize = 2;
const ACTIVE_TRAFFIC_WINDOW_MS: u64 = 30_000;

pub(crate) const ACTIVE_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(4);
pub(crate) const IDLE_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(20);
const SENTINEL_PROBE_TIMEOUT: Duration = Duration::from_millis(3200);
const TRANSIT_PROBE_TIMEOUT: Duration = Duration::from_millis(2200);

const FLAP_WINDOW: Duration = Duration::from_secs(120);
const FLAP_TRIP_THRESHOLD: usize = 3;
const FLAP_COOLDOWN: Duration = Duration::from_secs(30);

const CLAUDE_TRACE_URLS: &[&str] = &[
    "https://claude.ai/cdn-cgi/trace",
    "https://claude.com/cdn-cgi/trace",
];
const TRANSIT_TRACE_URL: &str = "https://cp.cloudflare.com/cdn-cgi/trace";
pub(crate) const DIRECT_SAFE_TRACE_URL: &str = "https://1.1.1.1/cdn-cgi/trace";

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Lock-free / bounded hot-path detector for synchronized upstream disconnect waves.
pub struct UpstreamAnomalyTracker {
    wave: Mutex<VecDeque<Instant>>,
    force_reverify: AtomicBool,
    last_claude_activity_ms: AtomicU64,
}

impl Default for UpstreamAnomalyTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl UpstreamAnomalyTracker {
    pub fn new() -> Self {
        Self {
            wave: Mutex::new(VecDeque::with_capacity(16)),
            force_reverify: AtomicBool::new(false),
            last_claude_activity_ms: AtomicU64::new(0),
        }
    }

    #[inline]
    pub fn mark_claude_activity(&self) {
        self.last_claude_activity_ms.store(now_ms(), Ordering::Relaxed);
    }

    pub fn has_recent_claude_activity(&self) -> bool {
        let last = self.last_claude_activity_ms.load(Ordering::Relaxed);
        last > 0 && now_ms().saturating_sub(last) <= ACTIVE_TRAFFIC_WINDOW_MS
    }

    /// Record an upstream-side disconnect on a Claude service tunnel.
    /// Returns `true` when an abrupt upstream RST or synchronized multi-tunnel wave (2+ in 1.5s)
    /// indicates a proxy reload or node switch requiring immediate 0ms fail-closed cut.
    pub fn record_upstream_anomaly(&self, abrupt_reset: bool) -> bool {
        self.force_reverify.store(true, Ordering::Release);
        let now = Instant::now();
        if let Ok(mut q) = self.wave.lock() {
            while q.front().is_some_and(|t| now.saturating_duration_since(*t) > WAVE_WINDOW) {
                q.pop_front();
            }
            if q.len() >= 32 {
                q.pop_front();
            }
            q.push_back(now);
            return abrupt_reset || q.len() >= WAVE_THRESHOLD;
        }
        abrupt_reset
    }

    #[inline]
    pub fn request_reverify(&self) {
        self.force_reverify.store(true, Ordering::Release);
    }

    #[inline]
    pub fn take_reverify_requested(&self) -> bool {
        self.force_reverify.swap(false, Ordering::AcqRel)
    }

    pub fn reset(&self) {
        self.force_reverify.store(false, Ordering::Release);
        if let Ok(mut q) = self.wave.lock() {
            q.clear();
        }
    }
}

/// Protective reasons that indicate network/node instability (excludes sleep & manual pauses).
pub fn is_protective_flap_reason(raw: Option<&str>) -> bool {
    matches!(
        raw.unwrap_or(""),
        "drift"
            | "ip_drift"
            | "region_banned"
            | "route_changed"
            | "transit_hop"
            | "tun_region_leak"
            | "network_changed"
            | "utun_changed"
            | "backend_restart"
            | "upstream_wave_drop"
            | "direct_mode"
            | "offline"
            | "upstream_down"
            | "tun_lost"
            | "aegis_exit_check"
    )
}

/// Reasons eligible for autonomous warm-socket re-verification and instant reopen inside `gate-daemon`.
/// Excludes explicit pauses, sleep, cold boot, purify completion, and corrupted state files.
pub(crate) fn is_auto_reopen_eligible(raw: Option<&str>) -> bool {
    is_protective_flap_reason(raw) || matches!(raw, Some("exit_verifying" | "network_unverified"))
}

/// Anti-flap circuit breaker: latches a 30s auto-reopen cooldown after 3+ protective trips in 120s.
pub struct FlapGuard {
    state: Mutex<FlapState>,
}

struct FlapState {
    trips: VecDeque<Instant>,
    cooldown_until: Option<Instant>,
}

impl Default for FlapGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl FlapGuard {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(FlapState {
                trips: VecDeque::with_capacity(8),
                cooldown_until: None,
            }),
        }
    }

    pub fn record_trip(&self, raw_reason: Option<&str>) -> bool {
        self.record_trip_at(raw_reason, Instant::now())
    }

    pub(crate) fn record_trip_at(&self, raw_reason: Option<&str>, now: Instant) -> bool {
        if !is_protective_flap_reason(raw_reason) {
            return false;
        }
        let Ok(mut st) = self.state.lock() else { return false };
        while st.trips.front().is_some_and(|t| now.saturating_duration_since(*t) > FLAP_WINDOW) {
            st.trips.pop_front();
        }
        if st.trips.len() >= 16 {
            st.trips.pop_front();
        }
        st.trips.push_back(now);
        if st.trips.len() >= FLAP_TRIP_THRESHOLD {
            st.cooldown_until = Some(now + FLAP_COOLDOWN);
            return true;
        }
        false
    }

    pub fn auto_reopen_cooldown_remaining(&self) -> Option<Duration> {
        self.auto_reopen_cooldown_at(Instant::now())
    }

    pub(crate) fn auto_reopen_cooldown_at(&self, now: Instant) -> Option<Duration> {
        let mut st = self.state.lock().ok()?;
        match st.cooldown_until {
            Some(until) if until > now => Some(until.saturating_duration_since(now)),
            Some(_) => {
                st.cooldown_until = None;
                None
            }
            None => None,
        }
    }

    pub fn clear_cooldown(&self) {
        if let Ok(mut st) = self.state.lock() {
            st.cooldown_until = None;
            st.trips.clear();
        }
    }
}

/// Warm-socket continuous exit-IP, split-egress transit-hop, and TUN-leak sentinel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitFingerprint {
    pub claude_ip: String,
    pub transit_ip: Option<String>,
    pub tun_verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SentinelVerdict {
    Ok {
        exit_ip: String,
        loc: Option<String>,
        colo: Option<String>,
        fingerprint: ExitFingerprint,
    },
    Trip {
        reason: &'static str,
        observed_ip: Option<String>,
    },
}

pub struct SentinelProbePool {
    proxy_port: u16,
    proxy_client: Option<Client>,
    direct_client: Option<Client>,
}

impl SentinelProbePool {
    pub fn new(proxy_port: u16) -> Self {
        Self { proxy_port, proxy_client: None, direct_client: None }
    }

    pub fn reset(&mut self) {
        self.proxy_client = None;
        self.direct_client = None;
    }

    pub(crate) fn proxy_client(&mut self, upstream_port: u16) -> Option<&Client> {
        if self.proxy_port != upstream_port {
            self.proxy_port = upstream_port;
            self.proxy_client = None;
        }
        if self.proxy_client.is_none() {
            self.proxy_client = build_warm_proxy_client(upstream_port, SENTINEL_PROBE_TIMEOUT).ok();
        }
        self.proxy_client.as_ref()
    }

    fn direct_client(&mut self) -> Option<&Client> {
        if self.direct_client.is_none() {
            self.direct_client = build_warm_direct_client(TRANSIT_PROBE_TIMEOUT).ok();
        }
        self.direct_client.as_ref()
    }

    /// Execute one live exit-IP + transit-hop + TUN-leak check while the gate is open.
    pub async fn verify_live(
        &mut self,
        verifier: &GateVerifierConfig,
        upstream_port: u16,
        expected_ip: &str,
        has_active_tun: bool,
        baseline: Option<&ExitFingerprint>,
    ) -> SentinelVerdict {
        let override_url = verifier.trace_url_override.as_deref();
        let deadline = Instant::now() + SENTINEL_PROBE_TIMEOUT;
        let first = if let Some(client) = self.proxy_client(upstream_port) {
            fetch_trace(client, override_url, CLAUDE_TRACE_URLS, deadline).await
        } else {
            None
        };
        let probed = match first {
            Some(hit) => Some(hit),
            None => {
                self.proxy_client = None;
                let retry_deadline = Instant::now() + SENTINEL_PROBE_TIMEOUT;
                match self.proxy_client(upstream_port) {
                    Some(fresh) => fetch_trace(fresh, override_url, CLAUDE_TRACE_URLS, retry_deadline).await,
                    None => None,
                }
            }
        };
        let Some((exit_ip, loc, colo)) = probed else {
            return SentinelVerdict::Trip { reason: "offline", observed_ip: Some("unreachable".into()) };
        };
        if exit_ip != expected_ip {
            return SentinelVerdict::Trip { reason: "ip_drift", observed_ip: Some(exit_ip) };
        }
        if let Some(ref cc) = loc {
            if !is_region_supported(cc) {
                return SentinelVerdict::Trip { reason: "region_banned", observed_ip: Some(exit_ip) };
            }
        }

        // Skip external transit/TUN secondary probes under hermetic mock trace_url_override tests.
        let mut transit_ip = baseline.and_then(|b| b.transit_ip.clone());
        let mut tun_verified = baseline.is_some_and(|b| b.tun_verified);

        if override_url.is_none() {
            let t_deadline = Instant::now() + TRANSIT_PROBE_TIMEOUT;
            if let Some(client) = self.proxy_client(upstream_port) {
                if let Some((tip, tloc, _)) = fetch_trace(client, None, &[TRANSIT_TRACE_URL], t_deadline).await {
                    if let Some(ref cc) = tloc {
                        if !is_region_supported(cc) {
                            return SentinelVerdict::Trip { reason: "transit_hop", observed_ip: Some(tip) };
                        }
                    }
                    if let Some(ref prev_tip) = transit_ip {
                        if prev_tip != &tip {
                            return SentinelVerdict::Trip { reason: "transit_hop", observed_ip: Some(tip) };
                        }
                    } else {
                        transit_ip = Some(tip);
                    }
                }
            }

            if has_active_tun {
                let d_deadline = Instant::now() + TRANSIT_PROBE_TIMEOUT;
                if let Some(dc) = self.direct_client() {
                    if let Some((dip, dloc, _)) = fetch_trace(dc, None, &[DIRECT_SAFE_TRACE_URL], d_deadline).await {
                        let region_ok = dloc.as_deref().map(is_region_supported).unwrap_or(true);
                        if tun_verified {
                            if !region_ok {
                                return SentinelVerdict::Trip { reason: "tun_region_leak", observed_ip: Some(dip) };
                            }
                            if dip != expected_ip {
                                return SentinelVerdict::Trip { reason: "ip_drift", observed_ip: Some(dip) };
                            }
                        } else if dip == expected_ip && region_ok {
                            tun_verified = true;
                        }
                    }
                }
            }
        }

        SentinelVerdict::Ok {
            exit_ip: exit_ip.clone(),
            loc,
            colo,
            fingerprint: ExitFingerprint { claude_ip: exit_ip, transit_ip, tun_verified },
        }
    }
}

pub(crate) fn build_warm_proxy_client(upstream_port: u16, timeout: Duration) -> Result<Client, reqwest::Error> {
    let proxy_url = format!("http://127.0.0.1:{}", upstream_port);
    let proxy = Proxy::all(&proxy_url)?.no_proxy(None);
    Client::builder()
        .proxy(proxy)
        .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
        .user_agent("curl/8.7.1")
        .timeout(timeout)
        .connect_timeout(timeout.min(Duration::from_secs(2)))
        .pool_max_idle_per_host(2)
        .pool_idle_timeout(Duration::from_secs(45))
        .tcp_nodelay(true)
        .build()
}

pub(crate) fn build_warm_direct_client(timeout: Duration) -> Result<Client, reqwest::Error> {
    Client::builder()
        .no_proxy()
        .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
        .user_agent("curl/8.7.1")
        .timeout(timeout)
        .connect_timeout(timeout.min(Duration::from_secs(2)))
        .pool_max_idle_per_host(2)
        .pool_idle_timeout(Duration::from_secs(30))
        .tcp_nodelay(true)
        .build()
}

pub(crate) async fn fetch_trace(
    client: &Client,
    override_url: Option<&str>,
    default_urls: &[&str],
    deadline: Instant,
) -> Option<(String, Option<String>, Option<String>)> {
    let single = [override_url.unwrap_or("")];
    let urls: &[&str] = if override_url.is_some() { &single } else { default_urls };
    for &url in urls {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            break;
        }
        let Ok(Ok(resp)) = tokio::time::timeout(rem, client.get(url).send()).await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let rem_body = deadline.saturating_duration_since(Instant::now());
        let Ok(Some(body)) = tokio::time::timeout(
            rem_body.max(Duration::from_millis(250)),
            read_bounded_text(resp, MAX_TRACE_BODY_BYTES),
        )
        .await
        else {
            continue;
        };
        let trace = parse_cf_trace(&body);
        if is_valid_ip_str(&trace.ip) {
            return Some((trace.ip, trace.loc, trace.colo));
        }
        let plain = body.trim();
        if is_valid_ip_str(plain) {
            return Some((plain.to_string(), None, None));
        }
    }
    None
}

/// Immediate 0ms fail-closed trip triggered from the data plane on an upstream disconnect wave.
pub async fn trip_on_upstream_wave(
    rt: &std::sync::Arc<crate::proxy_gate::GateRuntime>,
    upstream_port: u16,
) {
    let Some(v) = rt.verifier() else { return };
    let open_seq = rt.current_mode_seq();
    if !rt.fast_control().0.is_open() {
        return;
    }
    let backend = ProxyBackendInfo {
        upstream_port,
        pid: None,
        process: None,
        mihomo_mode: None,
        selected_node: None,
    };
    crate::gate_supervisor::trip_from_supervisor_pub(
        rt,
        &v,
        Some(open_seq),
        "upstream_wave_drop",
        upstream_port,
        backend,
    )
    .await;
}

/// Compute adaptive sentinel heartbeat interval based on live Claude activity.
pub(crate) fn heartbeat_interval(poll_interval: Duration, active_tunnels: usize, recent_claude: bool) -> Duration {
    if poll_interval < Duration::from_millis(250) {
        return poll_interval.saturating_mul(2).max(Duration::from_millis(80));
    }
    if active_tunnels > 0 || recent_claude {
        ACTIVE_HEARTBEAT_INTERVAL
    } else {
        IDLE_HEARTBEAT_INTERVAL
    }
}

pub(crate) fn proxy_config_watch_paths(cfg: &crate::config::ShieldConfig) -> Vec<std::path::PathBuf> {
    if !crate::aegis_install::is_real_home(cfg) {
        return Vec::new();
    }
    let home = &cfg.home_dir;
    let verge = home.join("Library/Application Support/io.github.clash-verge-rev.clash-verge-rev");
    [
        verge.clone(),
        verge.join("clash-verge.yaml"),
        verge.join("verge.yaml"),
        verge.join("cache.db"),
        verge.join("config.yaml"),
        home.join(".config/mihomo"),
        home.join(".config/mihomo/config.yaml"),
        home.join(".config/mihomo/cache.db"),
        home.join(".config/clash"),
        home.join(".config/clash/config.yaml"),
        home.join(".config/clearpath"),
        home.join(".config/clearpath/settings.json"),
        home.join(".config/clearpath/profiles"),
    ]
    .into_iter()
    .filter(|p| p.exists())
    .collect()
}

pub(crate) async fn refresh_lease_async(
    verifier: &std::sync::Arc<GateVerifierConfig>,
    loc: Option<String>,
    colo: Option<String>,
) {
    let Some(cc) = loc.filter(|c| is_region_supported(c)) else { return };
    let v = std::sync::Arc::clone(verifier);
    let _ = tokio::task::spawn_blocking(move || {
        crate::exit_lease::record_verified_exit_lease(&v.fresh_config(), Some(cc.as_str()), colo.as_deref());
    })
    .await;
}

fn direct_tun_compatible(expected_ip: &str, direct_hit: Option<&(String, Option<String>, Option<String>)>) -> bool {
    let Some((dip, dloc, _)) = direct_hit else { return true };
    let region_ok = dloc.as_deref().map(is_region_supported).unwrap_or(true);
    dip == expected_ip && region_ok
}

const REVERIFY_BACKOFF_MS: &[u64] = &[300, 500, 900, 1800, 3500];
const WAKE_REVERIFY_SETTLE: Duration = Duration::from_millis(120);

/// Autonomous warm-socket re-verification while the gate is closed after a transient/network/node trip.
/// Returns `true` when the supervisor should break and exit on shutdown.
pub(crate) async fn wait_and_auto_reverify(
    rt: &std::sync::Arc<crate::proxy_gate::GateRuntime>,
    verifier: &std::sync::Arc<GateVerifierConfig>,
    sentinel: &mut SentinelProbePool,
    wake: &tokio::sync::Notify,
    signal_rx: &mut tokio::sync::watch::Receiver<u64>,
    shutdown_rx: &mut tokio::sync::watch::Receiver<bool>,
    attempt: &mut usize,
) -> bool {
    let (mode, upstream_port, _) = rt.fast_control();
    let reason = rt.current_reason();
    let eligible = matches!(mode, crate::gate_policy::GateMode::TrippedDrift | crate::gate_policy::GateMode::FrozenSleep)
        && is_auto_reopen_eligible(reason.as_deref());
    if !eligible {
        *attempt = 0;
        tokio::select! {
            _ = shutdown_rx.changed() => return *shutdown_rx.borrow(),
            _ = signal_rx.changed() => return false,
        }
    }
    let delay = match rt.flap_guard().auto_reopen_cooldown_remaining() {
        Some(rem) => rem.min(FLAP_COOLDOWN),
        None => Duration::from_millis(REVERIFY_BACKOFF_MS[(*attempt).min(REVERIFY_BACKOFF_MS.len() - 1)]),
    };
    let woken = tokio::select! {
        _ = shutdown_rx.changed() => return *shutdown_rx.borrow(),
        _ = signal_rx.changed() => return false,
        _ = wake.notified() => true,
        _ = tokio::time::sleep(delay) => false,
    };
    if woken {
        *attempt = 0;
        tokio::select! {
            _ = shutdown_rx.changed() => return *shutdown_rx.borrow(),
            _ = signal_rx.changed() => return false,
            _ = tokio::time::sleep(WAKE_REVERIFY_SETTLE) => {}
        }
    }
    if rt.flap_guard().auto_reopen_cooldown_remaining().is_some() {
        return false;
    }
    let closed_seq = rt.current_mode_seq();
    let (cur_mode, cur_port, _) = rt.fast_control();
    if !matches!(cur_mode, crate::gate_policy::GateMode::TrippedDrift | crate::gate_policy::GateMode::FrozenSleep) {
        *attempt = 0;
        return false;
    }
    let target_port = if cur_port > 0 { cur_port } else { upstream_port };
    let warm = sentinel.proxy_client(target_port).cloned();
    let check_tun = verifier.trace_url_override.is_none() && !crate::gate_net_watch::snapshot_utun_ipv4().is_empty();
    let direct_cli = check_tun.then(|| sentinel.direct_client().cloned()).flatten();
    let probe_fut = async {
        let proxy_fut = crate::gate_supervisor::verify_exit_for_restore_with_client(verifier, target_port, warm.as_ref());
        let direct_fut = async {
            let dc = direct_cli.as_ref()?;
            fetch_trace(dc, None, &[DIRECT_SAFE_TRACE_URL], Instant::now() + TRANSIT_PROBE_TIMEOUT).await
        };
        tokio::join!(proxy_fut, direct_fut)
    };
    let (verdict, direct_hit) = tokio::select! {
        biased;
        _ = shutdown_rx.changed() => return *shutdown_rx.borrow(),
        _ = signal_rx.changed() => return false,
        pair = probe_fut => pair,
    };
    if rt.current_mode_seq() != closed_seq {
        *attempt = 0;
        return false;
    }
    match verdict {
        Ok(verified) => {
            if !direct_tun_compatible(&verified.expected_ip, direct_hit.as_ref()) {
                // Wait until TUN matches proxy before reopening: avoids open->trip ping-pong & FlapGuard lockouts.
                if let Some((dip, _, _)) = direct_hit { rt.set_observed_exit_ip_if_closed(Some(dip)); }
                *attempt = (*attempt).saturating_add(1);
                return false;
            }
            if direct_hit.is_none() && check_tun {
                sentinel.direct_client = None;
            }
            if rt.try_open_checked_async(Some(closed_seq), true, Some(target_port), None).await.unwrap_or(false) {
                let (rt_c, v_c) = (std::sync::Arc::clone(rt), std::sync::Arc::clone(verifier));
                let _ = tokio::task::spawn_blocking(move || {
                    crate::gate_supervisor::commit_verified_restore(&rt_c, &v_c, verified, Some("auto_reverify"));
                }).await;
                *attempt = 0;
            }
        }
        Err(fail) => {
            if matches!(fail.reason, "offline" | "unknown_exit") {
                sentinel.reset();
            }
            rt.set_observed_exit_ip_if_closed(fail.observed_exit_ip);
            *attempt = (*attempt).saturating_add(1);
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anomaly_tracker_cuts_on_abrupt_reset_or_synchronized_wave_only() {
        let tracker = UpstreamAnomalyTracker::new();
        assert!(!tracker.record_upstream_anomaly(false), "single clean EOF must not false-trip");
        assert!(tracker.take_reverify_requested(), "single EOF still requests immediate exit reverify");
        assert!(tracker.record_upstream_anomaly(false), "second drop inside 1.5s wave must cut");
        tracker.reset();
        assert!(tracker.record_upstream_anomaly(true), "explicit upstream TCP RST must cut immediately");
    }

    #[test]
    fn flap_guard_latches_after_three_protective_trips_and_ignores_sleep_pause() {
        let fg = FlapGuard::new();
        let t0 = Instant::now();
        assert!(!fg.record_trip_at(Some("system_sleep"), t0));
        assert!(!fg.record_trip_at(Some("manual_pause"), t0));
        assert!(!fg.record_trip_at(Some("space_switch"), t0));
        assert!(fg.auto_reopen_cooldown_at(t0).is_none());

        assert!(!fg.record_trip_at(Some("backend_restart"), t0));
        assert!(!fg.record_trip_at(Some("transit_hop"), t0 + Duration::from_secs(10)));
        assert!(fg.record_trip_at(Some("ip_drift"), t0 + Duration::from_secs(20)));
        assert!(fg.auto_reopen_cooldown_at(t0 + Duration::from_secs(25)).is_some());
        assert!(fg.auto_reopen_cooldown_at(t0 + Duration::from_secs(55)).is_none());

        assert!(fg.record_trip_at(Some("upstream_wave_drop"), t0 + Duration::from_secs(25)));
        fg.clear_cooldown();
        assert!(fg.auto_reopen_cooldown_at(t0 + Duration::from_secs(26)).is_none());
    }

    #[test]
    fn auto_reverify_blocks_premature_open_while_tun_differs() {
        assert!(!direct_tun_compatible("192.220.61.94", Some(&("120.229.199.6".into(), Some("CN".into()), None))));
        assert!(!direct_tun_compatible("192.220.61.94", Some(&("192.220.61.94".into(), Some("CN".into()), None))));
        assert!(direct_tun_compatible("192.220.61.94", Some(&("192.220.61.94".into(), Some("US".into()), None))));
        assert!(direct_tun_compatible("192.220.61.94", None));
    }
}
