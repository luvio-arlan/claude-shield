use crate::windows_mgr;
use tauri::{
    menu::MenuBuilder,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle,
};

pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let menu = MenuBuilder::new(app)
        .text("console", "打开控制台")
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
