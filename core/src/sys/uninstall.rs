#[cfg(unix)] mod macos {
use super::UninstallReport;
use crate::aegis_install::{is_real_home, remove_aegis};
use crate::config::ShieldConfig;
use crate::desktop_locale::restore_desktop_locale;
use crate::gate_ipc::remove_gate_launch_agent;
use crate::guard::current_uid;
use crate::pf_guard::{disable_pf_guard, PF_ANCHOR_PATH, PF_DAEMON_PLIST};
use crate::setup::BackupMeta;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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

#[doc(hidden)]
pub fn remove_shell_path_block_for_test(rc_path: &Path) -> bool {
    remove_shell_path_block(rc_path)
}

pub(crate) fn remove_shell_path_block(rc_path: &Path) -> bool {
    const START_MARK: &str = "# >>> Claude Shield >>>";
    const END_MARK: &str = "# <<< Claude Shield <<<";
    let Ok(raw) = fs::read(rc_path) else { return false };
    let Ok(content) = String::from_utf8(raw) else { return false };
    let lines: Vec<&str> = content.lines().collect();
    let mut out = Vec::with_capacity(lines.len());
    let mut idx = 0usize;
    let mut removed = false;
    while idx < lines.len() {
        if lines[idx].trim() == START_MARK {
            if let Some(rel_end) = lines[idx + 1..].iter().position(|l| l.trim() == END_MARK) {
                idx += rel_end + 2;
                removed = true;
                continue;
            }
            // Orphan START_MARK without matching END_MARK: never truncate user's rc file to EOF.
            return false;
        }
        out.push(lines[idx]);
        idx += 1;
    }
    if !removed {
        return false;
    }

    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    let mut final_text = out.join("\n");
    if !final_text.is_empty() {
        final_text.push('\n');
    }
    let target = fs::canonicalize(rc_path).unwrap_or_else(|_| rc_path.to_path_buf());
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(&target).map(|m| m.permissions().mode() & 0o777).unwrap_or(0o644)
    };
    crate::fs_atomic::write_atomic(&target, final_text.as_bytes(), mode).is_ok()
}

