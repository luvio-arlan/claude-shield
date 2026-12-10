//! Same-country node switch, verification and recovery.

use crate::config::ShieldConfig;
use crate::gate_ipc::send_gate_control;
use crate::node_switch::{load_history, rate_limit, reset_triggers, save_history};
use crate::probe::ChannelProbe;
use crate::profiles::{active_profile, upsert_profile, ProfileUpsertInput};
use crate::purity_score::is_region_supported;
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

pub fn load_inflight(cfg: &ShieldConfig) -> Option<NodeSwitchInflight> {
    fs::read_to_string(cfg.config_dir.join(INFLIGHT_FILE)).ok().and_then(|s| serde_json::from_str(&s).ok())
}

fn clear_inflight(cfg: &ShieldConfig) {
    let _ = fs::remove_file(cfg.config_dir.join(INFLIGHT_FILE));
}

pub fn begin(cfg: &ShieldConfig, group: &str, from: &str, to: &str, country: &str) -> NodeSwitchOutcome {
    let _route = match crate::space_switch::acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(e) => return outcome(false, e, None, None),
    };
    if crate::space_exit::probe_in_progress(cfg) || load_inflight(cfg).is_some() || crate::space_switch::load_inflight(cfg).is_some() {
        return outcome(false, "已有切换正在进行中，请稍候", None, None);
    }
    let gate_st = crate::gate_ipc::query_gate_status_brief(cfg);
    if gate_st.running && gate_st.mode == "paused" && gate_st.reason.as_deref() == Some("manual_pause") {
        return outcome(false, "断线保护当前为手动暂停，未自动切换节点", None, None);
    }
    let now = crate::shield_events::now_ts();
    let profile = active_profile(cfg).id;
    let mut all = load_history(cfg);
    let history = all.get(&profile).cloned().unwrap_or_default();
    if let Err(why) = rate_limit(&history, now) {
        return outcome(false, why, None, None);
    }
    if country.len() != 2 || group.is_empty() || to.is_empty() || to == from {
        return outcome(false, "切换参数不完整，已取消", None, None);
    }
    let prev_global = if crate::mihomo_ctl::current_proxy_mode(cfg).as_deref() == Some("global") {
        crate::space_switch::selected_node(cfg, "GLOBAL")
    } else {
        None
    };
    // Count the ATTEMPT (success or not) so a flapping node can never cause a switch storm.
    all.entry(profile).or_default().switches.push(now);
    save_history(cfg, &all);
    let marker = NodeSwitchInflight { group: group.into(), from: from.into(), to: to.into(), country: country.to_ascii_uppercase(), prev_global, started_at: now };
    let _ = crate::fs_atomic::ensure_dir_private(&cfg.config_dir);
    let Ok(marker_json) = serde_json::to_string(&marker) else {
        return outcome(false, "无法序列化切换状态，已取消", None, None);
    };
    if crate::fs_atomic::write_atomic(&cfg.config_dir.join(INFLIGHT_FILE), marker_json.as_bytes(), 0o600).is_err() {
        return outcome(false, "无法记录切换状态，已取消", None, None);
    }
    if let Err(e) = send_gate_control(cfg, "pause", Some(PAUSE_REASON)) {
        clear_inflight(cfg);
        return outcome(false, format!("无法暂停闸门，已取消切换：{}", e), None, None);
    }
    crate::exit_lease::invalidate_verified_exit_lease(cfg);
    outcome(true, "已暂停访问，正在切换节点", None, None)
}

async fn probe_three(cfg: &ShieldConfig) -> (ChannelProbe, ChannelProbe, ChannelProbe) {
    let mut pool = crate::probe_pool::ProbePool::new(cfg);
    pool.probe_gate(cfg, false).await
}

fn probe_blocking(cfg: &ShieldConfig) -> Option<(ChannelProbe, ChannelProbe, ChannelProbe)> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
    rt.block_on(async { tokio::time::timeout(std::time::Duration::from_secs(20), probe_three(cfg)).await.ok() })
}

