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
    build_direct_v4_client, is_valid_ip_str, parse_cf_trace,
    probe_trace_channel,
};
use crate::purity::{fetch_json, fetch_phase2_intel, DnsProbeInfo, RiskFactor};
use crate::purity_fields::{filter_ippure_for_exit, IntelView, IpGeo};
use crate::purity_intel::{classify_ip_profile, fuse_fraud_scores};
use crate::purity_score::{is_region_supported, timezones_match};
use crate::risk_level::unknown_level;
use chrono::Local;
use reqwest::{Client, Proxy};
use serde::{Deserialize, Serialize};
use std::io::{Error as IoError, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, UdpSocket};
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
    ActivelyRejected,
    NoIpv6Dns,
    Inconclusive,
}

fn is_io_unreachable(error: &IoError) -> bool {
    // EPROTONOSUPPORT and EAFNOSUPPORT do not have portable ErrorKind variants.
    #[cfg(target_vendor = "apple")]
    if matches!(error.raw_os_error(), Some(43 | 47)) {
        return true;
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if matches!(error.raw_os_error(), Some(93 | 97)) {
        return true;
    }
    matches!(error.kind(), ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable
        | ErrorKind::AddrNotAvailable | ErrorKind::NetworkDown | ErrorKind::PermissionDenied)
}

fn has_kernel_ipv6_route() -> bool {
    // UDP connect selects a route without sending a packet. Unknown errors require live probes.
    !UdpSocket::bind("[::]:0")
        .and_then(|socket| socket.connect("[2606:4700:4700::1111]:443"))
        .is_err_and(|err| is_io_unreachable(&err))
}

fn build_mobile_v6_client() -> Result<Client, reqwest::Error> {
    Client::builder()
        .no_proxy()
        .local_address(IpAddr::V6(Ipv6Addr::UNSPECIFIED))
        .timeout(Duration::from_millis(4500))
        .connect_timeout(Duration::from_secs(3))
        .redirect(reqwest::redirect::Policy::none())
        .tcp_nodelay(true)
        .build()
}

fn classify_connect_error(mut cause: &(dyn std::error::Error + 'static)) -> Ipv6EndpointOutcome {
    let mut dns_failure = false;
    loop {
        if let Some(io) = cause.downcast_ref::<IoError>() {
            if io.kind() == ErrorKind::TimedOut {
                return Ipv6EndpointOutcome::Inconclusive;
            }
            if is_io_unreachable(io) {
                return Ipv6EndpointOutcome::Unreachable;
            }
            if matches!(io.kind(), ErrorKind::ConnectionRefused | ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted) {
                return Ipv6EndpointOutcome::ActivelyRejected;
            }
        }
        let message = cause.to_string().to_ascii_lowercase();
        // Hyper reports an empty IPv6 address list this way when DNS returned only A records.
        if cause.downcast_ref::<IoError>().is_some_and(|io| io.kind() == ErrorKind::NotConnected)
            && message == "network unreachable"
        {
            return Ipv6EndpointOutcome::NoIpv6Dns;
        }
        dns_failure |= ["no address associated", "nodename nor servname", "name or service not known",
            "failed to lookup address", "dns error"].iter().any(|text| message.contains(text));
        let Some(next) = cause.source() else {
            return if dns_failure { Ipv6EndpointOutcome::NoIpv6Dns } else { Ipv6EndpointOutcome::Inconclusive };
        };
        cause = next;
    }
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
            } else if e.is_connect() {
                classify_connect_error(&e)
            } else {
                Ipv6EndpointOutcome::Inconclusive
            }
        }
    }
}

async fn probe_ipv6_leak_mobile() -> (bool, Option<String>, &'static str) {
    if !has_kernel_ipv6_route() {
        return (false, None, "unreachable");
    }
    let Ok(client) = build_mobile_v6_client() else {
        return (false, None, "inconclusive");
    };
    let cf = probe_ipv6_endpoint(
        &client,
        "https://[2606:4700:4700::1111]/cdn-cgi/trace",
        true,
    );
    let ipify = probe_ipv6_endpoint(&client, "https://api6.ipify.org", false);
    let secondary = probe_ipv6_endpoint(&client, "https://[2606:4700:4700::1001]/cdn-cgi/trace", true);
    let (a, b, host) = tokio::join!(cf, secondary, ipify);
    combine_ipv6_outcomes(a, b, host)
}

