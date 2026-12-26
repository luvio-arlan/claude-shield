use crate::aegis_install::is_real_home;
use crate::config::ShieldConfig;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Finder stamps in-progress `.app` copies with Apple's 1984-01-24 sentinel birthtime until the
/// entire copy commits. Any birthtime before 1990-01-01 UTC means Finder is still writing files.
const FINDER_IN_PROGRESS_BIRTH_CUTOFF_SECS: u64 = 631_152_000;
/// Minimum quiet period after the last write inside `/Applications/Claude.app` before moving it
/// into the vault (protects Finder DMG drags, `ditto`/`cp -R`, and Electron Squirrel auto-updates).
const BUNDLE_SETTLE_WINDOW: Duration = Duration::from_secs(3);

/// True only when `/Applications/Claude.app` is a finished, settled app bundle — NEVER while
/// Finder or an updater is mid-copy (yanking a folder mid-copy makes Finder abort with
/// "你不能拷贝项目 Claude.app，因为它的名称太长或包括的字符在目的宗卷上无效" and corrupts the vault).
pub fn is_app_bundle_ready_for_vault(app: &Path) -> bool {
    is_app_bundle_ready_for_vault_at(app, BUNDLE_SETTLE_WINDOW, SystemTime::now())
}

fn is_app_bundle_ready_for_vault_at(app: &Path, settle: Duration, now: SystemTime) -> bool {
    let Ok(root_meta) = fs::symlink_metadata(app) else {
        return false;
    };
    if !root_meta.is_dir() {
        return false;
    }
    if let Ok(created) = root_meta.created() {
        if let Ok(since_epoch) = created.duration_since(UNIX_EPOCH) {
            if since_epoch.as_secs() > 0 && since_epoch.as_secs() < FINDER_IN_PROGRESS_BIRTH_CUTOFF_SECS {
                return false;
            }
        }
    }

    let required_files = [
        app.join("Contents/Info.plist"),
        app.join("Contents/MacOS/Claude"),
        app.join("Contents/_CodeSignature/CodeResources"),
    ];
    for req in &required_files {
        let Ok(meta) = fs::metadata(req) else {
            return false;
        };
        if !meta.is_file() || meta.len() == 0 {
            return false;
        }
    }

    if !settle.is_zero() {
        let watched = [
            app.to_path_buf(),
            app.join("Contents"),
            app.join("Contents/MacOS"),
            app.join("Contents/Resources"),
            app.join("Contents/Frameworks"),
            app.join("Contents/_CodeSignature"),
            app.join("Contents/Info.plist"),
            app.join("Contents/MacOS/Claude"),
            app.join("Contents/_CodeSignature/CodeResources"),
        ];
        for path in &watched {
            if let Ok(meta) = fs::metadata(path) {
                if let Ok(modified) = meta.modified() {
                    if now.duration_since(modified).map(|age| age < settle).unwrap_or(true) {
                        return false;
                    }
                }
            }
        }
    }

    true
}

/// True only when `/usr/bin/python3` resolves to a real interpreter (Xcode or the Command Line
/// Tools are installed). `xcode-select -p` itself never shows the install prompt.
fn developer_python_available() -> bool {
    Path::new("/usr/bin/python3").exists()
        && Command::new("/usr/bin/xcode-select")
            .arg("-p")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
}

fn is_macos_hidden(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        fs::metadata(path).map(|m| (m.st_flags() & 0x8000) != 0).unwrap_or(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        false
    }
}

/// Return exposed `Claude.app` paths (`/Applications/Claude.app` and `~/Applications/Claude.app`).
pub fn exposed_claude_app_paths(cfg: &ShieldConfig) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let sys_app = Path::new("/Applications/Claude.app");
    if is_real_home(cfg) && sys_app.exists() {
        out.push(sys_app.to_path_buf());
    }
    let user_app = cfg.home_dir.join("Applications/Claude.app");
    if user_app.exists() && !out.iter().any(|p| p == &user_app) {
        out.push(user_app);
    }
    out
}

