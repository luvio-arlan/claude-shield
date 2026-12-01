use super::app_data;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn find_real_claude_cli(home: &Path) -> Option<String> {
    let mut candidates = Vec::new();
    if crate::platform::is_real_home_path(home) {
        for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .filter(|d| d.is_absolute())
        {
            for name in ["claude.exe", "claude.cmd"] {
                candidates.push(dir.join(name));
            }
        }
    }
    candidates.push(app_data(home, false).join("npm/claude.cmd"));
    candidates.extend(
        [
            ".local/bin/claude.exe",
            ".claude/local/claude.exe",
            ".bun/bin/claude.exe",
            ".volta/bin/claude.exe",
            "scoop/shims/claude.exe",
        ]
        .map(|p| home.join(p)),
    );
    candidates
        .into_iter()
        .find(|p| p.is_file() && !crate::detect::is_shield_managed_wrapper(p))
        .map(|p| p.to_string_lossy().into_owned())
}
pub fn find_claude_desktop_exe(home: &Path) -> Option<PathBuf> {
    let local = app_data(home, true);
    let install = local.join("AnthropicClaude");
    let mut paths = vec![install.join("claude.exe")];
    if let Ok(rd) = fs::read_dir(&install) {
        let mut apps: Vec<_> = rd
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("app-"))
            .map(|e| e.path().join("claude.exe"))
            .collect();
        apps.sort();
        paths.extend(apps.into_iter().rev());
    }
    paths.push(local.join("Microsoft/WindowsApps/Claude.exe"));
    if crate::platform::is_real_home_path(home) {
        if let Some(rd) = std::env::var_os("ProgramFiles")
            .and_then(|p| fs::read_dir(PathBuf::from(p).join("WindowsApps")).ok())
        {
            for e in rd
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("Claude_"))
            {
                paths.extend([e.path().join("claude.exe"), e.path().join("app/claude.exe")]);
            }
        }
    }
    paths.into_iter().find(|p| p.is_file())
}
pub struct WslBridgeInfo {
    pub installed: bool,
    pub mirrored: bool,
}
pub fn detect_wsl2_status(home: &Path) -> WslBridgeInfo {
    let text = fs::read_to_string(home.join(".wslconfig")).unwrap_or_default();
    let mirrored = crate::platform::windows_contract::mirrored_networking(&text);
    let installed = crate::platform::is_real_home_path(home)
        && std::env::var_os("SystemRoot")
            .is_some_and(|p| PathBuf::from(p).join("System32/wsl.exe").is_file());
    WslBridgeInfo {
        installed,
        mirrored,
    }
}
