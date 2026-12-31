//! Phone check verdicts (扫码给手机体检): turn what the phone's browser observed into plain-Chinese
//! check items. ZERO-FAKE: anything the phone could not measure (including an incomplete DNS/EDNS
//! probe or an ECS-only clean answer without resolver geography) stays `unknown`, never a pass.

use crate::config::ShieldConfig;
use crate::dns_leak::classify_edns;
use crate::exit_lease::VerifiedGateRoute;
use crate::purity_intel::fuse_fraud_scores;
use crate::purity_score::{is_dns_leaked, is_region_supported, timezones_match};
use crate::risk_level::{level_for, unknown_level, RiskLevel};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const STATUS_PASS: &str = "pass";
pub const STATUS_WARN: &str = "warn";
pub const STATUS_FAIL: &str = "fail";
pub const STATUS_UNKNOWN: &str = "unknown";

/// What the phone page POSTs back. Only measurements, never browsing data.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PhoneReport {
    #[serde(default)]
    pub ip: Option<String>,
    #[serde(default)]
    pub ipv6: Option<String>,
    #[serde(default)]
    pub ipv6_status: String,
    #[serde(default)]
    pub webrtc_ips: Vec<String>,
    /// `complete` | `timeout` | `error` | `unsupported` | `unmeasured`
    #[serde(default)]
    pub webrtc_status: String,
    #[serde(default)]
    pub dns_ip: Option<String>,
    #[serde(default)]
    pub dns_geo: Option<String>,
    #[serde(default)]
    pub dns_ecs_geo: Option<String>,
    /// `ok` | `timeout` | `error` | `` (legacy page without DNS probe)
    #[serde(default)]
    pub dns_status: String,
    #[serde(default)]
    pub timezone: Option<String>,
    #[serde(default)]
    pub languages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PhoneCheckItem {
    pub key: String,
    /// `exit` (出口与身份) | `leak` (泄露检测) | `device` (手机设置)
    pub group: String,
    pub title: String,
    pub status: String,
    pub detail: String,
    /// Points this item took off the 100-point score (0 = none; shown to the user).
    pub penalty: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PhoneCheckResult {
    /// 0–100 体检分; `None` when the phone's exit could not even be measured.
    pub score: Option<u8>,
    /// Shared Mac/phone exposure-risk level (grade, label, tone, headline).
    pub level: RiskLevel,
    pub phone_ip: Option<String>,
    pub phone_country: Option<String>,
    pub mac_ip: Option<String>,
    pub mac_country: Option<String>,
    pub fraud_score: Option<u64>,
    pub items: Vec<PhoneCheckItem>,
    pub checked_at: i64,
}

/// The active Mac identity's verified exit (what the phone should match).
#[derive(Debug, Clone, Default)]
pub struct MacExit {
    pub ip: Option<String>,
    pub country: Option<String>,
    pub target_tz: String,
}

/// Fraud/geo intel for the phone's exit IP (from the shared purity pipeline).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IpIntel {
    pub fraud_score: Option<u64>,
    pub country_code: Option<String>,
    pub timezone: Option<String>,
}

fn item(key: &str, title: &str, status: &str, detail: impl Into<String>) -> PhoneCheckItem {
    let group = match key {
        "webrtc" | "ipv6" | "dns" => "leak",
        "timezone" | "language" => "device",
        _ => "exit",
    };
    PhoneCheckItem { key: key.to_string(), group: group.to_string(), title: title.to_string(), status: status.to_string(), detail: detail.into(), penalty: 0 }
}

fn valid_ip(s: &str) -> bool {
    s.parse::<std::net::IpAddr>().is_ok_and(crate::fs_atomic::is_public_global_ip)
}

