//! Exit measurement and identity-space FFI actions.

use crate::config::ShieldConfig;
use crate::gate_ipc::send_gate_control;
use crate::probe::ChannelProbe;
use crate::profiles::load_profiles;
use crate::purity_score::is_region_supported;
use crate::space_switch::{
    apply_node_selection, restore_node_selection, selected_node, selection_already_active,
    verify_active_exit,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const MEASURED_TTL: Duration = Duration::from_secs(30 * 60);
pub const PROBE_REASON: &str = "space_probe";
const PROBE_MARKER: &str = "space-probe-inflight";
/// A live exit probe never holds the gate longer than this (1.5s settle + 15s probe + 8s verify).
const PROBE_MARKER_MAX_AGE: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProbeInflight {
    pid: u32,
    #[serde(default)]
    group: Option<String>,
    #[serde(default)]
    prev_node: Option<String>,
    #[serde(default)]
    prev_global: Option<String>,
}

/// True while an exit probe is still holding the gate paused in a live process.
/// Automatically cleans up orphaned markers (and restores selector state) if the probing process died.
pub fn probe_in_progress(cfg: &ShieldConfig) -> bool {
    probe_in_progress_inner(cfg, false)
}

/// Variant for callers that ALREADY hold `route-op.lock` (avoids self-deadlock on dead markers).
pub fn probe_in_progress_locked(cfg: &ShieldConfig) -> bool {
    probe_in_progress_inner(cfg, true)
}

fn probe_in_progress_inner(cfg: &ShieldConfig, holds_route_lock: bool) -> bool {
    let marker_path = cfg.config_dir.join(PROBE_MARKER);
    let Ok(meta) = std::fs::symlink_metadata(&marker_path) else { return false };
    let fresh = meta
        .modified()
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < PROBE_MARKER_MAX_AGE);
    let parsed = crate::fs_atomic::read_bounded_regular_file(&marker_path, 64 * 1024)
        .and_then(|b| serde_json::from_slice::<ProbeInflight>(&b).ok());
    if !fresh {
        if let Some(info) = parsed {
            restore_node_selection(cfg, info.group.as_deref(), info.prev_node.as_deref(), info.prev_global.as_deref());
        }
        let _ = std::fs::remove_file(&marker_path);
        return false;
    }
    if let Some(info) = parsed {
        if !holds_route_lock && info.pid == std::process::id() {
            return true;
        }
        let writer_dead = holds_route_lock
            || crate::platform::open_private_lock(&cfg.config_dir.join("route-op.lock"))
                .ok()
                .is_some_and(|l| l.try_lock().is_ok());
        if writer_dead {
            restore_node_selection(cfg, info.group.as_deref(), info.prev_node.as_deref(), info.prev_global.as_deref());
            let _ = std::fs::remove_file(&marker_path);
            return false;
        }
    }
    true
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

/// FFI-side guard for creating a space or changing its exit: the IP must come from `measure`
/// and must never match an exact burned exit recorded during Space Purify.
/// Name / color / node-binding edits that keep the exit pass untouched.
pub fn guard_upsert(cfg: &ShieldConfig, id: Option<&str>, expected_ip: &str) -> Result<(), String> {
    let ip = expected_ip.trim();
    let unchanged = id
        .filter(|s| !s.trim().is_empty())
        .and_then(|id| load_profiles(cfg).profiles.into_iter().find(|p| p.id == id.trim()))
        .map(|p| p.expected_ip == ip)
        .unwrap_or(false);
    if !unchanged {
        if let Some(burned) = crate::purify_history::check_burned_exit(cfg, ip) {
            if burned.kind == "exact" {
                return Err(format!(
                    "这个出口 {} 曾被净尘淘汰（{}），为防关联已阻止绑定，请更换新节点。",
                    ip, burned.detail
                ));
            }
        }
    }
    if unchanged || was_measured(ip) {
        Ok(())
    } else {
        Err("这个出口还没经过检测。请先点「检测出口」，让 Shield 实际连一次这个节点，确认它真实可用".into())
    }
}

fn fail(message: impl Into<String>, port: u16) -> SpaceExitMeasurement {
    SpaceExitMeasurement { ok: false, message: message.into(), exit_ip: String::new(), country_code: String::new(), city: String::new(), detected_tz: String::new(), isp: String::new(), proxy_port: port, burned_match: None, burned_detail: None }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ExitJudgeContext<'a> {
    pub mihomo_mode: Option<&'a str>,
    pub tun_enabled: Option<bool>,
    pub selected_group: Option<&'a str>,
    pub port_open: Option<bool>,
    pub open_alt_ports: &'a [u16],
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ProbeSelection<'a> {
    DirectPort,
    SwitchNode {
        group: &'a str,
        node: &'a str,
        prev: String,
        prev_global: Option<String>,
        must_route: bool,
    },
}

/// Resolve whether `measure` should switch a Mihomo selector node or probe `127.0.0.1:<port>` directly.
/// When no Mihomo controller is reachable (Clearpath, Surge, sing-box, V2Ray, Shadowrocket, etc.),
/// any stale selector binding is ignored so exit measurement stays 100% proxy-client agnostic.
fn resolve_probe_selection<'a>(
    has_controller: bool,
    global_mode: bool,
    group: Option<&'a str>,
    node: Option<&'a str>,
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<ProbeSelection<'a>, String> {
    let Some((g, n)) = group.zip(node).filter(|(g, n)| !g.is_empty() && !n.is_empty()) else {
        return Ok(ProbeSelection::DirectPort);
    };
    if !has_controller {
        return Ok(ProbeSelection::DirectPort);
    }
    let Some(prev) = lookup(g) else {
        return Err(format!("找不到代理策略组「{}」，请刷新节点列表或在代理软件中切换节点后重试。", g));
    };
    let prev_global = if global_mode { lookup("GLOBAL") } else { None };
    if global_mode && prev_global.is_none() {
        return Err("无法读取代理软件的全局策略组，请刷新节点列表后重试。".into());
    }
    let must_route = !selection_already_active(g, n, Some(&prev), global_mode, prev_global.as_deref());
    Ok(ProbeSelection::SwitchNode { group: g, node: n, prev, prev_global, must_route })
}

