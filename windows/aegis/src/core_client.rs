//! Core CLI Bridge — talks to `claude-shield-core.exe` (or `claude-shield-core` on dev hosts)
//! with hard watchdog timeouts so Aegis NEVER hangs on an unresponsive helper.
//!
//! DTOs match macOS `browser/Sources/AegisCore.swift` & `core/src/aegis.rs` 1:1.

use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const DEFAULT_CORE_TIMEOUT: Duration = Duration::from_secs(6);
pub const GATE_PROBE_TIMEOUT: Duration = Duration::from_secs(12);

/// Legacy v4.0 primary store UUID (preserved across upgrades so users keep logins).
pub const DEFAULT_PRIMARY_STORE_UUID: &str = "6a3e615c-ae61-4c1d-9e3a-5a1d0000a361";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AegisIdentityModel {
    pub profile_id: String,
    pub profile_name: String,
    pub profile_color: String,
    pub store_uuid: String,
    pub timezone: String,
    pub language: String,
    pub accept_language: String,
    pub platform: String,
    pub webrtc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AegisRuntimeModel {
    pub ok: bool,
    pub configured: bool,
    pub proxy_port: u16,
    pub expected_ip: String,
    pub identity: AegisIdentityModel,
    pub fast_verified: bool,
    pub fast_loc: Option<String>,
    pub fast_colo: Option<String>,
    pub proxy_mode: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AegisExitCheckModel {
    pub ok: bool,
    pub error: Option<String>,
    pub expected_ip: String,
    pub proxy_ip: String,
    pub tun_ip: Option<String>,
    pub claude_loc: Option<String>,
    pub claude_colo: Option<String>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AegisGateStateModel {
    pub running: bool,
    pub mode: String,
    pub reason: Option<String>,
    pub gate_port: u16,
}

impl AegisGateStateModel {
    pub fn is_open(&self) -> bool {
        self.running && self.mode == "open"
    }

    /// Automatic cuts that a passed exit verification may lift (never a manual `paused`).
    pub fn is_auto_cut(&self) -> bool {
        self.running && (self.mode == "frozen_sleep" || self.mode == "tripped_drift")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AegisProfileSummaryModel {
    pub id: String,
    pub name: String,
    pub color: String,
    pub expected_ip: String,
    pub target_tz: String,
    pub store_uuid: String,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AegisProfileStoreModel {
    pub active_profile_id: String,
    pub profiles: Vec<AegisProfileSummaryModel>,
}

/// Client for communicating with `claude-shield-core.exe`.
#[derive(Debug, Clone)]
pub struct CoreClient {
    core_bin: PathBuf,
    timeout: Duration,
}

impl CoreClient {
    pub fn discover() -> Self {
        Self {
            core_bin: locate_core_binary(),
            timeout: DEFAULT_CORE_TIMEOUT,
        }
    }

    pub fn with_binary(core_bin: PathBuf, timeout: Duration) -> Self {
        Self { core_bin, timeout }
    }

    pub fn core_binary_path(&self) -> &Path {
        &self.core_bin
    }

    /// Fetch runtime contract (`aegis runtime --json` with fallback to `aegis-runtime`).
    pub fn aegis_runtime(&self, profile_override: Option<&str>) -> Option<AegisRuntimeModel> {
        let mut args: Vec<&str> = vec!["aegis", "runtime", "--json"];
        if let Some(pid) = profile_override {
            args.push("--profile");
            args.push(pid);
        }
        if let Some(rt) = self.run_json::<AegisRuntimeModel>(&args, self.timeout) {
            return Some(rt);
        }
        let mut legacy = vec!["aegis-runtime", "--json"];
        if let Some(pid) = profile_override {
            legacy.push("--profile");
            legacy.push(pid);
        }
        self.run_json::<AegisRuntimeModel>(&legacy, self.timeout)
    }

    /// Verify exit IP through Proxy + TUN + Claude edge (`gate --json`).
    pub fn verify_exit(&self) -> Option<AegisExitCheckModel> {
        self.run_json::<AegisExitCheckModel>(&["gate", "--json"], GATE_PROBE_TIMEOUT)
    }

    /// Query 0ms local proxy gate state (`gate-control status --json`).
    pub fn gate_state(&self) -> Option<AegisGateStateModel> {
        self.run_json::<AegisGateStateModel>(&["gate-control", "status", "--json"], self.timeout)
    }

    /// Send control command (`open`, `trip`, `freeze`, `pause`) to the 0ms gate daemon.
    pub fn control_gate(
        &self,
        action: &str,
        reason: Option<&str>,
    ) -> Option<AegisGateStateModel> {
        let mut args = vec!["gate-control", action, "--json"];
        if let Some(r) = reason.filter(|s| !s.is_empty()) {
            args.push("--reason");
            args.push(r);
        }
        self.run_json::<AegisGateStateModel>(&args, self.timeout)
    }

    /// Notify core whether Aegis is running (`aegis-mark-running` / `aegis mark-running`).
    pub fn mark_running(&self, running: bool) -> bool {
        let flag = if running { "true" } else { "false" };
        if self
            .run_raw(&["aegis", "mark-running", flag], self.timeout)
            .is_some()
        {
            return true;
        }
        self.run_raw(&["aegis-mark-running", flag], self.timeout)
            .is_some()
    }

    /// Drain pending URLs from the OAuth inbox (`aegis drain-inbox --json` / `aegis-drain-inbox`).
    pub fn drain_inbox(&self) -> Vec<String> {
        if let Some(urls) =
            self.run_json::<Vec<String>>(&["aegis", "drain-inbox", "--json"], self.timeout)
        {
            return urls;
        }
        self.run_json::<Vec<String>>(&["aegis-drain-inbox", "--json"], self.timeout)
            .unwrap_or_default()
    }

    /// Fetch profile catalog (`profile --json`).
    pub fn profiles(&self) -> Option<AegisProfileStoreModel> {
        self.run_json::<AegisProfileStoreModel>(&["profile", "--json"], self.timeout)
    }

    fn run_json<T: for<'de> Deserialize<'de>>(&self, args: &[&str], timeout: Duration) -> Option<T> {
        let stdout = self.run_raw(args, timeout)?;
        serde_json::from_str::<T>(stdout.trim()).ok()
    }

    /// Spawn `claude-shield-core` with hard watchdog timeout and `CREATE_NO_WINDOW` on Windows.
    /// Never hangs: kills child if deadline expires and discards partial output.
    pub fn run_raw(&self, args: &[&str], timeout: Duration) -> Option<String> {
        let mut cmd = Command::new(&self.core_bin);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().ok()?;
        let mut stdout_pipe = child.stdout.take()?;

        // Read stdout on a short-lived reader thread so large JSON never deadlocks the pipe buffer.
        let reader = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stdout_pipe.read_to_end(&mut buf);
            buf
        });

        let deadline = Instant::now() + timeout;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let bytes = reader.join().ok()?;
                    // Note: `gate --json` exits 1 on expected_ip mismatch while still printing valid JSON.
                    if !status.success() && bytes.is_empty() {
                        return None;
                    }
                    return String::from_utf8(bytes).ok();
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = reader.join();
                        return None;
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    return None;
                }
            }
        }
    }
}

/// Locate `claude-shield-core.exe` (beside `Aegis.exe` first, then `%USERPROFILE%\.local\bin\`).
pub fn locate_core_binary() -> PathBuf {
    let bin_name = if cfg!(windows) {
        "claude-shield-core.exe"
    } else {
        "claude-shield-core"
    };

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(bin_name);
            if sibling.is_file() {
                return sibling;
            }
        }
    }

    if cfg!(windows) {
        if let Some(pf) = std::env::var_os("ProgramFiles").map(PathBuf::from) {
            let installed = pf.join("Claude Shield").join(bin_name);
            if installed.is_file() {
                return installed;
            }
        }
    }

    if let Some(home) = user_home_dir() {
        let local_bin = home.join(".local").join("bin").join(bin_name);
        if local_bin.is_file() {
            return local_bin;
        }
    }

    PathBuf::from(bin_name)
}

