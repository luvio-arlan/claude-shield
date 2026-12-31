use crate::config::ShieldConfig;
use crate::guard::{
    audit_local_defenses, hide_original_claude_app,
    send_macos_notification, LocalDefenseAudit,
};
use crate::purity::{run_purity_audit, PurityReport};
use crate::purity_score::{classify_exit_channels, ApiExit, ExitChannelState};
use chrono::Local;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatrolReport {
    pub timestamp: String,
    pub passed: bool,
    pub purity_score: u8,
    pub grade: String,
    pub alerts: Vec<String>,
    pub auto_healed: Vec<String>,
    pub purity: PurityReport,
    pub defenses: LocalDefenseAudit,
    /// `passed` | `attention` | `offline` (the network could not be measured at all — e.g. the Mac
    /// was asleep — so nothing was judged and nothing was killed).
    #[serde(default)]
    pub status: String,
    /// Unix seconds when the run started (`timestamp` is local wall time, which depends on `TZ`).
    #[serde(default)]
    pub unix_ts: i64,
}

/// Scheduled patrol retries while the network is unmeasurable (asleep / proxy not up yet).
const OFFLINE_RETRY_EVERY: std::time::Duration = std::time::Duration::from_secs(60);
const OFFLINE_RETRIES: u32 = 15;
/// Short settle retries when a scheduled patrol catches the Mac half-awake (proxy up, TUN settling).
const HALF_AWAKE_RETRY_EVERY: std::time::Duration = std::time::Duration::from_secs(10);
const HALF_AWAKE_RETRIES: u32 = 2;
const OFFLINE_NOTE: &str = "巡检时连不上网络（电脑在睡眠或代理没开），这次没有检测，也没有做任何处理";

/// The audit reached nothing (fallback report): every network field is unknown, not bad.
pub fn network_unmeasured(p: &PurityReport) -> bool {
    p.exit_ip == "无法连通" && p.claude_edge_ip == "无法连通"
}

fn exit_state(p: &PurityReport, expected_ip: &str) -> ExitChannelState {
    classify_exit_channels(
        p.claude_edge_match,
        p.dual_channel_match,
        &p.claude_edge_ip,
        &p.tun_ip,
        expected_ip,
    )
}

/// True only when a reachable channel observed an IP different from the bound exit (or proxy
/// and TUN disagreed on reachable IPs). A single timed-out channel (`无法连通`) while the other
/// channel matches the bound exit is unverified, never a confirmed IP drift.
pub fn has_confirmed_exit_mismatch(p: &PurityReport) -> bool {
    exit_state(p, &p.expected_ip) == ExitChannelState::ConfirmedMismatch
        || matches!(ApiExit::classify(p.api_edge.as_ref(), &p.exit_ip), ApiExit::Mismatch(_))
}

/// True when the 0ms gate was already closed either when the patrol began or when it ended
/// (for instance, the Mac woke up and reopened the gate mid-audit).
pub fn patrol_gate_was_closed(
    gate_enabled: bool,
    pre: &LocalDefenseAudit,
    post: &LocalDefenseAudit,
) -> bool {
    gate_enabled
        && ((pre.gate_running && pre.gate_mode != "open")
            || (post.gate_running && post.gate_mode != "open"))
}

/// True when a patrol caught a single-channel settle/timeout: one channel matched the bound exit,
/// while the other channel was still settling (`无法连通`).
pub fn is_half_awake_patrol(report: &PatrolReport) -> bool {
    !network_unmeasured(&report.purity)
        && matches!(
            exit_state(&report.purity, &report.purity.expected_ip),
            ExitChannelState::TunUnreachable | ExitChannelState::ClaudeEdgeUnreachable
        )
}

pub async fn run_daily_patrol(cfg: &ShieldConfig, notify: bool, auto_kill: bool) -> PatrolReport {
    let report = audit_once(cfg, auto_kill).await;
    let (c, r) = (cfg.clone(), report.clone());
    let _ = tokio::task::spawn_blocking(move || persist(&c, &r, notify)).await;
    report
}

