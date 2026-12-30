use crate::purity::{DnsProbeInfo, RiskFactor};

pub const BLOCKED_CLAUDE_REGIONS: &[&str] = &[
    "CN", "HK", "MO", "RU", "BY", "KP", "IR", "SY", "CU", "VE", "AF", "MM", "YE",
];

const LEAKED_DNS_KEYWORDS: &[&str] = &[
    "china",
    "hong kong",
    "macao",
    "macau",
    "chinanet",
    "china telecom",
    "chinatelecom",
    "china unicom",
    "chinaunicom",
    "unicom",
    "china mobile",
    "chinamobile",
    "cmnet",
    "railcom",
    "tietong",
    "alidns",
    "alibaba",
    "tencent",
    "dnspod",
    "baidu",
    "114dns",
    "cernet",
    "cstnet",
    "cnnic",
    "hkbn",
    "pccw",
    "hkt",
    "hgc",
    "hkix",
    "smartone",
    "ctm",
    "bytedance",
    "huawei cloud",
    "qihoo",
    "dr.peng",
    "great wall broadband",
    "russia",
    "russian federation",
    "rostelecom",
    "belarus",
    "belarusian",
    "iran",
    "north korea",
    "dprk",
    "syria",
    "syrian",
    "cuba",
    "venezuela",
    "afghanistan",
    "myanmar",
    "burma",
    "yemen",
];

/// Additional non-country Cloudflare trace codes (Tor `T1`, unknown `XX`, anonymous proxy `A1`,
/// satellite `A2`) and Anthropic-unsupported regions rejected in addition to `BLOCKED_CLAUDE_REGIONS`.
const EXTRA_UNSUPPORTED_REGIONS: &[&str] = &["T1", "XX", "A1", "A2", "O1"];

fn contains_token_phrase(haystack: &str, phrase: &str) -> bool {
    let h = haystack.as_bytes();
    let p = phrase.as_bytes();
    if p.is_empty() || h.len() < p.len() {
        return false;
    }
    let is_word = |b: u8| b.is_ascii_alphanumeric();
    let mut start = 0;
    while let Some(rel) = haystack[start..].find(phrase) {
        let idx = start + rel;
        let end = idx + p.len();
        let left_ok = idx == 0 || !is_word(h[idx - 1]);
        let right_ok = end == h.len() || !is_word(h[end]);
        if left_ok && right_ok {
            return true;
        }
        start = idx + 1;
    }
    false
}

pub(crate) fn is_dns_leaked(geo: &str) -> bool {
    let lower = geo.to_lowercase();
    LEAKED_DNS_KEYWORDS
        .iter()
        .any(|k| contains_token_phrase(&lower, k))
}

pub fn is_region_supported(country_code: &str) -> bool {
    let upper = country_code.trim().to_ascii_uppercase();
    upper.len() == 2
        && upper.bytes().all(|b| b.is_ascii_uppercase())
        && !BLOCKED_CLAUDE_REGIONS.contains(&upper.as_str())
        && !EXTRA_UNSUPPORTED_REGIONS.contains(&upper.as_str())
}

/// Both Proxy AND TUN DNS channels must return resolver geography before claiming zero DNS leaks.
pub(crate) fn is_dns_verified(dns_proxy: &DnsProbeInfo, dns_tun: &DnsProbeInfo) -> bool {
    let proxy_ok = dns_proxy
        .geo
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let tun_ok = dns_tun
        .geo
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    proxy_ok && tun_ok
}

