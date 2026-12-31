use crate::config::ShieldConfig;
use crate::probe::{
    build_system_v4_client, probe_primary_claude_trace, build_proxy_client,
    probe_trace_channel,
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
    #[serde(default)]
    pub dns_verified: bool,
    pub dns_leak: bool,
    #[serde(default)]
    pub dns_ecs_leak: bool,
    #[serde(default)]
    pub ipv6_rules_verified: bool,
    #[serde(default)]
    pub ipv6_route_risk: bool,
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
    let ipwho_url = format!("https://ipwho.is/{}", ip);
    let ipapi_is_url = format!("https://api.ipapi.is/?q={}", ip);
    let ipquery_url = format!("https://api.ipquery.io/{}", ip);
    let (scamalytics, proxycheck, ipinfo, ipwho, ipapi_is, ipquery) = tokio::join!(
        fetch_scamalytics(pc, ip),
        fetch_json_with_breaker(pc, &proxycheck_url, Some("proxycheck")),
        fetch_ipinfo_with_fallback(pc, ip),
        fetch_json_with_breaker(pc, &ipwho_url, Some("ipwho")),
        fetch_json_with_breaker(pc, &ipapi_is_url, Some("ipapi_is")),
        fetch_json_with_breaker(pc, &ipquery_url, Some("ipquery"))
    );
    let fresh = CachedPhase2Intel {
        scamalytics,
        proxycheck,
        ipapi: None,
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

// UDP connect selects a local source without sending any data. A selected
// source is a risk indicator, never proof of a successful remote connection.
#[cfg(target_os = "macos")]
fn has_public_v6_route() -> bool {
    let Ok(socket) = std::net::UdpSocket::bind((std::net::Ipv6Addr::UNSPECIFIED, 0)) else { return false };
    socket.connect("[2606:4700:4700::1111]:443").is_ok()
        && socket.local_addr().is_ok_and(|addr| crate::fs_atomic::is_public_global_ip(addr.ip()))
}

/// A report must not outlive the configuration it measured.
struct AuditScope {
    profile: String,
    store: String,
    started: u64,
}

impl AuditScope {
    fn capture(cfg: &ShieldConfig) -> Option<Self> {
        let started = crate::exit_lease::current_unix_ms();
        let active = crate::profiles::strict_active_profile(cfg).ok()?;
        Some(Self { profile: active.id, store: active.store_uuid, started })
    }

    fn current(&self, cfg: &ShieldConfig) -> bool {
        let fresh = ShieldConfig::from_home(cfg.home_dir.clone());
        fresh.expected_ip == cfg.expected_ip && fresh.proxy_port == cfg.proxy_port
            && fresh.gate_enabled == cfg.gate_enabled && fresh.gate_port == cfg.gate_port
            && fresh.target_tz == cfg.target_tz && !crate::exit_lease::is_timestamp_revoked(cfg, self.started)
            && crate::profiles::strict_active_profile(&fresh)
                .is_ok_and(|active| active.id == self.profile && active.store_uuid == self.store)
    }

    async fn provider_client(&self, cfg: &ShieldConfig) -> Option<Client> {
        if !cfg.gate_enabled || !self.current(cfg) { return None; }
        let mut gated = cfg.clone();
        let gated = tokio::task::spawn_blocking(move || {
            let gate = crate::gate_ipc::query_gate_status_brief(&gated);
            let port = gate.desktop_launch_port(&gated).ok()?;
            if gate.upstream_failing || gated.gate_port != port { return None; }
            gated.proxy_port = port;
            Some(gated)
        }).await.ok().flatten()?;
        if !self.current(cfg) { return None; }
        build_proxy_client(&gated, 8).ok()
    }
}

fn can_share_exit(cfg: &ShieldConfig, web: &crate::probe::ChannelProbe, system: &crate::probe::ChannelProbe,
                  api: Option<&crate::probe::ChannelProbe>) -> bool {
    crate::probe_pool::is_safe_to_probe_anthropic_api(cfg, web, system)
        && api.is_some_and(|a| a.verified_for(&cfg.expected_ip))
        && cfg.expected_ip.parse().is_ok_and(crate::fs_atomic::is_public_global_ip)
}

pub async fn run_purity_audit(cfg: &ShieldConfig) -> PurityReport {
    let checked_at = crate::local_time::local_timestamp();

    let Some(scope) = AuditScope::capture(cfg) else { return fallback_error_report(cfg, checked_at); };
    if !scope.current(cfg) || crate::gate_supervisor::block_service_probe(cfg).await {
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

    // First establish the actual service route. No IP reputation or DNS
    // lookups should run in the background after a failed or cancelled audit.
    let (mut claude_trace, mut tun_trace) = tokio::join!(
        probe_primary_claude_trace(&pc),
        probe_trace_channel(&dc, "https://1.1.1.1/cdn-cgi/trace", false)
    );
    if !claude_trace.reachable && !tun_trace.reachable { return fallback_error_report(cfg, checked_at); }
    // A retry for missing metadata must never hide a known mismatch. If a
    // new successful probe observes drift, use that result and skip providers.
    let retry_web = !claude_trace.reachable
        || (claude_trace.colo.is_none() && claude_trace.verified_for(&cfg.expected_ip));
    if retry_web || !tun_trace.reachable {
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        if !scope.current(cfg) || crate::gate_supervisor::block_service_probe(cfg).await {
            return fallback_error_report(cfg, checked_at);
        }
        let (web, system) = tokio::join!(
            async {
                if !retry_web { return None; }
                Some(probe_primary_claude_trace(&build_proxy_client(cfg, 6).ok()?).await)
            },
            async {
                if tun_trace.reachable { return None; }
                Some(probe_trace_channel(&build_system_v4_client(cfg, 6).ok()?, "https://1.1.1.1/cdn-cgi/trace", false).await)
            }
        );
        if let Some(w) = web.filter(|v| v.reachable) {
            claude_trace = w;
        }
        if let Some(t) = system.filter(|t| t.reachable) { tun_trace = t; }
    }
    if !claude_trace.reachable || !scope.current(cfg) { return fallback_error_report(cfg, checked_at); }
    let exit_ip = claude_trace.ip.clone();
    let has_tun = !crate::gate_net_watch::snapshot_utun_ipv4().is_empty();
    let system_canary = if claude_trace.verified_for(&cfg.expected_ip)
        && crate::probe::should_confirm_split_egress_claude_on_route(&tun_trace, Some(&exit_ip), has_tun)
    {
        let raw = tun_trace;
        tun_trace = crate::service_route::confirm_system_web(cfg.proxy_port).await;
        Some(raw)
    } else { None };
    let api_edge = if crate::probe_pool::is_safe_to_probe_anthropic_api(cfg, &claude_trace, &tun_trace)
        && scope.current(cfg) && !crate::gate_supervisor::block_service_probe(cfg).await
    {
        Some(crate::service_route::probe_api_exit(cfg.proxy_port, &cfg.expected_ip).await)
    } else { None };

    // Keep a mismatch visible to the local user without disclosing that IP
    // to any of the optional third-party reputation providers.
    let provider = if can_share_exit(cfg, &claude_trace, &tun_trace, api_edge.as_ref()) {
        scope.provider_client(cfg).await
    } else { None };
    let unmeasured_dns = || (DnsProbeInfo { ip: None, geo: None, leaked: false }, false);
    let (phase2, ippure_val, (dns_proxy, ecs_proxy_leak), (dns_tun, ecs_tun_leak)) = if let Some(client) = &provider {
        let tunnel_dns = crate::vpn::client(0).ok().and_then(|builder| builder
            .timeout(std::time::Duration::from_secs(8)).build().ok());
        let began = std::time::Instant::now();
        let (intel, ip_info, (mut proxy, mut ecs_p), (mut tun, mut ecs_t)) = tokio::join!(
            fetch_phase2_intel(client, &exit_ip),
            fetch_json_with_breaker(client, "https://my.ippure.com/v1/info", Some("ippure")),
            probe_edns(client, 0),
            async { match &tunnel_dns {
                Some(c) => probe_edns(c, 120).await,
                None => unmeasured_dns(),
            } }
        );
        let split = ip_info.as_ref().is_some_and(|v| !ippure_matches_exit(v, &exit_ip));
        let mut ippure = filter_ippure_for_exit(ip_info, &exit_ip);
        let missing = ippure.is_none() && !split;
        let retry_dns = |d: &DnsProbeInfo| !d.leaked && !crate::purity_score::resolver_verified(d);
        if began.elapsed().as_secs() < 6 && needs_partial_recovery(
            tun_trace.reachable, claude_trace.colo.is_some(), &proxy, &tun, missing,
        )
            && (retry_dns(&proxy) || (tunnel_dns.is_some() && retry_dns(&tun)) || missing)
        {
            tokio::time::sleep(std::time::Duration::from_millis(800)).await;
            if let Some(fresh) = scope.provider_client(cfg).await {
                let (dp, dt, info) = tokio::join!(
                    async { if retry_dns(&proxy) { Some(probe_edns(&fresh, 0).await) } else { None } },
                    async { if retry_dns(&tun) { Some(probe_edns(tunnel_dns.as_ref()?, 100).await) } else { None } },
                    async { if missing { fetch_json_with_breaker(&fresh, "https://my.ippure.com/v1/info", Some("ippure")).await } else { None } }
                );
                if let Some((d, e)) = dp.filter(|(d, _)| d.geo.is_some() || d.leaked) { proxy = d; ecs_p |= e; }
                if let Some((d, e)) = dt.filter(|(d, _)| d.geo.is_some() || d.leaked) { tun = d; ecs_t |= e; }
                if missing { ippure = filter_ippure_for_exit(info, &exit_ip); }
            }
        }
        (intel, ippure, (proxy, ecs_p), (tun, ecs_t))
    } else {
        (CachedPhase2Intel {
            scamalytics: None, proxycheck: None, ipapi: None, ipinfo: None, ipwho: None, ipapi_is: None,
            ipquery: None, cached_at: std::time::Instant::now(),
        }, None, unmeasured_dns(), unmeasured_dns())
    };
    let (ipv6_leak, ipv6_exposed_ip): (bool, Option<String>) = (false, None);
    #[cfg(target_os = "macos")]
    let ipv6_rules_verified = crate::pf_guard::is_pf_kernel_verified();
    #[cfg(not(target_os = "macos"))]
    let ipv6_rules_verified = false;
    #[cfg(target_os = "macos")]
    let ipv6_route_risk = !ipv6_rules_verified && has_public_v6_route();
    #[cfg(not(target_os = "macos"))]
    let ipv6_route_risk = false;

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
    resolved.vote().log_diagnostics();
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
    let dns_verified = is_dns_verified(&dns_proxy, &dns_tun);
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
        ipv6_rules_verified,
        ipv6_route_risk,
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
    let (final_score, grade, verdict, mut factors) = evaluate_purity_score(&signals);
    if provider.is_none() {
        factors.insert(0, RiskFactor {
            severity: "warn".into(), title: "已跳过外部查询".into(),
            detail: "未确认全部服务线路与闸门放行状态，已跳过 IP 信誉及 DNS 查询。请先核验出口。".into(),
            penalty: 0,
        });
    }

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
        dns_verified,
        dns_leak,
        dns_ecs_leak,
        ipv6_rules_verified,
        ipv6_route_risk,
        ipv6_leak,
        ipv6_exposed_ip,
        purity_score: final_score,
        risk_headline: crate::risk_level::level_for(final_score).headline,
        grade,
        verdict,
        factors,
    };

    if !scope.current(cfg) { return fallback_error_report(cfg, report.checked_at); }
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
        dns_verified: false,
        dns_leak: false,
        dns_ecs_leak: false,
        ipv6_rules_verified: false,
        ipv6_route_risk: false,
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
    fn optional_lookups_require_three_matching_current_public_routes() {
        use crate::probe::ChannelProbe;
        let home = crate::TestTempPath(std::env::temp_dir().join(format!("cs-purity-scope-{}", std::process::id())));
        let dir = home.join(".config/claude-guard");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("expected_ip"), "1.1.1.1").unwrap();
        let mut cfg = ShieldConfig::from_home(home.to_path_buf());
        let scope = AuditScope::capture(&cfg).unwrap();
        let good = ChannelProbe { ip: cfg.expected_ip.clone(), loc: Some("US".into()), reachable: true,
            ..ChannelProbe::unreachable() };
        assert!(scope.current(&cfg) && can_share_exit(&cfg, &good, &good, Some(&good)));
        for bad in [
            ChannelProbe { ip: "1.0.0.1".into(), ..good.clone() },
            ChannelProbe { loc: None, ..good.clone() },
            ChannelProbe { loc: Some("XX".into()), ..good.clone() },
            ChannelProbe::unreachable()
        ] {
            assert!(!can_share_exit(&cfg, &bad, &good, Some(&good)));
            assert!(!can_share_exit(&cfg, &good, &bad, Some(&good)));
            assert!(!can_share_exit(&cfg, &good, &good, Some(&bad)));
        }
        assert!(!can_share_exit(&cfg, &good, &good, None));
        std::fs::write(dir.join("proxy_port"), "9988").unwrap();
        assert!(!scope.current(&cfg));
        cfg.expected_ip = "127.0.0.1".into();
        let local = ChannelProbe { ip: cfg.expected_ip.clone(), ..good };
        assert!(!can_share_exit(&cfg, &local, &local, Some(&local)));
    }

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