fn clean_report_text(raw: Option<&str>, max_chars: usize) -> Option<String> {
    let cleaned: String = raw?
        .trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(max_chars)
        .collect();
    let trimmed = cleaned.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Only a live, correctly bound gate and a short-lived verified lease can
/// describe the Mac. Neither the configured IP nor a disk report is evidence.
impl From<VerifiedGateRoute> for MacExit {
    fn from(route: VerifiedGateRoute) -> Self {
        Self { ip: Some(route.profile.expected_ip), country: route.country, target_tz: route.profile.target_tz }
    }
}

pub fn mac_exit(cfg: &ShieldConfig) -> MacExit {
    crate::exit_lease::verified_gate_route(cfg).map(MacExit::from).unwrap_or_default()
}

/// Extract the fields the phone check needs from the shared Phase-2 intel cache entry
/// through the ONE multi-source GeoIP voting & outlier-filtered [`IntelView`].
pub(crate) fn intel_from_phase2(ip: &str, p: &crate::purity_intel::CachedPhase2Intel) -> IpIntel {
    let ipapi = p.ipapi.as_ref().filter(|v| v.get("status").and_then(Value::as_str) == Some("success"));
    let pc = p.proxycheck.as_ref().and_then(|v| v.get(ip));
    let resolved = crate::purity_fields::IntelView {
        trace_loc: None,
        claude_colo: None,
        ipapi,
        ippure: None,
        pc,
        info: p.ipinfo.as_ref(),
        ipwho: p.ipwho.as_ref(),
        ipapi_is: p.ipapi_is.as_ref(),
        ipquery: p.ipquery.as_ref(),
        scam: p.scamalytics.as_ref(),
    }
    .resolve();
    let geo = resolved.geo();
    let country_code = (geo.country_code.len() == 2 && geo.country_code != "??").then_some(geo.country_code);
    let profile = crate::purity_intel::classify_ip_profile(&resolved.classification());
    let hard_proxy_or_tor = profile.is_proxy_or_vpn || profile.is_tor;
    IpIntel {
        fraud_score: fuse_fraud_scores(
            resolved.scamalytics_score(),
            resolved.proxycheck_risk(),
            resolved.ipquery_risk(),
            None,
            resolved.is_blacklisted(),
            hard_proxy_or_tor,
        ),
        country_code,
        timezone: geo.ip_timezone,
    }
}

/// Score the phone's exit through the Mac's protected proxy (reuses cache + 429 breaker).
pub(crate) async fn score_ip(cfg: &ShieldConfig, ip: &str, route: &VerifiedGateRoute) -> IpIntel {
    let Ok(parsed) = ip.parse::<std::net::IpAddr>() else {
        return IpIntel::default();
    };
    if !crate::fs_atomic::is_public_global_ip(parsed) {
        return IpIntel::default();
    }
    if !route.is_current(cfg) { return IpIntel::default(); }
    let mut gated = cfg.clone();
    gated.proxy_port = route.port;
    let Ok(client) = crate::probe::build_proxy_client(&gated, 8) else {
        return IpIntel::default();
    };
    let phase2 = crate::purity::fetch_phase2_intel(&client, ip).await;
    intel_from_phase2(ip, &phase2)
}

pub fn evaluate(report: &PhoneReport, mac: &MacExit, intel: &IpIntel, now: i64) -> PhoneCheckResult {
    let phone_ip = report.ip.as_deref().and_then(|v| v.parse::<std::net::IpAddr>().ok())
        .filter(|v| crate::fs_atomic::is_public_global_ip(*v))
        .map(|v| v.to_string());
    let country = intel.country_code.as_ref().filter(|c| phone_ip.is_some() && c.len() == 2
        && c.bytes().all(|b| b.is_ascii_alphabetic())).map(|c| c.to_ascii_uppercase());
    let mut items = Vec::with_capacity(9);

    items.push(match &phone_ip {
        Some(ip) => item("exit_ip", "手机出口 IP", STATUS_PASS, ip.clone()),
        None => item("exit_ip", "手机出口 IP", STATUS_UNKNOWN, "无法检测：手机没能连上 IP 查询服务，请确认代理已开启后重试"),
    });

    items.push(match &country {
        Some(c) if !is_region_supported(c) => item("region", "出口地区", STATUS_FAIL, format!("{} 不在服务支持范围内", c)),
        Some(c) => item("region", "出口地区", STATUS_PASS, format!("{}，在服务支持范围内", c)),
        None => item("region", "出口地区", STATUS_UNKNOWN, "无法检测：暂时查不到这个 IP 的归属地区"),
    });

    items.push(match (&phone_ip, &mac.ip) {
        (Some(p), Some(m)) if p == m => item("same_exit", "与 Mac 出口对比", STATUS_PASS, "两台设备本次测到的出口 IP 相同"),
        (Some(_), Some(_)) => match (&country, &mac.country) {
            (Some(pc), Some(mc)) if pc == mc => item("same_exit", "与 Mac 出口对比", STATUS_WARN, format!("两台设备的出口 IP 不同，地区均为 {}", pc)),
            (Some(pc), Some(mc)) => item("same_exit", "与 Mac 出口对比", STATUS_FAIL, format!("手机与 Mac 的出口地区不同（{} / {}），请检查两端的线路配置", pc, mc)),
            _ => item("same_exit", "与 Mac 出口对比", STATUS_WARN, "出口 IP 与 Mac 不同，且暂时无法确认是否同一地区"),
        },
        (None, _) => item("same_exit", "与 Mac 出口对比", STATUS_UNKNOWN, "无法检测：没有拿到手机出口 IP"),
        (_, None) => item("same_exit", "与 Mac 出口对比", STATUS_UNKNOWN, "Mac 出口未核验或线路已变动，请确认保护已放行，再生成新二维码"),
    });

    items.push(match intel.fraud_score {
        Some(s) if s <= 30 => item("purity", "IP 纯净度", STATUS_PASS, format!("综合风险 {}（越低越好）", s)),
        Some(s) if s <= 60 => item("purity", "IP 纯净度", STATUS_WARN, format!("综合风险 {}，偏高，请核对 IP 来源", s)),
        Some(s) => item("purity", "IP 纯净度", STATUS_FAIL, format!("综合风险 {}，偏高，请检查出口与共享情况", s)),
        None => item("purity", "IP 纯净度", STATUS_UNKNOWN, "无法检测：风控数据源暂时没有返回结果"),
    });

    let parsed_phone_ip = phone_ip.as_deref().and_then(|s| s.parse::<std::net::IpAddr>().ok());
    let valid_webrtc: Vec<(&str, std::net::IpAddr)> = report
        .webrtc_ips
        .iter()
        .filter_map(|ip| ip.trim().parse::<std::net::IpAddr>().ok()
            .filter(|parsed| crate::fs_atomic::is_public_global_ip(*parsed)).map(|parsed| (ip.trim(), parsed)))
        .collect();
    let leaked: Vec<&str> = match parsed_phone_ip {
        Some(pip) => valid_webrtc
            .iter()
            .filter(|(_, parsed)| *parsed != pip)
            .map(|(raw, _)| *raw)
            .collect(),
        None => Vec::new(),
    };
    items.push(if !leaked.is_empty() {
        item("webrtc", "WebRTC 泄露", STATUS_FAIL, format!("浏览器通过 WebRTC 暴露了另一个地址 {}，请在代理软件里开启 UDP 代理或关闭 WebRTC", leaked.join("、")))
    } else if report.webrtc_status == "unmeasured" {
        item("webrtc", "WebRTC 泄露", STATUS_UNKNOWN, "原生端未测浏览器 WebRTC")
    } else if report.webrtc_status != "complete" || valid_webrtc.len() != report.webrtc_ips.len()
        || parsed_phone_ip.is_none() {
        item("webrtc", "WebRTC 泄露", STATUS_UNKNOWN, "浏览器不支持、未完成检测或缺少可比对的出口地址")
    } else if valid_webrtc.is_empty() {
        item("webrtc", "WebRTC 泄露", STATUS_UNKNOWN, "本次 STUN 检测未返回可比对的公网地址，无法核验 WebRTC 出口")
    } else {
        item("webrtc", "WebRTC 泄露", STATUS_PASS, "本次 WebRTC 检测返回的地址与出口一致")
    });

    let ipv6 = report.ipv6.as_deref().and_then(|ip| ip.parse::<std::net::IpAddr>().ok());
    items.push(match (report.ipv6_status.as_str(), ipv6) {
        ("ok", Some(std::net::IpAddr::V6(v6))) if !v6.is_unspecified() && !v6.is_loopback() =>
            item("ipv6", "IPv6 出口", STATUS_WARN, format!("观测到 IPv6 地址 {}，请确认它也受当前线路保护", v6)),
        ("ok", Some(std::net::IpAddr::V4(v4))) if Some(v4.into()) == parsed_phone_ip =>
            item("ipv6", "IPv6 出口", STATUS_PASS, "本次双栈探测只观测到与手机出口一致的 IPv4 地址"),
        // Older native clients explicitly report unreachable as (ok, None).
        ("ok", None) if report.ipv6.is_none() && report.webrtc_status == "unmeasured" =>
            item("ipv6", "IPv6 出口", STATUS_PASS, "本次原生检测未能通过 IPv6 建立连接"),
        _ => item("ipv6", "IPv6 出口", STATUS_UNKNOWN, "未获得可核对的 IPv6 或双栈结果"),
    });

    // Browser language is not a network leak. Only process optional time-zone
    // evidence when the user has opted to send it.
    if let Some(tz) = clean_report_text(report.timezone.as_deref(), 64) {
        let reference = intel.timezone.as_deref().or_else(|| {
            (phone_ip.is_some() && phone_ip == mac.ip && !mac.target_tz.is_empty()).then_some(mac.target_tz.as_str())
        });
        items.push(match reference {
            Some(r) if timezones_match(Some(&tz), r) => item("timezone", "手机时区", STATUS_PASS, format!("{}，与出口地区一致", tz)),
            Some(r) => item("timezone", "手机时区", STATUS_WARN, format!("设备时区 {}，出口时区 {}。时区差异仅供参考", tz, r)),
            None => item("timezone", "手机时区", STATUS_UNKNOWN, "缺少可供比对的出口时区"),
        });
    }

    let dns_ip = clean_report_text(report.dns_ip.as_deref(), 64).filter(|ip| valid_ip(ip));
    let dns_geo = clean_report_text(report.dns_geo.as_deref(), 120);
    let dns_ecs_geo = clean_report_text(report.dns_ecs_geo.as_deref(), 120);
    let resolver_leaked = dns_geo.as_deref().map(is_dns_leaked).unwrap_or(false);
    items.push(match classify_edns(dns_ip, dns_geo, dns_ecs_geo.as_deref()) {
        Some((info, ecs_leaked)) if info.leaked => {
            let where_ = info.geo.as_deref().unwrap_or("受限地区");
            let msg = if ecs_leaked && !resolver_leaked {
                format!("DNS 解析器转发了受限地区子网（{}），请检查 DNS 解析路径", where_)
            } else {
                format!("检测到受限地区 DNS 解析（{}），请检查 DNS 解析路径", where_)
            };
            item("dns", "DNS 泄露", STATUS_FAIL, msg)
        }
        Some((info, false)) if report.dns_status == "ok" && crate::purity_score::resolver_verified(&info) => match info.geo {
            Some(geo) => item("dns", "DNS 泄露", STATUS_PASS, format!("未发现泄露（{}）", geo)),
            None => item("dns", "DNS 泄露", STATUS_UNKNOWN, "无法检测：未获取到 DNS 解析器归属地，请检查 DNS 配置后重试"),
        },
        _ if report.dns_status == "timeout" => {
            item("dns", "DNS 泄露", STATUS_UNKNOWN, "无法检测：DNS 检测超时未返回，请检查 DNS 配置后重试")
        }
        _ => item("dns", "DNS 泄露", STATUS_UNKNOWN, "无法检测：暂时没有拿到 DNS 解析位置，请检查 DNS 配置后重试"),
    });

    let same_region = country.is_some() && country == mac.country;
    let score = apply_score(&mut items, intel.fraud_score, same_region);
    PhoneCheckResult {
        score,
        level: score.map(level_for).unwrap_or_else(unknown_level),
        phone_ip,
        phone_country: country,
        mac_ip: mac.ip.clone(),
        mac_country: mac.country.clone(),
        fraud_score: intel.fraud_score,
        items,
        checked_at: now,
    }
}

/// 手机体检分 (0–100), deterministic and explainable:
/// 1. Start at 100 and subtract each finding's weight (stored on the item so the UI shows it).
/// 2. Red lines CAP the score no matter how clean the rest is: unsupported region ≤ 20,
///    cross-country with the Mac ≤ 35, WebRTC exposing another public address ≤ 35,
///    confirmed DNS / ECS leak ≤ 35, fraud risk ≥ 75 ≤ 45.
/// 3. Zero-fake coverage: if the region, the Mac match or the IP intel could not be measured,
///    the score is capped at 77 (never "低风险"); without the phone's exit IP there is no score.
/// 4. Inconclusive leak probes cannot produce an overall green rating.
pub fn apply_score(items: &mut [PhoneCheckItem], fraud: Option<u64>, same_region: bool) -> Option<u8> {
    const COVERAGE_CAP: i32 = 77;
    if items.iter().any(|i| i.key == "exit_ip" && i.status == STATUS_UNKNOWN) {
        return None;
    }
    let mut cap = 100;
    for it in items.iter_mut() {
        let (penalty, item_cap) = match (it.key.as_str(), it.status.as_str()) {
            ("region", STATUS_FAIL) => (0, 20),
            ("region", STATUS_UNKNOWN) => (0, COVERAGE_CAP),
            ("same_exit", STATUS_FAIL) => (0, 35),
            ("same_exit", STATUS_WARN) if same_region => (8, 100),
            ("same_exit", STATUS_WARN) => (12, COVERAGE_CAP),
            ("same_exit", STATUS_UNKNOWN) => (0, COVERAGE_CAP),
            ("purity", STATUS_UNKNOWN) => (0, COVERAGE_CAP),
            ("purity", _) => {
                let f = fraud.unwrap_or(0).min(100) as i32;
                ((f + 1) / 2, if f >= 75 { 45 } else { 100 })
            }
            ("webrtc", STATUS_FAIL) => (0, 35),
            ("webrtc", STATUS_UNKNOWN) => (3, COVERAGE_CAP),
            ("dns", STATUS_FAIL) => (0, 35),
            ("dns", STATUS_UNKNOWN) => (3, COVERAGE_CAP),
            ("ipv6", STATUS_WARN) => (10, 100),
            ("ipv6", STATUS_UNKNOWN) => (2, COVERAGE_CAP),
            _ => (0, 100),
        };
        it.penalty = penalty;
        cap = cap.min(item_cap);
    }
    let raw = 100 - items.iter().map(|i| i.penalty).sum::<i32>();
    Some(raw.min(cap).clamp(0, 100) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mac() -> MacExit {
        MacExit { ip: Some("1.1.1.1".into()), country: Some("US".into()), target_tz: "America/Los_Angeles".into() }
    }

    fn clean_report() -> PhoneReport {
        PhoneReport {
            ip: Some("1.1.1.1".into()),
            ipv6: Some("1.1.1.1".into()),
            ipv6_status: "ok".into(),
            webrtc_ips: vec!["1.1.1.1".into()],
            webrtc_status: "complete".into(),
            dns_ip: Some("162.158.185.74".into()),
            dns_geo: Some("United States - Cloudflare, Inc.".into()),
            dns_ecs_geo: None,
            dns_status: "ok".into(),
            timezone: Some("America/Los_Angeles".into()),
            languages: vec!["en-US".into()],
        }
    }

    fn intel(score: Option<u64>, cc: &str) -> IpIntel {
        IpIntel { fraud_score: score, country_code: Some(cc.into()), timezone: Some("America/Los_Angeles".into()) }
    }

    fn status_of<'a>(r: &'a PhoneCheckResult, key: &str) -> &'a str {
        r.items.iter().find(|i| i.key == key).map(|i| i.status.as_str()).unwrap_or("missing")
    }

    #[test]
    fn stale_config_or_old_report_is_not_a_verified_mac_exit() {
        let home = crate::TestTempPath(std::env::temp_dir().join(format!("cs-phone-mac-{}", std::process::id())));
        let mut cfg = ShieldConfig::from_home(home.to_path_buf());
        cfg.expected_ip = "1.1.1.1".into();
        std::fs::create_dir_all(&cfg.config_dir).unwrap();
        std::fs::write(cfg.config_dir.join("last_purity.json"), r#"{"exit_ip":"1.1.1.1","country_code":"US"}"#).unwrap();
        assert_eq!(mac_exit(&cfg).ip, None);
        assert_eq!(mac_exit(&cfg).country, None);
    }

    #[test]
    fn absent_stun_result_or_unusable_resolver_is_not_a_pass() {
        for ips in [vec![], vec!["127.0.0.1".into()], vec!["invalid".into()]] {
            let rep = PhoneReport { webrtc_ips: ips, ..clean_report() };
            let r = evaluate(&rep, &mac(), &intel(Some(0), "US"), 1);
            assert_eq!(status_of(&r, "webrtc"), STATUS_UNKNOWN);
            assert_ne!(r.level.tone, "good");
        }
        for ip in [None, Some("bad".into()), Some("192.168.1.1".into())] {
            let rep = PhoneReport { dns_ip: ip, ..clean_report() };
            let r = evaluate(&rep, &mac(), &intel(Some(0), "US"), 1);
            assert_eq!(status_of(&r, "dns"), STATUS_UNKNOWN);
            assert_ne!(r.level.tone, "good");
        }
    }

    #[test]
    fn local_and_documentation_ip_addresses_are_not_public_exits() {
        for ip in ["fc00::1", "::ffff:127.0.0.1", "198.18.0.1", "100.65.1.1", "203.0.113.1"] {
            let rep = PhoneReport { ip: Some(ip.into()), ..clean_report() };
            let r = evaluate(&rep, &mac(), &intel(Some(0), "US"), 1);
            assert_eq!(r.score, None);
            assert_eq!(status_of(&r, "exit_ip"), STATUS_UNKNOWN);
        }
    }

    #[test]
    fn incomplete_browser_probes_cannot_report_green() {
        for status in ["unsupported", "timeout", "error", "unexpected"] {
            let mut rep = clean_report();
            rep.webrtc_status = status.into();
            let r = evaluate(&rep, &mac(), &intel(Some(0), "US"), 1);
            assert_eq!(status_of(&r, "webrtc"), STATUS_UNKNOWN);
            assert_ne!(r.level.tone, "good");
        }
        for address in [None, Some("not:ipv6"), Some("bad")] {
            let mut rep = clean_report();
            rep.ipv6 = address.map(String::from);
            let r = evaluate(&rep, &mac(), &intel(Some(0), "US"), 1);
            assert_eq!(status_of(&r, "ipv6"), STATUS_UNKNOWN);
            assert_ne!(r.level.tone, "good");
        }
    }

    #[test]
    fn clean_phone_matching_mac_passes_dns_and_scores_s() {
        let r = evaluate(&clean_report(), &mac(), &intel(Some(12), "US"), 1);
        assert_eq!((r.score, r.level.grade.as_str()), (Some(94), "S"));
        assert_eq!(status_of(&r, "dns"), STATUS_PASS);
        assert_eq!(status_of(&r, "same_exit"), STATUS_PASS);
    }

    #[test]
    fn dns_and_ecs_leaks_are_red_line_and_unverified_never_passes() {
        let mut leaked = clean_report();
        leaked.dns_geo = Some("China - China Telecom".into());
        let r = evaluate(&leaked, &mac(), &intel(Some(0), "US"), 1);
        assert_eq!(status_of(&r, "dns"), STATUS_FAIL);
        assert!(r.score.unwrap_or(100) <= 35 && r.level.grade == "F");

        let mut ecs = clean_report();
        ecs.dns_ecs_geo = Some("Hong\nKong - HKBN".into());
        let r_ecs = evaluate(&ecs, &mac(), &intel(Some(0), "US"), 1);
        assert_eq!(status_of(&r_ecs, "dns"), STATUS_FAIL);
        assert!(r_ecs.score.unwrap_or(100) <= 35 && r_ecs.level.grade == "F");

        let mut ecs_clean_only = clean_report();
        ecs_clean_only.dns_geo = None;
        ecs_clean_only.dns_ecs_geo = Some("United States - Example".into());
        let r_unverified = evaluate(&ecs_clean_only, &mac(), &intel(Some(0), "US"), 1);
        assert_eq!(status_of(&r_unverified, "dns"), STATUS_UNKNOWN);
        assert_eq!(r_unverified.score, Some(77));

        let mut timed_out = clean_report();
        timed_out.dns_ip = None;
        timed_out.dns_geo = None;
        timed_out.dns_status = "timeout".into();
        let r_to = evaluate(&timed_out, &mac(), &intel(Some(0), "US"), 1);
        assert_eq!(status_of(&r_to, "dns"), STATUS_UNKNOWN);
        assert_eq!(r_to.score, Some(77));
    }

    #[test]
    fn nothing_measured_never_turns_green() {
        let r = evaluate(&PhoneReport::default(), &mac(), &IpIntel::default(), 1);
        assert_eq!((r.score, r.level.grade.as_str(), r.level.tone.as_str()), (None, "?", "unknown"));
        for key in ["exit_ip", "region", "same_exit", "purity", "webrtc", "ipv6", "dns"] {
            assert_eq!(status_of(&r, key), STATUS_UNKNOWN, "{} must be unknown", key);
        }
    }

    #[test]
    fn cross_country_and_webrtc_leak_are_high_risk() {
        let mut rep = clean_report();
        rep.ip = Some("8.8.8.8".into());
        rep.webrtc_ips = vec!["8.8.8.8".into(), "9.9.9.9".into()];
        let r = evaluate(&rep, &mac(), &intel(Some(10), "JP"), 1);
        assert_eq!(status_of(&r, "same_exit"), STATUS_FAIL);
        assert_eq!(status_of(&r, "webrtc"), STATUS_FAIL);
        assert!(r.score.unwrap_or(100) <= 35 && r.level.grade == "F");
    }

    #[test]
    fn same_country_different_ip_warns_and_language_never_affects_network_risk() {
        let mut rep = clean_report();
        rep.ip = Some("8.8.8.8".into());
        rep.webrtc_ips = vec!["8.8.8.8".into()];
        rep.languages = vec!["zh-Hans-CN".into()];
        rep.ipv6 = Some("2001:db8::1".into());
        let r = evaluate(&rep, &mac(), &intel(Some(45), "US"), 1);
        assert_eq!(status_of(&r, "same_exit"), STATUS_WARN);
        rep.languages.clear();
        assert_eq!(r, evaluate(&rep, &mac(), &intel(Some(45), "US"), 1));
        assert_eq!(status_of(&r, "ipv6"), STATUS_WARN);
        assert_eq!(status_of(&r, "purity"), STATUS_WARN);
        // 100 - 8 (same country, other IP) - 23 (fraud 45) - 10 (IPv6) = 59 → C
        assert_eq!((r.score, r.level.grade.as_str()), (Some(59), "C"));
    }

    #[test]
    fn optional_timezone_compares_without_reading_device_language() {
        let mut rep = clean_report();
        rep.timezone = Some("Asia/Shanghai".into());
        rep.languages = vec!["zh-Hans-CN".into(), "en-US".into()];
        let r = evaluate(&rep, &mac(), &intel(Some(0), "US"), 1);
        assert_eq!((r.score, r.level.grade.as_str(), r.level.label.as_str()), (Some(100), "S", "极低风险"));
        let pen: i32 = r.items.iter().map(|i| i.penalty).sum();
        assert_eq!(pen, 0);
        assert_eq!(status_of(&r, "timezone"), STATUS_WARN);
    }

    #[test]
    fn missing_coverage_caps_below_low_risk() {
        let r = evaluate(&clean_report(), &MacExit { ip: None, ..mac() }, &intel(None, "US"), 1);
        assert!(r.score.unwrap_or(100) <= 77 && r.level.tone != "good");
    }

    #[test]
    fn blocked_region_fails_and_timeout_webrtc_is_unknown() {
        let mut rep = clean_report();
        rep.webrtc_ips.clear();
        rep.webrtc_status = "timeout".into();
        let r = evaluate(&rep, &mac(), &intel(Some(5), "CN"), 1);
        assert_eq!(status_of(&r, "region"), STATUS_FAIL);
        assert_eq!(status_of(&r, "webrtc"), STATUS_UNKNOWN);
        assert_eq!((r.score, r.level.grade.as_str()), (Some(20), "F"));

        let mut garbage_rtc = clean_report();
        garbage_rtc.webrtc_ips = vec!["not-an-ip".into()];
        garbage_rtc.webrtc_status = "timeout".into();
        let r2 = evaluate(&garbage_rtc, &mac(), &intel(Some(5), "US"), 1);
        assert_eq!(status_of(&r2, "webrtc"), STATUS_UNKNOWN);
    }
}
