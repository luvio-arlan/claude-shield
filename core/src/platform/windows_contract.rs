use std::path::PathBuf;

pub(super) fn gate_pipe_path(normalized: &str) -> PathBuf {
    let hash = normalized.bytes().fold(0xcbf29ce484222325u64, |hash, b| {
        (hash ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    format!(r"\\.\pipe\claude-shield-gate-{hash:016x}").into()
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
}
