#[cfg(test)]
use super::*;
#[cfg(target_os = "macos")]
use crate::profiles::{upsert_profile, ProfileUpsertInput};
use crate::profiles::DEFAULT_PRIMARY_STORE_UUID;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_cfg(tag: &str) -> ShieldConfig {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let home = std::env::temp_dir().join(format!("cs-purify-scan-{}-{}", tag, nanos));
    fs::create_dir_all(home.join(".config/claude-guard")).unwrap();
    let mut cfg = ShieldConfig::from_home(home);
    cfg.expected_ip = "45.77.12.34".to_string();
    cfg.proxy_port = 7897;
    cfg.target_tz = "America/Los_Angeles".to_string();
    cfg
}

#[test]
fn clean_home_scores_zero_and_env_audit_never_leaks_secret_values() {
    let cfg = temp_cfg("clean");
    let report = scan_space_traces(&cfg, None);
    assert_eq!(report.risk_score, 0);
    assert_eq!(report.risk_grade, "clean");
    assert_eq!(report.total_items, 0);

    let secret = "sk-ant-api03-SUPERSECRET-NEVER-LEAK-998877";
    fs::write(
        cfg.home_dir.join(".zshrc"),
        format!("# comment\nexport ANTHROPIC_API_KEY=\"{}\"\n", secret),
    )
    .unwrap();
    #[cfg(unix)]
    {
        fs::create_dir_all(cfg.home_dir.join(".config/fish")).unwrap();
        fs::write(
            cfg.home_dir.join(".config/fish/config.fish"),
            format!("set -gx CLAUDE_CODE_OAUTH_TOKEN {}\n", secret),
        )
        .unwrap();
    }
    #[cfg(windows)]
    {
        fs::create_dir_all(cfg.home_dir.join("Documents/PowerShell")).unwrap();
        fs::write(
            cfg.home_dir.join("Documents/PowerShell/profile.ps1"),
            format!("$env:CLAUDE_CODE_OAUTH_TOKEN = \"{}\"\n", secret),
        )
        .unwrap();
    }
    let report2 = scan_space_traces(&cfg, None);
    assert_eq!(report2.env_warnings.len(), 2);
    assert!(report2
        .env_warnings
        .iter()
        .any(|w| w.var_name == "ANTHROPIC_API_KEY" && w.line_number == 2));
    assert!(report2
        .env_warnings
        .iter()
        .any(|w| w.var_name == "CLAUDE_CODE_OAUTH_TOKEN"));
    let serialized = serde_json::to_string(&report2).unwrap();
    assert!(!serialized.contains(secret));
    let _ = fs::remove_dir_all(&cfg.home_dir);
}

#[test]
fn scanner_detects_desktop_cli_aegis_and_preservable_assets() {
    let cfg = temp_cfg("dirty");
    let desk = desktop_dir_for_profile(&cfg, &active_profile(&cfg)).join("Network");
    fs::create_dir_all(&desk).unwrap();
    fs::write(desk.join("Cookies"), vec![1u8; 4096]).unwrap();

    fs::write(
        cfg.home_dir.join(".claude.json"),
        r#"{"userID":"u-123","oauthAccount":{"emailAddress":"a@b.com"}}"#,
    )
    .unwrap();
    let cli_dir = cfg.home_dir.join(".claude");
    fs::create_dir_all(cli_dir.join("skills/my-skill")).unwrap();
    fs::create_dir_all(cli_dir.join("statsig")).unwrap();
    fs::write(cli_dir.join("CLAUDE.md"), "# keep me").unwrap();
    fs::write(cli_dir.join("skills/my-skill/SKILL.md"), "# skill").unwrap();
    fs::write(cli_dir.join("statsig/cache.json"), "{}").unwrap();

    #[cfg(windows)]
    let webkit = crate::platform::windows::aegis_win::profiles_root(&cfg.home_dir)
        .join(DEFAULT_PRIMARY_STORE_UUID);
    #[cfg(unix)]
    let webkit = cfg
        .home_dir
        .join("Library/WebKit/com.local.claude.shield.aegis/WebsiteDataStore")
        .join(DEFAULT_PRIMARY_STORE_UUID);
    fs::create_dir_all(&webkit).unwrap();
    fs::write(webkit.join("cookies.db"), vec![2u8; 2048]).unwrap();

    let report = scan_space_traces(&cfg, None);
    assert!(report.risk_score >= 60);
    assert_eq!(report.risk_grade, "critical");
    assert!(report.tier1_items >= 3);
    assert!(report.preservable_assets.iter().any(|s| s == "CLAUDE.md"));
    assert!(report.preservable_assets.iter().any(|s| s == "skills/"));
    let _ = fs::remove_dir_all(&cfg.home_dir);
}