/// Cross-platform user home directory (`USERPROFILE` on Windows, `HOME` on Unix).
pub fn user_home_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
    } else {
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
    }
}

/// Cross-platform LocalAppData root (`%LocalAppData%\ClaudeShield\AegisProfiles` on Windows).
pub fn aegis_profiles_root() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| user_home_dir().map(|h| h.join("AppData").join("Local")))
            .map(|base| base.join("ClaudeShield").join("AegisProfiles"))
    } else {
        user_home_dir().map(|h| {
            h.join(".config")
                .join("claude-guard")
                .join("aegis")
                .join("profiles_data")
        })
    }
}

/// Dedicated root for ephemeral Private Window WebView2 data folders (physically separate from
/// `aegis_profiles_root()` so a private session can never touch or lock persistent profile data).
pub fn aegis_ephemeral_root() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| user_home_dir().map(|h| h.join("AppData").join("Local")))
            .map(|base| base.join("ClaudeShield").join("AegisEphemeral"))
    } else {
        user_home_dir().map(|h| {
            h.join(".config")
                .join("claude-guard")
                .join("aegis")
                .join("ephemeral_data")
        })
    }
}

/// Per-profile store config directory (`%USERPROFILE%\.config\claude-guard\aegis`).
pub fn aegis_config_dir() -> Option<PathBuf> {
    user_home_dir().map(|h| h.join(".config").join("claude-guard").join("aegis"))
}

