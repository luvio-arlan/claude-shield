use super::{blocking, config, Message, Reply};
use claude_shield_core::{
    aegis, autopilot, gate_ipc, guard, pf_guard, proc_audit, setup, uninstall,
};
use serde::Serialize;

#[tauri::command(rename_all = "snake_case")]
pub async fn run_setup(
    expected_ip: String,
    proxy_port: u16,
    target_tz: String,
    hide_original: bool,
    autostart: bool,
    patrol: bool,
    profile_name: Option<String>,
) -> Reply<setup::SetupReport> {
    blocking(move || {
        setup::run_setup(
            &config(),
            &setup::SetupOptions {
                expected_ip,
                proxy_port,
                target_tz,
                hide_original,
                enable_autostart: autostart,
                enable_daily_patrol: patrol,
                profile_name,
                enable_proxy_gate: true,
                gate_keep_alive: autostart,
                gate_block_telemetry: true,
                oauth_browser_mode: "aegis".into(),
                install_aegis: true,
                app_bundle_path: std::env::current_exe()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
            },
        )
    })
    .await
}
#[tauri::command]
pub async fn run_uninstall() -> Reply<uninstall::UninstallReport> {
    blocking(|| uninstall::run_uninstall(&config(), false)).await
}
#[tauri::command(rename_all = "snake_case")]
pub async fn kill_claude(include_cli: Option<bool>) -> Reply<guard::KillOutcome> {
    blocking(move || guard::kill_claude_sessions(&config(), include_cli.unwrap_or(false))).await
}
#[derive(Serialize)]
pub struct KillCount {
    killed: usize,
}
#[tauri::command]
pub async fn kill_pids(pids: Vec<String>) -> Reply<KillCount> {
    blocking(move || KillCount {
        killed: proc_audit::kill_live_claude_pids(&pids),
    })
    .await
}
#[tauri::command]
pub async fn hide_original() -> Reply<Message> {
    blocking(|| {
        let cfg = config();
        let actions = guard::hide_original_claude_app(&cfg);
        Message {
            ok: guard::audit_local_defenses(&cfg).original_hidden,
            message: actions.join("；"),
        }
    })
    .await
}
#[tauri::command]
pub async fn get_gate_status() -> Reply<gate_ipc::ProxyGateStatus> {
    blocking(|| gate_ipc::query_gate_status_brief(&config())).await
}
#[tauri::command]
pub async fn control_gate(
    engine: tauri::State<'_, super::telemetry::Engine>,
    action: String,
    reason: Option<String>,
) -> Reply<gate_ipc::ProxyGateStatus> {
    let verified = if matches!(action.as_str(), "open" | "resume" | "open_auto") {
        let cfg = config();
        let gate = engine.gate(true).await?;
        if !gate.ok {
            return Err(gate.error.unwrap_or_else(|| "出口尚未核验".into()));
        }
        Some((gate.expected_ip, cfg.proxy_port))
    } else {
        None
    };
    let is_verify_now = action == "verify_now";
    let res = blocking(move || {
        let cfg = config();
        if verified.is_some_and(|(ip, port)| ip != cfg.expected_ip || port != cfg.proxy_port) {
            return Err("出口配置已变更，请重新核验".into());
        }
        match action.as_str() {
            "start" => gate_ipc::ensure_gate_daemon_started(&cfg),
            "status" => Ok(gate_ipc::query_gate_status_brief(&cfg)),
            _ => gate_ipc::send_gate_control(&cfg, &action, reason.as_deref()),
        }
    })
    .await??;
    if is_verify_now {
        crate::watchers::kick(false);
    }
    Ok(res)
}
#[tauri::command]
pub async fn get_firewall_status() -> Reply<pf_guard::PfGuardStatus> {
    blocking(pf_guard::pf_guard_status).await
}
#[tauri::command(rename_all = "snake_case")]
pub async fn usage_guard_action(action: String, arg: Option<String>) -> Reply<serde_json::Value> {
    use claude_shield_core::{shield_events, usage_guard};
    blocking(move || {
        let cfg = config();
        match action.as_str() {
            "set_strict" => {
                let on = matches!(arg.as_deref(), Some("1" | "true"));
                let ok = usage_guard::set_strict(&cfg, on).is_ok();
                Ok(serde_json::json!({"ok":ok,"strict":on}))
            }
            "block" => {
                let pids = arg
                    .as_deref()
                    .unwrap_or_default()
                    .split(',')
                    .map(str::trim)
                    .filter(|pid| !pid.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                Ok(serde_json::json!({"killed":usage_guard::block_orchestrated(&cfg, &pids)}))
            }
            "alert" => {
                shield_events::record_now(
                    &cfg,
                    shield_events::KIND_USAGE_ALERT,
                    arg.as_deref().unwrap_or("orchestrated"),
                );
                Ok(serde_json::json!({"ok":true}))
            }
            _ => Err("无效的用法守则操作".into()),
        }
    })
    .await?
}
#[tauri::command(rename_all = "snake_case")]
pub async fn set_auto_kill_on_breach(enabled: bool) -> Reply<bool> {
    crate::watchers::set_auto_kill_on_breach(enabled);
    Ok(enabled)
}
#[derive(Serialize)]
pub struct FirewallOutcome {
    ok: bool,
    message: String,
    status: pf_guard::PfGuardStatus,
}
#[tauri::command(rename_all = "snake_case")]
pub async fn toggle_firewall(enable: bool, proxy_port: u16) -> Reply<FirewallOutcome> {
    blocking(move || {
        let mut cfg = config();
        cfg.proxy_port = proxy_port;
        #[cfg(windows)]
        if !enable && !pf_guard::pf_guard_status().launch_daemon_installed {
            let status = pf_guard::pf_guard_status();
            return FirewallOutcome {
                ok: true,
                message: "系统级防泄露未安装或已关闭".into(),
                status,
            };
        }
        let toggle = || {
            if enable {
                pf_guard::enable_pf_guard(&cfg)
            } else {
                pf_guard::disable_pf_guard()
            }
        };
        let result = toggle();
        #[cfg(windows)]
        let result = result.or_else(|message| {
            if enable && !pf_guard::pf_guard_status().launch_daemon_installed {
                crate::shell::start_firewall_service()?;
                toggle()
            } else {
                Err(message)
            }
        });
        let status = pf_guard::pf_guard_status();
        let matches = if enable {
            status.active && status.kernel_verified
        } else {
            !status.active
                && !status.anchor_file_exists
                && !status.pf_conf_hooked
                && status.active_rules_count == 0
        };
        let ok = result.is_ok()
            && matches
            && (!cfg!(windows) || !enable || status.launch_daemon_installed);
        FirewallOutcome {
            ok,
            message: result.err().unwrap_or_else(|| status.note.clone()),
            status,
        }
    })
    .await
}
#[tauri::command]
pub async fn get_aegis_status() -> Reply<aegis::AegisStatus> {
    blocking(|| aegis::aegis_status(&config())).await
}
#[tauri::command]
pub async fn open_aegis(url: Option<String>) -> Reply<aegis::AegisLaunchOutcome> {
    blocking(move || aegis::open_in_aegis(&config(), url.as_deref())).await
}
#[tauri::command]
pub async fn set_oauth_takeover(enabled: bool) -> Reply<aegis::AegisStatus> {
    blocking(move || {
        aegis::set_oauth_takeover(&config(), enabled)?;
        Ok(aegis::aegis_status(
            &claude_shield_core::config::ShieldConfig::load(),
        ))
    })
    .await?
}
#[tauri::command]
pub async fn ensure_protection() -> Reply<autopilot::ProtectionReport> {
    blocking(|| {
        autopilot::ensure_protection(
            &config(),
            std::env::current_exe()
                .ok()
                .as_deref()
                .and_then(std::path::Path::parent),
        )
    })
    .await
}
