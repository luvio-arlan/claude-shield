use crate::commands::{blocking, config, extras::get_mihomo_selections, telemetry::Engine};
use crate::windows_mgr::{window_open_launch_guard, LaunchGuardContext};
use claude_shield_core::{
    config::ShieldConfig, gate_ipc, purity_score::is_region_supported, TelemetryJson,
};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager};

static POWER_CHANGED: tokio::sync::Notify = tokio::sync::Notify::const_new();

#[cfg(windows)]
mod power {
    use std::ffi::c_void;
    use windows_sys::Win32::{System::Power::*, UI::WindowsAndMessaging::*};

    unsafe extern "system" fn changed(_: *const c_void, event: u32, _: *const c_void) -> u32 {
        if matches!(
            event,
            PBT_APMSUSPEND | PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMECRITICAL | PBT_APMRESUMESUSPEND
        ) {
            super::POWER_CHANGED.notify_one();
        }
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

fn enforce(
    cfg: &ShieldConfig,
    t: &TelemetryJson,
    settling: bool,
) -> Result<(gate_ipc::ProxyGateStatus, Option<&'static str>), String> {
    let status = gate_ipc::query_gate_status_brief(cfg);
    if !cfg.is_ip_configured()
        || cfg.expected_ip != t.expected_ip
        || cfg.proxy_port != t.proxy_port
        || status.mode == "paused"
    {
        return Ok((status, None));
    }
    let probes = [&t.proxy, &t.tun, &t.claude_edge];
    let drift = probes.iter().any(|p| {
        p.reachable && p.ip.parse::<std::net::IpAddr>().is_ok() && p.ip != cfg.expected_ip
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
        Some("blocked_region")
    } else {
        None
    };
    if !settling {
        if let Some(reason) = reason {
            let status = if status.mode == "tripped_drift" {
                status
            } else {
                control(cfg, "trip", reason)?
            };
            return Ok((status, Some(reason)));
        }
    }
    let verified = probes
        .iter()
        .all(|p| p.reachable && p.ip == cfg.expected_ip)
        && [t.tun.loc.as_deref(), t.claude_edge.loc.as_deref()]
            .into_iter()
            .flatten()
            .any(is_region_supported)
        && !banned
        && !exposed;
    if status.mode == "open" && (!verified || settling) {
        return Ok((control(cfg, "freeze_sleep", "network_unverified")?, None));
    }
    if !settling
        && verified
        && status.mode == "frozen_sleep"
        && matches!(
            status.reason.as_deref(),
            Some("network_unverified" | "boot_unverified" | "system_sleep")
        )
    {
        return Ok((control(cfg, "resume", "verified")?, None));
    }
    Ok((status, None))
}

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        #[cfg(windows)]
        let _power = power::Subscription::register();
        let mut power_transition = false;
        let mut previous_route = route();
        let mut last_tick = SystemTime::now();
        let mut grace = None;
        let mut last_alert = None;
        let mut nodes = None;
        let mut last_api_probe: Option<std::time::Instant> = None;
        loop {
            let cfg = config();
            let current_route = route();
            let now = SystemTime::now();
            let visible = app
                .webview_windows()
                .values()
                .any(|w| w.is_visible().unwrap_or(false));
            let selections = if cfg.is_ip_configured() {
                get_mihomo_selections().await.ok()
            } else {
                None
            };
            let transition = power_transition
                || current_route != previous_route
                || now
                    .duration_since(last_tick)
                    .map_or(true, |d| d > Duration::from_secs(45))
                || matches!((&nodes,&selections),(Some(a),Some(b)) if a!=b);
            nodes = selections;
            previous_route = current_route;
            if transition {
                grace = Some(now + Duration::from_secs(12));
                let cfg = cfg.clone();
                let _ = blocking(move || {
                    claude_shield_core::exit_lease::invalidate_verified_exit_lease(&cfg);
                    if gate_ipc::query_gate_status_brief(&cfg).mode == "open" {
                        let _ = control(&cfg, "freeze_sleep", "network_unverified");
                    }
                })
                .await;
            }
            if cfg.is_ip_configured() && cfg.gate_enabled {
                let _ = blocking(|| gate_ipc::ensure_gate_daemon_started(&config())).await;
            }
            if visible || cfg.is_ip_configured() {
                let api_due = last_api_probe.is_none_or(|t| t.elapsed() >= Duration::from_secs(55));
                let skip_api = !visible && !api_due;
                if let Ok(t) = app
                    .state::<Engine>()
                    .telemetry(true, transition, skip_api)
                    .await
                {
                    if !skip_api && t.api_latency.warm_rtt_ms.is_some() {
                        last_api_probe = Some(std::time::Instant::now());
                    }
                    let settling = grace.is_some_and(|deadline| SystemTime::now() < deadline);
                    if let Ok((t, Ok((status, incident)))) = blocking(move || {
                        let result = enforce(&config(), &t, settling);
                        (t, result)
                    })
                    .await
                    {
                        if app
                            .webview_windows()
                            .values()
                            .any(|w| w.is_visible().unwrap_or(false))
                        {
                            let _ = app.emit("telemetry-updated", &t);
                            let _ = app.emit("gate-updated", &status);
                        }
                        let alert = incident.filter(|_| active(&t));
                        if let Some(reason) = alert.filter(|r| Some(*r) != last_alert) {
                            let message = match reason {
                                "unprotected_process" => "检测到未受保护的 Claude 进程",
                                "blocked_region" => "出口地区不受支持",
                                _ => "出口 IP 与白名单不一致",
                            };
                            let _ = app.emit("protection-alert", message);
                            let last =
                                std::fs::read_to_string(cfg.config_dir.join("last_launch_ip"))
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
                        last_alert = alert;
                    }
                }
            }
            last_tick = SystemTime::now();
            power_transition = tokio::select! {
                _=POWER_CHANGED.notified()=>true,
                _=tokio::time::sleep(Duration::from_secs(if visible { 5 } else { 15 }))=>false,
            };
        }
    });
}
