use super::{aegis_win, detect_win, guard_win, ipc_win, registry};
use crate::{
    config::ShieldConfig,
    fs_atomic::write_atomic,
    profiles,
    setup::{validate_ip_input, validate_tz_input, SetupOptions, SetupReport},
    uninstall::UninstallReport,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::platform::windows_contract::WRAPPERS;
fn store(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic(path, bytes, 0o600)
}
fn original_path(cfg: &ShieldConfig, name: &str) -> PathBuf {
    cfg.home_dir
        .join(".local/bin")
        .join(format!("shield-original-{name}"))
}
pub fn original_cli(cfg: &ShieldConfig) -> Option<String> {
    ["claude.exe", "claude.cmd"]
        .iter()
        .filter(|n| cfg.config_dir.join("backup/wrappers").join(n).is_file())
        .map(|n| original_path(cfg, n))
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
}
fn deploy(cfg: &ShieldConfig, opts: &SetupOptions) -> Result<Vec<String>, String> {
    let ip = validate_ip_input(&opts.expected_ip)?;
    let tz = validate_tz_input(&opts.target_tz)?;
    if opts.proxy_port == 0 {
        return Err("代理端口不能为零".into());
    }
    let setup = || -> io::Result<()> {
        let bin = cfg.home_dir.join(".local/bin");
        fs::create_dir_all(&bin)?;
        let exe = ipc_win::resolve_core_binary_for_daemon(cfg)
            .ok_or_else(|| io::Error::other("未找到 claude-shield-core.exe"))?;
        let dst = bin.join("claude-shield-core.exe");
        if fs::canonicalize(&exe).ok() != fs::canonicalize(&dst).ok() {
            let bytes = fs::read(&exe)?;
            if store(&dst, &bytes).is_err() {
                // `.local\bin\claude-shield-core.exe` may be locked by a running `gate-daemon`.
                // Stop the daemon (and/or move the running image to `.old` which Windows allows) before retry.
                let _ = crate::gate_ipc::send_gate_control(cfg, "shutdown", Some("upgrade_core"));
                let _ = crate::gate_ipc::wait_until_gate_stopped(cfg, std::time::Duration::from_millis(1500));
                if store(&dst, &bytes).is_err() {
                    let old = bin.join("claude-shield-core.exe.old");
                    let _ = fs::remove_file(&old);
                    let _ = fs::rename(&dst, &old);
                    store(&dst, &bytes)?;
                }
            }
        }
        for name in ["claude.exe", "claude.cmd", "claude.ps1", "claude"] {
            let src = bin.join(name);
            let bak = original_path(cfg, name);
            if fs::symlink_metadata(&src).is_ok() && !crate::detect::is_shield_managed_wrapper(&src)
            {
                if fs::symlink_metadata(&bak).is_ok() {
                    return Err(io::Error::other("原始命令备份已存在，已保留两份文件"));
                }
                let receipt = cfg.config_dir.join("backup/wrappers").join(name);
                store(&receipt, name.as_bytes())?;
                fs::rename(src, bak)?;
            }
        }
        for (name, content) in WRAPPERS {
            store(&bin.join(name), content.as_bytes())?;
        }
        for (name, value) in [
            ("expected_ip", ip.clone()),
            ("target_tz", tz.clone()),
            ("proxy_port", opts.proxy_port.to_string()),
            (
                "gate_port",
                crate::gate_lifecycle::choose_gate_port_for_setup(cfg, opts.proxy_port).to_string(),
            ),
            ("gate_enabled", u8::from(opts.enable_proxy_gate).to_string()),
            (
                "gate_keep_alive",
                u8::from(opts.gate_keep_alive).to_string(),
            ),
            (
                "gate_block_telemetry",
                u8::from(opts.gate_block_telemetry).to_string(),
            ),
            ("hide_original", u8::from(opts.hide_original).to_string()),
            ("daily_patrol_enabled", u8::from(opts.enable_daily_patrol).to_string()),
            ("oauth_browser_mode", opts.oauth_browser_mode.clone()),
        ] {
            store(&cfg.config_dir.join(name), format!("{value}\n").as_bytes())?;
        }
        let fresh = ShieldConfig::from_home(cfg.home_dir.clone());
        profiles::sync_primary_on_setup(
            &fresh,
            &ip,
            opts.proxy_port,
            &tz,
            opts.profile_name.as_deref(),
        );
        let profile = profiles::active_profile(&fresh);
        let dir = profile
            .cli_config_dir
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.home_dir.join(".claude"));
        fs::create_dir_all(&dir)?;
        let settings = dir.join("settings.json");
        let bak = cfg
            .config_dir
            .join("backup")
            .join(format!("settings-{}.json", profile.id));
        let original = read_optional(&settings)?;
        let current: serde_json::Map<String, serde_json::Value> =
            serde_json::from_slice(original.as_deref().unwrap_or(b"{}"))?;
        if ["sandbox", "env"]
            .iter()
            .any(|k| current.get(*k).is_some_and(|v| !v.is_object()))
        {
            return Err(io::Error::other("命令行配置格式无效，已保留原文件"));
        }
        let applied = profiles::profile_settings_bytes(current.into(), &fresh, &profile)?;
        if !bak.try_exists()? {
            store(&bak, &serde_json::to_vec(&original)?)?;
        }
        store(&bak.with_extension("applied"), &applied)?;
        store(&settings, &applied)?;
        if aegis_win::is_real_home(cfg) {
            registry::update_path_prepend(cfg, &bin.to_string_lossy())?;
            sync_daily_patrol_task(cfg, opts.enable_daily_patrol);
            if opts.enable_autostart {
                let app_exe = PathBuf::from(&opts.app_bundle_path);
                let radar_exe = if app_exe.is_file()
                    && app_exe
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case("Claude Shield.exe"))
                {
                    Some(app_exe)
                } else {
                    std::env::var_os("ProgramFiles")
                        .map(|p| PathBuf::from(p).join("Claude Shield/Claude Shield.exe"))
                        .filter(|p| p.is_file())
                };
                if let Some(app_path) = radar_exe {
                    registry::update(
                        cfg,
                        ipc_win::RUN,
                        ipc_win::RUN_APP,
                        registry::Value {
                            kind: 1,
                            text: format!("\"{}\" --radar-only", app_path.display()),
                        },
                    )?;
                }
            } else {
                registry::restore(cfg, ipc_win::RUN, ipc_win::RUN_APP)?;
            }
            if opts.enable_proxy_gate && (opts.enable_autostart || opts.gate_keep_alive) {
                if !ipc_win::install_gate_launch_agent(cfg, true) {
                    return Err(io::Error::other("未能设置网关登录启动"));
                }
            } else {
                registry::restore(cfg, ipc_win::RUN, ipc_win::RUN_GATE)?;
            }
            if opts.enable_proxy_gate {
                crate::gate_ipc::ensure_gate_daemon_started(&fresh).map_err(io::Error::other)?;
            }
            if super::wfp_client::is_pf_kernel_verified() {
                let _ = super::wfp_client::boot_reload_pf_guard(&fresh);
            }
            guard_win::move_shortcuts(cfg, !opts.hide_original)?;
            guard_win::ensure_desktop_locale_pin(cfg).map_err(io::Error::other)?;
            aegis_win::set_oauth(cfg, opts.oauth_browser_mode != "clipboard")
                .map_err(io::Error::other)?;
            let wsl = detect_win::detect_wsl2_status(&cfg.home_dir);
            if wsl.installed {
                let helper=format!("# Source this file inside WSL2. Shield's gate only listens on loopback.\nif [ \"$(wslinfo --networking-mode 2>/dev/null)\" != mirrored ]; then\n  echo '需要 WSL2 镜像网络模式' >&2\n  return 1\nfi\nexport HTTP_PROXY={} HTTPS_PROXY={} ALL_PROXY={} NO_PROXY=localhost,127.0.0.1,::1\n",fresh.client_proxy_http_url(),fresh.client_proxy_http_url(),fresh.client_proxy_socks_url());
                store(&cfg.config_dir.join("wsl2-proxy.sh"), helper.as_bytes())?;
            }
        }
        let _ = crate::shield_events::ensure_guard_since(cfg);
        store(&cfg.config_dir.join("setup_complete"), b"1\n")
    };
    setup().map_err(|e| e.to_string())?;
    Ok(vec!["已部署命令行保护并保存出口配置".into()])
}
pub fn run_setup(cfg: &ShieldConfig, opts: &SetupOptions) -> SetupReport {
    let result = deploy(cfg, opts);
    let ok = result.is_ok();
    let (actions, warnings) = match result {
        Ok(a) => (a, vec![]),
        Err(e) => (vec![], vec![e]),
    };
    SetupReport {
        ok,
        actions,
        warnings,
        expected_ip: opts.expected_ip.clone(),
        target_tz: opts.target_tz.clone(),
        proxy_port: opts.proxy_port,
    }
}
fn read_optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
const PATROL_TASK_NAME: &str = "ClaudeShieldDailyPatrol";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PATROL_TASK_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(60);

