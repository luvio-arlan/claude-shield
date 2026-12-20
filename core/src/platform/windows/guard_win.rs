use super::{app_data, detect_win::find_claude_desktop_candidates, proc_win, registry};
use crate::{
    config::ShieldConfig,
    gate_ipc,
    guard::{LaunchDesktopOutcome, LocalDefenseAudit},
    profiles,
};
use std::{fs, io, path::PathBuf, process::Command};
use windows_sys::Win32::{Foundation::{HWND, LPARAM}, UI::WindowsAndMessaging::*};
pub const DESKTOP_LOCALE_PINNED_ACTION: &str = "已将 Claude 桌面版语言设为美国英语";
fn shortcuts(cfg: &ShieldConfig) -> [(PathBuf, PathBuf); 3] {
    let vault = cfg.config_dir.join("vault/shortcuts");
    let programs = app_data(&cfg.home_dir, false).join("Microsoft/Windows/Start Menu/Programs");
    [
        (
            cfg.home_dir.join("Desktop/Claude.lnk"),
            vault.join("Desktop/Claude.lnk"),
        ),
        (
            programs.join("Claude.lnk"),
            vault.join("Programs/Claude.lnk"),
        ),
        (
            programs.join("Anthropic/Claude.lnk"),
            vault.join("Programs/Anthropic/Claude.lnk"),
        ),
    ]
}
pub fn move_shortcuts(cfg: &ShieldConfig, restore: bool) -> io::Result<Vec<String>> {
    let mut changed = Vec::new();
    if !crate::aegis_install::is_real_home(cfg) {
        return Ok(changed);
    }
    for (a, b) in shortcuts(cfg) {
        let (src, dst) = if restore { (b, a) } else { (a, b) };
        if src.try_exists()? {
            if dst.try_exists()? {
                if restore {
                    // Target shortcut already exists (e.g. recreated by Claude Desktop auto-updater):
                    // drop the redundant vault copy instead of failing uninstall/restore.
                    fs::remove_file(&src)?;
                    changed.push(dst.display().to_string());
                    continue;
                }
                // Hiding: overwrite stale vault backup with the newly recreated shortcut.
                fs::remove_file(&dst)?;
            }
            if let Some(dir) = dst.parent() {
                fs::create_dir_all(dir)?;
            }
            if let Err(e) = fs::rename(&src, &dst) {
                // Cross-volume Desktop/OneDrive folders cannot use fs::rename; fall back to copy + remove.
                if e.raw_os_error() == Some(17) || e.kind() == io::ErrorKind::CrossesDevices {
                    fs::copy(&src, &dst)?;
                    fs::remove_file(&src)?;
                } else {
                    return Err(e);
                }
            }
            changed.push(dst.display().to_string());
        }
    }
    Ok(changed)
}
pub(crate) fn shortcuts_hidden(cfg: &ShieldConfig) -> bool {
    let paths = shortcuts(cfg);
    paths.iter().all(|(p, _)| !p.exists()) && paths.iter().any(|(_, p)| p.is_file())
}
pub fn hide_original_claude_app(cfg: &ShieldConfig) -> Vec<String> {
    move_shortcuts(cfg, false).unwrap_or_else(|e| vec![format!("快捷方式未能收起：{e}")])
}
fn pin_pref_file(path: &std::path::Path, backup: &std::path::Path, restore: bool) -> Result<bool, String> {
    let mut pref: serde_json::Value = match fs::read(path) {
        Ok(data) => serde_json::from_slice(&data).map_err(|e| e.to_string())?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(e.to_string()),
    };
    let obj = pref.as_object_mut().ok_or("桌面版偏好设置格式无效")?;
    if restore {
        if !backup.exists() {
            return Ok(false);
        }
        if obj.get("locale").and_then(|v| v.as_str()) != Some("en-US") {
            return Err("桌面版语言已被修改，已保留当前设置和备份".into());
        }
        let old: Option<serde_json::Value> =
            serde_json::from_slice(&fs::read(backup).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        if let Some(v) = old {
            obj.insert("locale".into(), v);
        } else {
            obj.remove("locale");
        }
    } else {
        if obj.get("locale").and_then(|v| v.as_str()) == Some("en-US") {
            return Ok(false);
        }
        if !backup.exists() {
            crate::fs_atomic::write_atomic(
                backup,
                &serde_json::to_vec(&obj.get("locale")).map_err(|e| e.to_string())?,
                0o600,
            )
            .map_err(|e| e.to_string())?;
        }
        obj.insert("locale".into(), "en-US".into());
    }
    crate::fs_atomic::write_atomic(
        path,
        &serde_json::to_vec(&pref).map_err(|e| e.to_string())?,
        0o600,
    )
    .map_err(|e| e.to_string())?;
    if restore {
        fs::remove_file(backup).map_err(|e| e.to_string())?;
    }
    Ok(true)
}
fn locale(cfg: &ShieldConfig, restore: bool) -> Result<bool, String> {
    if !crate::aegis_install::is_real_home(cfg) {
        return Ok(false);
    }
    let primary_path = app_data(&cfg.home_dir, false).join("Claude/Preferences");
    let primary_backup = cfg.config_dir.join("backup/desktop-locale.json");
    let mut changed = pin_pref_file(&primary_path, &primary_backup, restore)?;
    // Pin/restore MSIX virtualized Roaming\Claude\Preferences when the package container exists.
    if let Ok(rd) = fs::read_dir(app_data(&cfg.home_dir, true).join("Packages")) {
        for e in rd.flatten() {
            let pkg = e.file_name().to_string_lossy().into_owned();
            if !crate::platform::windows_contract::is_claude_desktop_package_name(&pkg) {
                continue;
            }
            let msix_dir = e.path().join("LocalCache/Roaming/Claude");
            if msix_dir.is_dir() {
                let bak = cfg.config_dir.join(format!("backup/desktop-locale-msix-{pkg}.json"));
                changed |= pin_pref_file(&msix_dir.join("Preferences"), &bak, restore)?;
            }
        }
    }
    // Also pin active secondary space's isolated `--user-data-dir/Preferences` so non-primary spaces match en-US.
    if !restore {
        let active = profiles::active_profile(cfg);
        if let Some(dir) = profiles::desktop_user_data_dir(cfg, &active) {
            let sec_backup = cfg.config_dir.join(format!("backup/desktop-locale-{}.json", active.id));
            changed |= pin_pref_file(&dir.join("Preferences"), &sec_backup, false)?;
        }
    }
    Ok(changed)
}
pub fn ensure_desktop_locale_pin(cfg: &ShieldConfig) -> Result<bool, String> {
    locale(cfg, false)
}
pub fn ensure_desktop_locale_pin_fresh(cfg: &ShieldConfig) -> Result<bool, String> {
    locale(cfg, false)
}
pub fn restore_desktop_locale(cfg: &ShieldConfig) -> Result<bool, String> {
    locale(cfg, true)
}
pub fn audit_local_defenses(cfg: &ShieldConfig) -> LocalDefenseAudit {
    let gate = gate_ipc::query_gate_status_brief(cfg);
    let allowed_ports: Vec<u16> = if cfg.gate_enabled && gate.running {
        let live_gate_port = if gate.gate_port > 0 { gate.gate_port } else { cfg.gate_port };
        vec![live_gate_port]
    } else if cfg.client_proxy_port() != cfg.proxy_port {
        vec![cfg.client_proxy_port(), cfg.proxy_port]
    } else {
        vec![cfg.proxy_port]
    };
    let p = proc_win::inspect_claude_processes_ports(&allowed_ports);
    let shortcuts = shortcuts(cfg);
    let exposed = shortcuts.iter().any(|(a, _)| a.is_file());
    let bin = cfg.home_dir.join(".local/bin");
    let cli_ready = ["claude.cmd", "claude.ps1"]
        .iter()
        .all(|s| crate::detect::is_shield_managed_wrapper(&bin.join(s)))
        && std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .find(|d| {
                ["claude.exe", "claude.cmd", "claude.bat"]
                    .iter()
                    .any(|n| d.join(n).is_file())
            })
            .is_some_and(|d| {
                crate::platform::normalize_path_key(&d) == crate::platform::normalize_path_key(&bin)
            })
        && !bin.join("claude.exe").exists();
    let settings = profiles::active_profile(cfg)
        .cli_config_dir
        .map(PathBuf::from)
        .unwrap_or_else(|| cfg.home_dir.join(".claude"))
        .join("settings.json");
    let (sandbox_enabled, telemetry_disabled) = crate::guard::read_settings_flags_cached(&settings);
    LocalDefenseAudit {
        usage: crate::usage_guard::evaluate(cfg, &p),
        oauth_locked: super::aegis_win::oauth_registered(cfg),
        original_hidden: !exposed && shortcuts.iter().any(|(_, b)| b.exists()),
        original_app_exposed: exposed,
        hide_original_enabled: cfg.hide_original,
        sandbox_enabled,
        telemetry_disabled,
        desktop_pid: p.desktop_pid,
        desktop_pids: p.desktop_pids,
        desktop_proxy_bound: p.desktop_proxy_bound,
        desktop_bypass_locked: p.desktop_bypass_locked,
        desktop_quic_disabled: p.desktop_quic_disabled,
        desktop_webrtc_locked: p.desktop_webrtc_locked,
        active_cli_pids: p.active_cli_pids,
        unprotected_cli_pids: p.unprotected_cli_pids,
        unprotected_cli_details: p.unprotected_cli_details,
        cli_ready,
        login_item_enabled: crate::aegis_install::is_real_home(cfg)
            && (registry::read(super::ipc_win::RUN, super::ipc_win::RUN_APP)
                .ok()
                .flatten()
                .is_some()
                || registry::read(super::ipc_win::RUN, super::ipc_win::RUN_GATE)
                    .ok()
                    .flatten()
                    .is_some()),
        daily_patrol_enabled: super::setup_win::is_daily_patrol_task_registered(cfg),
        gate_running: gate.running,
        gate_mode: gate.mode,
        pf_guard_configured: crate::aegis_install::is_real_home(cfg)
            && super::wfp_client::is_pf_kernel_verified(),
    }
}
fn restore_desktop_window(pid: u32) -> bool {
    struct Search {
        pid: u32,
        window: HWND,
    }
    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> i32 {
        // EnumWindows calls synchronously with the stack-owned search below.
        let search = unsafe { &mut *(data as *mut Search) };
        let mut owner_pid = 0;
        unsafe { GetWindowThreadProcessId(window, &mut owner_pid) };
        if owner_pid == search.pid && unsafe { GetWindowTextLengthW(window) } > 0
            && unsafe { GetWindow(window, GW_OWNER) }.is_null() {
            if unsafe { IsWindowVisible(window) } != 0 {
                search.window = window;
                return 0;
            }
            if search.window.is_null() {
                search.window = window;
            }
        }
        1
    }
    let mut search = Search { pid, window: std::ptr::null_mut() };
    unsafe {
        EnumWindows(Some(visit), (&mut search as *mut Search) as LPARAM);
        if search.window.is_null() {
            return false;
        }
        if IsIconic(search.window) != 0 {
            ShowWindow(search.window, SW_RESTORE);
        } else {
            ShowWindow(search.window, SW_SHOW);
        }
        SetForegroundWindow(search.window) != 0
    }
}
pub fn spawn_hardened_claude_desktop(
    cfg: &ShieldConfig,
    verified_ip: Option<&str>,
) -> LaunchDesktopOutcome {
    let launch = || -> Result<LaunchDesktopOutcome, String> {
        if !cfg.is_ip_configured() || !cfg.gate_enabled || !crate::aegis_install::is_real_home(cfg)
        {
            return Err("当前配置无法安全启动桌面版".into());
        }
        let gate = gate_ipc::ensure_gate_daemon_started(cfg)?;
        let mut effective_cfg = cfg.clone();
        if gate.gate_port > 0 {
            effective_cfg.gate_port = gate.gate_port;
        }
        if gate.mode != "open"
            || gate.upstream_port != cfg.proxy_port
            || verified_ip.is_some_and(|ip| ip != cfg.expected_ip)
            || (verified_ip.is_none()
                && crate::exit_lease::check_verified_exit_lease(cfg).is_none())
        {
            return Err("保护通道尚未核验".into());
        }
        let existing = proc_win::inspect_claude_processes_ports(&[gate.gate_port]);
        let active_dir = profiles::desktop_user_data_dir(cfg, &profiles::active_profile(cfg));
        if !existing.desktop_pids.is_empty() {
            let pid = existing.desktop_pid.as_deref().and_then(|s| s.parse().ok());
            if pid.is_none() || !existing.desktop_proxy_bound || !existing.desktop_bypass_locked
                || !existing.desktop_quic_disabled || !existing.desktop_webrtc_locked {
                return Err("检测到未受保护的 Claude 桌面版正在运行，请先关闭后再通过保护通道启动".into());
            }
            if pid.is_some_and(|p| desktop_pid_matches_space(cfg, p, active_dir.as_deref())) {
                let ok = pid.is_some_and(restore_desktop_window);
                return Ok(LaunchDesktopOutcome {
                    ok, already_running: true, pid,
                    message: if ok { "已将受保护的 Claude 桌面版切至前台" } else { "受保护的 Claude 桌面版正在运行，未能将窗口切至前台" }.into(),
                });
            }
            let _ = crate::proc_audit::kill_live_claude_pids(&existing.desktop_pids);
        }
        let candidates = find_claude_desktop_candidates(&cfg.home_dir);
        if candidates.is_empty() {
            return Err("未检测到 Claude 桌面版".into());
        }
        ensure_desktop_locale_pin(&effective_cfg)?;
        let mut last_err = None;
        for exe in candidates {
            let mut cmd = Command::new(&exe);
            crate::guard::apply_hardened_env(&mut cmd, &effective_cfg);
            cmd.arg(format!(
                "--proxy-server=http://127.0.0.1:{}",
                gate.gate_port
            ))
            .args([
                "--proxy-bypass-list=localhost;127.0.0.1;[::1]",
                "--disable-quic",
                "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
                "--disable-features=DnsOverHttps",
                "--lang=en-US",
            ]);
            if let Some(ref dir) = active_dir {
                cmd.arg(format!("--user-data-dir={}", dir.display()));
            }
            match cmd.spawn() {
                Ok(child) => {
                    return Ok(LaunchDesktopOutcome {
                        ok: true,
                        already_running: false,
                        pid: Some(child.id()),
                        message: "已启动受保护的桌面版".into(),
                    });
                }
                Err(e) => last_err = Some(e.to_string()),
            }
        }
        Err(last_err.unwrap_or_else(|| "启动 Claude 桌面版失败".into()))
    };
    launch().unwrap_or_else(|message| LaunchDesktopOutcome {
        ok: false,
        already_running: false,
        pid: None,
        message,
    })
}

fn desktop_pid_matches_space(cfg: &ShieldConfig, pid: u32, expected_dir: Option<&std::path::Path>) -> bool {
    let Some(args) = proc_win::argv_of(pid) else {
        return false;
    };
    let actual_dir = args
        .iter()
        .find_map(|a| a.strip_prefix("--user-data-dir="))
        .map(std::path::Path::new);
    let dir_ok = match (expected_dir, actual_dir) {
        (None, None) => true,
        (Some(exp), Some(act)) => {
            crate::platform::normalize_path_key(exp) == crate::platform::normalize_path_key(act)
        }
        _ => false,
    };
    if !dir_ok {
        return false;
    }
    proc_win::env_lookup_first(pid, &["TZ"])
        .flatten()
        .is_some_and(|(_, tz)| tz == cfg.target_tz)
}
