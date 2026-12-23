#[cfg(test)]
use super::*;

#[test]
fn cli_matching_covers_native_versions_and_avoids_false_positives() {
    let s = |items: &[&str]| items.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
    assert!(is_candidate_cli_comm("/opt/homebrew/bin/claude"));
    assert!(is_candidate_cli_comm("/usr/local/bin/node"));
    assert!(is_candidate_cli_comm("/Users/u/.local/share/claude/versions/2.1.45"));
    assert!(is_candidate_cli_comm(
        "/Users/u/.npm-global/lib/node_modules/@anthropic-ai/claude-code/bin/claude.exe"
    ));
    assert!(!is_candidate_cli_comm("/usr/bin/python3"));
    assert!(!is_candidate_cli_comm("/Users/u/.local/bin/claude-shield-core"));

    assert!(is_genuine_claude_cli_args("claude", &s(&["claude", "--resume"])));
    assert!(is_genuine_claude_cli_args(
        "/Users/u/.local/share/claude/versions/2.1.45",
        &s(&["claude", "--resume"])
    ));
    assert!(is_genuine_claude_cli_args(
        "/Users/u/.npm-global/lib/node_modules/@anthropic-ai/claude-code/bin/claude.exe",
        &s(&["claude", "--resume"])
    ));
    assert!(is_genuine_claude_cli_args(
        "node",
        &s(&["node", "--no-warnings", "/opt/node_modules/@anthropic-ai/claude-code/cli.js", "--resume"])
    ));

    assert!(!is_genuine_claude_cli_args("claude", &s(&["claude", "--version"])));
    assert!(!is_genuine_claude_cli_args("claude", &s(&["claude", "-v"])));
    assert!(!is_genuine_claude_cli_args("claude", &s(&["claude", "--help"])));
    assert!(!is_genuine_claude_cli_args("claude", &s(&["claude", "mcp", "--help"])));
    assert!(!is_genuine_claude_cli_args(
        "node",
        &s(&["node", "/opt/node_modules/@anthropic-ai/claude-code/cli.js", "--version"])
    ));

    assert!(!is_genuine_claude_cli_args(
        "node",
        &s(&["node", "/opt/homebrew/lib/node_modules/npm/bin/npm-cli.js", "install", "-g", "@anthropic-ai/claude-code"])
    ));
    assert!(!is_genuine_claude_cli_args(
        "node",
        &s(&["node", "/Users/u/mcp/server.js", "--cwd", "/Users/u/Library/Application Support/Claude/claude-code/2.1.331"])
    ));
    assert!(!is_genuine_claude_cli_args(
        "node",
        &s(&["node", "-e", "console.log('@anthropic-ai/claude-code')"])
    ));
    assert!(!is_genuine_claude_cli_args(
        "claude",
        &s(&["claude-shield-core", "exec-cli"])
    ));
    assert!(is_genuine_claude_cli_args(
        "/opt/homebrew/bin/claude",
        &s(&["claude", "-p", "inspect claude-shield"])
    ));
    let desktop_cc = "/Users/u/Library/Application Support/Claude/claude-code/2.1.331/5cdc/claude.app/Contents/MacOS/claude";
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["ugrep", "-G", "--hidden", "foo"])));
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["bfs", "-S", "dfs", "."])));
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["rg", "--files"])));
    assert!(!is_genuine_claude_cli_args(
        "/Users/u/.local/share/claude/versions/2.1.331",
        &s(&["ugrep", "-iE", "EX-99"])
    ));
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["claude", "--ripgrep", "--files"])));
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["claude", "--chrome-native-host"])));
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["claude", "--claude-in-chrome-mcp"])));
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["claude", "--computer-use-mcp"])));
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["claude", "--bg-pty-host"])));
    assert!(is_genuine_claude_cli_args(
        desktop_cc,
        &s(&[desktop_cc, "--output-format", "stream-json"])
    ));
}

#[cfg(unix)]
#[test]
fn desktop_binary_skips_incomplete_vault_and_prefers_it_once_ready() {
    use std::os::unix::fs::PermissionsExt;
    let home = crate::TestTempPath(std::env::temp_dir().join(format!("cs-launch-bin-{}", std::process::id())));
    let cfg = ShieldConfig::from_home(home.0.clone());
    let vault = home.join(".local/apps/Claude.app/Contents/MacOS/Claude");
    let exposed = home.join("Applications/Claude.app/Contents/MacOS/Claude");
    for bin in [&vault, &exposed] {
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        fs::write(bin, b"fixture").unwrap();
        fs::set_permissions(bin, fs::Permissions::from_mode(0o600)).unwrap();
    }
    assert!(desktop_binary(&cfg).is_err());
    fs::set_permissions(&exposed, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(desktop_binary(&cfg).unwrap(), exposed);
    fs::set_permissions(&vault, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(desktop_binary(&cfg).unwrap(), vault);
}

#[test]
fn escape_applescript_sanitizes_quotes_and_newlines() {
    assert_eq!(escape_applescript("a\"b\\c\nd\re"), "a'b\\\\c d e");
}
