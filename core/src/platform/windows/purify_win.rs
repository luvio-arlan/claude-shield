use super::app_data;
use crate::{
    config::ShieldConfig,
    profiles::IdentityProfile,
    space_purify::{PurifyCategoryReport, PurifyItem},
    space_purify_scan::keychain_services_for_profile,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_NOT_FOUND},
    Security::Credentials::*,
};

pub fn primary_desktop_aux_paths(home: &Path) -> Vec<PathBuf> {
    let local = app_data(home, true);
    let mut paths = vec![local.join("AnthropicClaude/Cache")];
    if let Ok(rd) = fs::read_dir(local.join("Packages")) {
        for e in rd.flatten() {
            if crate::platform::windows_contract::is_claude_desktop_package_name(&e.file_name().to_string_lossy()) {
                paths.push(e.path().join("LocalCache/Roaming/Claude"));
            }
        }
    }
    paths
}
pub fn find_aegis_webkit_store_dir(home: &Path, uuid: &str) -> Option<PathBuf> {
    if !crate::space_purify::is_valid_uuid(uuid) {
        return None;
    }
    let dir = super::aegis_win::profiles_root(home).join(uuid);
    dir.is_dir().then_some(dir)
}
fn credentials(cfg: &ShieldConfig, p: &IdentityProfile, delete: bool) -> io::Result<u32> {
    if !super::aegis_win::is_real_home(cfg) {
        return Ok(0);
    }
    let scoped = keychain_services_for_profile(cfg, p);
    let mut count = 0;
    let mut list = null_mut();
    if unsafe { CredEnumerateW(null(), 0, &mut count, &mut list) } == 0 {
        return if unsafe { GetLastError() } == ERROR_NOT_FOUND {
            Ok(0)
        } else {
            Err(io::Error::last_os_error())
        };
    }
    let mut hits = 0;
    let mut failure = None;
    for i in 0..count {
        let c = unsafe { &**list.add(i as usize) };
        if c.TargetName.is_null() {
            continue;
        }
        let mut len = 0;
        unsafe {
            while *c.TargetName.add(len) != 0 {
                len += 1;
            }
        }
        let name =
            String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(c.TargetName, len) })
                .to_ascii_lowercase();
        let secondary = name.starts_with("claude code-credentials-");
        let owned = scoped.iter().any(|(s, _)| name.eq_ignore_ascii_case(s))
            || (p.is_primary
                && !secondary
                && (name.starts_with("claude:") || name.starts_with("anthropic:")));
        if owned {
            if delete && unsafe { CredDeleteW(c.TargetName, c.Type, 0) } == 0 {
                failure = Some(io::Error::last_os_error());
                break;
            }
            hits += 1;
        }
    }
    unsafe {
        CredFree(list.cast());
    }
    failure.map_or(Ok(hits), Err)
}
pub(crate) fn scan_keychain_category(
    cfg: &ShieldConfig,
    p: &IdentityProfile,
) -> PurifyCategoryReport {
    let (n, summary) = match credentials(cfg, p, false) {
        Ok(n) => (n, format!("检测到 {n} 份旧登录凭据")),
        Err(e) => (1, format!("无法核验系统凭据：{e}")),
    };
    let items = if n == 0 {
        vec![]
    } else {
        vec![PurifyItem {
            id: "windows_credentials".into(),
            label: summary.clone(),
            tier: 1,
            bytes: 0,
            count: n,
            kind: "keychain".into(),
        }]
    };
    PurifyCategoryReport {
        id: "keychain".into(),
        title: "Windows 凭据管理器".into(),
        summary,
        tier1_count: n,
        tier2_count: 0,
        bytes: 0,
        items,
    }
}
pub(crate) fn remove_credentials(cfg: &ShieldConfig, p: &IdentityProfile) -> io::Result<u32> {
    credentials(cfg, p, true)
}
