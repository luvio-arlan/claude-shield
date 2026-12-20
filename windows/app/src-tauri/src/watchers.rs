use crate::commands::{blocking, config, extras::get_mihomo_selections, telemetry::Engine};
use crate::tray;
use crate::windows_mgr::{window_open_launch_guard, LaunchGuardContext};
use claude_shield_core::{
    autopilot, config::ShieldConfig, gate_ipc, guard, mihomo_ctl, profiles, purity,
    purity_score::is_region_supported, TelemetryJson,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter, Manager};

/// Wakes the radar loop now (route / power / gate / node events): no waiting for the next tick.
static WAKE: tokio::sync::Notify = tokio::sync::Notify::const_new();
/// The route Claude rides may have changed: trip first, then re-verify on fresh sockets.
static ROUTE_CHANGED: AtomicBool = AtomicBool::new(false);
static IS_SYSTEM_ASLEEP: AtomicBool = AtomicBool::new(false);
static WAKE_SIGNALED: AtomicBool = AtomicBool::new(false);
static ROUTE_RECONNECTED: AtomicBool = AtomicBool::new(false);
/// Claude traffic is live or a window is visible: node selections are checked every 2s.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// True while gate-daemon's `watch` pipe is live (its 1Hz supervisor already watches Mihomo routes).
static GATE_WATCH_CONNECTED: AtomicBool = AtomicBool::new(false);
static GATE_GENERATION: AtomicU64 = AtomicU64::new(0);

fn outdated(generation: u64) -> bool {
    ROUTE_CHANGED.load(Ordering::Acquire) || generation != GATE_GENERATION.load(Ordering::Acquire)
}
/// Mirrors user's "异常与唤醒自动保护" switch (synced from frontend).
static AUTO_KILL_ON_BREACH: AtomicBool = AtomicBool::new(true);

pub fn set_auto_kill_on_breach(enabled: bool) {
    AUTO_KILL_ON_BREACH.store(enabled, Ordering::Release);
}

fn emit_phase(app: &AppHandle, last: &mut &'static str, next: &'static str) {
    if *last != next {
        *last = next;
        let _ = app.emit("network-phase", next);
    }
}

pub(crate) fn run_autopilot_sync() {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(std::path::PathBuf::from));
    let _ = autopilot::ensure_protection(&config(), exe_dir.as_deref());
}

pub fn kick(route_changed: bool) {
    if route_changed {
        ROUTE_CHANGED.store(true, Ordering::Release);
    }
    WAKE.notify_one();
}

#[cfg(windows)]
mod power {
    use std::ffi::c_void;
    use windows_sys::Win32::{System::Power::*, UI::WindowsAndMessaging::*};

    unsafe extern "system" fn changed(_: *const c_void, event: u32, _: *const c_void) -> u32 {
        match event {
            PBT_APMSUSPEND => super::IS_SYSTEM_ASLEEP.store(true, super::Ordering::Release),
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMECRITICAL | PBT_APMRESUMESUSPEND => {
                super::IS_SYSTEM_ASLEEP.store(false, super::Ordering::Release);
                super::WAKE_SIGNALED.store(true, super::Ordering::Release);
            }
            _ => return 0,
        }
        super::kick(true);
        0
    }
    pub struct Subscription(usize);
    impl Subscription {
        pub fn register() -> Option<Self> {
            let mut callback = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
                Callback: Some(changed),
                Context: std::ptr::null_mut(),
            };
            let mut handle = std::ptr::null_mut();
            let rc = unsafe {
                PowerRegisterSuspendResumeNotification(
                    DEVICE_NOTIFY_CALLBACK,
                    (&raw mut callback).cast(),
                    &mut handle,
                )
            };
            if rc == 0 {
                Some(Self(handle as usize))
            } else {
                None
            }
        }
    }
    impl Drop for Subscription {
        fn drop(&mut self) {
            unsafe {
                PowerUnregisterSuspendResumeNotification(self.0 as _);
            }
        }
    }
}

