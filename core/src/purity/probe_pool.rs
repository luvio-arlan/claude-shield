use crate::config::ShieldConfig;
use crate::latency::ChannelRttTracker;
use crate::probe::{
    build_proxy_client, build_system_v4_client, gate_probe_with_clients, is_connection_fresh,
    probe_trace_channel_live, sample_anthropic_api_live,
    split_primary_edge_probe, warmup_anthropic_api, ApiLatencyMetrics, ApiWarmupState,
    ChannelProbe, LiveTraceBudget, NetworkProbeResult,
};
use crate::service_route::{confirm_system_web, probe_api_exit, probe_proxy_canary};
use reqwest::Client;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use tokio::sync::Notify;

/// A newer route can supersede in-flight telemetry. Gate and launch checks never
/// use this cancellation path. A superseded probe returns no measurement.
#[derive(Default)]
pub struct ProbePreempt {
    seq: AtomicU64,
    notify: Notify,
}

impl ProbePreempt {
    pub fn fire(&self) {
        self.seq.fetch_add(1, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    /// Snapshot taken when a routine job is ENQUEUED: any `fire` after it supersedes the job.
    pub fn mark(&self) -> u64 {
        self.seq.load(Ordering::SeqCst)
    }

    pub async fn superseded_since(&self, mark: u64) {
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.seq.load(Ordering::SeqCst) != mark {
                return;
            }
            notified.await;
        }
    }
}

/// Only matching, independently located web and effective system routes permit
/// an API trace. A missing region is not inherited from the other path.
pub(crate) fn is_safe_to_probe_anthropic_api(
    cfg: &ShieldConfig,
    claude_edge: &ChannelProbe,
    tun: &ChannelProbe,
) -> bool {
    if !cfg.is_ip_configured() { return false; }
    claude_edge.verified_for(&cfg.expected_ip) && tun.verified_for(&cfg.expected_ip)
}

/// Persistent HTTP/2 + TLS 1.3 connection pool shared across probes in worker / FFI mode.
/// Keeps all three channels continuously warm via HTTP/2 PING frames and filters single-packet
/// spikes / silent idle reconnects through per-channel rolling `ChannelRttTracker`s.
pub struct ProbePool {
    proxy_port: u16,
    expected_ip: String,
    proxy_client: Option<Client>,
    direct_v4: Option<Client>,
    last_cf_used: Option<Instant>,
    last_tun_used: Option<Instant>,
    last_api_used: Option<Instant>,
    cf_tracker: ChannelRttTracker,
    tun_tracker: ChannelRttTracker,
    api_tracker: ChannelRttTracker,
    last_api_warm: Option<ApiWarmupState>,
    last_cf_rtt: Option<(String, Instant, u64)>,
    last_tun_rtt: Option<(String, Instant, u64)>,
}

fn fresh_cached_rtt(slot: &Option<(String, Instant, u64)>, identity: &str, now: Instant) -> Option<u64> {
    slot.as_ref().and_then(|(id, ts, ms)| {
        (id == identity && now.saturating_duration_since(*ts) <= crate::latency::API_STALE_EXPIRE_AGE)
            .then_some(*ms)
    })
}

impl ProbePool {
    pub fn new(cfg: &ShieldConfig) -> Self {
        let mut pool = Self {
            proxy_port: cfg.proxy_port,
            expected_ip: cfg.expected_ip.clone(),
            proxy_client: None,
            direct_v4: None,
            last_cf_used: None,
            last_tun_used: None,
            last_api_used: None,
            cf_tracker: ChannelRttTracker::new(),
            tun_tracker: ChannelRttTracker::new(),
            api_tracker: ChannelRttTracker::new(),
            last_api_warm: None,
            last_cf_rtt: None,
            last_tun_rtt: None,
        };
        pool.ensure_clients(cfg, true, true);
        pool
    }

    pub fn reset(&mut self, cfg: &ShieldConfig) {
        self.ensure_clients(cfg, true, true);
    }

