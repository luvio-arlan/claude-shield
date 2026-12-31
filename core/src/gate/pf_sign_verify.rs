//! Code-signature gate for the root pf helper (`/Library/PrivilegedHelperTools/com.local.claude.shield.pf`).
//!
//! Developer ID release builds bake the signing team in at compile time (`SHIELD_EXPECTED_TEAM_ID`,
//! set by `scripts/build-release.sh`). For those builds the installed root helper MUST pass
//! `codesign --verify --strict` and carry a `Developer ID Application` authority from that exact team,
//! otherwise it is deleted and the install fails closed — a re-signed or ad-hoc-stripped binary can
//! never become the boot LaunchDaemon. Ad-hoc / source builds (no team baked in) only log a warning,
//! so local development and CI keep working unchanged.

use std::path::Path;
use std::process::Command;

const CODESIGN: &str = "/usr/bin/codesign";

/// Team ID of the Developer ID identity this binary was built for; `None` for ad-hoc builds.
pub fn expected_team_id() -> Option<&'static str> {
    option_env!("SHIELD_EXPECTED_TEAM_ID").filter(|t| !t.trim().is_empty())
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SignInfo {
    pub adhoc: bool,
    pub developer_id: bool,
    pub team_id: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Trusted,
    AdhocWarn(String),
    Reject(String),
}

/// Parse `codesign -d --verbose=2` output (codesign writes it to stderr).
pub fn parse_codesign_details(out: &str) -> SignInfo {
    let mut info = SignInfo::default();
    for line in out.lines().map(str::trim) {
        if line == "Signature=adhoc" {
            info.adhoc = true;
        } else if let Some(auth) = line.strip_prefix("Authority=") {
            if auth.starts_with("Developer ID Application:") {
                info.developer_id = true;
            }
        } else if let Some(team) = line.strip_prefix("TeamIdentifier=") {
            if team != "not set" && !team.is_empty() {
                info.team_id = Some(team.to_string());
            }
        }
    }
    info
}

/// Pure policy: Developer ID builds fail closed, ad-hoc builds warn.
pub fn evaluate(expected_team: Option<&str>, strict_verify_ok: bool, info: &SignInfo) -> Verdict {
    match expected_team {
        Some(team) => {
            if !strict_verify_ok {
                Verdict::Reject("系统防火墙助手签名校验失败（文件可能已被修改）".to_string())
            } else if info.adhoc || !info.developer_id {
                Verdict::Reject("系统防火墙助手不是 Developer ID 签名，已拒绝安装".to_string())
            } else if info.team_id.as_deref() != Some(team) {
                Verdict::Reject("系统防火墙助手的签名团队与本版本不一致，已拒绝安装".to_string())
            } else {
                Verdict::Trusted
            }
        }
        None if !strict_verify_ok => Verdict::Reject("系统防火墙助手完整性校验失败".into()),
        None if info.developer_id && !info.adhoc => Verdict::Trusted,
        None => Verdict::AdhocWarn(
            "本地构建（ad-hoc 签名）：助手完整性已验证，无法确认开发者身份".to_string(),
        ),
    }
}

fn developer_id_requirement(team: &str) -> String {
    format!(
        "anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] \
         and certificate leaf[field.1.2.840.113635.100.6.1.13] \
         and certificate leaf[subject.OU] = \"{}\"",
        team
    )
}

fn inspect(path: &Path, expected_team: Option<&str>) -> (bool, SignInfo) {
    let mut verify = Command::new(CODESIGN);
    verify.args(["--verify", "--strict"]);
    if let Some(team) = expected_team {
        verify.args(["-R", &developer_id_requirement(team)]);
    }
    let strict_ok = verify
        .arg(path)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let info = Command::new(CODESIGN)
        .args(["-d", "--verbose=2"])
        .arg(path)
        .output()
        .map(|o| parse_codesign_details(&String::from_utf8_lossy(&o.stderr)))
        .unwrap_or_default();
    (strict_ok, info)
}

/// Verify the freshly installed helper. On rejection the file is removed (fail closed).
pub fn enforce_installed_helper(path: &str) -> Result<(), String> {
    let expected = expected_team_id();
    let (strict_ok, info) = inspect(Path::new(path), expected);
    match evaluate(expected, strict_ok, &info) {
        Verdict::Trusted => Ok(()),
        Verdict::AdhocWarn(msg) => {
            eprintln!("⚠️  {}", msg);
            Ok(())
        }
        Verdict::Reject(msg) => {
            let _ = std::fs::remove_file(path);
            Err(msg)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEV_ID: &str = "Executable=/x\nIdentifier=com.local.claude.shield.core\nAuthority=Developer ID Application: Arlan (ABCDE12345)\nAuthority=Developer ID Certification Authority\nAuthority=Apple Root CA\nTeamIdentifier=ABCDE12345\n";
    const ADHOC: &str = "Executable=/x\nIdentifier=claude-shield-core\nSignature=adhoc\nTeamIdentifier=not set\n";

    #[test]
    fn parses_developer_id_and_adhoc_output() {
        let d = parse_codesign_details(DEV_ID);
        assert!(d.developer_id && !d.adhoc);
        assert_eq!(d.team_id.as_deref(), Some("ABCDE12345"));
        let a = parse_codesign_details(ADHOC);
        assert!(a.adhoc && !a.developer_id && a.team_id.is_none());
    }

    #[test]
    fn developer_id_build_fails_closed() {
        let good = parse_codesign_details(DEV_ID);
        assert_eq!(evaluate(Some("ABCDE12345"), true, &good), Verdict::Trusted);
        assert!(matches!(evaluate(Some("ABCDE12345"), false, &good), Verdict::Reject(_)));
        assert!(matches!(evaluate(Some("ZZZZZ99999"), true, &good), Verdict::Reject(_)));
        let adhoc = parse_codesign_details(ADHOC);
        assert!(matches!(evaluate(Some("ABCDE12345"), true, &adhoc), Verdict::Reject(_)));
        assert!(matches!(evaluate(Some("ABCDE12345"), true, &SignInfo::default()), Verdict::Reject(_)));
    }

    #[test]
    fn adhoc_build_requires_integrity() {
        let adhoc = parse_codesign_details(ADHOC);
        assert!(matches!(evaluate(None, true, &adhoc), Verdict::AdhocWarn(_)));
        assert!(matches!(evaluate(None, false, &SignInfo::default()), Verdict::Reject(_)));
        assert_eq!(evaluate(None, true, &parse_codesign_details(DEV_ID)), Verdict::Trusted);
    }
}
