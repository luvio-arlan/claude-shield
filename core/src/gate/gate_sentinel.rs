//! Proxy-Agnostic Zero-Trust Network Sentinel & Anti-Flap Circuit Breaker.
//!
//! Runs autonomously inside `gate-daemon` with zero dependency on any specific proxy client:
//! - Tracks data-plane upstream reset/disconnect waves across Claude tunnels (catches in-process
//!   hot-reload / node switches where backend PID, socket generation, and `utun` stay unchanged).
//! - Runs a fresh-connection continuous exit-IP + split-egress transit-hop + TUN-leak verifier.
//! - Latches a 30s auto-reopen cooldown (`FlapGuard`) on rapid repeated protective trips (3+/120s).

use crate::gate_supervisor::{port_only_backend, GateVerifierConfig};
use crate::probe::{fetch_trace_body, is_valid_ip_str};
use crate::purity_score::is_region_supported;
use reqwest::Client;
use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const WAVE_WINDOW: Duration = Duration::from_millis(1500);
const WAVE_THRESHOLD: usize = 2;
const ACTIVE_TRAFFIC_WINDOW_MS: u64 = 30_000;

pub(crate) const ACTIVE_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(3);
pub(crate) const IDLE_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(10);
const PRE_CONNECT_FRESH_WINDOW_MS: u64 = 3_000;
const SENTINEL_PROBE_TIMEOUT: Duration = Duration::from_millis(3200);
pub(crate) const TRANSIT_PROBE_TIMEOUT: Duration = Duration::from_millis(2200);

const FLAP_WINDOW: Duration = Duration::from_secs(120);
const FLAP_TRIP_THRESHOLD: usize = 3;
const FLAP_COOLDOWN: Duration = Duration::from_secs(30);

// A fallback hostname may be reachable via an entirely different rule. Never authorize it.
pub(crate) const CLAUDE_TRACE_URLS: &[&str] = &[crate::service_route::WEB_TRACE];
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
    last_verified_ms: AtomicU64,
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
            last_verified_ms: AtomicU64::new(0),
        }
    }

    #[inline]
    pub fn mark_exit_verified(&self) {
        self.last_verified_ms.store(now_ms().max(1), Ordering::Release);
        self.force_reverify.store(false, Ordering::Release);
    }

    #[inline]
    pub fn clear_verified(&self) {
        self.last_verified_ms.store(0, Ordering::Release);
    }

    #[inline]
    pub fn needs_pre_connect_fence(&self) -> bool {
        if self.force_reverify.load(Ordering::Acquire) {
            return true;
        }
        let last = self.last_verified_ms.load(Ordering::Acquire);
        last == 0 || now_ms().checked_sub(last).is_none_or(|age| age > PRE_CONNECT_FRESH_WINDOW_MS)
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
        self.last_verified_ms.store(0, Ordering::Release);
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
        self.last_verified_ms.store(0, Ordering::Release);
        self.force_reverify.store(true, Ordering::Release);
    }

    #[inline]
    pub fn take_reverify_requested(&self) -> bool {
        self.force_reverify.swap(false, Ordering::AcqRel)
    }

    pub fn reset(&self) {
        self.mark_exit_verified();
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
            | "api_drift"
            | "api_unverified"
            | "region_banned"
            | "route_changed" | "binding_changed"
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

/// Reasons eligible for autonomous fresh-connection re-verification and instant reopen inside `gate-daemon`.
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

/// Fresh-connection continuous exit-IP and TUN-leak sentinel fingerprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitFingerprint {
    pub claude_ip: String,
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
        if self.proxy_port != upstream_port || upstream_port == 0 {
            self.proxy_port = upstream_port;
            self.proxy_client = None;
            self.direct_client = None;
        }
        if self.proxy_client.is_none() {
            self.proxy_client = build_warm_proxy_client(upstream_port, SENTINEL_PROBE_TIMEOUT).ok();
        }
        self.proxy_client.as_ref()
    }

    fn direct_client(&mut self) -> Option<&Client> {
        if self.proxy_port == 0 {
            self.direct_client = build_warm_proxy_client(0, TRANSIT_PROBE_TIMEOUT).ok();
        } else if self.direct_client.is_none() {
            self.direct_client = build_warm_direct_client(TRANSIT_PROBE_TIMEOUT).ok();
        }
        self.direct_client.as_ref()
    }

    /// Execute one live exit-IP + TUN-leak check while the gate is open.
    pub async fn verify_live(
        &mut self,
        verifier: &GateVerifierConfig,
        upstream_port: u16,
        expected_ip: &str,
        has_active_tun: bool,
        _baseline: Option<&ExitFingerprint>,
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
        if !loc.as_deref().is_some_and(is_region_supported) {
            let reason = if loc.is_none() { "network_unverified" } else { "region_banned" };
            return SentinelVerdict::Trip { reason, observed_ip: Some(exit_ip) };
        }

        // Two-stage safe-SNI system-route check runs whenever live probing is active, gating
        // Stage 2 strictly on active TUN so physical NICs never emit `SNI=claude.ai`.
        if override_url.is_none() {
            let deadline = Instant::now() + TRANSIT_PROBE_TIMEOUT;
            let mut system = match self.direct_client() {
                Some(direct) => fetch_direct_system_trace(direct, upstream_port, expected_ip, has_active_tun, deadline).await,
                None => None,
            };
            if system.is_none() {
                let retry_deadline = Instant::now() + TRANSIT_PROBE_TIMEOUT;
                if let Some(fresh) = self.direct_client() {
                    system = fetch_direct_system_trace(fresh, upstream_port, expected_ip, has_active_tun, retry_deadline).await;
                }
            }
            let Some((dip, dloc, _)) = system else {
                return SentinelVerdict::Trip { reason: "network_unverified", observed_ip: None };
            };
            if !dloc.as_deref().is_some_and(is_region_supported) {
                return SentinelVerdict::Trip { reason: "tun_region_leak", observed_ip: Some(dip) };
            }
            if dip != expected_ip {
                return SentinelVerdict::Trip { reason: "ip_drift", observed_ip: Some(dip) };
            }
        }

        if let Err(api) = crate::service_route::verify_api(upstream_port, expected_ip, override_url).await {
            return SentinelVerdict::Trip { reason: api.reason, observed_ip: api.observed_ip };
        }
        SentinelVerdict::Ok {
            exit_ip: exit_ip.clone(),
            loc,
            colo,
            fingerprint: ExitFingerprint { claude_ip: exit_ip },
        }
    }
}

