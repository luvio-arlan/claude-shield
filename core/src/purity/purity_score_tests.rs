#[cfg(test)]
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
        api_exit: ApiExit::Verified,
        system_canary_ip: None,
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
        ipv6_rules_verified: false,
        ipv6_route_risk: false,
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

    assert!(s_factors.iter().any(|f| f.title == "IPv6 隔离未核验" && f.severity == "warn"));
    let mut route = base_signals(&dns);
    route.ipv6_route_risk = true;
    assert!(evaluate_purity_score(&route).3.iter().any(|f| f.title.contains("公网 IPv6") && f.severity == "critical"));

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
    let (partial_score, _, _, pfactors) = evaluate_purity_score(&partial_dns);
    assert!(partial_score <= 77);
    for incomplete in [
        DnsProbeInfo { ip: None, ..dns.clone() },
        DnsProbeInfo { ip: Some("127.0.0.1".into()), ..dns.clone() },
        DnsProbeInfo { geo: Some("unknown - test".into()), ..dns.clone() },
    ] {
        assert!(!is_dns_verified(&dns, &incomplete));
        assert!(!is_dns_verified(&incomplete, &dns));
    }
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

#[test]
fn service_timeout_is_not_drift_and_transit_is_not_a_penalty() {
    let dns = DnsProbeInfo { geo: Some("US".into()), ip: Some("1.1.1.1".into()), leaked: false };
    let mut s = base_signals(&dns);
    s.system_canary_ip = Some("192.0.2.2");
    assert_eq!(evaluate_purity_score(&s).0, 100);
    s.api_exit = ApiExit::Unverified;
    let (score, _, _, factors) = evaluate_purity_score(&s);
    assert_eq!(score, 85);
    assert!(factors.iter().any(|f| f.title.contains("API") && f.severity == "warn"));
    s.api_exit = ApiExit::Mismatch("192.0.2.3");
    let (score, _, _, factors) = evaluate_purity_score(&s);
    assert_eq!(score, 60);
    assert!(factors.iter().any(|f| f.severity == "critical" && f.detail.contains("192.0.2.3")));
}

#[test]
fn only_distinct_valid_system_exits_add_a_factor() {
    let dns = DnsProbeInfo { geo: Some("US".into()), ip: Some("1.1.1.1".into()), leaked: false };
    let mut s = base_signals(&dns);
    let factors = |s: &PuritySignals<'_>| evaluate_purity_score(s).3;
    let baseline = factors(&s).len();
    for ip in [s.tun_ip, "", "不可达"] {
        s.system_canary_ip = Some(ip);
        assert_eq!(factors(&s).len(), baseline);
    }
    s.system_canary_ip = Some("192.0.2.2");
    let result = factors(&s);
    assert_eq!(result.len(), baseline + 1);
    let diff = result.iter().find(|f| f.detail.contains("192.0.2.2")).unwrap();
    assert!(diff.detail.contains(s.tun_ip));
    assert_eq!(diff.penalty, 0);
    s.tun_ip = "不可达";
    s.dual_channel_match = false;
    assert!(!factors(&s).iter().any(|f| f.detail.contains("192.0.2.2")));
    s.tun_ip = "2001:db8::1";
    s.system_canary_ip = Some("2001:0db8::1");
    assert!(!factors(&s).iter().any(|f| f.detail.contains("2001:0db8::1")));
}