    fn rebuild_proxy_client(&mut self, cfg: &ShieldConfig) {
        self.proxy_port = cfg.proxy_port;
        self.proxy_client = build_proxy_client(cfg, 6).ok();
        self.last_cf_used = None;
        self.last_api_used = None;
        self.last_api_warm = None;
    }

    fn rebuild_direct_client(&mut self, cfg: &ShieldConfig) {
        self.direct_v4 = build_system_v4_client(cfg, 6).ok();
        self.last_tun_used = None;
    }

    fn ensure_clients(&mut self, cfg: &ShieldConfig, force_reset: bool, clear_trackers: bool) {
        let port_changed = self.proxy_port != cfg.proxy_port;
        let ip_changed = !self.expected_ip.is_empty() && self.expected_ip != cfg.expected_ip;
        self.expected_ip.clone_from(&cfg.expected_ip);
        // A VPN can reconnect on a different utun without changing port or exit IP.
        let route_changed = port_changed || ip_changed || cfg.proxy_port == 0;
        if force_reset || route_changed || self.proxy_client.is_none() {
            self.rebuild_proxy_client(cfg);
            if clear_trackers || route_changed {
                self.cf_tracker.clear();
                self.api_tracker.clear();
                self.last_cf_rtt = None;
            }
        }
        if force_reset || route_changed || self.direct_v4.is_none() {
            self.rebuild_direct_client(cfg);
            if clear_trackers || route_changed {
                self.tun_tracker.clear();
                self.last_tun_rtt = None;
            }
        }
    }

    async fn run_telemetry_cycle(
        &mut self,
        cfg: &ShieldConfig,
        reset_pool: bool,
        full_burst: bool,
        skip_api: bool,
    ) -> NetworkProbeResult {
        if crate::gate_supervisor::block_service_probe(cfg).await {
            self.reset(cfg);
            return NetworkProbeResult {
                proxy: ChannelProbe::unreachable(), tun: ChannelProbe::unreachable(),
                claude_edge: ChannelProbe::unreachable(), api_edge: None, system_canary: None,
                proxy_canary: None, api_latency: ApiLatencyMetrics::empty(),
            };
        }
        // The neutral proxy sample is independent of service eligibility. Start it
        // after the policy check and overlap it with the mandatory route probes.
        with_proxy_canary(
            self.measure_routes(cfg, reset_pool, full_burst, skip_api),
            probe_proxy_canary(cfg.proxy_port),
            &cfg.expected_ip,
        ).await
    }

