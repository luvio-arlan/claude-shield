#[cfg(test)]
use super::*;

fn v(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|s| s.to_string()).collect()
}

#[test]
fn headless_detection_covers_print_flag_and_sdk_entrypoint() {
    let env = v(&["HOME=/Users/x"]);
    assert!(is_headless_invocation(&v(&["claude", "-p", "hi"]), &env));
    assert!(is_headless_invocation(&v(&["claude", "--model", "opus", "--print", "hi"]), &env));
    assert!(is_headless_invocation(&v(&["claude"]), &v(&["CLAUDE_CODE_ENTRYPOINT=sdk-cli"])));
    assert!(is_headless_invocation(&v(&["claude"]), &v(&["CLAUDE_CODE_ENTRYPOINT=sdk-ts"])));
    assert!(!is_headless_invocation(&v(&["claude"]), &env));
    assert!(!is_headless_invocation(
        &v(&["claude", "--output-format", "stream-json", "--input-format", "stream-json"]),
        &v(&["CLAUDE_CODE_ENTRYPOINT=claude-desktop"])
    ));
    assert!(!is_headless_invocation(&v(&["claude", "--", "-p"]), &env));
    assert!(!is_headless_invocation(&v(&["-p"]), &env));
}

#[test]
fn api_key_or_cloud_billing_is_never_flagged() {
    let args = v(&["claude", "-p", "x"]);
    assert!(is_subscription_headless(&args, &v(&["PATH=/bin"])));
    assert!(!is_subscription_headless(&args, &v(&["ANTHROPIC_API_KEY=sk-ant-api03-x"])));
    assert!(!is_subscription_headless(&args, &v(&["CLAUDE_CODE_USE_BEDROCK=1"])));
    assert!(is_subscription_headless(&args, &v(&["ANTHROPIC_API_KEY="])));
}

#[test]
fn ancestors_split_into_people_desktop_and_drivers() {
    assert_eq!(classify_ancestor("/bin/zsh", None), Ancestor::Transparent);
    assert_eq!(classify_ancestor("/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal", None), Ancestor::Human);
    assert_eq!(classify_ancestor("/Applications/iTerm.app/Contents/MacOS/iTerm2", None), Ancestor::Human);
    assert_eq!(classify_ancestor("/Applications/iTerm.app/Contents/MacOS/iTermServer-3.5.0", None), Ancestor::Human);
    assert_eq!(classify_ancestor("/opt/homebrew/bin/tmux", None), Ancestor::Human);
    assert_eq!(classify_ancestor("/usr/bin/screen", None), Ancestor::Human);
    assert_eq!(
        classify_ancestor("/Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper (Plugin).app/Contents/MacOS/Code Helper (Plugin)", None),
        Ancestor::Human
    );
    assert_eq!(classify_ancestor("/Users/x/.local/apps/Claude.app/Contents/Helpers/disclaimer", None), Ancestor::ClaudeDesktop);
    assert_eq!(classify_ancestor("/opt/homebrew/bin/gemini", None), Ancestor::Driver("Gemini".into()));
    assert_eq!(classify_ancestor("/usr/bin/python3", None), Ancestor::Driver("Python 脚本".into()));
    assert_eq!(classify_ancestor("/Users/x/.local/bin/claude", None), Ancestor::Driver("另一个 Claude 会话".into()));
    assert_eq!(classify_ancestor("/opt/homebrew/bin/node", Some(&v(&["node", "/usr/local/bin/npx", "claude"]))), Ancestor::Transparent);
    assert_eq!(classify_ancestor("/opt/homebrew/bin/node", Some(&v(&["node", "/tmp/agent.js"]))), Ancestor::Driver("Node 脚本".into()));
}

