use crate::config::ShieldConfig;
use crate::probe::{
    build_direct_v4_client, build_direct_v6_client, build_proxy_client, is_valid_ip_str,
    parse_cf_trace, probe_trace_channel,
};
use crate::purity_intel::{
    classify_ip_profile, fetch_scamalytics, fuse_fraud_scores, get_cached_phase2_intel,
    is_provider_circuit_open, put_cached_phase2_intel, trip_provider_circuit, CachedPhase2Intel,
    IpClassificationInput,
};
use crate::purity_score::{
    evaluate_purity_score, is_dns_leaked, is_dns_verified, is_region_supported, timezones_match,
    PuritySignals,
};
use chrono::Local;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static EDNS_NONCE_SEQ: AtomicU64 = AtomicU64::new(0);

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
    pub verdict: String, // Human-readable Chinese summary
    pub factors: Vec<RiskFactor>,
}

impl PurityReport {
    pub fn dns_verified(&self) -> bool {
        is_dns_verified(&self.dns_proxy, &self.dns_tun)
    }
}

async fn fetch_json_guarded(client: &Client, url: &str, provider: Option<&'static str>) -> Option<Value> {
    if provider.map(is_provider_circuit_open).unwrap_or(false) {
        return None;
    }
    let mut req = client.get(url);
    if url.contains("ipinfo.io") {
        req = req.header("Referer", "https://ipinfo.io/");
    }
    let resp = req.send().await.ok()?;
    let status = resp.status().as_u16();
    if status == 429 || status == 403 {
        if let Some(p) = provider {
            trip_provider_circuit(p);
        }
        return None;
    }
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<Value>().await.ok()
}

async fn fetch_json(client: &Client, url: &str) -> Option<Value> {
    fetch_json_guarded(client, url, None).await
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

/// `edns.ip-api.com` strictly requires a 32-character `[a-z0-9]{32}` subdomain; shorter labels
/// return HTTP 404. Emit two independent 64-bit SplitMix64 halves (`32` lowercase hex chars)
/// so every probe resolves in a single HTTP hop with zero 404/302 overhead.
pub(crate) fn fresh_edns_url() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = EDNS_NONCE_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = u64::from(std::process::id());
    let hi = splitmix64((nanos as u64) ^ seq.wrapping_mul(0x9e3779b97f4a7c15));
    let lo = splitmix64(((nanos >> 64) as u64) ^ pid.rotate_left(17) ^ hi.wrapping_add(seq));
    format!("http://{hi:016x}{lo:016x}.edns.ip-api.com/json")
}

/// Parse BOTH `/dns` (recursive resolver) and `/edns` (EDNS Client Subnet) payloads from
/// `edns.ip-api.com` so resolvers forwarding a blocked-region ECS subnet are caught too.
pub(crate) fn parse_edns_response(v: &Value) -> Option<(DnsProbeInfo, bool)> {
    let ip = v
        .pointer("/dns/ip")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let geo = v
        .pointer("/dns/geo")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let ecs_geo = v
        .pointer("/edns/geo")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if ip.is_none() && geo.is_none() && ecs_geo.is_none() {
        return None;
    }
    let dns_leaked = geo.as_deref().map(is_dns_leaked).unwrap_or(false);
    let ecs_leaked = ecs_geo.map(is_dns_leaked).unwrap_or(false);
    let display_geo = match (geo, ecs_geo) {
        (Some(g), Some(eg)) if ecs_leaked => Some(format!("{} [ECS: {}]", g, eg)),
        (Some(g), _) => Some(g),
        (None, Some(eg)) => Some(format!("ECS: {}", eg)),
        (None, None) => None,
    };
    Some((
        DnsProbeInfo {
            ip,
            geo: display_geo,
            leaked: dns_leaked || ecs_leaked,
        },
        ecs_leaked,
    ))
}

