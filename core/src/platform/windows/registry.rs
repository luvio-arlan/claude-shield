use crate::config::ShieldConfig;
use serde::{Deserialize, Serialize};
use std::{io, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_PATH_NOT_FOUND},
    System::Registry::*,
};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Value {
    pub kind: u32,
    pub text: String,
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn check(rc: u32) -> io::Result<()> {
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(rc as i32))
    }
}
pub fn read_from(root: HKEY, key: &str, name: &str) -> io::Result<Option<Value>> {
    let key = wide(key);
    let name = wide(name);
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let mut bytes = 0;
    let mut kind = 0;
    let rc = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            name.as_ptr(),
            flags,
            &mut kind,
            null_mut(),
            &mut bytes,
        )
    };
    if matches!(rc, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(None);
    }
    check(rc)?;
    if bytes > 1024 * 1024 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = vec![0u16; (bytes as usize).div_ceil(2)];
    check(unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            name.as_ptr(),
            flags,
            &mut kind,
            data.as_mut_ptr().cast(),
            &mut bytes,
        )
    })?;
    let s = String::from_utf16(&data[..bytes as usize / 2]).map_err(io::Error::other)?;
    Ok(Some(Value {
        kind,
        text: s.trim_end_matches('\0').into(),
    }))
}
pub fn read(key: &str, name: &str) -> io::Result<Option<Value>> {
    read_from(HKEY_CURRENT_USER, key, name)
}
pub fn subkeys(root: HKEY, key: &str) -> Vec<String> {
    const MAX_SUBKEYS: u32 = 4096;
    let key = wide(key);
    let mut hkey: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(root, key.as_ptr(), 0, KEY_READ, &mut hkey) } != 0 || hkey.is_null() {
        return Vec::new();
    }
    let mut names = Vec::new();
    let mut buf = [0u16; 260];
    for idx in 0..MAX_SUBKEYS {
        let mut len = buf.len() as u32;
        let rc = unsafe {
            RegEnumKeyExW(
                hkey,
                idx,
                buf.as_mut_ptr(),
                &mut len,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if rc == ERROR_NO_MORE_ITEMS {
            break;
        }
        if rc == 0 {
            names.push(String::from_utf16_lossy(&buf[..len as usize]));
        } else if rc != ERROR_MORE_DATA {
            break;
        }
    }
    unsafe {
        RegCloseKey(hkey);
    }
    names
}
fn write(key: &str, name: &str, value: Option<&Value>) -> io::Result<()> {
    let key = wide(key);
    let name = wide(name);
    if let Some(v) = value {
        let data = wide(&v.text);
        check(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                v.kind,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        })
    } else {
        let rc = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        if matches!(rc, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
            Ok(())
        } else {
            check(rc)
        }
    }
}
pub fn update_path_prepend(cfg: &ShieldConfig, segment: &str) -> io::Result<()> {
    if !crate::aegis_install::is_real_home(cfg) {
        return Ok(());
    }
    let old = read("Environment", "Path")?.unwrap_or(Value { kind: 2, text: String::new() });
    let mut parts: Vec<&str> = old
        .text
        .split(';')
        .filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case(segment))
        .collect();
    parts.insert(0, segment);
    let next = Value { kind: old.kind, text: parts.join(";") };
    if old != next {
        write("Environment", "Path", Some(&next))?;
    }
    Ok(())
}

pub fn remove_path_segment(cfg: &ShieldConfig, segment: &str) -> io::Result<()> {
    if !crate::aegis_install::is_real_home(cfg) {
        return Ok(());
    }
    let Some(old) = read("Environment", "Path")? else {
        return Ok(());
    };
    let parts: Vec<&str> = old
        .text
        .split(';')
        .filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case(segment))
        .collect();
    let next = Value { kind: old.kind, text: parts.join(";") };
    if old != next {
        write("Environment", "Path", Some(&next))?;
    }
    let bak = cfg.config_dir.join("backup/registry/Environment/Path.json");
    let applied = bak.with_extension("applied");
    let _ = std::fs::remove_file(&applied);
    let _ = std::fs::remove_file(&bak);
    Ok(())
}

pub fn update(cfg: &ShieldConfig, key: &str, name: &str, value: Value) -> io::Result<()> {
    if !crate::aegis_install::is_real_home(cfg) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let path = cfg
        .config_dir
        .join("backup/registry")
        .join(key)
        .join(format!("{name}.json"));
    let old = read(key, name)?;
    if old.as_ref() == Some(&value) {
        return Ok(());
    }
    let applied = path.with_extension("applied");
    if path.try_exists()? {
        let original: Option<Value> = serde_json::from_slice(&std::fs::read(&path)?)?;
        if old != original
            && (!applied.try_exists()?
                || old != Some(serde_json::from_slice(&std::fs::read(&applied)?)?))
        {
            return Err(io::Error::other("注册表设置已被修改，已保留当前值和备份"));
        }
    } else {
        let bytes = serde_json::to_vec(&old)?;
        crate::fs_atomic::write_atomic(&path, &bytes, 0o600)?;
    }
    crate::fs_atomic::write_atomic(&applied, &serde_json::to_vec(&value)?, 0o600)?;
    write(key, name, Some(&value))
}
pub fn restore(cfg: &ShieldConfig, key: &str, name: &str) -> io::Result<()> {
    if !crate::aegis_install::is_real_home(cfg) {
        return Ok(());
    }
    let path = cfg
        .config_dir
        .join("backup/registry")
        .join(key)
        .join(format!("{name}.json"));
    if !path.try_exists()? {
        return Ok(());
    }
    let old: Option<Value> = serde_json::from_slice(&std::fs::read(&path)?)?;
    let applied = path.with_extension("applied");
    let current = read(key, name)?;
    if current != old {
        if !applied.try_exists()?
            || current != Some(serde_json::from_slice(&std::fs::read(&applied)?)?)
        {
            return Err(io::Error::other("注册表设置已被修改，已保留当前值和备份"));
        }
        write(key, name, old.as_ref())?;
    }
    if applied.try_exists()? {
        std::fs::remove_file(applied)?;
    }
    std::fs::remove_file(path)
}