/// Complete original Claude.app hiding & quarantine (hermetic: no-ops outside real `$HOME`):
/// 1) Moves ready exposed Claude.app bundles -> ~/.local/apps/Claude.app under app_vault.lock
/// 2) Marks ~/.local/apps and ~/.local/apps/Claude.app as macOS hidden + .metadata_never_index
/// 3) Unregisters exposed & vault paths from LaunchServices (Spotlight/Launchpad)
/// 4) Atomically cleans stale Claude.app icon from Dock via `defaults export/import` (cfprefsd-safe)
pub fn hide_original_claude_app(cfg: &ShieldConfig) -> Vec<String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static BACKUP_SEQ: AtomicU64 = AtomicU64::new(0);
    let mut actions = Vec::new();
    if !is_real_home(cfg) {
        return actions;
    }
    let Ok(lock_file) = crate::platform::open_private_lock(&cfg.config_dir.join("app_vault.lock")) else {
        return actions;
    };
    if lock_file.try_lock().is_err() {
        return actions;
    }
    let exposed_apps = exposed_claude_app_paths(cfg);
    let ready_apps: Vec<std::path::PathBuf> = exposed_apps
        .into_iter()
        .filter(|p| is_app_bundle_ready_for_vault(p))
        .collect();
    let vault_dir = cfg.home_dir.join(".local/apps");
    let vault_app = vault_dir.join("Claude.app");
    let _ = fs::create_dir_all(&vault_dir);

    let was_exposed = !ready_apps.is_empty();
    let desktop_running = !crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty();
    if !desktop_running {
        if let Ok(entries) = fs::read_dir(&vault_dir) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if name.starts_with("Claude.app.old.") {
                        let _ = fs::remove_dir_all(entry.path());
                    }
                }
            }
        }
    }
    for apps_src in &ready_apps {
        if vault_app.exists() {
            let seq = BACKUP_SEQ.fetch_add(1, Ordering::Relaxed);
            let backup = vault_dir.join(format!("Claude.app.old.{}.{}", std::process::id(), seq));
            let _ = fs::remove_dir_all(&backup);
            if fs::rename(&vault_app, &backup).is_ok() {
                if Command::new("/bin/mv")
                    .arg(apps_src)
                    .arg(&vault_app)
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
                {
                    if !desktop_running {
                        let _ = fs::remove_dir_all(&backup);
                    }
                    actions.push(format!("已将新出现的 {} 自动归档至隐藏隔离仓", apps_src.display()));
                } else {
                    let _ = fs::rename(&backup, &vault_app);
                }
            }
        } else if Command::new("/bin/mv")
            .arg(apps_src)
            .arg(&vault_app)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            actions.push(format!("已将 {} 移入隐藏隔离仓 ~/.local/apps/Claude.app", apps_src.display()));
        }
    }

    let marker = vault_dir.join(".metadata_never_index");
    if fs::symlink_metadata(&marker).is_err() {
        let _ = crate::fs_atomic::write_atomic(&marker, b"", 0o600);
    }
    if !is_macos_hidden(&vault_dir) {
        let _ = Command::new("/usr/bin/chflags").arg("hidden").arg(&vault_dir).status();
    }
    let app_needs_hide = vault_app.exists() && !is_macos_hidden(&vault_app);
    if app_needs_hide {
        let _ = Command::new("/usr/bin/chflags").arg("hidden").arg(&vault_app).status();
    }

    let lsreg = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
    if (was_exposed || app_needs_hide) && Path::new(lsreg).exists() {
        for candidate in ready_apps.iter().map(|p| p.as_path()).chain(std::iter::once(Path::new("/Applications/Claude.app"))) {
            if was_exposed || candidate.exists() {
                let _ = Command::new(lsreg)
                    .arg("-u")
                    .arg(candidate)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
        if vault_app.exists() {
            let _ = Command::new(lsreg)
                .arg("-u")
                .arg(&vault_app)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        if was_exposed {
            actions.push("已从 LaunchServices / Spotlight 注销原版 Claude.app 索引".to_string());
        }
    }

    let dock_plist = cfg.home_dir.join("Library/Preferences/com.apple.dock.plist");
    let dock_may_contain_claude = fs::read(&dock_plist)
        .map(|bytes| {
            bytes.windows(30).any(|w| w == b"com.anthropic.claudefordesktop")
                || bytes.windows(11).any(|w| w == b"/Claude.app")
        })
        .unwrap_or(false);

    if dock_may_contain_claude && developer_python_available() {
        let dock_clean_script = r#"
import plistlib, os, subprocess, sys, tempfile
exp = subprocess.run(["/usr/bin/defaults", "export", "com.apple.dock", "-"], capture_output=True, check=False)
if exp.returncode != 0 or not exp.stdout: sys.exit(0)
data = plistlib.loads(exp.stdout)
removed = False
for key in ("persistent-apps", "recent-apps"):
    apps = data.get(key, [])
    if not isinstance(apps, list):
        continue
    new_apps = []
    for item in apps:
        td = item.get("tile-data", {})
        url = td.get("file-data", {}).get("_CFURLString", "")
        bid = td.get("bundle-identifier", "")
        if bid == "com.anthropic.claudefordesktop" or url.endswith("/Claude.app/") or url.endswith("/Claude.app"):
            removed = True
            continue
        new_apps.append(item)
    data[key] = new_apps
if removed:
    fd, tmp = tempfile.mkstemp(prefix="cs-dock-", suffix=".plist")
    try:
        with os.fdopen(fd, "wb") as f: plistlib.dump(data, f, fmt=plistlib.FMT_BINARY)
        subprocess.run(["/usr/bin/defaults", "import", "com.apple.dock", tmp], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    finally:
        if os.path.exists(tmp): os.unlink(tmp)
    subprocess.run(["/usr/bin/killall", "Dock"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    print("REMOVED_DOCK")
"#;
        let dock_out = Command::new("/usr/bin/python3")
            .arg("-c")
            .arg(dock_clean_script)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();
        if dock_out.contains("REMOVED_DOCK") {
            actions.push("已从程序坞 (Dock) 移除原版 Claude 图标".to_string());
        }
    }

    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_bundle(tag: &str, with_sig: bool) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("cs-vault-test-{}-{}.app", tag, std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Contents/MacOS")).expect("mkdir macos");
        fs::create_dir_all(root.join("Contents/Resources")).expect("mkdir res");
        fs::write(root.join("Contents/Info.plist"), b"<plist/>").expect("plist");
        fs::write(root.join("Contents/MacOS/Claude"), b"binary").expect("bin");
        if with_sig {
            fs::create_dir_all(root.join("Contents/_CodeSignature")).expect("mkdir sig");
            fs::write(root.join("Contents/_CodeSignature/CodeResources"), b"<plist/>").expect("sig");
        }
        root
    }

    #[test]
    fn bundle_readiness_rejects_partial_or_freshly_written_copies() {
        let partial = make_bundle("partial", false);
        let future = SystemTime::now() + Duration::from_secs(10);
        assert!(!is_app_bundle_ready_for_vault_at(&partial, BUNDLE_SETTLE_WINDOW, future));
        let _ = fs::remove_dir_all(&partial);

        let complete = make_bundle("complete", true);
        // Just written -> still inside the 3s settle window, must NOT be moved mid-copy.
        assert!(!is_app_bundle_ready_for_vault_at(&complete, BUNDLE_SETTLE_WINDOW, SystemTime::now()));
        // After the settle window elapses -> safe to move into the vault.
        assert!(is_app_bundle_ready_for_vault_at(&complete, BUNDLE_SETTLE_WINDOW, future));
        let _ = fs::remove_dir_all(&complete);
    }

    #[test]
    fn exposed_claude_app_detects_user_applications_and_ide_cli_binaries() {
        let home = std::env::temp_dir().join(format!("cs-user-apps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let user_app = home.join("Applications/Claude.app");
        fs::create_dir_all(&user_app).expect("mkdir user app");
        let cfg = ShieldConfig::from_home(home.clone());
        let exposed = exposed_claude_app_paths(&cfg);
        assert!(exposed.contains(&user_app));
        let _ = fs::remove_dir_all(&home);

        let s = |xs: &[&str]| xs.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
        assert!(crate::guard::is_genuine_claude_cli_args(
            r"C:\Users\u\.vscode\extensions\anthropic.claude-code-2.1.0\resources\native-binary\claude.exe",
            &s(&["claude.exe", "--output-format", "stream-json"])
        ));
        assert!(crate::guard::is_genuine_claude_cli_args(
            "/usr/local/bin/node",
            &s(&["node", "/opt/ext/claude-code/cli.cjs", "--resume"])
        ));
    }
}