async fn reload_and_audit(home_dir: &std::path::Path, auto_kill: bool) -> (ShieldConfig, PatrolReport) {
    let cur_cfg = ShieldConfig::from_home(home_dir.to_path_buf());
    let report = audit_once(&cur_cfg, auto_kill).await;
    (cur_cfg, report)
}

pub async fn run_scheduled_patrol(cfg: &ShieldConfig, notify: bool, auto_kill: bool) -> PatrolReport {
    let lock_path = cfg.config_dir.join("patrol.lock");
    let lock_result = tokio::task::spawn_blocking(move || {
        let Ok(f) = crate::platform::open_private_lock(&lock_path) else {
            return Ok(None);
        };
        match f.try_lock() {
            Ok(()) => Ok(Some(f)),
            Err(std::fs::TryLockError::WouldBlock) => Err(()),
            Err(_) => Ok(None),
        }
    })
    .await;
    let _patrol_lock = match lock_result {
        Ok(Ok(guard)) => guard,
        Ok(Err(())) => {
            let now = Local::now();
            let ts = now.format("%Y-%m-%d %H:%M:%S").to_string();
            return PatrolReport {
                timestamp: ts.clone(),
                passed: true,
                status: "offline".to_string(),
                purity_score: 0,
                grade: "?".to_string(),
                alerts: Vec::new(),
                auto_healed: Vec::new(),
                purity: crate::purity::fallback_error_report(cfg, ts),
                defenses: audit_local_defenses(cfg),
                unix_ts: now.timestamp(),
            };
        }
        Err(_) => None,
    };
    let (mut cur_cfg, mut report) = reload_and_audit(&cfg.home_dir, auto_kill).await;
    for _ in 0..OFFLINE_RETRIES {
        if report.status != "offline" {
            break;
        }
        tokio::time::sleep(OFFLINE_RETRY_EVERY).await;
        (cur_cfg, report) = reload_and_audit(&cfg.home_dir, auto_kill).await;
    }
    for _ in 0..HALF_AWAKE_RETRIES {
        if !is_half_awake_patrol(&report) {
            break;
        }
        tokio::time::sleep(HALF_AWAKE_RETRY_EVERY).await;
        (cur_cfg, report) = reload_and_audit(&cfg.home_dir, auto_kill).await;
    }
    let (c, r) = (cur_cfg, report.clone());
    let _ = tokio::task::spawn_blocking(move || persist(&c, &r, notify)).await;
    report
}

