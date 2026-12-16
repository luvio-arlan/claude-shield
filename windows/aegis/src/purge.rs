//! Headless `--purge-store <store_uuid>` implementation with strict symlink & reparse-point-safe
//! path containment inside `%LocalAppData%\ClaudeShield\AegisProfiles\<store_uuid>`.

use crate::cli::is_canonical_uuid;
use crate::core_client::{aegis_ephemeral_root, aegis_profiles_root};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurgeResult {
    pub ok: bool,
    pub store_uuid: String,
    pub target_path: String,
    pub existed: bool,
    pub removed: bool,
    pub error: Option<String>,
}

/// Validates and resolves `<root>/<store_uuid>` strictly inside `root`:
/// 1. `store_uuid` MUST be a canonical 36-char hyphenated UUID (zero `..`, `/`, `\`, spaces).
/// 2. Constructed path MUST contain zero `Component::ParentDir`.
/// 3. Neither `root` nor the target directory itself may be a symlink / Windows reparse point.
/// 4. Canonicalized parent of target MUST equal canonicalized `root`.
pub fn resolve_jailed_store_dir(root: &Path, store_uuid: &str) -> Result<PathBuf, String> {
    let trimmed = store_uuid.trim();
    if !is_canonical_uuid(trimmed) {
        return Err(format!(
            "rejected non-UUID store identifier: {}",
            trimmed
        ));
    }
    let normalized = trimmed.to_ascii_lowercase();

    // Ensure root itself is not a symlink / junction / reparse point when it exists.
    if let Ok(meta) = fs::symlink_metadata(root) {
        if is_symlink_or_reparse(&meta) {
            return Err(format!(
                "refused to purge under symlink/reparse root: {}",
                root.display()
            ));
        }
    }

    let candidate = root.join(&normalized);
    if candidate
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("path traversal detected in purge target".to_string());
    }

    // Verify filename matches exact UUID with no extra path components.
    let file_name = candidate
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "missing target leaf name".to_string())?;
    if file_name != normalized {
        return Err("target leaf name mismatch".to_string());
    }

    // If root exists, check canonical parent containment.
    if root.exists() {
        let canon_root = fs::canonicalize(root)
            .map_err(|e| format!("failed to canonicalize root: {}", e))?;
        let parent = candidate
            .parent()
            .ok_or_else(|| "target has no parent".to_string())?;
        let canon_parent = fs::canonicalize(parent)
            .map_err(|e| format!("failed to canonicalize parent: {}", e))?;
        if canon_parent != canon_root {
            return Err("containment check failed: parent escaped root".to_string());
        }
    }

    // If candidate exists, refuse to follow symlinks / NTFS junctions.
    if let Ok(meta) = fs::symlink_metadata(&candidate) {
        if is_symlink_or_reparse(&meta) {
            return Err(format!(
                "refused to follow symlink/reparse-point at {}",
                candidate.display()
            ));
        }
    }

    Ok(candidate)
}

/// Checks POSIX symlink bit AND Windows `FILE_ATTRIBUTE_REPARSE_POINT` (junctions/symlinks).
fn is_symlink_or_reparse(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        meta.file_type().is_symlink()
            || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn is_reparse_directory(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
        (meta.file_attributes() & FILE_ATTRIBUTE_DIRECTORY) != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_dir()
    }
}

#[cfg_attr(windows, allow(clippy::permissions_set_readonly_false))]
fn remove_file_clearing_readonly(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            if let Ok(meta) = fs::symlink_metadata(path) {
                let mut perms = meta.permissions();
                if perms.readonly() {
                    perms.set_readonly(false);
                    let _ = fs::set_permissions(path, perms);
                    return fs::remove_file(path);
                }
            }
            Err(e)
        }
        Err(e) => Err(e),
    }
    #[cfg(not(windows))]
    fs::remove_file(path)
}

/// Safely removes directory contents without ever traversing into symlinks or NTFS reparse points.
fn remove_dir_safe_recursive(dir: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(dir)
        .map_err(|e| format!("stat failed for {}: {}", dir.display(), e))?;
    if is_symlink_or_reparse(&meta) {
        return Err(format!(
            "refused to traverse symlink/reparse point: {}",
            dir.display()
        ));
    }
    if meta.is_file() {
        return remove_file_clearing_readonly(dir)
            .map_err(|e| format!("remove file {} failed: {}", dir.display(), e));
    }

    let entries = fs::read_dir(dir)
        .map_err(|e| format!("read_dir {} failed: {}", dir.display(), e))?;
    for entry_res in entries {
        let entry = entry_res.map_err(|e| format!("dir entry error: {}", e))?;
        let child_path = entry.path();
        let child_meta = fs::symlink_metadata(&child_path)
            .map_err(|e| format!("stat child {} failed: {}", child_path.display(), e))?;
        if is_symlink_or_reparse(&child_meta) {
            // Remove the link itself without recursing into its target (handles NTFS dir junctions too).
            if is_reparse_directory(&child_meta) {
                fs::remove_dir(&child_path).map_err(|e| {
                    format!("remove reparse dir {} failed: {}", child_path.display(), e)
                })?;
            } else {
                remove_file_clearing_readonly(&child_path).map_err(|e| {
                    format!("remove symlink {} failed: {}", child_path.display(), e)
                })?;
            }
        } else if child_meta.is_dir() {
            remove_dir_safe_recursive(&child_path)?;
        } else {
            remove_file_clearing_readonly(&child_path)
                .map_err(|e| format!("remove file {} failed: {}", child_path.display(), e))?;
        }
    }

    fs::remove_dir(dir).map_err(|e| format!("remove dir {} failed: {}", dir.display(), e))
}

