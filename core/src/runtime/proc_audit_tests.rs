#[cfg(test)]
use super::*;

fn build_procargs2_blob(exec_path: &str, args: &[&str], envp: &[&str], pad_zeros: usize) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&(args.len() as i32).to_ne_bytes());
    buf.extend_from_slice(exec_path.as_bytes());
    buf.push(0);
    buf.extend(std::iter::repeat_n(0u8, pad_zeros));
    for a in args {
        buf.extend_from_slice(a.as_bytes());
        buf.push(0);
    }
    for e in envp {
        buf.extend_from_slice(e.as_bytes());
        buf.push(0);
    }
    buf.push(0);
    buf
}

fn envs(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|s| (*s).to_string()).collect()
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "claude-shield-proc-audit-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn parse_procargs2_extracts_args_and_env_with_padding() {
    let blob = build_procargs2_blob(
        "/opt/homebrew/bin/node",
        &["node", "/opt/node_modules/@anthropic-ai/claude-code/cli.js", "--resume"],
        &[
            "PATH=/usr/bin",
            "HTTP_PROXY=http://127.0.0.1:7897",
            "HTTPS_PROXY=http://127.0.0.1:7897",
            "NO_PROXY=localhost,127.0.0.1,::1",
            "TZ=America/Los_Angeles",
        ],
        3,
    );
    let (args, envp) = parse_procargs2(&blob).expect("parse valid procargs2");
    assert_eq!(args.len(), 3);
    assert_eq!(args[0], "node");
    assert_eq!(args[2], "--resume");
    assert_eq!(envp.len(), 5);
    assert!(has_expected_proxy_env_entries(&envp, 7897));
    assert!(!has_expected_proxy_env_entries(&envp, 7890));
}

#[test]
fn proxy_env_audit_requires_both_http_and_https_and_rejects_bypass_or_empty() {
    assert!(!has_expected_proxy_env_entries(&envs(&["HTTP_PROXY=http://127.0.0.1:7897"]), 7897));
    assert!(!has_expected_proxy_env_entries(&[], 7897));
    assert!(!has_expected_proxy_env_entries(&envs(&["HTTP_PROXY=http://127.0.0.1:7897", "HTTPS_PROXY=http://127.0.0.1:7897", "NO_PROXY=*"]), 7897));
    assert!(!has_expected_proxy_env_entries(&envs(&["HTTP_PROXY=http://127.0.0.1:7897", "HTTPS_PROXY=http://127.0.0.1:7897", "no_proxy=localhost,api.anthropic.com"]), 7897));
    assert!(has_expected_proxy_env_entries(&envs(&["HTTP_PROXY=http://127.0.0.1:7897/", "HTTPS_PROXY=http://localhost:7897/"]), 7897));
    for (scheme, port) in [("http", 80), ("https", 443)] {
        let url = format!("{scheme}://localhost:{port}/");
        assert!(is_expected_local_proxy_url_ports(&url, &[port]));
        assert!(!is_expected_local_proxy_url_ports(&url, &[7897]));
        assert!(!is_expected_local_proxy_url_ports(&format!("{scheme}://localhost"), &[port]));
    }
    assert!(has_expected_proxy_env_entries(&envs(&["http_proxy=socks5h://127.0.0.1:7897", "https_proxy=socks5h://127.0.0.1:7897"]), 7897));
    assert_eq!(audit_proxy_env_entries(&envs(&["HTTP_PROXY=http://127.0.0.1:7890", "HTTPS_PROXY=http://127.0.0.1:7890"]), 7897), Err("代理端口或地址不匹配"));
    assert_eq!(audit_proxy_env_entries(&envs(&["PATH=/usr/bin"]), 7897), Err("缺少代理环境变量"));
    assert_eq!(audit_proxy_env_entries(&envs(&["HTTP_PROXY=http://127.0.0.1:7897", "HTTPS_PROXY=http://127.0.0.1:7897", "https_proxy=http://127.0.0.1:9999"]), 7897), Err("代理端口或地址不匹配"));
    assert_eq!(audit_proxy_env_entries(&envs(&["HTTP_PROXY=http://127.0.0.1:7897", "HTTPS_PROXY=http://127.0.0.1:7897", "ALL_PROXY=socks5h://127.0.0.1:1080"]), 7897), Err("代理端口或地址不匹配"));
    assert_eq!(audit_proxy_env_entries(&envs(&["HTTP_PROXY=http://127.0.0.1:7897", "HTTPS_PROXY=http://127.0.0.1:7897", "NO_PROXY=localhost,.com"]), 7897), Err("NO_PROXY 放行了 Anthropic 域名"));
    assert!(has_dangerous_no_proxy_env(&envs(&["NO_PROXY=0.0.0.0/0"])));
    assert!(has_dangerous_no_proxy_env(&envs(&["NO_PROXY=*.com"])));
    assert!(has_dangerous_no_proxy_env(&envs(&["NO_PROXY=*.ai"])));
    assert!(has_dangerous_no_proxy_env(&envs(&["NO_PROXY=."])));
    assert_eq!(audit_proxy_env_entries(&envs(&["HTTP_PROXY=socks5://127.0.0.1:7897", "HTTPS_PROXY=socks5://127.0.0.1:7897"]), 7897), Err("代理端口或地址不匹配"));
    let wide: Vec<u16> = "=C:=C:\\\0Http_Proxy=http://127.0.0.1:17897\0Https_Proxy=http://127.0.0.1:17897\0No_Proxy=localhost\0\0"
        .encode_utf16()
        .collect();
    let parsed = parse_win_env_block(&wide);
    assert_eq!(parsed.len(), 3);
    assert!(has_expected_proxy_env_entries(&parsed, 17897));
    assert!(has_dangerous_no_proxy_env(&envs(&["No_Proxy=localhost,*.anthropic.com"])));
}

