//! 身份空间 — measuring a space's REAL exit before it can be saved, plus the single FFI entry for
//! every space action (`claude_shield_space_json`).
//!
//! A space is only saved with an exit IP that Shield itself measured through that node a moment
//! ago (`guard_upsert`). Typing an address that does not exist can therefore never produce a space
//! that trips the gate on entry. Measuring a node that shares the active proxy port means routing
//! through it for a few seconds: the gate is PAUSED for that time, the previous node is put back,
//! and access reopens only after the active exit verifies again (fail closed throughout).

use crate::config::ShieldConfig;
use crate::gate_ipc::send_gate_control;
use crate::probe::ChannelProbe;
use crate::profiles::load_profiles;
use crate::purity_score::is_region_supported;
use crate::space_switch::{select_node, selected_node, verify_active_exit};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const MEASURED_TTL: Duration = Duration::from_secs(30 * 60);
pub const PROBE_REASON: &str = "space_probe";
const PROBE_MARKER: &str = "space-probe-inflight";
/// A live exit probe never holds the gate longer than this (1.5s settle + 15s probe + 8s verify).
const PROBE_MARKER_MAX_AGE: Duration = Duration::from_secs(120);

/// True while an exit probe is (plausibly) still holding the gate paused in some process.
pub fn probe_in_progress(cfg: &ShieldConfig) -> bool {
    std::fs::metadata(cfg.config_dir.join(PROBE_MARKER))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < PROBE_MARKER_MAX_AGE)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpaceExitMeasurement {
    pub ok: bool,
    pub message: String,
    pub exit_ip: String,
    pub country_code: String,
    pub city: String,
    pub detected_tz: String,
    pub isp: String,
    pub proxy_port: u16,
    /// `"exact"` | `"subnet24"` when this exit matches a recently purified (burned) IP or `/24` subnet.
    #[serde(default)]
    pub burned_match: Option<String>,
    #[serde(default)]
    pub burned_detail: Option<String>,
}

fn measured() -> &'static Mutex<HashMap<String, Instant>> {
    static M: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    M.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn remember_measured(ip: &str) {
    if let Ok(mut m) = measured().lock() {
        m.retain(|_, t| t.elapsed() < MEASURED_TTL);
        m.insert(ip.to_string(), Instant::now());
    }
}

pub fn was_measured(ip: &str) -> bool {
    measured().lock().map(|m| m.get(ip).map(|t| t.elapsed() < MEASURED_TTL).unwrap_or(false)).unwrap_or(false)
}

/// FFI-side guard for creating a space or changing its exit: the IP must come from `measure`.
/// Name / color / node-binding edits that keep the exit pass untouched.
pub fn guard_upsert(cfg: &ShieldConfig, id: Option<&str>, expected_ip: &str) -> Result<(), String> {
    let ip = expected_ip.trim();
    let unchanged = id
        .filter(|s| !s.trim().is_empty())
        .and_then(|id| load_profiles(cfg).profiles.into_iter().find(|p| p.id == id.trim()))
        .map(|p| p.expected_ip == ip)
        .unwrap_or(false);
    if unchanged || was_measured(ip) {
        Ok(())
    } else {
        Err("这个出口还没经过检测。请先点「检测出口」，让 Shield 实际连一次这个节点，确认它真实可用".into())
    }
}

fn fail(message: impl Into<String>, port: u16) -> SpaceExitMeasurement {
    SpaceExitMeasurement { ok: false, message: message.into(), exit_ip: String::new(), country_code: String::new(), city: String::new(), detected_tz: String::new(), isp: String::new(), proxy_port: port, burned_match: None, burned_detail: None }
}