/// Purge a specific store UUID under an explicit root directory (used directly by tests and CLI).
pub fn purge_store_under(root: &Path, store_uuid: &str) -> PurgeResult {
    let normalized = store_uuid.trim().to_ascii_lowercase();
    let target = match resolve_jailed_store_dir(root, &normalized) {
        Ok(p) => p,
        Err(err) => {
            return PurgeResult {
                ok: false,
                store_uuid: normalized,
                target_path: String::new(),
                existed: false,
                removed: false,
                error: Some(err),
            };
        }
    };

    let target_str = target.display().to_string();
    if fs::symlink_metadata(&target).is_err() {
        return PurgeResult {
            ok: true,
            store_uuid: normalized,
            target_path: target_str,
            existed: false,
            removed: false,
            error: None,
        };
    }

    // Retry briefly for transient msedgewebview2.exe file-handle releases right after shutdown.
    let mut last_res = Ok(());
    for attempt in 0..6 {
        if fs::symlink_metadata(&target).is_err() {
            last_res = Ok(());
            break;
        }
        last_res = remove_dir_safe_recursive(&target);
        if last_res.is_ok() || attempt == 5 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    match last_res {
        Ok(()) => {
            let still_exists = fs::symlink_metadata(&target).is_ok();
            PurgeResult {
                ok: !still_exists,
                store_uuid: normalized,
                target_path: target_str,
                existed: true,
                removed: !still_exists,
                error: if still_exists {
                    Some("directory still exists after purge".to_string())
                } else {
                    None
                },
            }
        }
        Err(err) => PurgeResult {
            ok: false,
            store_uuid: normalized,
            target_path: target_str,
            existed: true,
            removed: false,
            error: Some(err),
        },
    }
}

/// Entrypoint for `Aegis.exe --purge-store <store_uuid>`.
pub fn run_headless_purge(store_uuid: &str) -> PurgeResult {
    let Some(root) = aegis_profiles_root() else {
        return PurgeResult {
            ok: false,
            store_uuid: store_uuid.to_ascii_lowercase(),
            target_path: String::new(),
            existed: false,
            removed: false,
            error: Some("cannot resolve LocalAppData profiles directory".to_string()),
        };
    };
    purge_store_under(&root, store_uuid)
}

/// Validates ephemeral Private Window folder tags (`private-<ascii lowercase alnum/dash>`, len 10..=64).
pub fn is_safe_ephemeral_tag(tag: &str) -> bool {
    let t = tag.trim();
    t.starts_with("private-")
        && (10..=64).contains(&t.len())
        && t.bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

/// Generate a unique process-scoped ephemeral session tag for a Private Window.
pub fn make_ephemeral_session_tag() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("private-{}-{:x}", std::process::id(), nanos)
}

/// Strictly jail `<root>/<ephemeral_tag>` with zero `..`, symlinks, or NTFS reparse points.
pub fn resolve_jailed_ephemeral_dir(root: &Path, tag: &str) -> Result<PathBuf, String> {
    let clean = tag.trim();
    if !is_safe_ephemeral_tag(clean) {
        return Err(format!("rejected unsafe ephemeral tag: {}", clean));
    }
    if let Ok(meta) = fs::symlink_metadata(root) {
        if is_symlink_or_reparse(&meta) {
            return Err(format!(
                "refused ephemeral root symlink/reparse point: {}",
                root.display()
            ));
        }
    }
    let candidate = root.join(clean);
    if candidate
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("path traversal detected in ephemeral target".to_string());
    }
    let leaf = candidate
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "missing ephemeral leaf".to_string())?;
    if leaf != clean {
        return Err("ephemeral leaf name mismatch".to_string());
    }
    if root.exists() {
        let canon_root = fs::canonicalize(root)
            .map_err(|e| format!("failed to canonicalize ephemeral root: {}", e))?;
        let parent = candidate
            .parent()
            .ok_or_else(|| "ephemeral target has no parent".to_string())?;
        let canon_parent = fs::canonicalize(parent)
            .map_err(|e| format!("failed to canonicalize ephemeral parent: {}", e))?;
        if canon_parent != canon_root {
            return Err("ephemeral target escaped root".to_string());
        }
    }
    if let Ok(meta) = fs::symlink_metadata(&candidate) {
        if is_symlink_or_reparse(&meta) {
            return Err(format!(
                "refused to follow ephemeral symlink/reparse point: {}",
                candidate.display()
            ));
        }
    }
    Ok(candidate)
}