fn is_valid_bundle_id(bid: &str) -> bool {
    !bid.is_empty()
        && bid.len() <= 128
        && bid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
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
        if vault_dir.exists() {
            let _ = Command::new("/usr/bin/chflags").arg("nohidden").arg(&vault_dir).status();
        }

        if vault_app.exists() {
            let _ = Command::new("/usr/bin/chflags").arg("nohidden").arg(&vault_app).status();

            if !apps_dst.exists() {
                let moved = Command::new("/bin/mv")
                    .arg(&vault_app)
                    .arg(&apps_dst)
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if moved {
                    let _ = Command::new("/usr/bin/chflags").arg("nohidden").arg(&apps_dst).status();
                    if Path::new(lsreg).exists() {
                        let _ = Command::new(lsreg)
                            .arg("-f")
                            .arg(&apps_dst)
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
                        .arg("-f")
                        .arg(&apps_dst)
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

    let mut original = fs::read(config_dir.join("backup/settings.json.orig")).ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&bytes).ok());
    let mut preserve_backup = backup_meta.had_settings_file && original.is_none();
    if preserve_backup {
        warnings.push("无法读取原始终端配置，已保留备份目录".into());
    } else if settings_path.try_exists().unwrap_or(true) {
        let mut orig_env = original
            .as_mut()
            .and_then(|v| v.remove("env"))
            .and_then(|env| match env {
                serde_json::Value::Object(map) => Some(map),
                _ => None,
            });
        match fs::read(&settings_path).and_then(|bytes| Ok(serde_json::from_slice::<serde_json::Value>(&bytes)?)) {
            Ok(mut val) if val.is_object() => {
                let mut touched = false;
                if let Some(obj) = val.as_object_mut() {
                    if let Some(env_obj) = obj.get_mut("env").and_then(|e| e.as_object_mut()) {
                        for k in super::SHIELD_SETTINGS_ENV_KEYS {
                            if let Some(prev) = orig_env.as_mut().and_then(|m| m.remove(*k)) {
                                if env_obj.get(*k) != Some(&prev) {
                                    env_obj.insert((*k).to_string(), prev);
                                    touched = true;
                                }
                            } else if env_obj.remove(*k).is_some() {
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
                    match serde_json::to_vec_pretty(&val).map_err(std::io::Error::from).and_then(|mut bytes| {
                        bytes.push(b'\n');
                        crate::fs_atomic::write_atomic(&settings_path, &bytes, 0o600)
                    }) {
                        Ok(()) => restored.push("已还原 ~/.claude/settings.json（恢复原有环境变量并清除注入项）".into()),
                        Err(e) => {
                            preserve_backup = true;
                            warnings.push(format!("无法还原终端配置，已保留备份：{e}"));
                        }
                    }
                }
            }
            _ => {
                preserve_backup = true;
                warnings.push("当前终端配置无法读取或格式无效，已保留备份".into());
            }
        }
    }

    match restore_desktop_locale(cfg, backup_meta.desktop_locale.as_ref()) {
        Ok(true) => restored.push("已还原 Claude 桌面版原有的语言与地区设置".to_string()),
        Ok(false) => {}
        Err(e) => warnings.push(e),
    }

    // Disable kernel pf guard BEFORE deleting claude-shield-core so the root helper / binary is still available.
    if is_real_home(cfg) && (Path::new(PF_ANCHOR_PATH).exists() || Path::new(PF_DAEMON_PLIST).exists()) {
        match disable_pf_guard() {
            Ok(msg) => restored.push(msg),
            Err(_) => warnings.push(format!(
                "检测到系统级内核 pf 锚点仍存在，请在界面确认管理员授权或执行: sudo {} pf-guard reset",
                crate::pf_guard::PF_HELPER_PATH
            )),
        }
    }

    let local_bin = home.join(".local/bin");
    let mut removed_cli = false;

    let claude_wrapper = local_bin.join("claude");
    if fs::symlink_metadata(&claude_wrapper).is_ok()
        && crate::detect::is_shield_managed_wrapper(&claude_wrapper)
        && fs::remove_file(&claude_wrapper).is_ok()
    {
        removed_cli = true;
        let orig_bin = local_bin.join("shield-original-claude");
        if orig_bin.is_file() && fs::rename(&orig_bin, &claude_wrapper).is_ok() {
            restored.push("已恢复原生 Claude Code CLI (~/.local/bin/claude)".to_string());
        } else if let Some(ref orig_target) = backup_meta.orig_claude_symlink {
            if std::os::unix::fs::symlink(orig_target, &claude_wrapper).is_ok() {
                restored.push("已恢复原生 Claude Code CLI 符号链接 (~/.local/bin/claude)".to_string());
            }
        }
    }
    for name in ["claude-shield", "claude-shield-core", "claude-guard.sh", "claude-desktop-safe"] {
        let p = local_bin.join(name);
        if fs::symlink_metadata(&p).is_ok() && fs::remove_file(&p).is_ok() {
            removed_cli = true;
        }
    }
    let guard_bin = home.join(".local/lib/claude-guard-bin");
    if fs::symlink_metadata(&guard_bin).is_ok() && fs::remove_dir_all(&guard_bin).is_ok() {
        removed_cli = true;
    }
    if removed_cli {
        restored.push("已移除 Claude Code CLI 代理门禁与 OAuth 弹窗拦截器".to_string());
    }

    let mut cleaned_rc_names = Vec::new();
    for (rel, label) in [
        (".zshrc", "~/.zshrc"),
        (".zshenv", "~/.zshenv"),
        (".zprofile", "~/.zprofile"),
        (".bash_profile", "~/.bash_profile"),
        (".bashrc", "~/.bashrc"),
        (".config/fish/config.fish", "~/.config/fish/config.fish"),
    ] {
        if remove_shell_path_block(&home.join(rel)) {
            cleaned_rc_names.push(label);
        }
    }
    if !cleaned_rc_names.is_empty() {
        restored.push(format!("已清理 Shell 配置 ({}) 中的路径注入块", cleaned_rc_names.join("、")));
    }

    let (aegis_restored, aegis_warnings) = remove_aegis(cfg);
    restored.extend(aegis_restored);
    warnings.extend(aegis_warnings);

    let space_launchers_dir = home.join("Applications/Claude Shield 空间");
    if is_real_home(cfg) && space_launchers_dir.exists() && fs::remove_dir_all(&space_launchers_dir).is_ok() {
        restored.push("已清理身份空间启动图标（~/Applications/Claude Shield 空间）".to_string());
    }

    // Restore previous system default browser (if Claude Shield registered as router) before wiping config_dir.
    // Passes validated bundle ID via argv (zero code interpolation).
    if is_real_home(cfg) {
        if let Ok(prev_bid) = fs::read_to_string(config_dir.join("previous_default_browser")) {
            let bid = prev_bid.trim();
            if is_valid_bundle_id(bid) && bid != "com.local.claude.shield" {
                const RESTORE_SWIFT: &str = r#"import CoreServices
let args = CommandLine.arguments
if args.count >= 2 {
    let s = args[1] as CFString
    _ = LSSetDefaultHandlerForURLScheme("http" as CFString, s)
    _ = LSSetDefaultHandlerForURLScheme("https" as CFString, s)
}"#;
                // Guard `/usr/bin/swift` behind an installed toolchain check so Macs without Xcode/CLT
                // never pop Apple's "Install Command Line Developer Tools" dialog during uninstall.
                let real_swift = [
                    "/Library/Developer/CommandLineTools/usr/bin/swift",
                    "/Applications/Xcode.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/bin/swift",
                ]
                .into_iter()
                .find(|p| Path::new(p).is_file());
                if let Some(swift_bin) = real_swift {
                    if Command::new(swift_bin)
                        .args(["-e", RESTORE_SWIFT, "--", bid])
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
    }

    if !preserve_backup && config_dir.exists() && fs::remove_dir_all(config_dir).is_ok() {
        restored.push("已清理 ~/.config/claude-guard 本地配置与缓存".to_string());
    }

    if remove_app && is_real_home(cfg) {
        let shield_app = Path::new("/Applications/Claude Shield.app");
        if shield_app.exists() && fs::remove_dir_all(shield_app).is_ok() {
            restored.push("已移除 /Applications/Claude Shield.app".to_string());
        }
    }

    if restored.is_empty() && warnings.is_empty() {
        restored.push("本机未发现残留的 Claude Shield 防护配置，系统已处于原始状态".to_string());
    }

    UninstallReport {
        ok: warnings.is_empty(),
        restored,
        warnings,
    }
}
}

#[cfg(unix)] pub use macos::*;
#[cfg(windows)] pub use crate::platform::windows::setup_win::run_uninstall;
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UninstallReport {
    pub ok: bool,
    pub restored: Vec<String>,
    pub warnings: Vec<String>,
}

pub(crate) const SHIELD_SETTINGS_ENV_KEYS: &[&str] = &[
    "TZ", "LANG", "LC_ALL",
    "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY",
    "http_proxy", "https_proxy", "all_proxy",
    "NO_PROXY", "no_proxy", "NODE_OPTIONS", "NODE_USE_ENV_PROXY",
    "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC",
    "CLAUDE_CODE_DISABLE_FEEDBACK_SURVEY",
    "CLAUDE_CODE_ENABLE_TELEMETRY",
    "DISABLE_TELEMETRY", "DISABLE_ERROR_REPORTING",
    "DISABLE_BUG_COMMAND", "DISABLE_AUTOUPDATER",
    "OTEL_SDK_DISABLED", "DO_NOT_TRACK",
];

/// Remove every Shield-injected env/sandbox key from `settings.json` while preserving user keys.
#[cfg(any(windows, test))]
pub(crate) fn strip_shield_injected_settings(val: &mut serde_json::Value) -> bool {
    let mut touched = false;
    let Some(obj) = val.as_object_mut() else {
        return false;
    };
    if let Some(env_obj) = obj.get_mut("env").and_then(|e| e.as_object_mut()) {
        for key in SHIELD_SETTINGS_ENV_KEYS {
            if env_obj.remove(*key).is_some() {
                touched = true;
            }
        }
        if env_obj.is_empty() {
            obj.remove("env");
            touched = true;
        }
    }
    if let Some(sb_obj) = obj.get_mut("sandbox").and_then(|s| s.as_object_mut()) {
        if sb_obj.remove("enabled").is_some() {
            touched = true;
        }
        if sb_obj.remove("autoAllowBashIfSandboxed").is_some() {
            touched = true;
        }
        if sb_obj.is_empty() {
            obj.remove("sandbox");
            touched = true;
        }
    }
    touched
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_shield_injected_settings_clears_lowercase_proxies_and_preserves_user_keys() {
        let mut doc = serde_json::json!({
            "theme": "dark",
            "env": {
                "HTTP_PROXY": "http://127.0.0.1:17897",
                "http_proxy": "http://127.0.0.1:17897",
                "https_proxy": "http://127.0.0.1:17897",
                "all_proxy": "socks5h://127.0.0.1:17897",
                "no_proxy": "localhost",
                "NODE_OPTIONS": "--dns-result-order=ipv4first",
                "NODE_USE_ENV_PROXY": "1",
                "LANG": "en_US.UTF-8",
                "LC_ALL": "en_US.UTF-8",
                "USER_CUSTOM": "keep"
            },
            "sandbox": {
                "enabled": true,
                "autoAllowBashIfSandboxed": true
            }
        });
        assert!(strip_shield_injected_settings(&mut doc));
        assert_eq!(doc["theme"], "dark");
        assert_eq!(doc["env"]["USER_CUSTOM"], "keep");
        assert_eq!(doc["env"].as_object().unwrap().len(), 1);
        assert!(doc.get("sandbox").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn remove_shell_path_block_preserves_orphan_start_marker_and_symlinks() {
        let dir = std::env::temp_dir().join(format!(
            "cs-uninstall-rc-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let orphan = dir.join("orphan.rc");
        let orphan_body = "export A=1\n# >>> Claude Shield >>>\nexport USER_KEEP=1\n";
        std::fs::write(&orphan, orphan_body).unwrap();
        assert!(!remove_shell_path_block_for_test(&orphan));
        assert_eq!(std::fs::read_to_string(&orphan).unwrap(), orphan_body);

        let real = dir.join("dotfiles_zshrc");
        let link = dir.join(".zshrc");
        std::fs::write(&real, "export PRE=1\n# >>> Claude Shield >>>\nexport PATH=x\n# <<< Claude Shield <<<\nexport POST=1\n").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(remove_shell_path_block_for_test(&link));
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "export PRE=1\nexport POST=1\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
