use crate::config::ShieldConfig;
use crate::probe::{
    build_system_v4_client, build_direct_v6_client, probe_primary_claude_trace, build_proxy_client, is_valid_ip_str,
    parse_cf_trace, probe_trace_channel,
};
use crate::geo_vote::{fetch_ipinfo_with_fallback, fetch_json_with_breaker};
use crate::purity_intel::{
    classify_ip_profile, fetch_scamalytics, fuse_fraud_scores, get_cached_phase2_intel,
    is_phase2_cacheable, is_provider_circuit_open, put_cached_phase2_intel, CachedPhase2Intel,
};
use crate::purity_fields::{filter_ippure_for_exit, ippure_matches_exit, IntelView, IpGeo};
use crate::purity_score::{
    evaluate_purity_score, is_dns_verified, is_region_supported, timezones_match,
    ApiExit, PuritySignals,
};
use crate::dns_leak::probe_edns;
use chrono::Local;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskFactor {
    pub severity: String, // "critical" | "warn" | "good"
    pub title: String,
    pub detail: String,
    pub penalty: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsProbeInfo {
    pub ip: Option<String>,
    pub geo: Option<String>,
    pub leaked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurityReport {
    pub checked_at: String,
    pub exit_ip: String,
    pub expected_ip: String,
    pub claude_edge_ip: String,
    pub tun_ip: String,
    /// None: not probed. Some(unreachable): attempted, but no usable API trace.
    #[serde(default)]
    pub api_edge: Option<crate::probe::ChannelProbe>,
    /// Original system trace, only when a tunnel-bound web confirmation replaced it.
    #[serde(default)]
    pub system_canary: Option<crate::probe::ChannelProbe>,
    pub dual_channel_match: bool,
    pub claude_edge_match: bool,
    pub country_code: String,
    pub country: String,
    pub region: String,
    pub city: String,
    pub isp: String,
    pub asn: String,
    pub ip_type: String,
    pub is_residential: bool,
    pub is_hosting: bool,
    pub is_proxy_or_vpn: bool,
    pub is_tor: bool,
    pub is_broadcast: bool,
    #[serde(default)]
    pub is_anycast: bool,
    #[serde(default)]
    pub is_blacklisted: bool,
    pub region_supported: bool,
    pub ip_timezone: Option<String>,
    pub target_timezone: String,
    pub timezone_aligned: bool,
    pub claude_colo: Option<String>,
    pub claude_tls: Option<String>,
    pub claude_warp: Option<String>,
    #[serde(default)]
    pub scamalytics_score: Option<u64>,
    pub ippure_fraud_score: Option<u64>,
    pub proxycheck_risk: Option<u64>,
    #[serde(default)]
    pub ipquery_risk: Option<u64>,
    pub combined_fraud_score: Option<u64>,
    pub dns_proxy: DnsProbeInfo,
    pub dns_tun: DnsProbeInfo,
    pub dns_leak: bool,
    #[serde(default)]
    pub dns_ecs_leak: bool,
    pub ipv6_leak: bool,
    pub ipv6_exposed_ip: Option<String>,
    pub purity_score: u8,
    pub grade: String,   // S, A, B, C, F
    pub verdict: String, // Short shared risk label, e.g. "极低风险 · 环境几乎无懈可击"
    /// One honest sentence from the shared risk scale (core/src/risk_level.rs).
    #[serde(default)]
    pub risk_headline: String,
    pub factors: Vec<RiskFactor>,
}

impl PurityReport {
    pub fn dns_verified(&self) -> bool {
        is_dns_verified(&self.dns_proxy, &self.dns_tun)
    }
}

/// Phase-2 fraud/geo intel for ANY IP (15-min SWR cache + per-provider 429 breaker). Shared by the
/// Mac purity audit, phone check (`phone_check::score_ip`), and mobile probe.
pub(crate) async fn fetch_phase2_intel(pc: &Client, ip: &str) -> CachedPhase2Intel {
    if let Some(cached) = get_cached_phase2_intel(ip) {
        return cached;
    }
    let proxycheck_url = format!("https://proxycheck.io/v2/{}?vpn=1&asn=1&risk=1", ip);
    let ipapi_url = format!("http://ip-api.com/json/{}?fields=status,country,countryCode,regionName,city,timezone,isp,org,as,asname,mobile,proxy,hosting,query", ip);
    let ipwho_url = format!("https://ipwho.is/{}", ip);
    let ipapi_is_url = format!("https://api.ipapi.is/?q={}", ip);
    let ipquery_url = format!("https://api.ipquery.io/{}", ip);
    let (scamalytics, proxycheck, ipapi, ipinfo, ipwho, ipapi_is, ipquery) = tokio::join!(
        fetch_scamalytics(pc, ip),
        fetch_json_with_breaker(pc, &proxycheck_url, Some("proxycheck")),
        fetch_json_with_breaker(pc, &ipapi_url, Some("ipapi")),
        fetch_ipinfo_with_fallback(pc, ip),
        fetch_json_with_breaker(pc, &ipwho_url, Some("ipwho")),
        fetch_json_with_breaker(pc, &ipapi_is_url, Some("ipapi_is")),
        fetch_json_with_breaker(pc, &ipquery_url, Some("ipquery"))
    );
    let fresh = CachedPhase2Intel {
        scamalytics,
        proxycheck,
        ipapi,
        ipinfo,
        ipwho,
        ipapi_is,
        ipquery,
        cached_at: std::time::Instant::now(),
    };
    // Cache only sufficiently complete intel (>=2 GeoIP voters + >=2 fraud engines, or >=1 when
    // breakers are open) so a transient wake-up blip never pins degraded data for 15 minutes.
    if is_phase2_cacheable(&fresh) {
        put_cached_phase2_intel(ip, fresh.clone());
    }
    fresh
}

pub(crate) async fn fetch_json(client: &Client, url: &str) -> Option<Value> {
    fetch_json_with_breaker(client, url, None).await
}

async fn probe_ipv6_cf(client: &Client) -> Option<String> {
    let resp = client
        .get("https://[2606:4700:4700::1111]/cdn-cgi/trace")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = crate::probe::read_bounded_text(resp, crate::probe::MAX_TRACE_BODY_BYTES).await?;
    let trace = parse_cf_trace(&body);
    if trace.ip.contains(':') && is_valid_ip_str(&trace.ip) {
        Some(trace.ip)
    } else {
        None
    }
}

async fn probe_ipv6_ipify(client: &Client) -> Option<String> {
    let resp = client.get("https://api6.ipify.org").send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let ip = crate::probe::read_bounded_text(resp, crate::probe::MAX_TRACE_BODY_BYTES).await?.trim().to_string();
    if ip.contains(':') && is_valid_ip_str(&ip) {
        Some(ip)
    } else {
        None
    }
}

async fn probe_ipv6_with_client(client: &Client) -> Option<String> {
    let (cf_ip, ipify_ip) = tokio::join!(probe_ipv6_cf(client), probe_ipv6_ipify(client));
    cf_ip.or(ipify_ip)
}

async fn probe_ipv6_leak(vpn: bool) -> (bool, Option<String>) {
    // Always test the system default IPv6 path (physical NIC / en0): an IPv4-only utun can hide an active ISP IPv6 leak.
    let direct_fut = async {
        match build_direct_v6_client(2) {
            Ok(c) => probe_ipv6_with_client(&c).await,
            Err(_) => None,
        }
    };
    if !vpn {
        return match direct_fut.await {
            Some(ip) => (true, Some(ip)),
            None => (false, None),
        };
    }
    let utun_fut = async {
        let Ok(name) = crate::vpn::interface() else { return None };
        #[cfg(target_os = "macos")]
        let builder = Client::builder().no_proxy().interface(&name);
        #[cfg(not(target_os = "macos"))]
        let builder = { let _ = name; Client::builder().no_proxy() };
        let Ok(c) = builder
            .local_address(std::net::IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(2))
            .build()
        else { return None };
        probe_ipv6_with_client(&c).await
    };
    let (direct_ip, utun_ip) = tokio::join!(direct_fut, utun_fut);
    match direct_ip.or(utun_ip) {
        Some(ip) => (true, Some(ip)),
        None => (false, None),
    }
}

/// 6-source Threat Intelligence & Environment Leak Audit:
/// Scamalytics + ProxyCheck + IPQuery + IPPure + IPinfo + IP-API + EDNS/ECS + IPv6 + 3-point exit.
pub async fn run_purity_audit(cfg: &ShieldConfig) -> PurityReport {
    let checked_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    if crate::gate_supervisor::block_service_probe(cfg).await {
        return fallback_error_report(cfg, checked_at);
    }
    let pc = match build_proxy_client(cfg, 8) {
        Ok(c) => c,
        Err(_) => return fallback_error_report(cfg, checked_at),
    };
    let dc = match build_system_v4_client(cfg, 8) {
        Ok(c) => c,
        Err(_) => return fallback_error_report(cfg, checked_at),
    };

    // Streaming parallel pipeline: launch TUN/IPPure/EDNS/IPv6 immediately, then kick off
    // Phase 2 intel as soon as `claude_trace` resolves (~250ms) with 15-min IP SWR cache.
    let (pc_bg, pc_edns, dc_bg1, dc_bg2) = (pc.clone(), pc.clone(), dc.clone(), dc.clone());
    let mut tun_fut = Some(tokio::spawn(async move { probe_trace_channel(&dc_bg1, "https://1.1.1.1/cdn-cgi/trace", false).await }));
    let mut ippure_fut = Some(tokio::spawn(async move { fetch_json_with_breaker(&pc_bg, "https://my.ippure.com/v1/info", Some("ippure")).await }));
    let edns_started_at = std::time::Instant::now();
    let edns_proxy_fut = tokio::spawn(async move { probe_edns(&pc_edns, 0).await });
    let edns_tun_fut = tokio::spawn(async move { probe_edns(&dc_bg2, 120).await });
    let ipv6_fut = tokio::spawn(probe_ipv6_leak(cfg.proxy_port == 0));

    let mut claude_trace = probe_primary_claude_trace(&pc).await;
    let mut tun_trace_opt: Option<crate::probe::ChannelProbe> = None;
    let mut claude_early_retried = false;

    if !claude_trace.reachable {
        let tun_probe = match tun_fut.take() {
            Some(h) => h.await.unwrap_or_else(|_| crate::probe::ChannelProbe::unreachable()),
            None => crate::probe::ChannelProbe::unreachable(),
        };
        if !tun_probe.reachable {
            if let Some(h) = ippure_fut.take() {
                h.abort();
            }
            edns_proxy_fut.abort();
            edns_tun_fut.abort();
            ipv6_fut.abort();
            return fallback_error_report(cfg, checked_at);
        }
        tun_trace_opt = Some(tun_probe);
        // TUN is up while proxy->Claude failed at t=0 (transient blip / route handoff):
        // retry Claude edge once with a fresh proxy client before judging or fetching Phase 2 intel.
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        let pc_retry = build_proxy_client(cfg, 6).unwrap_or_else(|_| pc.clone());
        let r_claude = probe_primary_claude_trace(&pc_retry).await;
        claude_early_retried = true;
        if r_claude.reachable {
            claude_trace = r_claude;
        }
    }

    // Strictly Claude-aligned exit IP: never fall back to `my.ippure.com`, whose traffic exits
    // the transit VPS on split-egress residential nodes and causes false datacenter/drift alerts.
    // Only use `tun_trace` as fallback when operating in VPN mode or when TUN already confirmed
    // a supported overseas exit (avoiding direct physical-NIC leaks from non-VPN utun interfaces).
    let has_tun = !crate::gate_net_watch::snapshot_utun_ipv4().is_empty();
    let tun_safe_fallback = has_tun
        && tun_trace_opt.as_ref().is_some_and(|t| {
            t.reachable
                && (cfg.proxy_port == 0
                    || t.loc.as_deref().is_some_and(is_region_supported))
        });
    let exit_ip_ref = if claude_trace.reachable {
        claude_trace.ip.as_str()
    } else if tun_safe_fallback {
        tun_trace_opt
            .as_ref()
            .map(|t| t.ip.as_str())
            .unwrap_or("无法连通")
    } else {
        "无法连通"
    };
    if exit_ip_ref == "无法连通" {
        if let Some(h) = tun_fut.take() {
            h.abort();
        }
        if let Some(h) = ippure_fut.take() {
            h.abort();
        }
        edns_proxy_fut.abort();
        edns_tun_fut.abort();
        ipv6_fut.abort();
        return fallback_error_report(cfg, checked_at);
    }
    let exit_ip = exit_ip_ref.to_owned();

    let phase2_client = if claude_trace.reachable { &pc } else { &dc };
    let phase2 = fetch_phase2_intel(phase2_client, &exit_ip).await;

    let (tun_res, raw_ippure, edns_p_res, edns_t_res, ipv6_res) = tokio::join!(
        async {
            if let Some(t) = tun_trace_opt {
                t
            } else if let Some(h) = tun_fut.take() {
                h.await.unwrap_or_else(|_| crate::probe::ChannelProbe::unreachable())
            } else {
                crate::probe::ChannelProbe::unreachable()
            }
        },
        async {
            match ippure_fut.take() {
                Some(h) => h.await.ok().flatten(),
                None => None,
            }
        },
        edns_proxy_fut,
        edns_tun_fut,
        ipv6_fut
    );
    let mut tun_trace = tun_res;
    let ippure_split_egress = raw_ippure.as_ref().is_some_and(|v| !ippure_matches_exit(v, &exit_ip));
    let mut ippure_val = filter_ippure_for_exit(raw_ippure, &exit_ip);
    let (mut dns_proxy, mut ecs_proxy_leak) = edns_p_res.unwrap_or((DnsProbeInfo { ip: None, geo: None, leaked: false }, false));
    let (mut dns_tun, mut ecs_tun_leak) = edns_t_res.unwrap_or((DnsProbeInfo { ip: None, geo: None, leaked: false }, false));
    let (ipv6_leak, ipv6_exposed_ip) = ipv6_res.unwrap_or((false, None));

    // Half-awake / route-handoff recovery: when proxy succeeded (`exit_ip` valid) but any
    // parallel leg (TUN, Cloudflare colo metadata, EDNS, IPPure) failed early at t=0, perform one
    // bounded confirmation retry with a fresh direct client so wake-settling never fakes a drop.
    // Skip re-running a second 7.5s hedged EDNS probe if the first probe already spent >= 6s
    // exhausting its full budget (endpoint unreachable rather than transient t=0 wake failure).
    let claude_colo_ok = claude_trace.colo.is_some() || claude_early_retried;
    let ippure_missing_for_retry = ippure_val.is_none() && !ippure_split_egress;
    let edns_budget_exhausted = edns_started_at.elapsed() >= std::time::Duration::from_secs(6);
    if needs_partial_recovery(tun_trace.reachable, claude_colo_ok, &dns_proxy, &dns_tun, ippure_missing_for_retry) {
        let retry_tun_needed = !tun_trace.reachable;
        let retry_claude_needed = !claude_colo_ok;
        let retry_dns_p_needed = !edns_budget_exhausted && !dns_proxy.leaked && dns_proxy.geo.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true);
        let retry_dns_t_needed = !edns_budget_exhausted && !dns_tun.leaked && dns_tun.geo.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true);
        let retry_ippure_needed = ippure_missing_for_retry && !is_provider_circuit_open("ippure");
        if retry_tun_needed || retry_claude_needed || retry_dns_p_needed || retry_dns_t_needed || retry_ippure_needed {
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        let dc_retry = build_system_v4_client(cfg, 6).unwrap_or_else(|_| dc.clone());

        let (r_tun, r_claude, r_dns_p, r_dns_t, r_ippure) = tokio::join!(
            async { if retry_tun_needed { Some(probe_trace_channel(&dc_retry, "https://1.1.1.1/cdn-cgi/trace", false).await) } else { None } },
            async { if retry_claude_needed { Some(probe_primary_claude_trace(&pc).await) } else { None } },
            async { if retry_dns_p_needed { Some(probe_edns(&pc, 0).await) } else { None } },
            async { if retry_dns_t_needed { Some(probe_edns(&dc_retry, 100).await) } else { None } },
            async { if retry_ippure_needed { fetch_json_with_breaker(&pc, "https://my.ippure.com/v1/info", Some("ippure")).await } else { None } }
        );
        if let Some(t) = r_tun.filter(|t| t.reachable) {
            tun_trace = t;
        }
        if let Some(c) = r_claude.filter(|c| c.reachable && c.ip == exit_ip && c.colo.is_some()) {
            claude_trace = c;
        }
        if let Some((dp, ep)) = r_dns_p.filter(|(d, _)| d.geo.is_some() || d.leaked) {
            dns_proxy = dp;
            ecs_proxy_leak = ecs_proxy_leak || ep;
        }
        if let Some((dt, et)) = r_dns_t.filter(|(d, _)| d.geo.is_some() || d.leaked) {
            dns_tun = dt;
            ecs_tun_leak = ecs_tun_leak || et;
        }
        if ippure_val.is_none() {
            ippure_val = filter_ippure_for_exit(r_ippure, &exit_ip);
        }
        }
    }
    let system_canary = if crate::probe::should_confirm_split_egress_claude_on_route(
        &tun_trace, claude_trace.reachable.then_some(claude_trace.ip.as_str()), has_tun,
    ) {
        let raw = tun_trace;
        tun_trace = crate::service_route::confirm_system_web(cfg.proxy_port).await;
        Some(raw)
    } else { None };
    let api_edge = if crate::probe_pool::is_safe_to_probe_anthropic_api(cfg, &claude_trace, &tun_trace)
        && !crate::gate_supervisor::block_service_probe(cfg).await
    {
        Some(crate::service_route::probe_api_exit(cfg.proxy_port, &cfg.expected_ip).await)
    } else { None };
    let (scamalytics_info, proxycheck_val, raw_ipapi_val, ipinfo_val, ipwho_val, ipapi_is_val, ipquery_val) = (
        phase2.scamalytics,
        phase2.proxycheck,
        phase2.ipapi,
        phase2.ipinfo,
        phase2.ipwho,
        phase2.ipapi_is,
        phase2.ipquery,
    );
    let ipapi_val = raw_ipapi_val.filter(|v| v.get("status").and_then(|s| s.as_str()) == Some("success"));
    let pc_entry = proxycheck_val.as_ref().and_then(|v| v.get(&exit_ip));
    let trace_loc = claude_trace
        .loc
        .as_deref()
        .or_else(|| (!claude_trace.reachable && tun_trace.ip == exit_ip).then_some(tun_trace.loc.as_deref()).flatten());
    let trace_colo = claude_trace
        .colo
        .as_deref()
        .or_else(|| (!claude_trace.reachable && tun_trace.ip == exit_ip).then_some(tun_trace.colo.as_deref()).flatten());
    let resolved = IntelView {
        trace_loc,
        claude_colo: trace_colo,
        ipapi: ipapi_val.as_ref(),
        ippure: ippure_val.as_ref(),
        pc: pc_entry,
        info: ipinfo_val.as_ref(),
        ipwho: ipwho_val.as_ref(),
        ipapi_is: ipapi_is_val.as_ref(),
        ipquery: ipquery_val.as_ref(),
        scam: scamalytics_info.as_ref(),
    }
    .resolve();
    resolved.vote().log_diagnostics(&exit_ip);
    let IpGeo { country_code, country, region, city, isp, asn, ip_timezone } = resolved.geo();
    let (scamalytics_score, is_blacklisted) = (resolved.scamalytics_score(), resolved.is_blacklisted());
    let (ippure_fraud_score, proxycheck_risk, ipquery_risk) =
        (resolved.ippure_fraud_score(), resolved.proxycheck_risk(), resolved.ipquery_risk());
    let (is_broadcast, is_anycast) = (resolved.is_broadcast(), resolved.is_anycast());
    let profile = classify_ip_profile(&resolved.classification());

    let combined_fraud_score = fuse_fraud_scores(
        scamalytics_score,
        proxycheck_risk,
        ipquery_risk,
        ippure_fraud_score,
        is_blacklisted,
        profile.is_proxy_or_vpn || profile.is_tor,
    );

    let blocked_edge_loc = claude_trace
        .loc
        .as_deref()
        .filter(|loc| !is_region_supported(loc))
        .or_else(|| tun_trace.loc.as_deref().filter(|loc| !is_region_supported(loc)))
        .map(|s| s.trim().to_ascii_uppercase());
    let region_supported = is_region_supported(&country_code) && blocked_edge_loc.is_none();
    let effective_country_code = if let Some(ref edge_loc) = blocked_edge_loc {
        edge_loc.clone()
    } else {
        country_code.clone()
    };
    let dual_channel_match = claude_trace.reachable
        && tun_trace.reachable
        && tun_trace.ip == exit_ip
        && (!cfg.is_ip_configured() || exit_ip == cfg.expected_ip);
    let claude_edge_match = claude_trace.reachable
        && claude_trace.ip == exit_ip
        && (!cfg.is_ip_configured() || claude_trace.ip == cfg.expected_ip);
    let dns_ecs_leak = ecs_proxy_leak || ecs_tun_leak;
    let dns_leak = dns_proxy.leaked || dns_tun.leaked || dns_ecs_leak;
    let timezone_aligned = timezones_match(ip_timezone.as_deref(), &cfg.target_tz);
    let geo_mismatch_detail = resolved.vote().geo_mismatch_detail.clone();

    let signals = PuritySignals {
        exit_ip: &exit_ip,
        expected_ip: &cfg.expected_ip,
        claude_edge_ip: &claude_trace.ip,
        tun_ip: &tun_trace.ip,
        api_exit: ApiExit::classify(api_edge.as_ref(), &exit_ip),
        system_canary_ip: system_canary.as_ref().map(|p| p.ip.as_str()),
        country_code: &effective_country_code,
        country: &country,
        city: &city,
        isp: &isp,
        asn: &asn,
        ip_type: &profile.ip_type,
        is_hosting: profile.is_hosting,
        is_proxy_or_vpn: profile.is_proxy_or_vpn,
        is_tor: profile.is_tor,
        is_broadcast,
        is_anycast,
        is_blacklisted,
        region_supported,
        dual_channel_match,
        claude_edge_match,
        dns_proxy: &dns_proxy,
        dns_tun: &dns_tun,
        dns_leak,
        dns_ecs_leak,
        ipv6_leak,
        ipv6_exposed_ip: ipv6_exposed_ip.as_deref(),
        scamalytics_score,
        ippure_fraud_score,
        proxycheck_risk,
        ipquery_risk,
        combined_fraud_score,
        ip_timezone: ip_timezone.as_deref(),
        target_timezone: &cfg.target_tz,
        timezone_aligned,
        claude_warp: claude_trace.warp.as_deref(),
        geo_mismatch_detail: geo_mismatch_detail.as_deref(),
    };
    let (final_score, grade, verdict, factors) = evaluate_purity_score(&signals);

    let report = PurityReport {
        checked_at,
        exit_ip,
        expected_ip: cfg.expected_ip.clone(),
        claude_edge_ip: claude_trace.ip,
        tun_ip: tun_trace.ip,
        api_edge,
        system_canary,
        dual_channel_match,
        claude_edge_match,
        country_code: effective_country_code,
        country,
        region,
        city,
        isp,
        asn,
        ip_type: profile.ip_type,
        is_residential: profile.is_residential,
        is_hosting: profile.is_hosting,
        is_proxy_or_vpn: profile.is_proxy_or_vpn,
        is_tor: profile.is_tor,
        is_broadcast,
        is_anycast,
        is_blacklisted,
        region_supported,
        ip_timezone,
        target_timezone: cfg.target_tz.clone(),
        timezone_aligned,
        claude_colo: claude_trace.colo,
        claude_tls: claude_trace.tls,
        claude_warp: claude_trace.warp,
        scamalytics_score,
        ippure_fraud_score,
        proxycheck_risk,
        ipquery_risk,
        combined_fraud_score,
        dns_proxy,
        dns_tun,
        dns_leak,
        dns_ecs_leak,
        ipv6_leak,
        ipv6_exposed_ip,
        purity_score: final_score,
        risk_headline: crate::risk_level::level_for(final_score).headline,
        grade,
        verdict,
        factors,
    };

    let complete_for_timeline = report.combined_fraud_score.is_some()
        && report.api_edge.as_ref().is_some_and(|api| api.verified_for(&report.exit_ip))
        && report.tun_ip != "无法连通"
        && report.claude_edge_ip != "无法连通";
    crate::shield_events::record_purity(cfg, report.purity_score, &report.grade, complete_for_timeline);
    cfg.write_cache_json("last_purity.json", &report);
    report
}

