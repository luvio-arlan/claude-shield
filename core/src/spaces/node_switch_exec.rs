//! Same-country node switch, verification and recovery.

use crate::config::ShieldConfig;
use crate::gate_ipc::send_gate_control;
use crate::node_switch::{load_history, rate_limit, reset_triggers, update_history};
use crate::probe::ChannelProbe;
use crate::profiles::{strict_active_profile, upsert_if_current, IdentityProfile, ProfileUpsertInput};
use crate::purity_score::is_region_supported;
use crate::space_switch::{acquire_route_op_lock, selected_node, select_node};
use serde::{Deserialize, Serialize};
use std::fs;

const INFLIGHT_FILE: &str = "node-switch-inflight.json";
pub const PAUSE_REASON: &str = "node_switch";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NodeSwitchInflight {
    pub group: String,
    pub from: String,
    pub to: String,
    pub country: String,
    #[serde(default)]
    pub prev_global: Option<String>,
    pub started_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NodeSwitchOutcome {
    pub ok: bool,
    pub message: String,
    pub new_ip: Option<String>,
    pub country: Option<String>,
}

fn outcome(ok: bool, message: impl Into<String>, new_ip: Option<String>, country: Option<String>) -> NodeSwitchOutcome {
    NodeSwitchOutcome { ok, message: message.into(), new_ip, country }
}

// The on-disk journal also covers a crash after rebinding but before gate reopen.
// The public IPC marker stays compatible with older clients and legacy journals.
#[derive(Serialize, Deserialize)]
struct NodeJournal {
    #[serde(flatten)]
    marker: NodeSwitchInflight,
    previous: Option<IdentityProfile>,
}

fn read_journal(cfg: &ShieldConfig) -> Option<NodeJournal> {
    crate::fs_atomic::read_bounded_regular_file(&cfg.config_dir.join(INFLIGHT_FILE), 1024 * 1024)
        .and_then(|s| serde_json::from_slice(&s).ok())
}

pub fn load_inflight(cfg: &ShieldConfig) -> Option<NodeSwitchInflight> {
    read_journal(cfg).map(|j| j.marker)
}

fn restore_binding(cfg: &ShieldConfig, journal: &NodeJournal) -> Result<(), String> {
    let Some(previous) = journal.previous.as_ref() else { return Ok(()); };
    let store = crate::profiles::load_profiles_strict(cfg)?;
    let current = store.profiles.iter().find(|p| p.id == store.active_profile_id)
        .filter(|p| p.id == previous.id && p.store_uuid == previous.store_uuid)
        .ok_or("当前空间已变化，保留节点切换记录")?;
    if current.expected_ip == previous.expected_ip && current.mihomo_group == previous.mihomo_group
        && current.mihomo_node == previous.mihomo_node { return Ok(()); }
    if current.mihomo_group.as_ref() != Some(&journal.marker.group) || current.mihomo_node.as_ref() != Some(&journal.marker.to) {
        return Err("当前节点绑定已变化，保留切换记录".into());
    }
    let saved = upsert_if_current(cfg, ProfileUpsertInput {
        id: Some(current.id.clone()), name: current.name.clone(), color: current.color.clone(),
        expected_ip: previous.expected_ip.clone(), proxy_port: current.proxy_port, target_tz: current.target_tz.clone(),
        mihomo_group: Some(previous.mihomo_group.clone().unwrap_or_default()),
        mihomo_node: Some(previous.mihomo_node.clone().unwrap_or_default()),
    }, Some(current));
    if saved.ok { Ok(()) } else { Err(saved.message) }
}

fn clear_inflight(cfg: &ShieldConfig) {
    let _ = fs::remove_file(cfg.config_dir.join(INFLIGHT_FILE));
}

#[derive(Deserialize)]
pub(crate) struct SwitchRequest {
    profile: IdentityProfile,
    group: String,
    from: String,
    to: String,
    country: String,
}

/// The macOS caller supplies the profile it evaluated. Keep the same route lock through
/// controller writes, verification and any rollback, even if the initiating UI goes away.
pub(crate) fn run(cfg: &ShieldConfig, request: SwitchRequest) -> NodeSwitchOutcome {
    let _route = match acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(e) => return outcome(false, e, None, None),
    };
    let cfg = &ShieldConfig::from_home(cfg.home_dir.clone());
    let started = begin_locked(cfg, &request.group, &request.from, &request.to, &request.country, Some(&request.profile));
    if !started.ok { return started; }
    let result = complete_locked(cfg, true);
    if result.ok { return result; }
    let rollback = restore_locked(&ShieldConfig::from_home(cfg.home_dir.clone()));
    outcome(false, format!("{}。{}", result.message, rollback.message), None, None)
}

