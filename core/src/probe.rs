use crate::config::ShieldConfig;
use crate::latency::{ChannelRttTracker, RECONNECT_SUSPECT_FLOOR_MS};
use reqwest::{Client, Proxy};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelProbe {
    pub ip: String,
    pub latency_ms: Option<u64>,
    pub colo: Option<String>,
    pub loc: Option<String>,
    pub tls: Option<String>,
    pub http: Option<String>,
    pub warp: Option<String>,
    pub reachable: bool,
}

impl ChannelProbe {
    pub fn unreachable() -> Self {
        Self {
            ip: "无法连通".to_string(),
            latency_ms: None,
            colo: None,
            loc: None,
            tls: None,
            http: None,
            warp: None,
            reachable: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiLatencyMetrics {
    /// Calibrated real-world 1-RTT HTTP/2 latency (Hampel-MAD + EWMA, zero handshake inflation)
    pub warm_rtt_ms: Option<u64>,
    /// Cold TCP + TLS 1.3 + HTTP/2 initial handshake time (for diagnostics)
    pub cold_connect_ms: Option<u64>,
    /// RFC 3550 smoothed jitter between consecutive warmed HTTP/2 probes
    pub jitter_ms: Option<u64>,
    /// HTTP status observed on api.anthropic.com edge
    pub status_code: Option<u16>,
    /// Honest raw 95th-percentile tail latency across the active sample window
    #[serde(default)]
    pub p95_rtt_ms: Option<u64>,
    /// Seconds elapsed since the last live API sample (detects stale idle readings)
    #[serde(default)]
    pub sample_age_secs: Option<u64>,
    /// Recent calibrated RTT history (up to 24 points) for the live sparkline card
    #[serde(default)]
    pub recent_rtts: Vec<u64>,
    /// Overall latency quality grade: S / A / B / C
    #[serde(default)]
    pub grade: Option<String>,
}

impl ApiLatencyMetrics {
    pub(crate) fn empty() -> Self {
        Self {
            warm_rtt_ms: None,
            cold_connect_ms: None,
            jitter_ms: None,
            status_code: None,
            p95_rtt_ms: None,
            sample_age_secs: None,
            recent_rtts: Vec::new(),
            grade: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkProbeResult {
    pub proxy: ChannelProbe,
    pub tun: ChannelProbe,
    pub claude_edge: ChannelProbe,
    pub api_latency: ApiLatencyMetrics,
}

const UA: &str = "curl/8.7.1";
const API_PROBE_URL: &str = "https://api.anthropic.com/";
const API_FULL_WARM_SAMPLES: usize = 4;
const API_LIVE_BOOTSTRAP_SAMPLES: usize = 2;
const API_SAMPLE_PACING_MS: u64 = 10;
const TRACE_SAMPLE_PACING_MS: u64 = 10;
const HTTP2_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(12);
const HTTP2_KEEPALIVE_TIMEOUT: Duration = Duration::from_secs(5);
/// Aligned with `pool_idle_timeout = 180s` + 12s HTTP/2 PING keep-alives: sockets stay warm up
/// to 165s so background ~60s keepalive + popover clicks reuse warm streams in 1 RTT.
const WARM_CONN_TTL: Duration = Duration::from_secs(165);
/// Hard total deadline for live trace fallback probing so a dead proxy fails fast (<= 4.5s)
/// instead of head-of-line blocking `FfiEngine` for 24s.
const LIVE_TRACE_TOTAL_BUDGET: Duration = Duration::from_millis(4500);
/// Hard total deadline for one-shot gate/detect/purity trace probing so offline networks fail fast.
const ONE_SHOT_TRACE_TOTAL_BUDGET: Duration = Duration::from_secs(9);
pub(crate) const MAX_TRACE_BODY_BYTES: usize = 64 * 1024;
pub(crate) const MAX_INTEL_BODY_BYTES: usize = 256 * 1024;

pub(crate) async fn read_bounded_bytes(mut resp: reqwest::Response, max_bytes: usize) -> Option<Vec<u8>> {
    if resp.content_length().is_some_and(|len| len > max_bytes as u64) {
        return None;
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await.ok()? {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return None;
        }
        out.extend_from_slice(&chunk);
    }
    Some(out)
}

pub(crate) async fn read_bounded_text(resp: reqwest::Response, max_bytes: usize) -> Option<String> {
    let bytes = read_bounded_bytes(resp, max_bytes).await?;
    String::from_utf8(bytes).ok()
}

fn configure_h2_client(builder: reqwest::ClientBuilder, timeout_secs: u64) -> Result<Client, reqwest::Error> {
    builder
        .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
        .user_agent(UA)
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(timeout_secs.min(5)))
        .pool_max_idle_per_host(4)
        .pool_idle_timeout(Duration::from_secs(180))
        .tcp_keepalive(Some(Duration::from_secs(20)))
        .http2_adaptive_window(true)
        .http2_keep_alive_interval(Some(HTTP2_KEEPALIVE_INTERVAL))
        .http2_keep_alive_timeout(HTTP2_KEEPALIVE_TIMEOUT)
        .http2_keep_alive_while_idle(true)
        .tcp_nodelay(true)
        .build()
}

pub fn build_proxy_client(cfg: &ShieldConfig, timeout_secs: u64) -> Result<Client, reqwest::Error> {
    configure_h2_client(Client::builder().proxy(Proxy::all(cfg.proxy_http_url())?), timeout_secs)
}

pub fn build_direct_v4_client(timeout_secs: u64) -> Result<Client, reqwest::Error> {
    configure_h2_client(Client::builder().no_proxy(), timeout_secs)
}

pub fn build_direct_v6_client(timeout_secs: u64) -> Result<Client, reqwest::Error> {
    Client::builder()
        .no_proxy()
        .local_address(IpAddr::V6(Ipv6Addr::UNSPECIFIED))
        .user_agent(UA)
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(timeout_secs.min(2)))
        .tcp_nodelay(true)
        .build()
}

pub(crate) struct CfTrace {
    pub ip: String,
    pub colo: Option<String>,
    pub loc: Option<String>,
    pub tls: Option<String>,
    pub http: Option<String>,
    pub warp: Option<String>,
}

pub(crate) fn parse_cf_trace(body: &str) -> CfTrace {
    let mut ip = String::new();
    let mut colo = None;
    let mut loc = None;
    let mut tls = None;
    let mut http = None;
    let mut warp = None;
    for line in body.lines() {
        if let Some(v) = line.strip_prefix("ip=") {
            let v = v.trim();
            ip = v.parse::<IpAddr>().map(|a| a.to_string()).unwrap_or_else(|_| v.to_string());
        } else if let Some(v) = line.strip_prefix("colo=") {
            colo = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("loc=") {
            loc = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("tls=") {
            tls = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("http=") {
            http = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("warp=") {
            warp = Some(v.trim().to_string());
        }
    }
    CfTrace {
        ip,
        colo,
        loc,
        tls,
        http,
        warp,
    }
}

pub(crate) fn is_valid_ip_str(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 45
        && !s.contains(char::is_whitespace)
        && s.parse::<IpAddr>().is_ok()
}

fn trace_url_candidates(primary_url: &str) -> [&str; 2] {
    if primary_url.contains("1.1.1.1") {
        [primary_url, "https://www.cloudflare.com/cdn-cgi/trace"]
    } else {
        [primary_url, "https://1.1.1.1/cdn-cgi/trace"]
    }
}

async fn sample_warm_get_ms(client: &Client, url: &str) -> Option<u64> {
    let t0 = Instant::now();
    let resp = client.get(url).send().await.ok()?;
    let _ = read_bounded_bytes(resp, MAX_TRACE_BODY_BYTES).await;
    Some(t0.elapsed().as_millis().max(1) as u64)
}

async fn sample_warm_get_ms_bounded(client: &Client, url: &str, deadline: Instant) -> Option<u64> {
    let rem = deadline.saturating_duration_since(Instant::now());
    if rem.is_zero() {
        return None;
    }
    tokio::time::timeout(rem, sample_warm_get_ms(client, url))
        .await
        .ok()
        .flatten()
}

async fn sample_warm_head_ms(client: &Client, url: &str) -> Option<(u64, u16)> {
    let t0 = Instant::now();
    let resp = client.head(url).send().await.ok()?;
    let ms = t0.elapsed().as_millis().max(1) as u64;
    let status = resp.status().as_u16();
    let _ = read_bounded_bytes(resp, MAX_TRACE_BODY_BYTES).await;
    Some((ms, status))
}

pub async fn probe_trace_channel(
    client: &Client,
    primary_url: &str,
    measure_rtt: bool,
) -> ChannelProbe {
    probe_trace_channel_with_provenance(client, primary_url, measure_rtt).await.0
}

pub(crate) async fn probe_trace_channel_with_provenance(
    client: &Client,
    primary_url: &str,
    measure_rtt: bool,
) -> (ChannelProbe, bool) {
    let deadline = Instant::now() + ONE_SHOT_TRACE_TOTAL_BUDGET;
    for (cand_idx, trace_url) in trace_url_candidates(primary_url).into_iter().enumerate() {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            break;
        }
        if let Ok(Ok(resp)) = tokio::time::timeout(rem, client.get(trace_url).send()).await {
            if resp.status().is_success() {
                let rem_body = deadline.saturating_duration_since(Instant::now());
                if let Ok(Some(body)) = tokio::time::timeout(
                    rem_body.max(Duration::from_millis(300)),
                    read_bounded_text(resp, MAX_TRACE_BODY_BYTES),
                )
                .await
                {
                    let trace = parse_cf_trace(&body);
                    if is_valid_ip_str(&trace.ip) {
                        let rtt = if measure_rtt {
                            let mut samples = Vec::with_capacity(2);
                            for idx in 0..2 {
                                if idx > 0 {
                                    tokio::time::sleep(Duration::from_millis(TRACE_SAMPLE_PACING_MS))
                                        .await;
                                }
                                if let Some(ms) = sample_warm_get_ms_bounded(client, trace_url, deadline).await {
                                    samples.push(ms);
                                }
                            }
                            samples.into_iter().min()
                        } else {
                            None
                        };
                        return (
                            ChannelProbe {
                                ip: trace.ip,
                                latency_ms: rtt,
                                colo: trace.colo,
                                loc: trace.loc,
                                tls: trace.tls,
                                http: trace.http,
                                warp: trace.warp,
                                reachable: true,
                            },
                            cand_idx == 0,
                        );
                    }
                }
            }
        }
    }

    for fallback in ["https://api.ipify.org", "https://ifconfig.me/ip"] {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            break;
        }
        if let Ok(Ok(resp)) = tokio::time::timeout(rem, client.get(fallback).send()).await {
            if resp.status().is_success() {
                let rem_body = deadline.saturating_duration_since(Instant::now());
                if let Ok(Some(text)) = tokio::time::timeout(
                    rem_body.max(Duration::from_millis(300)),
                    read_bounded_text(resp, MAX_TRACE_BODY_BYTES),
                )
                .await
                {
                    let ip = text.trim().to_string();
                    if is_valid_ip_str(&ip) {
                        let rtt = if measure_rtt {
                            sample_warm_get_ms_bounded(client, fallback, deadline).await
                        } else {
                            None
                        };
                        return (
                            ChannelProbe {
                                ip,
                                latency_ms: rtt,
                                colo: None,
                                loc: None,
                                tls: None,
                                http: None,
                                warp: None,
                                reachable: true,
                            },
                            false,
                        );
                    }
                }
            }
        }
    }

    (ChannelProbe::unreachable(), false)
}

struct CalibrateOpts {
    assume_warm: bool,
    burst_samples: usize,
    bootstrap_min: usize,
    deadline: Instant,
}

async fn calibrate_live_get_rtt(
    client: &Client,
    url: &str,
    first_ms: u64,
    tracker: &mut ChannelRttTracker,
    opts: CalibrateOpts,
) {
    let now = Instant::now();
    let pacing = Duration::from_millis(TRACE_SAMPLE_PACING_MS);
    if tracker.is_empty() || (!opts.assume_warm && opts.burst_samples > 1) {
        let count = opts.burst_samples.max(opts.bootstrap_min);
        let mut warm_samples = Vec::with_capacity(count);
        for idx in 0..count {
            if idx > 0 {
                let rem = opts.deadline.saturating_duration_since(Instant::now());
                if rem.is_zero() {
                    break;
                }
                tokio::time::sleep(pacing.min(rem)).await;
            }
            if let Some(ms) = sample_warm_get_ms_bounded(client, url, opts.deadline).await {
                warm_samples.push(ms);
            } else {
                break;
            }
        }
        if !warm_samples.is_empty() {
            tracker.record_bootstrap_samples(Instant::now(), &warm_samples);
        } else if first_ms < RECONNECT_SUSPECT_FLOOR_MS {
            tracker.record_sample(now, first_ms);
        }
    } else if !opts.assume_warm {
        // Socket was just re-warmed by the initial trace GET; keep the calibrated rolling window
        // and update it with 1 warm GET (+1 confirm only on anomaly).
        if let Some(warm_ms) = sample_warm_get_ms_bounded(client, url, opts.deadline).await {
            if tracker.needs_confirmation(warm_ms) {
                let rem = opts.deadline.saturating_duration_since(Instant::now());
                if !rem.is_zero() {
                    tokio::time::sleep(pacing.min(rem)).await;
                    if let Some(confirm_ms) = sample_warm_get_ms_bounded(client, url, opts.deadline).await {
                        tracker.record_confirmed_pair(Instant::now(), warm_ms, confirm_ms);
                    }
                }
            } else {
                tracker.record_sample(Instant::now(), warm_ms);
            }
        }
    } else if opts.burst_samples > 1 {
        let mut warm_samples = Vec::with_capacity(opts.burst_samples);
        if !tracker.is_suspect_spike(first_ms) {
            warm_samples.push(first_ms);
        }
        while warm_samples.len() < opts.burst_samples {
            let rem = opts.deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                break;
            }
            tokio::time::sleep(pacing.min(rem)).await;
            if let Some(ms) = sample_warm_get_ms_bounded(client, url, opts.deadline).await {
                warm_samples.push(ms);
            } else {
                break;
            }
        }
        if !warm_samples.is_empty() {
            tracker.record_bootstrap_samples(Instant::now(), &warm_samples);
        }
    } else if tracker.needs_confirmation(first_ms) {
        let rem = opts.deadline.saturating_duration_since(Instant::now());
        if !rem.is_zero() {
            tokio::time::sleep(pacing.min(rem)).await;
            if let Some(confirm_ms) = sample_warm_get_ms_bounded(client, url, opts.deadline).await {
                tracker.record_confirmed_pair(Instant::now(), first_ms, confirm_ms);
            }
        }
    } else {
        tracker.record_sample(now, first_ms);
    }
}

pub(crate) async fn probe_trace_channel_live(
    client: &Client,
    primary_url: &str,
    assume_warm: bool,
    tracker: &mut ChannelRttTracker,
    channel_tag: &str,
    burst_samples: usize,
) -> (ChannelProbe, bool) {
    let deadline = Instant::now() + LIVE_TRACE_TOTAL_BUDGET;
    for (cand_idx, trace_url) in trace_url_candidates(primary_url).into_iter().enumerate() {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            break;
        }
        let t0 = Instant::now();
        if let Ok(Ok(resp)) = tokio::time::timeout(rem, client.get(trace_url).send()).await {
            if resp.status().is_success() {
                let rem_body = deadline.saturating_duration_since(Instant::now());
                if let Ok(Some(body)) = tokio::time::timeout(
                    rem_body.max(Duration::from_millis(300)),
                    read_bounded_text(resp, MAX_TRACE_BODY_BYTES),
                )
                .await
                {
                    let first_ms = t0.elapsed().as_millis().max(1) as u64;
                    let trace = parse_cf_trace(&body);
                    if is_valid_ip_str(&trace.ip) {
                        let identity = format!(
                            "{}|{}|{}",
                            trace.ip,
                            trace.colo.as_deref().unwrap_or(""),
                            channel_tag
                        );
                        tracker.sync_identity(&identity);
                        if burst_samples == 0 {
                            if assume_warm && !tracker.is_suspect_spike(first_ms) {
                                tracker.record_sample(Instant::now(), first_ms);
                            }
                        } else {
                            calibrate_live_get_rtt(client, trace_url, first_ms, tracker, CalibrateOpts { assume_warm, burst_samples, bootstrap_min: 2, deadline }).await;
                        }
                        return (
                            ChannelProbe {
                                ip: trace.ip,
                                latency_ms: tracker.baseline_rtt(),
                                colo: trace.colo,
                                loc: trace.loc,
                                tls: trace.tls,
                                http: trace.http,
                                warp: trace.warp,
                                reachable: true,
                            },
                            cand_idx == 0,
                        );
                    }
                }
            }
        }
    }

    for fallback in ["https://api.ipify.org", "https://ifconfig.me/ip"] {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            break;
        }
        let t0 = Instant::now();
        if let Ok(Ok(resp)) = tokio::time::timeout(rem, client.get(fallback).send()).await {
            if resp.status().is_success() {
                let rem_body = deadline.saturating_duration_since(Instant::now());
                if let Ok(Some(text)) = tokio::time::timeout(
                    rem_body.max(Duration::from_millis(300)),
                    read_bounded_text(resp, MAX_TRACE_BODY_BYTES),
                )
                .await
                {
                    let ip = text.trim().to_string();
                    if is_valid_ip_str(&ip) {
                        let first_ms = t0.elapsed().as_millis().max(1) as u64;
                        let identity = format!("{}|fallback|{}", ip, channel_tag);
                        tracker.sync_identity(&identity);
                        if burst_samples == 0 {
                            if assume_warm && !tracker.is_suspect_spike(first_ms) {
                                tracker.record_sample(Instant::now(), first_ms);
                            }
                        } else {
                            calibrate_live_get_rtt(client, fallback, first_ms, tracker, CalibrateOpts { assume_warm, burst_samples: 1, bootstrap_min: 1, deadline }).await;
                        }
                        return (
                            ChannelProbe {
                                ip,
                                latency_ms: tracker.baseline_rtt(),
                                colo: None,
                                loc: None,
                                tls: None,
                                http: None,
                                warp: None,
                                reachable: true,
                            },
                            false,
                        );
                    }
                }
            }
        }
    }

    (ChannelProbe::unreachable(), false)
}

pub(crate) struct ApiWarmupState {
    pub(crate) cold_connect_ms: u64,
    pub(crate) status_code: Option<u16>,
}

pub(crate) async fn warmup_anthropic_api(client: &Client) -> Option<ApiWarmupState> {
    let (cold_connect_ms, status) = sample_warm_head_ms(client, API_PROBE_URL).await?;
    Some(ApiWarmupState {
        cold_connect_ms,
        status_code: Some(status),
    })
}

/// Real-time calibrated Anthropic API 1-RTT sampler:
/// - In live mode (`full_burst = false`) on a warm stream: 1 single HEAD (~290ms), plus 1 instant
///   confirmation HEAD only when `needs_confirmation` detects a spike or sharp drop.
/// - On cold start / empty tracker: warms first (never counting cold handshake as RTT) and takes
///   2 warm samples (live) or 4 warm samples (full burst) to populate the rolling window cleanly.
pub(crate) async fn sample_anthropic_api_live(
    client: &Client,
    warm: Option<ApiWarmupState>,
    already_warm: bool,
    full_burst: bool,
    tracker: &mut ChannelRttTracker,
) -> (ApiLatencyMetrics, Option<ApiWarmupState>) {
    let Some(mut warm) = warm else {
        return (ApiLatencyMetrics::empty(), None);
    };

    let target_burst = if full_burst {
        API_FULL_WARM_SAMPLES
    } else {
        API_LIVE_BOOTSTRAP_SAMPLES
    };

    if tracker.is_empty() || (!already_warm && full_burst) {
        // Empty baseline or explicit cold recalibration: collect clean warm samples on the H2 stream
        let mut samples = Vec::with_capacity(target_burst);
        for idx in 0..target_burst {
            if idx > 0 {
                tokio::time::sleep(Duration::from_millis(API_SAMPLE_PACING_MS)).await;
            }
            if let Some((ms, status)) = sample_warm_head_ms(client, API_PROBE_URL).await {
                warm.status_code = Some(status);
                samples.push(ms);
            } else {
                break;
            }
        }
        if !samples.is_empty() {
            tracker.record_bootstrap_samples(Instant::now(), &samples);
        }
    } else if full_burst {
        // Explicit user recalibration on an already-warm stream: collect a fresh 4-sample burst
        let mut samples = Vec::with_capacity(API_FULL_WARM_SAMPLES);
        if let Some((first_ms, status)) = sample_warm_head_ms(client, API_PROBE_URL).await {
            warm.status_code = Some(status);
            if first_ms >= RECONNECT_SUSPECT_FLOOR_MS && tracker.is_suspect_spike(first_ms) {
                // Server had closed idle H2 socket; treat as warmup and re-sample cleanly
                warm.cold_connect_ms = first_ms;
            } else {
                samples.push(first_ms);
            }
        } else {
            return (ApiLatencyMetrics::empty(), None);
        }

        while samples.len() < API_FULL_WARM_SAMPLES {
            if !samples.is_empty() {
                tokio::time::sleep(Duration::from_millis(API_SAMPLE_PACING_MS)).await;
            }
            if let Some((ms, status)) = sample_warm_head_ms(client, API_PROBE_URL).await {
                warm.status_code = Some(status);
                samples.push(ms);
            } else {
                break;
            }
        }
        if !samples.is_empty() {
            tracker.record_bootstrap_samples(Instant::now(), &samples);
        }
    } else {
        // Steady-state real-time live tick: 1 single warm HEAD, instant 1-shot confirm on anomalies
        let Some((first_ms, status)) = sample_warm_head_ms(client, API_PROBE_URL).await else {
            return (ApiLatencyMetrics::empty(), None);
        };
        warm.status_code = Some(status);

        if tracker.needs_confirmation(first_ms) {
            tokio::time::sleep(Duration::from_millis(API_SAMPLE_PACING_MS)).await;
            if let Some((confirm_ms, confirm_status)) =
                sample_warm_head_ms(client, API_PROBE_URL).await
            {
                warm.status_code = Some(confirm_status);
                let discarded_spike =
                    tracker.record_confirmed_pair(Instant::now(), first_ms, confirm_ms);
                if discarded_spike && first_ms >= RECONNECT_SUSPECT_FLOOR_MS {
                    warm.cold_connect_ms = first_ms;
                }
            }
        } else {
            tracker.record_sample(Instant::now(), first_ms);
        }
    }

    let now = Instant::now();
    let metrics = match tracker.current_summary() {
        Some(summary) => ApiLatencyMetrics {
            warm_rtt_ms: Some(summary.warm_rtt_ms),
            cold_connect_ms: Some(warm.cold_connect_ms),
            jitter_ms: Some(summary.jitter_ms),
            status_code: warm.status_code,
            p95_rtt_ms: Some(summary.p95_rtt_ms),
            sample_age_secs: tracker.sample_age_secs(now),
            recent_rtts: tracker.recent_rtts(),
            grade: Some(summary.grade.to_string()),
        },
        None => ApiLatencyMetrics {
            warm_rtt_ms: None,
            cold_connect_ms: Some(warm.cold_connect_ms),
            jitter_ms: None,
            status_code: warm.status_code,
            p95_rtt_ms: None,
            sample_age_secs: None,
            recent_rtts: Vec::new(),
            grade: None,
        },
    };
    (metrics, Some(warm))
}

pub(crate) fn split_primary_edge_probe(proxy: &ChannelProbe, matched_primary: bool) -> ChannelProbe {
    if matched_primary { proxy.clone() } else { ChannelProbe::unreachable() }
}

pub async fn quick_gate_probe(cfg: &ShieldConfig) -> (ChannelProbe, ChannelProbe, ChannelProbe) {
    let proxy_client = build_proxy_client(cfg, 5);
    let direct_client = build_direct_v4_client(5);

    match (proxy_client, direct_client) {
        (Ok(pc), Ok(dc)) => {
            let ((proxy, matched_edge), tun) = tokio::join!(
                probe_trace_channel_with_provenance(&pc, "https://claude.ai/cdn-cgi/trace", false),
                probe_trace_channel(&dc, "https://1.1.1.1/cdn-cgi/trace", false)
            );
            let claude_edge = split_primary_edge_probe(&proxy, matched_edge);
            (proxy, tun, claude_edge)
        }
        _ => {
            let err = ChannelProbe::unreachable();
            (err.clone(), err.clone(), err)
        }
    }
}

pub(crate) fn is_connection_fresh(last_used: Option<Instant>, now: Instant) -> bool {
    last_used
        .map(|ts| now.saturating_duration_since(ts) < WARM_CONN_TTL)
        .unwrap_or(false)
}

pub use crate::probe_pool::{ProbePool, ProbePreempt};

/// Full telemetry network probe for Menu Bar Radar (all channels + calibrated Anthropic API 1-RTT)
pub async fn full_telemetry_probe(cfg: &ShieldConfig) -> NetworkProbeResult {
    let mut pool = ProbePool::new(cfg);
    pool.probe_full(cfg, false).await
}

/// Light one-shot telemetry probe (warmed 3-channel live probe)
pub async fn light_telemetry_probe(cfg: &ShieldConfig) -> NetworkProbeResult {
    let mut pool = ProbePool::new(cfg);
    pool.probe_light(cfg, false).await
}

#[cfg(test)]
mod tests {
    use super::{is_connection_fresh, is_valid_ip_str, parse_cf_trace, ChannelProbe, WARM_CONN_TTL};
    use std::time::{Duration, Instant};

    #[test]
    fn connection_freshness_expires_after_warm_ttl() {
        let t0 = Instant::now();
        assert!(!is_connection_fresh(None, t0));
        assert!(is_connection_fresh(Some(t0), t0 + Duration::from_secs(15)));
        assert!(!is_connection_fresh(Some(t0), t0 + WARM_CONN_TTL));
    }

    #[test]
    fn parse_cf_trace_extracts_fields_and_validates_ip() {
        let trace = parse_cf_trace(
            "ip=45.77.12.34\ncolo=LAX\nloc=US\ntls=TLSv1.3\nhttp=http/2\nwarp=off\n",
        );
        assert_eq!(trace.ip, "45.77.12.34");
        assert_eq!(trace.colo.as_deref(), Some("LAX"));
        assert_eq!(trace.loc.as_deref(), Some("US"));
        assert_eq!(trace.tls.as_deref(), Some("TLSv1.3"));
        assert_eq!(trace.http.as_deref(), Some("http/2"));
        assert_eq!(trace.warp.as_deref(), Some("off"));
        assert!(is_valid_ip_str(&trace.ip));
        assert!(is_valid_ip_str("2001:db8::1"));
        assert!(!is_valid_ip_str("45.77.12.34/bad"));
        assert!(!is_valid_ip_str("<html>error</html>"));
        assert_eq!(ChannelProbe::unreachable().ip, "无法连通");
    }

    #[test]
    fn fallback_trace_answer_never_spoofs_claude_edge_probe() {
        let fallback_proxy = ChannelProbe {
            ip: "45.77.12.34".into(),
            latency_ms: Some(42),
            colo: Some("LAX".into()),
            loc: Some("US".into()),
            tls: Some("TLSv1.3".into()),
            http: Some("http/2".into()),
            warp: Some("off".into()),
            reachable: true,
        };
        let verified_edge = super::split_primary_edge_probe(&fallback_proxy, true);
        assert!(verified_edge.reachable);
        assert_eq!(verified_edge.ip, "45.77.12.34");

        let unverified_edge = super::split_primary_edge_probe(&fallback_proxy, false);
        assert!(!unverified_edge.reachable);
        assert_eq!(unverified_edge.ip, "无法连通");
    }
}
