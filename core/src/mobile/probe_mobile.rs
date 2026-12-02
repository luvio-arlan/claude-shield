//! Mobile network purity audit & fast pre-open gate check.
//!
//! Reuses `core`'s threat-intelligence, IP classification, fraud-score fusion, EDNS/ECS probe,
//! region/timezone matching, and the ONE shared risk scale (`crate::risk_level::level_for` /
//! `unknown_level`). Never fakes green when offline or when device/IP timezone is unknown.

use crate::dns_leak::probe_edns;
use crate::mobile::gate::MobileProxyGate;
use crate::mobile::probe_mobile_score::{evaluate_mobile_score, MobileScoreSignals};
use crate::mobile::upstream::MobileUpstream;
use crate::probe::{
    build_direct_v4_client, build_direct_v6_client, is_valid_ip_str, parse_cf_trace,
    probe_trace_channel,
};
use crate::purity::{fetch_json, fetch_phase2_intel, DnsProbeInfo, RiskFactor};
use crate::purity_intel::{classify_ip_profile, fuse_fraud_scores, IpClassificationInput};
use crate::purity_score::{is_region_supported, timezones_match};
use crate::risk_level::unknown_level;
use chrono::Local;
use reqwest::{Client, Proxy};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant};

pub const MOBILE_NETWORK_ONLY_NOTICE: &str =
    "仅检测网络层（出口 IP、归属地、DNS/IPv6 泄露与时区对齐），不涉及支付卡、手机号或账号行为。";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileAuditReport {
    pub checked_at: String,
    pub exit_ip: String,
    pub expected_ip: Option<String>,
    pub ip_matched: bool,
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
    pub region_supported: bool,
    pub ip_timezone: Option<String>,
    pub device_timezone: Option<String>,
    pub timezone_aligned: bool,
    pub scamalytics_score: Option<u64>,
    pub ippure_fraud_score: Option<u64>,
    pub proxycheck_risk: Option<u64>,
    pub ipquery_risk: Option<u64>,
    pub combined_fraud_score: Option<u64>,
    pub dns_ip: Option<String>,
    pub dns_geo: Option<String>,
    pub dns_leak: bool,
    pub dns_ecs_leak: bool,
    pub dns_verified: bool,
    pub ipv6_leak: bool,
    pub ipv6_exposed_ip: Option<String>,
    /// Honest IPv6 probe outcome: `"exposed"` | `"unreachable"` | `"inconclusive"`.
    #[serde(default = "default_ipv6_status")]
    pub ipv6_status: String,
    pub api_latency_ms: Option<u64>,
    pub purity_score: u8,
    pub grade: String,
    pub verdict: String,
    pub risk_headline: String,
    pub factors: Vec<RiskFactor>,
    pub network_only_notice: String,
}

fn default_ipv6_status() -> String {
    "inconclusive".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileQuickGateCheck {
    pub ok: bool,
    /// `true` when the probe actually reached Claude's edge (distinguishes offline from blocked region).
    #[serde(default)]
    pub reachable: bool,
    pub exit_ip: String,
    pub expected_ip: Option<String>,
    pub country_code: Option<String>,
    pub region_supported: bool,
    pub ip_matched: bool,
    pub latency_ms: Option<u64>,
    pub reason: Option<String>,
    pub checked_at: String,
}

fn build_http_proxy_client(
    proxy_url: &str,
    auth: Option<(&str, &str)>,
    timeout_secs: u64,
) -> Result<Client, reqwest::Error> {
    let mut proxy = Proxy::all(proxy_url)?;
    if let Some((u, p)) = auth {
        proxy = proxy.basic_auth(u, p);
    }
    Client::builder()
        .proxy(proxy)
        .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
        .user_agent("curl/8.7.1")
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(timeout_secs.min(5)))
        .tcp_nodelay(true)
        .build()
}

struct EphemeralClientGuard {
    client: Client,
    temp_gate: Option<(std::sync::Arc<MobileProxyGate>, tokio::task::JoinHandle<()>)>,
}

impl Drop for EphemeralClientGuard {
    fn drop(&mut self) {
        if let Some((gate, handle)) = self.temp_gate.take() {
            gate.stop();
            handle.abort();
        }
    }
}

