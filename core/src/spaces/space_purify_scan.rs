//! Read-only forensic scanner for Space Purify ("空间净尘").
//!
//! Inspects one identity space across 4 surfaces + read-only shell env audit:
//! 1. Aegis browser container (WebKit DataStore for `store_uuid`, session tabs, history)
//! 2. Claude Desktop (Electron cookies, local storage, HSTS, caches, preferences)
//! 3. Claude Code CLI (`~/.claude.json` identity AST check, credentials, statsig/debug)
//! 4. macOS Keychain metadata (non-secret `find-generic-password` without `-w`, gated by `is_real_home`)
//! 5. Read-only shell rc audit (reports ONLY file label, variable name & line number — never values)

#[cfg(unix)] use crate::aegis_install::is_real_home;
use crate::config::ShieldConfig;
use crate::profiles::{strict_active_profile, desktop_user_data_dir, IdentityProfile};
use crate::space_purify::{
    claude_json_backup_paths, compute_contamination_score, load_last_purified_ip,
    load_pending_webkit_purges, measure_path_stats, primary_cli_aux_paths, scan_headline,
    scoped_cli_cache_entries, sha256_hex_prefix8, EnvSecretWarning, PurifyCategoryReport,
    PurifyItem, PurifyScanReport, PRESERVABLE_CLI_DIRS, PRESERVABLE_CLI_FILES,
};
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(unix)] use std::process::{Command, Stdio};
#[cfg(windows)] pub use crate::platform::windows::purify_win::{find_aegis_webkit_store_dir,primary_desktop_aux_paths};
#[cfg(windows)] use crate::platform::windows::purify_win::scan_keychain_category;

#[cfg(unix)] const CLAUDE_DESKTOP_BUNDLE_PREFIX: &str = "com.anthropic.claudefordesktop";
#[cfg(unix)] const AEGIS_BUNDLE_ID: &str = "com.local.claude.shield.aegis";

/// Identity-bearing JSON keys inside `~/.claude.json` (or `$CLAUDE_CONFIG_DIR/.claude.json`).
const CLI_JSON_IDENTITY_KEYS: &[&str] = &[
    "userID",
    "oauthAccount",
    "cachedStatsigGates",
    "cachedDynamicConfigs",
    "cachedGrowthBookFeatures",
    "firstStartTime",
    "s1mAccessCache",
    "customApiKeyResponses",
];

/// Sensitive Claude environment variables audited in shell profiles (read-only, names only).
const AUDITED_ENV_VARS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CONFIG_DIR",
];

pub fn try_resolve_target_profile(cfg: &ShieldConfig, profile_id: Option<&str>) -> Result<IdentityProfile, String> {
    let Some(id) = profile_id.map(str::trim).filter(|id| !id.is_empty()) else {
        return strict_active_profile(cfg);
    };
    crate::profiles::load_profiles_strict(cfg)?.profiles.into_iter().find(|p| p.id == id)
        .ok_or_else(|| "未找到指定的身份空间".into())
}

pub fn cli_dir_for_profile(cfg: &ShieldConfig, profile: &IdentityProfile) -> PathBuf {
    if let Some(ref dir) = profile.cli_config_dir {
        let p = PathBuf::from(dir);
        if p.is_absolute() {
            return p;
        }
    }
    cfg.home_dir.join(".claude")
}

pub fn desktop_dir_for_profile(cfg: &ShieldConfig, profile: &IdentityProfile) -> PathBuf {
    desktop_user_data_dir(cfg, profile).unwrap_or_else(||{
        #[cfg(unix)] { cfg.home_dir.join("Library/Application Support/Claude") }
        #[cfg(windows)] {crate::platform::windows::app_data(&cfg.home_dir,false).join("Claude")}
    })
}