/// Kernel route-table notifications (`NotifyRouteChange2`): a default-route change (Wi-Fi switch,
/// TUN up/down) wakes the radar within milliseconds instead of on its next 3–15s tick.
#[cfg(windows)]
mod route_watch {
    use std::ffi::c_void;
    use windows_sys::Win32::{
        Foundation::HANDLE,
        NetworkManagement::IpHelper::{
            CancelMibChangeNotify2, NotifyRouteChange2, MIB_IPFORWARD_ROW2, MIB_NOTIFICATION_TYPE,
        },
        Networking::WinSock::AF_UNSPEC,
    };

    unsafe extern "system" fn changed(
        _: *const c_void,
        row: *const MIB_IPFORWARD_ROW2,
        _: MIB_NOTIFICATION_TYPE,
    ) {
        // Only a default route (prefix length 0) moves Claude's exit; other routes just wake.
        let default_route = row.is_null() || unsafe { (*row).DestinationPrefix.PrefixLength } == 0;
        if default_route {
            super::ROUTE_RECONNECTED.store(true, super::Ordering::Release);
        }
        super::kick(default_route);
    }
    pub struct Subscription(usize);
    impl Subscription {
        pub fn register() -> Option<Self> {
            let mut handle: HANDLE = std::ptr::null_mut();
            let rc = unsafe {
                NotifyRouteChange2(AF_UNSPEC, Some(changed), std::ptr::null(), false, &mut handle)
            };
            (rc == 0).then_some(Self(handle as usize))
        }
    }
    impl Drop for Subscription {
        fn drop(&mut self) {
            unsafe {
                CancelMibChangeNotify2(self.0 as HANDLE);
            }
        }
    }
}

/// Gate push channel on a dedicated thread (blocking pipe read, zero wakeups while idle): the UI
/// gets every gate change at once, and failing Claude dials trigger an immediate re-verify.
fn spawn_gate_watch(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("shield-gate-watch".into())
        .spawn(move || {
            let mut backoff = Duration::from_millis(250);
            let mut prev: Option<gate_ipc::ProxyGateStatus> = None;
            loop {
                if let Ok(mut watch) = gate_ipc::GateWatch::open(&config()) {
                    while let Ok(status) = watch.next_status() {
                        GATE_WATCH_CONNECTED.store(true, Ordering::Release);
                        backoff = Duration::from_millis(250);
                        let transition = prev.as_ref().is_none_or(|p| {
                            p.running != status.running || p.mode != status.mode || p.reason != status.reason
                                || p.daemon_pid != status.daemon_pid || p.upstream_port != status.upstream_port
                        });
                        if transition {
                            GATE_GENERATION.fetch_add(1, Ordering::AcqRel);
                            tray::update_tooltip(&app, &gate_tip(&status, None, "steady"));
                        }
                        let _ = app.emit("gate-updated", &status);
                        if transition || prev.as_ref().is_some_and(|p| {
                            p.observed_exit_ip != status.observed_exit_ip
                                || (status.mode == "open" && status.upstream_errors > p.upstream_errors)
                                || (p.upstream_failing && !status.upstream_failing)
                        }) {
                            kick(false);
                        }
                        prev = Some(status);
                    }
                    if GATE_WATCH_CONNECTED.swap(false, Ordering::AcqRel) {
                        GATE_GENERATION.fetch_add(1, Ordering::AcqRel);
                        let fallback = gate_ipc::query_gate_status_brief(&config());
                        tray::update_tooltip(&app, &gate_tip(&fallback, None, "steady"));
                        let _ = app.emit("gate-updated", &fallback);
                        prev = None;
                        kick(false);
                    }
                }
                std::thread::sleep(backoff);
                backoff = (backoff * 2).min(Duration::from_secs(8));
            }
        });
}