#[test]
fn parse_procargs2_skips_nul_padding_between_argv_and_envp() {
    let mut blob = Vec::new();
    blob.extend_from_slice(&2i32.to_ne_bytes());
    blob.extend_from_slice(b"/opt/homebrew/bin/claude\0\0\0");
    blob.extend_from_slice(b"claude\0\0\0\0\0\0\0");
    blob.extend_from_slice(b"HTTP_PROXY=http://127.0.0.1:7897\0");
    blob.extend_from_slice(b"HTTPS_PROXY=http://127.0.0.1:7897\0\0");

    let (args, envp) = parse_procargs2(&blob).expect("parse padded procargs2");
    assert_eq!(args.len(), 2);
    assert_eq!(args[0], "claude");
    assert!(has_expected_proxy_env_entries(&envp, 7897));
}

#[test]
fn parse_procargs2_rejects_malformed_or_truncated_buffers() {
    assert!(parse_procargs2(&[]).is_none());
    assert!(parse_procargs2(&[0, 0]).is_none());
    assert!(parse_procargs2(&0i32.to_ne_bytes()).is_none());
    assert!(parse_procargs2(&(-1i32).to_ne_bytes()).is_none());
    let mut no_nul = 1i32.to_ne_bytes().to_vec();
    no_nul.extend_from_slice(b"/usr/bin/claude");
    assert!(parse_procargs2(&no_nul).is_none());
}

#[test]
fn fixed_path_claude_code_is_a_cli_not_a_desktop_or_helper() {
    let cli = "/profiles/id-test/desktop-data/claude-code-fixed/a/claude.app/Contents/MacOS/claude";
    assert_eq!(embedded_cli_data_dir(cli), Some("/profiles/id-test/desktop-data"));
    assert!(!is_claude_desktop_exec(cli));
    assert!(!is_desktop_bundle_process(cli));
    assert!(crate::guard::is_candidate_cli_comm(cli));
    assert!(crate::guard::is_genuine_claude_cli_args(cli, &envs(&[cli, "--resume"])));
    assert!(is_claude_desktop_exec("/claude-code-fixed/a/Claude.app/Contents/MacOS/Claude"));
}