pub(crate) fn normalize_timezone(tz: &str) -> &str {
    match tz.trim() {
        "US/Pacific" | "PST8PDT" | "America/Vancouver" => "America/Los_Angeles",
        "US/Eastern" | "EST5EDT" | "US/East-Indiana" | "US/Michigan"
        | "America/Detroit" | "America/Indiana/Indianapolis" | "America/Toronto"
        | "America/Montreal" | "America/Kentucky/Louisville" => "America/New_York",
        "US/Central" | "CST6CDT" | "America/Winnipeg" | "America/Indiana/Knox" => "America/Chicago",
        "US/Mountain" | "MST7MDT" | "America/Edmonton" | "America/Boise" => "America/Denver",
        "US/Arizona" => "America/Phoenix",
        "US/Alaska" => "America/Anchorage",
        "US/Hawaii" => "Pacific/Honolulu",
        "Asia/Calcutta" => "Asia/Kolkata",
        "Asia/Saigon" => "Asia/Ho_Chi_Minh",
        "Asia/Katmandu" => "Asia/Kathmandu",
        "Asia/Rangoon" => "Asia/Yangon",
        "Asia/Ulan_Bator" => "Asia/Ulaanbaatar",
        "Asia/Dacca" => "Asia/Dhaka",
        "Asia/Thimbu" => "Asia/Thimphu",
        "Atlantic/Faeroe" => "Atlantic/Faroe",
        "America/Godthab" => "America/Nuuk",
        "America/Buenos_Aires" => "America/Argentina/Buenos_Aires",
        "Asia/Chongqing" | "Asia/Harbin" | "Asia/Urumqi" | "PRC" => "Asia/Shanghai",
        "Hongkong" => "Asia/Hong_Kong",
        "Japan" => "Asia/Tokyo",
        "Singapore" => "Asia/Singapore",
        "ROK" => "Asia/Seoul",
        "ROC" => "Asia/Taipei",
        "GB" | "GB-Eire" | "Europe/Belfast" => "Europe/London",
        "Australia/ACT" | "Australia/NSW" | "Australia/Canberra" | "Australia/Melbourne" => "Australia/Sydney",
        "Europe/Kiev" => "Europe/Kyiv",
        "Etc/UTC" | "Etc/GMT" | "Etc/UCT" | "Etc/Universal" | "Etc/Zulu" | "GMT" | "UCT" | "Universal" => "UTC",
        other => other,
    }
}

pub(crate) fn timezones_match(ip_tz: Option<&str>, target_tz: &str) -> bool {
    ip_tz
        .map(|tz| normalize_timezone(tz) == normalize_timezone(target_tz))
        .unwrap_or(false)
}

pub(crate) struct PuritySignals<'a> {
    pub exit_ip: &'a str,
    pub expected_ip: &'a str,
    pub claude_edge_ip: &'a str,
    pub tun_ip: &'a str,
    pub country_code: &'a str,
    pub country: &'a str,
    pub city: &'a str,
    pub isp: &'a str,
    pub asn: &'a str,
    pub ip_type: &'a str,
    pub is_hosting: bool,
    pub is_proxy_or_vpn: bool,
    pub is_tor: bool,
    pub is_broadcast: bool,
    pub is_anycast: bool,
    pub is_blacklisted: bool,
    pub region_supported: bool,
    pub dual_channel_match: bool,
    pub claude_edge_match: bool,
    pub dns_proxy: &'a DnsProbeInfo,
    pub dns_tun: &'a DnsProbeInfo,
    pub dns_leak: bool,
    pub dns_ecs_leak: bool,
    pub ipv6_leak: bool,
    pub ipv6_exposed_ip: Option<&'a str>,
    pub scamalytics_score: Option<u64>,
    pub ippure_fraud_score: Option<u64>,
    pub proxycheck_risk: Option<u64>,
    pub ipquery_risk: Option<u64>,
    pub combined_fraud_score: Option<u64>,
    pub ip_timezone: Option<&'a str>,
    pub target_timezone: &'a str,
    pub timezone_aligned: bool,
    pub claude_warp: Option<&'a str>,
    pub geo_mismatch_detail: Option<&'a str>,
}

/// Number of third-party fraud engines that actually answered.
pub(crate) fn count_fraud_sources(scores: [Option<u64>; 4]) -> usize {
    scores.into_iter().flatten().count()
}

/// The ONE fraud-score penalty curve shared by desktop and mobile (capped at 35). An external
/// blacklist hit is already worth -25, so the fused score adds at most 12 on top of it.
pub(crate) fn fraud_penalty(fraud: u64, blacklisted: bool) -> i32 {
    let pen = match fraud {
        0..=15 => 0,
        16..=35 => (((fraud - 15) as f64) * 0.35).ceil() as i32,
        36..=60 => 7 + (((fraud - 35) as f64) * 0.55).round() as i32,
        _ => (21 + (((fraud - 60) as f64) * 0.35).round() as i32).min(35),
    };
    if blacklisted { pen.min(12) } else { pen }
}

