//! Only undo changes for which we have a setup record. Preserve anything
//! edited or removed by the user after installation.
use crate::{config::ShieldConfig, fs_atomic, profiles, setup::BackupMeta};
use serde_json::{json, Value};
use std::{
    io,
    path::{Path, PathBuf},
};

fn read_object(path: &Path) -> io::Result<Value> {
    let (file, _) = fs_atomic::open_regular_file(path)?;
    let value: Value = serde_json::from_reader(io::BufReader::new(file))?;
    if !value.is_object()
        || ["env", "sandbox"]
            .iter()
            .any(|k| value.get(*k).is_some_and(|v| !v.is_object()))
    {
        return Err(io::Error::other("终端配置格式不兼容"));
    }
    Ok(value)
}

pub(super) struct Change {
    path: PathBuf,
    before: Value,
    bytes: Vec<u8>,
}

impl Change {
    pub(super) fn apply(self) -> Result<(), String> {
        if read_object(&self.path).ok().as_ref() != Some(&self.before) {
            return Err("终端配置刚刚发生变化，已保留现有文件。请确认后重试。".into());
        }
        fs_atomic::write_atomic(&self.path, &self.bytes, 0o600)
            .map_err(|e| format!("无法还原终端配置，已保留备份：{e}"))
    }
}

pub(super) fn prepare(cfg: &ShieldConfig, meta: &BackupMeta) -> Result<Option<Change>, String> {
    let backup = cfg.config_dir.join("backup/settings.json.orig");
    let original = if meta.had_settings_file {
        read_object(&backup).map_err(|_| "无法读取原始终端配置，已保留当前配置和备份。")?
    } else {
        if !matches!(std::fs::symlink_metadata(&backup), Err(e) if e.kind() == io::ErrorKind::NotFound)
        {
            return Err("无法确认终端配置备份的来源，已保留当前配置和备份。".into());
        }
        if !meta.settings_backed_up {
            return Ok(None);
        }
        json!({})
    };

    let path = cfg.home_dir.join(".claude/settings.json");
    let mut current = match read_object(&path) {
        Ok(value) => value,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("当前终端配置无法安全读取，已保留备份。".into()),
    };
    // The primary CLI directory belongs to the primary space even while a
    // secondary space is active. Use the primary timezone and the live gate port.
    let fresh = ShieldConfig::from_home(cfg.home_dir.clone());
    let primary = profiles::load_profiles_strict(&fresh)?
        .profiles
        .into_iter()
        .find(|p| p.is_primary)
        .ok_or("无法确定主空间配置，已保留备份。")?;
    let generated =
        profiles::profile_settings_bytes(json!({}), &fresh, &primary).map_err(|e| e.to_string())?;
    let injected: Value = serde_json::from_slice(&generated).map_err(|e| e.to_string())?;
    let before = current.clone();
    if !merge(&mut current, &original, &injected) {
        return Ok(None);
    }
    let mut bytes = serde_json::to_vec_pretty(&current).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    Ok(Some(Change {
        path,
        before,
        bytes,
    }))
}

fn merge(current: &mut Value, original: &Value, injected: &Value) -> bool {
    let Some(obj) = current.as_object_mut() else {
        return false;
    };
    let mut changed = false;
    for (section, keys) in [
        ("env", super::SHIELD_SETTINGS_ENV_KEYS),
        ("sandbox", &["enabled", "autoAllowBashIfSandboxed"][..]),
    ] {
        let Some(now) = obj.get_mut(section).and_then(Value::as_object_mut) else {
            continue;
        };
        let mut touched = false;
        for &key in keys {
            let Some(value) = now.get(key) else {
                continue;
            };
            if Some(value) != injected[section].get(key) {
                continue;
            }
            match original[section].get(key) {
                // Setup uses or_insert for this key, so a preexisting value is user's.
                Some(before) if before == value || key == "autoAllowBashIfSandboxed" => continue,
                Some(before) => {
                    now.insert(key.to_owned(), before.clone());
                }
                None => {
                    now.remove(key);
                }
            }
            touched = true;
        }
        if touched && now.is_empty() && original.get(section).is_none() {
            obj.remove(section);
        }
        changed |= touched;
    }
    changed
}