/// Network findings only from what was actually MEASURED (unknown is never reported as bad).
pub fn network_alerts(purity: &PurityReport, expected_ip: &str) -> Vec<String> {
    let mut alerts = Vec::new();
    let country_known = purity.country_code.len() == 2 && purity.country_code != "??";
    if country_known && !purity.region_supported {
        alerts.push(format!("出口在 {}，该地区不在服务支持列表内（不可用地区）", purity.country_code));
    } else if !country_known {
        alerts.push("没能确认出口所在的国家或地区".to_string());
    }
    let effective_expected = if expected_ip.is_empty() {
        purity.expected_ip.as_str()
    } else {
        expected_ip
    };
    match exit_state(purity, effective_expected) {
        ExitChannelState::VerifiedMatch => match ApiExit::classify(purity.api_edge.as_ref(), &purity.exit_ip) {
            ApiExit::Verified => {}
            ApiExit::Unverified => alerts.push("未能核验 Claude API 出口或地区，请稍后复测".into()),
            ApiExit::Mismatch(ip) => alerts.push(format!("Claude API 出口 {ip} 与网页出口 {} 不一致", purity.exit_ip)),
        },
        ExitChannelState::BothUnreachable => {}
        ExitChannelState::ConfirmedMismatch => {
            alerts.push(format!(
                "出口 IP 和绑定的不一致（Claude 看到 {} / 系统全局 {} / 应该是 {}）",
                purity.claude_edge_ip, purity.tun_ip, effective_expected
            ));
        }
        ExitChannelState::TunUnreachable => {
            alerts.push("系统全局（TUN）通道暂时无法连通，未能核验全局出口".to_string());
        }
        ExitChannelState::ClaudeEdgeUnreachable => {
            alerts.push("代理访问 Claude 边缘节点暂时无法连通，未能核验 Claude 出口".to_string());
        }
    }
    if purity.dns_ecs_leak {
        alerts.push("域名解析暴露了你的真实地区（EDNS ECS 泄露）".to_string());
    } else if purity.dns_leak {
        alerts.push("域名解析走到了高风险地区的运营商（DNS 泄露）".to_string());
    } else if !purity.dns_verified() {
        alerts.push("DNS 泄露检测没有完成，结果暂时无法确认".to_string());
    }
    if purity.ipv6_route_risk {
        alerts.push("存在公网 IPv6 路由，防火墙隔离未核验".into());
    }
    if purity.ipv6_leak {
        alerts.push(format!(
            "检测到原生 IPv6 泄露（{}）",
            purity.ipv6_exposed_ip.as_deref().unwrap_or("未知地址")
        ));
    }
    if purity.is_tor {
        alerts.push("出口是 Tor 匿名节点（高风险匿名出口）".to_string());
    }
    if purity.is_blacklisted {
        alerts.push("出口 IP 在外部威胁黑名单里（风控风险很高）".to_string());
    }
    if purity.combined_fraud_score.is_some() && purity.purity_score < 70 {
        alerts.push(format!("IP 纯净度偏低：{} 分（{} 级 · {}）", purity.purity_score, purity.grade, purity.ip_type));
    }
    if let Some(ip_tz) = purity.ip_timezone.as_deref().filter(|_| !purity.timezone_aligned) {
        alerts.push(format!("Claude 里用的时区 {} 和出口 IP 所在时区 {} 不一致", purity.target_timezone, ip_tz));
    }
    alerts
}

fn same_patrol_route(before: &ShieldConfig, after: &ShieldConfig) -> bool {
    before.expected_ip == after.expected_ip
        && before.proxy_port == after.proxy_port
        && before.gate_enabled == after.gate_enabled
        && (!before.gate_enabled || before.gate_port == after.gate_port)
}

async fn stop_audited_desktop(pids: &[String]) -> bool {
    let audited = pids.to_vec();
    tokio::task::spawn_blocking(move || crate::proc_audit::kill_live_claude_pids(&audited))
        .await.is_ok_and(|count| count > 0)
}