fn patrol_task_cache() -> &'static std::sync::Mutex<Option<(std::time::Instant, bool)>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<(std::time::Instant, bool)>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

fn schtasks_cmd(args: &[&str]) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("schtasks.exe");
    cmd.args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd
}

fn sync_daily_patrol_task(cfg: &ShieldConfig, enable: bool) {
    if !aegis_win::is_real_home(cfg) {
        return;
    }
    let _ = schtasks_cmd(&["/Delete", "/TN", PATROL_TASK_NAME, "/F"]).status();
    let mut created = false;
    if enable {
        if let Some(core) = ipc_win::resolve_core_binary_for_daemon(cfg) {
            let tr = format!("\"{}\" patrol --notify", core.display());
            created = schtasks_cmd(&[
                "/Create", "/TN", PATROL_TASK_NAME, "/SC", "DAILY", "/ST", "09:30", "/TR", &tr,
                "/F",
            ])
            .status()
            .is_ok_and(|s| s.success());
        }
    }
    if let Ok(mut guard) = patrol_task_cache().lock() {
        *guard = Some((std::time::Instant::now(), enable && created));
    }
}

pub fn is_daily_patrol_task_registered(cfg: &ShieldConfig) -> bool {
    if !aegis_win::is_real_home(cfg) {
        return fs::read_to_string(cfg.config_dir.join("daily_patrol_enabled"))
            .map(|s| s.trim() == "1")
            .unwrap_or(false);
    }
    if let Ok(guard) = patrol_task_cache().lock() {
        if let Some((at, val)) = *guard {
            if at.elapsed() < PATROL_TASK_CACHE_TTL {
                return val;
            }
        }
    }
    let registered = schtasks_cmd(&["/Query", "/TN", PATROL_TASK_NAME])
        .status()
        .is_ok_and(|s| s.success());
    if let Ok(mut guard) = patrol_task_cache().lock() {
        *guard = Some((std::time::Instant::now(), registered));
    }
    registered
}

