use crate::aegis_install::is_real_home;
use crate::config::ShieldConfig;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

fn run_capture(bin: &str, args: &[&str]) -> String {
    Command::new(bin)
        .args(args)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default()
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
        if vault_app.exists() {
            let backup = vault_dir.join("Claude.app.old");
            let _ = fs::remove_dir_all(&backup);
            let _ = fs::rename(&vault_app, &backup);
            if Command::new("/bin/mv")
                .args(["/Applications/Claude.app", vault_app.to_str().unwrap_or("")])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
            {
                let _ = fs::remove_dir_all(&backup);
                actions.push("已将新出现的 /Applications/Claude.app 自动归档至隐藏隔离仓".to_string());
            } else {
                let _ = fs::rename(&backup, &vault_app);
            }
        } else if Command::new("/bin/mv")
            .args(["/Applications/Claude.app", vault_app.to_str().unwrap_or("")])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            actions.push("已将 /Applications/Claude.app 移入隐藏隔离仓 ~/.local/apps/Claude.app".to_string());
        }
    }

    let _ = fs::write(vault_dir.join(".metadata_never_index"), "");
    let _ = Command::new("/usr/bin/chflags")
        .args(["hidden", vault_dir.to_str().unwrap_or("")])
        .status();
    if vault_app.exists() {
        let _ = Command::new("/usr/bin/chflags")
            .args(["hidden", vault_app.to_str().unwrap_or("")])
            .status();
    }

    let lsreg = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
    if Path::new(lsreg).exists() {
        if was_exposed || apps_src.exists() {
            let _ = Command::new(lsreg)
                .args(["-u", "/Applications/Claude.app"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        if vault_app.exists() {
            let _ = Command::new(lsreg)
                .args(["-u", vault_app.to_str().unwrap_or("")])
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
        .map(|bytes| bytes.windows(6).any(|w| w == b"Claude"))
        .unwrap_or(false);

    if dock_may_contain_claude {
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
        let dock_out = run_capture(
            "/usr/bin/python3",
            &["-c", dock_clean_script, dock_plist.to_str().unwrap_or("")],
        );
        if dock_out.contains("REMOVED_DOCK") {
            actions.push("已从程序坞 (Dock) 移除原版 Claude 图标".to_string());
        }
    }

    actions
}
