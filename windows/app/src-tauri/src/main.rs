#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod serial;
#[cfg(windows)]
mod shell;
mod tray;
mod updater;
mod watchers;
mod windows_mgr;

use commands::{extras::*, protection::*, spaces::*, switches::*, telemetry::*};
use serial::*;
use tauri::Manager;
use updater::*;
use windows_mgr::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            windows_mgr::activate(app, &args, false)
        }))
        .setup(|app| {
            let cfg = commands::config();
            let recovery = std::thread::spawn(move || recover_startup(&cfg))
                .join()
                .unwrap_or_else(|_| Some("上次切换恢复失败，请检查当前空间和节点".into()));
            app.manage(StartupRecovery(std::sync::Mutex::new(recovery)));
            app.manage(Engine::start()?);
            app.manage(windows_mgr::LaunchGuardState::default());
            tauri::async_runtime::spawn_blocking(updater::cleanup_stale_installers);
            tray::install(app.handle())?;
            watchers::start(app.handle().clone());
            windows_mgr::activate(app.handle(), &std::env::args().collect::<Vec<_>>(), true);
            Ok(())
        })
        .on_window_event(|window, event| {
            if matches!(window.label(), "popover" | "tray-menu")
                && matches!(event, tauri::WindowEvent::Focused(false))
            {
                let _ = window.hide();
                let window = window.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    if matches!(window.is_visible(), Ok(false)) {
                        let _ = window.destroy();
                    }
                });
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_telemetry,
            get_cached_snapshot,
            get_defenses,
            evaluate_gate,
            run_purity_audit,
            run_patrol,
            detect_environment,
            run_setup,
            run_uninstall,
            launch_desktop,
            kill_claude,
            kill_pids,
            hide_original,
            get_gate_status,
            control_gate,
            set_auto_kill_on_breach,
            usage_guard_action,
            get_firewall_status,
            toggle_firewall,
            get_aegis_status,
            open_aegis,
            set_oauth_takeover,
            ensure_protection,
            get_profiles,
            upsert_profile,
            switch_space,
            take_switch_recovery,
            delete_profile,
            space_action,
            get_events,
            get_events_weekly_summary,
            start_phone_check,
            get_phone_check_status,
            stop_phone_check,
            mihomo_request,
            get_mihomo_selections,
            is_mihomo_available,
            evaluate_node_switch,
            purify_scan,
            purify_execute,
            check_app_update,
            install_app_update,
            claim_guardian_serial,
            window_hide,
            window_open_console,
            window_open_launch_guard,
            get_launch_guard_context,
            get_wsl_bridge_status
        ])
        .build(tauri::generate_context!())?;
    app.run(|_, event| {
        if let tauri::RunEvent::ExitRequested {
            code: None, api, ..
        } = event
        {
            api.prevent_exit()
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    #[test]
    fn every_bridge_invoke_has_exactly_one_handler() {
        let bridge = include_str!("../../src/bridge/tauri.ts");
        let invoked: BTreeSet<_> = bridge
            .split("invoke")
            .skip(2)
            .filter_map(|part| {
                part.split_once("(\"")
                    .and_then(|(_, s)| s.split_once('"'))
                    .map(|(name, _)| name)
            })
            .collect();
        let source = include_str!("main.rs");
        let registered = source
            .split_once("tauri::generate_handler![")
            .expect("handler")
            .1
            .split_once(']')
            .expect("list")
            .0
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        assert_eq!(registered.len(), invoked.len());
        assert_eq!(registered.into_iter().collect::<BTreeSet<_>>(), invoked);
    }
}
