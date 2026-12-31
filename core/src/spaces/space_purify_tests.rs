#[cfg(test)]
use super::*;
#[cfg(unix)]
use crate::profiles::{upsert_profile, ProfileUpsertInput};
use crate::profiles::{active_profile, DEFAULT_PRIMARY_STORE_UUID};
use std::time::{SystemTime, UNIX_EPOCH};

fn must_mkdir(p: &Path) {
    fs::create_dir_all(p).unwrap_or_else(|e| panic!("mkdir {} failed: {}", p.display(), e));
}

fn must_write(p: &Path, data: impl AsRef<[u8]>) {
    fs::write(p, data).unwrap_or_else(|e| panic!("write {} failed: {}", p.display(), e));
}

fn must_read(p: &Path) -> Vec<u8> {
    fs::read(p).unwrap_or_else(|e| panic!("read {} failed: {}", p.display(), e))
}

fn temp_cfg(tag: &str) -> ShieldConfig {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after unix epoch")
        .as_nanos();
    let home = std::env::temp_dir().join(format!("cs-purify-scan-{}-{}", tag, nanos));
    must_mkdir(&home.join(".config/claude-guard"));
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
    must_write(
        &cfg.home_dir.join(".zshrc"),
        format!("# comment\nexport ANTHROPIC_API_KEY=\"{}\"\n", secret),
    );
    #[cfg(unix)]
    {
        must_mkdir(&cfg.home_dir.join(".config/fish"));
        must_write(
            &cfg.home_dir.join(".config/fish/config.fish"),
            format!("set -gx CLAUDE_CODE_OAUTH_TOKEN {}\n", secret),
        );
    }
    #[cfg(windows)]
    {
        must_mkdir(&cfg.home_dir.join("Documents/PowerShell"));
        must_write(
            &cfg.home_dir.join("Documents/PowerShell/profile.ps1"),
            format!("$env:CLAUDE_CODE_OAUTH_TOKEN = \"{}\"\n", secret),
        );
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
    let serialized = serde_json::to_string(&report2).expect("serialize scan report");
    assert!(!serialized.contains(secret));
    let _ = fs::remove_dir_all(&cfg.home_dir);
}

#[test]
fn claude_json_backup_paths_catches_bak_and_backup_variants() {
    let cfg = temp_cfg("bak");
    must_write(&cfg.home_dir.join(".claude.json.backup.123"), b"{}");
    must_write(&cfg.home_dir.join(".claude.json.clearpath.bak"), b"{}");
    must_write(&cfg.home_dir.join(".claude.json.bak"), b"{}");
    must_write(&cfg.home_dir.join(".unrelated.bak"), b"{}");
    let found = claude_json_backup_paths(&cfg.home_dir);
    let names: Vec<String> = found.iter().filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(String::from)).collect();
    assert_eq!(names, vec![".claude.json.backup.123", ".claude.json.bak", ".claude.json.clearpath.bak"]);
    let _ = fs::remove_dir_all(&cfg.home_dir);
}