    async fn measure_routes(&mut self, cfg: &ShieldConfig, reset_pool: bool, full_burst: bool, skip_api: bool) -> NetworkProbeResult {
        self.ensure_clients(cfg, reset_pool, full_burst);
        let had_proxy_history = self.last_cf_used.is_some();
        let had_tun_history = self.last_tun_used.is_some();
        let now = Instant::now();
        let cf_fresh = is_connection_fresh(self.last_cf_used, now);
        let tun_fresh = is_connection_fresh(self.last_tun_used, now);
        let fast_exit_only = !full_burst && skip_api;
        let trace_burst = if full_burst { 2 } else if fast_exit_only { 0 } else { 1 };
        let cf_tag = format!("proxy:{}", cfg.proxy_port);

        let ((mut proxy, mut matched_edge), (mut tun, _)) = match (self.proxy_client.as_ref(), self.direct_v4.as_ref()) {
            (Some(pc_cf), Some(dc)) => {
                let cf_tracker = &mut self.cf_tracker;
                let tun_tracker = &mut self.tun_tracker;

                tokio::join!(
                    probe_trace_channel_live(
                        pc_cf,
                        "https://claude.ai/cdn-cgi/trace",
                        cf_fresh,
                        cf_tracker,
                        &cf_tag,
                        trace_burst,
                        LiveTraceBudget::NORMAL,
                    ),
                    probe_trace_channel_live(
                        dc,
                        "https://1.1.1.1/cdn-cgi/trace",
                        tun_fresh,
                        tun_tracker,
                        "tun",
                        trace_burst,
                        LiveTraceBudget::NORMAL,
                    )
                )
            }
            _ => ((ChannelProbe::unreachable(), false), (ChannelProbe::unreachable(), false)),
        };

        // Self-heal stale pooled H2 sockets immediately without delaying confirmed IP drift.
        let proxy_drift = proxy.reachable && cfg.is_ip_configured() && proxy.ip != cfg.expected_ip;
        let proxy_edge_miss = cf_fresh && proxy.reachable && !matched_edge && !proxy_drift;
        let rebuild_proxy = !proxy.reachable || proxy_edge_miss;
        let rebuild_tun = !tun.reachable;
        if rebuild_proxy {
            self.rebuild_proxy_client(cfg);
        }
        if rebuild_tun {
            self.rebuild_direct_client(cfg);
        }
        let retry_proxy = rebuild_proxy && had_proxy_history;
        let retry_tun = rebuild_tun && had_tun_history;
        if retry_proxy || retry_tun {
            let cf_tracker = &mut self.cf_tracker;
            let tun_tracker = &mut self.tun_tracker;
            let pc_retry = retry_proxy.then_some(self.proxy_client.as_ref()).flatten();
            let dc_retry = retry_tun.then_some(self.direct_v4.as_ref()).flatten();
            let (p_retry, t_retry) = tokio::join!(
                async {
                    match pc_retry {
                        Some(pc) => Some(probe_trace_channel_live(
                            pc,
                            "https://claude.ai/cdn-cgi/trace",
                            false,
                            cf_tracker,
                            &cf_tag,
                            0,
                            LiveTraceBudget::FRESH_RETRY,
                        ).await),
                        None => None,
                    }
                },
                async {
                    match dc_retry {
                        Some(dc) => Some(probe_trace_channel_live(
                            dc,
                            "https://1.1.1.1/cdn-cgi/trace",
                            false,
                            tun_tracker,
                            "tun",
                            0,
                            LiveTraceBudget::FRESH_RETRY,
                        ).await),
                        None => None,
                    }
                },
            );
            if let Some((rp, r_matched)) = p_retry {
                if rp.reachable && (!proxy.reachable || r_matched || rp.ip != cfg.expected_ip) {
                    proxy = rp;
                    matched_edge = r_matched;
                }
            }
            if let Some((rt, _)) = t_retry {
                if rt.reachable {
                    tun = rt;
                }
            }
        }

        // Retain the original system sample for display; only the independently
        // tunnel-bound confirmation can stand in for the service-facing route.
        let claude_edge = split_primary_edge_probe(&proxy, matched_edge);
        let target = claude_edge.reachable.then_some(claude_edge.ip.as_str());
        let has_tun = !crate::gate_net_watch::snapshot_utun_ipv4().is_empty();
        let system_canary = if crate::probe::should_confirm_split_egress_claude_on_route(&tun, target, has_tun) {
            let raw = tun;
            tun = confirm_system_web(cfg.proxy_port).await;
            Some(raw)
        } else { None };

        let phase1_done = Instant::now();
        let api_fresh = self.last_api_warm.is_some() && is_connection_fresh(self.last_api_used, phase1_done);
        if proxy.reachable {
            self.last_cf_used = Some(phase1_done);
            let cf_id = format!("{}|{}|{}", proxy.ip, proxy.colo.as_deref().unwrap_or(""), cf_tag);
            if let Some(ms) = proxy.latency_ms {
                self.last_cf_rtt = Some((cf_id, phase1_done, ms));
            } else {
                proxy.latency_ms = fresh_cached_rtt(&self.last_cf_rtt, &cf_id, phase1_done);
            }
        } else {
            self.last_cf_used = None;
            self.cf_tracker.clear();
        }
        if tun.reachable && system_canary.is_none() {
            self.last_tun_used = Some(phase1_done);
            let tun_id = format!("{}|{}|tun", tun.ip, tun.colo.as_deref().unwrap_or(""));
            if let Some(ms) = tun.latency_ms {
                self.last_tun_rtt = Some((tun_id, phase1_done, ms));
            } else {
                tun.latency_ms = fresh_cached_rtt(&self.last_tun_rtt, &tun_id, phase1_done);
            }
        } else {
            self.last_tun_used = None;
            self.tun_tracker.clear();
        }

        // Skip only the optional latency burst, never the independent API route check.
        let api_edge = if is_safe_to_probe_anthropic_api(cfg, &claude_edge, &tun) {
            Some(probe_api_exit(cfg.proxy_port, &cfg.expected_ip).await)
        } else { None };
        let api_latency = if api_edge.as_ref().is_some_and(|api| api.verified_for(&cfg.expected_ip)) {
            let api_identity = format!("{}|{}", claude_edge.ip, cfg.proxy_port);
            self.api_tracker.sync_identity(&api_identity);

            if skip_api {
                self.api_tracker
                    .expire_if_stale(phase1_done, crate::latency::API_STALE_EXPIRE_AGE);
                match self.api_tracker.current_summary() {
                    Some(summary) => ApiLatencyMetrics {
                        warm_rtt_ms: Some(summary.warm_rtt_ms),
                        cold_connect_ms: self.last_api_warm.as_ref().map(|w| w.cold_connect_ms),
                        jitter_ms: Some(summary.jitter_ms),
                        status_code: self.last_api_warm.as_ref().and_then(|w| w.status_code),
                        p95_rtt_ms: Some(summary.p95_rtt_ms),
                        sample_age_secs: self.api_tracker.sample_age_secs(phase1_done),
                        recent_rtts: self.api_tracker.recent_rtts(),
                        grade: Some(summary.grade.to_string()),
                    },
                    None => ApiLatencyMetrics::empty(),
                }
            } else if let Some(pc_api) = self.proxy_client.as_ref() {
                let api_warm = if api_fresh {
                    self.last_api_warm.as_ref().map(|w| ApiWarmupState {
                        cold_connect_ms: w.cold_connect_ms,
                        status_code: w.status_code,
                    })
                } else {
                    warmup_anthropic_api(pc_api).await
                };

                let (metrics, updated_warm) = sample_anthropic_api_live(
                    pc_api,
                    api_warm,
                    api_fresh,
                    full_burst,
                    &mut self.api_tracker,
                )
                .await;
                if metrics.warm_rtt_ms.is_some() {
                    self.last_api_used = Some(Instant::now());
                    self.last_api_warm = updated_warm;
                } else {
                    self.last_api_used = None;
                    self.last_api_warm = None;
                    self.api_tracker.clear();
                }
                metrics
            } else {
                ApiLatencyMetrics::empty()
            }
        } else {
            // A verified route is a prerequisite, not something an old RTT can stand in for.
            self.api_tracker.clear();
            self.last_api_used = None;
            self.last_api_warm = None;
            ApiLatencyMetrics::empty()
        };

        NetworkProbeResult {
            proxy: if matched_edge { proxy } else { ChannelProbe::unreachable() },
            tun,
            claude_edge,
            api_edge,
            proxy_canary: None,
            system_canary,
            api_latency,
        }
    }

