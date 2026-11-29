use crate::aegis_install::{is_real_home, remove_aegis};
use crate::config::ShieldConfig;
use crate::desktop_locale::restore_desktop_locale;
use crate::gate_ipc::remove_gate_launch_agent;
use crate::guard::current_uid;
use crate::pf_guard::{disable_pf_guard, PF_ANCHOR_PATH, PF_DAEMON_PLIST};
use crate::setup::BackupMeta;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallReport {
    pub ok: bool,
    pub restored: Vec<String>,
    pub warnings: Vec<String>,
}

pub(crate) fn remove_launch_agent(cfg: &ShieldConfig, plist_path: &Path) -> bool {
    if !plist_path.exists() {
        return false;
    }
    if is_real_home(cfg) {
        let gui = format!("gui/{}", current_uid());
        let p = plist_path.to_string_lossy().to_string();
        let _ = Command::new("/bin/launchctl")
            .args(["bootout", &gui, &p])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    fs::remove_file(plist_path).is_ok()
}

pub(crate) fn remove_shell_path_block(rc_path: &Path) -> bool {
    const START_MARK: &str = "# >>> Claude Shield >>>";
    const END_MARK: &str = "# <<< Claude Shield <<<";
    let Ok(content) = fs::read_to_string(rc_path) else {
        return false;
    };
    if !content.contains(START_MARK) {
        return false;
    }

    let mut out = Vec::new();
    let mut skipping = false;
    for line in content.lines() {
        if line.trim() == START_MARK {
            skipping = true;
            continue;
        }
        if skipping {
            if line.trim() == END_MARK {
                skipping = false;
            }
            continue;
        }
        out.push(line);
    }

    while out.last().map(|l| l.is_empty()).unwrap_or(false) {
        out.pop();
    }
    let mut final_text = out.join("\n");
    if !final_text.is_empty() {
        final_text.push('\n');
    }
    fs::write(rc_path, final_text).is_ok()
}

pub fn run_uninstall(cfg: &ShieldConfig, remove_app: bool) -> UninstallReport {
    let mut restored = Vec::new();
    let mut warnings = Vec::new();

    let home = &cfg.home_dir;
    let config_dir = &cfg.config_dir;
    let agents_dir = home.join("Library/LaunchAgents");

    let r1 = remove_launch_agent(cfg, &agents_dir.join("com.local.claude.shield.radar.plist"));
    let r2 = remove_launch_agent(cfg, &agents_dir.join("com.local.claude.shield.patrol.plist"));
    let r3 = remove_gate_launch_agent(cfg);
    if r1 || r2 || r3 {
        restored.push("已关闭并移除开机自启雷达、断线自动保护与每日定时巡检任务".to_string());
    }

    let vault_dir = home.join(".local/apps");
    let vault_app = vault_dir.join("Claude.app");
    let apps_dst = PathBuf::from("/Applications/Claude.app");
    let lsreg = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";

    if is_real_home(cfg) {
        let _ = Command::new("/usr/bin/chflags")
            .args(["nohidden", vault_dir.to_str().unwrap_or("")])
            .status();

        if vault_app.exists() {
            let _ = Command::new("/usr/bin/chflags")
                .args(["nohidden", vault_app.to_str().unwrap_or("")])
                .status();

            if !apps_dst.exists() {
                let moved = Command::new("/bin/mv")
                    .args([vault_app.to_str().unwrap_or(""), "/Applications/Claude.app"])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if moved {
                    let _ = Command::new("/usr/bin/chflags")
                        .args(["nohidden", "/Applications/Claude.app"])
                        .status();
                    if Path::new(lsreg).exists() {
                        let _ = Command::new(lsreg)
                            .args(["-f", "/Applications/Claude.app"])
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .status();
                    }
                    restored.push("已将原版 Claude.app 完整还原至 /Applications 并恢复启动台/Spotlight 图标".to_string());
                } else {
                    warnings.push("未能将 ~/.local/apps/Claude.app 移回 /Applications（请检查目录权限）".to_string());
                }
            } else {
                let _ = fs::remove_dir_all(&vault_app);
                if Path::new(lsreg).exists() {
                    let _ = Command::new(lsreg)
                        .args(["-f", "/Applications/Claude.app"])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
                restored.push("原版 Claude.app 已位于 /Applications，已清理隔离仓并刷新系统图标索引".to_string());
            }
        }
    }
    let _ = fs::remove_file(vault_dir.join(".metadata_never_index"));
    let _ = fs::remove_dir(&vault_dir);

    let settings_path = home.join(".claude/settings.json");
    let backup_meta: BackupMeta = fs::read_to_string(config_dir.join("backup/meta.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    if settings_path.exists() {
        let orig_env = fs::read_to_string(config_dir.join("backup/settings.json.orig"))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("env").and_then(|e| e.as_object()).cloned());
        if let Ok(raw) = fs::read_to_string(&settings_path) {
            if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&raw) {
                let mut touched = false;
                if let Some(obj) = val.as_object_mut() {
                    if let Some(env_obj) = obj.get_mut("env").and_then(|e| e.as_object_mut()) {
                        for k in [
                            "TZ", "LANG", "LC_ALL",
                            "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY",
                            "http_proxy", "https_proxy", "all_proxy",
                            "NO_PROXY", "no_proxy", "NODE_USE_ENV_PROXY",
                            "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC",
                            "CLAUDE_CODE_DISABLE_FEEDBACK_SURVEY",
                            "CLAUDE_CODE_ENABLE_TELEMETRY",
                            "DISABLE_TELEMETRY", "DISABLE_ERROR_REPORTING",
                            "DISABLE_BUG_COMMAND", "DISABLE_AUTOUPDATER",
                            "OTEL_SDK_DISABLED", "DO_NOT_TRACK",
                        ] {
                            if let Some(prev) = orig_env.as_ref().and_then(|m| m.get(k)) {
                                if env_obj.get(k) != Some(prev) {
                                    env_obj.insert(k.to_string(), prev.clone());
                                    touched = true;
                                }
                            } else if env_obj.remove(k).is_some() {
                                touched = true;
                            }
                        }
                        if env_obj.is_empty() {
                            obj.remove("env");
                        }
                    }

                    if !backup_meta.had_sandbox_enabled {
                        if let Some(sb_obj) = obj.get_mut("sandbox").and_then(|s| s.as_object_mut()) {
                            if sb_obj.remove("enabled").is_some() {
                                touched = true;
                            }
                            if !backup_meta.had_auto_allow_bash {
                                sb_obj.remove("autoAllowBashIfSandboxed");
                            }
                            if sb_obj.is_empty() {
                                obj.remove("sandbox");
                            }
                        }
                    }
                }
                if touched {
                    if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                        let _ = fs::write(&settings_path, format!("{}\n", pretty));
                    }
                    restored.push("已还原 ~/.claude/settings.json（恢复原有环境变量并清除注入项）".to_string());
                }
            }
        }
    }

    match restore_desktop_locale(cfg, backup_meta.desktop_locale.as_ref()) {
        Ok(true) => restored.push("已还原 Claude 桌面版原有的语言与地区设置".to_string()),
        Ok(false) => {}
        Err(e) => warnings.push(e),
    }

    let local_bin = home.join(".local/bin");
    let mut removed_cli = false;

    let claude_wrapper = local_bin.join("claude");
    if claude_wrapper.exists() {
        if let Ok(text) = fs::read_to_string(&claude_wrapper) {
            if (text.contains("claude-shield") || text.contains("claude-guard"))
                && fs::remove_file(&claude_wrapper).is_ok()
            {
                removed_cli = true;
            }
        }
    }
    for name in ["claude-shield", "claude-shield-core", "claude-guard.sh", "claude-desktop-safe"] {
        let p = local_bin.join(name);
        if p.exists() && fs::remove_file(&p).is_ok() {
            removed_cli = true;
        }
    }
    let guard_bin = home.join(".local/lib/claude-guard-bin");
    if guard_bin.exists() && fs::remove_dir_all(&guard_bin).is_ok() {
        removed_cli = true;
    }
    if removed_cli {
        restored.push("已移除 Claude Code CLI 代理门禁与 OAuth 弹窗拦截器".to_string());
    }

    let mut cleaned_rc = false;
    if remove_shell_path_block(&home.join(".zshrc")) {
        cleaned_rc = true;
    }
    if remove_shell_path_block(&home.join(".bash_profile")) {
        cleaned_rc = true;
    }
    if cleaned_rc {
        restored.push("已清理 Shell 配置 (~/.zshrc) 中的路径注入块".to_string());
    }

    let (aegis_restored, aegis_warnings) = remove_aegis(cfg);
    restored.extend(aegis_restored);
    warnings.extend(aegis_warnings);

    // Restore previous system default browser (if Claude Shield registered as router) before wiping config_dir.
    if is_real_home(cfg) {
        if let Ok(prev_bid) = fs::read_to_string(config_dir.join("previous_default_browser")) {
            let bid = prev_bid.trim();
            if !bid.is_empty() && bid != "com.local.claude.shield" {
                let swift_restore = format!(
                    "import CoreServices; let s = \"{}\" as CFString; LSSetDefaultHandlerForURLScheme(\"http\" as CFString, s); LSSetDefaultHandlerForURLScheme(\"https\" as CFString, s)",
                    bid.replace('"', "")
                );
                if Command::new("/usr/bin/swift")
                    .args(["-e", &swift_restore])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
                {
                    restored.push(format!("已还原系统默认浏览器 ({})", bid));
                }
            }
        }
    }

    if config_dir.exists() && fs::remove_dir_all(config_dir).is_ok() {
        restored.push("已清理 ~/.config/claude-guard 本地配置与缓存".to_string());
    }

    if remove_app && is_real_home(cfg) {
        let shield_app = Path::new("/Applications/Claude Shield.app");
        if shield_app.exists() && fs::remove_dir_all(shield_app).is_ok() {
            restored.push("已移除 /Applications/Claude Shield.app".to_string());
        }
    }

    if is_real_home(cfg) && (Path::new(PF_ANCHOR_PATH).exists() || Path::new(PF_DAEMON_PLIST).exists()) {
        match disable_pf_guard() {
            Ok(msg) => restored.push(msg),
            Err(_) => warnings.push(
                "检测到系统级内核 pf 锚点仍存在，请在界面确认管理员授权或执行: sudo claude-shield-core pf-guard reset"
                    .to_string(),
            ),
        }
    }

    if restored.is_empty() {
        restored.push("本机未发现残留的 Claude Shield 防护配置，系统已处于原始状态".to_string());
    }

    UninstallReport {
        ok: warnings.is_empty(),
        restored,
        warnings,
    }
}