#[test]
fn scanner_detects_desktop_cli_aegis_and_preservable_assets() {
    let cfg = temp_cfg("dirty");
    let desk = desktop_dir_for_profile(&cfg, &active_profile(&cfg)).join("Network");
    must_mkdir(&desk);
    must_write(&desk.join("Cookies"), vec![1u8; 4096]);

    must_write(
        &cfg.home_dir.join(".claude.json"),
        r#"{"userID":"u-123","oauthAccount":{"emailAddress":"a@b.com"}}"#,
    );
    let cli_dir = cfg.home_dir.join(".claude");
    must_mkdir(&cli_dir.join("skills/my-skill"));
    must_mkdir(&cli_dir.join("statsig"));
    must_write(&cli_dir.join("CLAUDE.md"), "# keep me");
    must_write(&cli_dir.join("skills/my-skill/SKILL.md"), "# skill");
    must_write(&cli_dir.join("statsig/cache.json"), "{}");

    #[cfg(windows)]
    let webkit = crate::platform::windows::aegis_win::profiles_root(&cfg.home_dir)
        .join(DEFAULT_PRIMARY_STORE_UUID);
    #[cfg(unix)]
    let webkit = cfg
        .home_dir
        .join("Library/WebKit/com.local.claude.shield.aegis/WebsiteDataStore")
        .join(DEFAULT_PRIMARY_STORE_UUID);
    must_mkdir(&webkit);
    must_write(&webkit.join("cookies.db"), vec![2u8; 2048]);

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
    must_write(&cfg.home_dir.join(".claude.json.backup"), r#"{"userID":"old-1"}"#);
    must_write(
        &cfg.home_dir.join(".claude.json.backup.1700000"),
        r#"{"userID":"old-2"}"#,
    );
    let cli_dir = cfg.home_dir.join(".claude");
    must_mkdir(&cli_dir.join("backups"));
    must_write(
        &cli_dir.join("backups/.claude.json.backup.1799999"),
        r#"{"userID":"old-3"}"#,
    );
    must_write(&cli_dir.join("CLAUDE.md"), "# keep");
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
    must_mkdir(&aux);
    must_write(&aux.join("session.log"), "trace");
    must_mkdir(&ide);
    must_write(&ide.join("state.vscdb"), "old-state");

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
    assert_eq!(fs::read_to_string(cli_dir.join("CLAUDE.md")).expect("read preserved CLAUDE.md"), "# keep");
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
        must_mkdir(d);
    }
    must_write(&c3p.join("ant-did"), "old-3p-did");
    must_write(&l3p.join("main.log"), "get_device_info");
    must_write(&cache_claude.join("cache.db"), "x");
    must_write(&hostloop.join("p.json"), "{}");
    must_write(
        &byhost.join("com.anthropic.claudefordesktop.ShipIt.UUID.plist"),
        "plist",
    );
    must_write(&crash.join("claude_HOSTUUID.plist"), "crash");
    must_write(&crash.join("ClaudeShield_HOSTUUID.plist"), "keep-shield");
    must_write(&desktop.join("ant-did"), "primary-did");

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
    let sec = created
        .store
        .profiles
        .iter()
        .find(|p| !p.is_primary)
        .expect("secondary profile")
        .clone();
    let nodejs_root = cfg.home_dir.join("Library/Caches/claude-cli-nodejs");
    let sec_cache = nodejs_root.join(format!("-Users-x--config-claude-guard-profiles-{}-claude-home-spares", sec.id));
    let other_cache = nodejs_root.join("-Users-x--claude-spares-keep");
    must_mkdir(&sec_cache);
    must_mkdir(&other_cache);
    must_write(&sec_cache.join("t.log"), "old");
    must_write(&other_cache.join("t.log"), "primary");

    let sec_scan = scan_space_traces(&cfg, Some(&sec.id));
    let sec_cli = sec_scan.categories.iter().find(|c| c.id == "cli").expect("secondary cli category");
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
    must_write(&sentinel, "keep");
    let opts = PurifyOptions { profile_id: "missing".into(), ..Default::default() };
    let scan = scan_space_traces(&cfg, Some(&opts.profile_id));
    assert_eq!((scan.profile_id.as_str(), scan.profile_name.as_str()), ("missing", "未知空间"));
    assert!(scan.categories.is_empty());
    let failed = execute_space_purify(&cfg, &opts);
    assert!(!failed.ok && !failed.verified_clean && failed.summary == scan.headline);
    let marker = cfg.config_dir.join(PURIFY_INFLIGHT_FILE);
    assert!(!marker.exists());
    fs::create_dir(marker).expect("create blocking inflight dir");
    assert!(!execute_space_purify(&cfg, &PurifyOptions::default()).ok);
    assert_eq!(must_read(&sentinel), b"keep");
    fs::remove_dir_all(cfg.home_dir).expect("cleanup temp home");
}

