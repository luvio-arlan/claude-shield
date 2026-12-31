#[cfg(test)]
mod tests {
    use super::super::{
        run_setup,
        tests::{temp_home, test_options},
        ShieldConfig,
    };
    use crate::{uninstall::run_uninstall, TestTempPath};
    use serde_json::{json, Value};
    use std::{fs, os::unix::fs::symlink};

    fn fixture(tag: &str) -> (TestTempPath, ShieldConfig) {
        let home = TestTempPath(temp_home(tag));
        let cfg = ShieldConfig::from_home(home.to_path_buf());
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::create_dir_all(home.join(".local/bin")).unwrap();
        assert!(!crate::aegis_install::is_real_home(&cfg));
        (home, cfg)
    }

    #[test]
    fn removal_without_an_install_does_not_touch_unmanaged_settings_or_cli() {
        let (home, cfg) = fixture("no-install");
        let settings = home.join(".claude/settings.json");
        let cli = home.join(".local/bin/claude");
        let original = br#"{"env":{"TZ":"UTC","NO_PROXY":"example.test","DISABLE_TELEMETRY":"1"},"sandbox":{"enabled":false}}"#;
        let custom_script = b"#!/bin/sh\n# report claude-shield-core status\necho custom\n";
        fs::write(&settings, original).unwrap();
        fs::write(&cli, custom_script).unwrap();
        let unrelated = home.join(".local/bin/claude-desktop-safe");
        fs::write(&unrelated, custom_script).unwrap();
        let extra = home.join(".local/lib/claude-guard-bin/my-script");
        fs::create_dir_all(extra.parent().unwrap()).unwrap();
        fs::write(&extra, custom_script).unwrap();
        assert!(run_uninstall(&cfg, false).ok);
        assert_eq!(fs::read(&settings).unwrap(), original);
        assert_eq!(fs::read(cli).unwrap(), custom_script);
        assert_eq!(fs::read(extra).unwrap(), custom_script);
        assert_eq!(fs::read(unrelated).unwrap(), custom_script);
    }