/// Pure judgement of a measurement (unit-tested): reachable, the three points agree, and a
/// supported region. Shared exits across spaces are permitted (surfaced in `measure`).
pub fn judge(port: u16, probes: (ChannelProbe, ChannelProbe, ChannelProbe)) -> Result<(String, String), String> {
    judge_with_context(port, probes, ExitJudgeContext::default())
}

pub fn judge_with_context(
    port: u16,
    probes: (ChannelProbe, ChannelProbe, ChannelProbe),
    ctx: ExitJudgeContext<'_>,
) -> Result<(String, String), String> {
    let (proxy, tun, edge) = probes;
    if !proxy.reachable || proxy.ip.is_empty() {
        if port == 0 { return Err(crate::vpn::UNAVAILABLE.into()); }
        let observed = if tun.reachable && !tun.ip.is_empty() {
            format!("系统出口 {}（仅观测）。", tun.ip)
        } else { String::new() };
        if ctx.port_open == Some(true) {
            return Err(format!("{observed}本地端口 {port} 正在监听，但代理出口检测失败。请确认使用 HTTP 或混合端口（非纯 SOCKS），并检查节点连接。"));
        }
        let status = if ctx.port_open == Some(false) { "未监听" } else { "无法连通" };
        if !ctx.open_alt_ports.is_empty() {
            let suggested = ctx
                .open_alt_ports
                .iter()
                .take(3)
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join(" / ");
            return Err(format!(
                "{observed}本地代理端口 {}{status}。检测到端口 {} 正在监听，请确认代理软件的 HTTP 或混合端口，修改后重新探测。",
                port, suggested
            ));
        }
        return Err(format!(
            "{observed}本地代理端口 {}{status}。请开启并填写本地 HTTP 或混合端口。如仅使用系统 VPN，请选择系统 VPN 模式。",
            port
        ));
    }
    if !tun.reachable || tun.ip.is_empty() {
        if port == 0 { return Err("系统默认网络无法连通，请检查 VPN 连接后重试。".into()); }
        if ctx.tun_enabled == Some(false) {
            return Err("代理软件尚未开启「TUN 模式」，系统默认网络无法连通。请先在代理软件中打开「TUN 模式」，再重新检测。".into());
        }
        return Err("系统默认网络（TUN 通道）无法连通。请确认代理软件已开启「TUN 模式」并运行正常，再重新检测。".into());
    }
    if tun.ip != proxy.ip {
        if port == 0 { return Err(format!("系统 VPN 出口 {} 与默认出口 {} 不一致，请检查 VPN 分流设置。", proxy.ip, tun.ip)); }
        if ctx.tun_enabled == Some(false) {
            return Err(format!(
                "代理软件未开启「TUN 模式」，导致两路出口不一致：所选节点出口为 {}，但系统默认流量未走代理（出口为 {}），进入空间时会触发安全拦截。\n解决办法：在代理软件中打开「TUN 模式」并切换为「全局模式」，再回来重新检测。",
                proxy.ip, tun.ip
            ));
        }
        if ctx.mihomo_mode == Some("rule") {
            let group_note = ctx
                .selected_group
                .filter(|g| !g.is_empty())
                .map(|g| format!("访问 Claude 走了策略组「{}」的出口 {}", g, proxy.ip))
                .unwrap_or_else(|| format!("代理端口（:{}）出口为 {}", port, proxy.ip));
            return Err(format!(
                "代理软件当前处于「规则模式」，导致两路出口不一致：{}，但系统默认流量仍走另一条线路 {}，进入空间时会触发安全拦截。\n解决办法：在代理软件中切换为「全局模式」（保持 TUN 开启），再回来重新检测即可自动完成切换与核验。",
                group_note, tun.ip
            ));
        }
        if ctx.mihomo_mode == Some("global") {
            return Err(format!(
                "两路出口不一致：代理端口（:{}）出口为 {}，系统默认出口为 {}，进入空间时会触发安全拦截。请确认代理软件已开启「TUN 模式」，且没有同时开启其他代理工具造成分流，再重新检测。",
                port, proxy.ip, tun.ip
            ));
        }
        return Err(format!(
            "两路出口不一致：代理端口（:{}）出口为 {}，系统默认出口为 {}，进入空间时会触发安全拦截。请在代理软件中开启「全局模式 + TUN 模式」（或将系统流量切至同一出口），让系统默认流量与代理端口走同一出口后再重新检测。",
            port, proxy.ip, tun.ip
        ));
    }
    if !edge.reachable || edge.ip.is_empty() {
        return Err(format!("已检测到出口 {}，但无法确认 Claude 边缘出口，请检查节点和分流规则后重试。", proxy.ip));
    }
    if edge.ip != proxy.ip {
        return Err(format!("Claude 边缘看到的出口是 {}，和检测出口 {} 不一致，说明这个节点出口不稳定，请换一个节点再试。", edge.ip, proxy.ip));
    }
    let country = edge.loc.as_deref().unwrap_or_default().trim().to_ascii_uppercase();
    if country.is_empty() || tun.loc.is_none() || proxy.loc.is_none() {
        return Err("网页或系统通道缺少地区信息，暂不保存，请重新检测。".into());
    }
    if !is_region_supported(&country) || !tun.verified_for(&proxy.ip) || !proxy.verified_for(&proxy.ip) {
        return Err("网页或系统通道返回不支持的地区，暂不保存。".into());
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

/// When `requested_port` has no local listener at all (e.g. a subscription switched Mihomo's
/// `mixed-port` from 7897 to 7900), return Mihomo's live `listen_port` so exit probes self-align
/// without ever hijacking a separate proxy that IS listening on `requested_port`.
pub(crate) fn resolve_fallback_mihomo_port(
    requested_port: u16,
    gate_port: u16,
    mihomo_listen_port: Option<u16>,
    requested_port_open: bool,
) -> Option<u16> {
    if requested_port == 0 || requested_port_open {
        return None;
    }
    mihomo_listen_port.filter(|&lp| lp > 0 && lp != requested_port && lp != gate_port)
}

fn candidate_alt_ports(port: u16, gate_port: u16, mihomo_port: Option<u16>) -> Vec<u16> {
    let mut scan = Vec::with_capacity(crate::detect::COMMON_PROXY_PORTS.len() + 1);
    if let Some(mp) = mihomo_port.filter(|&p| p > 0 && p != port && p != gate_port) {
        scan.push(mp);
    }
    for &p in crate::detect::COMMON_PROXY_PORTS {
        if p != port && p != gate_port && !scan.contains(&p) {
            scan.push(p);
        }
    }
    scan
}

pub(crate) fn check_upstream(cfg: &ShieldConfig, port: u16) -> Result<(), &'static str> {
    if port == cfg.gate_port { return Err("本地代理不能使用保护闸门端口"); }
    if port == 0 {
        if !cfg!(target_os = "macos") || !cfg.gate_enabled { return Err("系统 VPN 模式需要在 macOS 上启用保护闸门。"); }
        crate::vpn::interface()?;
    }
    Ok(())
}

struct ExitProbe {
    port: u16,
    probes: (ChannelProbe, ChannelProbe, ChannelProbe),
    geo: (Option<String>, Option<String>, String, String),
    port_open: Option<bool>,
    open_alt_ports: Vec<u16>,
}

// Both measurement and adoption must stay on the requested transport, including optional geo lookup.
fn probe_exit(cfg: &ShieldConfig, port: u16, mihomo_port: Option<u16>, must_route: bool, timeout: u64, geo_timeout: u64) -> Option<ExitProbe> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
    rt.block_on(async {
        let task = async {
            let mut route = cfg.clone();
            route.proxy_port = port;
            let mut pool = crate::probe_pool::ProbePool::new(&route);
            let mut probes = pool.probe_gate(&route, true).await;
            if must_route && (!probes.0.reachable || !probes.1.reachable || probes.0.ip != probes.1.ip) {
                tokio::time::sleep(Duration::from_millis(450)).await;
                probes = pool.probe_gate(&route, true).await;
            }
            let mut port_open = None;
            let mut open_alt_ports = Vec::new();
            if port != 0 && (!probes.0.reachable || probes.0.ip.is_empty()) {
                let open = crate::detect::is_port_open_async(port).await;
                port_open = Some(open);
                if let Some(alt) = resolve_fallback_mihomo_port(port, cfg.gate_port, mihomo_port, open) {
                    route.proxy_port = alt;
                    let mut alt_pool = crate::probe_pool::ProbePool::new(&route);
                    let alt_probes = alt_pool.probe_gate(&route, true).await;
                    if alt_probes.0.reachable && !alt_probes.0.ip.is_empty() {
                        probes = alt_probes;
                        port_open = None;
                    } else {
                        route.proxy_port = port;
                    }
                }
                if port_open == Some(false) && crate::aegis_install::is_real_home(cfg) {
                    open_alt_ports = crate::detect::open_ports_async(&candidate_alt_ports(port, cfg.gate_port, mihomo_port)).await;
                }
            }
            let mut geo = Default::default();
            if probes.0.reachable && !probes.0.ip.is_empty() && probes.2.reachable && !probes.2.ip.is_empty() {
                let pc = crate::probe::build_proxy_client(&route, geo_timeout).ok();
                let direct = port != 0 && !crate::gate_net_watch::snapshot_utun_ipv4().is_empty();
                let dc = direct.then(|| crate::probe::build_direct_v4_client(geo_timeout).ok()).flatten();
                let clients: Vec<_> = pc.iter().chain(dc.iter()).collect();
                let loc = probes.2.loc.as_deref().or(probes.0.loc.as_deref());
                let colo = probes.2.colo.as_deref().or(probes.0.colo.as_deref());
                geo = crate::detect::lookup_ip_geo(&clients, &probes.0.ip, loc, colo).await;
            }
            ExitProbe { port: route.proxy_port, probes, geo, port_open, open_alt_ports }
        };
        tokio::time::timeout(Duration::from_secs(timeout), task).await.ok()
    })
}

