#[cfg(unix)] use crate::aegis_install::{find_embedded_aegis, sync_aegis_bundle};
#[cfg(unix)] use crate::config::ShieldConfig;
#[cfg(unix)] use crate::desktop_locale::{ensure_desktop_locale_pin, DesktopLocaleBackup, DESKTOP_LOCALE_PINNED_ACTION};
#[cfg(unix)]
use crate::detect::{find_real_claude_cli, is_shield_managed_wrapper};
#[cfg(unix)]
use crate::gate_ipc::{install_gate_launch_agent, remove_gate_launch_agent};
#[cfg(unix)]
use crate::guard::{current_uid, hide_original_claude_app};
#[cfg(unix)]
use crate::profiles::sync_primary_on_setup;
#[cfg(unix)]
pub(crate) use crate::setup_scripts::OAUTH_INTERCEPTOR_SCRIPT;
#[cfg(unix)] use crate::setup_scripts::{render_cli_wrapper, render_guard_sh, render_patrol_plist, render_radar_plist};
#[cfg(unix)]
use crate::uninstall::remove_launch_agent;
use serde::{Deserialize, Serialize};
use std::fs;
use std::net::IpAddr;
#[cfg(unix)] use std::os::unix::fs::PermissionsExt;
use std::path::Path;
#[cfg(unix)] use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub struct SetupOptions {
    pub expected_ip: String,
    pub proxy_port: u16,
    pub target_tz: String,
    pub hide_original: bool,
    pub enable_autostart: bool,
    pub enable_daily_patrol: bool,
    pub enable_proxy_gate: bool,
    pub gate_keep_alive: bool,
    pub gate_block_telemetry: bool,
    pub oauth_browser_mode: String,
    pub app_bundle_path: String,
    /// Deploy `/Applications/Aegis.app` from the copy embedded in `app_bundle_path`.
    pub install_aegis: bool,
    /// Optional friendly label for the primary identity space.
    pub profile_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupReport {
    pub ok: bool,
    pub actions: Vec<String>,
    pub warnings: Vec<String>,
    pub expected_ip: String,
    pub proxy_port: u16,
    pub target_tz: String,
}

#[cfg(unix)]
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub(crate) struct BackupMeta {
    pub had_settings_file: bool,
    pub had_sandbox_enabled: bool,
    pub had_auto_allow_bash: bool,
    /// True once `~/.claude/settings.json` has been snapshotted (decoupled from `desktop_locale` creating `meta.json` early).
    #[serde(default)]
    pub settings_backed_up: bool,
    /// Original symlink target of `~/.local/bin/claude` (e.g. Anthropic's native installer) restored on uninstall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orig_claude_symlink: Option<String>,
    /// Claude Desktop's own `AppleLanguages` / `AppleLocale` before the first pin (see `desktop_locale`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_locale: Option<DesktopLocaleBackup>,
}

pub fn validate_ip_input(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let parsed: IpAddr = trimmed
        .parse()
        .map_err(|_| format!("白名单出口 IP 格式无效: {}", trimmed))?;
    let bogus = match parsed {
        IpAddr::V4(v4) => is_non_exit_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                is_non_exit_v4(v4)
            } else {
                v6.is_unspecified()
                    || v6.is_loopback()
                    || v6.is_multicast()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        }
    };
    if bogus {
        return Err(format!("白名单出口 IP 不能为本机回环、私有内网或 Fake-IP 地址: {}", trimmed));
    }
    Ok(parsed.to_string())
}

fn is_non_exit_v4(v4: std::net::Ipv4Addr) -> bool {
    let [a, b, c, _] = v4.octets();
    v4.is_private()
        || v4.is_unspecified()
        || v4.is_loopback()
        || v4.is_link_local()
        || v4.is_broadcast()
        || v4.is_multicast()
        || a == 0
        || (a == 100 && (64..=127).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (18..=19).contains(&b))
        || a >= 240
}

pub fn validate_tz_input(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || trimmed.starts_with('/')
        || trimmed.contains("..")
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '/' | '+' | '-' | '.'))
    {
        return Err(format!("目标时区格式无效: {}", trimmed));
    }
    Ok(trimmed.to_string())
}

#[cfg(unix)] pub(crate) fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

#[cfg(unix)]
pub(crate) fn write_executable(path: &Path, content: &str) -> Result<(), String> {
    crate::fs_atomic::write_atomic(path, content.as_bytes(), 0o755)
        .map_err(|e| format!("无法写入 {}: {}", path.display(), e))
}