/// Pure judgement of a measurement (unit-tested): reachable, the three points agree, and a
/// supported region. Shared exits across spaces are permitted (surfaced in `measure`).
pub fn judge(port: u16, probes: (ChannelProbe, ChannelProbe, ChannelProbe)) -> Result<(String, String), String> {
    let (proxy, tun, edge) = probes;
    if !proxy.reachable || proxy.ip.is_empty() {
        return Err(format!("通过本地端口 {} 连不上 Claude。请确认代理软件已打开、这个节点可用", port));
    }
    if !tun.reachable || tun.ip.is_empty() {
        return Err("系统全局 / TUN 通道无法连通。请先在代理软件里打开全局或 TUN 模式再检测".into());
    }
    if tun.ip != proxy.ip {
        return Err(format!("系统全局出口是 {}，和这个节点的出口 {} 不一致。请让代理软件的全局 / TUN 模式也走这个节点组，否则进入空间时核验不会通过", tun.ip, proxy.ip));
    }
    if !edge.reachable || edge.ip != proxy.ip {
        return Err(format!("Claude 看到的出口是 {}，和代理出口 {} 不一致，这个节点不稳定，换一个试试", edge.ip, proxy.ip));
    }
    let country = edge
        .loc
        .clone()
        .or(proxy.loc.clone())
        .or(tun.loc.clone())
        .unwrap_or_default()
        .to_ascii_uppercase();
    if country.is_empty() {
        return Err("无法确认这个节点的所属国家/地区，安全起见已拒绝保存，请重试或更换节点".into());
    }
    if !is_region_supported(&country) {
        return Err(format!("这个节点在 {}，Claude 不支持这个地区，请换一个节点", country));
    }
    Ok((proxy.ip, country))
}

fn shared_exit_owners(cfg: &ShieldConfig, editing_id: Option<&str>, ip: &str) -> Option<String> {
    let names: Vec<String> = load_profiles(cfg)
        .profiles
        .into_iter()
        .filter(|p| p.expected_ip == ip && Some(p.id.as_str()) != editing_id)
        .map(|p| p.name)
        .collect();
    if names.is_empty() { None } else { Some(names.join("、")) }
}