/// Cached fresh-connection proxy client (`pool_max_idle_per_host(0)` forces a fresh TCP+TLS handshake
/// per request while avoiding repeated `rustls::ClientConfig` / root-store initialization).
pub(crate) fn build_warm_proxy_client(upstream_port: u16, timeout: Duration) -> Result<Client, String> {
    static CACHE: std::sync::OnceLock<Mutex<Option<(u16, Duration, Client)>>> = std::sync::OnceLock::new();
    let slot = CACHE.get_or_init(|| Mutex::new(None));
    if upstream_port > 0 {
        if let Ok(g) = slot.lock() {
            if let Some((p, t, ref c)) = *g {
                if p == upstream_port && t == timeout { return Ok(c.clone()); }
            }
        }
    }
    let client = crate::vpn::client(upstream_port)?
        .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
        .user_agent("curl/8.7.1")
        .timeout(timeout)
        .connect_timeout(timeout.min(Duration::from_secs(2)))
        .redirect(reqwest::redirect::Policy::none())
        .pool_max_idle_per_host(0)
        .tcp_nodelay(true)
        .build().map_err(|e| e.to_string())?;
    if upstream_port > 0 {
        if let Ok(mut g) = slot.lock() { *g = Some((upstream_port, timeout, client.clone())); }
    }
    Ok(client)
}