fn combine_ipv6_outcomes(
    a: Ipv6EndpointOutcome,
    b: Ipv6EndpointOutcome,
    host: Ipv6EndpointOutcome,
) -> (bool, Option<String>, &'static str) {
    use Ipv6EndpointOutcome::*;
    match (a, b, host) {
        (Exposed(ip), _, _) | (_, Exposed(ip), _) | (_, _, Exposed(ip)) => (true, Some(ip), "exposed"),
        (Unreachable, Unreachable, _) | (
            Unreachable | ActivelyRejected,
            Unreachable | ActivelyRejected,
            Unreachable | ActivelyRejected | NoIpv6Dns,
        ) => (false, None, "unreachable"),
        _ => (false, None, "inconclusive"),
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
    let exit_ip = if trace.reachable && is_valid_ip_str(&trace.ip) {
        trace.ip.clone()
    } else {
        ippure_fut.abort();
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
    let (ippure_res, edns_res, api_res, ipv6_res) =
        tokio::join!(ippure_fut, edns_fut, api_lat_fut, ipv6_fut);
    let ippure_val = filter_ippure_for_exit(ippure_res.ok().flatten(), &exit_ip);
    let (dns_info, dns_ecs_leak) =
        edns_res.unwrap_or((DnsProbeInfo { ip: None, geo: None, leaked: false }, false));
    let api_latency_ms = api_res.ok().flatten();
    let (ipv6_leak, ipv6_exposed_ip, ipv6_status) =
        ipv6_res.unwrap_or((false, None, "inconclusive"));

    let ipapi_val = phase2.ipapi.filter(|v| v.get("status").and_then(|s| s.as_str()) == Some("success"));
    let resolved = IntelView {
        trace_loc: trace.loc.as_deref(),
        claude_colo: trace.colo.as_deref(),
        ipapi: ipapi_val.as_ref(),
        ippure: ippure_val.as_ref(),
        pc: phase2.proxycheck.as_ref().and_then(|v| v.get(&exit_ip)),
        info: phase2.ipinfo.as_ref(),
        ipwho: phase2.ipwho.as_ref(),
        ipapi_is: phase2.ipapi_is.as_ref(),
        ipquery: phase2.ipquery.as_ref(),
        scam: phase2.scamalytics.as_ref(),
    }
    .resolve();
    let IpGeo { country_code, country, region, city, isp, asn, ip_timezone } = resolved.geo();
    let (scamalytics_score, is_blacklisted) = (resolved.scamalytics_score(), resolved.is_blacklisted());
    let (ippure_fraud_score, proxycheck_risk, ipquery_risk) =
        (resolved.ippure_fraud_score(), resolved.proxycheck_risk(), resolved.ipquery_risk());
    let profile = classify_ip_profile(&resolved.classification());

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
        ipv6_status,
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
        ipv6_status: ipv6_status.into(),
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
    fn ipv6_socket_errors_distinguish_policy_from_transient_failures() {
        use Ipv6EndpointOutcome::*;
        assert!(matches!(classify_connect_error(&IoError::from(ErrorKind::PermissionDenied)), Unreachable));
        for kind in [ErrorKind::ConnectionRefused, ErrorKind::ConnectionReset, ErrorKind::ConnectionAborted] {
            assert!(matches!(classify_connect_error(&IoError::from(kind)), ActivelyRejected));
        }
        assert!(matches!(classify_connect_error(&IoError::other("no address associated with hostname")), NoIpv6Dns));
        assert!(matches!(classify_connect_error(&IoError::new(ErrorKind::NotConnected, "Network unreachable")), NoIpv6Dns));
        assert!(matches!(classify_connect_error(&IoError::new(ErrorKind::TimedOut, "dns error")), Inconclusive));
        assert!(matches!(classify_connect_error(&IoError::other("invalid certificate")), Inconclusive));
    }

    #[test]
    fn ipv6_evidence_requires_corroboration_unless_exposed() {
        use Ipv6EndpointOutcome::*;
        let exposed = || Exposed("2600::1".into());
        for (a, b, c) in [(exposed(), Inconclusive, NoIpv6Dns), (ActivelyRejected, exposed(), Unreachable),
            (Unreachable, Unreachable, exposed())] {
            assert_eq!(combine_ipv6_outcomes(a, b, c), (true, Some("2600::1".into()), "exposed"));
        }
        for (a, b, c, status) in [(Unreachable, Unreachable, NoIpv6Dns, "unreachable"),
            (Unreachable, Unreachable, Inconclusive, "unreachable"),
            (ActivelyRejected, ActivelyRejected, NoIpv6Dns, "unreachable"),
            (ActivelyRejected, Unreachable, ActivelyRejected, "unreachable"),
            (ActivelyRejected, Unreachable, Inconclusive, "inconclusive"),
            (Inconclusive, Unreachable, NoIpv6Dns, "inconclusive"),
            (ActivelyRejected, Inconclusive, NoIpv6Dns, "inconclusive")] {
            assert_eq!(combine_ipv6_outcomes(a, b, c), (false, None, status));
        }
    }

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
