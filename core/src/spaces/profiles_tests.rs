#[cfg(test)]
mod tests {
    use super::super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_home(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "cs-profiles-{}-{}-{}",
            tag,
            std::process::id(),
            nanos
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn corrupt_profiles_and_incompatible_settings_are_never_overwritten() {
        let cfg = ShieldConfig::from_home(temp_home("corrupt"));
        fs::create_dir_all(&cfg.config_dir).unwrap();
        fs::write(profiles_path(&cfg), "{").unwrap();
        sync_primary_on_setup(&cfg, "1.2.3.4", 7897, "UTC", None);
        assert!(!switch_active_profile_paused(&cfg, "primary").ok);
        assert!(rotate_profile_store_uuid(&cfg, "primary").is_err());
        assert_eq!(fs::read(profiles_path(&cfg)).unwrap(), b"{");
        let path = cfg.home_dir.join("settings.json");
        for value in ["[]", r#"{"env":null}"#, r#"{"sandbox":false}"#, "{"] {
            fs::write(&path, value).unwrap();
            assert!(ensure_profile_cli_settings(&cfg.home_dir, &cfg, &active_profile(&cfg)).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), value);
        }
        fs::remove_dir_all(cfg.home_dir).unwrap();
    }

    #[test]
    fn adoption_cannot_overwrite_a_different_binding_after_a_probe() {
        let home = crate::TestTempPath(temp_home("changed-binding"));
        let cfg = ShieldConfig::from_home(home.0.clone());
        let mut before = active_profile(&cfg);
        before.proxy_port = 7898;
        let input = ProfileUpsertInput {
            id: Some(before.id.clone()), name: before.name.clone(), color: before.color.clone(),
            expected_ip: "192.0.2.5".into(), proxy_port: before.proxy_port, target_tz: before.target_tz.clone(),
            mihomo_group: None, mihomo_node: None,
        };
        let out = upsert_if_current(&cfg, input, Some(&before));
        assert!(!out.ok && out.message.contains("已变化"));
        assert!(!cfg.config_dir.join("profiles.json").exists());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn isolated_profiles_reject_invalid_or_reused_browser_stores() {
        let home = crate::TestTempPath(temp_home("store-identity"));
        let cfg = ShieldConfig::from_home(home.to_path_buf());
        let mut store = initial_store(&cfg);
        let mut other = store.profiles[0].clone();
        other.id = "id-shared".into();
        other.is_primary = false;
        other.cli_config_dir = Some(cfg.config_dir.join("profiles/id-shared/claude-home").display().to_string());
        store.profiles.push(other);
        for invalid in [DEFAULT_PRIMARY_STORE_UUID.to_ascii_uppercase(), "broken".into()] {
            store.profiles[1].store_uuid = invalid;
            save_profiles(&cfg, &store).unwrap();
            assert!(load_profiles_strict(&cfg).is_err());
        }
        store.profiles[1].store_uuid = generate_uuid_v4();
        save_profiles(&cfg, &store).unwrap();
        assert_eq!(load_profiles_strict(&cfg).unwrap().profiles.len(), 2);
        let cli = store.profiles[1].cli_config_dir.take();
        save_profiles(&cfg, &store).unwrap();
        assert!(load_profiles_strict(&cfg).is_err());
        store.profiles[1].cli_config_dir = cli;
        store.profiles[1].id = PRIMARY_PROFILE_ID.to_ascii_uppercase();
        save_profiles(&cfg, &store).unwrap();
        assert!(load_profiles_strict(&cfg).is_err());
        store.profiles[1].id = "id-shared".into();
        store.active_profile_id = "ID-SHARED".into();
        save_profiles(&cfg, &store).unwrap();
        assert!(load_profiles_strict(&cfg).is_err());
    }

    #[test]
    fn upgrades_existing_single_config_preserving_legacy_aegis_uuid() {
        let home = temp_home("legacy");
        let cfg_dir = home.join(".config/claude-guard");
        fs::create_dir_all(&cfg_dir).expect("mkdir");
        fs::write(cfg_dir.join("expected_ip"), "45.77.12.34\n").expect("ip");
        fs::write(cfg_dir.join("target_tz"), "Asia/Tokyo\n").expect("tz");

        let cfg = ShieldConfig::from_home(home.clone());
        let store = load_profiles(&cfg);
        assert_eq!(store.profiles.len(), 1);
        assert_eq!(store.active_profile_id, PRIMARY_PROFILE_ID);
        assert_eq!(store.profiles[0].store_uuid, DEFAULT_PRIMARY_STORE_UUID);
        assert_eq!(store.profiles[0].expected_ip, "45.77.12.34");
        assert!(store.profiles[0].cli_config_dir.is_none());

        let _ = fs::remove_dir_all(&home);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn vpn_profile_roundtrip_requires_gate_and_clears_selectors() {
        let home = temp_home("vpn");
        let cfg = ShieldConfig::from_home(home.clone());
        let mut disabled = cfg.clone();
        disabled.gate_enabled = false;
        let input = |id, proxy_port| ProfileUpsertInput {
            id,
            name: "VPN".into(),
            color: "jade".into(),
            expected_ip: "203.0.113.10".into(),
            proxy_port,
            target_tz: "Asia/Tokyo".into(),
            mihomo_group: Some("Proxy".into()),
            mihomo_node: Some("Tokyo".into()),
        };
        assert!(!upsert_profile(&disabled, input(None, 0)).ok);
        assert!(!upsert_profile(&cfg, input(None, cfg.gate_port)).ok);
        let created = upsert_profile(&cfg, input(None, 7897));
        assert!(created.ok);
        let id = created.store.profiles[1].id.clone();
        assert!(upsert_profile(&cfg, input(Some(id.clone()), 0)).ok);
        assert!(!switch_active_profile_paused(&disabled, &id).ok);
        assert!(switch_active_profile_paused(&cfg, &id).ok);
        let fresh = ShieldConfig::from_home(home.clone());
        assert_eq!(fresh.proxy_port, 0);
        assert_eq!(fresh.client_proxy_port(), cfg.gate_port);
        let active = active_profile(&fresh);
        assert_eq!(active.id, id);
        assert_eq!(active.proxy_port, 0);
        assert!(active.mihomo_group.is_none() && active.mihomo_node.is_none());
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn create_switch_and_delete_isolated_profiles_roundtrip() {
        let home = temp_home("crud");
        let cfg = ShieldConfig::from_home(home.clone());
        sync_primary_on_setup(
            &cfg,
            "45.77.12.34",
            7897,
            "America/Los_Angeles",
            Some("主力 · 洛杉矶"),
        );

        let created = upsert_profile(
            &cfg,
            ProfileUpsertInput {
                id: None,
                name: "工作备用 · 东京".to_string(),
                color: "indigo".to_string(),
                expected_ip: "104.28.1.9".to_string(),
                proxy_port: 7898,
                target_tz: "Asia/Tokyo".to_string(),
                mihomo_group: Some("Proxy".to_string()),
                mihomo_node: Some("🇯🇵 日本 01".to_string()),
            },
        );
        assert!(created.ok);
        assert_eq!(
            created.store.profiles[1].mihomo_node.as_deref(),
            Some("🇯🇵 日本 01")
        );

        // A second identity on the primary's exit IP is allowed with an explicit shared-exit notice
        // and still gets its own isolated Aegis container UUID and CLI config dir.
        let shared = upsert_profile(
            &cfg,
            ProfileUpsertInput {
                id: None,
                name: "备用 · 同出口".into(),
                color: "coral".into(),
                expected_ip: "45.77.12.34".into(),
                proxy_port: 7897,
                target_tz: "America/Los_Angeles".into(),
                mihomo_group: None,
                mihomo_node: None,
            },
        );
        assert!(shared.ok && shared.message.contains("共用出口"));
        assert_eq!(shared.store.profiles.len(), 3);
        let shared_prof = shared.store.profiles[2].clone();
        assert_ne!(shared_prof.store_uuid, DEFAULT_PRIMARY_STORE_UUID);
        assert!(shared_prof.cli_config_dir.is_some());
        assert!(delete_profile(&cfg, &shared_prof.id).ok);
        assert_eq!(created.store.profiles.len(), 2);
        let second = created.store.profiles[1].clone();
        assert_ne!(second.store_uuid, DEFAULT_PRIMARY_STORE_UUID);
        assert!(second.cli_config_dir.is_some());

        // Binding-only edit of the ACTIVE identity must leave the live network files alone.
        fs::write(cfg.config_dir.join("last_telemetry.json"), "{}").expect("seed cache");
        let primary = load_profiles(&cfg)
            .profiles
            .into_iter()
            .find(|p| p.is_primary)
            .expect("primary");
        let bound = upsert_profile(
            &cfg,
            ProfileUpsertInput {
                id: Some(primary.id.clone()),
                name: primary.name.clone(),
                color: primary.color.clone(),
                expected_ip: primary.expected_ip.clone(),
                proxy_port: primary.proxy_port,
                target_tz: primary.target_tz.clone(),
                mihomo_group: Some("Proxy".into()),
                mihomo_node: Some("🇺🇸 美国 01".into()),
            },
        );
        assert!(bound.ok);
        assert!(
            cfg.config_dir.join("last_telemetry.json").exists(),
            "binding-only edit wiped the telemetry cache"
        );

        // Editing without touching the binding keeps it; "" clears it.
        let keep = upsert_profile(
            &cfg,
            ProfileUpsertInput {
                id: Some(second.id.clone()),
                name: second.name.clone(),
                color: second.color.clone(),
                expected_ip: second.expected_ip.clone(),
                proxy_port: 7898,
                target_tz: "Asia/Tokyo".into(),
                mihomo_group: None,
                mihomo_node: None,
            },
        );
        assert_eq!(
            keep.store.profiles[1].mihomo_node.as_deref(),
            Some("🇯🇵 日本 01")
        );

        let switched = switch_active_profile(&cfg, &second.id);
        assert!(switched.ok);
        assert!(switched.message.contains("日本 01"));
        assert_eq!(switched.store.active_profile_id, second.id);
        let reloaded = ShieldConfig::from_home(home.clone());
        assert_eq!(reloaded.expected_ip, "104.28.1.9");
        assert_eq!(reloaded.proxy_port, 7898);
        assert_eq!(reloaded.target_tz, "Asia/Tokyo");

        let del_primary = delete_profile(&reloaded, PRIMARY_PROFILE_ID);
        assert!(!del_primary.ok);

        let in_use = delete_profile(&reloaded, &second.id);
        assert!(!in_use.ok, "deleting the space you're in must be refused");
        assert!(switch_active_profile(&reloaded, PRIMARY_PROFILE_ID).ok);
        let deleted = delete_profile(&reloaded, &second.id);
        assert!(deleted.ok);
        assert_eq!(deleted.store.profiles.len(), 1);
        assert_eq!(deleted.store.active_profile_id, PRIMARY_PROFILE_ID);

        let _ = fs::remove_dir_all(&home);
    }
}
