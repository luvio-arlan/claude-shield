use crate::{commands, watchers, windows_mgr};
use tauri::{
    menu::MenuBuilder,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager,
};

pub fn update_tooltip(app: &AppHandle, text: &str) {
    if let Some(tray) = app.tray_by_id("radar") {
        let _ = tray.set_tooltip(Some(text));
    }
}

pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let menu = MenuBuilder::new(app)
        .text("console", "打开控制台")
        .text("launch_desktop", "安全启动 Claude 桌面版")
        .text("open_aegis", "打开 Aegis 浏览器")
        .text("recheck", "重新测速与校验")
        .separator()
        .text("check_update", "检查更新")
        .separator()
        .text("quit", "退出 Claude Shield")
        .build()?;
    let mut tray = TrayIconBuilder::with_id("radar")
        .tooltip("Claude Shield")
        .menu(&menu)
        .show_menu_on_left_click(false);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone())
    }
    tray.on_menu_event(|app, event| match event.id().as_ref() {
        "console" => windows_mgr::activate(app, &[], false),
        "launch_desktop" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let engine = app.state::<commands::telemetry::Engine>();
                if let Ok(gate) = engine.gate(false).await {
                    if gate.ok {
                        let ip = gate.proxy_ip;
                        let _ = commands::blocking(move || {
                            let cfg = commands::config();
                            if cfg.gate_enabled && ip == cfg.expected_ip {
                                let _ = claude_shield_core::gate_ipc::ensure_gate_open_after_verified_exit(
                                    &cfg,
                                    "tray_launch_verified",
                                );
                            }
                            claude_shield_core::guard::spawn_hardened_claude_desktop(&cfg, Some(&ip))
                        })
                        .await;
                    } else {
                        let _ = windows_mgr::window_open_launch_guard(
                            app.clone(),
                            windows_mgr::LaunchGuardContext {
                                current_ip: gate.proxy_ip,
                                last_launch_ip: None,
                                expected_ip: gate.expected_ip,
                                tun_ip: gate.tun_ip,
                                gate_ok: false,
                                gate_error: gate.error,
                                claude_loc: gate.claude_loc,
                                purity: None,
                                ip_changed_from_last: true,
                                purity_below_threshold: false,
                                threshold: 78,
                            },
                        )
                        .await;
                    }
                }
            });
        }
        "open_aegis" => {
            tauri::async_runtime::spawn_blocking(|| {
                let _ = claude_shield_core::aegis::open_in_aegis(
                    &commands::config(),
                    Some("https://claude.ai/"),
                );
            });
        }
        "recheck" => watchers::kick(false),
        "check_update" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = windows_mgr::window_open_console(
                    app.clone(),
                    Some("settings".into()),
                    Some(false),
                )
                .await;
                let _ = app.emit("check-updates-now", ());
            });
        }
        "quit" => app.exit(0),
        _ => {}
    })
    .on_tray_icon_event(|tray, event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            position,
            ..
        } = event
        {
            let app = tray.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(e) = windows_mgr::toggle_popover(&app, position.x, position.y) {
                    eprintln!("{e}")
                }
            });
        }
    })
    .build(app)?;
    Ok(())
}