#[test]
fn desktop_exec_matcher_distinguishes_claude_from_shield() {
    assert!(is_claude_desktop_exec("/Applications/Claude.app/Contents/MacOS/Claude"));
    assert!(is_claude_desktop_exec("/Users/u/.local/apps/Claude.app/Contents/MacOS/Claude"));
    assert!(!is_claude_desktop_exec("/Applications/Claude Shield.app/Contents/MacOS/ClaudeShield"));
    assert!(!is_claude_desktop_exec("/usr/local/bin/claude"));
    let cli = "/Users/test/Library/Application Support/Claude/claude-code/2.1.358/build/claude.app/Contents/MacOS/claude";
    assert!(!is_claude_desktop_exec(cli));
    assert!(!is_desktop_bundle_process(cli));
    assert!(crate::guard::is_candidate_cli_comm(cli));
    assert!(crate::guard::is_genuine_claude_cli_args(cli, &envs(&[cli, "--resume"])));
    assert!(is_desktop_bundle_process("/Applications/Claude.app/Contents/Frameworks/Claude Helper.app/Contents/MacOS/Claude Helper"));
}

#[test]
fn custom_gateway_url_validator_rejects_anthropic_and_malformed_urls() {
    assert!(is_non_anthropic_gateway_url("https://aibase.ai37.net/anthropic-api/anthropic"));
    assert!(is_non_anthropic_gateway_url("http://127.0.0.1:4000/anthropic"));
    assert!(!is_non_anthropic_gateway_url("https://api.anthropic.com"));
    assert!(!is_non_anthropic_gateway_url("https://API.ANTHROPIC.COM.:443/v1"));
    assert!(!is_non_anthropic_gateway_url("https://user@api.anthropic.com/v1"));
    assert!(!is_non_anthropic_gateway_url("https://claude.ai/api"));
    assert!(!is_non_anthropic_gateway_url("https://api.claude.com/v1"));
    assert!(!is_non_anthropic_gateway_url("file:///etc/passwd"));
    assert!(!is_non_anthropic_gateway_url(""));
    assert!(!is_non_anthropic_gateway_url("not-a-url"));
}

#[test]
fn custom_gateway_cli_exemption_enforces_fail_closed_precedence() {
    // 1. Direct envp: custom non-Anthropic base URL + token -> exempt
    assert!(is_custom_gateway_cli_env(&envs(&[
        "ANTHROPIC_BASE_URL=https://aibase.ai37.net/anthropic-api/anthropic",
        "ANTHROPIC_AUTH_TOKEN=tok-company",
    ])));
    // 2. Direct envp: official API key without custom gateway -> NOT exempt (still hits api.anthropic.com)
    assert!(!is_custom_gateway_cli_env(&envs(&[
        "ANTHROPIC_API_KEY=sk-ant-official",
    ])));
    // 3. Direct envp: custom gateway WITHOUT any API token/key -> NOT exempt (could still use OAuth)
    assert!(!is_custom_gateway_cli_env(&envs(&[
        "ANTHROPIC_BASE_URL=https://aibase.ai37.net/anthropic-api/anthropic",
    ])));
    // 4. Direct envp: official Anthropic base URL + token -> NOT exempt
    assert!(!is_custom_gateway_cli_env(&envs(&[
        "ANTHROPIC_BASE_URL=https://api.anthropic.com",
        "ANTHROPIC_AUTH_TOKEN=tok-official",
    ])));
    // 5. Cloud provider (Bedrock / Vertex / Foundry) -> exempt
    assert!(is_custom_gateway_cli_env(&envs(&["CLAUDE_CODE_USE_BEDROCK=1"])));
    assert!(!is_custom_gateway_cli_env(&envs(&["CLAUDE_CODE_USE_BEDROCK=0"])));

    // 6. Isolated CLAUDE_CONFIG_DIR (CC Switch / VS Code setup) -> exempt
    let dir = temp_dir("ccswitch");
    std::fs::write(
        dir.join("settings.json"),
        r#"{"env":{"ANTHROPIC_BASE_URL":"https://aibase.ai37.net/anthropic-api/anthropic","ANTHROPIC_AUTH_TOKEN":"tok-cc"}}"#,
    )
    .expect("write settings");
    let cfg_env = format!("CLAUDE_CONFIG_DIR={}", dir.display());
    assert!(is_custom_gateway_cli_env(&envs(&[&cfg_env])));

    // 7. Process envp overriding ANTHROPIC_BASE_URL back to official Anthropic -> NOT exempt (envp wins)
    assert!(!is_custom_gateway_cli_env(&envs(&[
        &cfg_env,
        "ANTHROPIC_BASE_URL=https://api.anthropic.com",
    ])));
    assert!(!is_custom_gateway_cli_env(&envs(&[
        &cfg_env,
        "ANTHROPIC_BASE_URL=",
    ])));

    // 8. settings.local.json overriding base URL to official Anthropic -> NOT exempt
    std::fs::write(
        dir.join("settings.local.json"),
        r#"{"env":{"ANTHROPIC_BASE_URL":"https://api.anthropic.com"}}"#,
    )
    .expect("write local settings");
    assert!(!is_custom_gateway_cli_env(&envs(&[&cfg_env])));
    let _ = std::fs::remove_file(dir.join("settings.local.json"));

    // 9. Cloud provider disabled explicitly by envp overrides settings.json
    let cloud_dir = temp_dir("cloud");
    std::fs::write(
        cloud_dir.join("settings.json"),
        r#"{"env":{"CLAUDE_CODE_USE_VERTEX":"1"}}"#,
    )
    .expect("write cloud settings");
    let cloud_env = format!("CLAUDE_CONFIG_DIR={}", cloud_dir.display());
    assert!(is_custom_gateway_cli_env(&envs(&[&cloud_env])));
    assert!(!is_custom_gateway_cli_env(&envs(&[&cloud_env, "CLAUDE_CODE_USE_VERTEX=0"])));

    // 10. Default HOME/.claude fallback works when CLAUDE_CONFIG_DIR is absent
    let fake_home = temp_dir("home");
    std::fs::create_dir_all(fake_home.join(".claude")).expect("mkdir .claude");
    std::fs::write(
        fake_home.join(".claude/settings.json"),
        r#"{"apiKeyHelper":"/bin/echo tok","env":{"ANTHROPIC_BASE_URL":"https://gateway.corp.local/anthropic"}}"#,
    )
    .expect("write home settings");
    let home_env = format!("HOME={}", fake_home.display());
    assert!(is_custom_gateway_cli_env(&envs(&[&home_env])));

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&cloud_dir);
    let _ = std::fs::remove_dir_all(&fake_home);
}