fn strip_shield_settings_keys(path: &Path) -> io::Result<()> {
    let raw = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let Ok(mut val) = serde_json::from_slice::<serde_json::Value>(&raw) else {
        return Ok(());
    };
    if !crate::uninstall::strip_shield_injected_settings(&mut val) {
        return Ok(());
    }
    let mut out = serde_json::to_vec_pretty(&val)?;
    out.push(b'\n');
    store(path, &out)
}

fn restore(cfg: &ShieldConfig, remove_app: bool) -> (Vec<String>, Vec<String>) {
    let mut restored = Vec::new();
    let mut warnings = Vec::new();
    let bin = cfg.home_dir.join(".local/bin");
    if aegis_win::is_real_home(cfg) {
        if !ipc_win::remove_gate_launch_agent(cfg) {
            warnings.push("未能完全还原登录启动项".into());
        } else {
            restored.push("已移除登录自启项".into());
        }
        sync_daily_patrol_task(cfg, false);
        if let Err(e) = super::wfp_client::disable_installed_service() {
            warnings.push(e);
        }
        if let Err(e) = registry::remove_path_segment(cfg, &bin.to_string_lossy()) {
            warnings.push(format!("还原 PATH 失败：{e}"));
        } else {
            restored.push("已从 PATH 移除本地包装目录".into());
        }
        if let Err(e) = aegis_win::set_oauth(cfg, false) {
            warnings.push(e);
        }
        if let Err(e) = guard_win::move_shortcuts(cfg, true) {
            warnings.push(format!("还原快捷方式失败：{e}"));
        }
        if let Err(e) = guard_win::restore_desktop_locale(cfg) {
            warnings.push(e);
        }
    }
    for (name, content) in WRAPPERS {
        let p = bin.join(name);
        if fs::read(&p).is_ok_and(|b| b == content.as_bytes()) {
            let _ = fs::remove_file(p);
        }
    }
    for name in ["claude.exe", "claude.cmd", "claude.ps1", "claude"] {
        let src = original_path(cfg, name);
        let receipt = cfg.config_dir.join("backup/wrappers").join(name);
        if receipt.exists() && fs::symlink_metadata(&src).is_ok() {
            let dst = bin.join(name);
            if fs::symlink_metadata(&dst).is_ok() {
                warnings.push(format!("{name} 已被修改，已保留原始备份"));
            } else if fs::rename(&src, &dst).is_ok() {
                let _ = fs::remove_file(&receipt);
            }
        }
    }
    for p in profiles::load_profiles(cfg).profiles {
        let dst = p
            .cli_config_dir
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.home_dir.join(".claude"))
            .join("settings.json");
        let bak = cfg
            .config_dir
            .join("backup")
            .join(format!("settings-{}.json", p.id));
        if bak.exists() {
            let current = read_optional(&dst).ok().flatten();
            let old: Option<Vec<u8>> = fs::read(&bak).ok().and_then(|b| serde_json::from_slice(&b).ok()).flatten();
            let receipt = bak.with_extension("applied");
            let matches_applied = current == old || (receipt.exists() && current == read_optional(&receipt).ok().flatten());
            if matches_applied {
                if let Some(b) = old {
                    let _ = store(&dst, &b);
                } else if dst.exists() {
                    let _ = fs::remove_file(&dst);
                }
            } else if let Err(e) = strip_shield_settings_keys(&dst) {
                warnings.push(format!("清理命令行配置失败：{e}"));
            }
            let _ = fs::remove_file(&bak);
        } else if dst.exists() {
            if let Err(e) = strip_shield_settings_keys(&dst) {
                warnings.push(format!("清理命令行配置失败：{e}"));
            }
        }
    }
    if remove_app {
        let root = aegis_win::profiles_root(&cfg.home_dir);
        if root.exists() {
            if let Some(parent) = root.parent().map(Path::to_owned) {
                if let Err(e) = crate::space_purify::SafePurifyTarget::resolve(&[parent], root)
                    .and_then(|t| t.remove_safely())
                {
                    warnings.push(e);
                }
            }
        }
    }
    if cfg.config_dir.exists() {
        if let Err(e) = fs::remove_dir_all(&cfg.config_dir) {
            warnings.push(format!("清理配置目录失败：{e}"));
        }
    }
    if restored.is_empty() {
        restored.push("已还原本机配置".into());
    }
    (restored, warnings)
}
pub fn run_uninstall(cfg: &ShieldConfig, remove_app: bool) -> UninstallReport {
    let (restored, warnings) = restore(cfg, remove_app);
    UninstallReport {
        ok: warnings.is_empty(),
        restored,
        warnings,
    }
}