async fn audit_once(cfg: &ShieldConfig, auto_kill: bool) -> PatrolReport {
    let started = Local::now();
    let timestamp = started.format("%Y-%m-%d %H:%M:%S").to_string();
    let mut alerts: Vec<String> = Vec::new();
    let mut auto_healed: Vec<String> = Vec::new();

    let cfg_pre = cfg.clone();
    let pre_defenses = tokio::task::spawn_blocking(move || audit_local_defenses(&cfg_pre))
        .await
        .unwrap_or_else(|_| audit_local_defenses(cfg));
    if cfg.hide_original && pre_defenses.original_app_exposed {
        let cfg_hide = cfg.clone();
        let actions = tokio::task::spawn_blocking(move || hide_original_claude_app(&cfg_hide))
            .await
            .unwrap_or_default();
        auto_healed.extend(actions);
    }

    let observed_at = crate::exit_lease::current_unix_ms();
    let purity = run_purity_audit(cfg).await;
    // A space or proxy switch during the network audit can change the required local
    // port. Audit live processes against the current route, never the old binding.
    let audit_current = |home| {
        let post = ShieldConfig::from_home(home);
        let defenses = audit_local_defenses(&post);
        (post, defenses)
    };
    let home = cfg.home_dir.clone();
    let (route_current, defenses) = tokio::task::spawn_blocking(move || audit_current(home))
        .await
        .unwrap_or_else(|_| audit_current(cfg.home_dir.clone()));
    let offline = network_unmeasured(&purity);
    if !offline {
        alerts.extend(network_alerts(&purity, &route_current.expected_ip));
    }
    if route_current.gate_enabled && !defenses.gate_running {
        alerts.push("0ms 本地保护闸门当前未运行，进程断流保护处于未就绪状态".to_string());
    }
    if !defenses.oauth_locked {
        alerts.push("登录弹窗拦截没有就绪".to_string());
    }
    if !defenses.sandbox_enabled {
        alerts.push("Claude Code 的沙盒（~/.claude/settings.json）没有开启".to_string());
    }
    if !defenses.telemetry_disabled {
        alerts.push("Claude Code 的去遥测设置没有完全生效".to_string());
    }

    let switch_active = crate::space_switch::load_inflight(&route_current).is_some()
        || crate::node_switch_exec::load_inflight(&route_current).is_some()
        || crate::space_exit::probe_in_progress(&route_current)
        || crate::space_purify_exec::load_inflight(&route_current).is_some();

    let desktop_unprotected = !defenses.desktop_pids.is_empty()
        && (!defenses.desktop_proxy_bound
            || !defenses.desktop_bypass_locked
            || !defenses.desktop_quic_disabled
            || !defenses.desktop_webrtc_locked);
    let mut desktop_killed = false;

    if desktop_unprotected {
        alerts.push("发现未绑定硬代理或未封闭 Bypass/QUIC/WebRTC 的 Claude 桌面版进程！".to_string());
        if auto_kill && !switch_active && stop_audited_desktop(&defenses.desktop_pids).await {
            desktop_killed = true;
            auto_healed.push("已自动急停未受保护的 Claude 桌面版进程".to_string());
        }
    }
    if !defenses.unprotected_cli_pids.is_empty() {
        let summary = if defenses.unprotected_cli_details.is_empty() {
            format!("{:?}", defenses.unprotected_cli_pids)
        } else {
            defenses.unprotected_cli_details.join("、")
        };
        alerts.push(format!(
            "发现未受代理保护的 Claude Code 终端进程: {}",
            summary
        ));
        if auto_kill && !switch_active {
            let pids = defenses.unprotected_cli_pids.clone();
            let killed = tokio::task::spawn_blocking(move || crate::proc_audit::kill_live_claude_pids(&pids))
                .await
                .unwrap_or(0);
            if killed > 0 {
                auto_healed.push(format!(
                    "已自动终止 {} 个未受保护的 Claude Code 进程（{}）",
                    killed, summary
                ));
            }
        }
    }

    alerts.extend(defenses.usage.findings.iter().map(|f| f.title.to_owned()));
    let ai_driven = defenses.usage.orchestrated_pids();
    if auto_kill && defenses.usage.strict && !ai_driven.is_empty() {
        let cfg_blk = route_current.clone();
        let killed = tokio::task::spawn_blocking(move || crate::usage_guard::block_orchestrated(&cfg_blk, &ai_driven))
            .await
            .unwrap_or(0);
        if killed > 0 {
            auto_healed.push(format!("已按严格模式结束 {} 个由其他程序驱动的 Claude 后台调用", killed));
        }
    }

    let gate_closed = patrol_gate_was_closed(route_current.gate_enabled, &pre_defenses, &defenses);
    let direct_leak_bypass = !offline
        && !defenses.pf_guard_configured
        && (purity.dns_leak || purity.dns_ecs_leak || purity.ipv6_leak);
    let critical_network_breach = !offline
        && ((!gate_closed
            && (has_confirmed_exit_mismatch(&purity)
                || (!purity.region_supported && purity.country_code.len() == 2 && purity.country_code != "??")
                || purity.dns_leak
                || purity.dns_ecs_leak
                || purity.ipv6_leak
                || purity.is_tor
                || purity.is_blacklisted))
            || direct_leak_bypass);

    if auto_kill && critical_network_breach && !switch_active && same_patrol_route(cfg, &route_current) {
        // Recheck after local enforcement: different proxies can share the same exit IP.
        let home_dir = cfg.home_dir.clone();
        let fresh = tokio::task::spawn_blocking(move || ShieldConfig::from_home(home_dir)).await;
        if fresh.is_ok_and(|current| same_patrol_route(cfg, &current))
            && !crate::exit_lease::is_timestamp_revoked(&route_current, observed_at) {
            if !desktop_killed && !defenses.desktop_pids.is_empty() && stop_audited_desktop(&defenses.desktop_pids).await {
                auto_healed.push("巡检发现出口/防泄露高危异常，已自动急停 Claude 桌面版防裸连".to_string());
            }
            if !defenses.active_cli_pids.is_empty() {
                let pids = defenses.active_cli_pids.clone();
                let killed = tokio::task::spawn_blocking(move || crate::proc_audit::kill_live_claude_pids(&pids))
                    .await
                    .unwrap_or(0);
                if killed > 0 {
                    auto_healed.push(format!(
                        "巡检发现出口/防泄露高危异常，已自动终止 {} 个运行中的 Claude Code 进程",
                        killed
                    ));
                }
            }
        }
    }

    let passed = alerts.is_empty() && !offline;
    let status = if offline && alerts.is_empty() {
        "offline"
    } else if passed {
        "passed"
    } else {
        "attention"
    };
    if offline {
        alerts.insert(0, OFFLINE_NOTE.to_string());
    }

    PatrolReport {
        timestamp,
        passed,
        purity_score: purity.purity_score,
        grade: purity.grade.clone(),
        alerts,
        auto_healed,
        purity,
        defenses,
        status: status.to_string(),
        unix_ts: started.timestamp(),
    }
}