pub(crate) fn needs_partial_recovery(
    tun_reachable: bool,
    claude_has_colo: bool,
    dns_proxy: &DnsProbeInfo,
    dns_tun: &DnsProbeInfo,
    ippure_missing: bool,
) -> bool {
    !tun_reachable
        || !claude_has_colo
        || !is_dns_verified(dns_proxy, dns_tun)
        || (ippure_missing && !is_provider_circuit_open("ippure"))
}

pub(crate) fn fallback_error_report(cfg: &ShieldConfig, checked_at: String) -> PurityReport {
    PurityReport {
        checked_at,
        exit_ip: "无法连通".to_string(),
        expected_ip: cfg.expected_ip.clone(),
        claude_edge_ip: "无法连通".to_string(),
        tun_ip: "无法连通".to_string(),
        api_edge: None,
        system_canary: None,
        dual_channel_match: false,
        claude_edge_match: false,
        country_code: "??".to_string(),
        country: "Unknown".to_string(),
        region: "".to_string(),
        city: "Unknown".to_string(),
        isp: "无法连接代理".to_string(),
        asn: "-".to_string(),
        ip_type: "离线".to_string(),
        is_residential: false,
        is_hosting: false,
        is_proxy_or_vpn: false,
        is_tor: false,
        is_broadcast: false,
        is_anycast: false,
        is_blacklisted: false,
        region_supported: false,
        ip_timezone: None,
        target_timezone: cfg.target_tz.clone(),
        timezone_aligned: false,
        claude_colo: None,
        claude_tls: None,
        claude_warp: None,
        scamalytics_score: None,
        ippure_fraud_score: None,
        proxycheck_risk: None,
        ipquery_risk: None,
        combined_fraud_score: None,
        dns_proxy: DnsProbeInfo { ip: None, geo: None, leaked: false },
        dns_tun: DnsProbeInfo { ip: None, geo: None, leaked: false },
        dns_leak: false,
        dns_ecs_leak: false,
        ipv6_leak: false,
        ipv6_exposed_ip: None,
        purity_score: 0,
        grade: "F".to_string(),
        verdict: "代理或网络不可达 · 已熔断".to_string(),
        risk_headline: crate::risk_level::unknown_level().headline,
        factors: vec![RiskFactor {
            severity: "critical".to_string(),
            title: "无法连通本地代理".to_string(),
            detail: if cfg.proxy_port == 0 { crate::vpn::UNAVAILABLE.into() } else { format!("请检查代理服务 127.0.0.1:{} 与 TUN 模式是否运行", cfg.proxy_port) },
            penalty: -100,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_recovery_triggers_only_when_a_leg_failed() {
        let ok_dns = DnsProbeInfo {
            ip: Some("1.1.1.1".into()),
            geo: Some("United States - Cloudflare, Inc.".into()),
            leaked: false,
        };
        let empty_dns = DnsProbeInfo { ip: None, geo: None, leaked: false };
        assert!(!needs_partial_recovery(true, true, &ok_dns, &ok_dns, false));
        assert!(needs_partial_recovery(false, true, &ok_dns, &ok_dns, false));
        assert!(needs_partial_recovery(true, false, &ok_dns, &ok_dns, false));
        assert!(needs_partial_recovery(true, true, &ok_dns, &empty_dns, false));
        assert!(needs_partial_recovery(true, true, &ok_dns, &ok_dns, true));
    }
}