async fn probe_edns(client: &Client, stagger_ms: u64) -> (DnsProbeInfo, bool) {
    if stagger_ms > 0 {
        tokio::time::sleep(std::time::Duration::from_millis(stagger_ms)).await;
    }
    let attempt_timeout = std::time::Duration::from_millis(2500);
    for attempt in 0..2 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        }
        let url = fresh_edns_url();
        if let Ok(Some(res)) = tokio::time::timeout(attempt_timeout, async {
            fetch_json(client, &url).await.and_then(|v| parse_edns_response(&v))
        })
        .await
        {
            return res;
        }
    }
    (DnsProbeInfo { ip: None, geo: None, leaked: false }, false)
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
    let body = resp.text().await.ok()?;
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
    let ip = resp.text().await.ok()?.trim().to_string();
    if ip.contains(':') && is_valid_ip_str(&ip) {
        Some(ip)
    } else {
        None
    }
}

async fn probe_ipv6_leak() -> (bool, Option<String>) {
    let client = match build_direct_v6_client(2) {
        Ok(c) => c,
        Err(_) => return (false, None),
    };
    let (cf_ip, ipify_ip) = tokio::join!(probe_ipv6_cf(&client), probe_ipv6_ipify(&client));
    if let Some(ip) = cf_ip.or(ipify_ip) {
        return (true, Some(ip));
    }
    (false, None)
}

