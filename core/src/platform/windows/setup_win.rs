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
            store(&dst, &fs::read(exe)?)?;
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
                (if opts.proxy_port == 17897 {
                    17898
                } else {
                    17897
                })
                .to_string(),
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
        let receipt = bak.with_extension("applied");
        if bak.try_exists()? {
            let before: Option<Vec<u8>> = serde_json::from_slice(&fs::read(&bak)?)?;
            if original != before && original != read_optional(&receipt)? {
                return Err(io::Error::other("命令行配置已被修改，已保留当前设置和备份"));
            }
        } else {
            store(&bak, &serde_json::to_vec(&original)?)?;
        }
        store(&receipt, &applied)?;
        store(&settings, &applied)?;
        if aegis_win::is_real_home(cfg) {
            let old = registry::read("Environment", "Path")?.unwrap_or(registry::Value {
                kind: 2,
                text: String::new(),
            });
            let mut parts: Vec<_> = old
                .text
                .split(';')
                .filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case(&bin.to_string_lossy()))
                .collect();
            let text = bin.to_string_lossy();
            parts.insert(0, &text);
            registry::update(
                cfg,
                "Environment",
                "Path",
                registry::Value {
                    kind: old.kind,
                    text: parts.join(";"),
                },
            )?;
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
            if opts.enable_autostart || opts.gate_keep_alive {
                if !ipc_win::install_gate_launch_agent(cfg, true) {
                    return Err(io::Error::other("未能设置网关登录启动"));
                }
            } else {
                registry::restore(cfg, ipc_win::RUN, ipc_win::RUN_GATE)?;
            }
            if opts.enable_proxy_gate {
                crate::gate_ipc::ensure_gate_daemon_started(&fresh).map_err(io::Error::other)?;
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
fn restore(cfg: &ShieldConfig, remove_app: bool) -> io::Result<()> {
    if aegis_win::is_real_home(cfg) {
        if !ipc_win::remove_gate_launch_agent(cfg) {
            return Err(io::Error::other("未能还原登录启动项"));
        }
        super::wfp_client::disable_installed_service().map_err(io::Error::other)?;
        registry::restore(cfg, "Environment", "Path")?;
        aegis_win::set_oauth(cfg, false).map_err(io::Error::other)?;
        guard_win::move_shortcuts(cfg, true)?;
        guard_win::restore_desktop_locale(cfg).map_err(io::Error::other)?;
    }
    let bin = cfg.home_dir.join(".local/bin");
    for (name, content) in WRAPPERS {
        let p = bin.join(name);
        if fs::read(&p).is_ok_and(|b| b == content.as_bytes()) {
            fs::remove_file(p)?;
        }
    }
    for name in ["claude.exe", "claude.cmd", "claude.ps1", "claude"] {
        let src = original_path(cfg, name);
        let receipt = cfg.config_dir.join("backup/wrappers").join(name);
        if receipt.try_exists()? && fs::symlink_metadata(&src).is_ok() {
            let dst = bin.join(name);
            if fs::symlink_metadata(&dst).is_ok() {
                return Err(io::Error::other("命令文件已被修改，无法还原原始文件"));
            }
            fs::rename(src, dst)?;
            fs::remove_file(receipt)?;
        }
    }
    for p in profiles::load_profiles(cfg).profiles {
        let bak = cfg
            .config_dir
            .join("backup")
            .join(format!("settings-{}.json", p.id));
        if bak.try_exists()? {
            let old: Option<Vec<u8>> = serde_json::from_slice(&fs::read(&bak)?)?;
            let dst = p
                .cli_config_dir
                .map(PathBuf::from)
                .unwrap_or_else(|| cfg.home_dir.join(".claude"))
                .join("settings.json");
            let current = read_optional(&dst)?;
            let receipt = bak.with_extension("applied");
            if current != old && (!receipt.try_exists()? || current != read_optional(&receipt)?) {
                return Err(io::Error::other("命令行配置已被修改，已保留当前设置和备份"));
            }
            if let Some(b) = old {
                store(&dst, &b)?;
            } else if dst.try_exists()? {
                fs::remove_file(dst)?;
            }
            fs::remove_file(bak)?;
        }
    }
    if remove_app {
        let root = aegis_win::profiles_root(&cfg.home_dir);
        if root.try_exists()? {
            let parent = root.parent().ok_or(io::ErrorKind::InvalidInput)?.to_owned();
            crate::space_purify::SafePurifyTarget::resolve(&[parent], root)
                .and_then(|t| t.remove_safely())
                .map_err(io::Error::other)?;
        }
    }
    if cfg.config_dir.try_exists()? {
        fs::remove_dir_all(&cfg.config_dir)?;
    }
    Ok(())
}
pub fn run_uninstall(cfg: &ShieldConfig, remove_app: bool) -> UninstallReport {
    match restore(cfg, remove_app) {
        Ok(()) => UninstallReport {
            ok: true,
            restored: vec!["已还原本机配置".into()],
            warnings: vec![],
        },
        Err(e) => UninstallReport {
            ok: false,
            restored: vec![],
            warnings: vec![e.to_string()],
        },
    }
}