fn global_mode(mode: Option<&str>) -> Option<bool> {
    match mode {
        Some("global") => Some(true),
        Some("rule" | "script") => Some(false),
        _ => None,
    }
}

fn gate_ready(cfg: &ShieldConfig, gate: &crate::gate_ipc::ProxyGateStatus) -> bool {
    cfg.gate_enabled && gate.running && matches!(gate.mode.as_str(), "open" | "tripped_drift")
        && gate.core_version.as_deref() == Some(env!("CARGO_PKG_VERSION"))
        && gate.gate_port == cfg.gate_port && gate.upstream_port == cfg.proxy_port
        && cfg.proxy_port != 0 && crate::vpn::valid_upstream(cfg.proxy_port, cfg.gate_port)
}

fn matches_prior_route(cfg: &ShieldConfig, marker: &NodeSwitchInflight) -> bool {
    global_mode(crate::mihomo_ctl::current_proxy_mode(cfg).as_deref()) == Some(marker.prev_global.is_some())
        && selected_node(cfg, &marker.group).as_ref() == Some(&marker.from)
        && marker.prev_global.as_ref().is_none_or(|prev| selected_node(cfg, "GLOBAL").as_ref() == Some(prev))
}

fn matches_target_route(cfg: &ShieldConfig, group: &str, node: &str, global: bool) -> bool {
    global_mode(crate::mihomo_ctl::current_proxy_mode(cfg).as_deref()) == Some(global)
        && crate::space_switch::selection_already_active(group, node, selected_node(cfg, group).as_deref(), global,
            if global { selected_node(cfg, "GLOBAL") } else { None }.as_deref())
}

fn choose(cfg: &ShieldConfig, group: &str, node: &str, global: bool) -> bool {
    if !select_node(cfg, group, node) || selected_node(cfg, group).as_deref() != Some(node) { return false; }
    if global && group != "GLOBAL" {
        if global_mode(crate::mihomo_ctl::current_proxy_mode(cfg).as_deref()) != Some(true) { return false; }
        if !select_node(cfg, "GLOBAL", node) && !select_node(cfg, "GLOBAL", group) { return false; }
    }
    matches_target_route(cfg, group, node, global)
}

#[derive(Debug, Eq, PartialEq)]
enum Rollback { Unknown, Unchanged, Superseded, Restore }

fn rollback_action(marker: &NodeSwitchInflight, group: &str, prior: &str, current: Option<&str>) -> Rollback {
    if group.is_empty() || prior.is_empty() { return Rollback::Unknown; }
    match current {
        None | Some("") => Rollback::Unknown,
        Some(now) if now == prior => Rollback::Unchanged,
        Some(now) if now == marker.to || (group == "GLOBAL" && now == marker.group) => Rollback::Restore,
        _ => Rollback::Superseded,
    }
}