#[test]
fn purify_scans_and_wipes_claude_json_backups_aux_caches_and_ide_storage() {
    let cfg = temp_cfg("backups-ide");
    fs::write(cfg.home_dir.join(".claude.json.backup"), r#"{"userID":"old-1"}"#).unwrap();
    fs::write(
        cfg.home_dir.join(".claude.json.backup.1700000"),
        r#"{"userID":"old-2"}"#,
    )
    .unwrap();
    let cli_dir = cfg.home_dir.join(".claude");
    fs::create_dir_all(cli_dir.join("backups")).unwrap();
    fs::write(
        cli_dir.join("backups/.claude.json.backup.1799999"),
        r#"{"userID":"old-3"}"#,
    )
    .unwrap();
    fs::write(cli_dir.join("CLAUDE.md"), "# keep").unwrap();
    #[cfg(unix)]
    let (aux, ide) = (
        cfg.home_dir.join(".cache/claude-cli-nodejs"),
        cfg.home_dir
            .join("Library/Application Support/Code/User/globalStorage/anthropic.claude-code"),
    );
    #[cfg(windows)]
    let (aux, ide) = (
        crate::platform::windows::app_data(&cfg.home_dir, true).join("claude-cli-nodejs"),
        crate::platform::windows::app_data(&cfg.home_dir, false)
            .join("Code/User/globalStorage/anthropic.claude-code"),
    );
    fs::create_dir_all(&aux).unwrap();
    fs::write(aux.join("session.log"), "trace").unwrap();
    fs::create_dir_all(&ide).unwrap();
    fs::write(ide.join("state.vscdb"), "old-state").unwrap();

    let pre = scan_space_traces(&cfg, None);
    let cli_cat = pre.categories.iter().find(|c| c.id == "cli").expect("cli cat");
    assert!(cli_cat
        .items
        .iter()
        .any(|i| i.id == "cli_json_backups" && i.count == 3));
    assert!(cli_cat.items.iter().any(|i| i.id == "cli_ide_extension"));
    assert!(cli_cat.items.iter().any(|i| i.id == "cli_aux_caches"));

    let res = crate::space_purify_exec::execute_space_purify(
        &cfg,
        &crate::space_purify::PurifyOptions::default(),
    );
    assert!(res.verified_clean, "residuals={:?}", res.residuals);
    assert!(!cfg.home_dir.join(".claude.json.backup").exists());
    assert!(!cfg.home_dir.join(".claude.json.backup.1700000").exists());
    assert!(!cli_dir.join("backups/.claude.json.backup.1799999").exists());
    assert!(!aux.exists() && !ide.exists());
    assert_eq!(fs::read_to_string(cli_dir.join("CLAUDE.md")).unwrap(), "# keep");
    let _ = fs::remove_dir_all(&cfg.home_dir);
}

#[cfg(unix)]
#[test]
fn purify_wipes_claude_3p_caches_byhost_and_non_primary_scoped_nodejs_cache() {
    let cfg = temp_cfg("deep-leaks");
    let c3p = cfg.home_dir.join("Library/Application Support/Claude-3p");
    let l3p = cfg.home_dir.join("Library/Logs/Claude-3p");
    let cache_claude = cfg.home_dir.join("Library/Caches/Claude");
    let hostloop = cfg.home_dir.join("Library/Caches/claude-hostloop-plugins");
    let byhost = cfg.home_dir.join("Library/Preferences/ByHost");
    let crash = cfg.home_dir.join("Library/Application Support/CrashReporter");
    let desktop = cfg.home_dir.join("Library/Application Support/Claude");
    for d in [&c3p, &l3p, &cache_claude, &hostloop, &byhost, &crash, &desktop] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(c3p.join("ant-did"), "old-3p-did").unwrap();
    fs::write(l3p.join("main.log"), "get_device_info").unwrap();
    fs::write(cache_claude.join("cache.db"), "x").unwrap();
    fs::write(hostloop.join("p.json"), "{}").unwrap();
    fs::write(
        byhost.join("com.anthropic.claudefordesktop.ShipIt.UUID.plist"),
        "plist",
    )
    .unwrap();
    fs::write(crash.join("claude_HOSTUUID.plist"), "crash").unwrap();
    fs::write(crash.join("ClaudeShield_HOSTUUID.plist"), "keep-shield").unwrap();
    fs::write(desktop.join("ant-did"), "primary-did").unwrap();

    let pre = scan_space_traces(&cfg, None);
    let desk_cat = pre
        .categories
        .iter()
        .find(|c| c.id == "desktop")
        .expect("desktop");
    assert!(desk_cat.items.iter().any(|i| i.id == "desktop_claude_3p" && i.tier == 1));
    assert!(desk_cat.items.iter().any(|i| i.id == "desktop_identity_store" && i.tier == 1));

    let res = crate::space_purify_exec::execute_space_purify(
        &cfg,
        &crate::space_purify::PurifyOptions::default(),
    );
    assert!(res.verified_clean, "residuals={:?}", res.residuals);
    assert!(!c3p.exists() && !l3p.exists() && !cache_claude.exists() && !hostloop.exists());
    assert!(!byhost.join("com.anthropic.claudefordesktop.ShipIt.UUID.plist").exists());
    assert!(!crash.join("claude_HOSTUUID.plist").exists());
    // Must never touch Claude Shield's own crash reporter plist.
    assert!(crash.join("ClaudeShield_HOSTUUID.plist").exists());
    // Burned-IP ledger + 72h warmup clock recorded automatically.
    assert_eq!(
        crate::purify_history::check_burned_exit(&cfg, "45.77.12.34").map(|m| m.kind),
        Some("exact")
    );
    assert_eq!(crate::purify_history::warmup_elapsed_hours(&cfg, "primary"), Some(0));

    // Non-primary space cleans ONLY its own scoped entry in Library/Caches/claude-cli-nodejs.
    let created = upsert_profile(
        &cfg,
        ProfileUpsertInput {
            id: None,
            name: "副号".into(),
            color: "violet".into(),
            expected_ip: "198.51.100.42".into(),
            proxy_port: 7897,
            target_tz: "Asia/Tokyo".into(),
            mihomo_group: None,
            mihomo_node: None,
        },
    );
    assert!(created.ok);
    let sec = created.store.profiles.iter().find(|p| !p.is_primary).unwrap().clone();
    let nodejs_root = cfg.home_dir.join("Library/Caches/claude-cli-nodejs");
    let sec_cache = nodejs_root.join(format!("-Users-x--config-claude-guard-profiles-{}-claude-home-spares", sec.id));
    let other_cache = nodejs_root.join("-Users-x--claude-spares-keep");
    fs::create_dir_all(&sec_cache).unwrap();
    fs::create_dir_all(&other_cache).unwrap();
    fs::write(sec_cache.join("t.log"), "old").unwrap();
    fs::write(other_cache.join("t.log"), "primary").unwrap();

    let sec_scan = scan_space_traces(&cfg, Some(&sec.id));
    let sec_cli = sec_scan.categories.iter().find(|c| c.id == "cli").unwrap();
    assert!(sec_cli.items.iter().any(|i| i.id == "cli_scoped_caches"));

    let sec_res = crate::space_purify_exec::execute_space_purify(
        &cfg,
        &crate::space_purify::PurifyOptions {
            profile_id: sec.id.clone(),
            preserve_cli_assets: true,
            preserve_aegis_bookmarks: true,
        },
    );
    assert!(sec_res.verified_clean, "sec residuals={:?}", sec_res.residuals);
    assert!(!sec_cache.exists());
    assert!(other_cache.exists(), "primary cache must remain untouched when purifying secondary space");
    let _ = fs::remove_dir_all(&cfg.home_dir);
}

#[test]
fn unknown_target_and_failed_marker_preserve_primary() {
    use crate::space_purify::{PurifyOptions, PURIFY_INFLIGHT_FILE};
    use crate::space_purify_exec::execute_space_purify;
    let cfg = temp_cfg("preflight");
    let sentinel = cfg.home_dir.join(".claude.json");
    fs::write(&sentinel, "keep").unwrap();
    let opts = PurifyOptions { profile_id: "missing".into(), ..Default::default() };
    let scan = scan_space_traces(&cfg, Some(&opts.profile_id));
    assert_eq!((scan.profile_id.as_str(), scan.profile_name.as_str()), ("missing", "未知空间"));
    assert!(scan.categories.is_empty());
    let failed = execute_space_purify(&cfg, &opts);
    assert!(!failed.ok && !failed.verified_clean && failed.summary == scan.headline);
    let marker = cfg.config_dir.join(PURIFY_INFLIGHT_FILE);
    assert!(!marker.exists());
    fs::create_dir(marker).unwrap();
    assert!(!execute_space_purify(&cfg, &PurifyOptions::default()).ok);
    assert_eq!(fs::read(&sentinel).unwrap(), b"keep");
    fs::remove_dir_all(cfg.home_dir).unwrap();
}

#[test]
fn failed_asset_copies_keep_source_and_staging() {
    use crate::space_purify_exec::{stage_cli_assets, restore_cli_assets};
    let cfg = temp_cfg("copy");
    let cli = cfg.home_dir.join(".claude");
    let staging = cfg.config_dir.join("staging");
    fs::create_dir(&cli).unwrap();
    fs::write(cli.join("CLAUDE.md"), "original").unwrap();
    fs::write(&staging, "occupied").unwrap();
    let mut assets = Vec::new();
    assert!(stage_cli_assets(&cli, &staging, &mut assets).is_err());
    fs::remove_file(&staging).unwrap();
    stage_cli_assets(&cli, &staging, &mut assets).unwrap();
    fs::remove_file(cli.join("CLAUDE.md")).unwrap();
    fs::create_dir(cli.join("CLAUDE.md")).unwrap();
    assert!(restore_cli_assets(&cli, &staging, &assets).is_err());
    assert_eq!(fs::read(staging.join("CLAUDE.md")).unwrap(), b"original");
    fs::remove_dir_all(cfg.home_dir).unwrap();
}

#[test]
fn failed_rotation_never_queues_live_container() {
    let cfg = temp_cfg("rotation");
    fs::create_dir(cfg.config_dir.join("profiles.lock")).unwrap();
    let result = crate::space_purify_exec::execute_space_purify(&cfg, &Default::default());
    assert!(!result.ok && result.residuals.iter().any(|r| r.category == "aegis"));
    assert!(load_pending_webkit_purges(&cfg).is_empty());
    fs::remove_dir_all(cfg.home_dir).unwrap();
}

#[test]
fn concurrent_webkit_enqueues_preserve_every_uuid() {
    let cfg = temp_cfg("webkit-queue");
    let barrier = std::sync::Barrier::new(8);
    std::thread::scope(|scope| {
        for n in 0..8 {
            let (cfg, barrier) = (&cfg, &barrier);
            scope.spawn(move || {
                let uuid = format!("12345678-1234-4234-8234-{n:012x}");
                barrier.wait();
                crate::space_purify::enqueue_pending_webkit_purge(cfg, &uuid).unwrap();
            });
        }
    });
    assert_eq!(load_pending_webkit_purges(&cfg).len(), 8);
    fs::remove_dir_all(cfg.home_dir).unwrap();
}

#[test]
fn failed_queue_keeps_old_id_and_retries_only_the_enqueue() {
    use crate::space_purify::{pending_webkit_purges_path, PURIFY_INFLIGHT_FILE};
    use crate::space_purify_exec::{execute_space_purify, load_inflight, recover_interrupted};
    let cfg = temp_cfg("queue-failure");
    let queue = pending_webkit_purges_path(&cfg);
    fs::create_dir(&queue).unwrap();
    let report = execute_space_purify(&cfg, &Default::default());
    assert_ne!(report.old_store_uuid, report.new_store_uuid);
    assert!(!report.ok && !report.verified_clean && !report.webkit_purged_immediately);
    assert!(report.steps.iter().any(|s| s.id == "aegis" && !s.ok && s.detail.contains("入队失败")));
    assert_eq!(load_inflight(&cfg).unwrap().old_store_uuid, report.old_store_uuid);
    let sentinel = cfg.home_dir.join(".claude.json");
    fs::write(&sentinel, "new work").unwrap();
    assert!(recover_interrupted(&cfg, false).is_err());
    fs::remove_dir(&queue).unwrap();
    assert!(recover_interrupted(&cfg, false).unwrap());
    assert_eq!(load_pending_webkit_purges(&cfg), [report.old_store_uuid]);
    assert!(!cfg.config_dir.join(PURIFY_INFLIGHT_FILE).exists());
    assert_eq!(active_profile(&cfg).store_uuid, report.new_store_uuid);
    assert_eq!(fs::read(sentinel).unwrap(), b"new work");
    fs::remove_dir_all(cfg.home_dir).unwrap();
}

#[test]
fn unreadable_queue_is_never_overwritten_by_add_or_ack() {
    use crate::space_purify::{enqueue_pending_webkit_purge, pending_webkit_purges_path};
    let cfg = temp_cfg("invalid-queue");
    let queue = pending_webkit_purges_path(&cfg);
    fs::write(&queue, b"[incomplete").unwrap();
    assert!(enqueue_pending_webkit_purge(&cfg, DEFAULT_PRIMARY_STORE_UUID).is_err());
    let ack = [Some(DEFAULT_PRIMARY_STORE_UUID), None, None];
    assert!(crate::space_purify_exec::dispatch_ffi(&cfg, "webkit_queue", ack).is_none());
    assert_eq!(fs::read(queue).unwrap(), b"[incomplete");
    fs::remove_dir_all(cfg.home_dir).unwrap();
}

#[test]
fn retained_assets_contribute_zero_to_net_bytes() {
    let cfg = temp_cfg("retained");
    let cli = cfg.home_dir.join(".claude");
    fs::create_dir_all(cli.join("skills/tool")).unwrap();
    fs::write(cli.join("skills/tool/SKILL.md"), vec![b'x'; 1 << 20]).unwrap();
    let report = crate::space_purify_exec::execute_space_purify(&cfg, &Default::default());
    assert!(report.ok, "{:?}", report.residuals);
    let step = report.steps.iter().find(|s| s.id == "cli").unwrap();
    assert_eq!((report.freed_bytes, step.freed_bytes), (0, 0));
    assert!(step.detail.contains("还原 1048576 字节"));
    assert_eq!(fs::metadata(cli.join("skills/tool/SKILL.md")).unwrap().len(), 1 << 20);
    fs::remove_dir_all(cfg.home_dir).unwrap();
}

fn staged_for_recovery(cfg: &ShieldConfig, phase: &str) -> (PathBuf, PathBuf) {
    let cli = cfg.home_dir.join(".claude");
    let staging = cfg.config_dir.join("purify-staging-123-456-789");
    fs::create_dir_all(cli.join("skills/tool")).unwrap();
    fs::write(cli.join("CLAUDE.md"), b"original").unwrap();
    fs::write(cli.join("skills/tool/SKILL.md"), b"skill").unwrap();
    let mut assets = Vec::new();
    crate::space_purify_exec::stage_cli_assets(&cli, &staging, &mut assets).unwrap();
    let marker = serde_json::json!({
        "profile_id": "primary", "started_at": 1, "previous_expected_ip": "",
        "old_store_uuid": DEFAULT_PRIMARY_STORE_UUID, "phase": phase,
        "staging_name": staging.file_name().unwrap().to_str().unwrap(), "assets": assets
    });
    fs::write(cfg.config_dir.join(crate::space_purify::PURIFY_INFLIGHT_FILE), marker.to_string()).unwrap();
    (cli, staging)
}

#[test]
fn startup_restores_interrupted_assets_without_replaying_cleanup() {
    for stage in ["after_backup", "after_removal", "partial_restore"] {
        let mut cfg = temp_cfg(stage);
        cfg.expected_ip = String::new();
        let (cli, staging) = staged_for_recovery(&cfg, if stage == "partial_restore" { "restoring" } else { "staged" });
        if stage != "after_backup" { fs::remove_dir_all(&cli).unwrap(); }
        if stage == "partial_restore" {
            fs::create_dir(&cli).unwrap();
            fs::write(cli.join("CLAUDE.md"), b"original").unwrap();
        }
        let sentinel = cfg.home_dir.join(".claude.json");
        fs::write(&sentinel, "keep").unwrap();
        let report = crate::autopilot::ensure_protection(&cfg, None);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        assert!(report.actions.iter().any(|action| action.contains("净尘")));
        assert_eq!(fs::read(cli.join("CLAUDE.md")).unwrap(), b"original");
        assert_eq!(fs::read(cli.join("skills/tool/SKILL.md")).unwrap(), b"skill");
        assert_eq!(fs::read(sentinel).unwrap(), b"keep");
        assert!(!staging.exists());
        assert!(crate::space_purify_exec::load_inflight(&cfg).is_none());
        assert!(!crate::space_purify_exec::recover_interrupted(&cfg, false).unwrap());
        fs::remove_dir_all(cfg.home_dir).unwrap();
    }
}

#[test]
fn live_purify_is_not_recovered_and_newer_edits_are_never_overwritten() {
    use crate::space_purify_exec::{execute_space_purify, load_inflight, recover_interrupted};
    let cfg = temp_cfg("live-lock");
    let (cli, staging) = staged_for_recovery(&cfg, "restoring");
    let lock = crate::platform::open_private_lock(&cfg.config_dir.join("purify.lock")).unwrap();
    lock.lock().unwrap();
    assert!(!recover_interrupted(&cfg, false).unwrap());
    assert!(!execute_space_purify(&cfg, &Default::default()).ok);
    assert!(load_inflight(&cfg).is_some() && staging.exists());
    drop(lock);
    fs::write(cli.join("CLAUDE.md"), "newer").unwrap();
    assert!(recover_interrupted(&cfg, false).is_err());
    assert!(load_inflight(&cfg).is_some());
    assert_eq!(fs::read(cli.join("CLAUDE.md")).unwrap(), b"newer");
    assert_eq!(fs::read(staging.join("CLAUDE.md")).unwrap(), b"original");
    fs::remove_dir_all(cfg.home_dir).unwrap();
}
