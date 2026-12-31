//! Private, single-use handoff from the launcher to the matching Aegis store.
use super::{validate_launch_url, ShieldConfig, MAX_URL_LEN};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(unix)]
const INBOX_TTL: Duration = Duration::from_secs(120);
#[cfg(windows)]
const INBOX_TTL: Duration = Duration::from_secs(15 * 60);

pub fn inbox_dir(cfg: &ShieldConfig) -> PathBuf {
    cfg.config_dir.join("aegis").join("inbox")
}

/// A profile's ID survives a data reset. The WebKit store ID does not.
/// Record both before starting the daemon, which can outlive a space switch.
#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct InboxScope {
    pub(super) profile: String,
    pub(super) store: String,
}

pub(super) fn inbox_scope(cfg: &ShieldConfig) -> Result<InboxScope, String> {
    let active = crate::profiles::strict_active_profile(cfg)?;
    Ok(InboxScope {
        profile: active.id,
        store: active.store_uuid,
    })
}

#[cfg(unix)]
#[derive(Serialize, Deserialize)]
struct PendingLink {
    scope: InboxScope,
    url: String,
}

#[cfg(unix)]
fn private_root(cfg: &ShieldConfig, dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    [cfg.config_dir.join("aegis").as_path(), dir]
        .into_iter()
        .all(|p| {
            fs::symlink_metadata(p).is_ok_and(|m| {
                m.is_dir() && m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o077 == 0
            })
        })
}

// Only touch filenames produced by this queue. Interrupted writes and claims
// are hidden, so a normal drain would never see them.
#[cfg(unix)]
fn is_queue_file(name: &str) -> bool {
    let digit = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some(claim) = name
        .strip_prefix(".claiming.")
        .and_then(|n| n.strip_suffix(".url"))
    {
        return claim
            .split_once('.')
            .is_some_and(|(pid, seq)| digit(pid) && digit(seq));
    }
    let name = name
        .strip_prefix('.')
        .and_then(|n| n.strip_suffix(".tmp"))
        .unwrap_or(name);
    let Some(stem) = name.strip_suffix(".url") else {
        return false;
    };
    let mut fields = stem.split('-');
    fields.next().is_some_and(|n| n.len() == 24 && digit(n))
        && fields.next().is_some_and(digit)
        && fields.next().is_some_and(digit)
        && fields.next().is_none()
}

#[cfg(unix)]
fn sweep(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        if !entry.file_name().to_str().is_some_and(is_queue_file) {
            continue;
        }
        if entry.metadata().is_ok_and(|m| {
            m.is_file()
                && m.modified()
                    .is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > INBOX_TTL))
        }) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(unix)]
pub(super) fn sweep_if_due(cfg: &ShieldConfig) {
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    let Ok(mut last) = LAST.try_lock() else {
        return;
    };
    if last.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
        return;
    }
    *last = Some(std::time::Instant::now());
    drop(last);
    let dir = inbox_dir(cfg);
    if private_root(cfg, &dir) {
        sweep(&dir);
    }
}

/// Atomically enqueue a URL for Aegis (0600 temp file + rename).
pub fn enqueue_url(cfg: &ShieldConfig, url: &str) -> Result<PathBuf, String> {
    enqueue_scoped(cfg, url, inbox_scope(cfg)?)
}

