use crate::commands::{blocking, config, err, Reply};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

#[derive(Default)]
pub struct LaunchGuardState(pub Mutex<Option<LaunchGuardContext>>);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NavigateSectionPayload {
    section: String,
    first_run: bool,
}

fn prefers_dark_theme() -> bool {
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .ok();
        key
            .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme").ok())
            .is_some_and(|v| v == 0)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn surface_bg_color() -> tauri::window::Color {
    if prefers_dark_theme() {
        tauri::window::Color(17, 18, 20, 255)
    } else {
        tauri::window::Color(247, 247, 245, 255)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchGuardContext {
    #[serde(rename = "currentIP")]
    pub current_ip: String,
    #[serde(rename = "lastLaunchIP")]
    pub last_launch_ip: Option<String>,
    #[serde(rename = "expectedIP")]
    pub expected_ip: String,
    #[serde(rename = "tunIP")]
    pub tun_ip: String,
    #[serde(rename = "gateOK")]
    pub gate_ok: bool,
    pub gate_error: Option<String>,
    pub claude_loc: Option<String>,
    // Preserve the TS report verbatim, including nullable fields in older snapshots.
    pub purity: Option<serde_json::Value>,
    pub ip_changed_from_last: bool,
    pub purity_below_threshold: bool,
    pub threshold: u8,
}

fn show(app: &AppHandle, label: &str, query: &str) -> tauri::Result<WebviewWindow> {
    if let Some(window) = app.get_webview_window(label) {
        if label != "console" && label != "launch-guard" {
            let mut url = window.url()?;
            if url.query() != Some(query) {
                url.set_query(Some(query));
                window.navigate(url)?;
            }
        }
        window.unminimize()?;
        window.show()?;
        window.set_focus()?;
        return Ok(window);
    }
    let builder =
        WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("/?{query}").into()))
            .title("Claude Shield")
            .background_color(surface_bg_color());
    match label {
        "console" => builder
            .inner_size(1120., 784.)
            .min_inner_size(1000., 700.)
            .center(),
        "launch-guard" => builder
            .inner_size(664., 620.)
            .decorations(false)
            .always_on_top(true)
            .center(),
        _ => builder
            .inner_size(420., 580.)
            .visible(false)
            .decorations(false)
            .always_on_top(true)
            .resizable(false)
            .skip_taskbar(true),
    }
    .build()
}

#[tauri::command(rename_all = "snake_case")]
pub async fn window_open_console(
    app: AppHandle,
    section: Option<String>,
    is_first_run: Option<bool>,
    check_update: Option<bool>,
) -> Reply<()> {
    let sec = section.unwrap_or_else(|| "radar".into());
    let first_run = is_first_run == Some(true);
    let check_now = check_update == Some(true);
    let query = {
        let mut ser = url::form_urlencoded::Serializer::new(String::from("view=console"));
        ser.append_pair("section", &sec)
            .append_pair("firstRun", if first_run { "1" } else { "0" });
        if check_now {
            ser.append_pair("checkUpdate", "1");
        }
        ser.finish()
    };
    blocking(move || {
        let existed = app.get_webview_window("console").is_some();
        let window = show(&app, "console", &query).map_err(err)?;
        if existed {
            let _ = window.emit(
                "navigate-section",
                NavigateSectionPayload {
                    section: sec,
                    first_run,
                },
            );
            if check_now {
                let _ = app.emit("check-updates-now", ());
            }
        }
        Ok(())
    })
    .await?
}
#[tauri::command]
pub async fn get_launch_guard_context(
    state: tauri::State<'_, LaunchGuardState>,
) -> Reply<Option<LaunchGuardContext>> {
    Ok(state.0.lock().ok().and_then(|g| g.clone()))
}
#[tauri::command]
pub async fn window_open_launch_guard(app: AppHandle, context: LaunchGuardContext) -> Reply<()> {
    blocking(move || {
        if let Some(state) = app.try_state::<LaunchGuardState>() {
            if let Ok(mut guard) = state.0.lock() {
                *guard = Some(context.clone());
            }
        }
        let window = show(&app, "launch-guard", "view=launch-guard").map_err(err)?;
        window.emit("launch-guard-context", context).map_err(err)
    })
    .await?
}
#[tauri::command]
pub async fn window_hide(window: WebviewWindow) -> Reply<()> {
    window.hide().map_err(err)?;
    window.destroy().map_err(err)
}

pub fn toggle_popover(app: &AppHandle, x: f64, y: f64) -> tauri::Result<()> {
    if let Some(win) = app.get_webview_window("popover") {
        if win.is_visible()? {
            return win.destroy();
        }
    }
    let window = show(app, "popover", "view=popover")?;
    if let Some(monitor) = app.monitor_from_point(x, y)? {
        let work = monitor.work_area();
        let size = window.outer_size()?;
        let clamp = |point: i32, start: i32, span: u32, len: u32| {
            point.clamp(start, start.saturating_add(span.saturating_sub(len) as i32))
        };
        window.set_position(tauri::PhysicalPosition::new(
            clamp(
                x as i32 - size.width as i32 / 2,
                work.position.x,
                work.size.width,
                size.width,
            ),
            clamp(
                y as i32 - size.height as i32 - 4,
                work.position.y,
                work.size.height,
                size.height,
            ),
        ))?;
    }
    window.show()?;
    window.set_focus()
}

pub fn activate(app: &AppHandle, args: &[String], first: bool) {
    if let Some(pair) = args.windows(2).find(|p| p[0] == "--url") {
        let raw = pair[1].clone();
        tauri::async_runtime::spawn_blocking(move || {
            claude_shield_core::aegis::handle_oauth_url(&config(), &raw)
        });
    } else if !first || !args.iter().any(|s| s == "--radar-only") {
        let app = app.clone();
        let first_run =
            args.iter().any(|s| s == "--first-run") || (first && !config().is_ip_configured());
        tauri::async_runtime::spawn(async move {
            if let Err(e) = window_open_console(app, None, Some(first_run), None).await {
                eprintln!("{e}")
            }
        });
    }
}
