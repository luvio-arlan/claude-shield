use crate::{config::ShieldConfig, fs_atomic::write_atomic, platform::is_real_home_path};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
pub(crate) fn is_real_home(cfg: &ShieldConfig) -> bool {
    is_real_home_path(&cfg.home_dir)
}
pub fn find_embedded_aegis(dir: Option<&Path>) -> Option<PathBuf> {
    dir.map(|p| p.join("Aegis.exe"))
        .filter(|p| p.is_file())
        .or_else(|| {
            std::env::current_exe()
                .ok()?
                .parent()
                .map(|p| p.join("Aegis.exe"))
                .filter(|p| p.is_file())
        })
}
pub fn find_aegis_app(cfg: &ShieldConfig) -> Option<PathBuf> {
    find_embedded_aegis(None)
        .or_else(|| {
            is_real_home(cfg)
                .then(|| std::env::var_os("ProgramFiles").map(PathBuf::from))
                .flatten()
                .map(|p| p.join("Claude Shield/Aegis.exe"))
                .filter(|p| p.is_file())
        })
        .or_else(|| {
            Some(super::app_data(&cfg.home_dir, true).join("Programs/Claude Shield/Aegis.exe"))
                .filter(|p| p.is_file())
        })
}
pub fn sync_aegis_bundle(cfg: &ShieldConfig, src: &Path) -> Result<Option<PathBuf>, String> {
    if src.is_file() && find_aegis_app(cfg).as_deref() == Some(src) {
        return Ok(None);
    }
    Err("请通过 Windows 安装程序更新 Aegis".into())
}
fn pid_file(cfg: &ShieldConfig) -> PathBuf {
    cfg.config_dir.join("aegis/aegis.pid")
}
pub fn running_aegis_pid(cfg: &ShieldConfig) -> Option<i32> {
    let pid = fs::read_to_string(pid_file(cfg))
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()?;
    super::proc_win::is_aegis(pid).then_some(pid as i32)
}
pub fn is_aegis_running(cfg: &ShieldConfig) -> bool {
    running_aegis_pid(cfg).is_some()
}
pub fn mark_aegis_running(cfg: &ShieldConfig, running: bool) -> bool {
    let pid = if super::proc_win::is_aegis(std::process::id()) {
        Some(std::process::id())
    } else {
        super::proc_win::parent_pid().filter(|p| super::proc_win::is_aegis(*p))
    };
    let Some(pid) = pid else {
        return false;
    };
    let path = pid_file(cfg);
    if running {
        write_atomic(&path, pid.to_string().as_bytes(), 0o600).is_ok()
    } else {
        running_aegis_pid(cfg) == Some(pid as i32) && fs::remove_file(path).is_ok()
    }
}
pub fn stop_running_aegis(cfg: &ShieldConfig) {
    if is_real_home(cfg) {
        if let Some(pid) = running_aegis_pid(cfg) {
            super::proc_win::stop_aegis(pid as u32);
        }
    }
}
pub fn launch(cfg: &ShieldConfig, app: &Path, url: Option<&str>) -> bool {
    if !is_real_home(cfg) {
        return false;
    }
    if let Some(u) = url {
        // When Aegis is already running, hand off via private inbox file (never expose OAuth tokens in argv).
        if is_aegis_running(cfg) && crate::aegis::enqueue_url(cfg, u).is_ok() {
            return true;
        }
    }
    let mut cmd = Command::new(app);
    cmd.args(["--profile", &crate::profiles::active_profile(cfg).id]);
    if let Some(u) = url {
        if crate::aegis::enqueue_url(cfg, u).is_err() {
            cmd.args(["--url", u]);
        }
    }
    cmd.spawn().is_ok()
}
pub fn profiles_root(home: &Path) -> PathBuf {
    super::app_data(home, true).join("ClaudeShield/AegisProfiles")
}

pub fn legacy_oauth_cmd_path(cfg: &ShieldConfig) -> PathBuf {
    cfg.home_dir.join(".local/lib/claude-guard-bin/claude-oauth-open.cmd")
}
fn oauth_marker_path(cfg: &ShieldConfig) -> PathBuf {
    cfg.config_dir.join("oauth_takeover_enabled")
}
pub fn oauth_browser_exe(cfg: &ShieldConfig) -> PathBuf {
    super::ipc_win::resolve_core_binary_for_daemon(cfg)
        .unwrap_or_else(|| cfg.home_dir.join(".local/bin/claude-shield-core.exe"))
}
const OAUTH: &str = r"Software\Classes\ClaudeShieldURL";
fn command_key() -> String {
    format!(r"{OAUTH}\shell\open\command")
}
fn oauth_command(cfg: &ShieldConfig) -> Option<String> {
    super::ipc_win::resolve_core_binary_for_daemon(cfg)
        .map(|p| format!("\"{}\" aegis open-oauth --url \"%1\"", p.display()))
}
pub fn oauth_registered(cfg: &ShieldConfig) -> bool {
    oauth_marker_path(cfg).is_file()
}
/// Migrate v6 `.cmd` OAuth shim (vulnerable to cmd.exe quote/`%VAR%` parsing) to native
/// `claude-shield-core.exe` dispatch without breaking existing user takeover settings.
pub fn migrate_legacy_oauth_cmd(cfg: &ShieldConfig) -> bool {
    let legacy = legacy_oauth_cmd_path(cfg);
    let Ok(text) = fs::read_to_string(&legacy) else {
        return false;
    };
    if !text.contains("Claude Shield Managed Wrapper") {
        return false;
    }
    set_oauth(cfg, true).is_ok()
}
pub fn set_oauth(cfg: &ShieldConfig, on: bool) -> Result<(), String> {
    let legacy = legacy_oauth_cmd_path(cfg);
    if legacy.is_file() {
        let _ = fs::remove_file(&legacy);
    }
    let marker = oauth_marker_path(cfg);
    if on {
        let _core = super::ipc_win::resolve_core_binary_for_daemon(cfg)
            .or_else(|| (!is_real_home(cfg)).then(|| cfg.home_dir.join(".local/bin/claude-shield-core.exe")))
            .ok_or("未找到核心程序")?;
        if is_real_home(cfg) {
            let cmd = oauth_command(cfg).ok_or("未找到 Aegis 登录承接命令")?;
            for (k, n, v) in [
                (OAUTH.to_owned(), "", "URL:Claude Shield".into()),
                (OAUTH.to_owned(), "URL Protocol", String::new()),
                (command_key(), "", cmd),
            ] {
                super::registry::update(cfg, &k, n, super::registry::Value { kind: 1, text: v })
                    .map_err(|e| format!("写入浏览器登录接管注册表失败：{e}"))?;
            }
        }
        write_atomic(&marker, b"1\n", 0o600).map_err(|e| e.to_string())?;
    } else {
        if is_real_home(cfg) {
            for (k, n) in [
                (command_key(), ""),
                (OAUTH.to_owned(), "URL Protocol"),
                (OAUTH.to_owned(), ""),
            ] {
                super::registry::restore(cfg, &k, n)
                    .map_err(|e| format!("还原浏览器登录接管注册表失败：{e}"))?;
            }
        }
        if marker.is_file() {
            let _ = fs::remove_file(&marker);
        }
    }
    Ok(())
}