/// Mihomo node / URLTest / Fallback switches never touch the route table: read the route Claude
/// rides (mode + bound selection chain) every 2s while Claude is live (6s otherwise) and trip first
/// when it changes. Unrelated groups flipping never cut live sessions.
fn spawn_selection_watch() {
    tauri::async_runtime::spawn(async move {
        let mut last = None;
        loop {
            let cfg = config();
            // When gate-daemon's push watch is live, its 1Hz supervisor already catches Mihomo route
            // flips and pushes over the watch pipe; back off here to avoid duplicate /proxies polling.
            if GATE_WATCH_CONNECTED.load(Ordering::Acquire) {
                tokio::time::sleep(Duration::from_secs(10)).await;
                continue;
            }
            let group = profiles::active_profile(&cfg).mihomo_group;
            let route = if cfg.is_ip_configured() {
                match get_mihomo_selections().await {
                    Ok(selections) => blocking(move || {
                        let mode = mihomo_ctl::current_proxy_mode(&cfg);
                        let global = mode.as_deref() == Some("global");
                        (mode, mihomo_ctl::route_chain(&selections, group.as_deref(), global))
                    })
                    .await
                    .ok(),
                    Err(_) => None,
                }
            } else {
                None
            };
            if let Some(now) = route {
                if last.as_ref().is_some_and(|prev| *prev != now) {
                    kick(true);
                }
                last = Some(now);
            }
            let fast = ACTIVE.load(Ordering::Relaxed);
            tokio::time::sleep(Duration::from_secs(if fast { 2 } else { 6 })).await;
        }
    });
}

#[cfg(windows)]
fn route() -> Option<u32> {
    let mut index = 0;
    // Local routing-table lookup; no packets are sent to the destination.
    let code = unsafe {
        windows_sys::Win32::NetworkManagement::IpHelper::GetBestInterface(
            u32::from_ne_bytes([1, 1, 1, 1]),
            &mut index,
        )
    };
    (code == 0).then_some(index)
}
#[cfg(not(windows))]
fn route() -> Option<u32> {
    None
}

fn control(
    cfg: &ShieldConfig,
    command: &str,
    reason: &str,
) -> Result<gate_ipc::ProxyGateStatus, String> {
    gate_ipc::send_gate_control(cfg, command, Some(reason))
}
fn active(t: &TelemetryJson) -> bool {
    t.defenses.desktop_pid.is_some()
        || !t.defenses.active_cli_pids.is_empty()
        || !t.defenses.unprotected_cli_pids.is_empty()
}