/// Exact macOS Keychain generic-password service names owned by this space.
pub fn keychain_services_for_profile(cfg: &ShieldConfig, profile: &IdentityProfile) -> Vec<(String, String)> {
    if profile.is_primary {
        vec![
            ("Claude Code-credentials".to_string(), "Claude Code 终端登录凭据".to_string()),
            ("Claude Code-write-check".to_string(), "Claude Code 钥匙串写入探针".to_string()),
            ("Claude Safe Storage".to_string(), "Claude 桌面版加密存储密钥".to_string()),
            ("Claude-3p Safe Storage".to_string(), "Claude-3p 历史桌面加密密钥".to_string()),
        ]
    } else {
        let cli_dir = cli_dir_for_profile(cfg, profile);
        let hash8 = sha256_hex_prefix8(&cli_dir.to_string_lossy());
        vec![(
            format!("Claude Code-credentials-{}", hash8),
            "当前空间终端独立登录凭据".to_string(),
        )]
    }
}

pub fn scan_space_traces(cfg: &ShieldConfig, profile_id: Option<&str>) -> PurifyScanReport {
    let profile = match try_resolve_target_profile(cfg, profile_id) {
        Ok(profile) => profile,
        Err(headline) => return PurifyScanReport {
            profile_id: profile_id.unwrap_or_default().trim().into(), profile_name: "未知空间".into(),
            headline, risk_grade: "unknown".into(), ..Default::default()
        },
    };
    let (aegis_cat, aegis_bookmark_count) = scan_aegis_category(cfg, &profile);
    let desktop_cat = scan_desktop_category(cfg, &profile);
    let (cli_cat, preservable_assets) = scan_cli_category(cfg, &profile);
    let keychain_cat = scan_keychain_category(cfg, &profile);

    let categories = vec![aegis_cat, desktop_cat, cli_cat, keychain_cat];
    let env_warnings = scan_shell_env_warnings(&cfg.home_dir);

    let tier1_items: u32 = categories.iter().map(|c| c.tier1_count).sum();
    let tier2_items: u32 = categories.iter().map(|c| c.tier2_count).sum();
    let total_items = tier1_items.saturating_add(tier2_items);
    let total_bytes: u64 = categories.iter().map(|c| c.bytes).sum();
    let (risk_score, risk_grade) =
        compute_contamination_score(tier1_items, tier2_items, env_warnings.len() as u32);
    let headline = scan_headline(risk_grade, tier1_items, tier2_items, env_warnings.len() as u32);
    let pending_webkit_purges = load_pending_webkit_purges(cfg).len() as u32;

    PurifyScanReport {
        profile_id: profile.id.clone(),
        profile_name: profile.name.clone(),
        is_primary: profile.is_primary,
        store_uuid: profile.store_uuid.clone(),
        expected_ip: profile.expected_ip.clone(),
        last_purified_from_ip: load_last_purified_ip(cfg, &profile.id),
        risk_score,
        risk_grade: risk_grade.to_string(),
        headline,
        total_items,
        tier1_items,
        tier2_items,
        total_bytes,
        preservable_assets,
        aegis_bookmark_count,
        categories,
        env_warnings,
        pending_webkit_purges,
    }
}