    /// Real-time live telemetry tick: 1 warm HTTP/2 RTT per channel with optional `skip_api`
    /// for low-power/idle background ticks.
    pub async fn probe_light_opts(
        &mut self,
        cfg: &ShieldConfig,
        reset_pool: bool,
        skip_api: bool,
    ) -> NetworkProbeResult {
        self.run_telemetry_cycle(cfg, reset_pool, false, skip_api).await
    }

    /// Only telemetry is cancellable. Throw out partially warmed sockets on
    /// cancellation so the next route starts with a fresh transport.
    pub(crate) async fn telemetry_preemptible(
        &mut self,
        cfg: &ShieldConfig,
        reset_pool: bool,
        full: bool,
        skip_api: bool,
        preempt: &ProbePreempt,
        mark: u64,
    ) -> Option<NetworkProbeResult> {
        tokio::select! {
            biased;
            _ = preempt.superseded_since(mark) => { self.reset(cfg); None },
            net = self.run_telemetry_cycle(cfg, reset_pool, full, skip_api && !full) => Some(net),
        }
    }

    pub async fn probe_light(&mut self, cfg: &ShieldConfig, reset_pool: bool) -> NetworkProbeResult {
        self.run_telemetry_cycle(cfg, reset_pool, false, false).await
    }