/// Pure verification of the new exit (unit-tested): three channels agree, region supported,
/// and the SAME country as the exit we switched away from.
pub fn verify_new_exit(cfg: &ShieldConfig, expected_country: &str, probes: (ChannelProbe, ChannelProbe, ChannelProbe)) -> Result<(String, String), String> {
    let (proxy, tun, edge) = probes;
    if !proxy.reachable || proxy.ip.is_empty() {
        return Err("新节点无法连通 Claude".into());
    }
    let mut probe_cfg = cfg.clone();
    probe_cfg.expected_ip = proxy.ip.clone();
    let gate = crate::evaluate_gate_with_probes(&probe_cfg, proxy, tun, edge, 0);
    if !gate.ok {
        return Err(gate.error.unwrap_or_else(|| "新出口未通过三点核验".into()));
    }
    let country = gate.claude_loc.clone().map(|c| c.to_ascii_uppercase()).unwrap_or_default();
    if country != expected_country.to_ascii_uppercase() || !is_region_supported(&country) {
        return Err(format!("新出口在 {}，不是原来的 {}，已拒绝（不跨国切换）", if country.is_empty() { "未知地区" } else { &country }, expected_country));
    }
    Ok((gate.proxy_ip, country))
}

pub fn complete(cfg: &ShieldConfig) -> NodeSwitchOutcome {
    let _route = match crate::space_switch::acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(e) => return outcome(false, e, None, None),
    };
    let Some(marker) = load_inflight(cfg) else {
        return outcome(false, "没有进行中的切换", None, None);
    };
    let Some(probes) = probe_blocking(cfg) else {
        return outcome(false, "新节点核验超时", None, None);
    };
    let (new_ip, country) = match verify_new_exit(cfg, &marker.country, probes) {
        Ok(v) => v,
        Err(why) => return outcome(false, why, None, None),
    };
    let p = active_profile(cfg);
    let bind = |ip: String, group: Option<String>, node: Option<String>| {
        upsert_profile(cfg, ProfileUpsertInput { id: Some(p.id.clone()), name: p.name.clone(), color: p.color.clone(), expected_ip: ip, proxy_port: p.proxy_port, target_tz: p.target_tz.clone(), mihomo_group: group, mihomo_node: node })
    };
    let saved = bind(new_ip.clone(), Some(marker.group.clone()), Some(marker.to.clone()));
    if !saved.ok {
        return outcome(false, format!("无法更新身份空间的出口：{}", saved.message), None, None);
    }
    if let Err(e) = send_gate_control(cfg, "open", None) {
        // The caller now puts the old node back and runs `restore`, which verifies the bound exit:
        // undo the rebinding so the identity matches the node it is about to be on again.
        let _ = bind(p.expected_ip.clone(), p.mihomo_group.clone().or(Some(String::new())), p.mihomo_node.clone().or(Some(String::new())));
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
    let _route = match crate::space_switch::acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(e) => return outcome(false, e, None, None),
    };
    if let Some(marker) = load_inflight(cfg) {
        if !marker.group.is_empty() && !marker.from.is_empty() {
            let current = crate::space_switch::selected_node(cfg, &marker.group);
            let mut changed = false;
            if current.as_deref() != Some(marker.from.as_str())
                && crate::space_switch::select_node(cfg, &marker.group, &marker.from)
            {
                changed = true;
            }
            if let Some(ref pg) = marker.prev_global {
                if crate::space_switch::selected_node(cfg, "GLOBAL").as_deref() != Some(pg.as_str())
                    && crate::space_switch::select_node(cfg, "GLOBAL", pg)
                {
                    changed = true;
                }
            }
            if changed {
                std::thread::sleep(std::time::Duration::from_millis(1500));
            }
        }
    }
    let bound = cfg.expected_ip.clone();
    let verified = probe_blocking(cfg).map(|(p, t, e)| crate::evaluate_gate_with_probes(cfg, p, t, e, 0)).map(|g| g.ok).unwrap_or(false);
    reset_triggers();
    if verified {
        if let Err(e) = send_gate_control(cfg, "open", None) {
            clear_inflight(cfg);
            return outcome(false, format!("已回到原节点，但放行闸门失败：{}", e), None, None);
        }
        clear_inflight(cfg);
        outcome(true, "已回到原节点，出口核验通过，访问已恢复", Some(bound), None)
    } else {
        // Hand over to the normal radar flow, which reopens only after a verified exit.
        let _ = send_gate_control(cfg, "trip", Some("ip_drift"));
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
    fn begin_refuses_bad_input_without_touching_the_gate() {
        let home = std::env::temp_dir().join(format!("cs-nodeswitch-begin-{}", std::process::id()));
        let cfg = ShieldConfig::from_home(home.clone());
        assert!(!begin(&cfg, "Proxy", "A", "A", "US").ok);
        assert!(!begin(&cfg, "Proxy", "A", "B", "USA").ok);
        assert!(load_inflight(&cfg).is_none());
        let _ = fs::remove_dir_all(home);
    }
}