/// A manual reconnect only selects the already-bound node. It cannot rebind or open the gate.
pub(crate) fn reconnect(cfg: &ShieldConfig, reviewed: IdentityProfile) -> NodeSwitchOutcome {
    let fail = |message: &str| outcome(false, message, None, None);
    let _route = match acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(_) => return fail("另一项路由操作正在进行，请稍后重试"),
    };
    let cfg = &ShieldConfig::from_home(cfg.home_dir.clone());
    if route_busy(cfg) || reviewed.proxy_port == 0 || strict_active_profile(cfg).as_ref() != Ok(&reviewed) {
        return fail("空间或线路已变化，请刷新后重试");
    }
    let (Some(group), Some(node)) = (reviewed.mihomo_group.as_deref(), reviewed.mihomo_node.as_deref()) else {
        return fail("当前空间尚未绑定节点");
    };
    let mode = crate::mihomo_ctl::current_proxy_mode(cfg);
    let Some(global) = global_mode(mode.as_deref()) else {
        return fail("请先在代理软件中确认使用规则或全局模式");
    };
    if group.is_empty() || node.is_empty() || selected_node(cfg, group).is_none()
        || (global && selected_node(cfg, "GLOBAL").is_none()) {
        return fail("无法确认绑定节点所在的策略组");
    }
    if !gate_ready(cfg, &crate::gate_ipc::query_gate_status_brief(cfg))
        || send_gate_control(cfg, "trip_if_open", Some("exit_verifying")).is_err() {
        return fail("未能确认断线保护状态，未切换节点");
    }
    if !choose(cfg, group, node, global) {
        return fail("未能确认切换结果，请在代理软件中核对节点");
    }
    outcome(true, "已切回绑定节点，正在核验出口…", None, None)
}

pub fn begin(cfg: &ShieldConfig, group: &str, from: &str, to: &str, country: &str) -> NodeSwitchOutcome {
    let _route = match acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(e) => return outcome(false, e, None, None),
    };
    begin_locked(cfg, group, from, to, country, None)
}

fn route_busy(cfg: &ShieldConfig) -> bool {
    crate::space_exit::probe_in_progress_locked(cfg)
        || cfg.config_dir.join(INFLIGHT_FILE).try_exists().unwrap_or(true)
        || crate::space_switch::load_inflight(cfg).is_some()
        || crate::space_purify_exec::load_inflight(cfg).is_some()
}

fn begin_locked(cfg: &ShieldConfig, group: &str, from: &str, to: &str, country: &str, reviewed: Option<&IdentityProfile>) -> NodeSwitchOutcome {
    if route_busy(cfg) {
        return outcome(false, "已有切换正在进行中，请稍候", None, None);
    }
    let gate_st = crate::gate_ipc::query_gate_status_brief(cfg);
    if gate_st.running && gate_st.mode == "paused" && gate_st.reason.as_deref() == Some("manual_pause") {
        return outcome(false, "断线保护当前为手动暂停，未自动切换节点", None, None);
    }
    let now = crate::shield_events::now_ts();
    let previous = match strict_active_profile(cfg) {
        Ok(p) if reviewed.is_none_or(|old| *old == p) => p,
        _ => return outcome(false, "空间配置已变化，未自动切换", None, None),
    };
    if previous.proxy_port == 0 { return outcome(false, "请在系统 VPN 客户端切换线路后重新核验", None, None); }
    let profile = previous.id.clone();
    let history = load_history(cfg).get(&profile).cloned().unwrap_or_default();
    if let Err(why) = rate_limit(&history, now) {
        return outcome(false, why, None, None);
    }
    if country.len() != 2 || !is_region_supported(&country.to_ascii_uppercase())
        || group.is_empty() || from.is_empty() || to.is_empty() || to == from {
        return outcome(false, "切换参数不完整，已取消", None, None);
    }
    if reviewed.is_some() && !gate_ready(cfg, &gate_st) {
        return outcome(false, "断线保护尚未就绪，未自动切换", None, None);
    }
    if selected_node(cfg, group).as_deref() != Some(from) {
        return outcome(false, "原节点已变化或无法确认，未自动切换", None, None);
    }
    let prev_global = match crate::mihomo_ctl::current_proxy_mode(cfg).as_deref() {
        Some("global") => match crate::space_switch::selected_node(cfg, "GLOBAL") {
            Some(previous) => Some(previous),
            None => return outcome(false, "无法确认全局节点，未自动切换", None, None),
        },
        Some("rule" | "script") => None,
        _ => return outcome(false, "无法确认当前路由模式，未自动切换", None, None),
    };
    let marker = NodeSwitchInflight { group: group.into(), from: from.into(), to: to.into(), country: country.to_ascii_uppercase(), prev_global, started_at: now };
    let _ = crate::fs_atomic::ensure_dir_private(&cfg.config_dir);
    let Ok(marker_json) = serde_json::to_string(&NodeJournal { marker, previous: Some(previous) }) else {
        return outcome(false, "无法序列化切换状态，已取消", None, None);
    };
    if crate::fs_atomic::write_atomic(&cfg.config_dir.join(INFLIGHT_FILE), marker_json.as_bytes(), 0o600).is_err() {
        return outcome(false, "无法记录切换状态，已取消", None, None);
    }
    if let Err(e) = send_gate_control(cfg, "pause_switch", Some(PAUSE_REASON)) {
        clear_inflight(cfg);
        return outcome(false, format!("无法暂停闸门，已取消切换：{}", e), None, None);
    }
    // Count the attempt once the gate is actually paused so a failed preflight never burns quota.
    update_history(cfg, |all| {
        all.entry(profile).or_default().switches.push(now);
    });
    crate::exit_lease::invalidate_verified_exit_lease(cfg);
    outcome(true, "已暂停访问，正在切换节点", None, None)
}