fn scan_aegis_category(cfg: &ShieldConfig, profile: &IdentityProfile) -> (PurifyCategoryReport, u32) {
    let mut items = Vec::new();
    let mut bookmark_count = 0u32;

    // 1. WebKit persistent data store directory for this profile's store_uuid
    if let Some(webkit_dir) = find_aegis_webkit_store_dir(&cfg.home_dir, &profile.store_uuid) {
        let (bytes, count) = measure_path_stats(&webkit_dir);
        items.push(PurifyItem {
            id: "aegis_webkit_store".to_string(),
            label: format!(
                "Aegis 浏览器持久化站点数据（Cookie / 本地存储 · {}）",
                short_uuid(&profile.store_uuid)
            ),
            tier: 1,
            bytes,
            count,
            kind: "aegis".to_string(),
        });
    }

    // 2. Per-profile session tabs (may hold Claude/OAuth callback URLs)
    #[cfg(windows)] let prof_dir=cfg.config_dir.join("aegis/profiles").join(&profile.id);
    #[cfg(unix)] let prof_dir = cfg
        .home_dir
        .join("Library/Application Support/Aegis/profiles")
        .join(&profile.id);
    let session_path = prof_dir.join("session.json");
    if session_path.exists() {
        let (bytes, _) = measure_path_stats(&session_path);
        if bytes > 2 {
            items.push(PurifyItem {
                id: "aegis_session".to_string(),
                label: "Aegis 上次打开的标签页会话记录".to_string(),
                tier: 1,
                bytes,
                count: 1,
                kind: "aegis".to_string(),
            });
        }
    }
    if profile.is_primary {
        let legacy_session = cfg.home_dir.join("Library/Application Support/Aegis/session.json");
        if legacy_session.exists() {
            let (bytes, _) = measure_path_stats(&legacy_session);
            items.push(PurifyItem {
                id: "aegis_legacy_session".to_string(),
                label: "Aegis 历史兼容会话文件".to_string(),
                tier: 2,
                bytes,
                count: 1,
                kind: "aegis".to_string(),
            });
        }
    }

    // 3. Per-profile downloads.json: inspect download history count
    let downloads_path = prof_dir.join("downloads.json");
    if let Some(raw) = crate::fs_atomic::read_bounded_string(&downloads_path, 4 * 1024 * 1024) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(arr) = val.as_array() {
                if !arr.is_empty() {
                    items.push(PurifyItem {
                        id: "aegis_downloads".to_string(),
                        label: format!("Aegis 下载记录（{} 条记录）", arr.len()),
                        tier: 2,
                        bytes: raw.len() as u64,
                        count: arr.len() as u32,
                        kind: "aegis".to_string(),
                    });
                }
            }
        }
    }

    // 4. Per-profile store.json: inspect history count & bookmark count
    let store_path = prof_dir.join("store.json");
    if let Some(raw) = crate::fs_atomic::read_bounded_string(&store_path, 4 * 1024 * 1024) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(bms) = val.get("bookmarks").and_then(|v| v.as_array()) {
                bookmark_count = bms.len() as u32;
            }
            if let Some(hist) = val.get("history").and_then(|v| v.as_array()) {
                if !hist.is_empty() {
                    items.push(PurifyItem {
                        id: "aegis_history".to_string(),
                        label: format!("Aegis 浏览历史（{} 条访问记录）", hist.len()),
                        tier: 2,
                        bytes: raw.len() as u64,
                        count: hist.len() as u32,
                        kind: "aegis".to_string(),
                    });
                }
            }
        }
    }

    if profile.is_primary {
        let mut aux_bytes = 0u64;
        let mut aux_count = 0u32;
        #[cfg(unix)]
        for p in aegis_aux_paths(&cfg.home_dir) {
            let (b, c) = measure_path_stats(&p);
            if c > 0 {
                aux_bytes = aux_bytes.saturating_add(b);
                aux_count = aux_count.saturating_add(1);
            }
        }
        if aux_count > 0 {
            items.push(PurifyItem {
                id: "aegis_aux_caches".to_string(),
                label: format!("Aegis 系统级缓存与状态目录（{} 处）", aux_count),
                tier: 2,
                bytes: aux_bytes,
                count: aux_count,
                kind: "aegis".to_string(),
            });
        }
    }

    let summary = if items.is_empty() {
        format!("当前容器 {} 未发现持久化登录痕迹", short_uuid(&profile.store_uuid))
    } else {
        format!("净尘将换发全新独立容器，并清除旧容器 {}", short_uuid(&profile.store_uuid))
    };
    (build_category("aegis", "Aegis 浏览器容器", summary, items), bookmark_count)
}

#[cfg(unix)] pub fn aegis_aux_paths(home: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for rel in [
        "Library/Caches/com.local.claude.shield.aegis",
        "Library/HTTPStorages/com.local.claude.shield.aegis",
        "Library/HTTPStorages/com.local.claude.shield.aegis.binarycookies",
        "Library/Saved Application State/com.local.claude.shield.aegis.savedState",
        "Library/Preferences/com.local.claude.shield.aegis.plist",
    ] {
        let p = home.join(rel);
        if fs::symlink_metadata(&p).is_ok() { found.push(p); }
    }
    found
}