#[test]
fn windows_ancestors_distinguish_wrappers_apps_and_drivers() {
    use Ancestor::*;
    for (path, expected) in [
        (r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", Transparent),
        (r"C:\Users\u\AppData\Local\AnthropicClaude\claude.exe", ClaudeDesktop),
        (r"C:\Apps\WindowsTerminal.exe", Human),
        (r"C:\Apps\Antigravity\Antigravity Helper.exe", Human),
        (r"C:\Apps\Antigravity\Antigravity.exe", Driver("Antigravity".into())),
        (r"C:\Python\python.exe", Driver("Python 脚本".into())),
        (r"C:\Tools\opencode-cli.exe", Driver("OpenCode".into())),
        (r"C:\Windows\System32\svchost.exe", Driver("后台任务".into())),
    ] {
        assert_eq!(classify_ancestor(path, None), expected, "{path}");
    }
}

#[test]
fn api_billed_settings_json_recognizes_keys_and_cloud() {
    assert!(is_api_billed_settings_json(r#"{"apiKeyHelper":"/usr/bin/get-key"}"#));
    assert!(is_api_billed_settings_json(r#"{"env":{"ANTHROPIC_API_KEY":"sk-ant-x"}}"#));
    assert!(is_api_billed_settings_json(r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"tok"}}"#));
    assert!(is_api_billed_settings_json(r#"{"env":{"CLAUDE_CODE_USE_BEDROCK":true}}"#));
    assert!(is_api_billed_settings_json(r#"{"env":{"CLAUDE_CODE_USE_VERTEX":1}}"#));
    assert!(is_api_billed_settings_json(r#"{"env":{"CLAUDE_CODE_USE_FOUNDRY":"1"}}"#));
    assert!(!is_api_billed_settings_json(r#"{"apiKeyHelper":"","env":{"ANTHROPIC_API_KEY":""}}"#));
    assert!(!is_api_billed_settings_json(r#"{"env":{"CLAUDE_CODE_USE_BEDROCK":false}}"#));
    assert!(!is_api_billed_settings_json("not json"));
}

#[test]
fn api_billed_config_dir_reads_settings_files() {
    let dir = crate::TestTempPath(std::env::temp_dir().join(format!("cs-api-{}-{}", std::process::id(), crate::shield_events::now_ts())));
    fs::create_dir_all(&dir).expect("create temp config dir");
    assert!(!is_api_billed_in_config_dir(&dir));
    fs::write(dir.join("settings.local.json"), r#"{"env":{"ANTHROPIC_API_KEY":"sk-ant"}}"#)
        .expect("write settings.local.json");
    assert!(is_api_billed_in_config_dir(&dir));
}

#[test]
fn strict_cli_accepts_only_on_or_off() {
    let cfg = ShieldConfig::from_home(std::env::temp_dir().join(format!("cs-strict-{}-{}", std::process::id(), crate::shield_events::now_ts())));
    for bad in [&["strict"][..], &["strict", "onn"], &["strict", "1"]] {
        assert_eq!(cli(&cfg, &v(bad))["ok"], serde_json::Value::Bool(false));
    }
    assert!(!cfg.config_dir.exists(), "invalid arguments must not write the setting");
}

#[test]
fn ancestor_fixes_cover_ide_terminals_and_js_drivers() {
    use Ancestor::*;
    assert_eq!(
        classify_ancestor("/Applications/Antigravity.app/Contents/Resources/bin/language_server", None),
        Driver("Antigravity".into())
    );
    assert_eq!(
        classify_ancestor("/Applications/Antigravity.app/Contents/MacOS/Antigravity Helper", None),
        Human
    );
    assert_eq!(classify_ancestor("/usr/local/bin/opencode-cli", None), Driver("OpenCode".into()));
    assert_eq!(
        classify_ancestor("/opt/homebrew/bin/node", Some(&v(&["node", "/x/@anthropic-ai/claude-code/cli.js"]))),
        Driver("另一个 Claude 会话".into())
    );
    assert_eq!(
        classify_ancestor("/Users/x/.local/share/claude/versions/2.0.1/claude", None),
        Driver("另一个 Claude 会话".into())
    );
    assert_eq!(
        classify_ancestor("/opt/homebrew/bin/node", Some(&v(&["node", "/usr/local/bin/gemini"]))),
        Driver("Gemini".into())
    );
    assert_eq!(classify_ancestor("/opt/homebrew/bin/node", Some(&v(&["node", "npx", "claude"]))), Transparent);
}

#[test]
fn driver_decision_stops_at_first_decisive_ancestor() {
    use Ancestor::*;
    assert_eq!(decide_driver(&[Transparent, Human]), None);
    assert_eq!(decide_driver(&[ClaudeDesktop]), None);
    assert_eq!(decide_driver(&[Transparent, Driver("Gemini".into())]), Some("Gemini".into()));
    assert_eq!(
        decide_driver(&[Transparent, Driver("另一个 Claude 会话".into()), ClaudeDesktop]),
        Some("另一个 Claude 会话".into())
    );
    assert_eq!(decide_driver(&[Transparent, Driver("后台任务".into())]), Some("后台任务".into()));
    assert_eq!(decide_driver(&[Transparent]), None);
    assert_eq!(decide_driver(&[]), None);
}

#[test]
fn findings_use_plain_copy_and_count_other_sessions() {
    let f = orchestrated_finding("4242", "Gemini", 3);
    assert_eq!(f.kind, KIND_ORCHESTRATED);
    assert_eq!(f.pids, vec!["4242".to_string()]);
    assert!(f.detail.contains("同时还有 2 个 Claude 会话"), "{}", f.detail);
    assert!(f.detail.contains("由 Gemini 启动") && f.title.starts_with("Gemini 正在"), "{}", f.detail);
    assert!(orchestrated_finding("1", "Python 脚本", 1).detail.contains("由 Python 脚本启动"));
    assert!(!orchestrated_finding("1", "Gemini", 1).detail.contains("同时还有"));
    assert!(burst_finding(729_000).detail.contains("输出约 73 万 token"));
    for s in [&f.title, &f.detail] {
        assert!(!s.contains('!') && !s.contains('！'), "no bang copy: {s}");
        assert!(!s.contains("保证"), "never promise safety: {s}");
    }
}

#[test]
fn warmup_period_tightens_output_cache_and_turn_thresholds() {
    let moderate_new = HourlyUsageStats {
        output_tokens: 180_000,
        cache_tokens: 5_000_000,
        turns: 60,
    };
    // Established account is fine at 18w/h; freshly purified Day-0 account gets a warmup warning.
    assert!(check_burst_usage(moderate_new, None).is_none());
    let w = check_burst_usage(moderate_new, Some(0)).expect("warmup output burst");
    assert!(w.title.contains("新环境观察期"));
    assert!(w.title.contains("净尘后首小时"));
    assert!(w.detail.contains("72 小时"));
    assert!(!w.title.contains('!') && !w.detail.contains('！'));

    // Cache storm or rapid autonomous turns also trip warmup alert even when output < 15w.
    let cache_storm = HourlyUsageStats {
        output_tokens: 40_000,
        cache_tokens: 30_000_000,
        turns: 80,
    };
    assert!(check_burst_usage(cache_storm, None).is_none());
    let wc = check_burst_usage(cache_storm, Some(6)).expect("warmup cache storm");
    assert!(wc.detail.contains("3000 万缓存读写"));

    let turn_storm = HourlyUsageStats {
        output_tokens: 50_000,
        cache_tokens: 1_000_000,
        turns: 160,
    };
    assert!(check_burst_usage(turn_storm, None).is_none());
    assert!(check_burst_usage(turn_storm, Some(12)).is_some());

    // Established account trips at 6000w cache or 350 turns.
    assert!(check_burst_usage(
        HourlyUsageStats { output_tokens: 100_000, cache_tokens: 65_000_000, turns: 120 },
        None
    )
    .is_some());
}

#[test]
fn usage_lines_parse_output_and_cache_tokens() {
    let line = br#"{"type":"assistant","timestamp":"2026-12-04T14:50:01.082Z","message":{"id":"msg_1","usage":{"input_tokens":2,"cache_read_input_tokens":150000,"cache_creation_input_tokens":20000,"output_tokens":1832}}}"#;
    let (id, ts, t, cache) = parse_usage_line(line).expect("parse");
    assert_eq!((id.as_str(), t, cache), ("msg_1", 1832, 170_000));
    assert_eq!(ts, 1_796_395_801);
    assert!(parse_usage_line(br#"{"type":"user","message":{"content":"output_tokens"}}"#).is_none());
    assert!(parse_usage_line(b"not json \"output_tokens\"").is_none());
    assert!(parse_usage_line(b"").is_none());
}

#[test]
fn usage_only_counts_unambiguous_assistant_metadata() {
    let parse = |message: &str| {
        parse_usage_line(format!(
            r#"{{"type":"assistant","timestamp":"2026-12-04T14:50:01.082Z","message":{message}}}"#
        ).as_bytes())
    };
    let entry = r#"{"content":[{"text":"private","output_tokens":500}],"id":"m\u0031","usage":{"output_tokens":7,"cache_read_input_tokens":"invalid","cache_creation_input_tokens":3}}"#;
    assert_eq!(parse(entry), Some(("m1".into(), 1_796_395_801, 7, 3)));
    assert_eq!(parse(r#"{"id":"m","usage":{"output_tokens":1,"cache_read_input_tokens":18446744073709551615,"cache_creation_input_tokens":20}}"#).unwrap().3, u64::MAX);
    for message in [
        r#"["m",{"output_tokens":7}]"#,
        r#"{"id":"m","content":{"output_tokens":9},"usage":[7,0,0]}"#,
        r#"{"id":"m","usage":{"output_tokens":-1}}"#,
        r#"{"id":"m","usage":{"output_tokens":9,"output_tokens":1}}"#,
    ] {
        assert_eq!(parse(message), None);
    }
}

#[test]
fn hourly_scan_is_incremental_deduplicated_and_windowed() {
    let root = crate::TestTempPath(std::env::temp_dir().join(format!("cs-usage-{}-{}", std::process::id(), crate::shield_events::now_ts())));
    let proj = root.join("-Users-x-proj");
    fs::create_dir_all(&proj).expect("create project dir");
    let now = crate::shield_events::now_ts();
    let iso = |ts: i64| {
        jiff::Timestamp::from_second(ts)
            .expect("valid unix timestamp")
            .to_string()
    };
    let line = |id: &str, ts: i64, t: u64, c: u64| {
        format!(
            r#"{{"type":"assistant","timestamp":"{}","message":{{"id":"{}","usage":{{"output_tokens":{},"cache_read_input_tokens":{}}}}}}}"#,
            iso(ts),
            id,
            t,
            c
        )
    };
    let file = proj.join("s.jsonl");
    let body = format!(
        "{}\n{}\n{}\n{}\n",
        line("a", now - 60, 500, 10_000),
        line("a", now - 60, 500, 10_000),
        line("old", now - 7200, 9_000, 50_000),
        line("future", now + 600, 50_000, 50_000)
    );
    fs::write(&file, body).expect("write initial usage jsonl");
    let mut st = BurstState { root: root.0.clone(), ..BurstState::default() };
    assert_eq!(
        scan_projects(&mut st, &root, now),
        Some(HourlyUsageStats { output_tokens: 500, cache_tokens: 10_000, turns: 1 })
    );
    let mut f = fs::OpenOptions::new().append(true).open(&file).expect("open jsonl for append");
    use std::io::Write;
    write!(f, "{}\n{{\"type\":\"assist", line("b", now - 10, 700, 25_000)).expect("append usage line");
    f.flush().expect("flush appended usage line");
    assert_eq!(
        scan_projects(&mut st, &root, now),
        Some(HourlyUsageStats { output_tokens: 1200, cache_tokens: 35_000, turns: 2 })
    );
    assert_eq!(scan_projects(&mut BurstState::default(), &root.join("missing"), now), None);
}

#[test]
fn usage_report_serde_handles_legacy_and_structured_hourly_fields() {
    let legacy: UsageReport = serde_json::from_str(
        r#"{"strict":false,"findings":[],"hourly_output_tokens":200000,"concurrent_sessions":2}"#,
    )
    .expect("legacy UsageReport without cache/turns fields must still deserialize");
    assert_eq!(legacy.hourly_output_tokens, Some(200_000));
    assert_eq!(legacy.hourly_cache_tokens, None);
    assert_eq!(legacy.hourly_turns, None);
    assert_eq!(legacy.warmup_elapsed_hours, None);

    let full = UsageReport {
        strict: true,
        findings: vec![],
        hourly_output_tokens: Some(200_000),
        hourly_cache_tokens: Some(64_470_000),
        hourly_turns: Some(269),
        warmup_elapsed_hours: Some(6),
        concurrent_sessions: 4,
    };
    let json = serde_json::to_string(&full).expect("serialize full UsageReport");
    let roundtrip: UsageReport = serde_json::from_str(&json).expect("deserialize roundtrip UsageReport");
    assert_eq!(roundtrip, full);
}