async fn probe_three(cfg: &ShieldConfig) -> (ChannelProbe, ChannelProbe, ChannelProbe) {
    let mut pool = crate::probe_pool::ProbePool::new(cfg);
    pool.probe_gate(cfg, true).await
}

fn probe_blocking(cfg: &ShieldConfig, expected_country: Option<&str>) -> Option<(ChannelProbe, ChannelProbe, ChannelProbe)> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
    rt.block_on(async {
        tokio::time::timeout(std::time::Duration::from_secs(20), async {
            let mut last = probe_three(cfg).await;
            for _ in 1..3 {
                let ok = match expected_country {
                    Some(c) => verify_new_exit_ref(cfg, c, &last).is_ok(),
                    None => crate::evaluate_gate_borrowed(cfg, &cfg.expected_ip, &last.0, &last.1, &last.2, 0).ok,
                };
                if ok {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(450)).await;
                last = probe_three(cfg).await;
            }
            last
        })
        .await
        .ok()
    })
}

fn verify_new_exit_ref(cfg: &ShieldConfig, expected_country: &str, probes: &(ChannelProbe, ChannelProbe, ChannelProbe)) -> Result<(String, String), String> {
    let (proxy, tun, edge) = probes;
    if !proxy.reachable || proxy.ip.is_empty() {
        return Err("新节点无法连通 Claude".into());
    }
    let gate = crate::evaluate_gate_borrowed(cfg, &proxy.ip, proxy, tun, edge, 0);
    if !gate.ok {
        return Err(gate.error.unwrap_or_else(|| "新出口未通过三点核验".into()));
    }
    let country = gate.claude_loc.map(|c| c.to_ascii_uppercase()).unwrap_or_default();
    if country != expected_country.to_ascii_uppercase() || !is_region_supported(&country) {
        return Err(format!("新出口在 {}，不是原来的 {}，已拒绝（不跨国切换）", if country.is_empty() { "未知地区" } else { &country }, expected_country));
    }
    Ok((gate.proxy_ip, country))
}

/// Pure verification of the new exit (unit-tested): three channels agree, region supported,
/// and the SAME country as the exit we switched away from.
pub fn verify_new_exit(cfg: &ShieldConfig, expected_country: &str, probes: (ChannelProbe, ChannelProbe, ChannelProbe)) -> Result<(String, String), String> {
    verify_new_exit_ref(cfg, expected_country, &probes)
}

