use super::{
    is_safe_profile_id, profile_settings_bytes, IdentityProfile, ProfileStoreSnapshot,
    PROFILES_FILE,
};
use crate::{config::ShieldConfig, fs_atomic::write_atomic};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub(crate) const JOURNAL: &str = "profile-rollback.json";
const FLAT: [&str; 3] = ["expected_ip", "proxy_port", "target_tz"];

// Keep setup in the same journal as profile edits. These are fixed leaf names,
// never paths supplied by the journal. Setup backs up CLI settings separately.
#[cfg(unix)]
const SETUP_FILES: [&str; 11] = [
    FLAT[0], FLAT[1], FLAT[2], "gate_port", "gate_enabled", "gate_keep_alive",
    "gate_block_telemetry", "oauth_browser_mode", "hide_original", PROFILES_FILE, "setup_complete",
];

#[cfg(unix)]
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SetupUndo {
    setup_files: [Option<String>; SETUP_FILES.len()],
}

#[derive(Serialize, Deserialize)]
struct Undo {
    id: String,
    settings: Option<String>,
    network: Option<[Option<String>; 3]>,
    profiles: Option<String>,
}

fn settings_path(home: &Path, dir: &Path, id: &str) -> io::Result<PathBuf> {
    if !is_safe_profile_id(id) {
        return Err(io::Error::other("空间编号无效"));
    }
    let root = if id == super::PRIMARY_PROFILE_ID {
        home.join(".claude")
    } else {
        dir.join("profiles").join(id).join("claude-home")
    };
    Ok(root.join("settings.json"))
}

fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => fs::read_to_string(path).map(Some),
        Ok(_) => Err(io::Error::other(format!(
            "配置不是普通文件：{}",
            path.display()
        ))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn restore(path: &Path, value: &Option<String>) -> io::Result<()> {
    if read(path)? == *value {
        return Ok(());
    }
    match value {
        Some(s) => write_atomic(path, s.as_bytes(), 0o600),
        None => fs::remove_file(path),
    }
}

pub(super) fn lock(dir: &Path) -> io::Result<crate::platform::OperationLock> {
    let lock = crate::platform::open_private_lock(&dir.join("profiles.lock"))?;
    crate::platform::OperationLock::acquire(lock)
}

// A remaining journal always means roll back. Only its owner may retire it.
pub(super) fn recover_locked(home: &Path, dir: &Path) -> io::Result<()> {
    let journal = dir.join(JOURNAL);
    let Some(raw) = read(&journal)? else {
        return Ok(());
    };
    // Missing keys must not decode as instructions to remove existing files.
    let data: serde_json::Value = serde_json::from_str(&raw)?;
    #[cfg(unix)]
    if data.get("setup_files").is_some() {
        let undo: SetupUndo = serde_json::from_value(data)?;
        for (name, value) in SETUP_FILES.iter().zip(&undo.setup_files) {
            restore(&dir.join(name), value)?;
        }
        return fs::remove_file(journal);
    }
    if ["settings", "network", "profiles"]
        .iter()
        .any(|k| data.get(k).is_none())
    {
        return Err(io::Error::other("空间恢复记录不完整"));
    }
    let undo: Undo = serde_json::from_value(data)?;
    restore(&settings_path(home, dir, &undo.id)?, &undo.settings)?;
    if let Some(old) = undo.network {
        for (name, value) in FLAT.iter().zip(old) {
            restore(&dir.join(name), &value)?;
        }
    }
    restore(&dir.join(PROFILES_FILE), &undo.profiles)?;
    fs::remove_file(journal)
}

pub(crate) fn recover(home: &Path, dir: &Path) -> io::Result<()> {
    if !dir.join(JOURNAL).try_exists()? {
        return Ok(());
    }
    let _lock = lock(dir)?;
    recover_locked(home, dir)
}

#[cfg(unix)]
fn publish_setup(
    cfg: &ShieldConfig,
    proposed: &[String; SETUP_FILES.len()],
    mut write: impl FnMut(&Path, &[u8]) -> io::Result<()>,
) -> io::Result<()> {
    let dir = &cfg.config_dir;
    let mut prior = [const { None }; SETUP_FILES.len()];
    for (name, saved) in SETUP_FILES.iter().zip(&mut prior) {
        *saved = read(&dir.join(name))?;
    }
    let journal = dir.join(JOURNAL);
    let undo = SetupUndo { setup_files: prior };
    write_atomic(&journal, &serde_json::to_vec(&undo)?, 0o600)?;
    let apply = (|| {
        for (name, value) in SETUP_FILES.iter().zip(proposed) {
            write(&dir.join(name), value.as_bytes())?;
        }
        fs::remove_file(journal)
    })();
    if let Err(e) = apply {
        recover_locked(&cfg.home_dir, dir)
            .map_err(|rollback| io::Error::other(format!("{e}，旧配置待恢复：{rollback}")))?;
        return Err(e);
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) fn save_setup(
    cfg: &ShieldConfig, opts: &crate::setup::SetupOptions, ip: &str, tz: &str,
    gate_port: u16, oauth: &str, original: &IdentityProfile,
) -> Result<(), String> {
    let (_lock, mut store) = super::locked_profiles(cfg)?;
    let profile = store.profiles.iter_mut().find(|p| p.id == store.active_profile_id)
        .filter(|p| *p == original).ok_or("身份空间已变化，请重新确认设置。")?;
    profile.expected_ip = ip.to_owned();
    profile.target_tz = tz.to_owned();
    profile.proxy_port = opts.proxy_port;
    if opts.proxy_port == 0 {
        profile.mihomo_group = None;
        profile.mihomo_node = None;
    }
    if let Some(name) = opts.profile_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        profile.name = name.to_owned();
    }
    let bit = |value: bool| if value { "1\n".to_string() } else { "0\n".to_string() };
    let files = [
        format!("{ip}\n"), format!("{}\n", opts.proxy_port), format!("{tz}\n"), format!("{gate_port}\n"),
        bit(opts.enable_proxy_gate), bit(opts.gate_keep_alive), bit(opts.gate_block_telemetry),
        format!("{oauth}\n"), bit(opts.hide_original), serde_json::to_string_pretty(&store).map_err(|e| e.to_string())?, bit(true),
    ];
    publish_setup(cfg, &files, |path, data| write_atomic(path, data, 0o600))
        .map_err(|e| format!("无法保存身份空间设置：{e}"))?;
    ShieldConfig::invalidate_cache();
    crate::exit_lease::invalidate_verified_exit_lease(cfg);
    Ok(())
}

pub(super) fn apply(
    cfg: &ShieldConfig,
    store: &ProfileStoreSnapshot,
    target: &IdentityProfile,
    network: bool,
) -> Result<(), String> {
    if let Err(e) = publish(cfg, store, target, network, |path, bytes| {
        write_atomic(path, bytes, 0o600)
    }) {
        return Err(format!("无法保存身份空间：{e}"));
    }
    ShieldConfig::invalidate_cache();
    if network {
        crate::exit_lease::invalidate_verified_exit_lease(cfg);
    }
    Ok(())
}

fn publish(
    cfg: &ShieldConfig,
    store: &ProfileStoreSnapshot,
    target: &IdentityProfile,
    network: bool,
    mut write: impl FnMut(&Path, &[u8]) -> io::Result<()>,
) -> io::Result<()> {
    let dir = &cfg.config_dir;
    let path = settings_path(&cfg.home_dir, dir, &target.id)?;
    if target
        .cli_config_dir
        .as_deref()
        .map(Path::new)
        .is_some_and(|p| Some(p) != path.parent())
    {
        return Err(io::Error::other("命令行目录与空间不一致"));
    }
    let undo = Undo {
        id: target.id.clone(),
        settings: read(&path)?,
        network: if network {
            Some([
                read(&dir.join(FLAT[0]))?,
                read(&dir.join(FLAT[1]))?,
                read(&dir.join(FLAT[2]))?,
            ])
        } else {
            None
        },
        profiles: read(&dir.join(PROFILES_FILE))?,
    };
    let value = serde_json::from_str(undo.settings.as_deref().unwrap_or("{}"))?;
    let mut updated = cfg.clone();
    updated.proxy_port = target.proxy_port;
    let settings = profile_settings_bytes(value, &updated, target)?;
    let profiles = serde_json::to_vec_pretty(store)?;
    let journal = dir.join(JOURNAL);
    crate::fs_atomic::ensure_dir_private(dir)?;
    write_atomic(&journal, &serde_json::to_vec(&undo)?, 0o600)?;
    let result = (|| {
        write(&path, &settings)?;
        if network {
            let values = [
                &target.expected_ip,
                &target.proxy_port.to_string(),
                &target.target_tz,
            ];
            for (key, val) in FLAT.iter().zip(values) {
                write(&dir.join(key), format!("{val}\n").as_bytes())?;
            }
        }
        write(&dir.join(PROFILES_FILE), &profiles)?;
        fs::remove_file(&journal)
    })();
    if let Err(error) = result {
        recover_locked(&cfg.home_dir, dir)
            .map_err(|e| io::Error::other(format!("{error}，旧配置待恢复：{e}")))?;
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{active_profile, initial_store};

    #[cfg(unix)]
    #[test]
    fn interrupted_setup_restores_every_setting_and_the_original_identity_together() {
        let home = crate::TestTempPath(std::env::temp_dir().join(format!("setup-publish-{}", std::process::id())));
        fs::create_dir(&*home).unwrap();
        let cfg = ShieldConfig::from_home(home.to_path_buf());
        let dir = &cfg.config_dir;
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("expected_ip"), "192.0.2.12\n").unwrap();
        fs::write(dir.join("gate_enabled"), "1\n").unwrap();
        fs::write(dir.join(PROFILES_FILE), "original profile").unwrap();
        let proposed = std::array::from_fn(|i| format!("value-{i}"));
        for interrupted in [false, true] {
            for fail_at in 1..=SETUP_FILES.len() {
                let mut index = 0;
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    publish_setup(&cfg, &proposed, |path, bytes| {
                        index += 1;
                        if index == fail_at && !interrupted {
                            return Err(io::Error::other("simulated write error"));
                        }
                        write_atomic(path, bytes, 0o600)?;
                        assert!(index != fail_at, "simulated exit");
                        Ok(())
                    })
                }));
                assert!(matches!((interrupted, result), (true, Err(_)) | (false, Ok(Err(_)))));
                assert_eq!(dir.join(JOURNAL).exists(), interrupted);
                let fresh = ShieldConfig::from_home(home.to_path_buf());
                assert_eq!(fresh.expected_ip, "192.0.2.12");
                assert!(fresh.gate_enabled);
                assert_eq!(fs::read_to_string(dir.join(PROFILES_FILE)).unwrap(), "original profile");
                for name in SETUP_FILES {
                    if !["expected_ip", "gate_enabled", PROFILES_FILE].contains(&name) {
                        assert!(!dir.join(name).exists(), "{name}");
                    }
                }
                assert!(!dir.join(JOURNAL).exists());
            }
        }
    }

    #[test]
    fn every_publish_failure_and_interruption_restores_the_last_commit() {
        let home = std::env::temp_dir().join(format!(
            "profile-undo-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dir = home.join(".config/claude-guard");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir(home.join(".claude")).unwrap();
        fs::write(dir.join("expected_ip"), "203.0.113.1").unwrap();
        fs::write(home.join(".claude/settings.json"), r#"{"theme":"light"}"#).unwrap();
        let cfg = ShieldConfig::from_home(home.clone());
        let mut store = initial_store(&cfg);
        let old = store.profiles[0].clone();
        store.profiles[0].expected_ip = "203.0.113.2".into();
        store.profiles[0].proxy_port = 8111;
        store.profiles[0].target_tz = "Asia/Tokyo".into();
        for interrupted in [false, true] {
            for fail_at in 1..=5 {
                let mut index = 0;
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    publish(&cfg, &store, &store.profiles[0], true, |path, bytes| {
                        index += 1;
                        if index == fail_at && !interrupted {
                            return Err(io::Error::other("simulated write error"));
                        }
                        write_atomic(path, bytes, 0o600)?;
                        assert!(index != fail_at, "simulated exit after publish");
                        Ok(())
                    })
                }));
                assert!(matches!(
                    (interrupted, result),
                    (true, Err(_)) | (false, Ok(Err(_)))
                ));
                assert_eq!(dir.join(JOURNAL).exists(), interrupted);
                let fresh = ShieldConfig::from_home(home.clone());
                assert_eq!(active_profile(&fresh), old);
                for name in [JOURNAL, PROFILES_FILE, "proxy_port", "target_tz"] {
                    assert!(!dir.join(name).exists(), "{name}");
                }
                assert_eq!(
                    fs::read(home.join(".claude/settings.json")).unwrap(),
                    br#"{"theme":"light"}"#
                );
            }
        }
        fs::write(dir.join(JOURNAL), r#"{"id":"primary"}"#).unwrap();
        assert!(!ShieldConfig::from_home(home.clone()).is_ip_configured());
        assert!(home.join(".claude/settings.json").is_file());
        fs::write(dir.join(JOURNAL), "{").unwrap();
        assert!(!ShieldConfig::from_home(home.clone()).is_ip_configured());
        assert!(dir.join(JOURNAL).is_file());
        fs::remove_dir_all(home).unwrap();
    }
}