pub(crate) fn fraud_severity(fraud: u64) -> &'static str {
    match fraud {
        0..=15 => "good",
        16..=60 => "warn",
        _ => "critical",
    }
}

/// Zero-fake coverage cap: with no fraud engine answering the grade is capped at B, with one at A.
pub(crate) fn apply_intel_coverage(score: &mut i32, factors: &mut Vec<RiskFactor>, sources: usize, blacklisted: bool, sources_note: &str) {
    if blacklisted || sources > 1 {
        return;
    }
    let (pen, cap, title, detail) = if sources == 0 {
        (12, 77, "风险情报源暂不可达", "四家第三方风控数据库均未返回结果，已限制评级上限以防误判".to_string())
    } else {
        (5, 85, "风险情报源覆盖偏低", if sources_note.is_empty() { "仅 1 家风控源返回结果，暂无法评为 S 级".to_string() } else { format!("仅 1 家风控源返回结果（{}），暂无法评为 S 级", sources_note) })
    };
    *score = (*score - pen).min(cap);
    factors.push(RiskFactor { severity: "warn".to_string(), title: title.to_string(), detail, penalty: -pen });
}

fn format_fraud_sources(s: &PuritySignals<'_>) -> String {
    let mut parts = Vec::with_capacity(4);
    if let Some(v) = s.scamalytics_score {
        parts.push(format!("Scamalytics: {}", v));
    }
    if let Some(v) = s.proxycheck_risk {
        parts.push(format!("ProxyCheck: {}", v));
    }
    if let Some(v) = s.ipquery_risk {
        parts.push(format!("IPQuery: {}", v));
    }
    if let Some(v) = s.ippure_fraud_score {
        parts.push(format!("IPPure: {}", v));
    }
    if parts.is_empty() {
        "暂无可用欺诈评分源".to_string()
    } else {
        parts.join(" | ")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitChannelState {
    VerifiedMatch,
    TunUnreachable,
    ClaudeEdgeUnreachable,
    BothUnreachable,
    ConfirmedMismatch,
}

/// Single source of truth for exit-channel verification shared by `purity_score` and `patrol`.
/// Distinguishes a single-channel timeout (`无法连通` while the other channel matches the bound
/// exit) from a confirmed IP drift/split-route so neither layer can falsely penalize or auto-kill.
pub fn classify_exit_channels(
    claude_edge_match: bool,
    dual_channel_match: bool,
    claude_edge_ip: &str,
    tun_ip: &str,
    expected_ip: &str,
) -> ExitChannelState {
    if claude_edge_match && dual_channel_match {
        return ExitChannelState::VerifiedMatch;
    }
    if claude_edge_ip == "无法连通" && tun_ip == "无法连通" {
        return ExitChannelState::BothUnreachable;
    }
    if claude_edge_match && !dual_channel_match && tun_ip == "无法连通" {
        return ExitChannelState::TunUnreachable;
    }
    let tun_matches_expected = tun_ip != "无法连通"
        && !tun_ip.is_empty()
        && (expected_ip.is_empty() || expected_ip == "未配置" || tun_ip == expected_ip);
    if !claude_edge_match && claude_edge_ip == "无法连通" && tun_matches_expected {
        return ExitChannelState::ClaudeEdgeUnreachable;
    }
    ExitChannelState::ConfirmedMismatch
}

pub(crate) fn evaluate_purity_score(s: &PuritySignals<'_>) -> (u8, String, String, Vec<RiskFactor>) {
    let mut score: i32 = 100;
    let mut factors: Vec<RiskFactor> = Vec::new();

    if !s.region_supported {
        score -= 60;
        factors.push(RiskFactor {
            severity: "critical".to_string(),
            title: "不支持地区红线".to_string(),
            detail: format!("当前出口地区 {} 位于 Anthropic 封禁区，严禁访问", s.country_code),
            penalty: -60,
        });
    } else {
        factors.push(RiskFactor {
            severity: "good".to_string(),
            title: "Claude 合规地区".to_string(),
            detail: format!("{} · {} ({})", s.country, s.city, s.country_code),
            penalty: 0,
        });
    }

    match classify_exit_channels(
        s.claude_edge_match,
        s.dual_channel_match,
        s.claude_edge_ip,
        s.tun_ip,
        s.expected_ip,
    ) {
        ExitChannelState::TunUnreachable => {
            score = (score - 12).min(85);
            factors.push(RiskFactor {
                severity: "warn".to_string(),
                title: "系统全局通道暂未连通".to_string(),
                detail: format!(
                    "Claude 代理出口 {} 与设定一致，但系统直连/TUN 通道未回应，请检查代理软件 TUN 模式或稍后复检",
                    s.claude_edge_ip
                ),
                penalty: -12,
            });
        }
        ExitChannelState::ClaudeEdgeUnreachable => {
            score = (score - 12).min(85);
            factors.push(RiskFactor {
                severity: "warn".to_string(),
                title: "Claude 边缘通道暂未连通".to_string(),
                detail: format!(
                    "系统全局出口 {} 与设定一致，但代理访问 Claude 边缘节点暂未回应，请检查节点连通性或稍后复检",
                    s.tun_ip
                ),
                penalty: -12,
            });
        }
        ExitChannelState::BothUnreachable | ExitChannelState::ConfirmedMismatch => {
            score -= 40;
            factors.push(RiskFactor {
                severity: "critical".to_string(),
                title: "出口 IP 与设定不一致".to_string(),
                detail: format!(
                    "Claude 看到的出口 {} · 系统网络出口 {} · 设定出口 {}",
                    s.claude_edge_ip, s.tun_ip, s.expected_ip
                ),
                penalty: -40,
            });
        }
        ExitChannelState::VerifiedMatch => {
            factors.push(RiskFactor {
                severity: "good".to_string(),
                title: "出口与设定一致".to_string(),
                detail: format!("代理、系统网络和 Claude 看到的都是同一个出口 {}", s.exit_ip),
                penalty: 0,
            });
        }
    }

    let dns_verified = is_dns_verified(s.dns_proxy, s.dns_tun);

    if s.dns_leak || s.dns_ecs_leak {
        score -= 35;
        let resolver_geo_leaked = |d: &DnsProbeInfo| -> bool {
            d.geo
                .as_deref()
                .map(|g| g.split("[ECS:").next().unwrap_or(g))
                .map(is_dns_leaked)
                .unwrap_or(false)
        };
        let title = if s.dns_ecs_leak && !resolver_geo_leaked(s.dns_proxy) && !resolver_geo_leaked(s.dns_tun) {
            "检测到 EDNS 子网 (ECS) 泄露"
        } else {
            "检测到 DNS 地区泄露"
        };
        factors.push(RiskFactor {
            severity: "critical".to_string(),
            title: title.to_string(),
            detail: format!(
                "代理通道解析位置: {} · 系统通道解析位置: {}",
                s.dns_proxy.geo.as_deref().unwrap_or("未知"),
                s.dns_tun.geo.as_deref().unwrap_or("未知")
            ),
            penalty: -35,
        });
    } else if !dns_verified {
        score -= 5;
        factors.push(RiskFactor {
            severity: "warn".to_string(),
            title: "DNS 泄露检测未完成".to_string(),
            detail: "DNS 检测服务暂时没有回应，还不能确认域名解析在哪里完成，请稍后重新体检".to_string(),
            penalty: -5,
        });
    } else {
        factors.push(RiskFactor {
            severity: "good".to_string(),
            title: "没有 DNS 泄露".to_string(),
            detail: format!(
                "域名解析位置: {}",
                s.dns_tun
                    .geo
                    .as_deref()
                    .or(s.dns_proxy.geo.as_deref())
                    .or(s.dns_tun.ip.as_deref())
                    .or(s.dns_proxy.ip.as_deref())
                    .unwrap_or("海外加密 DNS")
            ),
            penalty: 0,
        });
    }

    if s.ipv6_leak {
        score -= 25;
        factors.push(RiskFactor {
            severity: "critical".to_string(),
            title: "检测到原生 IPv6 绕过泄露".to_string(),
            detail: format!(
                "直连暴露 IPv6: {}，建议关闭系统或 Clash IPv6",
                s.ipv6_exposed_ip.unwrap_or("unknown")
            ),
            penalty: -25,
        });
    } else {
        factors.push(RiskFactor {
            severity: "good".to_string(),
            title: "没有 IPv6 泄露".to_string(),
            detail: "没有发现能绕过代理直连的 IPv6 出口".to_string(),
            penalty: 0,
        });
    }

    if s.is_tor {
        score -= 50;
        factors.push(RiskFactor {
            severity: "critical".to_string(),
            title: "Tor 匿名出口".to_string(),
            detail: "Tor 节点将被 Claude 直接拦截或秒封".to_string(),
            penalty: -50,
        });
    } else if s.is_proxy_or_vpn {
        score -= 25;
        factors.push(RiskFactor {
            severity: "warn".to_string(),
            title: "命中公共代理 / VPN / 中继库".to_string(),
            detail: format!("{} ({}) 被风控库标记为代理/VPN/Relay", s.asn, s.isp),
            penalty: -25,
        });
    } else if s.is_hosting {
        score -= 20;
        factors.push(RiskFactor {
            severity: "warn".to_string(),
            title: "数据中心 / 机房 IP".to_string(),
            detail: format!("{} ({}) 属于云机房 ASN，建议升级原生 ISP/住宅 IP", s.asn, s.isp),
            penalty: -20,
        });
    } else {
        factors.push(RiskFactor {
            severity: "good".to_string(),
            title: format!("{} · {}", s.ip_type, s.asn),
            detail: format!("运营商: {}（非机房/非公开代理）", s.isp),
            penalty: 0,
        });
    }

    if s.is_blacklisted {
        score -= 25;
        factors.push(RiskFactor {
            severity: "critical".to_string(),
            title: "命中外部威胁黑名单".to_string(),
            detail: "该出口 IP 被 FireHOL/Spamhaus 等外部恶意黑名单收录，极易触发封控".to_string(),
            penalty: -25,
        });
    }

    if s.is_broadcast || s.is_anycast {
        score -= 8;
        let (title, detail) = if s.is_anycast {
            (
                "Anycast 任播路由特征",
                "IP 为全球任播共享段，出口归属不稳定，纯净度低于本地单播原生 IP",
            )
        } else {
            (
                "广播 IP 特征",
                "IP 属于跨区广播段，纯净度略低于本地原生 IP",
            )
        };
        factors.push(RiskFactor {
            severity: "warn".to_string(),
            title: title.to_string(),
            detail: detail.to_string(),
            penalty: -8,
        });
    }

    if let Some(geo_note) = s.geo_mismatch_detail {
        score -= 6;
        factors.push(RiskFactor {
            severity: "warn".to_string(),
            title: "多源归属地存在分歧".to_string(),
            detail: geo_note.to_string(),
            penalty: -6,
        });
    }

    let fraud_sources_count = count_fraud_sources([s.scamalytics_score, s.proxycheck_risk, s.ipquery_risk, s.ippure_fraud_score]);
    if let Some(fraud) = s.combined_fraud_score {
        let pen = fraud_penalty(fraud, s.is_blacklisted);
        let title = match fraud {
            0..=15 => format!("多源欺诈风险极低: {}/100", fraud),
            16..=35 => format!("多源欺诈风险偏低: {}/100", fraud),
            36..=60 => format!("多源欺诈风险偏高: {}/100", fraud),
            _ => format!("多源欺诈高危预警: {}/100", fraud),
        };
        score -= pen;
        factors.push(RiskFactor { severity: fraud_severity(fraud).to_string(), title, detail: format_fraud_sources(s), penalty: -pen });
    }
    apply_intel_coverage(&mut score, &mut factors, fraud_sources_count, s.is_blacklisted, &format_fraud_sources(s));

    if s.ip_timezone.is_none() {
        factors.push(RiskFactor {
            severity: "warn".to_string(),
            title: "出口时区待确认".to_string(),
            detail: format!("暂未获取到出口 IP 时区，当前注入时区 {}", s.target_timezone),
            penalty: 0,
        });
    } else if !s.timezone_aligned {
        score -= 10;
        let same_exit = !s.expected_ip.is_empty() && s.expected_ip != "未配置" && s.exit_ip == s.expected_ip;
        let ip_tz = s.ip_timezone.unwrap_or("未知");
        let detail = if same_exit {
            format!("配置时区 {} ≠ 出口多源核验时区 {}（出口 IP 未变，可一键重新对齐时区）", s.target_timezone, ip_tz)
        } else {
            format!("配置时区 {} ≠ 出口 IP 时区 {}", s.target_timezone, ip_tz)
        };
        factors.push(RiskFactor { severity: "warn".to_string(), title: "时区与出口 IP 不一致".to_string(), detail, penalty: -10 });
    } else {
        factors.push(RiskFactor {
            severity: "good".to_string(),
            title: "时区与出口一致".to_string(),
            detail: format!("设定时区 {} 与出口所在地一致", s.target_timezone),
            penalty: 0,
        });
    }

    if let Some(w) = s.claude_warp {
        if w != "off" && !w.is_empty() {
            score -= 10;
            factors.push(RiskFactor {
                severity: "warn".to_string(),
                title: "Cloudflare WARP 出口".to_string(),
                detail: format!("检测到 warp={}，共享出口易触发人机验证", w),
                penalty: -10,
            });
        }
    }

    let final_score = score.clamp(0, 100) as u8;
    // One scale for Mac and phone (core/src/risk_level.rs): same grades, labels and copy.
    let level = crate::risk_level::level_for(final_score);
    (final_score, level.grade, level.short, factors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_fraud_curve_and_coverage_cap_are_monotonic_and_honest() {
        let pens: Vec<i32> = [0, 15, 16, 35, 36, 60, 61, 100].iter().map(|&f| fraud_penalty(f, false)).collect();
        assert_eq!(pens, vec![0, 0, 1, 7, 8, 21, 21, 35]);
        assert!(pens.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(fraud_penalty(100, true), 12);
        assert_eq!((fraud_severity(15), fraud_severity(60), fraud_severity(61)), ("good", "warn", "critical"));
        let (mut score, mut f) = (100, Vec::new());
        apply_intel_coverage(&mut score, &mut f, 0, false, "");
        assert_eq!((score, f.len()), (77, 1));
        let (mut score, mut f) = (100, Vec::new());
        apply_intel_coverage(&mut score, &mut f, 2, false, "");
        assert_eq!((score, f.len()), (100, 0));
    }

    fn base_signals<'a>(dns: &'a DnsProbeInfo) -> PuritySignals<'a> {
        PuritySignals {
            exit_ip: "198.51.100.42",
            expected_ip: "198.51.100.42",
            claude_edge_ip: "198.51.100.42",
            tun_ip: "198.51.100.42",
            country_code: "US",
            country: "United States",
            city: "Los Angeles",
            isp: "NTT America, Inc.",
            asn: "AS2914",
            ip_type: "原生静态 ISP",
            is_hosting: false,
            is_proxy_or_vpn: false,
            is_tor: false,
            is_broadcast: false,
            is_anycast: false,
            is_blacklisted: false,
            region_supported: true,
            dual_channel_match: true,
            claude_edge_match: true,
            dns_proxy: dns,
            dns_tun: dns,
            dns_leak: false,
            dns_ecs_leak: false,
            ipv6_leak: false,
            ipv6_exposed_ip: None,
            scamalytics_score: Some(8),
            ippure_fraud_score: Some(33),
            proxycheck_risk: Some(0),
            ipquery_risk: Some(0),
            combined_fraud_score: Some(6),
            ip_timezone: Some("America/Los_Angeles"),
            target_timezone: "America/Los_Angeles",
            timezone_aligned: true,
            claude_warp: Some("off"),
            geo_mismatch_detail: None,
        }
    }

    #[test]
    fn timezone_aliases_and_dns_keywords_match_accurately() {
        assert!(timezones_match(Some("US/Pacific"), "America/Los_Angeles"));
        assert!(timezones_match(Some("PST8PDT"), "America/Los_Angeles"));
        assert!(timezones_match(Some("Japan"), "Asia/Tokyo"));
        assert!(timezones_match(Some("Etc/UTC"), "UTC"));
        assert!(timezones_match(Some("Asia/Saigon"), "Asia/Ho_Chi_Minh"));
        assert!(timezones_match(Some("Asia/Katmandu"), "Asia/Kathmandu"));
        assert!(timezones_match(Some("America/Detroit"), "America/New_York"));
        assert!(timezones_match(Some("America/Toronto"), "America/New_York"));
        assert!(!timezones_match(Some("Asia/Shanghai"), "America/Los_Angeles"));
        assert!(!timezones_match(None, "America/Los_Angeles"));
        assert!(is_dns_leaked("China Telecom Jiangsu"));
        assert!(is_dns_leaked("Russia - Rostelecom"));
        assert!(!is_dns_leaked("Cloudflare, Inc. Los Angeles"));
        assert!(!is_dns_leaked("Albania - Tirana Fiber"));
        assert!(!is_dns_leaked("United States - BrightCloud"));
        assert!(!is_region_supported("CN"));
        assert!(!is_region_supported("AF"));
        assert!(!is_region_supported("T1"));
        assert!(!is_region_supported("XX"));
        assert!(!is_region_supported("MM"));
        assert!(is_region_supported("US"));
    }

    #[test]
    fn purity_scoring_grades_s_a_b_c_f_deterministically() {
        let dns = DnsProbeInfo {
            ip: Some("1.1.1.1".into()),
            geo: Some("United States - Cloudflare, Inc.".into()),
            leaked: false,
        };
        let clean = base_signals(&dns);
        let (s_score, s_grade, _, s_factors) = evaluate_purity_score(&clean);
        assert_eq!(s_grade, "S");
        assert_eq!(s_score, 100);
        assert!(s_factors.iter().all(|f| !(f.severity == "good" && f.penalty < 0)));

        let mut hosting = base_signals(&dns);
        hosting.is_hosting = true;
        hosting.combined_fraud_score = Some(10);
        let (a_score, a_grade, _, _) = evaluate_purity_score(&hosting);
        assert_eq!(a_grade, "A");
        assert_eq!(a_score, 80);

        let mut medium = base_signals(&dns);
        medium.is_proxy_or_vpn = true;
        medium.timezone_aligned = false;
        let (b_score, b_grade, _, _) = evaluate_purity_score(&medium);
        assert_eq!(b_grade, "B");
        assert!((60..=77).contains(&b_score));

        let mut high = base_signals(&dns);
        high.dns_leak = true;
        high.is_hosting = true;
        let (c_score, c_grade, _, _) = evaluate_purity_score(&high);
        assert_eq!(c_grade, "C");
        assert!((40..=59).contains(&c_score));

        let mut blocked = base_signals(&dns);
        blocked.region_supported = false;
        blocked.dual_channel_match = false;
        let (f_score, f_grade, _, _) = evaluate_purity_score(&blocked);
        assert_eq!(f_grade, "F");
        assert_eq!(f_score, 0);

        let unknown_dns = DnsProbeInfo {
            ip: None,
            geo: None,
            leaked: false,
        };
        let mut unverified = base_signals(&unknown_dns);
        unverified.dns_proxy = &unknown_dns;
        unverified.dns_tun = &unknown_dns;
        let (_, _, _, factors) = evaluate_purity_score(&unverified);
        assert!(factors.iter().any(|f| f.severity == "warn" && f.title.contains("未完成")));

        // Partial DNS (only proxy verified, TUN missing) must NOT claim zero leaks
        let mut partial_dns = base_signals(&dns);
        partial_dns.dns_tun = &unknown_dns;
        let (_, _, _, pfactors) = evaluate_purity_score(&partial_dns);
        assert!(pfactors.iter().any(|f| f.severity == "warn" && f.title.contains("未完成")));

        // All fraud sources failing must NEVER score 100/S
        let mut no_intel = base_signals(&dns);
        no_intel.scamalytics_score = None;
        no_intel.proxycheck_risk = None;
        no_intel.ipquery_risk = None;
        no_intel.ippure_fraud_score = None;
        no_intel.combined_fraud_score = None;
        let (ni_score, ni_grade, _, _) = evaluate_purity_score(&no_intel);
        assert!(ni_score <= 77 && ni_grade != "S" && ni_grade != "A");

        // TUN probe unreachable while Claude proxy exit matches: warn (-12, capped below S),
        // NEVER falsely penalize -40 as "出口 IP 与设定不一致" and NEVER fake S/100.
        let mut tun_down = base_signals(&dns);
        tun_down.tun_ip = "无法连通";
        tun_down.dual_channel_match = false;
        let (td_score, td_grade, _, td_factors) = evaluate_purity_score(&tun_down);
        assert_eq!(td_score, 85);
        assert_eq!(td_grade, "A");
        assert!(td_factors.iter().any(|f| f.severity == "warn" && f.title == "系统全局通道暂未连通" && f.penalty == -12));
        assert!(td_factors.iter().all(|f| f.title != "出口 IP 与设定不一致"));

        // Confirmed TUN IP drift (different reachable IP) MUST still incur -40 critical penalty.
        let mut tun_drift = base_signals(&dns);
        tun_drift.tun_ip = "156.59.149.33";
        tun_drift.dual_channel_match = false;
        let (dr_score, dr_grade, _, dr_factors) = evaluate_purity_score(&tun_drift);
        assert_eq!(dr_score, 60);
        assert_eq!(dr_grade, "B");
        assert!(dr_factors.iter().any(|f| f.severity == "critical" && f.title == "出口 IP 与设定不一致" && f.penalty == -40));

        // Claude edge unreachable while TUN matches bound exit: warn (-12, capped at 85/A),
        // NEVER falsely penalize -40 as confirmed IP drift.
        let mut claude_down = base_signals(&dns);
        claude_down.claude_edge_ip = "无法连通";
        claude_down.claude_edge_match = false;
        claude_down.dual_channel_match = false;
        let (cd_score, cd_grade, _, cd_factors) = evaluate_purity_score(&claude_down);
        assert_eq!(cd_score, 85);
        assert_eq!(cd_grade, "A");
        assert!(cd_factors.iter().any(|f| f.severity == "warn" && f.title == "Claude 边缘通道暂未连通" && f.penalty == -12));
        assert!(cd_factors.iter().all(|f| f.title != "出口 IP 与设定不一致"));

        // Confirmed TUN drift while Claude edge is unreachable MUST still incur -40 critical.
        let mut claude_down_tun_drift = claude_down;
        claude_down_tun_drift.tun_ip = "156.59.149.33";
        let (ctd_score, _, _, ctd_factors) = evaluate_purity_score(&claude_down_tun_drift);
        assert_eq!(ctd_score, 60);
        assert!(ctd_factors.iter().any(|f| f.severity == "critical" && f.title == "出口 IP 与设定不一致" && f.penalty == -40));

        // Confirmed Claude drift while TUN is unreachable MUST still incur -40 critical.
        let mut claude_drift_tun_down = base_signals(&dns);
        claude_drift_tun_down.claude_edge_ip = "156.59.149.33";
        claude_drift_tun_down.claude_edge_match = false;
        claude_drift_tun_down.tun_ip = "无法连通";
        claude_drift_tun_down.dual_channel_match = false;
        let (cdt_score, _, _, cdt_factors) = evaluate_purity_score(&claude_drift_tun_down);
        assert_eq!(cdt_score, 60);
        assert!(cdt_factors.iter().any(|f| f.severity == "critical" && f.title == "出口 IP 与设定不一致" && f.penalty == -40));
    }

    #[test]
    fn classify_exit_channels_truth_table_is_symmetric_and_strict() {
        let e = "192.220.61.94";
        let x = "156.59.149.33";
        let u = "无法连通";
        assert_eq!(classify_exit_channels(true, true, e, e, e), ExitChannelState::VerifiedMatch);
        assert_eq!(classify_exit_channels(true, false, e, u, e), ExitChannelState::TunUnreachable);
        assert_eq!(classify_exit_channels(false, false, u, e, e), ExitChannelState::ClaudeEdgeUnreachable);
        assert_eq!(classify_exit_channels(false, false, u, e, ""), ExitChannelState::ClaudeEdgeUnreachable);
        assert_eq!(classify_exit_channels(false, false, u, e, "未配置"), ExitChannelState::ClaudeEdgeUnreachable);
        assert_eq!(classify_exit_channels(false, false, u, u, e), ExitChannelState::BothUnreachable);
        assert_eq!(classify_exit_channels(false, false, x, e, e), ExitChannelState::ConfirmedMismatch);
        assert_eq!(classify_exit_channels(true, false, e, x, e), ExitChannelState::ConfirmedMismatch);
        assert_eq!(classify_exit_channels(false, false, x, x, e), ExitChannelState::ConfirmedMismatch);
        assert_eq!(classify_exit_channels(false, false, u, x, e), ExitChannelState::ConfirmedMismatch);
        assert_eq!(classify_exit_channels(false, false, x, u, e), ExitChannelState::ConfirmedMismatch);
        assert_eq!(classify_exit_channels(true, false, e, x, ""), ExitChannelState::ConfirmedMismatch);
    }
}
