//! Space Purify reports, scoring and filesystem containment.

use crate::config::ShieldConfig;
use crate::fs_atomic::{ensure_dir_private, write_atomic};
use crate::profiles::IdentityProfile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const PENDING_WEBKIT_PURGES_FILE: &str = "pending-webkit-purges.json";
pub const PURIFY_INFLIGHT_FILE: &str = "purify-inflight.json";
pub const PURIFIED_IPS_FILE: &str = "purified-ips.json";

/// Non-identity user assets inside `~/.claude/` (or `CLAUDE_CONFIG_DIR`) preserved on request.
pub const PRESERVABLE_CLI_FILES: &[&str] = &["CLAUDE.md"];
pub const PRESERVABLE_CLI_DIRS: &[&str] = &["skills", "commands", "agents"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurifyOptions {
    #[serde(default)]
    pub profile_id: String,
    #[serde(default = "default_true")]
    pub preserve_cli_assets: bool,
    #[serde(default = "default_true")]
    pub preserve_aegis_bookmarks: bool,
}

fn default_true() -> bool {
    true
}

impl Default for PurifyOptions {
    fn default() -> Self {
        Self {
            profile_id: String::new(),
            preserve_cli_assets: true,
            preserve_aegis_bookmarks: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurifyItem {
    pub id: String,
    pub label: String,
    /// `1` = critical cross-account identity anchor; `2` = secondary behavioral/cache trace.
    pub tier: u8,
    pub bytes: u64,
    pub count: u32,
    /// `"aegis"` | `"desktop"` | `"cli"` | `"keychain"`
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurifyCategoryReport {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub tier1_count: u32,
    pub tier2_count: u32,
    pub bytes: u64,
    pub items: Vec<PurifyItem>,
}

/// Read-only advisory for shell/env secrets; NEVER stores or serializes any secret value.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnvSecretWarning {
    pub file_label: String,
    pub var_name: String,
    pub line_number: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PurifyScanReport {
    pub profile_id: String,
    pub profile_name: String,
    pub is_primary: bool,
    pub store_uuid: String,
    pub expected_ip: String,
    pub last_purified_from_ip: Option<String>,
    pub risk_score: u8,
    /// `"clean"` | `"light"` | `"elevated"` | `"critical"`
    pub risk_grade: String,
    pub headline: String,
    pub total_items: u32,
    pub tier1_items: u32,
    pub tier2_items: u32,
    pub total_bytes: u64,
    pub preservable_assets: Vec<String>,
    pub aegis_bookmark_count: u32,
    pub categories: Vec<PurifyCategoryReport>,
    pub env_warnings: Vec<EnvSecretWarning>,
    pub pending_webkit_purges: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PurifyStepResult {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub ok: bool,
    pub freed_bytes: u64,
    pub removed_count: u32,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurifyResidual {
    pub category: String,
    pub label: String,
    pub reason: String,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PurifyExecutionReport {
    pub ok: bool,
    pub verified_clean: bool,
    pub profile_id: String,
    pub profile_name: String,
    pub before_score: u8,
    pub after_score: u8,
    pub freed_bytes: u64,
    pub removed_items: u32,
    pub preserved_assets: Vec<String>,
    pub previous_expected_ip: String,
    pub old_store_uuid: String,
    pub new_store_uuid: String,
    pub webkit_purged_immediately: bool,
    pub steps: Vec<PurifyStepResult>,
    pub residuals: Vec<PurifyResidual>,
    pub env_warnings: Vec<EnvSecretWarning>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurifyInflightMarker {
    pub profile_id: String,
    pub started_at: i64,
    pub previous_expected_ip: String,
    pub old_store_uuid: String,
    #[serde(default)]
    pub phase: PurifyPhase,
    #[serde(default)]
    pub staging_name: String,
    #[serde(default)]
    pub assets: Vec<String>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PurifyPhase {
    #[default]
    Legacy,
    Preparing,
    Staging,
    Staged,
    Restoring,
    Restored,
    Rotating,
}

/// Pure, deterministic contamination risk index (0–100):
/// - Tier 1 (identity anchors: cookies, credentials, keychain, WebKit store): up to 55 pts.
/// - Tier 2 (behavioral/cache traces: caches, statsig, preferences, history): up to 30 pts.
/// - Tier 3 (read-only shell env secret advisories): up to 15 pts.
pub fn compute_contamination_score(tier1_items: u32, tier2_items: u32, env_warnings: u32) -> (u8, &'static str) {
    let t1 = match tier1_items {
        0 => 0u32,
        1 => 30,
        2 => 44,
        3 => 51,
        _ => 55,
    };
    let t2 = match tier2_items {
        0 => 0u32,
        1 => 10,
        2 => 18,
        3 => 24,
        _ => 30,
    };
    let t3 = (env_warnings.min(3)) * 5;
    let score = (t1 + t2 + t3).min(100) as u8;
    let grade = match score {
        0 => "clean",
        1..=25 => "light",
        26..=59 => "elevated",
        _ => "critical",
    };
    (score, grade)
}

pub fn scan_headline(grade: &str, tier1: u32, tier2: u32, env_warnings: u32) -> String {
    match grade {
        "clean" => "本机空间澄明如初，未检出旧账号关联痕迹".to_string(),
        "light" if tier1 == 0 && tier2 == 0 && env_warnings > 0 => {
            format!("受控空间已洁净，检测到 {} 处终端环境变量需手动移除", env_warnings)
        }
        "light" => "检出少量辅助缓存痕迹，建议顺手清理后启用新账号".to_string(),
        "elevated" => "检出旧会话与多处缓存痕迹，建议先完成空间净尘再启用新账号".to_string(),
        _ => format!("检出 {} 项强身份关联痕迹，启用新号前强烈建议先净化本机空间", tier1.max(1)),
    }
}

/// Allowed deletion roots strictly scoped to ONE identity profile so purifying Space B
/// can never touch Space A or arbitrary user directories.
pub fn allowed_roots_for_profile(cfg: &ShieldConfig, profile: &IdentityProfile) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(windows)] let aegis_profile = cfg.config_dir.join("aegis/profiles").join(&profile.id);
    #[cfg(unix)] let aegis_profile = cfg
        .home_dir
        .join("Library/Application Support/Aegis/profiles")
        .join(&profile.id);
    roots.push(aegis_profile);

    if profile.is_primary {
        #[cfg(windows)]
        {
            let roaming = crate::platform::windows::app_data(&cfg.home_dir, false);
            let local = crate::platform::windows::app_data(&cfg.home_dir, true);
            roots.push(roaming.join("Claude"));
            roots.push(local.join("AnthropicClaude"));
            roots.push(local.join("claude-cli-nodejs"));
            roots.extend(crate::platform::windows::purify_win::primary_desktop_aux_paths(&cfg.home_dir));
            for ide in ["Code", "Cursor", "Windsurf"] {
                roots.push(roaming.join(ide).join("User/globalStorage/anthropic.claude-code"));
            }
        }
        #[cfg(unix)]
        {
            for rel in [
                "Library/Application Support/Claude",
                "Library/Application Support/Claude-3p",
                "Library/Application Support/Aegis",
                "Library/Logs/Claude",
                "Library/Logs/Claude-3p",
                "Library/Caches/Claude",
                "Library/Caches/Claude-3p",
                "Library/Caches/claude-cli-nodejs",
                "Library/Caches/claude-hostloop-plugins",
                ".cache/claude",
                ".cache/claude-cli-nodejs",
                ".local/state/claude",
            ] {
                roots.push(cfg.home_dir.join(rel));
            }
            roots.extend(crate::space_purify_scan::primary_desktop_aux_paths(&cfg.home_dir));
            roots.extend(crate::space_purify_scan::aegis_aux_paths(&cfg.home_dir));
            for ide in ["Code", "Cursor", "Windsurf"] {
                roots.push(
                    cfg.home_dir
                        .join("Library/Application Support")
                        .join(ide)
                        .join("User/globalStorage/anthropic.claude-code"),
                );
            }
        }
        roots.push(cfg.home_dir.join(".claude"));
        roots.push(cfg.home_dir.join(".claude.json"));
        roots.extend(claude_json_backup_paths(&cfg.home_dir));
    } else {
        roots.push(cfg.config_dir.join("profiles").join(&profile.id));
        #[cfg(unix)]
        {
            roots.push(cfg.home_dir.join("Library/Caches/claude-cli-nodejs"));
            roots.push(cfg.home_dir.join(".cache/claude-cli-nodejs"));
        }
        #[cfg(windows)]
        roots.push(crate::platform::windows::app_data(&cfg.home_dir, true).join("claude-cli-nodejs"));
    }
    roots
}

/// Discover Claude Code `.claude.json.{backup,corrupted,tmp,lock}*` and `.claude.json*.bak` files
/// in `dir` and its `backups/` subdirectory (which retain old `userID` / `oauthAccount`).
pub fn claude_json_backup_paths(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for search_dir in [dir.to_path_buf(), dir.join("backups")] {
        let Ok(rd) = fs::read_dir(&search_dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let is_backup = name == ".claude.json.backup"
                || name.starts_with(".claude.json.backup.")
                || name.starts_with(".claude.json.corrupted")
                || name.starts_with(".claude.json.tmp")
                || name.starts_with(".claude.json.lock")
                || (name.starts_with(".claude.json.") && name.ends_with(".bak"));
            if is_backup {
                found.push(e.path());
            }
        }
    }
    found.sort();
    found
}

/// Discover per-profile cache entries inside shared `claude-cli-nodejs` caches for non-primary spaces.
/// Claude Code encodes isolated `CLAUDE_CONFIG_DIR` paths as `...-profiles-<profile_id>-...`.
pub fn scoped_cli_cache_entries(home: &Path, profile_id: &str) -> Vec<PathBuf> {
    let id = profile_id.trim();
    if id.is_empty()
        || id == "primary"
        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Vec::new();
    }
    let mid_needle = format!("-profiles-{}-", id);
    let end_needle = format!("-profiles-{}", id);
    let mut found = Vec::new();
    #[cfg(unix)]
    let cache_roots = [
        home.join("Library/Caches/claude-cli-nodejs"),
        home.join(".cache/claude-cli-nodejs"),
    ];
    #[cfg(windows)]
    let cache_roots = [crate::platform::windows::app_data(home, true).join("claude-cli-nodejs")];

    for root in cache_roots {
        let Ok(rd) = fs::read_dir(&root) else { continue };
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.contains(&mid_needle) || name.ends_with(&end_needle) {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    found
}

/// Primary-space auxiliary Claude CLI/Desktop cache, log & IDE extension storage directories.
/// Returns `(path, is_ide_storage)` strictly scoped to Claude/Anthropic leaf folders.
pub fn primary_cli_aux_paths(home: &Path) -> Vec<(PathBuf, bool)> {
    let mut candidates: Vec<(PathBuf, bool)> = Vec::new();
    #[cfg(unix)]
    {
        for rel in [
            ".cache/claude",
            ".cache/claude-cli-nodejs",
            ".local/state/claude",
            "Library/Caches/claude-cli-nodejs",
            "Library/Logs/Claude",
        ] {
            candidates.push((home.join(rel), false));
        }
        for ide in ["Code", "Cursor", "Windsurf"] {
            candidates.push((
                home.join("Library/Application Support")
                    .join(ide)
                    .join("User/globalStorage/anthropic.claude-code"),
                true,
            ));
        }
    }
    #[cfg(windows)]
    {
        let local = crate::platform::windows::app_data(home, true);
        let roaming = crate::platform::windows::app_data(home, false);
        candidates.push((local.join("claude-cli-nodejs"), false));
        candidates.push((local.join("AnthropicClaude/Logs"), false));
        for ide in ["Code", "Cursor", "Windsurf"] {
            candidates.push((
                roaming.join(ide).join("User/globalStorage/anthropic.claude-code"),
                true,
            ));
        }
    }
    candidates
        .into_iter()
        .filter(|(p, _)| fs::symlink_metadata(p).is_ok())
        .collect()
}

/// Type-level path containment jail: the ONLY deletion primitive permitted in `space_purify_*`.
/// Enforces no `..` traversal, canonical parent inside an allowed root, and symlink-safe unlinking
/// (never follows a symlink into external user directories).
#[derive(Debug, Clone)]
pub struct SafePurifyTarget {
    path: PathBuf,
    allowed_roots: Vec<PathBuf>,
}

impl SafePurifyTarget {
    pub fn resolve(allowed_roots: &[PathBuf], candidate: PathBuf) -> Result<Self, String> {
        #[cfg(windows)] if candidate.ancestors().any(crate::platform::windows::fs_win::is_reparse_point){return Err("拒绝清理含有重解析点的路径".into());}
        if candidate.as_os_str().is_empty() {
            return Err("目标路径为空".to_string());
        }
        if candidate.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err("拒绝含上级目录跳转的路径".to_string());
        }
        if !candidate.is_absolute() {
            return Err("拒绝相对路径".to_string());
        }
        let parent = candidate
            .parent()
            .ok_or_else(|| "目标路径缺少父目录".to_string())?;
        let file_name = candidate
            .file_name()
            .ok_or_else(|| "目标路径缺少文件名".to_string())?;
        let canon_parent = canonicalize_nearest_existing(parent)
            .ok_or_else(|| "无法校验目标路径的规范父目录".to_string())?;
        let canon_candidate = canon_parent.join(file_name);

        let mut allowed = false;
        for root in allowed_roots {
            let canon_root = root
                .parent()
                .and_then(canonicalize_nearest_existing)
                .and_then(|p| root.file_name().map(|n| p.join(n)))
                .or_else(|| canonicalize_nearest_existing(root));
            if let Some(canon_root) = canon_root {
                if canon_candidate == canon_root
                    || canon_parent == canon_root
                    || canon_parent.starts_with(&canon_root)
                {
                    allowed = true;
                    break;
                }
            }
        }
        if !allowed {
            return Err(format!("路径越出当前空间安全边界：{}", candidate.display()));
        }
        Ok(Self {
            path: candidate,
            allowed_roots: allowed_roots.to_vec(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Symlink-safe deletion returning `(freed_bytes, removed_entries)`.
    /// On Unix, traverses strictly via `openat(O_NOFOLLOW | O_DIRECTORY)` + `fstatat` + `unlinkat`.
    pub fn remove_safely(&self) -> Result<(u64, u32), String> {
        #[cfg(windows)] if self.path.ancestors().any(crate::platform::windows::fs_win::is_reparse_point){return Err("目标路径已被重定向".into());}
        #[cfg(unix)]
        {
            Self::resolve(&self.allowed_roots, self.path.clone())?;
            crate::fs_atomic::remove_path_fd_safe(&self.path)
        }
        #[cfg(not(unix))]
        {
            let meta = match fs::symlink_metadata(&self.path) {
                Ok(m) => m,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((0, 0)),
                Err(e) => return Err(format!("无法读取元数据：{}", e)),
            };
            if meta.file_type().is_symlink() || meta.is_file() {
                let sz = if meta.file_type().is_symlink() { 0 } else { meta.len() };
                fs::remove_file(&self.path).map_err(|e| format!("删除文件失败：{}", e))?;
                return Ok((sz, 1));
            }
            if meta.is_dir() {
                return remove_dir_symlink_safe(&self.path, &self.allowed_roots);
            }
            Ok((0, 0))
        }
    }
}

fn canonicalize_nearest_existing(path: &Path) -> Option<PathBuf> {
    let mut cur = path.to_path_buf();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    while !cur.exists() {
        let name = cur.file_name()?.to_os_string();
        tail.push(name);
        cur = cur.parent()?.to_path_buf();
    }
    let mut base = fs::canonicalize(&cur).ok()?;
    for seg in tail.into_iter().rev() {
        base.push(seg);
    }
    Some(base)
}

#[cfg(not(unix))]
fn remove_dir_symlink_safe(dir: &Path, allowed_roots: &[PathBuf]) -> Result<(u64, u32), String> {
    let mut freed = 0u64;
    let mut count = 0u32;
    let entries = fs::read_dir(dir).map_err(|e| format!("读取目录失败：{}", e))?;
    for entry_res in entries {
        let entry = entry_res.map_err(|e| format!("遍历目录项失败：{}", e))?;
        let child_path = entry.path();
        #[cfg(windows)] if crate::platform::windows::fs_win::is_reparse_point(&child_path){return Err("目录包含重解析点，已停止清理".into());}
        let child_meta = fs::symlink_metadata(&child_path).map_err(|e| format!("读取子项元数据失败：{}", e))?;
        if child_meta.file_type().is_symlink() || child_meta.is_file() {
            let sz = if child_meta.file_type().is_symlink() { 0 } else { child_meta.len() };
            fs::remove_file(&child_path).map_err(|e| format!("删除文件失败：{}", e))?;
            freed = freed.saturating_add(sz);
            count = count.saturating_add(1);
        } else if child_meta.is_dir() {
            let _ = SafePurifyTarget::resolve(allowed_roots, child_path.to_path_buf())?;
            let (sub_b, sub_c) = remove_dir_symlink_safe(&child_path, allowed_roots)?;
            freed = freed.saturating_add(sub_b);
            count = count.saturating_add(sub_c);
        }
    }
    fs::remove_dir(dir).map_err(|e| format!("删除目录失败：{}", e))?;
    Ok((freed, count.saturating_add(1)))
}

/// Recursive symlink-safe size & entry measurement (never follows symlinks).
pub fn measure_path_stats(path: &Path) -> (u64, u32) {
    #[cfg(windows)] if path.ancestors().any(crate::platform::windows::fs_win::is_reparse_point){return (0,1);}
    let Ok(meta) = fs::symlink_metadata(path) else {
        return (0, 0);
    };
    if meta.file_type().is_symlink() {
        return (0, 1);
    }
    if meta.is_file() {
        return (meta.len(), 1);
    }
    if !meta.is_dir() {
        return (0, 0);
    }
    let mut bytes = 0u64;
    let mut files = 0u32;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            #[cfg(windows)] if crate::platform::windows::fs_win::is_reparse_point(&p){files=files.saturating_add(1);continue;}
            let Ok(m) = fs::symlink_metadata(&p) else { continue };
            if m.file_type().is_symlink() {
                files = files.saturating_add(1);
            } else if m.is_file() {
                bytes = bytes.saturating_add(m.len());
                files = files.saturating_add(1);
            } else if m.is_dir() {
                stack.push(p);
            }
        }
    }
    (bytes, files.max(1))
}

/// Validate a canonical UUID string (`8-4-4-4-12` hex) so WebKit purge queues never carry arbitrary args.
pub fn is_valid_uuid(raw: &str) -> bool {
    let b = raw.as_bytes();
    if b.len() != 36 {
        return false;
    }
    for (i, ch) in b.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if *ch != b'-' {
                return false;
            }
        } else if !ch.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

// MARK: - Pending WebKit Container Purge Queue

pub fn pending_webkit_purges_path(cfg: &ShieldConfig) -> PathBuf {
    cfg.config_dir.join(PENDING_WEBKIT_PURGES_FILE)
}

pub(crate) fn read_webkit_queue(cfg: &ShieldConfig) -> std::io::Result<Vec<String>> {
    let raw = match fs::read(pending_webkit_purges_path(cfg)) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let list: Vec<String> = serde_json::from_slice(&raw)?;
    if list.iter().any(|id| !is_valid_uuid(id)) {
        return Err(std::io::Error::other("回收队列含有无效的容器编号"));
    }
    Ok(list)
}

pub fn load_pending_webkit_purges(cfg: &ShieldConfig) -> Vec<String> {
    read_webkit_queue(cfg).unwrap_or_default()
}

fn update_webkit_queue(cfg: &ShieldConfig, uuid: &str, enqueue: bool) -> std::io::Result<()> {
    let uuid = uuid.trim().to_ascii_lowercase();
    if !is_valid_uuid(&uuid) {
        return Err(std::io::Error::other("容器编号无效"));
    }
    ensure_dir_private(&cfg.config_dir)?;
    let lock = crate::platform::open_private_lock(&cfg.config_dir.join("webkit-purge.lock"))?;
    lock.lock()?;
    let mut list = read_webkit_queue(cfg)?;
    let present = list.iter().any(|u| u.eq_ignore_ascii_case(&uuid));
    if present == enqueue {
        return Ok(());
    }
    if enqueue {
        list.push(uuid);
    } else {
        list.retain(|u| !u.eq_ignore_ascii_case(&uuid));
    }
    let json = serde_json::to_vec_pretty(&list)?;
    write_atomic(&pending_webkit_purges_path(cfg), &json, 0o600)
}

pub fn enqueue_pending_webkit_purge(cfg: &ShieldConfig, uuid: &str) -> std::io::Result<()> {
    update_webkit_queue(cfg, uuid, true)
}

pub fn remove_pending_webkit_purge(cfg: &ShieldConfig, uuid: &str) -> std::io::Result<()> {
    update_webkit_queue(cfg, uuid, false)
}

// MARK: - Last Purified Exit IP Memory (helps user avoid reusing the old banned IP)

pub fn load_last_purified_ip(cfg: &ShieldConfig, profile_id: &str) -> Option<String> {
    let raw = fs::read_to_string(cfg.config_dir.join(PURIFIED_IPS_FILE)).ok()?;
    let map: BTreeMap<String, String> = serde_json::from_str(&raw).ok()?;
    map.get(profile_id).cloned().filter(|s| !s.is_empty())
}

pub fn record_last_purified_ip(cfg: &ShieldConfig, profile_id: &str, ip: &str) {
    let clean = ip.trim();
    if clean.is_empty() || clean == "未配置" || clean == "检测中..." {
        return;
    }
    let path = cfg.config_dir.join(PURIFIED_IPS_FILE);
    let mut map: BTreeMap<String, String> = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    map.insert(profile_id.to_string(), clean.to_string());
    let _ = ensure_dir_private(&cfg.config_dir);
    if let Ok(json) = serde_json::to_string_pretty(&map) {
        let _ = write_atomic(&path, format!("{}\n", json).as_bytes(), 0o600);
    }
}

// MARK: - Minimal RFC 6234 SHA-256 (zero-dependency, computes Claude Code CLI Keychain hash suffix)

pub fn sha256_hex_prefix8(input: &str) -> String {
    let digest = sha256(input.as_bytes());
    format!(
        "{:02x}{:02x}{:02x}{:02x}",
        digest[0], digest[1], digest[2], digest[3]
    )
}

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, slot) in w.iter_mut().enumerate().take(16) {
            let b = i * 4;
            *slot = u32::from_be_bytes([chunk[b], chunk[b + 1], chunk[b + 2], chunk[b + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_abc_vector() {
        assert_eq!(sha256_hex_prefix8("abc"), "ba7816bf");
        assert_eq!(sha256_hex_prefix8(""), "e3b0c442");
    }

    #[test]
    fn contamination_score_is_monotonic_and_bounded() {
        assert_eq!(compute_contamination_score(0, 0, 0), (0, "clean"));
        assert_eq!(compute_contamination_score(0, 1, 0), (10, "light"));
        assert_eq!(compute_contamination_score(1, 0, 0), (30, "elevated"));
        assert_eq!(compute_contamination_score(3, 2, 1), (74, "critical"));
        assert_eq!(compute_contamination_score(99, 99, 99), (100, "critical"));
    }

    #[test]
    fn uuid_validator_rejects_injection_and_accepts_v4() {
        assert!(is_valid_uuid("6a3e615c-ae61-4c1d-9e3a-5a1d0000a361"));
        assert!(!is_valid_uuid("../etc/passwd"));
        assert!(!is_valid_uuid("6a3e615c;rm -rf /"));
        assert!(!is_valid_uuid("short"));
    }

    #[test]
    fn primary_purify_roots_never_expose_arbitrary_home_subtrees() {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        let home = std::env::temp_dir().join(format!("cs-purify-jail-{}-{nanos}", std::process::id()));
        fs::create_dir_all(home.join(".ssh")).unwrap();
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::write(home.join(".claude.json"), b"{}").unwrap();
        let cfg = ShieldConfig::from_home(home.clone());
        let primary = crate::profiles::active_profile(&cfg);
        let roots = allowed_roots_for_profile(&cfg, &primary);
        assert!(SafePurifyTarget::resolve(&roots, home.join(".ssh")).is_err());
        assert!(SafePurifyTarget::resolve(&roots, home.join(".ssh/id_ed25519")).is_err());
        assert!(SafePurifyTarget::resolve(&roots, home.join("Documents")).is_err());
        assert!(SafePurifyTarget::resolve(&roots, cfg.config_dir.join("profiles/id-other")).is_err());
        assert!(SafePurifyTarget::resolve(&roots, home.join(".claude.json")).is_ok());
        assert!(SafePurifyTarget::resolve(&roots, home.join(".claude")).is_ok());
        #[cfg(unix)]
        {
            let outside = home.join("outside_secret");
            fs::create_dir_all(&outside).unwrap();
            fs::write(outside.join("keep.txt"), b"ok").unwrap();
            let link = home.join(".claude/escape_link");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert!(SafePurifyTarget::resolve(&roots, link.join("keep.txt")).is_err());
            let target = SafePurifyTarget::resolve(&roots, link.clone()).unwrap();
            target.remove_safely().unwrap();
            assert!(fs::symlink_metadata(&link).is_err());
            assert!(outside.join("keep.txt").is_file());
        }
        let _ = fs::remove_dir_all(&home);
    }
}