pub(crate) fn build_warm_direct_client(timeout: Duration) -> Result<Client, reqwest::Error> {
    static CACHE: std::sync::OnceLock<Mutex<Option<(Duration, Client)>>> = std::sync::OnceLock::new();
    let slot = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(g) = slot.lock() {
        if let Some((t, ref c)) = *g { if t == timeout { return Ok(c.clone()); } }
    }
    let client = Client::builder().no_proxy()
        .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED)).user_agent("curl/8.7.1")
        .timeout(timeout).connect_timeout(timeout.min(Duration::from_secs(2)))
        .redirect(reqwest::redirect::Policy::none()).pool_max_idle_per_host(0).tcp_nodelay(true).build()?;
    if let Ok(mut g) = slot.lock() { *g = Some((timeout, client.clone())); }
    Ok(client)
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
        let Some((body, _)) = fetch_trace_body(client, url, deadline, rem).await else { continue };
        if let Some(trace) = crate::service_route::trace_for_url(&body, url) {
            return Some((trace.ip, trace.loc, trace.colo));
        }
        let plain = body.trim();
        if override_url.is_some() && is_valid_ip_str(plain) {
            return Some((plain.to_string(), None, None));
        }
    }
    None
}

pub(crate) fn is_split_egress_transit_eligible(loc: Option<&str>, has_active_tun: bool) -> bool {
    has_active_tun
        && loc.is_some_and(|cc| {
            is_region_supported(cc)
                || cc.eq_ignore_ascii_case("HK")
                || cc.eq_ignore_ascii_case("MO")
        })
}

pub(crate) async fn fetch_direct_system_trace(
    direct_client: &Client,
    upstream: u16,
    expected_ip: &str,
    has_active_tun: bool,
    deadline: Instant,
) -> Option<(String, Option<String>, Option<String>)> {
    let stage1 = fetch_trace(
        direct_client,
        None,
        &[DIRECT_SAFE_TRACE_URL, "https://1.0.0.1/cdn-cgi/trace"],
        deadline,
    )
    .await?;
    if !expected_ip.is_empty()
        && is_split_egress_transit_eligible(stage1.1.as_deref(), has_active_tun)
    {
        let web = crate::service_route::confirm_system_web(upstream).await;
        return web.reachable.then_some((web.ip, web.loc, web.colo));
    }
    Some(stage1)
}

/// Zero-byte pre-connect singleflight fence for Claude targets on every new connection.
pub async fn fence_claude_pre_connect(
    rt: &std::sync::Arc<crate::proxy_gate::GateRuntime>,
    upstream_port: u16,
) -> bool {
    let Some(v) = rt.verifier() else { return true };
    let mut cut = rt.subscribe_cut();
    let open_seq = rt.current_mode_seq();
    #[cfg(target_os = "macos")]
    crate::selection_watch::CONNECTING.notify_one();
    let arrived = Instant::now();
    let mut last = tokio::select! {
        biased;
        _ = cut.changed() => return false,
        guard = rt.pre_connect_lock().lock() => guard,
    };
    let (mode, port, _) = rt.fast_control();
    if rt.current_mode_seq() != open_seq || !mode.is_open() || port != upstream_port {
        return false;
    }
    // Only share a probe that STARTED after this request arrived. A silent node
    // switch need not change the listener, interface, or any existing socket.
    if last.is_some_and(|(seq, start)| seq == open_seq && start >= arrived)
        && !rt.anomaly().needs_pre_connect_fence() {
        return true;
    }
    let started = Instant::now();
    let verdict = tokio::select! {
        biased;
        _ = cut.changed() => return false,
        verdict = crate::gate_supervisor::verify_exit_for_restore(&v, upstream_port) => verdict,
    };
    match verdict {
        Ok(hit) => {
            if rt.utun_changed_since_open(&hit.verified_utun) {
                crate::gate_supervisor::trip_from_supervisor_pub(
                    rt, &v, Some(open_seq), "utun_changed", upstream_port, hit.backend,
                ).await;
                return false;
            }
            if !rt.mark_verified_if_open(open_seq) { return false; }
            *last = Some((open_seq, started));
            refresh_lease_async(&v, &hit.exit_ip, upstream_port, hit.lease_epoch, hit.observed_at, hit.loc, hit.colo).await;
            rt.current_mode_seq() == open_seq && rt.fast_control().0.is_open()
        }
        Err(fail) => {
            let reason = match fail.reason {
                "drift" if fail.observed_exit_ip != fail.expected_ip => "ip_drift",
                "drift" => "region_banned",
                "unknown_exit" => "network_unverified",
                "offline" if upstream_port != 0 && !crate::gate_supervisor::tcp_port_reachable(upstream_port).await => "backend_restart",
                reason => reason,
            };
            crate::gate_supervisor::trip_from_supervisor_observed(
                rt, &v, Some(open_seq), reason, upstream_port, fail.backend, fail.observed_exit_ip,
            ).await;
            false
        }
    }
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
    let backend = port_only_backend(upstream_port, None);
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
    if !crate::aegis_install::is_real_home(cfg) { return Vec::new(); }
    let home = &cfg.home_dir;
    #[cfg(not(windows))]
    let raw = {
        let app_sup = home.join("Library/Application Support");
        let verge = app_sup.join("io.github.clash-verge-rev.clash-verge-rev");
        [
            verge.join("clash-verge.yaml"), verge.join("verge.yaml"), verge.join("config.yaml"),
            app_sup.join("mihomo-party/config.yaml"), app_sup.join("flclash/config.yaml"),
            app_sup.join("com.metacubex.ClashX.Meta/config.yaml"),
            home.join(".config/mihomo/config.yaml"), home.join(".config/clash/config.yaml"),
            home.join(".config/clearpath/settings.json"), home.join(".config/clearpath/nodes.json"),
            home.join(".config/clearpath/ai_bridge.json"), home.join(".config/clearpath/custom_config.json"),
        ]
    };
    #[cfg(windows)]
    let raw = {
        let roaming = home.join("AppData/Roaming");
        let win_verge = roaming.join("io.github.clash-verge-rev.clash-verge-rev");
        [
            win_verge.join("clash-verge.yaml"), win_verge.join("verge.yaml"), win_verge.join("config.yaml"),
            roaming.join("mihomo-party/config.yaml"), roaming.join("com.follow.clash/config.yaml"),
            roaming.join("io.github.libnyanpasu.clash-nyanpasu/config.yaml"),
        ]
    };
    raw.into_iter().filter(|p| p.exists()).collect()
}