async fn build_mobile_client(
    upstream: &MobileUpstream,
    timeout_secs: u64,
) -> Result<EphemeralClientGuard, String> {
    upstream.validate(0)?;
    match upstream {
        MobileUpstream::SystemTunDirect => {
            let client = build_direct_v4_client(timeout_secs)
                .map_err(|e| format!("创建直连客户端失败: {}", e))?;
            Ok(EphemeralClientGuard { client, temp_gate: None })
        }
        MobileUpstream::RemoteHttpConnect { host, port, username, password, .. } => {
            let authority = crate::gate_policy::format_connect_authority(host.trim(), *port);
            let url = format!("http://{}", authority);
            let auth = if username.is_some() || password.is_some() {
                Some((username.as_deref().unwrap_or(""), password.as_deref().unwrap_or("")))
            } else {
                None
            };
            let client = build_http_proxy_client(&url, auth, timeout_secs)
                .map_err(|e| format!("创建 HTTP 代理客户端失败: {}", e))?;
            Ok(EphemeralClientGuard { client, temp_gate: None })
        }
        MobileUpstream::RemoteSocks5 { .. } => {
            let (gate, handle) = MobileProxyGate::start("probe".into(), upstream.clone()).await?;
            gate.set_telemetry_block(false);
            let g = gate.current_generation();
            gate.open_if_generation("probe", g, None)?;
            let url = format!("http://127.0.0.1:{}", gate.port());
            let client = build_http_proxy_client(&url, None, timeout_secs)
                .map_err(|e| format!("创建 SOCKS5 探测客户端失败: {}", e))?;
            Ok(EphemeralClientGuard { client, temp_gate: Some((gate, handle)) })
        }
    }
}

enum Ipv6EndpointOutcome {
    Exposed(String),
    Unreachable,
    Inconclusive,
}

fn is_io_unreachable(err: &dyn std::error::Error) -> bool {
    let msg = err.to_string().to_ascii_lowercase();
    if msg.contains("network is unreachable")
        || msg.contains("no route to host")
        || msg.contains("address not available")
        || msg.contains("host is unreachable")
    {
        return true;
    }
    if let Some(src) = err.source() {
        let mut next: Option<&dyn std::error::Error> = Some(src);
        while let Some(e) = next {
            if let Some(ioe) = e.downcast_ref::<std::io::Error>() {
                if matches!(ioe.kind(), std::io::ErrorKind::AddrNotAvailable) {
                    return true;
                }
                #[cfg(unix)]
                if let Some(code) = ioe.raw_os_error() {
                    // Strictly route-unreachable errnos (ENETUNREACH/EHOSTUNREACH/EADDRNOTAVAIL/ENETDOWN);
                    // endpoint ECONNREFUSED stays inconclusive so desktop never maps refusal to a pass.
                    if matches!(code, 49 | 50 | 51 | 65 | 99 | 100 | 101 | 113) {
                        return true;
                    }
                }
            }
            let em = e.to_string().to_ascii_lowercase();
            if em.contains("network is unreachable")
                || em.contains("no route to host")
                || em.contains("host is unreachable")
            {
                return true;
            }
            next = e.source();
        }
    }
    false
}

async fn probe_ipv6_endpoint(
    client: &Client,
    url: &str,
    is_cf_trace: bool,
) -> Ipv6EndpointOutcome {
    match client.get(url).send().await {
        Ok(resp) => {
            if !resp.status().is_success() {
                return Ipv6EndpointOutcome::Inconclusive;
            }
            match resp.text().await {
                Ok(body) => {
                    let ip = if is_cf_trace {
                        parse_cf_trace(&body).ip
                    } else {
                        body.trim().to_string()
                    };
                    if ip.contains(':') && is_valid_ip_str(&ip) {
                        Ipv6EndpointOutcome::Exposed(ip)
                    } else {
                        Ipv6EndpointOutcome::Inconclusive
                    }
                }
                Err(_) => Ipv6EndpointOutcome::Inconclusive,
            }
        }
        Err(e) => {
            if e.is_timeout() {
                Ipv6EndpointOutcome::Inconclusive
            } else if e.is_connect() && is_io_unreachable(&e) {
                Ipv6EndpointOutcome::Unreachable
            } else {
                Ipv6EndpointOutcome::Inconclusive
            }
        }
    }
}