/// Measure the exit a space would get: `port` = local proxy port, optional mihomo `group`+`node`.
pub fn measure(cfg: &ShieldConfig, editing_id: Option<&str>, port: u16, group: Option<&str>, node: Option<&str>) -> SpaceExitMeasurement {
    let port = if port == 0 { cfg.proxy_port } else { port };
    if crate::space_switch::load_inflight(cfg).is_some() || crate::node_switch_exec::load_inflight(cfg).is_some() {
        return fail("正在切换空间或节点，请等当前切换完成后再检测出口", port);
    }
    let selection = group.zip(node).filter(|(g, n)| !g.is_empty() && !n.is_empty());
    let prev = selection.and_then(|(g, _)| selected_node(cfg, g));
    let must_route = matches!((selection, prev.as_deref()), (Some((_, n)), Some(p)) if p != n);
    if selection.is_some() && prev.is_none() {
        return fail("连不上代理软件的节点组，没法检测这个节点。请确认 Clash Verge / mihomo 正在运行", port);
    }
    let marker = cfg.config_dir.join(PROBE_MARKER);
    if must_route {
        // Marks the pause as ours so launch/wake recovery can tell a live probe from a crashed one.
        let _ = crate::fs_atomic::write_atomic(&marker, b"1\n", 0o600);
        if cfg.gate_enabled && send_gate_control(cfg, "pause", Some(PROBE_REASON)).is_err() {
            let _ = std::fs::remove_file(&marker);
            return fail("无法暂停 Claude 访问，已取消检测", port);
        }
        crate::exit_lease::invalidate_verified_exit_lease(cfg);
        if let Some((g, n)) = selection {
            if !select_node(cfg, g, n) {
                restore_after_probe(cfg, selection.map(|(g, _)| g), prev.as_deref());
                let _ = std::fs::remove_file(&marker);
                return fail(format!("没能在代理软件里选中节点「{}」", n), port);
            }
        }
        std::thread::sleep(Duration::from_millis(1500));
    }

    let mut probe_cfg = cfg.clone();
    probe_cfg.proxy_port = port;
    let result = tokio::runtime::Builder::new_current_thread().enable_all().build().ok().and_then(|rt| {
        rt.block_on(async {
            let task = async {
                let mut pool = crate::probe_pool::ProbePool::new(&probe_cfg);
                let probes = pool.probe_gate(&probe_cfg, true).await;
                let geo = if probes.0.reachable && !probes.0.ip.is_empty() {
                    let pc = crate::probe::build_proxy_client(&probe_cfg, 5).ok();
                    let dc = crate::probe::build_direct_v4_client(5).ok();
                    let mut clients: Vec<&reqwest::Client> = Vec::with_capacity(2);
                    if let Some(ref c) = pc {
                        clients.push(c);
                    }
                    if let Some(ref c) = dc {
                        clients.push(c);
                    }
                    crate::detect::lookup_ip_geo(&clients, &probes.0.ip).await
                } else {
                    (None, None, String::new(), String::new())
                };
                (probes, geo)
            };
            tokio::time::timeout(Duration::from_secs(15), task).await.ok()
        })
    });
    if must_route {
        restore_after_probe(cfg, selection.map(|(g, _)| g), prev.as_deref());
        let _ = std::fs::remove_file(&marker);
    }

    let Some((probes, (tz_opt, _, city, isp))) = result else {
        return fail("检测超时，这个节点可能不可用", port);
    };
    match judge(port, probes) {
        Ok((ip, country)) => {
            remember_measured(&ip);
            let tz = tz_opt.unwrap_or_default();
            let place = if city.is_empty() { country.clone() } else { format!("{} · {}", country, city) };
            let burned = crate::purify_history::check_burned_exit(cfg, &ip);
            let message = match shared_exit_owners(cfg, editing_id, &ip) {
                Some(owner) => format!("检测通过：出口 {}（{}）· 与「{}」共用出口", ip, place, owner),
                None => format!("检测通过：出口 {}（{}）", ip, place),
            };
            SpaceExitMeasurement {
                ok: true,
                message,
                exit_ip: ip,
                country_code: country,
                city,
                detected_tz: tz,
                isp,
                proxy_port: port,
                burned_match: burned.as_ref().map(|b| b.kind.to_string()),
                burned_detail: burned.map(|b| b.detail),
            }
        }
        Err(why) => fail(why, port),
    }
}

/// Put the node in use before the probe back and reopen only once the active exit verifies.
fn restore_after_probe(cfg: &ShieldConfig, group: Option<&str>, prev: Option<&str>) {
    if let (Some(g), Some(p)) = (group, prev) {
        let _ = select_node(cfg, g, p);
    }
    let (ok, _) = verify_active_exit(cfg, Duration::from_secs(8));
    let _ = send_gate_control(cfg, if ok { "open" } else { "trip" }, if ok { None } else { Some("ip_drift") });
}