#[test]
fn failed_asset_copies_keep_source_and_staging() {
    use crate::space_purify_exec::{stage_cli_assets, restore_cli_assets};
    let cfg = temp_cfg("copy");
    let cli = cfg.home_dir.join(".claude");
    let staging = cfg.config_dir.join("staging");
    fs::create_dir(&cli).expect("create cli dir");
    must_write(&cli.join("CLAUDE.md"), "original");
    must_write(&staging, "occupied");
    let mut assets = Vec::new();
    assert!(stage_cli_assets(&cli, &staging, &mut assets).is_err());
    fs::remove_file(&staging).expect("remove blocking staging file");
    stage_cli_assets(&cli, &staging, &mut assets).expect("stage cli assets");
    fs::remove_file(cli.join("CLAUDE.md")).expect("remove CLAUDE.md");
    fs::create_dir(cli.join("CLAUDE.md")).expect("create blocking CLAUDE.md dir");
    assert!(restore_cli_assets(&cli, &staging, &assets).is_err());
    assert_eq!(must_read(&staging.join("CLAUDE.md")), b"original");
    fs::remove_dir_all(cfg.home_dir).expect("cleanup temp home");
}

#[test]
fn failed_rotation_never_queues_live_container() {
    let cfg = temp_cfg("rotation");
    fs::create_dir(cfg.config_dir.join("profiles.lock")).expect("create blocking profiles.lock dir");
    let result = crate::space_purify_exec::execute_space_purify(&cfg, &Default::default());
    assert!(!result.ok && result.residuals.iter().any(|r| r.category == "aegis"));
    assert!(load_pending_webkit_purges(&cfg).is_empty());
    fs::remove_dir_all(cfg.home_dir).expect("cleanup temp home");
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
                crate::space_purify::enqueue_pending_webkit_purge(cfg, &uuid)
                    .expect("enqueue pending webkit purge");
            });
        }
    });
    assert_eq!(load_pending_webkit_purges(&cfg).len(), 8);
    fs::remove_dir_all(cfg.home_dir).expect("cleanup temp home");
}

#[test]
fn failed_queue_keeps_old_id_and_retries_only_the_enqueue() {
    use crate::space_purify::{pending_webkit_purges_path, PURIFY_INFLIGHT_FILE};
    use crate::space_purify_exec::{execute_space_purify, load_inflight, recover_interrupted};
    let cfg = temp_cfg("queue-failure");
    let queue = pending_webkit_purges_path(&cfg);
    fs::create_dir(&queue).expect("create blocking queue dir");
    let report = execute_space_purify(&cfg, &Default::default());
    assert_ne!(report.old_store_uuid, report.new_store_uuid);
    assert!(!report.ok && !report.verified_clean && !report.webkit_purged_immediately);
    assert!(report.steps.iter().any(|s| s.id == "aegis" && !s.ok && s.detail.contains("入队失败")));
    assert_eq!(load_inflight(&cfg).expect("inflight marker").old_store_uuid, report.old_store_uuid);
    let sentinel = cfg.home_dir.join(".claude.json");
    must_write(&sentinel, "new work");
    assert!(recover_interrupted(&cfg, false).is_err());
    fs::remove_dir(&queue).expect("remove blocking queue dir");
    assert!(recover_interrupted(&cfg, false).expect("recover interrupted purify"));
    assert_eq!(load_pending_webkit_purges(&cfg), [report.old_store_uuid]);
    assert!(!cfg.config_dir.join(PURIFY_INFLIGHT_FILE).exists());
    assert_eq!(active_profile(&cfg).store_uuid, report.new_store_uuid);
    assert_eq!(must_read(&sentinel), b"new work");
    fs::remove_dir_all(cfg.home_dir).expect("cleanup temp home");
}

#[test]
fn unreadable_queue_is_never_overwritten_by_add_or_ack() {
    use crate::space_purify::{enqueue_pending_webkit_purge, pending_webkit_purges_path};
    let cfg = temp_cfg("invalid-queue");
    let queue = pending_webkit_purges_path(&cfg);
    must_write(&queue, b"[incomplete");
    assert!(enqueue_pending_webkit_purge(&cfg, DEFAULT_PRIMARY_STORE_UUID).is_err());
    let ack = [Some(DEFAULT_PRIMARY_STORE_UUID), None, None];
    assert!(crate::space_purify_exec::dispatch_ffi(&cfg, "webkit_queue", ack).is_none());
    assert_eq!(must_read(&queue), b"[incomplete");
    fs::remove_dir_all(cfg.home_dir).expect("cleanup temp home");
}

