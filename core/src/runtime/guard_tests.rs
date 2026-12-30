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

#[cfg(unix)]
#[test]
fn desktop_command_is_compatible_and_pins_the_selected_gate_and_space() {
    let home = crate::TestTempPath(std::env::temp_dir().join(format!("cs-launch-args-{}", std::process::id())));
    let mut cfg = ShieldConfig::from_home(home.0.clone());
    cfg.gate_port = 17899;
    let mut profile = active_profile(&cfg);
    for primary in [true, false] {
        profile.is_primary = primary;
        if !primary {
            profile.id = "id-01234567".into();
            profile.cli_config_dir = Some(cfg.config_dir.join("profiles/id-01234567/claude-home").display().to_string());
            cfg.proxy_port = 0;
        }
        let cmd = desktop_command(Path::new("/Applications/Claude.app/Contents/MacOS/Claude"), &cfg, &profile);
        let args: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
        assert!(!args.iter().any(|arg| arg.starts_with("--host-resolver-rules") || arg.starts_with("--remote-debugging")));
        for required in ["--proxy-server=http://127.0.0.1:17899", "--proxy-bypass-list=<-loopback>",
            "--disable-quic", "--dns-prefetch-disable", "--force-webrtc-ip-handling-policy=disable_non_proxied_udp"] {
            assert!(args.contains(&required), "{required}");
        }
        let data = args.iter().find_map(|s| s.strip_prefix("--user-data-dir="));
        assert_eq!(data.map(Path::new), crate::profiles::desktop_user_data_dir(&cfg, &profile).as_deref());
        let env: Vec<_> = cmd.get_envs().filter_map(|(key, val)| Some(format!("{}={}", key.to_str()?, val?.to_str()?))).collect();
        assert!(crate::proc_audit::audit_proxy_env_entries_ports(&env, &[cfg.gate_port]).is_ok());
        assert_eq!(crate::usage_guard::env_value(&env, "CLAUDE_CONFIG_DIR"), profile.cli_config_dir.as_deref());
        assert_eq!(crate::usage_guard::env_value(&env, "NODE_OPTIONS"), Some(PINNED_NODE_OPTIONS));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn desktop_spawn_passes_the_gate_and_space_to_an_isolated_child() {
    use std::os::unix::fs::PermissionsExt;
    let home = crate::TestTempPath(std::env::temp_dir().join(format!("cs-launch-spawn-{}", std::process::id())));
    fs::create_dir_all(&home).unwrap();
    let cfg = ShieldConfig::from_home(home.0.clone());
    let bin = home.join("Desktop Fixture");
    fs::write(&bin, r#"#!/bin/sh
set -eu
[ "$HTTPS_PROXY" = 'http://127.0.0.1:17897' ] || exit 2
[ "$ALL_PROXY" = 'socks5h://127.0.0.1:17897' ] || exit 3
[ "$CLAUDE_CONFIG_DIR" = "$PWD/profiles/id-12345678/claude-home" ] || exit 4
for option in "$@"; do
    case "$option" in
        --host-resolver-rules*|--remote-debugging*) exit 5 ;;
        --proxy-server="$HTTPS_PROXY") proxy=1 ;;
        --user-data-dir="$PWD/profiles/id-12345678/desktop-data") space=1 ;;
    esac
done
[ "${proxy:-0}${space:-0}" = '11' ]
"#).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    let mut profile = active_profile(&cfg);
    profile.id = "id-12345678".into();
    profile.is_primary = false;
    profile.cli_config_dir = Some(cfg.config_dir.join("profiles/id-12345678/claude-home").display().to_string());
    let mut cmd = desktop_command(&bin, &cfg, &profile);
    cmd.current_dir(&cfg.config_dir).env("PWD", &cfg.config_dir);
    let mut child = crate::macos_spawn::spawn_disclaimed(&cmd).unwrap();
    assert_eq!(child.wait().unwrap(), Some(0));
    assert_eq!(child.try_wait().unwrap(), Some(Some(0)));
}

#[cfg(unix)]
#[test]
fn launch_rejects_unknown_or_changed_space_and_never_falls_back_to_primary() {
    let home = crate::TestTempPath(std::env::temp_dir().join(format!("cs-launch-space-{}", std::process::id())));
    let dir = home.join(".config/claude-guard");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("expected_ip"), "192.0.2.1").unwrap();
    let cfg = ShieldConfig::from_home(home.0.clone());
    let launch = |ip, id| launch_desktop_for_space(&cfg, ip, Some(id), || true);
    let ip = Some("192.0.2.1");
    assert!(launch_desktop_for_space(&cfg, ip, Some("primary"), || false).message.contains("超时"));
    let route = crate::space_switch::acquire_route_op_lock(&cfg).unwrap();
    assert!(launch(ip, "primary").message.contains("线路操作"));
    drop(route);
    assert!(launch(None, "primary").message.contains("重新检测"));
    assert!(launch(Some("192.0.2.2"), "primary").message.contains("重新检测"));
    let changed = launch(ip, "id-other");
    assert!(!changed.ok && changed.message.contains("空间已变更"), "{changed:?}");
    let mut store = crate::profiles::load_profiles_strict(&cfg).unwrap();
    store.active_profile_id = "missing".into();
    cfg.write_config_json("profiles.json", &store).unwrap();
    assert!(launch(ip, "primary").message.contains("找不到当前身份空间"));
    store.active_profile_id = "primary".into();
    store.profiles.push(store.profiles[0].clone());
    cfg.write_config_json("profiles.json", &store).unwrap();
    assert!(launch(ip, "primary").message.contains("重复"));
    fs::write(dir.join("profiles.json"), "{").unwrap();
    assert!(launch(ip, "primary").message.contains("损坏"));
    let mut cmd = Command::new("/usr/bin/true");
    for local_only in [false, true] {
        assert!(apply_cli_env(&mut cmd, &cfg, "primary", local_only).is_err());
    }
    assert!(!dir.join("last_launch_ip").exists());
}

#[test]
fn escape_applescript_sanitizes_quotes_and_newlines() {
    assert_eq!(escape_applescript("a\"b\\c\nd\re"), "a'b\\\\c d e");
}