#[derive(Debug, PartialEq, Eq)]
enum GateAction {
    Keep,
    Trip(&'static str),
    Freeze,
    Resume,
}

fn verdict(t: &TelemetryJson) -> (bool, Option<&'static str>) {
    let probes = [&t.proxy, &t.tun, &t.claude_edge];
    let drift = probes.iter().any(|p| {
        p.reachable && p.ip.parse::<std::net::IpAddr>().is_ok() && p.ip != t.expected_ip
    });
    let banned = probes.iter().any(|p| {
        p.reachable
            && p.loc.as_deref().is_some_and(|loc| {
                loc.len() == 2
                    && loc.bytes().all(|c| c.is_ascii_alphabetic())
                    && !is_region_supported(loc)
            })
    });
    let exposed = !t.defenses.unprotected_cli_pids.is_empty()
        || (t.defenses.desktop_pid.is_some()
            && (!t.defenses.desktop_proxy_bound
                || !t.defenses.desktop_bypass_locked
                || !t.defenses.desktop_quic_disabled
                || !t.defenses.desktop_webrtc_locked));
    let reason = if exposed {
        Some("unprotected_process")
    } else if drift {
        Some("ip_drift")
    } else if banned {
        Some("region_banned")
    } else {
        None
    };
    let verified = probes
        .iter()
        .all(|p| p.reachable && p.ip == t.expected_ip)
        && [t.tun.loc.as_deref(), t.claude_edge.loc.as_deref()]
            .into_iter()
            .flatten()
            .any(is_region_supported)
        && !banned
        && !exposed;
    (verified && t.expected_ip.parse::<std::net::IpAddr>().is_ok(), reason)
}

fn gate_tip(status: &gate_ipc::ProxyGateStatus, sample: Option<&TelemetryJson>, phase: &str) -> String {
    let label = if !status.running {
        "防护服务未连接"
    } else if status.mode == "paused" {
        "已暂停"
    } else if phase == "offline" {
        "等待网络连接"
    } else if phase == "settling" {
        "网络切换中"
    } else if status.mode != "open" {
        "已断流，等待核验"
    } else if let Some(t) = sample.filter(|t| t.proxy_port == status.upstream_port && verdict(t).0) {
        return format!("Claude Shield · 守护正常 · {}", t.expected_ip);
    } else {
        "正在核验出口"
    };
    format!("Claude Shield · {label}")
}

/// Pure gate decision for one verdict: `(action, incident)`.
fn decide(
    cfg: &ShieldConfig,
    t: &TelemetryJson,
    status: &gate_ipc::ProxyGateStatus,
    settling: bool,
    asleep: bool,
) -> (GateAction, Option<&'static str>) {
    if !cfg.is_ip_configured()
        || cfg.expected_ip != t.expected_ip
        || cfg.proxy_port != t.proxy_port
        || status.mode == "paused"
    {
        return (GateAction::Keep, None);
    }
    let (verified, reason) = verdict(t);
    if !settling {
        if let Some(reason) = reason {
            let action = if status.mode == "tripped_drift" {
                GateAction::Keep
            } else {
                GateAction::Trip(reason)
            };
            return (action, Some(reason));
        }
    }
    if status.mode == "open" && !verified {
        return (GateAction::Freeze, None);
    }
    // A verified exit lifts any automatic fail-closed cut (`tripped_drift` / `frozen_sleep`,
    // including `space_purify_done`, `switch_interrupted`, and `state_corrupt`); explicit `paused`
    // modes already returned `Keep` above and are also refused atomically by `open_auto`.
    let auto_cut = status.running && matches!(status.mode.as_str(), "tripped_drift" | "frozen_sleep");
    if verified && !asleep && auto_cut {
        return (GateAction::Resume, None);
    }
    (GateAction::Keep, None)
}

fn enforce(
    cfg: &ShieldConfig,
    t: &TelemetryJson,
    settling: bool,
    generation: u64,
) -> Result<(gate_ipc::ProxyGateStatus, Option<&'static str>), String> {
    let status = gate_ipc::query_gate_status_brief(cfg);
    if outdated(generation) {
        return Ok((status, None));
    }
    let (action, incident) = decide(cfg, t, &status, settling, IS_SYSTEM_ASLEEP.load(Ordering::Acquire));
    let status = match action {
        GateAction::Keep => status,
        GateAction::Trip(reason) => {
            let drifted = [&t.proxy, &t.tun]
                .into_iter()
                .find(|p| p.reachable && p.ip.parse::<std::net::IpAddr>().is_ok() && p.ip != t.expected_ip)
                .map(|p| format!("{reason}|{}", p.ip));
            control(cfg, "trip_if_open", drifted.as_deref().unwrap_or(reason)).unwrap_or(status)
        }
        GateAction::Freeze => control(cfg, "freeze_if_open", "network_unverified").unwrap_or(status),
        GateAction::Resume if IS_SYSTEM_ASLEEP.load(Ordering::Acquire) => status,
        GateAction::Resume => control(cfg, "open_auto", "verified")?,
    };
    Ok((status, incident))
}

async fn freeze_gate_for_route_change(app: &AppHandle, cfg: &ShieldConfig) {
    let cfg = cfg.clone();
    // Trip first: no Claude byte rides the changed route until a fresh probe verifies it.
    let held = blocking(move || {
        claude_shield_core::exit_lease::invalidate_verified_exit_lease(&cfg);
        if gate_ipc::query_gate_status_brief(&cfg).mode == "open" {
            control(&cfg, "freeze_if_open", "exit_verifying").ok()
        } else {
            None
        }
    })
    .await
    .ok()
    .flatten();
    if let Some(status) = held.filter(|_| !GATE_WATCH_CONNECTED.load(Ordering::Acquire)) {
        let _ = app.emit("gate-updated", &status);
    }
}

async fn handle_breach_alert(
    app: &AppHandle,
    cfg: &ShieldConfig,
    reason: &'static str,
    t: TelemetryJson,
) {
    if AUTO_KILL_ON_BREACH.load(Ordering::Acquire) {
        let kill_cfg = cfg.clone();
        let _ = blocking(move || guard::kill_claude_sessions(&kill_cfg, false)).await;
    }
    let message = match reason {
        "unprotected_process" => "检测到未受保护的 Claude 进程",
        "region_banned" | "blocked_region" => "出口地区不受支持",
        _ => "出口 IP 与白名单不一致",
    };
    let _ = app.emit("protection-alert", message);
    let last = std::fs::read_to_string(cfg.config_dir.join("last_launch_ip"))
        .ok()
        .map(|s| s.trim().to_owned());
    let changed = last.as_ref().is_some_and(|ip| *ip != t.proxy.ip);
    let _ = window_open_launch_guard(
        app.clone(),
        LaunchGuardContext {
            current_ip: t.proxy.ip,
            last_launch_ip: last,
            expected_ip: t.expected_ip,
            tun_ip: t.tun.ip,
            gate_ok: false,
            gate_error: Some(message.into()),
            claude_loc: t.claude_edge.loc,
            purity: None,
            ip_changed_from_last: changed,
            purity_below_threshold: false,
            threshold: 78,
        },
    )
    .await;
}

fn spawn_periodic_purity(app: &AppHandle) {
    let app_p = app.clone();
    tauri::async_runtime::spawn(async move {
        let report = purity::run_purity_audit(&config()).await;
        app_p.state::<Engine>().store_purity(&report);
        let _ = app_p.emit("purity-updated", &report);
    });
}

pub fn start(app: AppHandle) {
    spawn_gate_watch(app.clone());
    spawn_selection_watch();
    tauri::async_runtime::spawn(async move {
        #[cfg(windows)]
        let _power = power::Subscription::register();
        #[cfg(windows)]
        let _routes = route_watch::Subscription::register();
        let _ = blocking(run_autopilot_sync).await;
        let mut previous_route = route();
        let mut last_tick = SystemTime::now();
        let mut grace: Option<Instant> = None;
        let mut last_alert = None;
        let mut last_api_probe: Option<Instant> = None;
        let mut last_purity_check: Option<Instant> = None;
        let mut consecutive_unreachable: u8 = 0;
        let mut retry_reset_next = false;
        let mut last_phase: &'static str = "steady";
        loop {
            if WAKE_SIGNALED.swap(false, Ordering::AcqRel) {
                let _ = app.emit("system-woke", ());
                let _ = blocking(run_autopilot_sync).await;
            }
            if ROUTE_RECONNECTED.swap(false, Ordering::AcqRel) {
                let _ = app.emit("network-reconnected", ());
            }
            let cfg = config();
            let current_route = route();
            let now = SystemTime::now();
            let visible = app
                .webview_windows()
                .values()
                .any(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
            // Detect sleep/resume wall-clock jumps while ignoring minor NTP backward slews (<= 5s).
            let clock_jumped = match now.duration_since(last_tick) {
                Ok(d) => d > Duration::from_secs(45),
                Err(e) => e.duration() > Duration::from_secs(5),
            };
            let transition = ROUTE_CHANGED.swap(false, Ordering::AcqRel)
                || current_route != previous_route
                || clock_jumped;
            previous_route = current_route;
            if transition {
                grace = Some(Instant::now() + Duration::from_secs(12));
                consecutive_unreachable = 0;
                emit_phase(&app, &mut last_phase, "settling");
                freeze_gate_for_route_change(&app, &cfg).await;
            }
            if cfg.is_ip_configured() && cfg.gate_enabled {
                let _ = blocking(|| gate_ipc::ensure_gate_daemon_started(&config())).await;
            }
            let mut gate_open = false;
            if visible || cfg.is_ip_configured() {
                let api_due = last_api_probe.is_none_or(|t| t.elapsed() >= Duration::from_secs(55));
                let skip_api = !visible && !api_due;
                let reset_now = transition || std::mem::take(&mut retry_reset_next);
                let engine = app.state::<Engine>();
                let generation = GATE_GENERATION.load(Ordering::Acquire);
                let probe = engine.telemetry(true, reset_now, skip_api);
                tokio::pin!(probe);
                let answered = loop {
                    tokio::select! {
                        r = &mut probe => break Some(r),
                        _ = WAKE.notified() => {
                            // A route change mid-probe makes this answer stale: drop it, start over now.
                            if outdated(generation) {
                                engine.preempt();
                                break None;
                            }
                        }
                    }
                };
                let Some(answered) = answered else { continue };
                if outdated(generation) {
                    continue; // never reopen on a verdict the route already outdated
                }
                if let Ok(t) = answered {
                    if !skip_api && t.api_latency.warm_rtt_ms.is_some() {
                        last_api_probe = Some(std::time::Instant::now());
                    }
                    let all_unreachable =
                        !t.proxy.reachable && !t.tun.reachable && !t.claude_edge.reachable;
                    if all_unreachable {
                        consecutive_unreachable = consecutive_unreachable.saturating_add(1);
                    } else {
                        consecutive_unreachable = 0;
                    }
                    ACTIVE.store(visible || active(&t), Ordering::Relaxed);
                    let settling = grace.is_some_and(|deadline| Instant::now() < deadline);
                    // Strike #1 transient unreachable blip: stay calm (`retrying`) and re-probe
                    // on a fresh pool in 2s before reporting red/offline.
                    if all_unreachable && consecutive_unreachable == 1 && !settling {
                        emit_phase(&app, &mut last_phase, "retrying");
                        retry_reset_next = true;
                        let _ = app.emit("telemetry-updated", &t);
                    } else if let Ok((t, Ok((status, incident)))) = blocking(move || {
                        let result = enforce(&config(), &t, settling, generation);
                        (t, result)
                    })
                    .await
                    {
                        if outdated(generation) { continue; }
                        gate_open = status.running && status.mode == "open";
                        let next_phase = if all_unreachable && consecutive_unreachable >= 2 {
                            "offline"
                        } else if settling && !gate_open {
                            "settling"
                        } else {
                            "steady"
                        };
                        emit_phase(&app, &mut last_phase, next_phase);
                        tray::update_tooltip(&app, &gate_tip(&status, Some(&t), next_phase));
                        let _ = app.emit("telemetry-updated", &t);
                        if !GATE_WATCH_CONNECTED.load(Ordering::Acquire) {
                            let _ = app.emit("gate-updated", &status);
                        }
                        let switch_busy = claude_shield_core::space_exit::probe_in_progress(&cfg)
                            || claude_shield_core::space_switch::load_inflight(&cfg).is_some()
                            || claude_shield_core::node_switch_exec::load_inflight(&cfg).is_some();
                        let alert = incident.filter(|_| active(&t) && !switch_busy);
                        if let Some(reason) = alert.filter(|r| Some(*r) != last_alert) {
                            handle_breach_alert(&app, &cfg, reason, t).await;
                        }
                        last_alert = alert;
                        // Periodic 4-hour background purity check when exit is healthy.
                        if gate_open
                            && last_purity_check
                                .is_none_or(|p| p.elapsed() >= Duration::from_secs(4 * 3600))
                        {
                            last_purity_check = Some(std::time::Instant::now());
                            spawn_periodic_purity(&app);
                        }
                    }
                }
            }
            last_tick = SystemTime::now();
            let settling = grace.is_some_and(|deadline| Instant::now() < deadline);
            // Held closed while a new network settles or retrying a blip: re-check fast.
            let wait = if retry_reset_next {
                2
            } else if settling && !gate_open {
                1
            } else if visible {
                3
            } else if ACTIVE.load(Ordering::Relaxed) {
                4
            } else {
                15
            };
            tokio::select! {
                _ = WAKE.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use claude_shield_core::{guard::LocalDefenseAudit, probe::ChannelProbe};

    const EXIT: &str = "203.0.113.7";

    fn cfg() -> ShieldConfig {
        let home = std::env::temp_dir().join(format!("cs-win-watch-{}", std::process::id()));
        let mut cfg = ShieldConfig::from_home(home);
        cfg.expected_ip = EXIT.into();
        cfg
    }

    fn channel(ip: &str) -> ChannelProbe {
        ChannelProbe {
            ip: ip.into(),
            latency_ms: Some(200),
            colo: Some("LAX".into()),
            loc: Some("US".into()),
            tls: None,
            http: None,
            warp: None,
            reachable: true,
        }
    }

    fn telemetry(cfg: &ShieldConfig, ip: &str) -> TelemetryJson {
        let defenses: LocalDefenseAudit = serde_json::from_value(serde_json::json!({
            "oauth_locked": true, "original_hidden": true, "original_app_exposed": false,
            "hide_original_enabled": true, "sandbox_enabled": true, "telemetry_disabled": true,
            "desktop_pid": null, "desktop_proxy_bound": false, "desktop_quic_disabled": false,
            "desktop_webrtc_locked": false, "unprotected_cli_pids": [], "cli_ready": true,
            "login_item_enabled": true, "daily_patrol_enabled": true
        }))
        .unwrap();
        let mut t = claude_shield_core::build_telemetry_payload(
            cfg,
            claude_shield_core::probe::NetworkProbeResult {
                proxy: channel(ip),
                tun: channel(ip),
                claude_edge: channel(ip),
                api_latency: serde_json::from_value(serde_json::json!({
                    "warm_rtt_ms": null, "cold_connect_ms": null, "jitter_ms": null, "status_code": null
                }))
                .unwrap(),
            },
            defenses,
        );
        t.expected_ip = cfg.expected_ip.clone();
        t
    }

    fn gate(mode: &str, reason: Option<&str>) -> gate_ipc::ProxyGateStatus {
        let mut st = gate_ipc::ProxyGateStatus::stopped(&cfg());
        st.running = true;
        st.mode = mode.into();
        st.reason = reason.map(String::from);
        st
    }

    #[test]
    fn tray_never_reports_stale_success_during_a_transition() {
        let cfg = cfg();
        let mut ok = telemetry(&cfg, EXIT);
        let open = gate("open", None);
        assert!(gate_tip(&open, Some(&ok), "steady").contains("正常"));
        assert!(!gate_tip(&open, None, "steady").contains("正常"));
        assert!(!gate_tip(&open, Some(&ok), "settling").contains("正常"));
        assert!(!gate_tip(&gate("paused", None), Some(&ok), "steady").contains("正常"));
        assert!(!gate_tip(&gate_ipc::ProxyGateStatus::stopped(&cfg), Some(&ok), "steady").contains("正常"));
        ok.claude_edge.reachable = false;
        assert!(!gate_tip(&open, Some(&ok), "steady").contains("正常"));
    }

    #[test]
    fn verified_exit_reopens_holds_and_own_trips_even_while_settling() {
        let cfg = cfg();
        let ok = telemetry(&cfg, EXIT);
        for settling in [false, true] {
            let held = gate("frozen_sleep", Some("exit_verifying"));
            assert_eq!(decide(&cfg, &ok, &held, settling, false).0, GateAction::Resume);
            assert_eq!(decide(&cfg, &ok, &held, settling, true).0, GateAction::Keep);
            let own = gate("tripped_drift", Some("ip_drift"));
            assert_eq!(decide(&cfg, &ok, &own, settling, false).0, GateAction::Resume);
            for reason in ["space_purify_done", "switch_interrupted", "state_corrupt", "aegis_exit_check"] {
                let trip = gate("tripped_drift", Some(reason));
                assert_eq!(decide(&cfg, &ok, &trip, settling, false).0, GateAction::Resume);
                assert_eq!(decide(&cfg, &ok, &trip, settling, true).0, GateAction::Keep);
            }
        }
        // Stopped gate or explicit pause (space switch / purify / manual) is never reopened by the radar.
        let mut stopped = gate("tripped_drift", Some("space_purify_done"));
        stopped.running = false;
        assert_eq!(decide(&cfg, &ok, &stopped, false, false).0, GateAction::Keep);
        assert_eq!(decide(&cfg, &ok, &gate("paused", Some("space_switch")), false, false).0, GateAction::Keep);
        assert_eq!(decide(&cfg, &ok, &gate("paused", Some("space_purify")), false, false).0, GateAction::Keep);
        assert_eq!(decide(&cfg, &ok, &gate("open", None), false, false).0, GateAction::Keep);
    }

    #[test]
    fn drift_trips_after_settling_and_stays_held_during_it() {
        let cfg = cfg();
        let drifted = telemetry(&cfg, "198.51.100.9");
        let open = gate("open", None);
        assert_eq!(decide(&cfg, &drifted, &open, false, false), (GateAction::Trip("ip_drift"), Some("ip_drift")));
        // During the handshake grace an open gate is still closed (fail closed), never left open.
        assert_eq!(decide(&cfg, &drifted, &open, true, false).0, GateAction::Freeze);
        let held = gate("frozen_sleep", Some("exit_verifying"));
        assert_eq!(decide(&cfg, &drifted, &held, true, false).0, GateAction::Keep);
        assert_eq!(decide(&cfg, &drifted, &held, false, false).0, GateAction::Trip("ip_drift"));
    }
}
