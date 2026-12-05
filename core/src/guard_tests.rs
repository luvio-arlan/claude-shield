//! Guard test suite (split from `guard.rs` to keep the module under the line ratchet).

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

    // Offline local metadata probes must NEVER trigger kill-switch false positives
    assert!(!is_genuine_claude_cli_args("claude", &s(&["claude", "--version"])));
    assert!(!is_genuine_claude_cli_args("claude", &s(&["claude", "-v"])));
    assert!(!is_genuine_claude_cli_args("claude", &s(&["claude", "--help"])));
    assert!(!is_genuine_claude_cli_args("claude", &s(&["claude", "mcp", "--help"])));
    assert!(!is_genuine_claude_cli_args(
        "node",
        &s(&["node", "/opt/node_modules/@anthropic-ai/claude-code/cli.js", "--version"])
    ));

    // Non-Claude node/bun commands mentioning @anthropic-ai/claude-code or /claude-code/ must NEVER match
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
    // Prompt mentioning claude-shield on a real claude process still counts as real CLI
    assert!(is_genuine_claude_cli_args(
        "/opt/homebrew/bin/claude",
        &s(&["claude", "-p", "inspect claude-shield"])
    ));
    // Embedded BusyBox-style ARGV0 utility applets (ugrep/bfs/rg) must NEVER trigger false kills
    let desktop_cc = "/Users/u/Library/Application Support/Claude/claude-code/2.1.331/5cdc/claude.app/Contents/MacOS/claude";
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["ugrep", "-G", "--hidden", "foo"])));
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["bfs", "-S", "dfs", "."])));
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["rg", "--files"])));
    assert!(!is_genuine_claude_cli_args(
        "/Users/u/.local/share/claude/versions/2.1.331",
        &s(&["ugrep", "-iE", "EX-99"])
    ));
    // Local-only helper/bridge flags must NEVER trigger false kills
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["claude", "--ripgrep", "--files"])));
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["claude", "--chrome-native-host"])));
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["claude", "--claude-in-chrome-mcp"])));
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["claude", "--computer-use-mcp"])));
    assert!(!is_genuine_claude_cli_args(desktop_cc, &s(&["claude", "--bg-pty-host"])));
    // Real Desktop-spawned Claude Code session with full executable argv[0] still matches
    assert!(is_genuine_claude_cli_args(
        desktop_cc,
        &s(&[desktop_cc, "--output-format", "stream-json"])
    ));
}

#[test]
fn escape_applescript_sanitizes_quotes_and_newlines() {
    assert_eq!(escape_applescript("a\"b\\c\nd\re"), "a'b\\\\c d e");
}