/// Coarse timeline token: `passed`, `offline`, or `alerts:N` (N = real findings only).
pub fn patrol_event_detail(r: &PatrolReport) -> String {
    match r.status.as_str() {
        "passed" => "passed".to_string(),
        "offline" => "offline".to_string(),
        _ => format!("alerts:{}", r.alerts.iter().filter(|a| a.as_str() != OFFLINE_NOTE).count()),
    }
}

#[cfg(target_os = "macos")]
fn handoff_native_patrol_notification(
    cfg: &ShieldConfig,
    unix_ts: i64,
    title: &str,
    body: &str,
    sound: Option<&str>,
) -> bool {
    if !crate::aegis_install::is_real_home(cfg) {
        return false;
    }
    let ready = std::fs::read_to_string(cfg.config_dir.join("native_notify_ready"))
        .map(|s| s.trim() == "1")
        .unwrap_or(false);
    if !ready {
        return false;
    }
    let app_running = crate::proc_audit::is_named_process_running("ClaudeShield");
    if !app_running {
        return false;
    }
    let payload = serde_json::json!({
        "unix_ts": unix_ts,
        "title": title,
        "body": body,
        "sound": sound,
    });
    let Ok(bytes) = serde_json::to_vec(&payload) else {
        return false;
    };
    crate::fs_atomic::write_atomic(&cfg.config_dir.join("pending_patrol_notify.json"), &bytes, 0o600).is_ok()
}

#[cfg(not(target_os = "macos"))]
fn handoff_native_patrol_notification(
    _cfg: &ShieldConfig,
    _unix_ts: i64,
    _title: &str,
    _body: &str,
    _sound: Option<&str>,
) -> bool {
    false
}

