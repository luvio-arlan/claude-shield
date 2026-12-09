use std::path::PathBuf;

pub(super) const CLAUDE_MSIX_FAMILY: &str = "Claude_pzs8sxrjxfjjc";

pub(super) fn gate_pipe_path(normalized: &str) -> PathBuf {
    let hash = normalized.bytes().fold(0xcbf29ce484222325u64, |hash, b| {
        (hash ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    format!(r"\\.\pipe\claude-shield-gate-{hash:016x}").into()
}

pub(super) fn is_claude_desktop_package_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower.starts_with("claude_") && !lower.contains("shield")
}

pub(super) fn is_claude_desktop_display_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.contains("shield") || lower.contains("code") {
        return false;
    }
    lower == "claude" || lower == "anthropic claude" || lower.starts_with("claude ")
}

/// Extract an executable path from a Windows registry command or DisplayIcon value
/// (e.g. `"C:\Program Files\Claude\Claude.exe",0` or `"D:\Claude\Claude.exe" "%1"`).
pub(super) fn extract_claude_exe_from_reg_value(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next()?
    } else if let Some(idx) = trimmed.to_ascii_lowercase().find(".exe") {
        &trimmed[..idx + 4]
    } else {
        trimmed.split(',').next()?.trim()
    };
    let clean = candidate.trim();
    let lower = clean.replace('\\', "/").to_ascii_lowercase();
    if !lower.ends_with("/claude.exe")
        || lower.contains("claude-shield")
        || lower.contains("claude-code")
        || lower.contains("@anthropic-ai")
        || lower.contains("/.local/bin/")
    {
        return None;
    }
    Some(PathBuf::from(clean))
}

pub(super) fn is_windows_desktop_process_path(raw: &str) -> bool {
    let s = raw.replace('\\', "/").to_ascii_lowercase();
    if !s.ends_with("/claude.exe")
        || s.contains("claude-shield")
        || s.contains("claude-code")
        || s.contains("@anthropic-ai/")
    {
        return false;
    }
    s.contains("/anthropicclaude/")
        || s.contains("/windowsapps/claude_")
        || s.contains("/windowsapps/claude.exe")
        || s.contains("/programs/claude/")
        || s.contains("/programs/anthropicclaude/")
        || s.contains("/program files/claude/")
        || s.contains("/program files (x86)/claude/")
        || (s.contains("/claude") && s.ends_with("/app/claude.exe"))
}

pub(super) fn is_electron_desktop_args(args: &[String]) -> bool {
    args.iter().any(|a| {
        a.starts_with("--type=")
            || a.starts_with("--proxy-server=")
            || a.starts_with("--user-data-dir=")
            || a.starts_with("--force-webrtc-ip-handling-policy=")
            || a.starts_with("--squirrel-")
    })
}

pub(super) fn mirrored_networking(text: &str) -> bool {
    let mut wsl2 = false;
    let mut mirrored = false;
    for line in text
        .lines()
        .map(|s| s.split(['#', ';']).next().unwrap_or("").trim())
    {
        if line.starts_with('[') {
            wsl2 = line.eq_ignore_ascii_case("[wsl2]");
        } else if let Some((k, v)) = line.split_once('=') {
            if wsl2 && k.trim().eq_ignore_ascii_case("networkingMode") {
                mirrored = v.trim().eq_ignore_ascii_case("mirrored");
            }
        }
    }
    mirrored
}