pub(crate) async fn refresh_lease_async(
    verifier: &std::sync::Arc<GateVerifierConfig>,
    expected: &str,
    upstream_port: u16,
    epoch: u64,
    observed_at: u64,
    loc: Option<String>,
    colo: Option<String>,
) {
    let expected = expected.to_owned();
    let Some(cc) = loc.filter(|c| is_region_supported(c)) else { return };
    let v = std::sync::Arc::clone(verifier);
    let _ = tokio::task::spawn_blocking(move || {
        let cfg = v.fresh_config();
        if cfg.expected_ip == expected && cfg.proxy_port == upstream_port {
            crate::exit_lease::record_verified_exit_lease_checked(&cfg, Some(&cc), colo.as_deref(), observed_at, Some(epoch));
        }
    })
    .await;
}

pub(crate) fn direct_tun_compatible(expected_ip: &str, direct_hit: Option<&(String, Option<String>, Option<String>)>) -> bool {
    let Some((dip, dloc, _)) = direct_hit else { return true };
    let region_ok = dloc.as_deref().is_some_and(is_region_supported);
    dip == expected_ip && region_ok
}

const REVERIFY_BACKOFF_MS: &[u64] = &[300, 500, 900, 1800, 3500];
const WAKE_REVERIFY_SETTLE: Duration = Duration::from_millis(120);