/// Drain local file-based inbox (`~/.config/claude-guard/aegis/inbox/*.url`) as fallback
/// when core CLI subcommand is unavailable, matching `core/src/aegis.rs::drain_inbox`.
pub fn drain_local_inbox_dir(inbox_dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(inbox_dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.ends_with(".url") && !n.starts_with('.'))
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    let now = std::time::SystemTime::now();
    let max_age = Duration::from_secs(15 * 60);
    let mut out = Vec::new();
    for path in files {
        let fresh = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .map(|age| age <= max_age)
            .unwrap_or(false);
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::remove_file(&path);
        if fresh {
            if let Ok(url) = crate::rules::validate_launch_url(&content) {
                out.push(url);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_runtime_and_gate_dtos_matching_core_contract() {
        let raw = r#"{
            "ok": true,
            "configured": true,
            "proxy_port": 17897,
            "expected_ip": "203.0.113.10",
            "identity": {
                "profile_id": "primary",
                "profile_name": "主力空间",
                "profile_color": "amber",
                "store_uuid": "6a3e615c-ae61-4c1d-9e3a-5a1d0000a361",
                "timezone": "America/Los_Angeles",
                "language": "en-US",
                "accept_language": "en-US,en;q=0.9",
                "platform": "Windows 11",
                "webrtc": "disable_non_proxied_udp"
            },
            "fast_verified": true,
            "fast_loc": "US",
            "fast_colo": "SJC",
            "proxy_mode": "global",
            "message": "保护通道已就绪"
        }"#;
        let rt: AegisRuntimeModel = serde_json::from_str(raw).expect("parse runtime");
        assert!(rt.ok && rt.configured && rt.fast_verified);
        assert_eq!(rt.proxy_port, 17897);
        assert_eq!(rt.identity.store_uuid, DEFAULT_PRIMARY_STORE_UUID);

        let gate = AegisGateStateModel {
            running: true,
            mode: "tripped_drift".to_string(),
            reason: Some("ip_drift".to_string()),
            gate_port: 17897,
        };
        assert!(!gate.is_open());
        assert!(gate.is_auto_cut());
    }

    #[test]
    fn watchdog_kills_hanging_process_without_blocking() {
        #[cfg(unix)]
        {
            let client = CoreClient::with_binary(
                PathBuf::from("/bin/sleep"),
                Duration::from_millis(80),
            );
            let start = Instant::now();
            let res = client.run_raw(&["5"], Duration::from_millis(80));
            assert!(res.is_none());
            assert!(start.elapsed() < Duration::from_secs(2));
        }
    }

    #[test]
    fn local_inbox_drains_valid_urls_and_rejects_forged_schemes() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("aegis-inbox-test-{}", nanos));
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("001.url"), "https://claude.ai/login").expect("w1");
        std::fs::write(dir.join("002.url"), "javascript:alert(1)").expect("w2");
        let urls = drain_local_inbox_dir(&dir);
        assert_eq!(urls, vec!["https://claude.ai/login"]);
        assert!(drain_local_inbox_dir(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