pub(super) const WRAPPERS: [(&str,&str);3] = [
    ("claude.cmd", "@echo off\r\nrem Claude Shield Managed Wrapper\r\n\"%~dp0claude-shield-core.exe\" exec-cli --discover %*\r\nexit /b %errorlevel%\r\n"),
    ("claude.ps1", "# Claude Shield Managed Wrapper\n& (Join-Path $PSScriptRoot 'claude-shield-core.exe') exec-cli --discover @args\nexit $LASTEXITCODE\n"),
    ("claude", "#!/usr/bin/env bash\n# Claude Shield Managed Wrapper\nexec \"$(dirname \"$0\")/claude-shield-core.exe\" exec-cli --discover \"$@\"\n"),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_pipe_name_uses_fnv1a_64() {
        assert_eq!(
            gate_pipe_path("hello"),
            PathBuf::from(r"\\.\pipe\claude-shield-gate-a430d84680aabd0b")
        );
        assert_ne!(gate_pipe_path("c:/alice"), gate_pipe_path("c:/bob"));
    }
    #[test]
    fn wsl_requires_an_active_wsl2_setting() {
        assert!(mirrored_networking(
            "[WSL2]\r\nnetworkingMode = mirrored # enabled"
        ));
        assert!(!mirrored_networking(
            "[experimental]\nnetworkingMode=mirrored"
        ));
        assert!(!mirrored_networking(
            "[wsl2]\nnetworkingMode=mirrored\nnetworkingMode=nat"
        ));
    }
    #[test]
    fn wrappers_forward_arguments_and_status_through_core() {
        for ((_, body), forward) in WRAPPERS.into_iter().zip(["%*", "@args", "\"$@\""]) {
            assert!(body.contains(&format!("exec-cli --discover {forward}")));
            assert!(body.contains("Claude Shield Managed Wrapper"));
        }
    }
    #[test]
    fn claude_desktop_package_and_display_matchers_exclude_shield_and_cli() {
        assert!(is_claude_desktop_package_name("Claude_1.2773.0.0_x64__pzs8sxrjxfjjc"));
        assert!(is_claude_desktop_package_name(CLAUDE_MSIX_FAMILY));
        assert!(!is_claude_desktop_package_name("ClaudeShield_5.1.13_x64__abc"));
        assert!(is_claude_desktop_display_name("Claude"));
        assert!(is_claude_desktop_display_name("Anthropic Claude"));
        assert!(is_claude_desktop_display_name("Claude Desktop"));
        assert!(!is_claude_desktop_display_name("Claude Shield"));
        assert!(!is_claude_desktop_display_name("Claude Code"));
    }
    #[test]
    fn extract_claude_exe_from_reg_value_handles_icon_and_command_strings() {
        assert_eq!(
            extract_claude_exe_from_reg_value(r#""D:\Apps\Claude\Claude.exe",0"#),
            Some(PathBuf::from(r"D:\Apps\Claude\Claude.exe"))
        );
        assert_eq!(
            extract_claude_exe_from_reg_value(r#""C:\Program Files\Claude\Claude.exe" "%1""#),
            Some(PathBuf::from(r"C:\Program Files\Claude\Claude.exe"))
        );
        assert_eq!(
            extract_claude_exe_from_reg_value(r#"C:\Users\u\.local\bin\claude.exe"#),
            None
        );
        assert_eq!(
            extract_claude_exe_from_reg_value(r#""C:\Program Files\Claude Shield\Claude Shield.exe",0"#),
            None
        );
    }
    #[test]
    fn windows_desktop_process_classification_covers_msix_custom_and_electron_args() {
        for desktop_path in [
            r"C:\Program Files\WindowsApps\Claude_1.2773.0.0_x64__pzs8sxrjxfjjc\app\Claude.exe",
            r"D:\WindowsApps\Claude_1.2773.0.0_x64__pzs8sxrjxfjjc\app\Claude.exe",
            r"C:\Users\u\AppData\Local\Microsoft\WindowsApps\Claude.exe",
            r"C:\Users\u\AppData\Local\AnthropicClaude\app-0.9.1\claude.exe",
            r"C:\Users\u\AppData\Local\Programs\Claude\Claude.exe",
            r"C:\Program Files\Claude\Claude.exe",
            r"D:\Tools\Claude\app\Claude.exe",
        ] {
            assert!(is_windows_desktop_process_path(desktop_path), "expected desktop: {desktop_path}");
        }
        for cli_path in [
            r"C:\Users\u\.local\bin\claude.exe",
            r"C:\Users\u\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\bin\claude.exe",
            r"C:\Users\u\AppData\Roaming\Claude\claude-code\2.0.0\claude.exe",
            r"C:\Program Files\Claude Shield\claude-shield-core.exe",
        ] {
            assert!(!is_windows_desktop_process_path(cli_path), "expected non-desktop: {cli_path}");
        }
        assert!(is_electron_desktop_args(&["claude.exe".into(), "--type=renderer".into()]));
        assert!(is_electron_desktop_args(&["claude.exe".into(), "--proxy-server=http://127.0.0.1:17897".into()]));
        assert!(!is_electron_desktop_args(&["claude.exe".into(), "-p".into(), "hello".into()]));
    }
}