/// 6-source Threat Intelligence & Environment Leak Audit:
/// Scamalytics + ProxyCheck + IPQuery + IPPure + IPinfo + IP-API + EDNS/ECS + IPv6 + 3-point exit.
pub async fn run_purity_audit(cfg: &ShieldConfig) -> PurityReport {
    let checked_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    let pc = match build_proxy_client(cfg, 8) {
        Ok(c) => c,
        Err(_) => return fallback_error_report(cfg, checked_at),
    };
    let dc = match build_direct_v4_client(8) {
        Ok(c) => c,
        Err(_) => return fallback_error_report(cfg, checked_at),
    };

    // Streaming parallel pipeline: launch TUN/IPPure/EDNS/IPv6 immediately, then kick off
    // Phase 2 intel as soon as `claude_trace` resolves (~250ms) with 15-min IP SWR cache.
    let (pc_bg, pc_edns, dc_bg1, dc_bg2) = (pc.clone(), pc.clone(), dc.clone(), dc.clone());
    let tun_fut = tokio::spawn(async move { probe_trace_channel(&dc_bg1, "https://1.1.1.1/cdn-cgi/trace", false).await });
    let mut ippure_fut = Some(tokio::spawn(async move { fetch_json_guarded(&pc_bg, "https://my.ippure.com/v1/info", Some("ippure")).await }));
    let edns_proxy_fut = tokio::spawn(async move { probe_edns(&pc_edns, 0).await });
    let edns_tun_fut = tokio::spawn(async move { probe_edns(&dc_bg2, 120).await });
    let ipv6_fut = tokio::spawn(probe_ipv6_leak());

    let claude_trace = probe_trace_channel(&pc, "https://claude.ai/cdn-cgi/trace", false).await;
    let mut ippure_val = if claude_trace.reachable {
        None
    } else if let Some(h) = ippure_fut.take() {
        h.await.ok().flatten()
    } else {
        None
    };
    let exit_ip = if claude_trace.reachable {
        claude_trace.ip.clone()
    } else if let Some(ip) = ippure_val.as_ref().and_then(|v| v.get("ip")).and_then(|x| x.as_str()).map(str::trim).filter(|ip| is_valid_ip_str(ip)) {
        ip.to_string()
    } else {
        "无法连通".to_string()
    };
    if exit_ip == "无法连通" {
        return fallback_error_report(cfg, checked_at);
    }

    let phase2 = if let Some(cached) = get_cached_phase2_intel(&exit_ip) {
        cached
    } else {
        let proxycheck_url = format!("https://proxycheck.io/v2/{}?vpn=1&asn=1&risk=1", exit_ip);
        let ipapi_url = format!("http://ip-api.com/json/{}?fields=status,country,countryCode,regionName,city,timezone,isp,org,as,asname,mobile,proxy,hosting,query", exit_ip);
        let ipinfo_url = format!("https://ipinfo.io/widget/demo/{}", exit_ip);
        let ipquery_url = format!("https://api.ipquery.io/{}", exit_ip);
        let (scamalytics, proxycheck, ipapi, ipinfo, ipquery) = tokio::join!(
            fetch_scamalytics(&pc, &exit_ip),
            fetch_json_guarded(&pc, &proxycheck_url, Some("proxycheck")),
            fetch_json_guarded(&pc, &ipapi_url, Some("ipapi")),
            fetch_json_guarded(&pc, &ipinfo_url, Some("ipinfo")),
            fetch_json_guarded(&pc, &ipquery_url, Some("ipquery"))
        );
        let fresh = CachedPhase2Intel { scamalytics, proxycheck, ipapi, ipinfo, ipquery, cached_at: std::time::Instant::now() };
        if fresh.scamalytics.is_some() || fresh.proxycheck.is_some() || fresh.ipapi.is_some() || fresh.ipquery.is_some() {
            put_cached_phase2_intel(&exit_ip, fresh.clone());
        }
        fresh
    };

    let (tun_res, edns_p_res, edns_t_res, ipv6_res) = tokio::join!(tun_fut, edns_proxy_fut, edns_tun_fut, ipv6_fut);
    if let Some(h) = ippure_fut.take() {
        ippure_val = h.await.ok().flatten();
    }
    let tun_trace = tun_res.unwrap_or_else(|_| crate::probe::ChannelProbe::unreachable());
    let (dns_proxy, ecs_proxy_leak) = edns_p_res.unwrap_or((DnsProbeInfo { ip: None, geo: None, leaked: false }, false));
    let (dns_tun, ecs_tun_leak) = edns_t_res.unwrap_or((DnsProbeInfo { ip: None, geo: None, leaked: false }, false));
    let (ipv6_leak, ipv6_exposed_ip) = ipv6_res.unwrap_or((false, None));
    let (scamalytics_info, proxycheck_val, raw_ipapi_val, ipinfo_val, ipquery_val) =
        (phase2.scamalytics, phase2.proxycheck, phase2.ipapi, phase2.ipinfo, phase2.ipquery);

    let ipapi_val = raw_ipapi_val
        .filter(|v| v.get("status").and_then(|s| s.as_str()) == Some("success"));
    let pc_entry = proxycheck_val.as_ref().and_then(|v| v.get(&exit_ip));
    let info_data = ipinfo_val.as_ref().and_then(|v| v.get("data"));

    let country_code = claude_trace
        .loc
        .clone()
        .or_else(|| ipapi_val.as_ref().and_then(|v| v.get("countryCode")).and_then(|x| x.as_str()).map(String::from))
        .or_else(|| ippure_val.as_ref().and_then(|v| v.get("countryCode")).and_then(|x| x.as_str()).map(String::from))
        .or_else(|| pc_entry.and_then(|v| v.get("isocode")).and_then(|x| x.as_str()).map(String::from))
        .or_else(|| ipquery_val.as_ref().and_then(|v| v.pointer("/location/country_code")).and_then(|x| x.as_str()).map(String::from))
        .or_else(|| info_data.and_then(|v| v.get("country")).and_then(|x| x.as_str()).map(String::from))
        .unwrap_or_else(|| "??".to_string())
        .to_uppercase();

    let country = ipapi_val
        .as_ref()
        .and_then(|v| v.get("country"))
        .and_then(|x| x.as_str())
        .or_else(|| ippure_val.as_ref().and_then(|v| v.get("country")).and_then(|x| x.as_str()))
        .or_else(|| pc_entry.and_then(|v| v.get("country")).and_then(|x| x.as_str()))
        .or_else(|| ipquery_val.as_ref().and_then(|v| v.pointer("/location/country")).and_then(|x| x.as_str()))
        .unwrap_or("Unknown")
        .to_string();

    let region = ipapi_val
        .as_ref()
        .and_then(|v| v.get("regionName"))
        .and_then(|x| x.as_str())
        .or_else(|| ippure_val.as_ref().and_then(|v| v.get("region")).and_then(|x| x.as_str()))
        .or_else(|| info_data.and_then(|v| v.get("region")).and_then(|x| x.as_str()))
        .or_else(|| ipquery_val.as_ref().and_then(|v| v.pointer("/location/state")).and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();

    let city = ipapi_val
        .as_ref()
        .and_then(|v| v.get("city"))
        .and_then(|x| x.as_str())
        .or_else(|| ippure_val.as_ref().and_then(|v| v.get("city")).and_then(|x| x.as_str()))
        .or_else(|| info_data.and_then(|v| v.get("city")).and_then(|x| x.as_str()))
        .or_else(|| ipquery_val.as_ref().and_then(|v| v.pointer("/location/city")).and_then(|x| x.as_str()))
        .unwrap_or("Unknown")
        .to_string();

    let isp = ipapi_val
        .as_ref()
        .and_then(|v| v.get("isp"))
        .and_then(|x| x.as_str())
        .or_else(|| ippure_val.as_ref().and_then(|v| v.get("asOrganization")).and_then(|x| x.as_str()))
        .or_else(|| pc_entry.and_then(|v| v.get("provider")).and_then(|x| x.as_str()))
        .or_else(|| info_data.and_then(|v| v.pointer("/asn/name")).and_then(|x| x.as_str()))
        .or_else(|| ipquery_val.as_ref().and_then(|v| v.pointer("/isp/isp")).and_then(|x| x.as_str()))
        .or_else(|| info_data.and_then(|v| v.get("org")).and_then(|x| x.as_str()))
        .unwrap_or("Unknown ISP")
        .to_string();

    let asn = pc_entry
        .and_then(|v| v.get("asn"))
        .and_then(|x| x.as_str())
        .map(String::from)
        .or_else(|| {
            info_data
                .and_then(|v| v.pointer("/asn/asn"))
                .and_then(|x| x.as_str())
                .map(String::from)
        })
        .or_else(|| {
            ipquery_val
                .as_ref()
                .and_then(|v| v.pointer("/isp/asn"))
                .and_then(|x| x.as_str())
                .map(String::from)
        })
        .or_else(|| {
            ippure_val
                .as_ref()
                .and_then(|v| v.get("asn"))
                .and_then(|x| x.as_u64())
                .map(|n| format!("AS{}", n))
        })
        .unwrap_or_else(|| "Unknown".to_string());

    let ip_timezone = ipapi_val
        .as_ref()
        .and_then(|v| v.get("timezone"))
        .and_then(|x| x.as_str())
        .or_else(|| ippure_val.as_ref().and_then(|v| v.get("timezone")).and_then(|x| x.as_str()))
        .or_else(|| pc_entry.and_then(|v| v.get("timezone")).and_then(|x| x.as_str()))
        .or_else(|| info_data.and_then(|v| v.get("timezone")).and_then(|x| x.as_str()))
        .or_else(|| ipquery_val.as_ref().and_then(|v| v.pointer("/location/timezone")).and_then(|x| x.as_str()))
        .map(String::from);

    let scamalytics_score = scamalytics_info.as_ref().and_then(|s| s.score);
    let is_blacklisted = scamalytics_info
        .as_ref()
        .map(|s| s.is_blacklisted_external)
        .unwrap_or(false);

    let ippure_fraud_score = ippure_val
        .as_ref()
        .and_then(|v| v.get("fraudScore"))
        .and_then(|x| x.as_u64());
    let ippure_res = ippure_val
        .as_ref()
        .and_then(|v| v.get("isResidential"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let is_broadcast = ippure_val
        .as_ref()
        .and_then(|v| v.get("isBroadcast"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);

    let proxycheck_risk = pc_entry.and_then(|v| v.get("risk")).and_then(|x| x.as_u64());
    let pc_proxy = pc_entry
        .and_then(|v| v.get("proxy"))
        .and_then(|x| x.as_str())
        .map(|s| s.eq_ignore_ascii_case("yes"))
        .unwrap_or(false);
    let pc_type = pc_entry
        .and_then(|v| v.get("type"))
        .and_then(|x| x.as_str())
        .unwrap_or("");

    let ipapi_hosting = ipapi_val
        .as_ref()
        .and_then(|v| v.get("hosting"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let ipapi_proxy = ipapi_val
        .as_ref()
        .and_then(|v| v.get("proxy"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let ipapi_mobile = ipapi_val
        .as_ref()
        .and_then(|v| v.get("mobile"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);

    let info_asn_type = info_data
        .and_then(|v| v.pointer("/asn/type"))
        .and_then(|x| x.as_str())
        .unwrap_or("");
    let info_company_type = info_data
        .and_then(|v| v.pointer("/company/type"))
        .and_then(|x| x.as_str())
        .unwrap_or("");
    let info_vpn = info_data
        .and_then(|v| v.pointer("/privacy/vpn"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let info_proxy = info_data
        .and_then(|v| v.pointer("/privacy/proxy"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let info_relay = info_data
        .and_then(|v| v.pointer("/privacy/relay"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let info_tor = info_data
        .and_then(|v| v.pointer("/privacy/tor"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let info_hosting = info_data
        .and_then(|v| v.pointer("/privacy/hosting"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let is_anycast = info_data
        .and_then(|v| v.get("is_anycast"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);

    let ipquery_risk = ipquery_val
        .as_ref()
        .and_then(|v| v.pointer("/risk/risk_score"))
        .and_then(|x| x.as_u64());
    let ipquery_vpn = ipquery_val
        .as_ref()
        .and_then(|v| v.pointer("/risk/is_vpn"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let ipquery_proxy = ipquery_val
        .as_ref()
        .and_then(|v| v.pointer("/risk/is_proxy"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let ipquery_tor = ipquery_val
        .as_ref()
        .and_then(|v| v.pointer("/risk/is_tor"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let ipquery_datacenter = ipquery_val
        .as_ref()
        .and_then(|v| v.pointer("/risk/is_datacenter"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let ipquery_mobile = ipquery_val
        .as_ref()
        .and_then(|v| v.pointer("/risk/is_mobile"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);

    let profile = classify_ip_profile(&IpClassificationInput {
        ippure_res,
        pc_proxy,
        pc_type,
        ipapi_hosting,
        ipapi_proxy,
        ipapi_mobile,
        info_asn_type,
        info_company_type,
        info_vpn,
        info_proxy,
        info_relay,
        info_tor,
        info_hosting,
        ipquery_vpn,
        ipquery_proxy,
        ipquery_tor,
        ipquery_datacenter,
        ipquery_mobile,
        scamalytics_vpn: scamalytics_info.as_ref().map(|s| s.is_vpn).unwrap_or(false),
        scamalytics_proxy: scamalytics_info.as_ref().map(|s| s.is_proxy).unwrap_or(false),
        scamalytics_tor: scamalytics_info.as_ref().map(|s| s.is_tor).unwrap_or(false),
        scamalytics_server: scamalytics_info.as_ref().map(|s| s.is_server).unwrap_or(false),
    });

    let combined_fraud_score = fuse_fraud_scores(
        scamalytics_score,
        proxycheck_risk,
        ipquery_risk,
        ippure_fraud_score,
        is_blacklisted,
        profile.is_proxy_or_vpn || profile.is_tor,
    );

    let region_supported = is_region_supported(&country_code);
    let dual_channel_match = tun_trace.reachable
        && tun_trace.ip == exit_ip
        && (!cfg.is_ip_configured() || exit_ip == cfg.expected_ip);
    let claude_edge_match = claude_trace.reachable
        && claude_trace.ip == exit_ip
        && (!cfg.is_ip_configured() || claude_trace.ip == cfg.expected_ip);
    let dns_ecs_leak = ecs_proxy_leak || ecs_tun_leak;
    let dns_leak = dns_proxy.leaked || dns_tun.leaked || dns_ecs_leak;
    let timezone_aligned = timezones_match(ip_timezone.as_deref(), &cfg.target_tz);

    let geo_pairs: Vec<(&str, String)> = [
        ("Cloudflare", claude_trace.loc.as_deref()),
        ("IP-API", ipapi_val.as_ref().and_then(|v| v.get("countryCode")).and_then(|x| x.as_str())),
        ("IPPure", ippure_val.as_ref().and_then(|v| v.get("countryCode")).and_then(|x| x.as_str())),
        ("ProxyCheck", pc_entry.and_then(|v| v.get("isocode")).and_then(|x| x.as_str())),
    ]
    .into_iter()
    .filter_map(|(n, c)| c.filter(|s| !s.is_empty()).map(|s| (n, s.to_uppercase())))
    .collect();
    let unique_geos: std::collections::BTreeSet<&str> = geo_pairs.iter().map(|(_, c)| c.as_str()).collect();
    let geo_mismatch_detail = (unique_geos.len() >= 2).then(|| {
        let summary = geo_pairs.iter().map(|(n, c)| format!("{}: {}", n, c)).collect::<Vec<_>>().join(" / ");
        format!("多源地区标注存在分歧（{}），可能为跨区广播段", summary)
    });

    let signals = PuritySignals {
        exit_ip: &exit_ip,
        expected_ip: &cfg.expected_ip,
        claude_edge_ip: &claude_trace.ip,
        tun_ip: &tun_trace.ip,
        country_code: &country_code,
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
        dual_channel_match,
        claude_edge_match,
        country_code,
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
        grade,
        verdict,
        factors,
    };

    cfg.write_cache_json("last_purity.json", &report);
    report
}

fn fallback_error_report(cfg: &ShieldConfig, checked_at: String) -> PurityReport {
    PurityReport {
        checked_at,
        exit_ip: "无法连通".to_string(),
        expected_ip: cfg.expected_ip.clone(),
        claude_edge_ip: "无法连通".to_string(),
        tun_ip: "无法连通".to_string(),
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
        factors: vec![RiskFactor {
            severity: "critical".to_string(),
            title: "无法连通本地代理".to_string(),
            detail: format!("请检查代理服务 127.0.0.1:{} 与 TUN 模式是否运行", cfg.proxy_port),
            penalty: -100,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_edns_url_generates_unique_32_char_hex_subdomains() {
        let u1 = fresh_edns_url();
        let u2 = fresh_edns_url();
        assert_ne!(u1, u2);
        for url in [&u1, &u2] {
            let rest = url
                .strip_prefix("http://")
                .and_then(|s| s.strip_suffix(".edns.ip-api.com/json"))
                .expect("expected edns.ip-api.com URL format");
            assert_eq!(rest.len(), 32, "edns.ip-api.com requires a 32-char nonce");
            assert!(
                rest.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
                "nonce must be lowercase hex"
            );
        }
    }

    #[test]
    fn parse_edns_response_validates_payload_and_detects_dns_and_ecs_leaks() {
        let empty = serde_json::json!({});
        assert!(parse_edns_response(&empty).is_none());

        let blank = serde_json::json!({ "dns": { "ip": "  ", "geo": "" } });
        assert!(parse_edns_response(&blank).is_none());

        let clean = serde_json::json!({
            "dns": { "ip": "104.22.194.86", "geo": "United States - Cloudflare, Inc." }
        });
        let (info, ecs_leaked) = parse_edns_response(&clean).expect("valid clean edns");
        assert_eq!(info.ip.as_deref(), Some("104.22.194.86"));
        assert!(!info.leaked);
        assert!(!ecs_leaked);

        let leaked = serde_json::json!({
            "dns": { "ip": "202.96.128.86", "geo": "China - China Telecom" }
        });
        let (leaked_info, _) = parse_edns_response(&leaked).expect("valid leaked edns");
        assert!(leaked_info.leaked);

        // ECS leak: overseas Cloudflare resolver forwarding a China Telecom client subnet
        let ecs_only = serde_json::json!({
            "dns": { "ip": "104.22.194.86", "geo": "United States - Cloudflare, Inc." },
            "edns": { "ip": "114.114.114.0", "geo": "China - China Telecom" }
        });
        let (ecs_info, ecs_flag) = parse_edns_response(&ecs_only).expect("valid ecs leak");
        assert!(ecs_flag);
        assert!(ecs_info.leaked);
        assert!(ecs_info.geo.as_deref().unwrap_or("").contains("ECS:"));
    }
}
