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

pub(super) fn lock(dir: &Path) -> io::Result<fs::File> {
    let lock = crate::platform::open_private_lock(&dir.join("profiles.lock"))?;
    lock.lock()?;
    Ok(lock)
}

// A remaining journal always means roll back. Only its owner may retire it.
pub(super) fn recover_locked(home: &Path, dir: &Path) -> io::Result<()> {
    let journal = dir.join(JOURNAL);
    let Some(raw) = read(&journal)? else {
        return Ok(());
    };
    // Missing keys must not decode as instructions to remove existing files.
    let data: serde_json::Value = serde_json::from_str(&raw)?;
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

pub(super) fn apply(
    cfg: &ShieldConfig,
    store: &ProfileStoreSnapshot,
    target: &IdentityProfile,
    network: bool,
) -> Result<(), String> {
    publish(cfg, store, target, network, |path, bytes| {
        write_atomic(path, bytes, 0o600)
    })
    .map(|()| {
        ShieldConfig::invalidate_cache();
        if network {
            let mut fresh = cfg.clone();
            fresh.expected_ip = target.expected_ip.clone();
            fresh.proxy_port = target.proxy_port;
            fresh.target_tz = target.target_tz.clone();
            crate::exit_lease::invalidate_verified_exit_lease(&fresh);
        }
    })
    .map_err(|e| format!("无法保存身份空间：{e}"))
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