#[test]
fn retained_assets_contribute_zero_to_net_bytes() {
    let cfg = temp_cfg("retained");
    let cli = cfg.home_dir.join(".claude");
    must_mkdir(&cli.join("skills/tool"));
    must_write(&cli.join("skills/tool/SKILL.md"), vec![b'x'; 1 << 20]);
    let report = crate::space_purify_exec::execute_space_purify(&cfg, &Default::default());
    assert!(report.ok, "{:?}", report.residuals);
    let step = report.steps.iter().find(|s| s.id == "cli").expect("cli step");
    assert_eq!((report.freed_bytes, step.freed_bytes), (0, 0));
    assert!(step.detail.contains("还原 1048576 字节"));
    assert_eq!(fs::metadata(cli.join("skills/tool/SKILL.md")).expect("skill metadata").len(), 1 << 20);
    fs::remove_dir_all(cfg.home_dir).expect("cleanup temp home");
}

fn staged_for_recovery(cfg: &ShieldConfig, phase: &str) -> (PathBuf, PathBuf) {
    let cli = cfg.home_dir.join(".claude");
    let staging = cfg.config_dir.join("purify-staging-123-456-789");
    must_mkdir(&cli.join("skills/tool"));
    must_write(&cli.join("CLAUDE.md"), b"original");
    must_write(&cli.join("skills/tool/SKILL.md"), b"skill");
    let mut assets = Vec::new();
    crate::space_purify_exec::stage_cli_assets(&cli, &staging, &mut assets).expect("stage cli assets");
    let staging_name = staging
        .file_name()
        .expect("staging file name")
        .to_str()
        .expect("staging utf-8 name");
    let marker = serde_json::json!({
        "profile_id": "primary", "started_at": 1, "previous_expected_ip": "",
        "old_store_uuid": DEFAULT_PRIMARY_STORE_UUID, "phase": phase,
        "staging_name": staging_name, "assets": assets
    });
    must_write(&cfg.config_dir.join(crate::space_purify::PURIFY_INFLIGHT_FILE), marker.to_string());
    (cli, staging)
}

#[test]
fn startup_restores_interrupted_assets_without_replaying_cleanup() {
    for stage in ["after_backup", "after_removal", "partial_restore"] {
        let mut cfg = temp_cfg(stage);
        cfg.expected_ip = String::new();
        let (cli, staging) = staged_for_recovery(&cfg, if stage == "partial_restore" { "restoring" } else { "staged" });
        if stage != "after_backup" {
            fs::remove_dir_all(&cli).expect("simulate removed cli dir");
        }
        if stage == "partial_restore" {
            fs::create_dir(&cli).expect("create partial cli dir");
            must_write(&cli.join("CLAUDE.md"), b"original");
        }
        let sentinel = cfg.home_dir.join(".claude.json");
        must_write(&sentinel, "keep");
        let report = crate::autopilot::ensure_protection(&cfg, None);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        assert!(report.actions.iter().any(|action| action.contains("净尘")));
        assert_eq!(must_read(&cli.join("CLAUDE.md")), b"original");
        assert_eq!(must_read(&cli.join("skills/tool/SKILL.md")), b"skill");
        assert_eq!(must_read(&sentinel), b"keep");
        assert!(!staging.exists());
        assert!(crate::space_purify_exec::load_inflight(&cfg).is_none());
        assert!(!crate::space_purify_exec::recover_interrupted(&cfg, false).expect("no second recovery"));
        fs::remove_dir_all(cfg.home_dir).expect("cleanup temp home");
    }
}

#[test]
fn live_purify_is_not_recovered_and_newer_edits_are_never_overwritten() {
    use crate::space_purify_exec::{execute_space_purify, load_inflight, recover_interrupted};
    let cfg = temp_cfg("live-lock");
    let (cli, staging) = staged_for_recovery(&cfg, "restoring");
    let lock = crate::platform::open_private_lock(&cfg.config_dir.join("purify.lock"))
        .expect("open purify lock");
    // Model the descriptor inherited during concurrent process creation.
    #[cfg(unix)]
    let inherited = lock.try_clone().expect("duplicate purify descriptor");
    let lock = crate::platform::OperationLock::try_acquire(lock).expect("acquire purify lock");
    assert!(!recover_interrupted(&cfg, false).expect("live lock skips recovery"));
    assert!(!execute_space_purify(&cfg, &Default::default()).ok);
    assert!(load_inflight(&cfg).is_some() && staging.exists());
    drop(lock);
    must_write(&cli.join("CLAUDE.md"), "newer");
    assert!(recover_interrupted(&cfg, false).is_err());
    #[cfg(unix)]
    drop(inherited);
    assert!(load_inflight(&cfg).is_some());
    assert_eq!(must_read(&cli.join("CLAUDE.md")), b"newer");
    assert_eq!(must_read(&staging.join("CLAUDE.md")), b"original");
    fs::remove_dir_all(cfg.home_dir).expect("cleanup temp home");
}

