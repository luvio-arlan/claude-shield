mod common;

use common::TempPath;
use claude_shield_core::{config::ShieldConfig, profiles::*};
use std::{fs, path::Path};

fn input(id: Option<String>) -> ProfileUpsertInput {
    ProfileUpsertInput {
        id,
        name: "工作".into(),
        color: "jade".into(),
        expected_ip: "203.0.113.7".into(),
        proxy_port: 7898,
        target_tz: "Asia/Tokyo".into(),
        mihomo_group: None,
        mihomo_node: None,
    }
}

#[test]
fn failed_switch_and_edits_preserve_disk_and_return_original_snapshot() {
    let home = TempPath(std::env::temp_dir().join(format!(
        "shield-profile-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )));
    let dir = home.join(".config/claude-guard");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("expected_ip"), "203.0.113.6").unwrap();
    let cfg = ShieldConfig::from_home(home.to_path_buf());
    let created = upsert_profile(&cfg, input(None));
    assert!(created.ok);
    let target = &created.store.profiles[1];
    let before = fs::read(dir.join("profiles.json")).unwrap();
    let settings = Path::new(target.cli_config_dir.as_ref().unwrap()).join("settings.json");
    fs::write(&settings, "{").unwrap();
    let result = switch_active_profile(&cfg, &target.id);
    assert!(!result.ok);
    assert_eq!(result.store.active_profile_id, "primary");
    let fresh = ShieldConfig::from_home(home.to_path_buf());
    assert_eq!(active_profile(&fresh).id, "primary");
    assert_eq!(fs::read(&settings).unwrap(), b"{");
    let mut edit = input(Some(target.id.clone()));
    edit.name = "修改".into();
    assert!(!upsert_profile(&fresh, edit).ok);
    fs::create_dir_all(home.join(".claude/settings.json")).unwrap();
    assert!(!upsert_profile(&fresh, input(Some("primary".into()))).ok);
    let queue = claude_shield_core::space_purify::pending_webkit_purges_path(&cfg);
    fs::create_dir_all(queue).unwrap();
    assert!(!delete_profile(&fresh, &target.id).ok);
    assert_eq!(fs::read(&settings).unwrap(), b"{");
    assert_eq!(fs::read(dir.join("profiles.json")).unwrap(), before);
    fs::remove_dir_all(dir.join("profiles")).unwrap();
    fs::write(dir.join("profiles"), "unavailable").unwrap();
    assert!(!upsert_profile(&fresh, input(None)).ok);
    assert_eq!(fs::read(dir.join("profiles.json")).unwrap(), before);
    assert_eq!(fs::read(dir.join("expected_ip")).unwrap(), b"203.0.113.6");
}