#[doc(hidden)]
pub fn ensure_shell_path_block_for_test(rc_path: &Path) -> bool {
    ensure_shell_path_block(rc_path).is_some()
}

pub(crate) fn ensure_shell_path_block(rc_path: &Path) -> Option<String> {
    const START_MARK: &str = "# >>> Claude Shield >>>";
    const END_MARK: &str = "# <<< Claude Shield <<<";
    let is_fish = rc_path.extension().and_then(|e| e.to_str()) == Some("fish");
    let path_line = if is_fish { "fish_add_path -p \"$HOME/.local/bin\"" } else { "export PATH=\"$HOME/.local/bin:$PATH\"" };
    let block = format!("{START_MARK}\n{path_line}\n{END_MARK}");

    let existing = match fs::read(rc_path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(_) => return None, // Never overwrite an unreadable rc file.
    };
    let lossy = String::from_utf8_lossy(&existing);
    if lossy.contains(START_MARK) && lossy.contains(END_MARK) {
        return None;
    }

    let mut updated = existing;
    if !updated.is_empty() && !updated.ends_with(b"\n") {
        updated.push(b'\n');
    }
    updated.push(b'\n');
    updated.extend_from_slice(block.as_bytes());
    updated.push(b'\n');

    if let Some(parent) = rc_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let target = fs::canonicalize(rc_path).unwrap_or_else(|_| rc_path.to_path_buf());
    let mode = {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::metadata(&target).map(|m| m.permissions().mode() & 0o777).unwrap_or(0o644)
        }
        #[cfg(not(unix))]
        { 0o644 }
    };
    if crate::fs_atomic::write_atomic(&target, &updated, mode).is_ok() {
        let label = if is_fish {
            "~/.config/fish/config.fish".to_string()
        } else {
            rc_path.file_name().unwrap_or_default().to_string_lossy().to_string()
        };
        Some(format!("已将 ~/.local/bin 注入 {}", label))
    } else {
        None
    }
}

#[cfg(unix)] fn install_launch_agent(cfg: &ShieldConfig, plist_path: &Path, content: &str) -> bool {
    if crate::fs_atomic::write_atomic(plist_path, content.as_bytes(), 0o644).is_err() {
        return false;
    }
    if !crate::aegis_install::is_real_home(cfg) {
        return true;
    }
    let gui = format!("gui/{}", current_uid());
    let _ = Command::new("/bin/launchctl").arg("bootout").arg(&gui).arg(plist_path).stdout(Stdio::null()).stderr(Stdio::null()).status();
    Command::new("/bin/launchctl").arg("bootstrap").arg(&gui).arg(plist_path).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

