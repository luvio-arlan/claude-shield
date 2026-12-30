//! Crash-recoverable identity switches: pause, change route, verify or roll back.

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
    /// `GLOBAL` selection before the switch (restored on rollback when switching in global mode).
    #[serde(default)]
    pub prev_global: Option<String>,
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
        store: load_profiles(&ShieldConfig::from_home(cfg.home_dir.clone())),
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

/// True when the active selector state already steers traffic to `(group, node)`.
pub(crate) fn selection_already_active(
    group: &str,
    node: &str,
    prev_node: Option<&str>,
    global_mode: bool,
    prev_global: Option<&str>,
) -> bool {
    let group_same = prev_node == Some(node);
    let global_same = !global_mode
        || prev_global == Some(node)
        || (prev_global == Some(group) && group_same);
    group_same && global_same
}

/// Switch `(group, node)` and, in Mihomo `global` mode, also update `GLOBAL` so traffic rides it.
pub(crate) fn apply_node_selection(cfg: &ShieldConfig, group: &str, node: &str, global_mode: bool) -> bool {
    let group_ok = select_node(cfg, group, node);
    if global_mode {
        select_node(cfg, "GLOBAL", node) || (group_ok && select_node(cfg, "GLOBAL", group))
    } else {
        group_ok
    }
}

/// Restore previous selector state (`group` first so `GLOBAL -> group` sees the restored leaf).
pub(crate) fn restore_node_selection(
    cfg: &ShieldConfig,
    group: Option<&str>,
    prev_node: Option<&str>,
    prev_global: Option<&str>,
) {
    if let (Some(g), Some(p)) = (group, prev_node) {
        let _ = select_node(cfg, g, p);
    }
    if let Some(pg) = prev_global {
        let _ = select_node(cfg, "GLOBAL", pg);
    }
}

fn bound_selection(p: &IdentityProfile) -> Option<(String, String)> {
    match (p.mihomo_group.as_deref(), p.mihomo_node.as_deref()) {
        (Some(g), Some(n)) if !g.is_empty() && !n.is_empty() => Some((g.to_string(), n.to_string())),
        _ => None,
    }
}