async fn probe_ipv6_leak_mobile() -> (bool, Option<String>, String) {
    let Ok(client) = build_direct_v6_client(2) else {
        return (false, None, "inconclusive".to_string());
    };
    let cf = probe_ipv6_endpoint(
        &client,
        "https://[2606:4700:4700::1111]/cdn-cgi/trace",
        true,
    );
    let ipify = probe_ipv6_endpoint(&client, "https://api6.ipify.org", false);
    let (a, b) = tokio::join!(cf, ipify);
    match (a, b) {
        (Ipv6EndpointOutcome::Exposed(ip), _) | (_, Ipv6EndpointOutcome::Exposed(ip)) => {
            (true, Some(ip), "exposed".to_string())
        }
        (Ipv6EndpointOutcome::Unreachable, Ipv6EndpointOutcome::Unreachable) => {
            (false, None, "unreachable".to_string())
        }
        _ => (false, None, "inconclusive".to_string()),
    }
}

async fn probe_api_latency_ms(client: &Client) -> Option<u64> {
    let t0 = Instant::now();
    let resp = tokio::time::timeout(
        Duration::from_secs(4),
        client.head("https://api.anthropic.com/").send(),
    )
    .await
    .ok()?
    .ok()?;
    let _ = resp.bytes().await;
    Some(t0.elapsed().as_millis().max(1) as u64)
}

pub fn offline_unknown_audit_report(
    expected_ip: Option<String>,
    device_tz: Option<String>,
    checked_at: String,
    detail: &str,
) -> MobileAuditReport {
    let unk = unknown_level();
    MobileAuditReport {
        checked_at,
        exit_ip: "无法连通".to_string(),
        expected_ip,
        ip_matched: false,
        country_code: "??".to_string(),
        country: "Unknown".to_string(),
        region: String::new(),
        city: "Unknown".to_string(),
        isp: "无法连通网络".to_string(),
        asn: "-".to_string(),
        ip_type: "离线".to_string(),
        is_residential: false,
        is_hosting: false,
        is_proxy_or_vpn: false,
        is_tor: false,
        region_supported: false,
        ip_timezone: None,
        device_timezone: device_tz,
        timezone_aligned: false,
        scamalytics_score: None,
        ippure_fraud_score: None,
        proxycheck_risk: None,
        ipquery_risk: None,
        combined_fraud_score: None,
        dns_ip: None,
        dns_geo: None,
        dns_leak: false,
        dns_ecs_leak: false,
        dns_verified: false,
        ipv6_leak: false,
        ipv6_exposed_ip: None,
        ipv6_status: "inconclusive".to_string(),
        api_latency_ms: None,
        purity_score: 0,
        grade: unk.grade,
        verdict: unk.short,
        risk_headline: unk.headline,
        factors: vec![RiskFactor {
            severity: "critical".to_string(),
            title: "无法获取当前出口 IP".to_string(),
            detail: detail.to_string(),
            penalty: -100,
        }],
        network_only_notice: MOBILE_NETWORK_ONLY_NOTICE.to_string(),
    }
}