/// Remove one ephemeral Private Window directory safely (no symlink/reparse traversal).
pub fn purge_ephemeral_under(root: &Path, tag: &str) -> bool {
    let Ok(target) = resolve_jailed_ephemeral_dir(root, tag) else {
        return false;
    };
    if fs::symlink_metadata(&target).is_err() {
        return true;
    }
    remove_dir_safe_recursive(&target).is_ok() && fs::symlink_metadata(&target).is_err()
}

/// Sweep stale orphaned `private-*` ephemeral folders under `root` (skipping `active_tag`).
/// Locked folders held by sibling running private windows fail gracefully and are left intact.
pub fn sweep_stale_ephemeral_under(root: &Path, active_tag: Option<&str>) -> usize {
    let Ok(meta) = fs::symlink_metadata(root) else {
        return 0;
    };
    if is_symlink_or_reparse(&meta) || !meta.is_dir() {
        return 0;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(tag) = name.to_str() else {
            continue;
        };
        if active_tag == Some(tag) || !is_safe_ephemeral_tag(tag) {
            continue;
        }
        if purge_ephemeral_under(root, tag) {
            removed = removed.saturating_add(1);
        }
    }
    removed
}

pub fn cleanup_ephemeral_session(tag: &str) -> bool {
    let Some(root) = aegis_ephemeral_root() else {
        return false;
    };
    purge_ephemeral_under(&root, tag)
}

pub fn sweep_stale_ephemeral_sessions(active_tag: Option<&str>) -> usize {
    let Some(root) = aegis_ephemeral_root() else {
        return 0;
    };
    sweep_stale_ephemeral_under(&root, active_tag)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("aegis-purge-{}-{}", tag, nanos));
        fs::create_dir_all(&dir).expect("mkdir root");
        dir
    }

    #[test]
    fn rejects_traversal_and_invalid_uuids() {
        let root = temp_root("bad-uuid");
        assert!(resolve_jailed_store_dir(&root, "../escape").is_err());
        assert!(resolve_jailed_store_dir(&root, "primary").is_err());
        assert!(resolve_jailed_store_dir(&root, "6a3e615c-ae61-4c1d-9e3a-5a1d0000a36g").is_err());
        assert!(resolve_jailed_store_dir(&root, "").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn purges_existing_uuid_directory_and_handles_missing_cleanly() {
        let root = temp_root("valid");
        let uuid = "6a3e615c-ae61-4c1d-9e3a-5a1d0000a361";
        let store = root.join(uuid);
        fs::create_dir_all(store.join("EBWebView/Default")).expect("mkdir store");
        fs::write(store.join("EBWebView/Default/Cookies"), b"cookie-bytes").expect("write");

        let res = purge_store_under(&root, uuid);
        assert!(res.ok && res.existed && res.removed);
        assert!(!store.exists());

        // Second purge succeeds idempotently with existed=false
        let res2 = purge_store_under(&root, uuid);
        assert!(res2.ok && !res2.existed && !res2.removed);
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlink_escape_at_store_level_and_child_level() {
        use std::os::unix::fs::symlink;

        let root = temp_root("symlink");
        let victim = temp_root("victim");
        fs::write(victim.join("precious.txt"), b"keep-me").expect("write victim");

        let uuid_link = "11111111-2222-3333-4444-555555555555";
        symlink(&victim, root.join(uuid_link)).expect("symlink store");

        let res = purge_store_under(&root, uuid_link);
        assert!(!res.ok, "symlinked store directory MUST be refused");
        assert!(victim.join("precious.txt").exists(), "victim must remain untouched");

        // Nested symlink inside a real store dir must be unlinked without deleting victim contents
        let uuid_nested = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
        let real_store = root.join(uuid_nested);
        fs::create_dir_all(&real_store).expect("mkdir");
        symlink(&victim, real_store.join("escape_link")).expect("nested symlink");
        let res2 = purge_store_under(&root, uuid_nested);
        assert!(res2.ok && res2.removed);
        assert!(victim.join("precious.txt").exists(), "victim inside nested symlink must survive");

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&victim);
    }

    #[test]
    fn ephemeral_private_purge_and_stale_sweep_are_jailed_and_preserve_active() {
        let root = temp_root("ephemeral");
        assert!(resolve_jailed_ephemeral_dir(&root, "../escape").is_err());
        assert!(resolve_jailed_ephemeral_dir(&root, "primary").is_err());
        assert!(resolve_jailed_ephemeral_dir(&root, "private-bad/slash").is_err());

        let stale = "private-1001-deadbeef";
        let active = "private-2002-cafebabe";
        fs::create_dir_all(root.join(stale).join("EBWebView")).expect("mkdir stale");
        fs::write(root.join(stale).join("EBWebView/lock"), b"x").expect("write stale");
        fs::create_dir_all(root.join(active).join("EBWebView")).expect("mkdir active");

        assert_eq!(sweep_stale_ephemeral_under(&root, Some(active)), 1);
        assert!(!root.join(stale).exists());
        assert!(root.join(active).exists());

        assert!(purge_ephemeral_under(&root, active));
        assert!(!root.join(active).exists());
        let _ = fs::remove_dir_all(&root);
    }
}