#[cfg(target_os = "macos")]
fn write_binary_plist(path: &Path, json: &serde_json::Value) {
    let parent = path.parent().expect("plist parent");
    must_mkdir(parent);
    let tmp_json = parent.join(format!(".seed-{}.json", std::process::id()));
    must_write(&tmp_json, serde_json::to_vec(json).expect("serialize plist json"));
    let status = Command::new("/usr/bin/plutil")
        .args(["-convert", "binary1", "-o"])
        .arg(path)
        .arg(&tmp_json)
        .status()
        .expect("run plutil");
    let _ = fs::remove_file(&tmp_json);
    assert!(status.success(), "plutil binary1 conversion must succeed");
}

#[test]
#[cfg(target_os = "macos")]
fn purify_ignores_shield_pinned_desktop_locale_plist_but_cleans_dirty_or_symlinked_plists() {
    let cfg = temp_cfg("locale-plist");
    let prefs_dir = cfg.home_dir.join("Library/Preferences");
    let plist_path = prefs_dir.join("com.anthropic.claudefordesktop.plist");

    // 1. Exact 92-byte Shield locale pin must NOT trigger false positives on scan or post-wipe verify.
    write_binary_plist(
        &plist_path,
        &serde_json::json!({ "AppleLanguages": ["en-US"], "AppleLocale": "en_US" }),
    );
    let clean_scan = scan_space_traces(&cfg, None);
    assert_eq!(clean_scan.total_items, 0, "clean locale pin must not be flagged: {:?}", clean_scan.categories);
    assert_eq!(clean_scan.risk_grade, "clean");
    let clean_exec = crate::space_purify_exec::execute_space_purify(
        &cfg,
        &crate::space_purify::PurifyOptions::default(),
    );
    assert!(clean_exec.verified_clean, "residuals: {:?}", clean_exec.residuals);
    assert!(plist_path.is_file(), "clean locale pin should remain intact");

    // 2. Adding real Claude Desktop keys or a ByHost plist MUST still be detected and wiped cleanly.
    write_binary_plist(
        &plist_path,
        &serde_json::json!({
            "AppleLanguages": ["en-US"],
            "AppleLocale": "en_US",
            "SUHasLaunchedBefore": true
        }),
    );
    let byhost = prefs_dir.join("ByHost/com.anthropic.claudefordesktop.TEST.plist");
    write_binary_plist(
        &byhost,
        &serde_json::json!({ "AppleLanguages": ["en-US"], "AppleLocale": "en_US" }),
    );
    let dirty_scan = scan_space_traces(&cfg, None);
    let desk = dirty_scan.categories.iter().find(|c| c.id == "desktop").expect("desktop cat");
    assert!(
        desk.items.iter().any(|i| i.id == "desktop_system_caches" && i.count == 2),
        "dirty plist + ByHost plist must both be flagged: {:?}",
        desk.items
    );
    let dirty_exec = crate::space_purify_exec::execute_space_purify(
        &cfg,
        &crate::space_purify::PurifyOptions::default(),
    );
    assert!(dirty_exec.verified_clean, "residuals: {:?}", dirty_exec.residuals);
    assert!(!plist_path.exists() && !byhost.exists());

    // 3. Negative control: a symlink pointing to an external clean plist must NEVER be skipped or followed.
    let external = cfg.home_dir.join("external-pin.plist");
    write_binary_plist(
        &external,
        &serde_json::json!({ "AppleLanguages": ["en-US"], "AppleLocale": "en_US" }),
    );
    std::os::unix::fs::symlink(&external, &plist_path).expect("symlink plist");
    assert!(!crate::desktop_locale::is_shield_locale_pin_only_plist(&plist_path));
    assert_eq!(scan_space_traces(&cfg, None).total_items, 1);
    let sym_exec = crate::space_purify_exec::execute_space_purify(
        &cfg,
        &crate::space_purify::PurifyOptions::default(),
    );
    assert!(sym_exec.verified_clean);
    assert!(fs::symlink_metadata(&plist_path).is_err(), "symlink itself must be unlinked");
    assert!(external.is_file(), "external symlink target must never be deleted");

    fs::remove_dir_all(cfg.home_dir).expect("cleanup temp home");
}