/// Port zero explicitly requests a system VPN, never a local proxy or selector.
pub fn measure(cfg: &ShieldConfig, editing_id: Option<&str>, port: u16, group: Option<&str>, node: Option<&str>) -> SpaceExitMeasurement {
    if let Err(e) = check_upstream(cfg, port) { return fail(e, port); }
    let _route = match crate::space_switch::acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(e) => return fail(e, port),
    };
    if probe_in_progress_locked(cfg) || crate::space_switch::load_inflight(cfg).is_some() || crate::node_switch_exec::load_inflight(cfg).is_some() {
        return fail("正在切换空间或节点，请等当前切换完成后再检测出口", port);
    }
    let runtime = (port != 0).then(|| crate::mihomo_ctl::runtime_config(cfg)).flatten();
    let mihomo_mode = runtime.as_ref().and_then(|r| r.mode.as_deref());
    let tun_enabled = runtime.as_ref().and_then(|r| r.tun_enabled);
    let mihomo_port = runtime.as_ref().and_then(|r| r.listen_port);
    if mihomo_mode == Some("direct") {
        return fail("代理软件当前处于「直连模式」，流量不会走任何代理节点。请先在代理软件中切换为「全局模式」并开启 TUN 后，再重新检测。", port);
    }
    let global_mode = mihomo_mode == Some("global");
    let probe_plan = match resolve_probe_selection(runtime.is_some(), global_mode, group, node, |g| selected_node(cfg, g)) {
        Ok(plan) => plan,
        Err(why) => return fail(why, port),
    };
    let (selection, prev, prev_global, must_route) = match probe_plan {
        ProbeSelection::DirectPort => (None, None, None, false),
        ProbeSelection::SwitchNode { group: g, node: n, prev, prev_global, must_route } => (Some((g, n)), Some(prev), prev_global, must_route),
    };
    let marker = cfg.config_dir.join(PROBE_MARKER);
    let was_manual_pause = must_route && cfg.gate_enabled && {
        let st = crate::gate_ipc::query_gate_status_brief(cfg);
        st.running && st.mode == "paused" && st.reason.as_deref() == Some("manual_pause")
    };
    if must_route {
        // Marks the pause as ours (with PID + rollback target) so crash recovery heals immediately.
        let marker_payload = serde_json::to_vec(&ProbeInflight {
            pid: std::process::id(),
            group: selection.map(|(g, _)| g.to_string()),
            prev_node: prev.clone(),
            prev_global: prev_global.clone(),
        })
        .unwrap_or_else(|_| b"{\"pid\":0}\n".to_vec());
        if let Err(e) = crate::fs_atomic::write_atomic(&marker, &marker_payload, 0o600) {
            return fail(format!("无法记录检测状态：{e}"), port);
        }
        if cfg.gate_enabled && !was_manual_pause && send_gate_control(cfg, "pause_switch", Some(PROBE_REASON)).is_err() {
            let _ = std::fs::remove_file(&marker);
            return fail("无法暂停 Claude 访问，已取消检测", port);
        }
        crate::exit_lease::invalidate_verified_exit_lease(cfg);
        if let Some((g, n)) = selection {
            if !apply_node_selection(cfg, g, n, global_mode) {
                restore_after_probe(cfg, selection.map(|(g, _)| g), prev.as_deref(), prev_global.as_deref(), was_manual_pause);
                let _ = std::fs::remove_file(&marker);
                return fail(format!("没能在代理软件里选中节点「{}」", n), port);
            }
        }
        std::thread::sleep(Duration::from_millis(1500));
    }

    let result = probe_exit(cfg, port, mihomo_port, must_route, 15, 5);
    if must_route {
        restore_after_probe(cfg, selection.map(|(g, _)| g), prev.as_deref(), prev_global.as_deref(), was_manual_pause);
        let _ = std::fs::remove_file(&marker);
    }

    let Some(ExitProbe { port: effective_port, probes, geo: (tz_opt, _, city, isp), port_open, open_alt_ports }) = result else {
        return fail("检测超时，这个节点可能不可用", port);
    };
    let judge_ctx = ExitJudgeContext { mihomo_mode, tun_enabled, selected_group: selection.map(|(g, _)| g), port_open, open_alt_ports: &open_alt_ports };
    match judge_with_context(effective_port, probes, judge_ctx) {
        Ok((ip, country)) => {
            let burned = crate::purify_history::check_burned_exit(cfg, &ip);
            let exact_burned = burned.as_ref().is_some_and(|b| b.kind == "exact");
            if !exact_burned { remember_measured(&ip); }
            let tz = tz_opt.unwrap_or_default();
            let place = if city.is_empty() { country.clone() } else { format!("{} · {}", country, city) };
            let port_note = if effective_port != port { format!(" · 已自动对齐端口 :{}", effective_port) } else { String::new() };
            let message = match shared_exit_owners(cfg, editing_id, &ip) {
                Some(owner) => format!("检测通过：出口 {}（{}）· 与「{}」共用出口{}", ip, place, owner, port_note),
                None => format!("检测通过：出口 {}（{}）{}", ip, place, port_note),
            };
            SpaceExitMeasurement {
                ok: true, message, exit_ip: ip, country_code: country, city, detected_tz: tz, isp, proxy_port: effective_port,
                burned_match: burned.as_ref().map(|b| b.kind.to_string()), burned_detail: burned.map(|b| b.detail),
            }
        }
        Err(why) => fail(why, effective_port),
    }
}