/// Run full mobile network purity audit over the active OS VPN TUN or configured space upstream.
pub async fn run_mobile_audit(
    expected_ip: Option<&str>,
    device_tz: Option<&str>,
    upstream: &MobileUpstream,
) -> MobileAuditReport {
    let checked_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let expected_opt = expected_ip.map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    let device_tz_opt = device_tz.map(str::trim).filter(|s| !s.is_empty()).map(String::from);

    let guard = match build_mobile_client(upstream, 8).await {
        Ok(g) => g,
        Err(e) => return offline_unknown_audit_report(expected_opt, device_tz_opt, checked_at, &e),
    };
    let client = guard.client.clone();

    let (c_edns, c_ippure, c_api) = (client.clone(), client.clone(), client.clone());
    let edns_fut = tokio::spawn(async move { probe_edns(&c_edns, 0).await });
    let ippure_fut = tokio::spawn(async move { fetch_json(&c_ippure, "https://my.ippure.com/v1/info").await });
    let api_lat_fut = tokio::spawn(async move { probe_api_latency_ms(&c_api).await });
    let ipv6_fut = tokio::spawn(probe_ipv6_leak_mobile());

    let trace = probe_trace_channel(&client, "https://claude.ai/cdn-cgi/trace", false).await;
    let ippure_val = ippure_fut.await.ok().flatten();
    let exit_ip = if trace.reachable && is_valid_ip_str(&trace.ip) {
        trace.ip.clone()
    } else if let Some(ip) = ippure_val
        .as_ref()
        .and_then(|v| v.get("ip"))
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|ip| is_valid_ip_str(ip))
    {
        ip.to_string()
    } else {
        edns_fut.abort();
        api_lat_fut.abort();
        ipv6_fut.abort();
        return offline_unknown_audit_report(
            expected_opt,
            device_tz_opt,
            checked_at,
            "无法通过当前网络或代理通道连通 Claude 边缘节点，请确认 VPN/代理已开启后重试。",
        );
    };

    let phase2 = fetch_phase2_intel(&client, &exit_ip).await;
    let (edns_res, api_res, ipv6_res) = tokio::join!(edns_fut, api_lat_fut, ipv6_fut);
    let (dns_info, dns_ecs_leak) =
        edns_res.unwrap_or((DnsProbeInfo { ip: None, geo: None, leaked: false }, false));
    let api_latency_ms = api_res.ok().flatten();
    let (ipv6_leak, ipv6_exposed_ip, ipv6_status) =
        ipv6_res.unwrap_or((false, None, "inconclusive".to_string()));

    let ipapi_val = phase2
        .ipapi
        .filter(|v| v.get("status").and_then(|s| s.as_str()) == Some("success"));
    let pc_entry = phase2.proxycheck.as_ref().and_then(|v| v.get(&exit_ip));
    let info_data = phase2.ipinfo.as_ref().and_then(|v| v.get("data"));
    let ipquery_val = phase2.ipquery;

    let country_code = trace
        .loc
        .clone()
        .or_else(|| ipapi_val.as_ref().and_then(|v| v.get("countryCode")).and_then(|x| x.as_str()).map(String::from))
        .or_else(|| ippure_val.as_ref().and_then(|v| v.get("countryCode")).and_then(|x| x.as_str()).map(String::from))
        .or_else(|| pc_entry.and_then(|v| v.get("isocode")).and_then(|x| x.as_str()).map(String::from))
        .or_else(|| ipquery_val.as_ref().and_then(|v| v.pointer("/location/country_code")).and_then(|x| x.as_str()).map(String::from))
        .unwrap_or_else(|| "??".to_string())
        .to_uppercase();
    let country = ipapi_val
        .as_ref()
        .and_then(|v| v.get("country"))
        .and_then(|x| x.as_str())
        .or_else(|| ippure_val.as_ref().and_then(|v| v.get("country")).and_then(|x| x.as_str()))
        .or_else(|| pc_entry.and_then(|v| v.get("country")).and_then(|x| x.as_str()))
        .unwrap_or("Unknown")
        .to_string();
    let region = ipapi_val
        .as_ref()
        .and_then(|v| v.get("regionName"))
        .and_then(|x| x.as_str())
        .or_else(|| ippure_val.as_ref().and_then(|v| v.get("region")).and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    let city = ipapi_val
        .as_ref()
        .and_then(|v| v.get("city"))
        .and_then(|x| x.as_str())
        .or_else(|| ippure_val.as_ref().and_then(|v| v.get("city")).and_then(|x| x.as_str()))
        .unwrap_or("Unknown")
        .to_string();
    let isp = ipapi_val
        .as_ref()
        .and_then(|v| v.get("isp"))
        .and_then(|x| x.as_str())
        .or_else(|| ippure_val.as_ref().and_then(|v| v.get("asOrganization")).and_then(|x| x.as_str()))
        .or_else(|| pc_entry.and_then(|v| v.get("provider")).and_then(|x| x.as_str()))
        .unwrap_or("Unknown ISP")
        .to_string();
    let asn = pc_entry
        .and_then(|v| v.get("asn"))
        .and_then(|x| x.as_str())
        .map(String::from)
        .or_else(|| info_data.and_then(|v| v.pointer("/asn/asn")).and_then(|x| x.as_str()).map(String::from))
        .or_else(|| ippure_val.as_ref().and_then(|v| v.get("asn")).and_then(|x| x.as_u64()).map(|n| format!("AS{}", n)))
        .unwrap_or_else(|| "Unknown".to_string());
    let ip_timezone = ipapi_val
        .as_ref()
        .and_then(|v| v.get("timezone"))
        .and_then(|x| x.as_str())
        .or_else(|| ippure_val.as_ref().and_then(|v| v.get("timezone")).and_then(|x| x.as_str()))
        .or_else(|| pc_entry.and_then(|v| v.get("timezone")).and_then(|x| x.as_str()))
        .map(String::from);

    let scamalytics_score = phase2.scamalytics.as_ref().and_then(|s| s.score);
    let is_blacklisted = phase2.scamalytics.as_ref().map(|s| s.is_blacklisted_external).unwrap_or(false);
    let ippure_fraud_score = ippure_val.as_ref().and_then(|v| v.get("fraudScore")).and_then(|x| x.as_u64());
    let proxycheck_risk = pc_entry.and_then(|v| v.get("risk")).and_then(|x| x.as_u64());
    let ipquery_risk = ipquery_val.as_ref().and_then(|v| v.pointer("/risk/risk_score")).and_then(|x| x.as_u64());

    let profile = classify_ip_profile(&IpClassificationInput {
        ippure_res: ippure_val.as_ref().and_then(|v| v.get("isResidential")).and_then(|x| x.as_bool()).unwrap_or(false),
        pc_proxy: pc_entry.and_then(|v| v.get("proxy")).and_then(|x| x.as_str()).map(|s| s.eq_ignore_ascii_case("yes")).unwrap_or(false),
        pc_type: pc_entry.and_then(|v| v.get("type")).and_then(|x| x.as_str()).unwrap_or(""),
        ipapi_hosting: ipapi_val.as_ref().and_then(|v| v.get("hosting")).and_then(|x| x.as_bool()).unwrap_or(false),
        ipapi_proxy: ipapi_val.as_ref().and_then(|v| v.get("proxy")).and_then(|x| x.as_bool()).unwrap_or(false),
        ipapi_mobile: ipapi_val.as_ref().and_then(|v| v.get("mobile")).and_then(|x| x.as_bool()).unwrap_or(false),
        info_asn_type: info_data.and_then(|v| v.pointer("/asn/type")).and_then(|x| x.as_str()).unwrap_or(""),
        info_company_type: info_data.and_then(|v| v.pointer("/company/type")).and_then(|x| x.as_str()).unwrap_or(""),
        info_vpn: info_data.and_then(|v| v.pointer("/privacy/vpn")).and_then(|x| x.as_bool()).unwrap_or(false),
        info_proxy: info_data.and_then(|v| v.pointer("/privacy/proxy")).and_then(|x| x.as_bool()).unwrap_or(false),
        info_relay: info_data.and_then(|v| v.pointer("/privacy/relay")).and_then(|x| x.as_bool()).unwrap_or(false),
        info_tor: info_data.and_then(|v| v.pointer("/privacy/tor")).and_then(|x| x.as_bool()).unwrap_or(false),
        info_hosting: info_data.and_then(|v| v.pointer("/privacy/hosting")).and_then(|x| x.as_bool()).unwrap_or(false),
        ipquery_vpn: ipquery_val.as_ref().and_then(|v| v.pointer("/risk/is_vpn")).and_then(|x| x.as_bool()).unwrap_or(false),
        ipquery_proxy: ipquery_val.as_ref().and_then(|v| v.pointer("/risk/is_proxy")).and_then(|x| x.as_bool()).unwrap_or(false),
        ipquery_tor: ipquery_val.as_ref().and_then(|v| v.pointer("/risk/is_tor")).and_then(|x| x.as_bool()).unwrap_or(false),
        ipquery_datacenter: ipquery_val.as_ref().and_then(|v| v.pointer("/risk/is_datacenter")).and_then(|x| x.as_bool()).unwrap_or(false),
        ipquery_mobile: ipquery_val.as_ref().and_then(|v| v.pointer("/risk/is_mobile")).and_then(|x| x.as_bool()).unwrap_or(false),
        scamalytics_vpn: phase2.scamalytics.as_ref().map(|s| s.is_vpn).unwrap_or(false),
        scamalytics_proxy: phase2.scamalytics.as_ref().map(|s| s.is_proxy).unwrap_or(false),
        scamalytics_tor: phase2.scamalytics.as_ref().map(|s| s.is_tor).unwrap_or(false),
        scamalytics_server: phase2.scamalytics.as_ref().map(|s| s.is_server).unwrap_or(false),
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
    let ip_matched = expected_opt.as_deref().map(|e| e == exit_ip).unwrap_or(true);
    let timezone_aligned = device_tz_opt
        .as_deref()
        .map(|dev| timezones_match(ip_timezone.as_deref(), dev))
        .unwrap_or(false);
    let dns_verified = dns_info.geo.as_deref().map(|g| !g.trim().is_empty()).unwrap_or(false);
    let dns_leak = dns_info.leaked || dns_ecs_leak;

    let signals = MobileScoreSignals {
        exit_ip: &exit_ip,
        expected_ip: expected_opt.as_deref(),
        ip_matched,
        country_code: &country_code,
        country: &country,
        city: &city,
        isp: &isp,
        asn: &asn,
        ip_type: &profile.ip_type,
        is_hosting: profile.is_hosting,
        is_proxy_or_vpn: profile.is_proxy_or_vpn,
        is_tor: profile.is_tor,
        is_blacklisted,
        region_supported,
        ip_timezone: ip_timezone.as_deref(),
        device_timezone: device_tz_opt.as_deref(),
        timezone_aligned,
        scamalytics_score,
        ippure_fraud_score,
        proxycheck_risk,
        ipquery_risk,
        combined_fraud_score,
        dns_info: &dns_info,
        dns_ecs_leak,
        dns_verified,
        ipv6_leak,
        ipv6_exposed_ip: ipv6_exposed_ip.as_deref(),
        ipv6_status: &ipv6_status,
    };
    let (purity_score, grade, verdict, risk_headline, factors) = evaluate_mobile_score(&signals);

    MobileAuditReport {
        checked_at,
        exit_ip,
        expected_ip: expected_opt,
        ip_matched,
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
        region_supported,
        ip_timezone,
        device_timezone: device_tz_opt,
        timezone_aligned,
        scamalytics_score,
        ippure_fraud_score,
        proxycheck_risk,
        ipquery_risk,
        combined_fraud_score,
        dns_ip: dns_info.ip,
        dns_geo: dns_info.geo,
        dns_leak,
        dns_ecs_leak,
        dns_verified,
        ipv6_leak,
        ipv6_exposed_ip,
        ipv6_status,
        api_latency_ms,
        purity_score,
        grade,
        verdict,
        risk_headline,
        factors,
        network_only_notice: MOBILE_NETWORK_ONLY_NOTICE.to_string(),
    }
}

/// Fast exit IP + region + space anchor check used before opening Mobile Aegis or by
/// iOS App Intents (Shortcuts pre-launch gate).
pub async fn mobile_quick_gate_check(
    expected_ip: Option<&str>,
    upstream: &MobileUpstream,
) -> MobileQuickGateCheck {
    let checked_at = Local::now().format("%H:%M:%S").to_string();
    let expected_opt = expected_ip.map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    let guard = match build_mobile_client(upstream, 5).await {
        Ok(g) => g,
        Err(e) => {
            return MobileQuickGateCheck {
                ok: false,
                reachable: false,
                exit_ip: "无法连通".into(),
                expected_ip: expected_opt,
                country_code: None,
                region_supported: false,
                ip_matched: false,
                latency_ms: None,
                reason: Some(e),
                checked_at,
            }
        }
    };
    let trace = probe_trace_channel(&guard.client, "https://claude.ai/cdn-cgi/trace", true).await;
    if !trace.reachable || !is_valid_ip_str(&trace.ip) {
        return MobileQuickGateCheck {
            ok: false,
            reachable: false,
            exit_ip: "无法连通".into(),
            expected_ip: expected_opt,
            country_code: None,
            region_supported: false,
            ip_matched: false,
            latency_ms: None,
            reason: Some("无法连通 Claude 边缘节点，已按安全优先阻止放行".into()),
            checked_at,
        };
    }
    let cc = trace.loc.clone();
    let region_supported = cc.as_deref().map(is_region_supported).unwrap_or(false);
    let ip_matched = expected_opt.as_deref().map(|e| e == trace.ip).unwrap_or(true);
    let reason = if !region_supported {
        Some(format!(
            "当前出口地区 {} 不在 Claude 合规范围内，已拒绝放行",
            cc.as_deref().unwrap_or("未知")
        ))
    } else if !ip_matched {
        Some(format!(
            "当前出口 {} 与空间锚点 {} 不一致，已拒绝放行",
            trace.ip,
            expected_opt.as_deref().unwrap_or("")
        ))
    } else {
        None
    };
    MobileQuickGateCheck {
        ok: reason.is_none(),
        reachable: true,
        exit_ip: trace.ip,
        expected_ip: expected_opt,
        country_code: cc,
        region_supported,
        ip_matched,
        latency_ms: trace.latency_ms,
        reason,
        checked_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_report_uses_honest_unknown_level_and_never_fakes_green() {
        let r = offline_unknown_audit_report(
            Some("45.77.12.34".into()),
            Some("Asia/Shanghai".into()),
            "2026-12-02 10:00:00".into(),
            "offline",
        );
        assert_eq!(r.grade, "?");
        assert_eq!(r.purity_score, 0);
        assert!(!r.region_supported);
        assert!(!r.timezone_aligned);
        assert!(!r.dns_verified);
        assert!(r.network_only_notice.contains("仅检测网络层"));
    }

    #[test]
    fn mobile_score_honestly_flags_timezone_mismatch_and_unknown_tz() {
        let dns = DnsProbeInfo {
            ip: Some("1.1.1.1".into()),
            geo: Some("United States - Cloudflare".into()),
            leaked: false,
        };
        let mismatched = MobileScoreSignals {
            exit_ip: "45.77.12.34",
            expected_ip: Some("45.77.12.34"),
            ip_matched: true,
            country_code: "US",
            country: "United States",
            city: "Los Angeles",
            isp: "NTT",
            asn: "AS2914",
            ip_type: "原生静态 ISP",
            is_hosting: false,
            is_proxy_or_vpn: false,
            is_tor: false,
            is_blacklisted: false,
            region_supported: true,
            ip_timezone: Some("America/Los_Angeles"),
            device_timezone: Some("Asia/Shanghai"),
            timezone_aligned: false,
            scamalytics_score: Some(5),
            ippure_fraud_score: Some(10),
            proxycheck_risk: Some(0),
            ipquery_risk: Some(0),
            combined_fraud_score: Some(5),
            dns_info: &dns,
            dns_ecs_leak: false,
            dns_verified: true,
            ipv6_leak: false,
            ipv6_exposed_ip: None,
            ipv6_status: "unreachable",
        };
        let (sc, gr, _, headline, factors) = evaluate_mobile_score(&mismatched);
        assert_eq!(sc, 90);
        assert_eq!(gr, "S");
        assert!(factors.iter().any(|f| f.title.contains("系统时区与出口不一致") && f.penalty == -10));
        assert!(factors.iter().any(|f| f.title == "未检测到 IPv6 公网连通" && f.severity == "good"));
        assert!(!headline.contains("不会封号"));

        // #021: inconclusive IPv6 probe MUST NEVER emit a "good" factor claiming blocked
        let inconclusive = MobileScoreSignals {
            ipv6_status: "inconclusive",
            ..mismatched
        };
        let (sc_inc, _, _, _, factors_inc) = evaluate_mobile_score(&inconclusive);
        assert_eq!(sc_inc, 88);
        assert!(factors_inc.iter().any(|f| f.title.contains("IPv6") && f.severity == "warn"));
        assert!(!factors_inc.iter().any(|f| f.title.contains("IPv6") && f.severity == "good"));
    }
}
