use claude_shield_core::config::ShieldConfig;
use claude_shield_core::profiles::{load_profiles, upsert_profile, ProfileUpsertInput};
use claude_shield_core::space_purify::PurifyOptions;
use claude_shield_core::space_purify_exec::execute_space_purify;
#[cfg(unix)] use claude_shield_core::{space_purify::load_pending_webkit_purges,space_purify_exec::dispatch_ffi};
use std::fs;
#[cfg(unix)] use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(unix)] extern "C" {
    #[link_name = "geteuid"]
    fn libc_geteuid() -> u32;
}

fn temp_cfg(tag: &str) -> ShieldConfig {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let home = std::env::temp_dir().join(format!("cs-purify-int-{}-{}", tag, nanos));
    fs::create_dir_all(home.join(".config/claude-guard")).unwrap();
    let mut cfg = ShieldConfig::from_home(home);
    cfg.expected_ip = "45.77.88.99".to_string();
    cfg.proxy_port = 7897;
    cfg.target_tz = "America/Los_Angeles".to_string();
    cfg
}

#[test]
#[cfg(unix)] fn purify_preserves_engineering_assets_defeats_symlink_escape_and_rotates_uuid() {
    let cfg = temp_cfg("full");

    // External user repo that must NEVER be touched even if symlinked inside Desktop cache
    let precious_repo = cfg.home_dir.join("precious-user-code");
    fs::create_dir_all(&precious_repo).unwrap();
    fs::write(precious_repo.join("main.rs"), "fn main() {}").unwrap();

    let desk = cfg.home_dir.join("Library/Application Support/Claude");
    fs::create_dir_all(desk.join("Network")).unwrap();
    fs::write(desk.join("Network/Cookies"), vec![9u8; 2048]).unwrap();
    symlink(&precious_repo, desk.join("escape-link")).unwrap();

    // Dirty CLI + valuable CLAUDE.md / skills / commands
    fs::write(
        cfg.home_dir.join(".claude.json"),
        r#"{"userID":"old-banned-id","oauthAccount":{"emailAddress":"old@example.com"}}"#,
    )
    .unwrap();
    let cli_dir = cfg.home_dir.join(".claude");
    fs::create_dir_all(cli_dir.join("skills/deploy")).unwrap();
    fs::create_dir_all(cli_dir.join("commands")).unwrap();
    fs::create_dir_all(cli_dir.join("statsig")).unwrap();
    fs::write(cli_dir.join("CLAUDE.md"), "# Precious Instructions").unwrap();
    fs::write(cli_dir.join("skills/deploy/SKILL.md"), "# Keep Skill").unwrap();
    fs::write(cli_dir.join("commands/ship.md"), "# Keep Cmd").unwrap();
    fs::write(cli_dir.join(".credentials.json"), r#"{"token":"old"}"#).unwrap();
    fs::write(cli_dir.join("statsig/state.json"), r#"{"id":"x"}"#).unwrap();

    // Aegis session + history + bookmark
    let aegis_prof = cfg.home_dir.join("Library/Application Support/Aegis/profiles/primary");
    fs::create_dir_all(&aegis_prof).unwrap();
    fs::write(aegis_prof.join("session.json"), r#"[["https://claude.ai/chat/old"]]"#).unwrap();
    fs::write(
        aegis_prof.join("store.json"),
        r#"{"searchEngine":"google","favorites":[],"bookmarks":[{"url":"https://docs.claude.com","title":"Docs","addedAt":0}],"history":[{"url":"https://claude.ai","title":"Claude","visitCount":5,"lastVisited":0}]}"#,
    )
    .unwrap();

    let report = execute_space_purify(&cfg, &PurifyOptions::default());
    assert!(report.ok);
    assert!(report.verified_clean);
    assert!(report.before_score >= 50);
    assert_eq!(report.after_score, 0);
    assert_ne!(report.old_store_uuid, report.new_store_uuid);

    // External repo is 100% untouched despite symlink inside deleted folder
    assert_eq!(fs::read_to_string(precious_repo.join("main.rs")).unwrap(), "fn main() {}");
    // Identity artifacts are completely gone
    assert!(!cfg.home_dir.join(".claude.json").exists());
    assert!(!cli_dir.join(".credentials.json").exists());
    assert!(!cli_dir.join("statsig").exists());
    assert!(!desk.exists());
    assert!(!aegis_prof.join("session.json").exists());
    // Engineering assets & bookmarks preserved byte-for-byte
    assert_eq!(fs::read_to_string(cli_dir.join("CLAUDE.md")).unwrap(), "# Precious Instructions");
    assert_eq!(fs::read_to_string(cli_dir.join("skills/deploy/SKILL.md")).unwrap(), "# Keep Skill");
    assert_eq!(fs::read_to_string(cli_dir.join("commands/ship.md")).unwrap(), "# Keep Cmd");
    let aegis_store: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(aegis_prof.join("store.json")).unwrap()).unwrap();
    assert_eq!(aegis_store["history"].as_array().unwrap().len(), 0);
    assert_eq!(aegis_store["bookmarks"].as_array().unwrap().len(), 1);
    // Old UUID queued for WebKit container purge, then drained via dispatch_ffi ack
    assert!(load_pending_webkit_purges(&cfg).contains(&report.old_store_uuid));
    let remaining_json = dispatch_ffi(&cfg, "webkit_queue", [Some(&report.old_store_uuid), None, None]).unwrap();
    assert_eq!(remaining_json, "[]");

    let _ = fs::remove_dir_all(&cfg.home_dir);
}

#[test]
#[cfg(unix)] fn purify_never_fakes_clean_when_deletion_fails() {
    let cfg = temp_cfg("readonly");
    let locked_dir = cfg.home_dir.join(".claude");
    fs::create_dir_all(&locked_dir).unwrap();
    fs::write(locked_dir.join(".credentials.json"), r#"{"token":"stuck"}"#).unwrap();
    let _ = fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o555));

    let report = execute_space_purify(
        &cfg,
        &PurifyOptions {
            profile_id: String::new(),
            preserve_cli_assets: false,
            preserve_aegis_bookmarks: true,
        },
    );
    let _ = fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o755));
    if unsafe { libc_geteuid() } != 0 {
        assert!(!report.verified_clean);
        assert!(!report.residuals.is_empty());
    }
    let _ = fs::remove_dir_all(&cfg.home_dir);
}