pub fn complete(cfg: &ShieldConfig) -> NodeSwitchOutcome {
    let _route = match acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(e) => return outcome(false, e, None, None),
    };
    complete_locked(cfg, false)
}

fn complete_locked(cfg: &ShieldConfig, apply: bool) -> NodeSwitchOutcome {
    let Some(journal) = read_journal(cfg) else {
        return outcome(false, "没有进行中的切换", None, None);
    };
    let marker = &journal.marker;
    if apply {
        let gate = crate::gate_ipc::query_gate_status_brief(cfg);
        if !gate.running || gate.mode != "paused" || gate.reason.as_deref() != Some(PAUSE_REASON)
            || !matches_prior_route(cfg, marker) || !choose(cfg, &marker.group, &marker.to, marker.prev_global.is_some()) {
            return outcome(false, "未能确认节点切换", None, None);
        }
    }
    let Some(probes) = probe_blocking(cfg, Some(&marker.country)) else {
        return outcome(false, "新节点核验超时", None, None);
    };
    let (new_ip, country) = match verify_new_exit(cfg, &marker.country, probes) {
        Ok(v) => v,
        Err(why) => return outcome(false, why, None, None),
    };
    if let Some(burned) = crate::purify_history::check_burned_exit(cfg, &new_ip) {
        if burned.kind == "exact" {
            return outcome(
                false,
                format!("新节点出口 {} 曾被净尘淘汰（{}），已拒绝切换", new_ip, burned.detail),
                None,
                None,
            );
        }
    }
    let current = ShieldConfig::from_home(cfg.home_dir.clone());
    let Ok(p) = strict_active_profile(&current) else {
        return outcome(false, "无法确认当前空间，未更新出口", None, None);
    };
    if journal.previous.as_ref() != Some(&p)
        || !matches_target_route(&current, &marker.group, &marker.to, marker.prev_global.is_some()) {
        return outcome(false, "空间或节点已变化，未更新出口", None, None);
    }
    let saved = upsert_if_current(&current, ProfileUpsertInput {
        id: Some(p.id.clone()), name: p.name.clone(), color: p.color.clone(), expected_ip: new_ip.clone(),
        proxy_port: p.proxy_port, target_tz: p.target_tz.clone(),
        mihomo_group: Some(marker.group.clone()), mihomo_node: Some(marker.to.clone()),
    }, Some(&p));
    if !saved.ok {
        return outcome(false, format!("无法更新身份空间的出口：{}", saved.message), None, None);
    }
    if let Err(e) = send_gate_control(cfg, "open_switch", Some(PAUSE_REASON)) {
        if let Err(why) = restore_binding(&ShieldConfig::from_home(cfg.home_dir.clone()), &journal) {
            return outcome(false, format!("恢复原出口失败：{why}"), None, None);
        }
        return outcome(false, format!("新节点核验通过，但重新打开闸门失败：{}", e), None, None);
    }
    if !new_ip.is_empty() && new_ip != "未配置" {
        let _ = crate::fs_atomic::write_atomic(&cfg.config_dir.join("last_launch_ip"), format!("{}\n", new_ip).as_bytes(), 0o600);
    }
    crate::shield_events::record_now(cfg, crate::shield_events::kind::NODE_SWITCH, &marker.to.chars().take(64).collect::<String>());
    clear_inflight(cfg);
    reset_triggers();
    outcome(true, format!("已切换到同地区节点「{}」，新出口通过核验，访问已恢复", marker.to), Some(new_ip), Some(country))
}

/// After a failed switch or a crash mid-switch: revert mihomo to `inflight.from` if needed,
/// then verify the bound exit and reopen or hand over to the radar.
pub fn restore(cfg: &ShieldConfig) -> NodeSwitchOutcome {
    let _route = match acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(e) => return outcome(false, e, None, None),
    };
    restore_locked(&ShieldConfig::from_home(cfg.home_dir.clone()))
}