/// Single FFI entry for every 身份空间 action (keeps `ffi.rs` small): returns JSON.
pub fn dispatch(cfg: &ShieldConfig, action: &str, args: [Option<&str>; 4]) -> Option<String> {
    match action {
        "begin" => serde_json::to_string(&crate::space_switch::begin(cfg, args[0].unwrap_or(""))).ok(),
        "verify" => serde_json::to_string(&crate::space_switch::verify(cfg)).ok(),
        "rollback" => serde_json::to_string(&crate::space_switch::rollback(cfg)).ok(),
        "inflight" => serde_json::to_string(&crate::space_switch::load_inflight(cfg)).ok(),
        "verified" => serde_json::to_string(&crate::space_switch::load_verified(cfg)).ok(),
        "measure" => {
            let port = args[0].and_then(|p| p.trim().parse::<u16>().ok()).unwrap_or(0);
            serde_json::to_string(&measure(cfg, args[3], port, args[1], args[2])).ok()
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{upsert_profile, ProfileUpsertInput};

    fn probe(ip: &str, loc: &str) -> ChannelProbe {
        let mut p = ChannelProbe::unreachable();
        p.reachable = true;
        p.ip = ip.into();
        p.loc = Some(loc.into());
        p
    }

    fn cfg(tag: &str) -> (ShieldConfig, std::path::PathBuf) {
        let home = std::env::temp_dir().join(format!("cs-space-exit-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).expect("mkdir");
        (ShieldConfig::from_home(home.clone()), home)
    }

    #[test]
    fn judge_rejects_unreachable_split_and_banned_exits_and_flags_shared_exit() {
        let (cfg, home) = cfg("judge");
        let made = upsert_profile(&cfg, ProfileUpsertInput { id: None, name: "工作".into(), color: "violet".into(), expected_ip: "203.0.113.20".into(), proxy_port: 7897, target_tz: "Asia/Tokyo".into(), mihomo_group: None, mihomo_node: None });
        let work = made.store.profiles[1].id.clone();
        let ok = judge(7897, (probe("198.51.100.9", "JP"), probe("198.51.100.9", "JP"), probe("198.51.100.9", "JP")));
        assert_eq!(ok, Ok(("198.51.100.9".into(), "JP".into())));
        assert!(judge(7897, (ChannelProbe::unreachable(), probe("1.1.1.1", "US"), probe("1.1.1.1", "US"))).is_err());
        assert!(judge(7897, (probe("198.51.100.9", "JP"), probe("198.51.100.10", "JP"), probe("198.51.100.9", "JP"))).unwrap_err().contains("不一致"));
        assert!(judge(7897, (probe("198.51.100.9", "HK"), probe("198.51.100.9", "HK"), probe("198.51.100.9", "HK"))).unwrap_err().contains("不支持"));
        // Sharing another space's clean exit is allowed and identified cleanly by `shared_exit_owners`.
        let shared = judge(7897, (probe("203.0.113.20", "JP"), probe("203.0.113.20", "JP"), probe("203.0.113.20", "JP")));
        assert_eq!(shared, Ok(("203.0.113.20".into(), "JP".into())));
        assert_eq!(shared_exit_owners(&cfg, None, "203.0.113.20").as_deref(), Some("工作"));
        assert_eq!(shared_exit_owners(&cfg, Some(&work), "203.0.113.20"), None);
        // 3+ spaces on one clean IP disclose every peer, joined in insertion order.
        let a = upsert_profile(&cfg, ProfileUpsertInput { id: None, name: "备用".into(), color: "coral".into(), expected_ip: "203.0.113.20".into(), proxy_port: 7897, target_tz: "Asia/Tokyo".into(), mihomo_group: None, mihomo_node: None });
        let b = upsert_profile(&cfg, ProfileUpsertInput { id: None, name: "副号".into(), color: "jade".into(), expected_ip: "203.0.113.20".into(), proxy_port: 7897, target_tz: "Asia/Tokyo".into(), mihomo_group: None, mihomo_node: None });
        assert!(a.ok && b.ok);
        assert_eq!(shared_exit_owners(&cfg, None, "203.0.113.20").as_deref(), Some("工作、备用、副号"));
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn upsert_guard_demands_a_measured_exit_unless_the_exit_is_unchanged() {
        let (cfg, home) = cfg("guard");
        assert!(guard_upsert(&cfg, None, "192.0.2.77").is_err());
        remember_measured("192.0.2.77");
        assert!(guard_upsert(&cfg, None, "192.0.2.77").is_ok());
        let primary = load_profiles(&cfg).profiles[0].clone();
        assert!(guard_upsert(&cfg, Some(&primary.id), &primary.expected_ip).is_ok());
        assert!(guard_upsert(&cfg, Some(&primary.id), "192.0.2.78").is_err());
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn dispatch_rejects_unknown_actions() {
        let (cfg, home) = cfg("dispatch");
        assert!(dispatch(&cfg, "rm -rf", [None, None, None, None]).is_none());
        assert_eq!(dispatch(&cfg, "inflight", [None, None, None, None]).as_deref(), Some("null"));
        let _ = std::fs::remove_dir_all(home);
    }
}