#[cfg(windows)] pub use crate::platform::windows::setup_win::run_setup;
#[cfg(unix)] pub fn run_setup(cfg: &ShieldConfig, opts: &SetupOptions) -> SetupReport {
    let mut actions = Vec::new();
    let mut warnings = Vec::new();

    if opts.proxy_port == 0 && (!cfg!(target_os = "macos") || !opts.enable_proxy_gate) {
        return SetupReport {
            ok: false, actions, warnings: vec!["系统 VPN 需要启用 macOS 保护闸门".into()],
            expected_ip: opts.expected_ip.clone(), proxy_port: 0, target_tz: opts.target_tz.clone(),
        };
    }
    let clean_ip = match validate_ip_input(&opts.expected_ip) {
        Ok(ip) => ip,
        Err(err) => {
            warnings.push(err);
            return SetupReport { ok: false, actions, warnings, expected_ip: opts.expected_ip.trim().to_string(), proxy_port: opts.proxy_port, target_tz: opts.target_tz.trim().to_string() };
        }
    };
    let clean_tz = match validate_tz_input(&opts.target_tz) {
        Ok(tz) => tz,
        Err(err) => {
            warnings.push(err);
            return SetupReport { ok: false, actions, warnings, expected_ip: clean_ip, proxy_port: opts.proxy_port, target_tz: opts.target_tz.trim().to_string() };
        }
    };

    let home = &cfg.home_dir;
    let config_dir = &cfg.config_dir;
    let backup_dir = config_dir.join("backup");
    let local_bin = home.join(".local/bin");
    let guard_bin = home.join(".local/lib/claude-guard-bin");
    let vault_dir = home.join(".local/apps");
    let claude_dir = home.join(".claude");
    let agents_dir = home.join("Library/LaunchAgents");

    for d in [config_dir, &backup_dir, &claude_dir] {
        let _ = crate::fs_atomic::ensure_dir_private(d);
    }
    for d in [&local_bin, &guard_bin, &vault_dir, &agents_dir] {
        let _ = fs::create_dir_all(d);
    }

    let gate_port: u16 = crate::gate_lifecycle::choose_gate_port_for_setup(cfg, opts.proxy_port);
    let effective_client_port = if opts.enable_proxy_gate { gate_port } else { opts.proxy_port };
    let clean_oauth_mode = if opts.oauth_browser_mode == "clipboard" { "clipboard" } else { "aegis" };

    let _ = crate::shield_events::ensure_guard_since(cfg);
    for (file, body) in [
        ("expected_ip", format!("{}\n", clean_ip)),
        ("proxy_port", format!("{}\n", opts.proxy_port)),
        ("gate_port", format!("{}\n", gate_port)),
        ("gate_enabled", (if opts.enable_proxy_gate { "1\n" } else { "0\n" }).to_string()),
        ("gate_keep_alive", (if opts.gate_keep_alive { "1\n" } else { "0\n" }).to_string()),
        ("gate_block_telemetry", (if opts.gate_block_telemetry { "1\n" } else { "0\n" }).to_string()),
        ("oauth_browser_mode", format!("{}\n", clean_oauth_mode)),
        ("target_tz", format!("{}\n", clean_tz)),
        ("hide_original", (if opts.hide_original { "1\n" } else { "0\n" }).to_string()),
        ("setup_complete", "1\n".to_string()),
    ] {
        if let Err(e) = crate::fs_atomic::write_atomic(&config_dir.join(file), body.as_bytes(), 0o600) {
            warnings.push(format!("写入配置 {} 失败: {}", file, e));
            return SetupReport { ok: false, actions, warnings, expected_ip: clean_ip, proxy_port: opts.proxy_port, target_tz: clean_tz };
        }
    }
    if !sync_primary_on_setup(cfg, &clean_ip, opts.proxy_port, &clean_tz, opts.profile_name.as_deref()) {
        warnings.push("无法更新身份空间，请检查空间配置文件".into());
        return SetupReport { ok: false, actions, warnings, expected_ip: clean_ip, proxy_port: opts.proxy_port, target_tz: clean_tz };
    }
    actions.push(format!(
        "已锁定白名单出口 IP {} · 上游代理 :{} · 0ms 闸门 {} · 时区 {}",
        clean_ip, opts.proxy_port,
        if opts.enable_proxy_gate { format!(":{}", gate_port) } else { "未启用".to_string() },
        clean_tz
    ));

    let core_dst = local_bin.join("claude-shield-core");
    if let Ok(cur_exe) = std::env::current_exe() {
        let same_file = fs::canonicalize(&cur_exe).ok() == fs::canonicalize(&core_dst).ok();
        if !same_file {
            use std::os::unix::fs::OpenOptionsExt;
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
            let core_tmp = local_bin.join(format!(".claude-shield-core.{}.{}.tmp", std::process::id(), nanos));
            let copied = fs::File::open(&cur_exe).and_then(|mut src| {
                let mut dst = fs::OpenOptions::new().write(true).create_new(true).mode(0o755).open(&core_tmp)?;
                std::io::copy(&mut src, &mut dst)?;
                dst.set_permissions(fs::Permissions::from_mode(0o755))?;
                dst.sync_all()?;
                drop(dst);
                fs::rename(&core_tmp, &core_dst)
            });
            if copied.is_ok() {
                actions.push("已同步原生 Rust 核心引擎至 ~/.local/bin/claude-shield-core".to_string());
            } else {
                let _ = fs::remove_file(&core_tmp);
                warnings.push("未能复制核心引擎至 ~/.local/bin/claude-shield-core".to_string());
            }
        }
    }

    let shield_cli = "#!/usr/bin/env bash\n# Claude Shield Managed Wrapper\nset -euo pipefail\nexec \"$HOME/.local/bin/claude-shield-core\" \"$@\"\n";
    if let Err(e) = write_executable(&local_bin.join("claude-shield"), shield_cli) { warnings.push(e); }

    let oauth_script = OAUTH_INTERCEPTOR_SCRIPT;
    if write_executable(&guard_bin.join("open"), oauth_script).is_ok() {
        actions.push(if clean_oauth_mode == "aegis" {
            "已部署 Claude 登录接管（授权页自动在 Aegis 中打开，不复制链接）".to_string()
        } else {
            "已部署 Claude 登录拦截（未启用接管时不复制授权链接）".to_string()
        });
    }

    let guard_sh = render_guard_sh(&clean_ip, opts.proxy_port, gate_port, &clean_tz);
    let _ = write_executable(&local_bin.join("claude-guard.sh"), &guard_sh);

    let backup_meta_path = backup_dir.join("meta.json");
    let (mut backup_meta, meta_corrupt) = match fs::read(&backup_meta_path) {
        Ok(bytes) => match serde_json::from_slice::<BackupMeta>(&bytes) {
            Ok(m) => (m, false),
            Err(_) => (BackupMeta::default(), true),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (BackupMeta::default(), false),
        Err(_) => (BackupMeta::default(), true),
    };
    let mut meta_dirty = false;

    let claude_bin_path = local_bin.join("claude");
    let mut preserved_symlink_target: Option<String> = None;
    if let Ok(lmeta) = fs::symlink_metadata(&claude_bin_path) {
        if !is_shield_managed_wrapper(&claude_bin_path) {
            if lmeta.file_type().is_symlink() {
                if let Ok(raw_target) = fs::read_link(&claude_bin_path) {
                    let raw_str = raw_target.to_string_lossy().to_string();
                    let resolved = if raw_target.is_absolute() { raw_target } else { local_bin.join(&raw_target) };
                    if !meta_corrupt && backup_meta.orig_claude_symlink.is_none() {
                        backup_meta.orig_claude_symlink = Some(raw_str);
                        meta_dirty = true;
                    }
                    preserved_symlink_target = Some(resolved.to_string_lossy().to_string());
                }
            } else if lmeta.is_file() {
                let bak = local_bin.join("shield-original-claude");
                if fs::symlink_metadata(&bak).is_ok() || fs::rename(&claude_bin_path, &bak).is_err() {
                    warnings.push("无法安全备份原有 CLI，已保留原文件。请检查 ~/.local/bin。".into());
                    return SetupReport { ok: false, actions, warnings, expected_ip: clean_ip, proxy_port: opts.proxy_port, target_tz: clean_tz };
                }
                preserved_symlink_target = Some(bak.to_string_lossy().to_string());
            }
        }
    }

    let real_claude = preserved_symlink_target
        .or_else(|| find_real_claude_cli(home))
        .unwrap_or_else(|| "/usr/local/bin/claude".to_string());
    let cli_wrapper = render_cli_wrapper(&real_claude);
    if write_executable(&claude_bin_path, &cli_wrapper).is_ok() {
        actions.push("已部署 Claude Code CLI 代理门禁与 IPv4-Only/时区/语言硬绑定".to_string());
    }

    let desktop_safe = "#!/usr/bin/env bash\n# Claude Shield Managed Wrapper\nset -euo pipefail\nexec \"$HOME/.local/bin/claude-shield-core\" launch-desktop \"$@\"\n";
    let _ = write_executable(&local_bin.join("claude-desktop-safe"), desktop_safe);

    for always_rc in [".zshrc", ".zshenv"] {
        if let Some(msg) = ensure_shell_path_block(&home.join(always_rc)) { actions.push(msg); }
    }
    for optional_rc in [".zprofile", ".bash_profile", ".bashrc"] {
        let p = home.join(optional_rc);
        if p.exists() {
            if let Some(msg) = ensure_shell_path_block(&p) { actions.push(msg); }
        }
    }
    let fish_dir = home.join(".config/fish");
    let fish_rc = fish_dir.join("config.fish");
    if fish_dir.is_dir() || fish_rc.exists() {
        if let Some(msg) = ensure_shell_path_block(&fish_rc) { actions.push(msg); }
    }

    let updated_cfg = ShieldConfig::from_home(cfg.home_dir.clone());
    let active_prof = crate::profiles::active_profile(&updated_cfg);

    if let Some(ref cli_dir) = active_prof.cli_config_dir {
        let dir_path = Path::new(cli_dir);
        let _ = crate::fs_atomic::ensure_dir_private(dir_path);
        match crate::profiles::ensure_profile_cli_settings(dir_path, &updated_cfg, &active_prof) {
            Ok(()) => actions.push(format!("已加固身份「{}」终端配置", active_prof.name)),
            Err(e) => warnings.push(format!("无法加固终端配置：{e}")),
        }
    } else if meta_corrupt {
        warnings.push("备份元数据损坏，已保留原备份与终端配置".into());
    } else {
        let settings_path = claude_dir.join("settings.json");
        let result = (|| -> std::io::Result<()> {
            let settings_val = crate::profiles::read_cli_settings(&settings_path)?;
            let bytes = crate::profiles::profile_settings_bytes(settings_val.clone(), &updated_cfg, &active_prof)?;
            let orig_backup_path = backup_dir.join("settings.json.orig");
            if !backup_meta.settings_backed_up {
                if settings_path.try_exists()? {
                    let orig_raw = fs::read(&settings_path)?;
                    if orig_backup_path.try_exists()? {
                        if fs::read(&orig_backup_path)? != orig_raw {
                            return Err(std::io::Error::other("发现未经确认的旧备份，已保留当前配置"));
                        }
                    } else {
                        crate::fs_atomic::write_atomic(&orig_backup_path, &orig_raw, 0o600)?;
                    }
                    backup_meta.had_settings_file = true;
                }
                backup_meta.had_sandbox_enabled = settings_val.pointer("/sandbox/enabled").is_some();
                backup_meta.had_auto_allow_bash = settings_val.pointer("/sandbox/autoAllowBashIfSandboxed").is_some();
                backup_meta.settings_backed_up = true;
                crate::fs_atomic::write_atomic(&backup_meta_path, &serde_json::to_vec_pretty(&backup_meta)?, 0o600)?;
                meta_dirty = false;
            }
            crate::fs_atomic::write_atomic(&settings_path, &bytes, 0o600)
        })();
        match result {
            Ok(()) => actions.push(format!("已加固 ~/.claude/settings.json（端口 :{}）", effective_client_port)),
            Err(e) => warnings.push(format!("无法备份或加固终端配置：{e}")),
        }
    }
    if meta_dirty && !meta_corrupt {
        if let Ok(meta_json) = serde_json::to_string_pretty(&backup_meta) {
            let _ = crate::fs_atomic::write_atomic(&backup_meta_path, meta_json.as_bytes(), 0o600);
        }
    }
    // After the settings backup above: the pin records Claude Desktop's own values in the same meta.json.
    match ensure_desktop_locale_pin(&updated_cfg) {
        Ok(true) => actions.push(DESKTOP_LOCALE_PINNED_ACTION.to_string()),
        Ok(false) => {}
        Err(e) => warnings.push(e),
    }
    if opts.enable_proxy_gate {
        if opts.gate_keep_alive {
            if install_gate_launch_agent(&updated_cfg, true) {
                actions.push(format!(
                    "已部署 0ms 本地安全闸门常驻守护 (127.0.0.1:{} -> :{} · 退出 UI 不断线)",
                    gate_port, opts.proxy_port
                ));
            }
        } else {
            remove_gate_launch_agent(&updated_cfg);
            actions.push(format!(
                "已启用 0ms 本地安全闸门 (127.0.0.1:{} · 随菜单栏退出即断流)",
                gate_port
            ));
        }
    } else {
        remove_gate_launch_agent(&updated_cfg);
    }
    if opts.install_aegis {
        match find_embedded_aegis(Some(Path::new(&opts.app_bundle_path))) {
            Some(src) => match sync_aegis_bundle(&updated_cfg, &src) {
                Ok(Some(dst)) => actions.push(format!("已安装 Aegis 纯净浏览器（{}）", dst.display())),
                Ok(None) => actions.push("Aegis 纯净浏览器已就绪".to_string()),
                Err(e) => warnings.push(e),
            },
            None => warnings.push("未在 Claude Shield.app 中找到内置的 Aegis 浏览器".to_string()),
        }
    }
    if opts.hide_original {
        let hide_actions = hide_original_claude_app(&updated_cfg);
        if hide_actions.is_empty() {
            if home.join(".local/apps/Claude.app").exists() {
                actions.push("原版 Claude.app 已处于隐藏隔离仓状态".to_string());
            }
        } else {
            actions.extend(hide_actions);
        }
    }

    let radar_plist = agents_dir.join("com.local.claude.shield.radar.plist");
    if opts.enable_autostart {
        let plist_xml = render_radar_plist(&opts.app_bundle_path);
        if install_launch_agent(&updated_cfg, &radar_plist, &plist_xml) {
            actions.push("已开启开机自启状态栏雷达 (LaunchAgent)".to_string());
        } else {
            warnings.push("未能注册开机自启状态栏雷达 LaunchAgent".to_string());
        }
    } else {
        remove_launch_agent(&updated_cfg, &radar_plist);
    }

    let patrol_plist = agents_dir.join("com.local.claude.shield.patrol.plist");
    if opts.enable_daily_patrol {
        let log_path = config_dir.join("patrol.log").display().to_string();
        let core_path = core_dst.display().to_string();
        let patrol_xml = render_patrol_plist(&core_path, &log_path);
        if install_launch_agent(&updated_cfg, &patrol_plist, &patrol_xml) {
            actions.push("已开启每日 09:30 自动 IP 纯净度巡检".to_string());
        } else {
            warnings.push("未能注册每日定时巡检 LaunchAgent".to_string());
        }
    } else {
        remove_launch_agent(&updated_cfg, &patrol_plist);
    }

    SetupReport {
        ok: true,
        actions,
        warnings,
        expected_ip: clean_ip,
        proxy_port: opts.proxy_port,
        target_tz: clean_tz,
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use crate::uninstall::{remove_shell_path_block, run_uninstall};
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_home(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "claude-shield-setup-{}-{}-{}",
            tag,
            std::process::id(),
            nanos
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp home");
        dir
    }

    fn test_options() -> SetupOptions {
        SetupOptions {
            expected_ip: "45.77.12.34".to_string(),
            proxy_port: 7897,
            target_tz: "America/Los_Angeles".to_string(),
            hide_original: false,
            enable_autostart: false,
            enable_daily_patrol: false,
            enable_proxy_gate: false,
            gate_keep_alive: false,
            gate_block_telemetry: true,
            oauth_browser_mode: "aegis".to_string(),
            app_bundle_path: "/Applications/Claude Shield.app".to_string(),
            install_aegis: false,
            profile_name: None,
        }
    }

    #[test]
    fn incompatible_settings_and_failed_backup_preserve_original() {
        let home = temp_home("failed-backup");
        let cfg = ShieldConfig::from_home(home.clone());
        let settings = home.join(".claude/settings.json");
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::create_dir_all(&cfg.config_dir).unwrap();
        fs::write(cfg.config_dir.join("backup"), "occupied").unwrap();
        for original in [r#"{"env":false}"#, r#"{"theme":"dark"}"#] {
            fs::write(&settings, original).unwrap();
            let report = run_setup(&cfg, &test_options());
            assert!(report.warnings.iter().any(|w| w.contains("终端配置")));
            assert_eq!(fs::read_to_string(&settings).unwrap(), original);
        }
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn unreadable_original_keeps_uninstall_recovery_directory() {
        let home = temp_home("uninstall-backup");
        let cfg = ShieldConfig::from_home(home.clone());
        let backup = cfg.config_dir.join("backup");
        fs::create_dir_all(&backup).unwrap();
        let meta = BackupMeta { had_settings_file: true, settings_backed_up: true, ..Default::default() };
        fs::write(backup.join("meta.json"), serde_json::to_vec(&meta).unwrap()).unwrap();
        fs::write(backup.join("settings.json.orig"), "{").unwrap();
        let report = run_uninstall(&cfg, false);
        assert!(!report.ok && backup.join("settings.json.orig").exists());
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn validates_ip_tz_and_xml_escape() {
        assert_eq!(validate_ip_input(" 45.77.12.34 ").as_deref(), Ok("45.77.12.34"));
        assert!(validate_ip_input("45.77.12.34\"; rm -rf /").is_err());
        assert_eq!(validate_tz_input(" America/Los_Angeles ").as_deref(), Ok("America/Los_Angeles"));
        assert!(validate_tz_input("../etc/passwd").is_err());
        assert!(validate_tz_input("Asia/Shanghai$(id)").is_err());
        assert_eq!(xml_escape("/Applications/A & B's.app"), "/Applications/A &amp; B&apos;s.app");
    }

    #[test]
    fn setup_rejects_invalid_ip_without_touching_disk() {
        let home = temp_home("invalid");
        let cfg = ShieldConfig::from_home(home.clone());
        let opts = SetupOptions {
            expected_ip: "not-an-ip".to_string(),
            proxy_port: 7897,
            target_tz: "America/Los_Angeles".to_string(),
            hide_original: false,
            enable_autostart: false,
            enable_daily_patrol: false,
            enable_proxy_gate: false,
            gate_keep_alive: false,
            gate_block_telemetry: true,
            oauth_browser_mode: "aegis".to_string(),
            app_bundle_path: "/Applications/Claude Shield.app".to_string(),
            install_aegis: false,
            profile_name: None,
        };
        let report = run_setup(&cfg, &opts);
        assert!(!report.ok);
        assert!(!cfg.config_dir.join("expected_ip").exists());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn setup_and_uninstall_roundtrip_preserves_user_settings() {
        let home = temp_home("roundtrip");
        let claude_dir = home.join(".claude");
        fs::create_dir_all(&claude_dir).expect("mkdir .claude");
        fs::write(
            claude_dir.join("settings.json"),
            "{\n  \"theme\": \"dark\",\n  \"env\": { \"CUSTOM_VAR\": \"keep\" }\n}\n",
        )
        .expect("write settings");
        fs::write(home.join(".zshrc"), "export FOO=bar\n").expect("write zshrc");
        fs::write(home.join(".bashrc"), "export BASH_KEEP=1\n").expect("write bashrc");
        fs::create_dir_all(home.join(".config/fish")).expect("mkdir fish");
        fs::write(home.join(".config/fish/config.fish"), "set -g FISH_KEEP 1\n").expect("write fish");

        let cfg = ShieldConfig::from_home(home.clone());
        let opts = test_options();
        let report = run_setup(&cfg, &opts);
        assert!(report.ok);
        assert_eq!(
            fs::read_to_string(cfg.config_dir.join("hide_original")).expect("read hide"),
            "0\n"
        );
        assert!(home.join(".local/bin/claude").exists());
        assert!(home.join(".local/lib/claude-guard-bin/open").exists());
        assert!(fs::read_to_string(home.join(".zshrc")).expect("zshrc").contains("# >>> Claude Shield >>>"));
        assert!(fs::read_to_string(home.join(".zshenv")).expect("zshenv").contains("# >>> Claude Shield >>>"));
        assert!(fs::read_to_string(home.join(".bashrc")).expect("bashrc").contains("# >>> Claude Shield >>>"));
        assert!(fs::read_to_string(home.join(".config/fish/config.fish")).expect("fish").contains("fish_add_path -p \"$HOME/.local/bin\""));

        let u_report = run_uninstall(&cfg, false);
        assert!(u_report.ok);
        assert!(!cfg.config_dir.exists());
        assert!(!home.join(".local/bin/claude").exists());
        let zshrc = fs::read_to_string(home.join(".zshrc")).expect("read zshrc");
        assert!(!zshrc.contains("Claude Shield") && zshrc.contains("export FOO=bar"));
        assert!(!fs::read_to_string(home.join(".zshenv")).expect("zshenv").contains("Claude Shield"));
        let bashrc = fs::read_to_string(home.join(".bashrc")).expect("bashrc");
        assert!(!bashrc.contains("Claude Shield") && bashrc.contains("export BASH_KEEP=1"));
        let fishrc = fs::read_to_string(home.join(".config/fish/config.fish")).expect("fish");
        assert!(!fishrc.contains("Claude Shield") && fishrc.contains("set -g FISH_KEEP 1"));

        let settings: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(claude_dir.join("settings.json")).expect("read settings"),
        )
        .expect("parse settings");
        assert_eq!(settings.get("theme").and_then(|v| v.as_str()), Some("dark"));
        assert_eq!(
            settings.pointer("/env/CUSTOM_VAR").and_then(|v| v.as_str()),
            Some("keep")
        );
        assert!(settings.pointer("/env/TZ").is_none());
        assert!(settings.get("sandbox").is_none());

        assert!(!remove_shell_path_block(&home.join(".zshrc")));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn setup_on_secondary_space_never_pollutes_primary_claude_settings() {
        let home = temp_home("secondary-setup");
        let primary_claude = home.join(".claude");
        fs::create_dir_all(&primary_claude).expect("mkdir .claude");
        fs::write(
            primary_claude.join("settings.json"),
            "{\n  \"env\": { \"TZ\": \"America/Los_Angeles\" }\n}\n",
        )
        .expect("write primary settings");

        let cfg = ShieldConfig::from_home(home.clone());
        crate::profiles::sync_primary_on_setup(&cfg, "45.77.12.34", 7897, "America/Los_Angeles", Some("主力"));
        let created = crate::profiles::upsert_profile(
            &cfg,
            crate::profiles::ProfileUpsertInput {
                id: None, name: "东京工作".into(), color: "violet".into(),
                expected_ip: "203.0.113.88".into(), proxy_port: 7897, target_tz: "Asia/Tokyo".into(),
                mihomo_group: None, mihomo_node: None,
            },
        );
        assert!(created.ok);
        let second_id = created.store.profiles[1].id.clone();
        assert!(crate::profiles::switch_active_profile(&cfg, &second_id).ok);

        let reloaded = ShieldConfig::from_home(home.clone());
        let opts = SetupOptions {
            expected_ip: "203.0.113.88".into(), proxy_port: 7897, target_tz: "Asia/Tokyo".into(),
            hide_original: false, enable_autostart: false, enable_daily_patrol: false,
            enable_proxy_gate: false, gate_keep_alive: false, gate_block_telemetry: true,
            oauth_browser_mode: "aegis".into(), app_bundle_path: "/Applications/Claude Shield.app".into(),
            install_aegis: false, profile_name: None,
        };
        assert!(run_setup(&reloaded, &opts).ok);

        let primary_after: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(primary_claude.join("settings.json")).expect("read primary"),
        )
        .expect("parse primary");
        assert_eq!(
            primary_after.pointer("/env/TZ").and_then(|v| v.as_str()),
            Some("America/Los_Angeles"),
            "primary ~/.claude/settings.json must stay isolated from secondary space TZ"
        );
        let second_settings = home
            .join(".config/claude-guard/profiles")
            .join(&second_id)
            .join("claude-home/settings.json");
        let second_after: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(&second_settings).expect("read secondary"),
        )
        .expect("parse secondary");
        assert_eq!(second_after.pointer("/env/TZ").and_then(|v| v.as_str()), Some("Asia/Tokyo"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn repeated_setup_preserves_the_only_original_cli() {
        let home = crate::TestTempPath(temp_home("repeat-cli"));
        let cfg = ShieldConfig::from_home(home.0.clone());
        let bin = home.join(".local/bin");
        fs::create_dir_all(&bin).unwrap();
        let cli = bin.join("claude");
        fs::write(&cli, b"ORIGINAL_CLI").unwrap();
        fs::set_permissions(&cli, fs::Permissions::from_mode(0o755)).unwrap();
        for _ in 0..2 {
            assert!(run_setup(&cfg, &test_options()).ok);
            assert!(fs::read_to_string(&cli).unwrap().contains("shield-original-claude"));
            assert_eq!(fs::read(bin.join("shield-original-claude")).unwrap(), b"ORIGINAL_CLI");
        }
        assert!(run_uninstall(&cfg, false).ok);
        assert_eq!(fs::read(&cli).unwrap(), b"ORIGINAL_CLI");
    }

    #[test]
    fn setup_replaces_native_claude_symlink_without_clobbering_target_and_uninstall_restores_it() {
        let home = temp_home("symlink-native");
        let native_dir = home.join(".local/share/claude/versions");
        let local_bin = home.join(".local/bin");
        fs::create_dir_all(&native_dir).expect("mkdir versions");
        fs::create_dir_all(&local_bin).expect("mkdir local bin");
        let native_bin = native_dir.join("2.1.99");
        fs::write(&native_bin, b"FAKE_NATIVE_CLAUDE_BINARY").expect("write native bin");
        fs::set_permissions(&native_bin, fs::Permissions::from_mode(0o755)).expect("chmod");
        let claude_link = local_bin.join("claude");
        std::os::unix::fs::symlink(&native_bin, &claude_link).expect("symlink");

        let cfg = ShieldConfig::from_home(home.clone());
        let opts = SetupOptions {
            expected_ip: "45.77.12.34".into(), proxy_port: 7897, target_tz: "America/Los_Angeles".into(),
            hide_original: false, enable_autostart: false, enable_daily_patrol: false,
            enable_proxy_gate: false, gate_keep_alive: false, gate_block_telemetry: true,
            oauth_browser_mode: "aegis".into(), app_bundle_path: "/Applications/Claude Shield.app".into(),
            install_aegis: false, profile_name: None,
        };
        assert!(run_setup(&cfg, &opts).ok);
        // Native binary target MUST NOT be overwritten by the bash wrapper!
        assert_eq!(fs::read(&native_bin).expect("read native"), b"FAKE_NATIVE_CLAUDE_BINARY");
        assert!(!fs::symlink_metadata(&claude_link).expect("lstat").file_type().is_symlink());
        assert!(fs::read_to_string(&claude_link).expect("wrapper").contains("2.1.99"));

        assert!(run_uninstall(&cfg, false).ok);
        assert!(fs::symlink_metadata(&claude_link).expect("restored lstat").file_type().is_symlink());
        assert_eq!(fs::read_link(&claude_link).expect("restored target"), native_bin);
        let _ = fs::remove_dir_all(&home);
    }
}