fn persist(cfg: &ShieldConfig, report: &PatrolReport, notify: bool) {
    cfg.write_cache_json("last_patrol.json", report);
    cfg.append_jsonl_capped("patrol-history.jsonl", report, 200);
    crate::shield_events::record_now(cfg, crate::shield_events::kind::PATROL_RESULT, &patrol_event_detail(report));

    // An unmeasured run is not news: never wake the user with it.
    let real_alerts: Vec<&String> = report.alerts.iter().filter(|a| a.as_str() != OFFLINE_NOTE).collect();
    if notify && (!real_alerts.is_empty() || !report.auto_healed.is_empty()) {
        let title = if real_alerts.is_empty() {
            "Claude Shield 自动巡检修复"
        } else {
            "Claude Shield 巡检发现需要注意的问题"
        };
        let summary = if !real_alerts.is_empty() {
            real_alerts.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("；")
        } else {
            report.auto_healed.join("；")
        };
        let sound = if real_alerts.is_empty() { None } else { Some("Sosumi") };
        if !handoff_native_patrol_notification(cfg, report.unix_ts, title, &summary, sound) {
            send_macos_notification(title, &summary, sound);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patrol_rejects_stale_network_enforcement_after_same_ip_port_switch() {
        let home = crate::TestTempPath(std::env::temp_dir().join(format!("cs-patrol-route-{}", std::process::id())));
        let mut before = ShieldConfig::from_home(home.0.clone());
        before.expected_ip = "192.0.2.1".into();
        assert!(same_patrol_route(&before, &before));
        let mut current = before.clone();
        current.proxy_port += 1;
        assert!(!same_patrol_route(&before, &current));
        current = before.clone();
        current.gate_enabled = !before.gate_enabled;
        assert!(!same_patrol_route(&before, &current));
        current = before.clone();
        current.gate_port += 1;
        assert!(!same_patrol_route(&before, &current));
        current = before.clone();
        current.expected_ip = "192.0.2.2".into();
        assert!(!same_patrol_route(&before, &current));
    }

    fn offline_report() -> PurityReport {
        let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/patrol-offline-purity.json")).expect("fixture");
        serde_json::from_str(&raw).expect("parse fixture")
    }

    #[test]
    fn api_exit_drift_and_missing_evidence_have_distinct_patrol_outcomes() {
        let mut p = offline_report();
        p.expected_ip = "192.0.2.1".into();
        p.exit_ip.clone_from(&p.expected_ip);
        p.claude_edge_ip.clone_from(&p.expected_ip);
        p.tun_ip.clone_from(&p.expected_ip);
        p.claude_edge_match = true;
        p.dual_channel_match = true;
        p.api_edge = Some(crate::probe::ChannelProbe::unreachable());
        assert!(!has_confirmed_exit_mismatch(&p));
        assert!(network_alerts(&p, &p.expected_ip).iter().any(|a| a.contains("未能核验 Claude API")));
        p.api_edge = Some(crate::probe::ChannelProbe {
            reachable: true, ip: "192.0.2.2".into(), loc: Some("US".into()),
            ..crate::probe::ChannelProbe::unreachable()
        });
        assert!(has_confirmed_exit_mismatch(&p));
        assert!(network_alerts(&p, &p.expected_ip).iter().any(|a| a.contains("192.0.2.2")));
    }

    #[test]
    fn an_unreachable_network_is_unmeasured_not_banned_drifted_or_zero_points() {
        let p = offline_report();
        assert!(network_unmeasured(&p));
        let mut measured = p.clone();
        measured.exit_ip = "203.0.113.7".into();
        measured.claude_edge_ip = "203.0.113.7".into();
        assert!(!network_unmeasured(&measured));
        // Partially measured: unknown region / time zone / score are never reported as bad.
        let alerts = network_alerts(&measured, "203.0.113.7");
        assert!(alerts.iter().all(|a| !a.contains("不可用地区") && !a.contains("高风险匿名出口") && !a.contains("纯净度偏低") && !a.contains("时区")), "{alerts:?}");
        assert!(alerts.iter().any(|a| a.contains("没能确认出口所在")));
    }

    #[test]
    fn tun_unreachable_while_claude_matches_is_not_confirmed_drift_and_pre_closed_gate_prevents_kill() {
        let mut p = offline_report();
        p.exit_ip = "192.220.27.106".into();
        p.expected_ip = "192.220.27.106".into();
        p.claude_edge_ip = "192.220.27.106".into();
        p.claude_edge_match = true;
        p.tun_ip = "无法连通".into();
        p.dual_channel_match = false;
        p.country_code = "US".into();
        p.region_supported = true;

        assert!(!has_confirmed_exit_mismatch(&p));
        let alerts = network_alerts(&p, "192.220.27.106");
        assert!(alerts.iter().any(|a| a.contains("TUN")), "{alerts:?}");
        assert!(alerts.iter().all(|a| !a.contains("和绑定的不一致")), "{alerts:?}");

        let mut drifted = p.clone();
        drifted.tun_ip = "156.59.149.33".into();
        assert!(has_confirmed_exit_mismatch(&drifted));
        let drift_alerts = network_alerts(&drifted, "192.220.27.106");
        assert!(drift_alerts.iter().any(|a| a.contains("和绑定的不一致")), "{drift_alerts:?}");

        let mut pre = LocalDefenseAudit {
            oauth_locked: true,
            original_hidden: true,
            original_app_exposed: false,
            hide_original_enabled: true,
            sandbox_enabled: true,
            telemetry_disabled: true,
            desktop_pid: None,
            desktop_pids: vec![],
            desktop_proxy_bound: true,
            desktop_bypass_locked: true,
            desktop_quic_disabled: true,
            desktop_webrtc_locked: true,
            active_cli_pids: vec![],
            unprotected_cli_pids: vec![],
            unprotected_cli_details: vec![],
            cli_ready: true,
            login_item_enabled: true,
            daily_patrol_enabled: true,
            gate_running: true,
            gate_mode: "frozen_sleep".into(),
            pf_guard_configured: true,
            usage: Default::default(),
        };
        let mut post = pre.clone();
        post.gate_mode = "open".into();
        assert!(patrol_gate_was_closed(true, &pre, &post));
        pre.gate_mode = "open".into();
        assert!(!patrol_gate_was_closed(true, &pre, &post));

        // Symmetric case: Claude edge unreachable while TUN matches bound exit is NOT confirmed drift
        // (and triggers half-awake retry), whereas TUN drifting while Claude is unreachable IS confirmed.
        assert!(!has_confirmed_exit_mismatch(&offline_report()));
        let mut claude_down = offline_report();
        claude_down.exit_ip = "192.220.61.94".into();
        claude_down.expected_ip = "192.220.61.94".into();
        claude_down.claude_edge_ip = "无法连通".into();
        claude_down.claude_edge_match = false;
        claude_down.tun_ip = "192.220.61.94".into();
        claude_down.dual_channel_match = false;
        claude_down.country_code = "US".into();
        claude_down.region_supported = true;
        assert!(!has_confirmed_exit_mismatch(&claude_down));
        let cd_alerts = network_alerts(&claude_down, "192.220.61.94");
        assert!(cd_alerts.iter().any(|a| a.contains("Claude 边缘节点暂时无法连通")), "{cd_alerts:?}");
        assert!(cd_alerts.iter().all(|a| !a.contains("和绑定的不一致")), "{cd_alerts:?}");
        let cd_report = PatrolReport {
            timestamp: "2026-12-18 11:28:46".into(),
            passed: false,
            purity_score: 85,
            grade: "A".into(),
            alerts: cd_alerts,
            auto_healed: vec![],
            purity: claude_down.clone(),
            defenses: pre.clone(),
            status: "attention".into(),
            unix_ts: 0,
        };
        assert!(is_half_awake_patrol(&cd_report));

        let mut tun_drifted_claude_down = claude_down;
        tun_drifted_claude_down.tun_ip = "156.59.149.33".into();
        assert!(has_confirmed_exit_mismatch(&tun_drifted_claude_down));
        let td_alerts = network_alerts(&tun_drifted_claude_down, "192.220.61.94");
        assert!(td_alerts.iter().any(|a| a.contains("和绑定的不一致")), "{td_alerts:?}");
    }
}