pub(super) fn enqueue_scoped(
    cfg: &ShieldConfig,
    url: &str,
    scope: InboxScope,
) -> Result<PathBuf, String> {
    static INBOX_SEQ: AtomicU64 = AtomicU64::new(0);
    let clean = validate_launch_url(url)?;
    let dir = inbox_dir(cfg);
    #[cfg(unix)]
    let payload = {
        if inbox_scope(cfg)? != scope {
            return Err("身份空间已切换，请在当前空间重试".into());
        }
        for subdir in [cfg.config_dir.join("aegis"), dir.clone()] {
            if fs::symlink_metadata(&subdir).is_ok_and(|m| !m.is_dir()) {
                return Err("Aegis 收件箱路径异常，已停止写入".into());
            }
            crate::fs_atomic::ensure_dir_private(&subdir)
                .map_err(|e| format!("无法保护 Aegis 收件箱: {e}"))?;
        }
        if !private_root(cfg, &dir) {
            return Err("Aegis 收件箱权限异常，已停止写入".into());
        }
        sweep(&dir);
        serde_json::to_vec(&PendingLink { scope, url: clean }).map_err(|_| "无法保存链接")?
    };
    #[cfg(windows)]
    let payload = {
        let _ = scope;
        fs::create_dir_all(&dir).map_err(|e| format!("无法创建 Aegis 收件箱: {}", e))?;
        crate::platform::set_file_private_mode(&dir, 0o700);
        clean.into_bytes()
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = INBOX_SEQ.fetch_add(1, Ordering::Relaxed);
    let name = format!("{:024}-{}-{:04}.url", nanos, std::process::id(), seq);
    let tmp = dir.join(format!(".{}.tmp", name));
    let dst = dir.join(&name);
    let write =
        crate::platform::create_private_new(&tmp, 0o600).and_then(|mut f| f.write_all(&payload));
    if let Err(e) = write.and_then(|_| fs::rename(&tmp, &dst)) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("无法写入 Aegis 收件箱: {}", e));
    }
    Ok(dst)
}

/// Drain every pending URL (oldest first) via atomic claim rename + bounded O_NOFOLLOW read.
pub fn drain_inbox(cfg: &ShieldConfig) -> Vec<String> {
    let Ok(scope) = inbox_scope(cfg) else {
        return Vec::new();
    };
    drain_scoped(cfg, &scope)
}

pub(crate) fn drain_profile_inbox(cfg: &ShieldConfig, profile: &str, store: &str) -> Vec<String> {
    let Ok(scope) = inbox_scope(cfg) else {
        return Vec::new();
    };
    if scope.profile != profile || scope.store != store {
        return Vec::new(); // An old process must leave the incoming space's queue alone.
    }
    drain_scoped(cfg, &scope)
}

fn drain_scoped(cfg: &ShieldConfig, scope: &InboxScope) -> Vec<String> {
    static CLAIM_SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = inbox_dir(cfg);
    #[cfg(unix)]
    if !private_root(cfg, &dir) {
        return Vec::new();
    }
    #[cfg(unix)]
    sweep_if_due(cfg);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".url") && !n.starts_with('.'))
        })
        .collect();
    files.sort();
    let now = SystemTime::now();
    let mut urls = Vec::new();
    for path in files {
        let seq = CLAIM_SEQ.fetch_add(1, Ordering::Relaxed);
        let claimed = dir.join(format!(".claiming.{}.{}.url", std::process::id(), seq));
        if fs::rename(&path, &claimed).is_err() {
            continue;
        }
        let fresh = fs::symlink_metadata(&claimed)
            .ok()
            .filter(|m| {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    m.is_file()
                        && m.uid() == unsafe { libc::geteuid() }
                        && m.nlink() == 1
                        && m.mode() & 0o077 == 0
                }
                #[cfg(windows)]
                {
                    m.is_file()
                }
            })
            .and_then(|m| m.modified().ok())
            .is_some_and(|m| match now.duration_since(m) {
                Ok(age) => age <= INBOX_TTL,
                Err(skew) => skew.duration() <= Duration::from_secs(5),
            });
        #[cfg(unix)]
        let content = fresh
            .then(|| {
                crate::fs_atomic::read_bounded_regular_file(
                    &claimed,
                    (MAX_URL_LEN * 2 + 512) as u64,
                )
            })
            .flatten()
            .and_then(|v| serde_json::from_slice::<PendingLink>(&v).ok())
            .filter(|pending| pending.scope == *scope)
            .map(|pending| pending.url);
        #[cfg(windows)]
        let content = fresh
            .then(|| crate::fs_atomic::read_bounded_string(&claimed, (MAX_URL_LEN + 256) as u64))
            .flatten();
        let _ = fs::remove_file(&claimed);
        if let Some(url) = content.and_then(|u| validate_launch_url(&u).ok()) {
            urls.push(url);
        }
    }
    if !urls.is_empty() && inbox_scope(cfg).as_ref() != Ok(scope) {
        urls.clear();
    }
    urls
}