/// Autonomous fresh-connection re-verification while the gate is closed after a transient/network/node trip.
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
    let closed_seq = rt.current_mode_seq();
    let (mode, _, _) = rt.fast_control();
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
    if rt.current_mode_seq() != closed_seq { return false; }
    let (cur_mode, _, _) = rt.fast_control();
    if !matches!(cur_mode, crate::gate_policy::GateMode::TrippedDrift | crate::gate_policy::GateMode::FrozenSleep) {
        *attempt = 0;
        return false;
    }
    let v_cfg = std::sync::Arc::clone(verifier);
    let Ok(target_port) = tokio::task::spawn_blocking(move || v_cfg.fresh_config().proxy_port).await else { return false };
    let warm = if target_port == 0 { None } else { sentinel.proxy_client(target_port).cloned() };
    let verdict = tokio::select! {
        biased;
        _ = shutdown_rx.changed() => return *shutdown_rx.borrow(),
        _ = async {
            loop {
                if signal_rx.changed().await.is_err() || rt.current_mode_seq() != closed_seq { break; }
            }
        } => return false,
        _ = wake.notified() => { *attempt = 0; return false; }
        result = crate::gate_supervisor::verify_exit_for_restore_with_client(verifier, target_port, warm.as_ref(), reason.as_deref()) => result,
    };
    if rt.current_mode_seq() != closed_seq {
        *attempt = 0;
        return false;
    }
    match verdict {
        Ok(verified) => {
            if rt.open_with_route(Some(closed_seq), true, Some(target_port), None, Some(verified.verified_utun.clone())).await.unwrap_or(false) {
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
            // A selection change is only a hold. Escalate once a service trace
            // actually proves drift, never on a timeout or a neutral observation.
            if reason.as_deref() == Some("exit_verifying") && matches!(fail.reason, "drift" | "api_drift")
                && fail.observed_exit_ip.is_some() && fail.observed_exit_ip != fail.expected_ip {
                let cause = if fail.reason == "drift" { "ip_drift" } else { fail.reason };
                crate::gate_supervisor::trip_from_supervisor_observed(
                    rt, verifier, Some(closed_seq), cause, target_port, fail.backend, fail.observed_exit_ip,
                ).await;
            } else { rt.set_observed_exit_ip_if_closed(closed_seq, fail.observed_exit_ip); }
            *attempt = (*attempt).saturating_add(1);
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rapid_switch_probe_must_use_a_new_transport_and_reject_redirects() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let serve = tokio::spawn(async move {
            for n in 1..=4 {
                let (mut socket, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut buf = [0; 1024];
                    while matches!(socket.read(&mut buf).await, Ok(b) if b > 0) {
                        let reply = if n == 3 && !String::from_utf8_lossy(&buf).contains("/next") {
                            "HTTP/1.1 302 Found\r\nLocation: http://probe.invalid/next\r\nContent-Length: 0\r\n\r\n".into()
                        } else {
                            format!("HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n192.0.2.{n}")
                        };
                        if socket.write_all(reply.as_bytes()).await.is_err() { break; }
                    }
                });
            }
        });
        let client = build_warm_proxy_client(port, Duration::from_secs(1)).unwrap();
        let probe = || fetch_trace(&client, Some("http://probe.invalid/trace"), &[], Instant::now() + Duration::from_secs(1));
        assert_eq!(probe().await.unwrap().0, "192.0.2.1");
        assert_eq!(probe().await.unwrap().0, "192.0.2.2", "pooled sockets can remain on an old route indefinitely");
        assert!(probe().await.is_none());
        let cfg = crate::config::ShieldConfig::from_home(std::env::temp_dir());
        let mut verifier = GateVerifierConfig::live(cfg);
        verifier.trace_url_override = Some("http://probe.invalid/trace".into());
        let mut pool = SentinelProbePool::new(port);
        let verdict = pool.verify_live(&verifier, port, "192.0.2.4", false, None).await;
        assert!(matches!(verdict, SentinelVerdict::Trip { .. }), "a matching IP without region proof is insufficient");
        serve.abort();
    }

    #[test]
    fn anomaly_tracker_cuts_on_abrupt_reset_or_synchronized_wave_only() {
        let tracker = UpstreamAnomalyTracker::new();
        tracker.last_verified_ms.store(u64::MAX, Ordering::Release);
        assert!(tracker.needs_pre_connect_fence(), "clock rollback must require fresh verification");
        tracker.mark_exit_verified();
        assert!(!tracker.needs_pre_connect_fence());
        assert!(!tracker.record_upstream_anomaly(false), "single clean EOF must not false-trip");
        assert!(tracker.take_reverify_requested(), "single EOF still requests immediate exit reverify");
        assert!(tracker.record_upstream_anomaly(false), "second drop inside 1.5s wave must cut");
        tracker.reset();
        assert!(tracker.record_upstream_anomaly(true), "explicit upstream TCP RST must cut immediately");
    }

    #[test]
    fn flap_guard_latches_after_three_protective_trips_and_ignores_sleep_pause() {
        let (fg, t0) = (FlapGuard::new(), Instant::now());
        for r in ["system_sleep", "manual_pause", "space_switch"] {
            assert!(!fg.record_trip_at(Some(r), t0));
        }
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
