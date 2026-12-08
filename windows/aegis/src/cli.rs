//! CLI parser for `Aegis.exe` — exact 1:1 parity with macOS `Aegis.app`.
//!
//! Supported flags:
//! - `--profile <profile_id>`
//! - `--private` (ephemeral InPrivate session sharing current exit IP, wiped on close)
//! - `--url <https://...>` (repeatable)
//! - `--purge-store <store_uuid>` (headless store reclamation)
//! - `--smoke-test <url> [--smoke-settle <secs>]` (automated E2E verification)

use crate::rules::validate_launch_url;
use serde::{Deserialize, Serialize};

pub const MAX_SMOKE_SETTLE_SECS: f64 = 40.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LaunchMode {
    Normal {
        profile: Option<String>,
        urls: Vec<String>,
        private: bool,
    },
    PurgeStore {
        store_uuid: String,
    },
    SmokeTest {
        profile: Option<String>,
        url: String,
        settle_secs: f64,
        private: bool,
    },
    SelfTest {
        tz: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct CliError {
    pub message: String,
}

impl CliError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// Validates profile IDs (`primary` or `id-<4..32 hex chars>`), matching macOS `AegisGuard`.
pub fn is_valid_profile_id(raw: &str) -> bool {
    let s = raw.trim();
    if s == "primary" {
        return true;
    }
    let Some(hex) = s.strip_prefix("id-") else {
        return false;
    };
    (4..=32).contains(&hex.len()) && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Strict canonical hyphenated UUID validator (`8-4-4-4-12` ASCII hex).
/// Rejects path separators, `..`, whitespace, or non-UUID strings before any filesystem join.
pub fn is_canonical_uuid(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (i, &b) in bytes.iter().enumerate() {
        let is_dash = matches!(i, 8 | 13 | 18 | 23);
        if is_dash {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Parse command-line arguments (excluding argv[0]).
pub fn parse_args<I, S>(iter: I) -> Result<LaunchMode, CliError>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let args: Vec<String> = iter.into_iter().map(Into::into).collect();
    let mut profile: Option<String> = None;
    let mut urls: Vec<String> = Vec::new();
    let mut private = false;
    let mut purge_uuid: Option<String> = None;
    let mut smoke_url: Option<String> = None;
    let mut smoke_settle: f64 = 0.0;
    let mut self_test = false;
    let mut self_test_tz: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--self-test" => {
                self_test = true;
                i += 1;
            }
            "--tz" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| CliError::new("--tz requires an IANA timezone"))?;
                let trimmed = val.trim();
                if trimmed.is_empty() || !crate::engine::is_safe_timezone_id(trimmed) {
                    return Err(CliError::new(format!("invalid timezone: {}", trimmed)));
                }
                self_test_tz = Some(trimmed.to_string());
                i += 2;
            }
            "--private" => {
                private = true;
                i += 1;
            }
            "--profile" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| CliError::new("--profile requires a profile_id"))?;
                let trimmed = val.trim();
                if !is_valid_profile_id(trimmed) {
                    return Err(CliError::new(format!("invalid profile_id: {}", trimmed)));
                }
                profile = Some(trimmed.to_string());
                i += 2;
            }
            "--url" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| CliError::new("--url requires an http(s) URL"))?;
                let clean = validate_launch_url(val).map_err(CliError::new)?;
                urls.push(clean);
                i += 2;
            }
            "--purge-store" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| CliError::new("--purge-store requires a store UUID"))?;
                let trimmed = val.trim().to_ascii_lowercase();
                if !is_canonical_uuid(&trimmed) {
                    return Err(CliError::new(format!(
                        "--purge-store expects a canonical UUID, got: {}",
                        val.trim()
                    )));
                }
                purge_uuid = Some(trimmed);
                i += 2;
            }
            "--smoke-test" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| CliError::new("--smoke-test requires a target URL"))?;
                let clean = validate_launch_url(val).map_err(CliError::new)?;
                smoke_url = Some(clean);
                i += 2;
            }
            "--smoke-settle" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| CliError::new("--smoke-settle requires seconds"))?;
                let parsed = val
                    .trim()
                    .parse::<f64>()
                    .map_err(|_| CliError::new(format!("invalid --smoke-settle value: {}", val)))?;
                if !parsed.is_finite() {
                    return Err(CliError::new("--smoke-settle must be finite"));
                }
                smoke_settle = parsed.clamp(0.0, MAX_SMOKE_SETTLE_SECS);
                i += 2;
            }
            other => {
                if other.starts_with("--") {
                    return Err(CliError::new(format!("unknown flag: {}", other)));
                }
                // Bare positional http(s) URL (for OS shell open convenience)
                if let Ok(clean) = validate_launch_url(other) {
                    urls.push(clean);
                    i += 1;
                } else {
                    return Err(CliError::new(format!("unexpected argument: {}", other)));
                }
            }
        }
    }

    if self_test {
        if purge_uuid.is_some() || smoke_url.is_some() {
            return Err(CliError::new(
                "--self-test cannot be combined with --purge-store or --smoke-test",
            ));
        }
        return Ok(LaunchMode::SelfTest { tz: self_test_tz });
    }

    if let Some(store_uuid) = purge_uuid {
        if smoke_url.is_some() || private {
            return Err(CliError::new(
                "--purge-store cannot be combined with --smoke-test or --private",
            ));
        }
        return Ok(LaunchMode::PurgeStore { store_uuid });
    }

    if let Some(url) = smoke_url {
        return Ok(LaunchMode::SmokeTest {
            profile,
            url,
            settle_secs: smoke_settle,
            private,
        });
    }

    Ok(LaunchMode::Normal {
        profile,
        urls,
        private,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_normal_launch_with_profile_and_urls() {
        let mode = parse_args([
            "--profile",
            "id-a1b2c3d4",
            "--url",
            "https://claude.ai/login",
            "--url",
            "https://console.anthropic.com/",
        ])
        .expect("parse");
        assert_eq!(
            mode,
            LaunchMode::Normal {
                profile: Some("id-a1b2c3d4".to_string()),
                urls: vec![
                    "https://claude.ai/login".to_string(),
                    "https://console.anthropic.com/".to_string(),
                ],
                private: false,
            }
        );
    }

    #[test]
    fn parses_empty_args_as_normal_launch() {
        let mode = parse_args(Vec::<String>::new()).expect("parse empty");
        assert_eq!(
            mode,
            LaunchMode::Normal {
                profile: None,
                urls: Vec::new(),
                private: false,
            }
        );
    }

    #[test]
    fn parses_private_flag_and_rejects_with_purge_store() {
        let mode = parse_args(["--private", "--profile", "primary", "--url", "https://claude.ai/"])
            .expect("parse private");
        assert_eq!(
            mode,
            LaunchMode::Normal {
                profile: Some("primary".to_string()),
                urls: vec!["https://claude.ai/".to_string()],
                private: true,
            }
        );
        assert!(parse_args([
            "--private",
            "--purge-store",
            "6a3e615c-ae61-4c1d-9e3a-5a1d0000a361"
        ])
        .is_err());
    }

    #[test]
    fn parses_purge_store_canonical_uuid_and_normalizes_case() {
        let mode = parse_args(["--purge-store", "6A3E615C-AE61-4C1D-9E3A-5A1D0000A361"])
            .expect("parse purge");
        assert_eq!(
            mode,
            LaunchMode::PurgeStore {
                store_uuid: "6a3e615c-ae61-4c1d-9e3a-5a1d0000a361".to_string(),
            }
        );
    }

    #[test]
    fn rejects_traversal_and_non_uuid_in_purge_store() {
        assert!(parse_args(["--purge-store", "../etc"]).is_err());
        assert!(parse_args(["--purge-store", "not-a-uuid"]).is_err());
        assert!(parse_args(["--purge-store", "6a3e615c-ae61-4c1d-9e3a-5a1d0000a361/.."]).is_err());
    }

    #[test]
    fn parses_smoke_test_and_clamps_settle() {
        let mode = parse_args([
            "--smoke-test",
            "https://claude.ai/cdn-cgi/trace",
            "--smoke-settle",
            "999",
            "--profile",
            "primary",
        ])
        .expect("parse smoke");
        assert_eq!(
            mode,
            LaunchMode::SmokeTest {
                profile: Some("primary".to_string()),
                url: "https://claude.ai/cdn-cgi/trace".to_string(),
                settle_secs: MAX_SMOKE_SETTLE_SECS,
                private: false,
            }
        );
    }

    #[test]
    fn rejects_invalid_url_schemes_and_bad_profiles() {
        assert!(parse_args(["--url", "javascript:alert(1)"]).is_err());
        assert!(parse_args(["--url", "file:///C:/Windows/win.ini"]).is_err());
        assert!(parse_args(["--profile", "../escape"]).is_err());
        assert!(parse_args(["--smoke-test", "https://claude.ai", "--purge-store", "6a3e615c-ae61-4c1d-9e3a-5a1d0000a361"]).is_err());
    }
}