#[cfg(unix)] pub fn find_aegis_webkit_store_dir(home: &Path, store_uuid: &str) -> Option<PathBuf> {
    let webkit_root = home.join("Library/WebKit").join(AEGIS_BUNDLE_ID);
    for rel in ["WebsiteDataStore", "WebsiteData/DataStores"] {
        let Ok(rd) = fs::read_dir(webkit_root.join(rel)) else { continue };
        for entry in rd.flatten() {
            if entry.file_name().to_string_lossy().eq_ignore_ascii_case(store_uuid) {
                return Some(entry.path());
            }
        }
    }
    None
}

fn scan_desktop_category(cfg: &ShieldConfig, profile: &IdentityProfile) -> PurifyCategoryReport {
    let mut items = Vec::new();
    let data_dir = desktop_dir_for_profile(cfg, profile);
    #[cfg(windows)]
    let skip_data_dir = is_shield_win_locale_pin_dir(&data_dir);
    #[cfg(not(windows))]
    let skip_data_dir = false;

    if data_dir.exists() && !skip_data_dir {
        let tier1_subpaths: &[(&str, &str)] = &[
            ("Cookies", "桌面版 Cookies 数据库"),
            ("Network/Cookies", "桌面版网络 Cookies 数据库"),
            ("Local Storage", "桌面版 Local Storage 本地存储"),
            ("Session Storage", "桌面版 Session Storage 会话存储"),
            ("IndexedDB", "桌面版 IndexedDB 离线库"),
            ("Network/TransportSecurity", "桌面版 HSTS 传输状态指纹"),
            ("Network/Trust Tokens", "桌面版 Trust Tokens 令牌库"),
            ("ant-did", "桌面版设备唯一标识（ant-did）"),
            ("ant-device-registry.json", "桌面版设备注册表"),
            ("ccd-ids.json", "桌面版会话盐值标识"),
            ("buddy-tokens.json", "桌面版伴随令牌"),
            ("claude-code-sessions", "桌面版内置 Code 账号会话目录"),
            ("scratch-workspaces", "桌面版旧账号 UUID 工作区"),
        ];
        let mut t1_bytes = 0u64;
        let mut t1_hits = 0u32;
        for (rel, _) in tier1_subpaths {
            let p = data_dir.join(rel);
            if p.exists() {
                let (b, _) = measure_path_stats(&p);
                t1_bytes = t1_bytes.saturating_add(b);
                t1_hits = t1_hits.saturating_add(1);
            }
        }
        if t1_hits > 0 {
            items.push(PurifyItem {
                id: "desktop_identity_store".to_string(),
                label: format!("桌面版登录 Cookie、本地存储与 HSTS（{} 项）", t1_hits),
                tier: 1,
                bytes: t1_bytes,
                count: t1_hits,
                kind: "desktop".to_string(),
            });
        }

        let (all_bytes, all_count) = measure_path_stats(&data_dir);
        let other_bytes = all_bytes.saturating_sub(t1_bytes);
        if all_count > 0 && (other_bytes > 0 || t1_hits == 0) {
            items.push(PurifyItem {
                id: "desktop_data_cache".to_string(),
                label: "桌面版配置、DIPS 追踪库与运行时缓存".to_string(),
                tier: 2,
                bytes: other_bytes.max(if t1_hits == 0 { all_bytes } else { 0 }),
                count: all_count,
                kind: "desktop".to_string(),
            });
        }
    }

    if profile.is_primary {
        let mut sys_bytes = 0u64;
        let mut sys_count = 0u32;
        for path in primary_desktop_aux_paths(&cfg.home_dir) {
            let (b, c) = measure_path_stats(&path);
            if c == 0 { continue; }
            if path.file_name().and_then(|n| n.to_str()) == Some("Claude-3p")
                && path.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()) == Some("Application Support")
            {
                items.push(PurifyItem {
                    id: "desktop_claude_3p".to_string(),
                    label: "Claude-3p 历史桌面容器（含独立 Cookie 与设备标识）".to_string(),
                    tier: 1,
                    bytes: b,
                    count: c,
                    kind: "desktop".to_string(),
                });
                continue;
            }
            sys_bytes = sys_bytes.saturating_add(b);
            sys_count = sys_count.saturating_add(1);
        }
        if sys_count > 0 {
            items.push(PurifyItem {
                id: "desktop_system_caches".to_string(),
                label: format!("系统级桌面端缓存、日志与偏好状态（{} 处）", sys_count),
                tier: 2,
                bytes: sys_bytes,
                count: sys_count,
                kind: "desktop".to_string(),
            });
        }
    }

    let summary = if items.is_empty() {
        "未检出 Claude 桌面版残留数据".to_string()
    } else {
        "净尘将清空桌面版会话与缓存，并自动重钉英文环境".to_string()
    };
    build_category("desktop", "Claude 桌面版", summary, items)
}