fn restore_locked(cfg: &ShieldConfig) -> NodeSwitchOutcome {
    let Some(journal) = read_journal(cfg) else {
        return outcome(false, "没有可恢复的节点切换记录", None, None);
    };
    if let Err(e) = restore_binding(cfg, &journal) {
        return outcome(false, e, None, None);
    }
    let fresh = ShieldConfig::from_home(cfg.home_dir.clone());
    let cfg = &fresh;
    let marker = journal.marker;
    let mut changed = false;
    let mut superseded = false;
    let mut restore_selector = |group: &str, node: &str| {
        match rollback_action(&marker, group, node, selected_node(cfg, group).as_deref()) {
            Rollback::Unknown => return false,
            Rollback::Unchanged => return true,
            Rollback::Superseded => { superseded = true; return true; }
            Rollback::Restore => changed = true,
        }
        select_node(cfg, group, node) && selected_node(cfg, group).as_deref() == Some(node)
    };
    let group_ok = restore_selector(&marker.group, &marker.from);
    let global_ok = marker.group == "GLOBAL" || marker.prev_global.as_deref().is_none_or(|pg| restore_selector("GLOBAL", pg));
    if !group_ok || !global_ok {
        return outcome(false, "无法恢复原节点，已保留切换记录，请在节点可用后重启应用", None, None);
    }
    if superseded {
        let _ = send_gate_control(cfg, "trip_switch", Some(PAUSE_REASON));
        clear_inflight(cfg);
        reset_triggers();
        return outcome(false, "已保留后来选择的节点，等待出口重新核验", None, None);
    }
    if changed { std::thread::sleep(std::time::Duration::from_millis(1500)); }
    let bound = cfg.expected_ip.clone();
    let verified = probe_blocking(cfg, None).map(|(p, t, e)| crate::evaluate_gate_with_probes(cfg, p, t, e, 0)).map(|g| g.ok).unwrap_or(false);
    reset_triggers();
    if verified {
        if let Err(e) = send_gate_control(cfg, "open_switch", Some(PAUSE_REASON)) {
            let _ = send_gate_control(cfg, "trip_switch", Some(PAUSE_REASON));
            clear_inflight(cfg);
            return outcome(false, format!("已回到原节点，但放行闸门失败：{}", e), None, None);
        }
        clear_inflight(cfg);
        outcome(true, "已回到原节点，出口核验通过，访问已恢复", Some(bound), None)
    } else {
        // Hand over to the normal radar flow, which reopens only after a verified exit.
        let _ = send_gate_control(cfg, "trip_switch", Some(PAUSE_REASON));
        clear_inflight(cfg);
        outcome(false, "原节点暂时无法核验，保持断开，恢复后会自动放行", None, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(ip: &str, loc: &str) -> ChannelProbe {
        let mut p = ChannelProbe::unreachable();
        p.reachable = true;
        p.ip = ip.into();
        p.loc = Some(loc.into());
        p
    }

    #[test]
    fn new_exit_must_agree_on_three_points_and_stay_in_country() {
        let cfg = ShieldConfig::from_home(std::env::temp_dir().join("cs-nodeswitch-verify"));
        let ok = verify_new_exit(&cfg, "US", (probe("203.0.113.9", "US"), probe("203.0.113.9", "US"), probe("203.0.113.9", "US")));
        assert_eq!(ok, Ok(("203.0.113.9".to_string(), "US".to_string())));
        let cross = verify_new_exit(&cfg, "US", (probe("198.51.100.1", "JP"), probe("198.51.100.1", "JP"), probe("198.51.100.1", "JP")));
        assert!(cross.unwrap_err().contains("不跨国"));
        let split = verify_new_exit(&cfg, "US", (probe("203.0.113.9", "US"), probe("203.0.113.10", "US"), probe("203.0.113.9", "US")));
        assert!(split.is_err());
        let banned = verify_new_exit(&cfg, "HK", (probe("203.0.113.9", "HK"), probe("203.0.113.9", "HK"), probe("203.0.113.9", "HK")));
        assert!(banned.is_err());
        assert!(verify_new_exit(&cfg, "US", (ChannelProbe::unreachable(), probe("1.1.1.1", "US"), probe("1.1.1.1", "US"))).is_err());
    }

    #[test]
    fn automatic_switch_and_reconnect_reject_stale_profile_before_writing() {
        let home = crate::TestTempPath(std::env::temp_dir().join(format!("cs-nodeswitch-scoped-{}", std::process::id())));
        let cfg = ShieldConfig::from_home(home.to_path_buf());
        let before = strict_active_profile(&cfg).unwrap();
        let mut reviewed = before.clone();
        reviewed.store_uuid = "7d81f072-db7e-47bf-a945-0934543979ff".into();
        let request = SwitchRequest {
            profile: reviewed.clone(), group: "Proxy".into(), from: "A".into(), to: "B".into(), country: "US".into(),
        };
        let result = run(&cfg, request);
        assert!(!result.ok && result.message.contains("空间配置已变化"), "{}", result.message);
        assert!(!reconnect(&cfg, reviewed).ok);
        assert!(!cfg.config_dir.join(INFLIGHT_FILE).exists());
        assert_eq!(strict_active_profile(&cfg).unwrap(), before);
    }

    #[test]
    fn rollback_only_undoes_selections_made_by_the_switch() {
        let marker = NodeSwitchInflight {
            group: "Proxy".into(), from: "A".into(), to: "B".into(), country: "US".into(),
            prev_global: Some("Old".into()), started_at: 1,
        };
        for (group, before) in [("Proxy", "A"), ("GLOBAL", "Old")] {
            let action = |now| rollback_action(&marker, group, before, now);
            assert_eq!(action(Some(before)), Rollback::Unchanged);
            assert_eq!(action(Some("B")), Rollback::Restore);
            assert_eq!(action(Some("User choice")), Rollback::Superseded);
            assert_eq!(action(None), Rollback::Unknown);
            assert_eq!(action(Some("")), Rollback::Unknown);
        }
        assert_eq!(rollback_action(&marker, "GLOBAL", "Old", Some("Proxy")), Rollback::Restore);
        assert_eq!(rollback_action(&marker, "Proxy", "A", Some("Proxy")), Rollback::Superseded);
    }

    #[test]
    fn unconfirmed_or_direct_controller_and_stale_gate_cannot_start_selection() {
        for mode in [None, Some("direct"), Some("unknown")] { assert_eq!(global_mode(mode), None); }
        assert_eq!(global_mode(Some("global")), Some(true));
        assert_eq!(global_mode(Some("rule")), Some(false));
        let mut cfg = ShieldConfig::from_home(std::env::temp_dir().join("cs-nodeswitch-mode"));
        cfg.gate_enabled = true;
        cfg.proxy_port = 7890;
        cfg.gate_port = 28081;
        let mut gate = crate::gate_ipc::ProxyGateStatus::stopped(&cfg);
        gate.running = true;
        gate.core_version = Some(env!("CARGO_PKG_VERSION").into());
        for mode in ["stopped", "paused", "frozen_sleep", "tripped_drift", "open"] {
            gate.mode = mode.into();
            assert_eq!(gate_ready(&cfg, &gate), mode == "open" || mode == "tripped_drift");
        }
        gate.upstream_port += 1;
        assert!(!gate_ready(&cfg, &gate));
        gate.upstream_port -= 1;
        gate.core_version = None;
        assert!(!gate_ready(&cfg, &gate));
    }

    #[test]
    fn begin_refuses_bad_input_without_touching_the_gate() {
        let home = std::env::temp_dir().join(format!("cs-nodeswitch-begin-{}", std::process::id()));
        let cfg = ShieldConfig::from_home(home.clone());
        assert!(!begin(&cfg, "Proxy", "A", "A", "US").ok);
        assert!(!begin(&cfg, "Proxy", "A", "B", "USA").ok);
        assert!(load_inflight(&cfg).is_none());
        let _ = fs::remove_dir_all(home);
    }
}
