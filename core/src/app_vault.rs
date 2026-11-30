use crate::aegis_install::is_real_home;
use crate::config::ShieldConfig;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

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

/// Complete original Claude.app hiding & quarantine (hermetic: no-ops outside real `$HOME`):
/// 1) Moves /Applications/Claude.app -> ~/.local/apps/Claude.app (preserving Apple code signature)
/// 2) Marks ~/.local/apps and ~/.local/apps/Claude.app as macOS hidden + .metadata_never_index
/// 3) Unregisters both paths from LaunchServices (Spotlight/Launchpad)
/// 4) Atomically cleans stale Claude.app icon from Dock via `defaults import` (cfprefsd-safe)
pub fn hide_original_claude_app(cfg: &ShieldConfig) -> Vec<String> {
    let mut actions = Vec::new();
    if !is_real_home(cfg) {
        return actions;
    }
    let apps_src = Path::new("/Applications/Claude.app");
    let vault_dir = cfg.home_dir.join(".local/apps");
    let vault_app = vault_dir.join("Claude.app");
    let _ = fs::create_dir_all(&vault_dir);

    let was_exposed = apps_src.exists();
    if was_exposed {
        let desktop_running = !crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty();
        if vault_app.exists() {
            let backup = vault_dir.join(format!("Claude.app.old.{}", std::process::id()));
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
                    actions.push("已将新出现的 /Applications/Claude.app 自动归档至隐藏隔离仓".to_string());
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
            actions.push("已将 /Applications/Claude.app 移入隐藏隔离仓 ~/.local/apps/Claude.app".to_string());
        }
    }

    let marker = vault_dir.join(".metadata_never_index");
    if !marker.exists() {
        let _ = fs::write(&marker, "");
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
        if was_exposed || apps_src.exists() {
            let _ = Command::new(lsreg)
                .arg("-u")
                .arg(apps_src)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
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
    // Match exact Claude Desktop bundle ID or path — NOT generic "Claude" (which matches "Claude Shield.app"!).
    let dock_may_contain_claude = fs::read(&dock_plist)
        .map(|bytes| {
            bytes.windows(30).any(|w| w == b"com.anthropic.claudefordesktop")
                || bytes.windows(11).any(|w| w == b"/Claude.app")
        })
        .unwrap_or(false);

    // `/usr/bin/python3` is only a shim on Macs without the Command Line Tools: running it pops
    // an "install developer tools" dialog every patrol. The Dock tidy-up is cosmetic, so skip it.
    if dock_may_contain_claude && developer_python_available() {
        let dock_clean_script = r#"
import plistlib, os, subprocess, sys, tempfile
p = sys.argv[1]
if not os.path.exists(p): sys.exit(0)
with open(p, "rb") as f: data = plistlib.load(f)
apps = data.get("persistent-apps", [])
new_apps = []
removed = False
for item in apps:
    td = item.get("tile-data", {})
    url = td.get("file-data", {}).get("_CFURLString", "")
    bid = td.get("bundle-identifier", "")
    if bid == "com.anthropic.claudefordesktop" or url.endswith("/Claude.app/") or url.endswith("/Claude.app"):
        removed = True
        continue
    new_apps.append(item)
if removed:
    data["persistent-apps"] = new_apps
    fd, tmp = tempfile.mkstemp(prefix="cs-dock-", suffix=".plist")
    try:
        with os.fdopen(fd, "wb") as f: plistlib.dump(data, f, fmt=plistlib.FMT_BINARY)
        subprocess.run(["/usr/bin/defaults", "import", "com.apple.dock", tmp], check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    finally:
        if os.path.exists(tmp): os.unlink(tmp)
    subprocess.run(["/usr/bin/killall", "Dock"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    print("REMOVED_DOCK")
"#;
        let dock_out = Command::new("/usr/bin/python3")
            .arg("-c")
            .arg(dock_clean_script)
            .arg(&dock_plist)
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