#[cfg(target_os = "macos")]
#[test]
fn macos_native_proc_audit_reads_self_process_without_fork() {
    let self_pid = std::process::id() as i32;
    let pids = macos::list_all_pids();
    assert!(pids.contains(&self_pid), "proc_listallpids should contain current test pid");

    let mut path_buf = [0u8; 4096];
    let path = macos::read_pid_path(self_pid, &mut path_buf).expect("proc_pidpath for self");
    assert!(!path.is_empty());

    let mut raw = Vec::new();
    let (args, envp) = macos::read_process_args_and_env(self_pid, &mut raw).expect("KERN_PROCARGS2 for self");
    assert!(!args.is_empty());
    assert!(!envp.is_empty());
}

#[test]
fn v11_hardening_blocks_no_proxy_asn_oauth_empty_override_and_anthropic_ip_gateway() {
    for bad in [
        "NO_PROXY=160.79.104.0/23",
        "NO_PROXY=160.79.104.12",
        "NO_PROXY=2607:6bc0::/48",
        "NO_PROXY=::/0",
        "NO_PROXY=*.google.com",
        "NO_PROXY=accounts.google.com",
    ] {
        assert!(has_dangerous_no_proxy_env(&envs(&[bad])), "expected dangerous: {bad}");
    }
    assert!(!has_dangerous_no_proxy_env(&envs(&["NO_PROXY=localhost,127.0.0.1,::1"])));
    assert!(audit_proxy_env_entries(
        &envs(&["HTTP_PROXY=http://127.0.0.1:7897", "HTTPS_PROXY=http://127.0.0.1:7897", "https_proxy="]),
        7897,
    ).is_err());
    assert!(!is_non_anthropic_gateway_url("https://160.79.104.12/v1"));
    assert!(!is_custom_gateway_cli_env(&envs(&[
        "ANTHROPIC_BASE_URL=https://160.79.104.12/v1",
        "ANTHROPIC_AUTH_TOKEN=tok-fake",
    ])));
}