#[cfg(unix)] pub fn primary_desktop_aux_paths(home: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for dir in [
        home.join("Library/Caches"),
        home.join("Library/HTTPStorages"),
        home.join("Library/Preferences"),
        home.join("Library/Preferences/ByHost"),
        home.join("Library/Saved Application State"),
        home.join("Library/Cookies"),
        home.join("Library/Containers"),
    ] {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.to_ascii_lowercase().starts_with(CLAUDE_DESKTOP_BUNDLE_PREFIX) {
                let p = entry.path();
                if !crate::desktop_locale::is_shield_locale_pin_only_plist(&p) {
                    found.push(p);
                }
            }
        }
    }
    if let Ok(rd) = fs::read_dir(home.join("Library/Group Containers")) {
        for entry in rd.flatten() {
            let low = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if low.contains(CLAUDE_DESKTOP_BUNDLE_PREFIX) { found.push(entry.path()); }
        }
    }
    for rel in [
        "Library/Application Support/Claude-3p",
        "Library/Logs/Claude-3p",
        "Library/Caches/Claude",
        "Library/Caches/Claude-3p",
        "Library/Caches/claude-hostloop-plugins",
    ] {
        let p = home.join(rel);
        if fs::symlink_metadata(&p).is_ok() { found.push(p); }
    }
    for (dir, require_plist) in [
        (home.join("Library/Application Support/CrashReporter"), true),
        (home.join("Library/Logs/DiagnosticReports"), false),
    ] {
        let Ok(rd) = fs::read_dir(dir) else { continue };
        for entry in rd.flatten() {
            let low = entry.file_name().to_string_lossy().to_ascii_lowercase();
            let is_claude = (low.starts_with("claude_") || low.starts_with("claude-")) && !low.starts_with("claudeshield");
            if is_claude && (!require_plist || low.ends_with(".plist")) {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    found
}

/// On Windows, `ensure_desktop_locale_pin` creates `<Claude data dir>/Preferences` containing only
/// `{"locale":"en-US"}`. Exclude that single clean file so post-purify verification stays honest.
#[cfg(any(windows, test))]
pub(crate) fn is_shield_win_locale_pin_dir(dir: &Path) -> bool {
    #[cfg(windows)]
    if dir.ancestors().any(crate::platform::windows::fs_win::is_reparse_point) {
        return false;
    }
    let Ok(mut rd) = fs::read_dir(dir) else {
        return false;
    };
    let Some(Ok(first)) = rd.next() else {
        return false;
    };
    if rd.next().is_some() || first.file_name().to_string_lossy() != "Preferences" {
        return false;
    }
    let pref_path = first.path();
    #[cfg(windows)]
    if crate::platform::windows::fs_win::is_reparse_point(&pref_path) {
        return false;
    }
    let Ok(meta) = fs::symlink_metadata(&pref_path) else {
        return false;
    };
    if !meta.is_file() || meta.len() > 256 {
        return false;
    }
    fs::read(&pref_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .is_some_and(|val| {
            val.as_object().is_some_and(|obj| {
                obj.len() == 1 && obj.get("locale").and_then(|v| v.as_str()) == Some("en-US")
            })
        })
}

fn scan_cli_category(cfg: &ShieldConfig, profile: &IdentityProfile) -> (PurifyCategoryReport, Vec<String>) {
    let mut items = Vec::new();
    let mut preservable = Vec::new();
    let cli_dir = cli_dir_for_profile(cfg, profile);

    // 1. Check .claude.json (home root for primary, inside cli_dir for isolated spaces)
    let json_candidates: Vec<PathBuf> = if profile.is_primary {
        vec![cfg.home_dir.join(".claude.json"), cli_dir.join(".claude.json")]
    } else {
        vec![cli_dir.join(".claude.json")]
    };
    for path in json_candidates {
        if let Some(hit_keys) = inspect_claude_json_identity_keys(&path) {
            let (bytes, _) = measure_path_stats(&path);
            items.push(PurifyItem {
                id: format!("cli_json_{}", path.file_name().and_then(|n| n.to_str()).unwrap_or("cfg")),
                label: format!("终端身份与匿名指纹文件（含 {} 项账号字段）", hit_keys),
                tier: 1,
                bytes,
                count: hit_keys,
                kind: "cli".to_string(),
            });
        }
    }

    // 1b. Check .claude.json.backup* files (Claude Code auto-backups carrying old userID / oauthAccount)
    let mut backup_candidates = claude_json_backup_paths(&cli_dir);
    if profile.is_primary {
        backup_candidates.extend(claude_json_backup_paths(&cfg.home_dir));
    }
    if !backup_candidates.is_empty() {
        let mut b_bytes = 0u64;
        for bp in &backup_candidates {
            b_bytes = b_bytes.saturating_add(measure_path_stats(bp).0);
        }
        items.push(PurifyItem {
            id: "cli_json_backups".to_string(),
            label: format!("终端身份自动备份文件（{} 份 .claude.json.backup）", backup_candidates.len()),
            tier: 1,
            bytes: b_bytes,
            count: backup_candidates.len() as u32,
            kind: "cli".to_string(),
        });
    }

    // 2. Credentials file inside cli_dir
    let creds = cli_dir.join(".credentials.json");
    if creds.exists() {
        let (bytes, _) = measure_path_stats(&creds);
        items.push(PurifyItem {
            id: "cli_credentials".to_string(),
            label: "终端本地 OAuth 凭据文件（.credentials.json）".to_string(),
            tier: 1,
            bytes,
            count: 1,
            kind: "cli".to_string(),
        });
    }

    // 3. Scan cli_dir non-asset traces & identify preservable user engineering assets
    if cli_dir.is_dir() {
        for f in PRESERVABLE_CLI_FILES {
            if cli_dir.join(f).is_file() {
                preservable.push((*f).to_string());
            }
        }
        for d in PRESERVABLE_CLI_DIRS {
            let p = cli_dir.join(d);
            if p.is_dir() {
                let (_, c) = measure_path_stats(&p);
                if c > 0 {
                    preservable.push(format!("{}/", d));
                }
            }
        }

        let mut trace_bytes = 0u64;
        let mut trace_entries = 0u32;
        if let Ok(rd) = fs::read_dir(&cli_dir) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name == ".credentials.json"
                    || name == ".claude.json"
                    || PRESERVABLE_CLI_FILES.contains(&name.as_str())
                    || PRESERVABLE_CLI_DIRS.contains(&name.as_str())
                {
                    continue;
                }
                if name == "settings.json" {
                    if let Some(secret_hits) = inspect_settings_json_secret_keys(&entry.path()) {
                        let (b, _) = measure_path_stats(&entry.path());
                        items.push(PurifyItem {
                            id: "cli_settings_secret".to_string(),
                            label: format!("终端 settings.json 中残留 {} 项旧密钥/令牌字段", secret_hits),
                            tier: 1,
                            bytes: b,
                            count: secret_hits,
                            kind: "cli".to_string(),
                        });
                    }
                    continue;
                }
                let (b, c) = measure_path_stats(&entry.path());
                if c > 0 {
                    trace_bytes = trace_bytes.saturating_add(b);
                    trace_entries = trace_entries.saturating_add(1);
                }
            }
        }
        if trace_entries > 0 {
            items.push(PurifyItem {
                id: "cli_runtime_traces".to_string(),
                label: format!("终端会话、遥测缓存与调试记录（{} 项）", trace_entries),
                tier: 2,
                bytes: trace_bytes,
                count: trace_entries,
                kind: "cli".to_string(),
            });
        }
    }

    // 4. Primary-space auxiliary caches/logs & IDE extension globalStorage (VS Code / Cursor / Windsurf)
    if profile.is_primary {
        let mut aux_bytes = 0u64;
        let mut aux_count = 0u32;
        let mut ide_bytes = 0u64;
        let mut ide_count = 0u32;
        for (p, is_ide) in primary_cli_aux_paths(&cfg.home_dir) {
            let (b, c) = measure_path_stats(&p);
            if c == 0 { continue; }
            if is_ide {
                ide_bytes = ide_bytes.saturating_add(b);
                ide_count = ide_count.saturating_add(1);
            } else {
                aux_bytes = aux_bytes.saturating_add(b);
                aux_count = aux_count.saturating_add(1);
            }
        }
        if ide_count > 0 {
            items.push(PurifyItem {
                id: "cli_ide_extension".to_string(),
                label: format!("IDE 插件残留状态（VS Code / Cursor / Windsurf · {} 处）", ide_count),
                tier: 1,
                bytes: ide_bytes,
                count: ide_count,
                kind: "cli".to_string(),
            });
        }
        if aux_count > 0 {
            items.push(PurifyItem {
                id: "cli_aux_caches".to_string(),
                label: format!("终端外围缓存与日志目录（{} 处）", aux_count),
                tier: 2,
                bytes: aux_bytes,
                count: aux_count,
                kind: "cli".to_string(),
            });
        }
    } else {
        let scoped = scoped_cli_cache_entries(&cfg.home_dir, &profile.id);
        let mut sc_bytes = 0u64;
        let mut sc_count = 0u32;
        for p in scoped {
            let (b, c) = measure_path_stats(&p);
            if c > 0 {
                sc_bytes = sc_bytes.saturating_add(b);
                sc_count = sc_count.saturating_add(1);
            }
        }
        if sc_count > 0 {
            items.push(PurifyItem {
                id: "cli_scoped_caches".to_string(),
                label: format!("当前空间在共享终端缓存中的残留目录（{} 处）", sc_count),
                tier: 2,
                bytes: sc_bytes,
                count: sc_count,
                kind: "cli".to_string(),
            });
        }
    }

    let summary = if items.is_empty() {
        "未检出 Claude Code 终端身份残留".to_string()
    } else if !preservable.is_empty() {
        format!("将清除身份与缓存，可无损保留 {} 等工程资产", preservable.join("、"))
    } else {
        "将清除终端旧账号标识与会话缓存".to_string()
    };
    (build_category("cli", "Claude Code 终端", summary, items), preservable)
}

fn inspect_settings_json_secret_keys(path: &Path) -> Option<u32> {
    let raw = crate::fs_atomic::read_bounded_string(path, 1024 * 1024)?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let mut hits = 0u32;
    if let Some(env_obj) = val.get("env").and_then(|v| v.as_object()) {
        for key in ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN"] {
            if env_obj.get(key).and_then(|v| v.as_str()).is_some_and(|s| !s.trim().is_empty()) {
                hits += 1;
            }
        }
    }
    if val.get("apiKeyHelper").is_some_and(|v| !v.is_null()) { hits += 1; }
    (hits > 0).then_some(hits)
}