#[test]
fn purify_isolated_space_never_touches_primary_or_sibling() {
    let cfg = temp_cfg("iso");
    let _ = load_profiles(&cfg);
    let created = upsert_profile(
        &cfg,
        ProfileUpsertInput {
            id: None,
            name: "工作副号".to_string(),
            color: "indigo".to_string(),
            expected_ip: "45.77.100.200".to_string(),
            proxy_port: 7897,
            target_tz: "Asia/Tokyo".to_string(),
            mihomo_group: None,
            mihomo_node: None,
        },
    );
    assert!(created.ok);
    let space_b = created
        .store
        .profiles
        .iter()
        .find(|p| !p.is_primary)
        .cloned()
        .unwrap();

    // Populate primary space files that must remain untouched
    fs::write(cfg.home_dir.join(".claude.json"), r#"{"userID":"primary-user"}"#).unwrap();
    let primary_desk = cfg.home_dir.join("Library/Application Support/Claude");
    fs::create_dir_all(&primary_desk).unwrap();
    fs::write(primary_desk.join("Cookies"), b"primary-cookie").unwrap();

    // Populate Space B isolated desktop + cli files
    let b_desk = cfg.config_dir.join("profiles").join(&space_b.id).join("desktop-data");
    let b_cli = PathBuf::from(space_b.cli_config_dir.as_deref().unwrap());
    fs::create_dir_all(b_desk.join("Network")).unwrap();
    fs::write(b_desk.join("Network/Cookies"), b"space-b-cookie").unwrap();
    fs::create_dir_all(&b_cli).unwrap();
    fs::write(b_cli.join(".credentials.json"), r#"{"token":"b-secret"}"#).unwrap();

    let report = execute_space_purify(
        &cfg,
        &PurifyOptions {
            profile_id: space_b.id.clone(),
            preserve_cli_assets: true,
            preserve_aegis_bookmarks: true,
        },
    );
    assert!(report.verified_clean);
    assert!(!b_desk.exists());
    assert!(!b_cli.join(".credentials.json").exists());
    assert_eq!(
        fs::read_to_string(cfg.home_dir.join(".claude.json")).unwrap(),
        r#"{"userID":"primary-user"}"#
    );
    assert_eq!(fs::read(primary_desk.join("Cookies")).unwrap(), b"primary-cookie");
    let _ = fs::remove_dir_all(&cfg.home_dir);
}

#[test]
fn purify_cleans_secret_settings_json_and_rehardens_clean_sandbox_without_false_positive() {
    let cfg = temp_cfg("settings");
    let cli_dir = cfg.home_dir.join(".claude");
    fs::create_dir_all(&cli_dir).unwrap();
    fs::write(
        cli_dir.join("settings.json"),
        r#"{"sandbox":{"enabled":true},"env":{"ANTHROPIC_API_KEY":"sk-ant-old-leaked-key"}}"#,
    )
    .unwrap();

    let before = claude_shield_core::space_purify_scan::scan_space_traces(&cfg, None);
    assert!(before.tier1_items >= 1);

    let report = execute_space_purify(&cfg, &PurifyOptions::default());
    assert!(report.verified_clean, "re-hardened clean settings.json must not count as dirty trace");
    assert_eq!(report.after_score, 0);

    let hardened: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(cli_dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!(hardened.pointer("/sandbox/enabled").and_then(|v| v.as_bool()), Some(true));
    assert!(hardened.pointer("/env/ANTHROPIC_API_KEY").is_none());
    let _ = fs::remove_dir_all(&cfg.home_dir);
}