    /// Full multi-sample recalibration burst for manual "重新测速" and CLI one-shot telemetry.
    pub async fn probe_full(&mut self, cfg: &ShieldConfig, reset_pool: bool) -> NetworkProbeResult {
        self.run_telemetry_cycle(cfg, reset_pool, true, false).await
    }

    pub async fn probe_gate(
        &mut self,
        cfg: &ShieldConfig,
        reset_pool: bool,
    ) -> (ChannelProbe, ChannelProbe, ChannelProbe) {
        if crate::gate_supervisor::block_service_probe(cfg).await {
            self.reset(cfg);
            let err = ChannelProbe::unreachable();
            return (err.clone(), err.clone(), err);
        }
        self.ensure_clients(cfg, reset_pool, false);
        match (self.proxy_client.as_ref(), self.direct_v4.as_ref()) {
            (Some(pc), Some(dc)) => gate_probe_with_clients(pc, dc, cfg.proxy_port).await,
            _ => {
                let err = ChannelProbe::unreachable();
                (err.clone(), err.clone(), err)
            }
        }
    }
}

// A stalled diagnostic cannot change a failed service verdict. Preserve it
// when ready, and always wait for split-route diagnostics on success.
async fn with_proxy_canary(
    routes: impl std::future::Future<Output = NetworkProbeResult>,
    canary: impl std::future::Future<Output = Option<ChannelProbe>>,
    expected: &str,
) -> NetworkProbeResult {
    tokio::pin!(canary, routes);
    tokio::select! {
        biased;
        sample = &mut canary => {
            let mut result = routes.await;
            result.proxy_canary = sample;
            result
        }
        mut result = &mut routes => {
            if result.api_edge.as_ref().is_some_and(|api| api.verified_for(expected)) {
                result.proxy_canary = canary.await;
            }
            result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stalled_canary_cannot_delay_a_failed_route() {
        use std::future::{pending, ready};
        use std::time::Duration;
        let failed = || NetworkProbeResult {
            proxy: ChannelProbe::unreachable(), tun: ChannelProbe::unreachable(),
            claude_edge: ChannelProbe::unreachable(), api_edge: None, system_canary: None,
            proxy_canary: None, api_latency: ApiLatencyMetrics::empty(),
        };
        let probe = with_proxy_canary(ready(failed()), pending(), "192.0.2.1");
        let result = tokio::time::timeout(Duration::from_millis(100), probe).await.unwrap();
        assert!(result.api_edge.is_none() && result.proxy_canary.is_none());
        let sample = ready(Some(ChannelProbe::unreachable()));
        assert!(with_proxy_canary(ready(failed()), sample, "192.0.2.1").await.proxy_canary.is_some());
    }

    use std::path::PathBuf;

    #[tokio::test]
    async fn preempt_supersedes_only_jobs_enqueued_before_the_urgent_fire() {
        let p = ProbePreempt::default();
        let routine = p.mark();
        // Nothing urgent yet: a routine tick keeps running.
        assert!(tokio::time::timeout(std::time::Duration::from_millis(20), p.superseded_since(routine)).await.is_err());
        p.fire();
        // Fired while the routine tick was queued or in flight: it yields immediately.
        tokio::time::timeout(std::time::Duration::from_millis(20), p.superseded_since(routine)).await.unwrap();
        // A tick enqueued after the urgent check is not cancelled by it.
        let later = p.mark();
        assert!(tokio::time::timeout(std::time::Duration::from_millis(20), p.superseded_since(later)).await.is_err());
        // A fire while awaiting wakes the waiter.
        let waiter = async { p.superseded_since(later).await };
        let firer = async {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            p.fire();
        };
        tokio::time::timeout(std::time::Duration::from_millis(200), async { tokio::join!(waiter, firer) }).await.unwrap();
    }

    #[tokio::test]
    async fn route_change_discards_stale_full_and_reset_jobs_before_network_io() {
        let cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-pool-test"));
        let mut pool = ProbePool::new(&cfg);
        let cancel = ProbePreempt::default();
        let mark = cancel.mark();
        cancel.fire();
        for (reset, full) in [(true, false), (false, true), (true, true)] {
            pool.last_cf_used = Some(Instant::now());
            assert!(pool.telemetry_preemptible(&cfg, reset, full, false, &cancel, mark).await.is_none());
            assert!(pool.last_cf_used.is_none());
        }
    }

    fn sample_channel(ip: &str, loc: Option<&str>, reachable: bool) -> ChannelProbe {
        ChannelProbe {
            ip: ip.to_string(),
            latency_ms: Some(150),
            colo: Some("LAX".to_string()),
            loc: loc.map(String::from),
            tls: Some("TLSv1.3".to_string()),
            http: Some("http/2".to_string()),
            warp: Some("off".to_string()),
            reachable,
        }
    }

    #[test]
    fn api_probe_gate_blocks_drifted_unreachable_or_banned_exits() {
        let mut cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-pool-test"));
        cfg.expected_ip = "45.77.12.34".to_string();

        let good = sample_channel("45.77.12.34", Some("US"), true);
        let unknown_loc = sample_channel("45.77.12.34", None, true);
        let drifted = sample_channel("1.2.3.4", Some("US"), true);
        let hk = sample_channel("45.77.12.34", Some("HK"), true);
        let down = ChannelProbe::unreachable();

        assert!(is_safe_to_probe_anthropic_api(&cfg, &good, &good));
        assert!(!is_safe_to_probe_anthropic_api(&cfg, &unknown_loc, &unknown_loc));
        assert!(!is_safe_to_probe_anthropic_api(&cfg, &unknown_loc, &good));
        assert!(!is_safe_to_probe_anthropic_api(&cfg, &good, &unknown_loc));
        assert!(!is_safe_to_probe_anthropic_api(&cfg, &drifted, &good));
        assert!(!is_safe_to_probe_anthropic_api(&cfg, &good, &drifted));
        assert!(!is_safe_to_probe_anthropic_api(&cfg, &hk, &good));
        assert!(!is_safe_to_probe_anthropic_api(&cfg, &good, &hk));
        assert!(!is_safe_to_probe_anthropic_api(&cfg, &good, &down));
        cfg.expected_ip.clear();
        assert!(!is_safe_to_probe_anthropic_api(&cfg, &good, &good));
        cfg.expected_ip = "未配置".to_string();
        assert!(!is_safe_to_probe_anthropic_api(&cfg, &good, &good));
    }

    #[test]
    fn vpn_cycles_and_mode_changes_discard_both_warm_routes() {
        let mut cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-pool-vpn-test"));
        cfg.proxy_port = 7897;
        let mut pool = ProbePool::new(&cfg);
        for port in [0, 0, 7897] {
            let now = Instant::now();
            pool.last_cf_used = Some(now);
            pool.last_tun_used = Some(now);
            pool.last_cf_rtt = Some((String::new(), now, 50));
            pool.last_tun_rtt = Some((String::new(), now, 50));
            cfg.proxy_port = port;
            pool.ensure_clients(&cfg, false, false);
            assert!(pool.last_cf_used.is_none() && pool.last_tun_used.is_none());
            assert!(pool.last_cf_rtt.is_none() && pool.last_tun_rtt.is_none());
        }
        assert!(pool.proxy_client.is_some() && pool.direct_v4.is_some());
    }

    #[test]
    fn fast_reset_preserves_same_identity_tracker_and_expires_stale_rtt() {
        let cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-pool-fast-test"));
        let mut pool = ProbePool::new(&cfg);
        let now = Instant::now();
        pool.api_tracker.sync_identity("192.220.27.106|7897");
        pool.api_tracker.record_sample(now, 210);
        pool.last_cf_rtt = Some(("192.220.27.106|LAX|proxy:7897".to_string(), now, 52));

        // Light socket reset keeps tracker & cached RTT so switching back to the same IP is 1-RTT.
        pool.ensure_clients(&cfg, true, false);
        assert!(pool.last_cf_used.is_none());
        assert!(pool.last_api_used.is_none());
        assert!(!pool.api_tracker.is_empty());
        assert_eq!(
            fresh_cached_rtt(&pool.last_cf_rtt, "192.220.27.106|LAX|proxy:7897", now),
            Some(52)
        );
        // Different IP or expired cache never reuses old RTT.
        assert_eq!(
            fresh_cached_rtt(&pool.last_cf_rtt, "112.137.21.100|SIN|proxy:7897", now),
            None
        );
        assert_eq!(
            fresh_cached_rtt(
                &pool.last_cf_rtt,
                "192.220.27.106|LAX|proxy:7897",
                now + crate::latency::API_STALE_EXPIRE_AGE + std::time::Duration::from_secs(1)
            ),
            None
        );

        // Full recalibration reset clears trackers cleanly.
        pool.ensure_clients(&cfg, true, true);
        assert!(pool.api_tracker.is_empty());
        assert!(pool.last_cf_rtt.is_none());
    }

    #[test]
    fn rebuild_proxy_client_clears_warm_api_and_cf_handles() {
        let cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-pool-rebuild-test"));
        let mut pool = ProbePool::new(&cfg);
        let now = Instant::now();
        pool.last_cf_used = Some(now);
        pool.last_api_used = Some(now);
        pool.last_api_warm = Some(ApiWarmupState { cold_connect_ms: 900, status_code: Some(404) });

        pool.rebuild_proxy_client(&cfg);
        assert!(pool.proxy_client.is_some());
        assert!(pool.last_cf_used.is_none());
        assert!(pool.last_api_used.is_none());
        assert!(pool.last_api_warm.is_none());
    }

    #[tokio::test]
    async fn stalled_primary_socket_falls_back_within_total_budget() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let stalled = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let stalled_addr = stalled.local_addr().unwrap();
        let healthy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let healthy_addr = healthy.local_addr().unwrap();

        let stall_task = tokio::spawn(async move {
            if let Ok((_sock, _)) = stalled.accept().await {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        });
        let health_task = tokio::spawn(async move {
            if let Ok((mut sock, _)) = healthy.accept().await {
                let mut req = [0u8; 512];
                let _ = sock.read(&mut req).await;
                let body = "ip=198.51.100.42\ncolo=LAX\nloc=US\ntls=TLSv1.3\nhttp=http/2\nwarp=off\n";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });

        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let mut tracker = ChannelRttTracker::new();
        let u0 = format!("http://{}/cdn-cgi/trace", stalled_addr);
        let u1 = format!("http://{}/cdn-cgi/trace", healthy_addr);
        let t0 = Instant::now();
        let (probe, matched_primary) = crate::probe::probe_trace_candidates_live(
            &client,
            &[u0.as_str(), u1.as_str()],
            true,
            &mut tracker,
            "proxy:7897",
            0,
            LiveTraceBudget {
                total: std::time::Duration::from_millis(600),
                attempt: std::time::Duration::from_millis(120),
            },
        )
        .await;
        let elapsed = t0.elapsed();
        stall_task.abort();
        let _ = health_task.await;

        assert!(probe.reachable, "fallback candidate should recover when primary stalls");
        assert_eq!(probe.ip, "198.51.100.42");
        assert_eq!(probe.loc.as_deref(), Some("US"));
        assert!(!matched_primary);
        assert!(elapsed < std::time::Duration::from_millis(550), "fallback stalled too long: {:?}", elapsed);
    }
}