fn inspect_claude_json_identity_keys(path: &Path) -> Option<u32> {
    if fs::symlink_metadata(path).is_err() { return None; }
    let Some(raw) = crate::fs_atomic::read_bounded_string(path, 2 * 1024 * 1024) else { return Some(1); };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else { return Some(1); };
    let Some(obj) = val.as_object() else { return Some(1); };
    let hits = CLI_JSON_IDENTITY_KEYS.iter().filter(|k| obj.get(**k).is_some_and(|v| !v.is_null())).count() as u32;
    (hits > 0).then_some(hits)
}

#[cfg(unix)] fn scan_keychain_category(cfg: &ShieldConfig, profile: &IdentityProfile) -> PurifyCategoryReport {
    let mut items = Vec::new();
    if is_real_home(cfg) {
        for (service, label) in keychain_services_for_profile(cfg, profile) {
            if keychain_service_exists(&service) {
                items.push(PurifyItem {
                    id: format!("keychain_{}", sha256_hex_prefix8(&service)),
                    label, tier: 1, bytes: 0, count: 1, kind: "keychain".to_string(),
                });
            }
        }
    }
    let summary = if items.is_empty() {
        "钥匙串中未检出当前空间的旧登录凭据".to_string()
    } else {
        "防止清理文件后旧凭据从系统钥匙串自动回弹".to_string()
    };
    build_category("keychain", "macOS 钥匙串凭据", summary, items)
}

