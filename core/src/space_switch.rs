//! 身份空间 — entering a space is ONE fail-closed transaction with automatic return:
//!   begin    → refuse if another switch is in flight, remember the node the proxy uses now,
//!              PAUSE the gate (the radar never auto-reopens a pause), close the old space's
//!              Claude Desktop + Aegis, make the target space active, select its bound node;
//!   verify   → three-point probe until the target's exit verifies (≤ `VERIFY_BUDGET`), then
//!              reopen and remember when this space last verified;
//!   rollback → the target never verified: make the previous space active again, put the old
//!              node back, verify it and reopen — or trip so the normal radar flow takes over.
//! A crash mid-switch leaves the in-flight marker; the app calls `rollback` on next launch.

use crate::config::ShieldConfig;
use crate::gate_ipc::send_gate_control;
use crate::probe::ChannelProbe;
use crate::profiles::{load_profiles, switch_active_profile_paused, IdentityProfile, ProfileStoreSnapshot};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::time::{Duration, Instant};

const INFLIGHT_FILE: &str = "space-switch-inflight.json";
const VERIFIED_FILE: &str = "space-verified.json";
pub const PAUSE_REASON: &str = "space_switch";
const VERIFY_BUDGET: Duration = Duration::from_secs(14);
const RETRY_EVERY: Duration = Duration::from_millis(700);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpaceSwitchInflight {
    pub from_id: String,
    pub to_id: String,
    /// Selector group + node in effect BEFORE the switch (restored on rollback).
    pub prev_group: Option<String>,
    pub prev_node: Option<String>,
    pub started_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpaceSwitchOutcome {
    pub ok: bool,
    /// `begun` | `verified` | `returned` | `failed`
    pub stage: String,
    pub message: String,
    pub from_name: String,
    pub to_name: String,
    pub expected_ip: Option<String>,
    pub observed_ip: Option<String>,
    pub store: ProfileStoreSnapshot,
}

/// Unix seconds at which each space last passed the three-point check (UI: 「上次核验」).
pub type SpaceVerifiedMap = HashMap<String, i64>;

fn outcome(cfg: &ShieldConfig, ok: bool, stage: &str, message: String, names: (&str, &str), ips: (Option<String>, Option<String>)) -> SpaceSwitchOutcome {
    SpaceSwitchOutcome {
        ok,
        stage: stage.into(),
        message,
        from_name: names.0.into(),
        to_name: names.1.into(),
        expected_ip: ips.0,
        observed_ip: ips.1,
        store: load_profiles(cfg),
    }
}

pub fn load_inflight(cfg: &ShieldConfig) -> Option<SpaceSwitchInflight> {
    fs::read_to_string(cfg.config_dir.join(INFLIGHT_FILE)).ok().and_then(|s| serde_json::from_str(&s).ok())
}

fn clear_inflight(cfg: &ShieldConfig) {
    let _ = fs::remove_file(cfg.config_dir.join(INFLIGHT_FILE));
}

pub fn load_verified(cfg: &ShieldConfig) -> SpaceVerifiedMap {
    fs::read_to_string(cfg.config_dir.join(VERIFIED_FILE)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn remember_verified(cfg: &ShieldConfig, id: &str) {
    let mut m = load_verified(cfg);
    m.insert(id.to_string(), crate::shield_events::now_ts());
    let known: Vec<String> = load_profiles(cfg).profiles.into_iter().map(|p| p.id).collect();
    m.retain(|k, _| known.contains(k));
    cfg.write_cache_json(VERIFIED_FILE, &m);
}

fn profile(store: &ProfileStoreSnapshot, id: &str) -> Option<IdentityProfile> {
    store.profiles.iter().find(|p| p.id == id).cloned()
}

/// Percent-encode one path segment (group / node names carry emoji, CJK and spaces).
pub fn encode_segment(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{:02X}", b),
        })
        .collect()
}

/// `now` of a mihomo Selector group (None when the controller or group is unavailable).
pub fn selected_node(cfg: &ShieldConfig, group: &str) -> Option<String> {
    let r = crate::mihomo_ctl::request(cfg, "GET", &format!("/proxies/{}", encode_segment(group)), None);
    if !r.ok {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(&r.body).ok()?;
    v.get("now").and_then(|n| n.as_str()).map(String::from)
}

pub fn select_node(cfg: &ShieldConfig, group: &str, node: &str) -> bool {
    let body = serde_json::json!({ "name": node }).to_string();
    crate::mihomo_ctl::request(cfg, "PUT", &format!("/proxies/{}", encode_segment(group)), Some(&body)).ok
}

fn bound_selection(p: &IdentityProfile) -> Option<(String, String)> {
    match (p.mihomo_group.as_deref(), p.mihomo_node.as_deref()) {
        (Some(g), Some(n)) if !g.is_empty() && !n.is_empty() => Some((g.to_string(), n.to_string())),
        _ => None,
    }
}

/// Close the apps that still carry the previous space's login: Claude Desktop gets SIGTERM
/// (Electron quits cleanly), then the hard sweep; Aegis is stopped the usual way.
fn close_space_apps(cfg: &ShieldConfig) {
    if !crate::aegis_install::is_real_home(cfg) {
        return;
    }
    crate::aegis_install::stop_running_aegis(cfg);
    let pids = crate::proc_audit::find_all_claude_desktop_bundle_pids();
    if pids.is_empty() {
        return;
    }
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    for pid in pids.iter().filter_map(|p| p.parse::<i32>().ok()) {
        // SAFETY: plain signal delivery to a PID we just enumerated.
        let _ = unsafe { kill(pid, 15) };
    }
    let deadline = Instant::now() + Duration::from_millis(2500);
    while Instant::now() < deadline && !crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty() {
        std::thread::sleep(Duration::from_millis(100));
    }
    if !crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty() {
        crate::guard::kill_claude_desktop();
    }
}

pub fn begin(cfg: &ShieldConfig, to_id: &str) -> SpaceSwitchOutcome {
    let store = load_profiles(cfg);
    let Some(target) = profile(&store, to_id.trim()) else {
        return outcome(cfg, false, "failed", "没有找到这个身份空间".into(), ("", ""), (None, None));
    };
    let from = profile(&store, &store.active_profile_id).unwrap_or_else(|| target.clone());
    let names = (from.name.as_str(), target.name.as_str());
    if target.id == from.id {
        return outcome(cfg, true, "verified", format!("你已经在「{}」里了", target.name), names, (Some(target.expected_ip.clone()), None));
    }
    if load_inflight(cfg).is_some() || crate::node_switch_exec::load_inflight(cfg).is_some() {
        return outcome(cfg, false, "failed", "上一次切换还没完成，请稍等几秒再试".into(), names, (None, None));
    }

    // Remember what the proxy uses NOW so a failed entry can put it back exactly.
    let group = bound_selection(&target).map(|(g, _)| g).or_else(|| bound_selection(&from).map(|(g, _)| g));
    let prev_node = group.as_deref().and_then(|g| selected_node(cfg, g));
    let marker = SpaceSwitchInflight {
        from_id: from.id.clone(),
        to_id: target.id.clone(),
        prev_group: group.filter(|_| prev_node.is_some()),
        prev_node,
        started_at: crate::shield_events::now_ts(),
    };
    let _ = fs::create_dir_all(&cfg.config_dir);
    if fs::write(cfg.config_dir.join(INFLIGHT_FILE), serde_json::to_string(&marker).unwrap_or_default()).is_err() {
        return outcome(cfg, false, "failed", "无法记录切换状态，已取消".into(), names, (None, None));
    }
    if cfg.gate_enabled {
        if let Err(e) = send_gate_control(cfg, "pause", Some(PAUSE_REASON)) {
            clear_inflight(cfg);
            return outcome(cfg, false, "failed", format!("无法暂停 Claude 访问，已取消切换：{}", e), names, (None, None));
        }
    }
    crate::exit_lease::invalidate_verified_exit_lease(cfg);
    close_space_apps(cfg);

    let switched = switch_active_profile_paused(cfg, &target.id);
    if !switched.ok {
        // Nothing changed on disk: put the gate back the way the radar expects it.
        let _ = send_gate_control(cfg, "trip", Some("ip_drift"));
        clear_inflight(cfg);
        return outcome(cfg, false, "failed", switched.message, names, (None, None));
    }
    if let Some((g, n)) = bound_selection(&target) {
        if marker.prev_node.as_deref() != Some(n.as_str()) {
            let _ = select_node(cfg, &g, &n);
        }
    }
    crate::shield_events::record_now(cfg, crate::shield_events::kind::PROFILE_SWITCH, "");
    outcome(cfg, true, "begun", format!("正在进入「{}」", target.name), names, (Some(target.expected_ip.clone()), None))
}

async fn probe_three(cfg: &ShieldConfig) -> (ChannelProbe, ChannelProbe, ChannelProbe) {
    let mut pool = crate::probe_pool::ProbePool::new(cfg);
    pool.probe_gate(cfg, true).await
}

/// Probe until the ACTIVE space's bound exit passes the three-point check or the budget ends.
/// Returns `(verified, last observed proxy exit)`.
pub fn verify_active_exit(budget: Duration) -> (bool, Option<String>) {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        return (false, None);
    };
    let deadline = Instant::now() + budget;
    let mut observed = None;
    loop {
        let cfg = ShieldConfig::load();
        let left = deadline.saturating_duration_since(Instant::now());
        let probes = rt.block_on(async { tokio::time::timeout(left.max(Duration::from_secs(2)), probe_three(&cfg)).await.ok() });
        if let Some((p, t, e)) = probes {
            if p.reachable {
                observed = Some(p.ip.clone());
            }
            let gate = crate::evaluate_gate_with_probes(&cfg, p, t, e, 0);
            if gate.ok {
                crate::exit_lease::sync_verified_exit_lease_from_gate(&cfg, &gate);
                return (true, observed);
            }
        }
        if Instant::now() + RETRY_EVERY >= deadline {
            return (false, observed);
        }
        std::thread::sleep(RETRY_EVERY);
    }
}

pub fn verify(cfg: &ShieldConfig) -> SpaceSwitchOutcome {
    let Some(marker) = load_inflight(cfg) else {
        return outcome(cfg, false, "failed", "没有进行中的切换".into(), ("", ""), (None, None));
    };
    let store = load_profiles(cfg);
    let from_name = profile(&store, &marker.from_id).map(|p| p.name).unwrap_or_default();
    let Some(target) = profile(&store, &marker.to_id) else {
        return rollback(cfg);
    };
    let (ok, observed) = verify_active_exit(VERIFY_BUDGET);
    let names = (from_name.as_str(), target.name.as_str());
    if !ok {
        return outcome(cfg, false, "failed", "出口核验没有通过".into(), names, (Some(target.expected_ip.clone()), observed));
    }
    let fresh = ShieldConfig::load();
    let _ = send_gate_control(&fresh, "open", None);
    clear_inflight(cfg);
    remember_verified(cfg, &target.id);
    outcome(cfg, true, "verified", format!("已进入「{}」，出口 {} 核验通过", target.name, target.expected_ip), names, (Some(target.expected_ip.clone()), observed))
}

/// Return to the space we came from (after a failed verify, or on launch after a crash).
pub fn rollback(cfg: &ShieldConfig) -> SpaceSwitchOutcome {
    let Some(marker) = load_inflight(cfg) else {
        return outcome(cfg, false, "failed", "没有进行中的切换".into(), ("", ""), (None, None));
    };
    let store = load_profiles(cfg);
    let to_name = profile(&store, &marker.to_id).map(|p| p.name).unwrap_or_default();
    let (expected, attempted) = (profile(&store, &marker.to_id).map(|p| p.expected_ip), to_name.clone());
    let Some(from) = profile(&store, &marker.from_id).or_else(|| store.profiles.first().cloned()) else {
        clear_inflight(cfg);
        return outcome(cfg, false, "failed", "没有可以返回的身份空间".into(), ("", &attempted), (expected, None));
    };
    close_space_apps(cfg);
    let _ = switch_active_profile_paused(cfg, &from.id);
    match (marker.prev_group.as_deref(), marker.prev_node.as_deref(), bound_selection(&from)) {
        (Some(g), Some(n), _) => {
            let _ = select_node(cfg, g, n);
        }
        (_, _, Some((g, n))) => {
            let _ = select_node(cfg, &g, &n);
        }
        _ => {}
    }
    let fresh = ShieldConfig::load();
    let (ok, _) = verify_active_exit(Duration::from_secs(10));
    clear_inflight(cfg);
    let names = (from.name.as_str(), attempted.as_str());
    if ok {
        let _ = send_gate_control(&fresh, "open", None);
        remember_verified(cfg, &from.id);
        outcome(cfg, true, "returned", format!("已回到「{}」，访问已恢复", from.name), names, (expected, None))
    } else {
        // Hand over to the radar: it reopens only after a verified exit.
        let _ = send_gate_control(&fresh, "trip", Some("ip_drift"));
        outcome(cfg, false, "returned", format!("已回到「{}」，它的出口暂时没通过核验，保持断开，恢复后会自动放行", from.name), names, (expected, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{upsert_profile, ProfileUpsertInput};

    fn temp_cfg(tag: &str) -> (ShieldConfig, std::path::PathBuf) {
        let home = std::env::temp_dir().join(format!("cs-space-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).expect("mkdir");
        (ShieldConfig::from_home(home.clone()), home)
    }

    #[test]
    fn segment_encoding_survives_emoji_and_spaces() {
        assert_eq!(encode_segment("Proxy"), "Proxy");
        assert_eq!(encode_segment("🇯🇵 日本 01"), "%F0%9F%87%AF%F0%9F%87%B5%20%E6%97%A5%E6%9C%AC%2001");
        assert_eq!(encode_segment("a/b?c"), "a%2Fb%3Fc");
    }

    #[test]
    fn begin_refuses_unknown_space_and_concurrent_switch_without_touching_state() {
        let (cfg, home) = temp_cfg("begin");
        assert!(!begin(&cfg, "id-missing").ok);
        assert!(load_inflight(&cfg).is_none());
        let created = upsert_profile(&cfg, ProfileUpsertInput { id: None, name: "工作".into(), color: "violet".into(), expected_ip: "203.0.113.7".into(), proxy_port: 7897, target_tz: "Asia/Tokyo".into(), mihomo_group: None, mihomo_node: None });
        assert!(created.ok);
        assert_eq!(created.store.profiles[1].color, "violet");
        let target = created.store.profiles[1].id.clone();
        let marker = SpaceSwitchInflight { from_id: "primary".into(), to_id: target.clone(), prev_group: None, prev_node: None, started_at: 0 };
        fs::create_dir_all(&cfg.config_dir).expect("cfg dir");
        fs::write(cfg.config_dir.join(INFLIGHT_FILE), serde_json::to_string(&marker).expect("json")).expect("write");
        let busy = begin(&cfg, &target);
        assert!(!busy.ok && busy.message.contains("还没完成"));
        assert_eq!(load_profiles(&cfg).active_profile_id, created.store.active_profile_id);
        let _ = fs::remove_dir_all(home);
    }

    #[test]
    fn verified_memory_drops_deleted_spaces() {
        let (cfg, home) = temp_cfg("verified");
        fs::create_dir_all(&cfg.config_dir).expect("cfg dir");
        let mut m = SpaceVerifiedMap::new();
        m.insert("id-gone".into(), 1);
        cfg.write_cache_json(VERIFIED_FILE, &m);
        remember_verified(&cfg, "primary");
        let after = load_verified(&cfg);
        assert!(after.contains_key("primary") && !after.contains_key("id-gone"));
        let _ = fs::remove_dir_all(home);
    }

    #[test]
    fn desktop_data_is_separate_for_every_space_but_the_primary() {
        let (cfg, home) = temp_cfg("desktop");
        let created = upsert_profile(&cfg, ProfileUpsertInput { id: None, name: "副号".into(), color: "coral".into(), expected_ip: "198.51.100.4".into(), proxy_port: 7897, target_tz: "America/New_York".into(), mihomo_group: None, mihomo_node: None });
        let (primary, second) = (&created.store.profiles[0], &created.store.profiles[1]);
        assert!(crate::profiles::desktop_user_data_dir(&cfg, primary).is_none());
        let dir = crate::profiles::desktop_user_data_dir(&cfg, second).expect("space dir");
        assert!(dir.starts_with(cfg.config_dir.join("profiles").join(&second.id)));
        let _ = fs::remove_dir_all(home);
    }
}
