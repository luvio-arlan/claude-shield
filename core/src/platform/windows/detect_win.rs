use super::{app_data, registry};
use crate::platform::windows_contract::{
    extract_claude_exe_from_reg_value, is_claude_desktop_display_name,
    is_claude_desktop_package_name, is_windows_desktop_process_path, CLAUDE_MSIX_FAMILY,
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

#[link(name = "kernel32")]
extern "system" {
    fn GetPackagesByPackageFamily(
        package_family_name: *const u16,
        count: *mut u32,
        package_full_names: *mut *mut u16,
        buffer_length: *mut u32,
        buffer: *mut u16,
    ) -> i32;
    fn GetPackagePathByFullName(
        package_full_name: *const u16,
        path_length: *mut u32,
        path: *mut u16,
    ) -> i32;
}

/// Accept regular files and Windows MSIX App Execution Aliases (`IO_REPARSE_TAG_APPEXECLINK`),
/// while still rejecting directories and dangling symlinks.
pub(crate) fn exe_exists(path: &Path) -> bool {
    path.is_file() || fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

pub fn find_real_claude_cli(home: &Path) -> Option<String> {
    let mut candidates = Vec::new();
    if crate::platform::is_real_home_path(home) {
        for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .filter(|d| d.is_absolute())
        {
            for name in ["claude.exe", "claude.cmd"] {
                let p = dir.join(name);
                if !is_windows_desktop_process_path(&p.to_string_lossy()) {
                    candidates.push(p);
                }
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

fn push_pkg_root_exes(out: &mut Vec<PathBuf>, root: PathBuf) {
    out.push(root.join("app/Claude.exe"));
    out.push(root.join("Claude.exe"));
}

fn appx_family_install_roots(family: &str) -> Vec<PathBuf> {
    const ERROR_INSUFFICIENT_BUFFER: i32 = 122;
    let wide: Vec<u16> = family.encode_utf16().chain(Some(0)).collect();
    let mut count = 0u32;
    let mut buf_len = 0u32;
    let rc = unsafe {
        GetPackagesByPackageFamily(
            wide.as_ptr(),
            &mut count,
            null_mut(),
            &mut buf_len,
            null_mut(),
        )
    };
    if !matches!(rc, 0 | ERROR_INSUFFICIENT_BUFFER)
        || count == 0
        || count > 64
        || buf_len == 0
        || buf_len > 65_536
    {
        return Vec::new();
    }
    let mut ptrs = vec![null_mut(); count as usize];
    let mut buf = vec![0u16; buf_len as usize];
    if unsafe {
        GetPackagesByPackageFamily(
            wide.as_ptr(),
            &mut count,
            ptrs.as_mut_ptr(),
            &mut buf_len,
            buf.as_mut_ptr(),
        )
    } != 0
    {
        return Vec::new();
    }
    let mut roots = Vec::new();
    for &full_name in &ptrs[..count as usize] {
        if full_name.is_null() {
            continue;
        }
        let mut path_len = 0u32;
        let rc = unsafe { GetPackagePathByFullName(full_name, &mut path_len, null_mut()) };
        if !matches!(rc, 0 | ERROR_INSUFFICIENT_BUFFER) || path_len == 0 || path_len > 32_768 {
            continue;
        }
        let mut path_buf = vec![0u16; path_len as usize];
        if unsafe { GetPackagePathByFullName(full_name, &mut path_len, path_buf.as_mut_ptr()) } == 0
        {
            let end = path_buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(path_buf.len());
            let s = String::from_utf16_lossy(&path_buf[..end]);
            if !s.is_empty() {
                roots.push(PathBuf::from(s));
            }
        }
    }
    roots
}

fn appx_registry_install_roots() -> Vec<PathBuf> {
    const REPO: &str =
        r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    let mut names: Vec<_> = registry::subkeys(HKEY_CURRENT_USER, REPO)
        .into_iter()
        .filter(|name| is_claude_desktop_package_name(name))
        .collect();
    names.sort();
    names
        .into_iter()
        .rev()
        .filter_map(|name| {
            let sub = format!(r"{REPO}\{name}");
            registry::read(&sub, "PackageRootFolder")
                .ok()
                .flatten()
                .filter(|v| !v.text.is_empty())
                .map(|v| PathBuf::from(v.text))
        })
        .collect()
}

fn uninstall_and_protocol_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for (root, base) in [
        (
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ] {
        for sub in registry::subkeys(root, base) {
            let key = format!(r"{base}\{sub}");
            let is_claude = registry::read_from(root, &key, "DisplayName")
                .ok()
                .flatten()
                .is_some_and(|v| is_claude_desktop_display_name(&v.text));
            if !is_claude {
                continue;
            }
            if let Ok(Some(loc)) = registry::read_from(root, &key, "InstallLocation") {
                if !loc.text.trim().is_empty() {
                    let dir = PathBuf::from(loc.text.trim());
                    out.push(dir.join("Claude.exe"));
                    out.push(dir.join("app/Claude.exe"));
                }
            }
            if let Ok(Some(icon)) = registry::read_from(root, &key, "DisplayIcon") {
                if let Some(p) = extract_claude_exe_from_reg_value(&icon.text) {
                    out.push(p);
                }
            }
        }
    }
    if let Ok(Some(cmd)) = registry::read(r"Software\Classes\claude\shell\open\command", "") {
        if let Some(p) = extract_claude_exe_from_reg_value(&cmd.text) {
            out.push(p);
        }
    }
    out
}

pub fn find_claude_desktop_candidates(home: &Path) -> Vec<PathBuf> {
    let local = app_data(home, true);
    let install = local.join("AnthropicClaude");
    let mut paths = Vec::new();
    // Prefer versioned Squirrel binaries first so Chromium flags bypass the root updater stub.
    if let Ok(rd) = fs::read_dir(&install) {
        let mut apps: Vec<_> = rd
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("app-"))
            .map(|e| e.path().join("claude.exe"))
            .collect();
        apps.sort();
        paths.extend(apps.into_iter().rev());
    }
    paths.push(install.join("claude.exe"));
    paths.push(local.join("Programs/Claude/Claude.exe"));
    paths.push(local.join("Programs/AnthropicClaude/Claude.exe"));

    // User-owned MSIX App Execution Aliases preserve package identity and forward CLI flags.
    let win_apps_alias = local.join("Microsoft/WindowsApps");
    paths.push(win_apps_alias.join("Claude.exe"));
    paths.push(win_apps_alias.join(CLAUDE_MSIX_FAMILY).join("Claude.exe"));
    if let Ok(rd) = fs::read_dir(&win_apps_alias) {
        let mut family_aliases: Vec<_> = rd
            .flatten()
            .filter(|e| is_claude_desktop_package_name(&e.file_name().to_string_lossy()))
            .map(|e| e.path().join("Claude.exe"))
            .collect();
        family_aliases.sort();
        paths.extend(family_aliases.into_iter().rev());
    }

    if crate::platform::is_real_home_path(home) {
        for root in appx_family_install_roots(CLAUDE_MSIX_FAMILY) {
            push_pkg_root_exes(&mut paths, root);
        }
        for root in appx_registry_install_roots() {
            push_pkg_root_exes(&mut paths, root);
        }
        for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(pf) = std::env::var_os(env_key).map(PathBuf::from) {
                paths.push(pf.join("Claude/Claude.exe"));
            }
        }
        paths.extend(uninstall_and_protocol_candidates());
        // Last resort only: Program Files\WindowsApps is TrustedInstaller-locked on stock Windows.
        if let Some(rd) = std::env::var_os("ProgramFiles")
            .and_then(|p| fs::read_dir(PathBuf::from(p).join("WindowsApps")).ok())
        {
            for e in rd
                .flatten()
                .filter(|e| is_claude_desktop_package_name(&e.file_name().to_string_lossy()))
            {
                push_pkg_root_exes(&mut paths, e.path());
            }
        }
    }

    let mut seen = HashSet::new();
    paths
        .into_iter()
        .filter(|p| exe_exists(p) && seen.insert(crate::platform::normalize_path_key(p)))
        .collect()
}

pub fn find_claude_desktop_exe(home: &Path) -> Option<PathBuf> {
    find_claude_desktop_candidates(home).into_iter().next()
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