/// Close the apps that still carry the previous space's login: Aegis, Claude Desktop (SIGTERM then
/// hard sweep), and active Claude Code CLI sessions so no old-identity session talks over the new IP.
#[cfg(windows)] pub(crate) fn close_space_apps(cfg:&ShieldConfig){ if crate::aegis_install::is_real_home(cfg){crate::aegis_install::stop_running_aegis(cfg);crate::guard::kill_claude_sessions(cfg,true);} }
#[cfg(unix)] pub(crate) fn close_space_apps(cfg: &ShieldConfig) {
    if !crate::aegis_install::is_real_home(cfg) {
        return;
    }
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    crate::aegis_install::stop_running_aegis(cfg);

    let desktop_pids = crate::proc_audit::find_all_claude_desktop_bundle_pids();
    let cli_pids = crate::proc_audit::inspect_claude_processes(cfg.client_proxy_port()).active_cli_pids;
    for pid in desktop_pids
        .iter()
        .chain(cli_pids.iter())
        .filter_map(|p| p.parse::<i32>().ok())
        .filter(|&p| p > 1 && p != std::process::id() as i32)
    {
        // SAFETY: plain SIGTERM delivery to PIDs we just enumerated.
        let _ = unsafe { kill(pid, 15) };
    }
    if !desktop_pids.is_empty() || !cli_pids.is_empty() {
        let deadline = Instant::now() + Duration::from_millis(2500);
        while Instant::now() < deadline {
            let desktop_alive = !crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty();
            let cli_alive = cli_pids
                .iter()
                .filter_map(|p| p.parse::<i32>().ok())
                .any(|p| unsafe { kill(p, 0) } == 0);
            if !desktop_alive && !cli_alive {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if !crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty() {
            crate::guard::kill_claude_desktop();
        }
        if !cli_pids.is_empty() {
            let still_alive: Vec<String> = cli_pids
                .into_iter()
                .filter(|p| p.parse::<i32>().map(|pid| unsafe { kill(pid, 0) } == 0).unwrap_or(false))
                .collect();
            if !still_alive.is_empty() {
                let _ = crate::proc_audit::kill_live_claude_pids(&still_alive);
            }
        }
        for _ in 0..10 {
            if crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

pub(crate) fn acquire_route_op_lock(cfg: &ShieldConfig) -> Result<fs::File, String> {
    let lock = crate::platform::open_private_lock(&cfg.config_dir.join("route-op.lock")).map_err(|e| e.to_string())?;
    lock.try_lock().map_err(|e| format!("无法锁定路由操作：{e}"))?;
    Ok(lock)
}

pub fn begin(cfg: &ShieldConfig, to_id: &str) -> SpaceSwitchOutcome {
    let _route = match acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(e) => return outcome(cfg, false, "failed", e, ("", ""), (None, None)),
    };
    let store = load_profiles(cfg);
    let Some(target) = profile(&store, to_id.trim()) else {
        return outcome(cfg, false, "failed", "没有找到这个身份空间".into(), ("", ""), (None, None));
    };
    let from = profile(&store, &store.active_profile_id).unwrap_or_else(|| target.clone());
    let names = (from.name.as_str(), target.name.as_str());
    if crate::space_exit::probe_in_progress_locked(cfg) || load_inflight(cfg).is_some() || crate::node_switch_exec::load_inflight(cfg).is_some() {
        return outcome(cfg, false, "failed", "上一次切换还没完成，请稍等几秒再试".into(), names, (None, None));
    }
    let path = cfg.config_dir.join(INFLIGHT_FILE);
    match fs::read(&path) {
        Ok(bytes) => {
            if serde_json::from_slice::<SpaceSwitchInflight>(&bytes).is_ok() {
                return outcome(cfg, false, "failed", "上一次切换还没完成".into(), names, (None, None));
            }
            if let Err(e) = fs::remove_file(&path) {
                return outcome(cfg, false, "failed", e.to_string(), names, (None, None));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return outcome(cfg, false, "failed", e.to_string(), names, (None, None)),
    }
    if target.id == from.id {
        return outcome(cfg, true, "verified", format!("你已经在「{}」里了", target.name), names, (Some(target.expected_ip.clone()), None));
    }

    if let Err(message) = crate::space_exit::check_upstream(cfg, target.proxy_port) {
        return outcome(cfg, false, "failed", message.into(), names, (None, None));
    }
    // Remember what the proxy uses NOW so a failed entry can put it back exactly.
    let global_mode = crate::mihomo_ctl::runtime_config(cfg)
        .and_then(|r| r.mode)
        .as_deref()
        == Some("global");
    let group = bound_selection(&target).map(|(g, _)| g).or_else(|| bound_selection(&from).map(|(g, _)| g));
    let prev_node = group.as_deref().and_then(|g| selected_node(cfg, g));
    let prev_global = if global_mode { selected_node(cfg, "GLOBAL") } else { None };
    let marker = SpaceSwitchInflight {
        from_id: from.id.clone(),
        to_id: target.id.clone(),
        prev_group: group.filter(|_| prev_node.is_some()),
        prev_node,
        prev_global,
        started_at: crate::shield_events::now_ts(),
    };
    let written = serde_json::to_vec(&marker).map_err(std::io::Error::from)
        .and_then(|bytes| crate::fs_atomic::write_atomic(&path, &bytes, 0o600));
    if let Err(e) = written {
        return outcome(cfg, false, "failed", format!("无法记录切换状态：{e}"), names, (None, None));
    }
    if cfg.gate_enabled {
        if let Err(e) = send_gate_control(cfg, "pause_switch", Some(PAUSE_REASON)) {
            clear_inflight(cfg);
            return outcome(cfg, false, "failed", format!("无法暂停 Claude 访问，已取消切换：{}", e), names, (None, None));
        }
    }
    crate::exit_lease::invalidate_verified_exit_lease(cfg);
    close_space_apps(cfg);

    let switched = switch_active_profile_paused(cfg, &target.id);
    if !switched.ok {
        let _ = send_gate_control(cfg, "trip_switch", Some(PAUSE_REASON));
        clear_inflight(cfg);
        return outcome(cfg, false, "failed", switched.message, names, (None, None));
    }
    if let Some((g, n)) = bound_selection(&target) {
        if !selection_already_active(
            &g,
            &n,
            marker.prev_node.as_deref(),
            global_mode,
            marker.prev_global.as_deref(),
        ) {
            let _ = apply_node_selection(cfg, &g, &n, global_mode);
        }
    }
    outcome(cfg, true, "begun", format!("正在进入「{}」", target.name), names, (Some(target.expected_ip.clone()), None))
}

/// Probe until the ACTIVE space's bound exit passes the three-point check or the budget ends.
/// Hermetic (reloads from `base_cfg.home_dir`) and reuses one `ProbePool` across retry ticks.
/// Returns `(verified, last observed proxy exit)`.
pub fn verify_active_exit(base_cfg: &ShieldConfig, budget: Duration) -> (bool, Option<String>) {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        return (false, None);
    };
    let deadline = Instant::now() + budget;
    let mut observed = None;
    let fresh0 = ShieldConfig::from_home(base_cfg.home_dir.clone());
    let mut pool = crate::probe_pool::ProbePool::new(&fresh0);
    let mut first = true;
    loop {
        let cfg = ShieldConfig::from_home(base_cfg.home_dir.to_path_buf());
        let left = deadline.saturating_duration_since(Instant::now());
        let reset = !first;
        first = false;
        let probes: Option<(ChannelProbe, ChannelProbe, ChannelProbe)> = rt.block_on(async {
            tokio::time::timeout(left.max(Duration::from_secs(2)), pool.probe_gate(&cfg, reset))
                .await
                .ok()
        });
        if let Some((p, t, e)) = probes {
            let p_reachable = p.reachable;
            let gate = crate::evaluate_gate_with_probes(&cfg, p, t, e, 0);
            if p_reachable {
                observed = Some(gate.proxy_ip.to_owned());
            }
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
    let _route = match acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(e) => return outcome(cfg, false, "failed", e, ("", ""), (None, None)),
    };
    let Some(marker) = load_inflight(cfg) else {
        return outcome(cfg, false, "failed", "没有进行中的切换".into(), ("", ""), (None, None));
    };
    let store = load_profiles(cfg);
    let from_name = profile(&store, &marker.from_id).map(|p| p.name).unwrap_or_default();
    let Some(target) = profile(&store, &marker.to_id).filter(|_| store.active_profile_id == marker.to_id) else {
        return outcome(cfg, false, "failed", "当前空间与切换记录不一致，暂时无法核验".into(), (&from_name, ""), (None, None));
    };
    let (ok, observed) = verify_active_exit(cfg, VERIFY_BUDGET);
    let names = (from_name.as_str(), target.name.as_str());
    if !ok {
        return outcome(cfg, false, "failed", "出口核验没有通过".into(), names, (Some(target.expected_ip.clone()), observed));
    }
    let fresh = ShieldConfig::from_home(cfg.home_dir.clone());
    if fresh.gate_enabled {
        if let Err(e) = send_gate_control(&fresh, "open_switch", Some(PAUSE_REASON)) {
            let st = crate::gate_ipc::query_gate_status_brief(&fresh);
            if !(st.running && st.mode == "open") {
                return outcome(cfg, false, "failed", format!("出口核验通过，但恢复 0ms 闸门失败：{}", e), names, (Some(target.expected_ip.clone()), observed));
            }
        }
    }
    clear_inflight(cfg);
    remember_verified(cfg, &target.id);
    if !target.expected_ip.is_empty() && target.expected_ip != "未配置" {
        let _ = crate::fs_atomic::write_atomic(&cfg.config_dir.join("last_launch_ip"), format!("{}\n", target.expected_ip).as_bytes(), 0o600);
    }
    outcome(cfg, true, "verified", format!("已进入「{}」，出口 {} 核验通过", target.name, target.expected_ip), names, (Some(target.expected_ip.clone()), observed))
}

/// Return to the space we came from (after a failed verify, or on launch after a crash).
pub fn rollback(cfg: &ShieldConfig) -> SpaceSwitchOutcome {
    let _route = match acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(e) => return outcome(cfg, false, "failed", e, ("", ""), (None, None)),
    };
    rollback_locked(cfg)
}

fn rollback_locked(cfg: &ShieldConfig) -> SpaceSwitchOutcome {
    let Some(marker) = load_inflight(cfg) else {
        return outcome(cfg, false, "failed", "没有进行中的切换".into(), ("", ""), (None, None));
    };
    let store = load_profiles(cfg);
    let to_name = profile(&store, &marker.to_id).map(|p| p.name).unwrap_or_default();
    let (expected, attempted) = (profile(&store, &marker.to_id).map(|p| p.expected_ip), to_name.clone());
    let Some(from) = profile(&store, &marker.from_id) else {
        let _ = send_gate_control(cfg, "trip_switch", Some(PAUSE_REASON));
        clear_inflight(cfg);
        return outcome(cfg, false, "failed", "没有可以返回的身份空间".into(), ("", &attempted), (expected, None));
    };
    close_space_apps(cfg);
    let switched = switch_active_profile_paused(cfg, &from.id);
    if !switched.ok {
        let _ = send_gate_control(cfg, "trip_switch", Some(PAUSE_REASON));
        return outcome(cfg, false, "failed", switched.message, (&from.name, &attempted), (expected, None));
    }
    match (marker.prev_group.as_deref(), marker.prev_node.as_deref(), bound_selection(&from)) {
        (Some(g), Some(n), _) => restore_node_selection(cfg, Some(g), Some(n), marker.prev_global.as_deref()),
        (_, _, Some((g, n))) => {
            if let Some(pg) = marker.prev_global.as_deref() {
                restore_node_selection(cfg, Some(&g), Some(&n), Some(pg));
            } else {
                let global_mode = crate::mihomo_ctl::runtime_config(cfg)
                    .and_then(|r| r.mode)
                    .as_deref()
                    == Some("global");
                let _ = apply_node_selection(cfg, &g, &n, global_mode);
            }
        }
        _ => restore_node_selection(cfg, None, None, marker.prev_global.as_deref()),
    }
    let fresh = ShieldConfig::from_home(cfg.home_dir.clone());
    let (ok, _) = verify_active_exit(&fresh, Duration::from_secs(10));
    let names = (from.name.as_str(), attempted.as_str());
    if ok && (!fresh.gate_enabled || send_gate_control(&fresh, "open_switch", Some(PAUSE_REASON)).is_ok()) {
        clear_inflight(cfg);
        remember_verified(cfg, &from.id);
        if !from.expected_ip.is_empty() && from.expected_ip != "未配置" {
            let _ = crate::fs_atomic::write_atomic(&cfg.config_dir.join("last_launch_ip"), format!("{}\n", from.expected_ip).as_bytes(), 0o600);
        }
        outcome(cfg, true, "returned", format!("已回到「{}」，访问已恢复", from.name), names, (expected, None))
    } else {
        // Hand over to the radar: it reopens only after a verified exit.
        let _ = send_gate_control(&fresh, "trip_switch", Some(PAUSE_REASON));
        clear_inflight(cfg);
        outcome(cfg, false, "returned", format!("已回到「{}」，无法确认访问已恢复，保持断开，恢复后会自动放行", from.name), names, (expected, None))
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
    fn shared_route_lock_blocks_all_starters_and_invalid_marker_is_recoverable() {
        let (cfg, home) = temp_cfg("route-lock");
        let lock = acquire_route_op_lock(&cfg).unwrap();
        assert!(!begin(&cfg, "primary").ok);
        assert!(crate::node_switch_exec::begin(&cfg, "g", "a", "b", "US").message.contains("锁定"));
        assert!(crate::space_exit::measure(&cfg, None, 7897, None, None).message.contains("锁定"));
        drop(lock);
        let path = cfg.config_dir.join(INFLIGHT_FILE);
        fs::write(&path, "{").unwrap();
        assert!(begin(&cfg, "primary").ok && !path.exists());
        let marker = SpaceSwitchInflight { from_id: "primary".into(), to_id: "other".into(), prev_group: None, prev_node: None, prev_global: None, started_at: 0 };
        fs::write(path, serde_json::to_vec(&marker).unwrap()).unwrap();
        fs::write(cfg.config_dir.join("profiles.json"), "{").unwrap();
        assert!(!verify(&cfg).ok);
        assert!(!rollback(&cfg).ok);
        assert_eq!(load_inflight(&cfg), Some(marker));
        fs::remove_dir_all(home).unwrap();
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
        let marker = SpaceSwitchInflight { from_id: "primary".into(), to_id: target.clone(), prev_group: None, prev_node: None, prev_global: None, started_at: 0 };
        fs::create_dir_all(&cfg.config_dir).expect("cfg dir");
        fs::write(cfg.config_dir.join(INFLIGHT_FILE), serde_json::to_string(&marker).expect("json")).expect("write");
        assert!(!begin(&cfg, "primary").ok);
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
    fn selection_active_check_accounts_for_global_mode_and_inflight_backcompat() {
        assert!(selection_already_active("IpEqual", "NodeA", Some("NodeA"), false, None));
        assert!(!selection_already_active("IpEqual", "NodeB", Some("NodeA"), false, None));
        assert!(!selection_already_active("IpEqual", "NodeA", Some("NodeA"), true, Some("OtherNode")));
        assert!(selection_already_active("IpEqual", "NodeA", Some("NodeA"), true, Some("NodeA")));
        assert!(selection_already_active("IpEqual", "NodeA", Some("NodeA"), true, Some("IpEqual")));
        assert!(!selection_already_active("IpEqual", "NodeB", Some("NodeA"), true, Some("IpEqual")));

        let legacy = r#"{"from_id":"primary","to_id":"s2","prev_group":"IpEqual","prev_node":"NodeA","started_at":1}"#;
        let parsed: SpaceSwitchInflight = serde_json::from_str(legacy).expect("legacy inflight");
        assert_eq!(parsed.prev_global, None);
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