/// Metadata-only Keychain probe (NO `-w` flag => never reads secrets, never triggers password dialog).
#[cfg(unix)] pub(crate) fn keychain_service_exists(service: &str) -> bool {
    Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", service])
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .status().map(|s| s.success()).unwrap_or(false)
}

/// Read-only static audit of shell rc files. Captures ONLY (file_label, var_name, line_number) — never values.
pub fn scan_shell_env_warnings(home: &Path) -> Vec<EnvSecretWarning> {
    #[cfg(unix)] let files = [".zshrc", ".zprofile", ".bashrc", ".bash_profile", ".zshenv", ".config/fish/config.fish"];
    #[cfg(windows)] let files=[".zshrc",".bashrc","Documents/PowerShell/Microsoft.PowerShell_profile.ps1","Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1","Documents/PowerShell/profile.ps1","Documents/WindowsPowerShell/profile.ps1"];
    let mut warnings = Vec::new();
    for name in files {
        let Some(content) = crate::fs_atomic::read_bounded_string(&home.join(name), 512 * 1024) else { continue };
        let is_fish = name.ends_with(".fish");
        for (idx, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') { continue; }
            if is_fish {
                let mut toks = trimmed.split_whitespace();
                if toks.next() == Some("set") {
                    if let Some(var) = toks.find(|t| !t.starts_with('-')) {
                        if AUDITED_ENV_VARS.contains(&var) {
                            warnings.push(EnvSecretWarning { file_label: format!("~/{}", name), var_name: var.to_string(), line_number: (idx + 1) as u32 });
                        }
                    }
                }
                continue;
            }
            let stripped = trimmed.strip_prefix("export ").map(str::trim_start).unwrap_or(trimmed);
            let Some(var_part) = stripped.split('=').next().map(str::trim) else { continue };
            #[cfg(windows)] let var_part = var_part.strip_prefix("$env:").unwrap_or(var_part);
            if AUDITED_ENV_VARS.contains(&var_part) && stripped.contains('=') {
                warnings.push(EnvSecretWarning { file_label: format!("~/{}", name), var_name: var_part.to_string(), line_number: (idx + 1) as u32 });
            }
        }
    }
    warnings
}

fn build_category(id: &str, title: &str, summary: String, items: Vec<PurifyItem>) -> PurifyCategoryReport {
    let tier1_count = items.iter().filter(|i| i.tier == 1).count() as u32;
    let tier2_count = items.iter().filter(|i| i.tier == 2).count() as u32;
    let bytes = items.iter().map(|i| i.bytes).fold(0u64, u64::saturating_add);
    PurifyCategoryReport { id: id.to_string(), title: title.to_string(), summary, tier1_count, tier2_count, bytes, items }
}

pub fn short_uuid(uuid: &str) -> String { uuid.chars().take(8).collect() }

#[cfg(test)]
#[path = "space_purify_tests.rs"]
mod tests;