#[test]
fn win_locale_pin_dir_guard_distinguishes_clean_pin_from_dirty_desktop_data() {
    let cfg = temp_cfg("win-locale-dir");
    let dir = cfg.home_dir.join("ClaudeWinData");
    must_mkdir(&dir);
    assert!(!is_shield_win_locale_pin_dir(&dir));

    must_write(&dir.join("Preferences"), r#"{"locale":"en-US"}"#);
    assert!(is_shield_win_locale_pin_dir(&dir));

    must_write(&dir.join("Preferences"), r#"{"locale":"en-US","account":"old"}"#);
    assert!(!is_shield_win_locale_pin_dir(&dir));

    must_write(&dir.join("Preferences"), r#"{"locale":"en-US"}"#);
    must_write(&dir.join("Cookies"), "session");
    assert!(!is_shield_win_locale_pin_dir(&dir));

    fs::remove_dir_all(cfg.home_dir).expect("cleanup temp home");
}

#[cfg(target_os = "macos")]
#[test]
fn reset_only_accepts_the_reviewed_container_and_a_valid_store() {
    use crate::space_purify_exec::{dispatch_ffi, execute_space_purify};
    let cfg = temp_cfg("review-binding");
    let _home = crate::TestTempPath(cfg.home_dir.clone());
    let sentinel = cfg.home_dir.join(".claude.json");
    must_write(&sentinel, r#"{"userID":"test"}"#);
    let scan = scan_space_traces(&cfg, None);
    let review = serde_json::json!({
        "profile_id": scan.profile_id, "profile_name": scan.profile_name, "store_uuid": scan.store_uuid,
        "expected_ip": scan.expected_ip
    });
    for key in ["store_uuid", "profile_name", "profile_id", "expected_ip"] {
        let mut stale = review.clone();
        stale[key] = "different".into();
        let out = dispatch_ffi(&cfg, "exec_reviewed", [Some(&stale.to_string()), Some("1"), Some("1")]).unwrap();
        assert!(!serde_json::from_str::<crate::space_purify::PurifyExecutionReport>(&out).unwrap().ok);
    }
    assert!(dispatch_ffi(&cfg, "exec", [None; 3]).is_none());
    assert!(dispatch_ffi(&cfg, "exec_reviewed", [Some(&review.to_string()), None, None]).is_none());
    let mut store = crate::profiles::load_profiles_strict(&cfg).unwrap();
    store.profiles[0].cli_config_dir = Some(cfg.home_dir.join("Documents").display().to_string());
    for contents in [serde_json::to_string(&store).unwrap(), "{".into()] {
        must_write(&cfg.config_dir.join("profiles.json"), contents);
        assert_eq!(scan_space_traces(&cfg, None).risk_grade, "unknown");
        assert!(!execute_space_purify(&cfg, &Default::default()).ok);
        assert!(!cfg.config_dir.join(crate::space_purify::PURIFY_INFLIGHT_FILE).exists());
        assert_eq!(must_read(&sentinel), br#"{"userID":"test"}"#);
    }
    fs::remove_file(cfg.config_dir.join("profiles.json")).unwrap();
    let out = dispatch_ffi(&cfg, "exec_reviewed", [Some(&review.to_string()), Some("1"), Some("1")]).unwrap();
    let report = serde_json::from_str::<crate::space_purify::PurifyExecutionReport>(&out).unwrap();
    assert!(report.ok && report.verified_clean, "{}", report.summary);
}
