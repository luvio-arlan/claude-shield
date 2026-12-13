//! Phone check verdicts (扫码给手机体检): turn what the phone's browser observed into plain-Chinese
//! check items. ZERO-FAKE: anything the phone could not measure (including an incomplete DNS/EDNS
//! probe or an ECS-only clean answer without resolver geography) stays `unknown`, never a pass.

use crate::config::ShieldConfig;
use crate::dns_leak::classify_edns;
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
    s.parse::<std::net::IpAddr>().is_ok()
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

pub fn mac_exit(cfg: &ShieldConfig) -> MacExit {
    let profile = crate::profiles::active_profile(cfg);
    let purity: Option<Value> = std::fs::read_to_string(cfg.config_dir.join("last_purity.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let audited_ip = purity.as_ref().and_then(|v| v.get("exit_ip")).and_then(Value::as_str).filter(|ip| valid_ip(ip));
    let expected = Some(profile.expected_ip.clone()).filter(|ip| valid_ip(ip));
    let ip = expected.or_else(|| audited_ip.map(String::from));
    let country = purity
        .as_ref()
        .filter(|_| ip.is_some() && ip.as_deref() == audited_ip)
        .and_then(|v| v.get("country_code"))
        .and_then(Value::as_str)
        .filter(|c| c.len() == 2 && *c != "??")
        .map(str::to_ascii_uppercase);
    MacExit { ip, country, target_tz: profile.target_tz }
}

/// Extract the fields the phone check needs from the shared Phase-2 intel cache entry.
pub(crate) fn intel_from_phase2(ip: &str, p: &crate::purity_intel::CachedPhase2Intel) -> IpIntel {
    let ipapi = p.ipapi.as_ref().filter(|v| v.get("status").and_then(Value::as_str) == Some("success"));
    let pc = p.proxycheck.as_ref().and_then(|v| v.get(ip));
    let str_at = |v: Option<&Value>, key: &str| v.and_then(|x| x.pointer(key)).and_then(Value::as_str).map(String::from);
    let country_code = str_at(ipapi, "/countryCode")
        .or_else(|| str_at(pc, "/isocode"))
        .or_else(|| str_at(p.ipquery.as_ref(), "/location/country_code"))
        .map(|c| c.to_ascii_uppercase());
    let timezone = str_at(ipapi, "/timezone")
        .or_else(|| str_at(pc, "/timezone"))
        .or_else(|| str_at(p.ipquery.as_ref(), "/location/timezone"));
    let scam = p.scamalytics.as_ref().and_then(|s| s.score);
    let blacklisted = p.scamalytics.as_ref().map(|s| s.is_blacklisted_external).unwrap_or(false);
    let pc_risk = pc.and_then(|v| v.get("risk")).and_then(Value::as_u64);
    let ipq_risk = p.ipquery.as_ref().and_then(|v| v.pointer("/risk/risk_score")).and_then(Value::as_u64);
    let pc_proxy = pc.and_then(|v| v.get("proxy")).and_then(Value::as_str).map(|s| s.eq_ignore_ascii_case("yes")).unwrap_or(false);
    let info_data = p.ipinfo.as_ref().and_then(|v| v.get("data"));
    let hard_proxy_or_tor = pc_proxy
        || p.scamalytics.as_ref().map(|s| s.is_vpn || s.is_tor || s.is_proxy).unwrap_or(false)
        || p.ipquery.as_ref().and_then(|v| v.pointer("/risk/is_vpn")).and_then(Value::as_bool).unwrap_or(false)
        || p.ipquery.as_ref().and_then(|v| v.pointer("/risk/is_proxy")).and_then(Value::as_bool).unwrap_or(false)
        || p.ipquery.as_ref().and_then(|v| v.pointer("/risk/is_tor")).and_then(Value::as_bool).unwrap_or(false)
        || info_data.and_then(|v| v.pointer("/privacy/vpn")).and_then(Value::as_bool).unwrap_or(false)
        || info_data.and_then(|v| v.pointer("/privacy/proxy")).and_then(Value::as_bool).unwrap_or(false)
        || info_data.and_then(|v| v.pointer("/privacy/tor")).and_then(Value::as_bool).unwrap_or(false);
    IpIntel { fraud_score: fuse_fraud_scores(scam, pc_risk, ipq_risk, None, blacklisted, hard_proxy_or_tor), country_code, timezone }
}

/// Score the phone's exit through the Mac's protected proxy (reuses cache + 429 breaker).
pub async fn score_ip(cfg: &ShieldConfig, ip: &str) -> IpIntel {
    let Ok(parsed) = ip.parse::<std::net::IpAddr>() else {
        return IpIntel::default();
    };
    if !crate::fs_atomic::is_public_global_ip(parsed) {
        return IpIntel::default();
    }
    let Ok(client) = crate::probe::build_proxy_client(cfg, 8) else {
        return IpIntel::default();
    };
    let phase2 = crate::purity::fetch_phase2_intel(&client, ip).await;
    intel_from_phase2(ip, &phase2)
}

pub fn evaluate(report: &PhoneReport, mac: &MacExit, intel: &IpIntel, now: i64) -> PhoneCheckResult {
    let phone_ip = report.ip.clone().filter(|ip| valid_ip(ip));
    let country = intel.country_code.clone().filter(|c| c.len() == 2 && c != "??");
    let mut items = Vec::with_capacity(9);

    items.push(match &phone_ip {
        Some(ip) => item("exit_ip", "手机出口 IP", STATUS_PASS, ip.clone()),
        None => item("exit_ip", "手机出口 IP", STATUS_UNKNOWN, "无法检测：手机没能连上 IP 查询服务，请确认代理已开启后重试"),
    });

    items.push(match &country {
        Some(c) if !is_region_supported(c) => item("region", "出口地区", STATUS_FAIL, format!("{} 不在 Claude 支持的地区，请换成支持地区的节点", c)),
        Some(c) => item("region", "出口地区", STATUS_PASS, format!("{}，Claude 支持该地区", c)),
        None => item("region", "出口地区", STATUS_UNKNOWN, "无法检测：暂时查不到这个 IP 的归属地区"),
    });

    items.push(match (&phone_ip, &mac.ip) {
        (Some(p), Some(m)) if p == m => item("same_exit", "与 Mac 出口一致", STATUS_PASS, "手机和 Mac 使用同一个出口 IP，最稳妥"),
        (Some(_), Some(_)) => match (&country, &mac.country) {
            (Some(pc), Some(mc)) if pc == mc => item("same_exit", "与 Mac 出口一致", STATUS_PASS, format!("出口 IP 不同，但都在 {}，可以接受", pc)),
            (Some(pc), Some(mc)) => item("same_exit", "与 Mac 出口一致", STATUS_FAIL, format!("手机出口在 {}，Mac 出口在 {}：同一账号跨国登录是高风险信号", pc, mc)),
            _ => item("same_exit", "与 Mac 出口一致", STATUS_WARN, "出口 IP 与 Mac 不同，且暂时无法确认是否同一地区"),
        },
        (None, _) => item("same_exit", "与 Mac 出口一致", STATUS_UNKNOWN, "无法检测：没有拿到手机出口 IP"),
        (_, None) => item("same_exit", "与 Mac 出口一致", STATUS_UNKNOWN, "无法检测：Mac 当前身份还没有已核验的出口，请先在 Mac 上完成一次体检"),
    });

    items.push(match intel.fraud_score {
        Some(s) if s <= 30 => item("purity", "IP 纯净度", STATUS_PASS, format!("综合风险 {}（越低越好）", s)),
        Some(s) if s <= 60 => item("purity", "IP 纯净度", STATUS_WARN, format!("综合风险 {}，偏高，建议换更干净的节点", s)),
        Some(s) => item("purity", "IP 纯净度", STATUS_FAIL, format!("综合风险 {}，很高，不建议用来登录 Claude", s)),
        None => item("purity", "IP 纯净度", STATUS_UNKNOWN, "无法检测：风控数据源暂时没有返回结果"),
    });

    let leaked: Vec<&String> = match phone_ip.as_ref() {
        Some(pip) => report
            .webrtc_ips
            .iter()
            .filter(|ip| valid_ip(ip))
            .filter(|ip| *ip != pip)
            .collect(),
        None => Vec::new(),
    };
    items.push(if !leaked.is_empty() {
        let list: Vec<&str> = leaked.iter().map(|s| s.as_str()).collect();
        item("webrtc", "WebRTC 泄露", STATUS_FAIL, format!("浏览器通过 WebRTC 暴露了另一个地址 {}，请在代理软件里开启 UDP 代理或关闭 WebRTC", list.join("、")))
    } else if !report.webrtc_ips.is_empty() && phone_ip.is_none() {
        item("webrtc", "WebRTC 泄露", STATUS_UNKNOWN, "无法检测：缺少手机出口 IP，无法比对 WebRTC 地址")
    } else if !report.webrtc_ips.is_empty() && phone_ip.is_some() {
        item("webrtc", "WebRTC 泄露", STATUS_PASS, "WebRTC 暴露的地址与出口一致，没有泄露")
    } else {
        match report.webrtc_status.as_str() {
            "complete" => item("webrtc", "WebRTC 泄露", STATUS_PASS, "STUN 请求没有暴露任何公网地址"),
            "unsupported" => item("webrtc", "WebRTC 泄露", STATUS_PASS, "浏览器未启用 WebRTC，不会通过它泄露"),
            "unmeasured" => item("webrtc", "WebRTC 泄露", STATUS_UNKNOWN, "原生端未测浏览器 WebRTC，不影响网络层判定"),
            _ => item("webrtc", "WebRTC 泄露", STATUS_UNKNOWN, "无法检测：WebRTC 检测没有在限定时间内完成"),
        }
    });

    items.push(match (report.ipv6_status.as_str(), &report.ipv6) {
        ("ok", Some(v6)) if v6.contains(':') => item("ipv6", "IPv6 出口", STATUS_WARN, format!("手机还有 IPv6 出口 {}，建议在代理软件里关闭 IPv6", v6)),
        ("ok", _) => item("ipv6", "IPv6 出口", STATUS_PASS, "没有发现 IPv6 出口"),
        _ => item("ipv6", "IPv6 出口", STATUS_UNKNOWN, "无法检测：IPv6 查询没有返回结果"),
    });

    let reference_tz = intel.timezone.clone().or_else(|| Some(mac.target_tz.clone()).filter(|t| !t.is_empty()));
    items.push(match (&report.timezone, &reference_tz) {
        (Some(tz), Some(r)) if timezones_match(Some(tz), r) => item("timezone", "手机时区", STATUS_PASS, format!("{}，与出口地区一致", tz)),
        (Some(tz), Some(r)) => item("timezone", "手机时区", STATUS_WARN, format!("手机是 {}，出口地区是 {}：建议关闭“自动设置时区”并手动设为出口城市", tz, r)),
        _ => item("timezone", "手机时区", STATUS_UNKNOWN, "无法检测：没有拿到手机或出口的时区"),
    });

    let primary_raw = report.languages.iter().map(|s| s.trim()).find(|s| !s.is_empty());
    let primary = primary_raw.map(|l| l.to_ascii_lowercase());
    items.push(match (primary.as_deref(), primary_raw) {
        (Some(l), _) if l.starts_with("zh") => item("language", "系统语言", STATUS_WARN, "手机首选语言是中文，建议把英文设为首选语言"),
        (Some(_), Some(orig)) => item("language", "系统语言", STATUS_PASS, format!("首选语言 {}", orig)),
        _ => item("language", "系统语言", STATUS_UNKNOWN, "无法检测：浏览器没有提供语言信息"),
    });

    let dns_ip = clean_report_text(report.dns_ip.as_deref(), 64).filter(|ip| valid_ip(ip));
    let dns_geo = clean_report_text(report.dns_geo.as_deref(), 120);
    let dns_ecs_geo = clean_report_text(report.dns_ecs_geo.as_deref(), 120);
    let resolver_leaked = dns_geo.as_deref().map(is_dns_leaked).unwrap_or(false);
    items.push(match classify_edns(dns_ip, dns_geo, dns_ecs_geo.as_deref()) {
        Some((info, ecs_leaked)) if info.leaked => {
            let where_ = info.geo.as_deref().unwrap_or("受限地区");
            let msg = if ecs_leaked && !resolver_leaked {
                format!("DNS 解析器转发了受限地区子网（{}），请切换为全局代理，或在代理软件里开启 Fake-IP / 远程 DNS", where_)
            } else {
                format!("检测到受限地区 DNS 解析（{}），请切换为全局代理，或在代理软件里开启 Fake-IP / 远程 DNS", where_)
            };
            item("dns", "DNS 泄露", STATUS_FAIL, msg)
        }
        Some((info, false)) if report.dns_status == "ok" => match info.geo {
            Some(geo) => item("dns", "DNS 泄露", STATUS_PASS, format!("未发现泄露（{}）", geo)),
            None => item("dns", "DNS 泄露", STATUS_UNKNOWN, "无法检测：未获取到 DNS 解析器归属地，可切换为全局代理，或在代理软件里开启 Fake-IP / 远程 DNS"),
        },
        _ if report.dns_status == "timeout" => {
            item("dns", "DNS 泄露", STATUS_UNKNOWN, "无法检测：DNS 检测超时未返回，可切换为全局代理，或在代理软件里开启 Fake-IP / 远程 DNS")
        }
        _ => item("dns", "DNS 泄露", STATUS_UNKNOWN, "无法检测：暂时没有拿到 DNS 解析位置，可切换为全局代理，或在代理软件里开启 Fake-IP / 远程 DNS"),
    });

    let same_ip = phone_ip.is_some() && phone_ip == mac.ip;
    let score = apply_score(&mut items, intel.fraud_score, same_ip);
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
/// 4. Unverified DNS probe stays `STATUS_UNKNOWN` with a small transparent penalty (−3), never pass.
pub fn apply_score(items: &mut [PhoneCheckItem], fraud: Option<u64>, same_ip: bool) -> Option<u8> {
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
            ("same_exit", STATUS_PASS) if !same_ip => (8, 100),
            ("same_exit", STATUS_WARN) => (12, COVERAGE_CAP),
            ("same_exit", STATUS_UNKNOWN) => (0, COVERAGE_CAP),
            ("purity", STATUS_UNKNOWN) => (0, COVERAGE_CAP),
            ("purity", _) => {
                let f = fraud.unwrap_or(0).min(100) as i32;
                ((f + 1) / 2, if f >= 75 { 45 } else { 100 })
            }
            ("webrtc", STATUS_FAIL) => (0, 35),
            ("webrtc", STATUS_UNKNOWN) => (3, 100),
            ("dns", STATUS_FAIL) => (0, 35),
            ("dns", STATUS_UNKNOWN) => (3, 100),
            ("ipv6", STATUS_WARN) => (10, 100),
            ("ipv6", STATUS_UNKNOWN) => (2, 100),
            ("timezone", STATUS_WARN) => (10, 100),
            ("timezone", STATUS_UNKNOWN) => (3, 100),
            ("language", STATUS_WARN) => (5, 100),
            ("language", STATUS_UNKNOWN) => (1, 100),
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
        MacExit { ip: Some("203.0.113.7".into()), country: Some("US".into()), target_tz: "America/Los_Angeles".into() }
    }

    fn clean_report() -> PhoneReport {
        PhoneReport {
            ip: Some("203.0.113.7".into()),
            ipv6: Some("203.0.113.7".into()),
            ipv6_status: "ok".into(),
            webrtc_ips: vec!["203.0.113.7".into()],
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
        assert_eq!(r_unverified.score, Some(97));

        let mut timed_out = clean_report();
        timed_out.dns_ip = None;
        timed_out.dns_geo = None;
        timed_out.dns_status = "timeout".into();
        let r_to = evaluate(&timed_out, &mac(), &intel(Some(0), "US"), 1);
        assert_eq!(status_of(&r_to, "dns"), STATUS_UNKNOWN);
        assert_eq!(r_to.score, Some(97));
    }

    #[test]
    fn nothing_measured_never_turns_green() {
        let r = evaluate(&PhoneReport::default(), &mac(), &IpIntel::default(), 1);
        assert_eq!((r.score, r.level.grade.as_str(), r.level.tone.as_str()), (None, "?", "unknown"));
        for key in ["exit_ip", "region", "same_exit", "purity", "webrtc", "ipv6", "language", "dns"] {
            assert_eq!(status_of(&r, key), STATUS_UNKNOWN, "{} must be unknown", key);
        }
    }

    #[test]
    fn cross_country_and_webrtc_leak_are_high_risk() {
        let mut rep = clean_report();
        rep.ip = Some("198.51.100.9".into());
        rep.webrtc_ips = vec!["198.51.100.9".into(), "192.0.2.44".into()];
        let r = evaluate(&rep, &mac(), &intel(Some(10), "JP"), 1);
        assert_eq!(status_of(&r, "same_exit"), STATUS_FAIL);
        assert_eq!(status_of(&r, "webrtc"), STATUS_FAIL);
        assert!(r.score.unwrap_or(100) <= 35 && r.level.grade == "F");
    }

    #[test]
    fn same_country_different_ip_is_acceptable_and_soft_issues_warn() {
        let mut rep = clean_report();
        rep.ip = Some("198.51.100.9".into());
        rep.webrtc_ips.clear();
        rep.languages = vec!["zh-Hans-CN".into()];
        rep.ipv6 = Some("2001:db8::1".into());
        let r = evaluate(&rep, &mac(), &intel(Some(45), "US"), 1);
        assert_eq!(status_of(&r, "same_exit"), STATUS_PASS);
        assert_eq!(status_of(&r, "language"), STATUS_WARN);
        assert_eq!(status_of(&r, "ipv6"), STATUS_WARN);
        assert_eq!(status_of(&r, "purity"), STATUS_WARN);
        // 100 - 8 (same country, other IP) - 23 (fraud 45) - 10 (IPv6) - 5 (zh) = 54 → C
        assert_eq!((r.score, r.level.grade.as_str()), (Some(54), "C"));
    }

    #[test]
    fn real_phone_with_local_timezone_and_chinese_ui_is_low_risk_a() {
        let mut rep = clean_report();
        rep.timezone = Some("Asia/Shanghai".into());
        rep.languages = vec!["zh-Hans-CN".into(), "en-US".into()];
        let r = evaluate(&rep, &mac(), &intel(Some(0), "US"), 1);
        assert_eq!((r.score, r.level.grade.as_str(), r.level.label.as_str()), (Some(85), "A", "低风险"));
        let pen: i32 = r.items.iter().map(|i| i.penalty).sum();
        assert_eq!(pen, 15);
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
    }
}