/// Put the node in use before the probe back and reopen only once the active exit verifies.
fn restore_after_probe(cfg: &ShieldConfig, group: Option<&str>, prev: Option<&str>, prev_global: Option<&str>, was_manual_pause: bool) {
    restore_node_selection(cfg, group, prev, prev_global);
    if was_manual_pause || !cfg.gate_enabled { return; }
    let (ok, _) = verify_active_exit(cfg, Duration::from_secs(8));
    if !ok || send_gate_control(cfg, "open_switch", Some(PROBE_REASON)).is_err() {
        let _ = send_gate_control(cfg, "trip_switch", Some(PROBE_REASON));
    }
}

/// One-click handoff when the user switches proxy nodes externally: verifies the live exit across
/// proxy, system route, and Claude edge on fresh sockets, rejects burned/unsupported exits, updates
/// the active space's `expected_ip` + timezone (and live Mihomo selector node if bound), and opens
/// the 0ms gate immediately in one RTT.
fn adopt_checked(cfg: &ShieldConfig, expected_id: Option<&str>, expected_exit: Option<&str>) -> crate::profiles::ProfileActionOutcome {
    let fail_out = |msg: String| crate::profiles::ProfileActionOutcome { ok: false, message: msg, store: load_profiles(cfg) };
    let _route = match crate::space_switch::acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(e) => return fail_out(e),
    };
    if probe_in_progress_locked(cfg) || crate::space_switch::load_inflight(cfg).is_some() || crate::node_switch_exec::load_inflight(cfg).is_some() {
        return fail_out("正在切换空间或节点，请稍候完成后再试".into());
    }
    let current = crate::profiles::active_profile(cfg);
    if expected_id.is_some_and(|id| id != current.id) {
        return fail_out("当前空间已切换，请重新检测。".into());
    }
    let port = current.proxy_port;
    if let Err(e) = check_upstream(cfg, port) { return fail_out(e.into()); }
    let runtime = (port != 0).then(|| crate::mihomo_ctl::runtime_config(cfg)).flatten();
    let mihomo_mode = runtime.as_ref().and_then(|r| r.mode.as_deref());
    let tun_enabled = runtime.as_ref().and_then(|r| r.tun_enabled);
    let mihomo_port = runtime.as_ref().and_then(|r| r.listen_port);
    if mihomo_mode == Some("direct") {
        if cfg.gate_enabled {
            let _ = send_gate_control(cfg, "trip_if_open", Some("direct_mode"));
        }
        return fail_out("代理软件当前处于「直连模式」，请先切换为全局或规则代理模式".into());
    }
    let Some(ExitProbe { port: effective_port, probes, geo: (tz_opt, ..), port_open, open_alt_ports }) = probe_exit(cfg, port, mihomo_port, false, 12, 4) else {
        return fail_out("当前网络响应超时，未能确认新出口，请稍后重试".into());
    };
    let judge_ctx = ExitJudgeContext {
        mihomo_mode,
        tun_enabled,
        selected_group: current.mihomo_group.as_deref().filter(|_| port != 0),
        port_open, open_alt_ports: &open_alt_ports,
    };
    let observed_cand = probes.0.reachable.then(|| probes.0.ip.clone());
    let (new_ip, country) = match judge_with_context(effective_port, probes, judge_ctx) {
        Ok(v) => v,
        Err(why) => {
            if cfg.gate_enabled {
                let rsn = match observed_cand.as_deref() {
                    Some(ip) if !ip.is_empty() && ip != cfg.expected_ip => format!("ip_drift|{ip}"),
                    _ => "ip_drift".to_string(),
                };
                let _ = send_gate_control(cfg, "trip_if_open", Some(&rsn));
            }
            return fail_out(why);
        }
    };
    if expected_exit.is_some_and(|ip| ip != new_ip || effective_port != port) {
        return fail_out("出口或端口已变化，未修改空间，请重新检测。".into());
    }
    let burned_subnet_note = if let Some(burned) = crate::purify_history::check_burned_exit(cfg, &new_ip) {
        if burned.kind == "exact" {
            if cfg.gate_enabled {
                let rsn = format!("ip_drift|{new_ip}");
                let _ = send_gate_control(cfg, "trip_if_open", Some(&rsn));
            }
            return fail_out(format!("当前出口 {} 曾被净尘淘汰（{}），为防关联已阻止采用，请更换新节点", new_ip, burned.detail));
        }
        Some(" · 提示：与历史淘汰出口处于同一 /24 网段")
    } else {
        None
    };
    let (mihomo_group, mihomo_node) = match current.mihomo_group.as_deref() {
        // Explicit blanks clear saved bindings; None would preserve stale selectors.
        _ if port == 0 => (Some(String::new()), Some(String::new())),
        Some(g) if !g.is_empty() => match selected_node(cfg, g) {
            Some(live_node) => (Some(g.to_string()), Some(live_node)),
            None if new_ip != current.expected_ip => (Some(g.to_string()), Some(String::new())),
            None => (current.mihomo_group.clone(), current.mihomo_node.clone()),
        },
        _ => (None, None),
    };
    let target_tz = tz_opt.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| current.target_tz.clone());
    remember_measured(&new_ip);
    let mut out = crate::profiles::upsert_if_current(
        cfg,
        crate::profiles::ProfileUpsertInput {
            id: Some(current.id.clone()),
            name: current.name.clone(),
            color: current.color.clone(),
            expected_ip: new_ip.clone(),
            proxy_port: effective_port,
            target_tz,
            mihomo_group,
            mihomo_node,
        }, Some(&current),
    );
    if out.ok {
        let fresh = ShieldConfig::from_home(cfg.home_dir.clone());
        let reopened = !fresh.gate_enabled
            || send_gate_control(&fresh, "verify_now", Some("adopted_exit"))
                .map(|st| st.mode == "open")
                .unwrap_or(false);
        let note = burned_subnet_note.unwrap_or("");
        out.message = if reopened {
            format!("已采用新出口 {}（{}），0ms 保护闸门已放行{}", new_ip, country, note)
        } else {
            format!("已切换白名单出口至 {}（{}），正在完成最终通道复核{}", new_ip, country, note)
        };
    }
    out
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
            let port = match args[0].map(str::trim) {
                None | Some("") => cfg.proxy_port,
                Some(raw) => match crate::config::parse_upstream_port(raw) {
                    Some(port) => port,
                    None => return serde_json::to_string(&fail("代理端口无效", cfg.proxy_port)).ok(),
                },
            };
            serde_json::to_string(&measure(cfg, args[3], port, args[1], args[2])).ok()
        }
        "adopt_current" if args[2].is_some_and(|p| crate::config::parse_upstream_port(p) != Some(cfg.proxy_port)) => {
            serde_json::to_string(&crate::profiles::ProfileActionOutcome {
                ok: false, message: "端口已变更，请重新检测。".into(), store: load_profiles(cfg),
            }).ok()
        }
        "adopt_current" => serde_json::to_string(&adopt_checked(cfg, args[0], args[1])).ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{upsert_profile, ProfileUpsertInput};

    #[test]
    fn adoption_rejects_a_stale_space_before_probing_or_writing() {
        let (cfg, home) = cfg("adopt-stale");
        let _cleanup = crate::TestTempPath(home);
        let out = adopt_checked(&cfg, Some("id-other"), Some("192.0.2.5"));
        assert!(!out.ok && out.message.contains("空间已切换"));
        assert!(!cfg.config_dir.join("profiles.json").exists());
    }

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
        assert!(judge(7897, (probe("198.51.100.9", "US"), probe("198.51.100.9", "XX"), probe("198.51.100.9", "US"))).is_err());
        assert!(judge(7897, (probe("198.51.100.9", "US"), probe("198.51.100.9", "US"), probe("198.51.100.9", ""))).is_err());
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
    fn judge_context_explains_rule_mode_and_disabled_tun_split_exits_plainly() {
        let split = (probe("48.46.17.2", "US"), probe("38.58.57.78", "US"), probe("48.46.17.2", "US"));
        let rule_err = judge_with_context(
            7897,
            split.clone(),
            ExitJudgeContext { mihomo_mode: Some("rule"), tun_enabled: Some(true), selected_group: Some("IpEqual"), ..Default::default() },
        ).unwrap_err();
        assert!(rule_err.contains("规则模式") && rule_err.contains("IpEqual") && rule_err.contains("全局模式"));

        let tun_off_err = judge_with_context(
            7897,
            split.clone(),
            ExitJudgeContext { mihomo_mode: Some("rule"), tun_enabled: Some(false), selected_group: Some("IpEqual"), ..Default::default() },
        ).unwrap_err();
        assert!(tun_off_err.contains("未开启「TUN 模式」") && tun_off_err.contains("全局模式"));

        let global_err = judge_with_context(
            7897,
            split,
            ExitJudgeContext { mihomo_mode: Some("global"), tun_enabled: Some(true), selected_group: Some("IpEqual"), ..Default::default() },
        ).unwrap_err();
        assert!(global_err.contains("两路出口不一致") && global_err.contains("分流"));
    }

    #[test]
    fn resolve_probe_selection_degrades_to_direct_port_without_mihomo_controller() {
        // Non-Clash proxies (Clearpath, Surge, sing-box, V2Ray) have no Mihomo controller:
        // even a stale saved (group, node) must cleanly probe 127.0.0.1:<port> without error.
        let degraded = resolve_probe_selection(false, false, Some("PROXY"), Some("US-01"), |_| None);
        assert_eq!(degraded, Ok(ProbeSelection::DirectPort));

        // When a Mihomo controller IS reachable, missing groups still surface an actionable error.
        let missing = resolve_probe_selection(true, false, Some("PROXY"), Some("US-01"), |_| None);
        assert!(missing.unwrap_err().contains("PROXY"));

        // Active controller + matching group resolves to SwitchNode with accurate must_route flag.
        let same = resolve_probe_selection(true, false, Some("PROXY"), Some("US-01"), |_| Some("US-01".into())).unwrap();
        assert_eq!(
            same,
            ProbeSelection::SwitchNode { group: "PROXY", node: "US-01", prev: "US-01".into(), prev_global: None, must_route: false }
        );
        let diff = resolve_probe_selection(true, false, Some("PROXY"), Some("JP-02"), |_| Some("US-01".into())).unwrap();
        assert_eq!(
            diff,
            ProbeSelection::SwitchNode { group: "PROXY", node: "JP-02", prev: "US-01".into(), prev_global: None, must_route: true }
        );
    }

    #[test]
    fn judge_hints_listening_alternative_proxy_ports_when_configured_port_is_closed() {
        let err = judge_with_context(
            7897,
            (ChannelProbe::unreachable(), probe("198.51.100.9", "US"), ChannelProbe::unreachable()),
            ExitJudgeContext { open_alt_ports: &[6152, 10809], ..ExitJudgeContext::default() },
        )
        .unwrap_err();
        assert!(err.contains("6152") && err.contains("10809") && err.contains("7897"));
        assert!(err.contains("198.51.100.9") && err.contains("仅观测"));
        let err = judge(7897, (ChannelProbe::unreachable(), probe("198.51.100.9", "US"), ChannelProbe::unreachable())).unwrap_err();
        assert!(err.contains("系统 VPN") && err.contains("198.51.100.9"));
    }

    #[test]
    fn fallback_mihomo_port_triggers_only_when_requested_port_is_closed_and_distinct() {
        assert_eq!(resolve_fallback_mihomo_port(7897, 17897, Some(7900), false), Some(7900));
        assert_eq!(resolve_fallback_mihomo_port(7897, 17897, Some(7900), true), None);
        assert_eq!(resolve_fallback_mihomo_port(7897, 17897, Some(7897), false), None);
        assert_eq!(resolve_fallback_mihomo_port(7897, 17897, Some(17897), false), None);
        assert_eq!(resolve_fallback_mihomo_port(7897, 17897, Some(0), false), None);
        assert_eq!(resolve_fallback_mihomo_port(7897, 17897, None, false), None);
        let candidates = candidate_alt_ports(7897, 17897, Some(7900));
        assert_eq!(candidates.first().copied(), Some(7900));
        assert!(!candidates.contains(&7897) && !candidates.contains(&17897));
    }

    #[test]
    fn vpn_never_falls_back_to_a_proxy_or_uses_stale_diagnostics() {
        let (mut cfg, home) = cfg("vpn");
        cfg.gate_enabled = false;
        cfg.proxy_port = 7897;
        let json = dispatch(&cfg, "measure", [Some("0"), Some("old"), Some("node"), None]).unwrap();
        let result: SpaceExitMeasurement = serde_json::from_str(&json).unwrap();
        #[cfg(target_os = "macos")]
        assert!(!result.ok && result.proxy_port == 0 && result.message.contains("闸门"));
        #[cfg(not(target_os = "macos"))]
        assert!(!result.ok);
        assert_eq!(resolve_fallback_mihomo_port(0, 17897, Some(7900), false), None);
        let bad = ChannelProbe::unreachable();
        let good = probe("198.51.100.9", "US");
        let failed = (bad.clone(), good.clone(), bad.clone());
        let mut ctx = ExitJudgeContext { port_open: Some(false), open_alt_ports: &[7900], ..Default::default() };
        assert_eq!(judge_with_context(0, failed.clone(), ctx).unwrap_err(), crate::vpn::UNAVAILABLE);
        assert!(judge_with_context(7897, failed.clone(), ctx).unwrap_err().contains("未监听"));
        ctx.port_open = Some(true);
        assert!(judge_with_context(7897, failed, ctx).unwrap_err().contains("7897 正在监听"));
        assert!(judge(0, (good.clone(), good.clone(), bad)).unwrap_err().contains("无法确认 Claude 边缘"));
        assert!(judge(0, (good.clone(), good.clone(), good)).is_ok());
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