    #[test]
    fn missing_backup_or_an_active_route_change_must_not_tear_down_an_installation() {
        let (home, cfg) = fixture("recovery-lock");
        let settings = home.join(".claude/settings.json");
        fs::write(&settings, br#"{"env":{"TZ":"UTC"}}"#).unwrap();
        assert!(run_setup(&cfg, &test_options()).ok);
        let live = fs::read(&settings).unwrap();
        let core = home.join(".local/bin/claude-shield-core");
        assert!(crate::uninstall::check_uninstall(&cfg).ok);
        assert_eq!(fs::read(&settings).unwrap(), live);
        let lock = crate::space_switch::acquire_route_op_lock(&cfg).unwrap();
        assert!(!crate::uninstall::check_uninstall(&cfg).ok);
        assert!(!run_uninstall(&cfg, false).ok);
        assert_eq!(fs::read(&settings).unwrap(), live);
        assert!(core.is_file());
        drop(lock);
        let snapshot = cfg.config_dir.join("backup/settings.json.orig");
        let original = fs::read(&snapshot).unwrap();
        fs::remove_file(&snapshot).unwrap();
        assert!(!crate::uninstall::check_uninstall(&cfg).ok);
        assert!(!run_uninstall(&cfg, false).ok);
        assert!(core.is_file());
        assert_eq!(fs::read(&settings).unwrap(), live);
        fs::write(&snapshot, original).unwrap();
        assert!(run_uninstall(&cfg, false).ok);
        assert!(!core.exists());
        let restored: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
        assert_eq!(restored, json!({"env":{"TZ":"UTC"}}));
    }

    #[test]
    fn restore_original_sandbox_and_keep_later_manual_edits() {
        let (home, cfg) = fixture("manual-edits");
        let settings = home.join(".claude/settings.json");
        let original = json!({"sandbox":{"enabled":false, "other":17}, "env":{"TZ":"Europe/Berlin","LANG":"ja","CUSTOM":"old"}});
        fs::write(&settings, serde_json::to_vec(&original).unwrap()).unwrap();
        assert!(run_setup(&cfg, &test_options()).ok);
        let mut now: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
        assert_eq!(now["sandbox"]["enabled"], true);
        now["env"]["LANG"] = "fr".into();
        now["env"]["CUSTOM"] = "new".into();
        now["env"]["NO_PROXY"] = "private.test".into();
        now["env"].as_object_mut().unwrap().remove("TZ");
        fs::write(&settings, serde_json::to_vec(&now).unwrap()).unwrap();
        assert!(run_uninstall(&cfg, false).ok);
        let restored: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
        assert_eq!(
            restored,
            json!({
                "sandbox":{"enabled":false,"other":17},
                "env":{"LANG":"fr","CUSTOM":"new","NO_PROXY":"private.test"}
            })
        );
    }

    #[test]
    fn corrupt_metadata_blocks_destructive_restore_and_retains_the_original() {
        let (home, cfg) = fixture("corrupt-meta");
        let settings = home.join(".claude/settings.json");
        fs::write(&settings, br#"{"env":{"LANG":"fr"}}"#).unwrap();
        assert!(run_setup(&cfg, &test_options()).ok);
        let unchanged = fs::read(&settings).unwrap();
        fs::write(cfg.config_dir.join("backup/meta.json"), b"{").unwrap();
        let report = run_uninstall(&cfg, false);
        assert!(!report.ok && !report.warnings.is_empty());
        assert!(cfg.config_dir.join("backup/settings.json.orig").is_file());
        assert_eq!(fs::read(&settings).unwrap(), unchanged);
    }

    #[test]
    fn do_not_replace_a_user_managed_settings_symlink() {
        let (home, cfg) = fixture("configuration-link");
        let settings = home.join(".claude/settings.json");
        let target = home.join("managed.json");
        fs::write(&target, br#"{"env":{"TZ":"UTC"}}"#).unwrap();
        symlink(&target, &settings).unwrap();
        let report = run_setup(&cfg, &test_options());
        assert!(!report.ok || !report.warnings.is_empty());
        assert_eq!(fs::read_link(&settings).unwrap(), target);
        run_uninstall(&cfg, false);
        assert_eq!(fs::read_link(&settings).unwrap(), target);
        assert_eq!(fs::read(&target).unwrap(), br#"{"env":{"TZ":"UTC"}}"#);
    }

    #[test]
    fn abort_before_publishing_a_binding_when_the_existing_cli_cannot_be_backed_up() {
        let (home, cfg) = fixture("cli-collision");
        let cli = home.join(".local/bin/claude");
        let copy = home.join(".local/bin/shield-original-claude");
        fs::write(&cli, "NEWER").unwrap();
        fs::write(&copy, "ORIGINAL").unwrap();
        let report = run_setup(&cfg, &test_options());
        assert!(!report.ok);
        assert!(!cfg.config_dir.join("setup_complete").exists());
        assert!(!cfg.config_dir.join("expected_ip").exists());
        assert_eq!(fs::read(cli).unwrap(), b"NEWER");
        assert_eq!(fs::read(copy).unwrap(), b"ORIGINAL");
    }

    #[test]
    fn cli_symlink_needs_a_durable_backup_before_it_can_be_replaced() {
        let (home, cfg) = fixture("cli-bad-meta");
        let cli = home.join(".local/bin/claude");
        symlink("../native/claude", &cli).unwrap();
        fs::create_dir_all(cfg.config_dir.join("backup")).unwrap();
        fs::write(cfg.config_dir.join("backup/meta.json"), b"broken").unwrap();
        let report = run_setup(&cfg, &test_options());
        assert!(!report.ok);
        assert_eq!(
            fs::read_link(&cli).unwrap().to_str(),
            Some("../native/claude")
        );
        assert!(!cfg.config_dir.join("setup_complete").exists());
    }
}
