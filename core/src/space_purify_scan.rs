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
use crate::profiles::{active_profile, desktop_user_data_dir, load_profiles, IdentityProfile};
use crate::space_purify::{
    claude_json_backup_paths, compute_contamination_score, load_last_purified_ip,
    load_pending_webkit_purges, measure_path_stats, primary_cli_aux_paths, scan_headline,
    sha256_hex_prefix8, EnvSecretWarning, PurifyCategoryReport, PurifyItem, PurifyScanReport,
    PRESERVABLE_CLI_DIRS, PRESERVABLE_CLI_FILES,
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

pub fn resolve_target_profile(cfg: &ShieldConfig, profile_id: Option<&str>) -> IdentityProfile {
    let store = load_profiles(cfg);
    if let Some(id) = profile_id.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(found) = store.profiles.into_iter().find(|p| p.id == id) {
            return found;
        }
    }
    active_profile(cfg)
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
            ("Claude Safe Storage".to_string(), "Claude 桌面版加密存储密钥".to_string()),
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
    let profile = resolve_target_profile(cfg, profile_id);
    let (aegis_cat, aegis_bookmark_count) = scan_aegis_category(cfg, &profile);
    let desktop_cat = scan_desktop_category(cfg, &profile);
    let (cli_cat, preservable_assets) = scan_cli_category(cfg, &profile);
    let keychain_cat = scan_keychain_category(cfg, &profile);

    let categories = vec![aegis_cat, desktop_cat, cli_cat, keychain_cat];
    let env_warnings = if profile.is_primary {
        scan_shell_env_warnings(&cfg.home_dir)
    } else {
        Vec::new()
    };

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
    if let Ok(raw) = fs::read_to_string(&downloads_path) {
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
    if let Ok(raw) = fs::read_to_string(&store_path) {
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

    let summary = if items.is_empty() {
        format!("当前容器 {} 未发现持久化登录痕迹", short_uuid(&profile.store_uuid))
    } else {
        format!("净尘将换发全新独立容器，并清除旧容器 {}", short_uuid(&profile.store_uuid))
    };
    (build_category("aegis", "Aegis 浏览器容器", summary, items), bookmark_count)
}

#[cfg(unix)] pub fn find_aegis_webkit_store_dir(home: &Path, store_uuid: &str) -> Option<PathBuf> {
    let base = home
        .join("Library/WebKit")
        .join(AEGIS_BUNDLE_ID)
        .join("WebsiteData/DataStores");
    let rd = fs::read_dir(&base).ok()?;
    for entry in rd.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().eq_ignore_ascii_case(store_uuid) {
            return Some(entry.path());
        }
    }
    None
}

fn scan_desktop_category(cfg: &ShieldConfig, profile: &IdentityProfile) -> PurifyCategoryReport {
    let mut items = Vec::new();
    let data_dir = desktop_dir_for_profile(cfg, profile);

    if data_dir.exists() {
        let tier1_subpaths: &[(&str, &str)] = &[
            ("Cookies", "桌面版 Cookies 数据库"),
            ("Network/Cookies", "桌面版网络 Cookies 数据库"),
            ("Local Storage", "桌面版 Local Storage 本地存储"),
            ("Session Storage", "桌面版 Session Storage 会话存储"),
            ("IndexedDB", "桌面版 IndexedDB 离线库"),
            ("Network/TransportSecurity", "桌面版 HSTS 传输状态指纹"),
            ("Network/Trust Tokens", "桌面版 Trust Tokens 令牌库"),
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

    // Primary space also owns macOS system caches & HTTPStorages for Claude Desktop
    if profile.is_primary {
        let mut sys_bytes = 0u64;
        let mut sys_count = 0u32;
        for path in primary_desktop_aux_paths(&cfg.home_dir) {
            let (b, c) = measure_path_stats(&path);
            if c > 0 {
                sys_bytes = sys_bytes.saturating_add(b);
                sys_count = sys_count.saturating_add(1);
            }
        }
        if sys_count > 0 {
            items.push(PurifyItem {
                id: "desktop_system_caches".to_string(),
                label: format!("系统级桌面端缓存与偏好状态（{} 处）", sys_count),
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
    let parents = [
        home.join("Library/Caches"),
        home.join("Library/HTTPStorages"),
        home.join("Library/Preferences"),
        home.join("Library/Saved Application State"),
    ];
    for dir in parents {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(CLAUDE_DESKTOP_BUNDLE_PREFIX) {
                found.push(entry.path());
            }
        }
    }
    found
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
    let raw = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let mut hits = 0u32;
    if let Some(env_obj) = val.get("env").and_then(|v| v.as_object()) {
        for key in ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN"] {
            if env_obj
                .get(key)
                .and_then(|v| v.as_str())
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
            {
                hits += 1;
            }
        }
    }
    if val.get("apiKeyHelper").map(|v| !v.is_null()).unwrap_or(false) {
        hits += 1;
    }
    (hits > 0).then_some(hits)
}

fn inspect_claude_json_identity_keys(path: &Path) -> Option<u32> {
    let raw = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let obj = val.as_object()?;
    let hits = CLI_JSON_IDENTITY_KEYS
        .iter()
        .filter(|k| obj.get(**k).map(|v| !v.is_null()).unwrap_or(false))
        .count() as u32;
    if hits > 0 {
        Some(hits)
    } else {
        None
    }
}

#[cfg(unix)] fn scan_keychain_category(cfg: &ShieldConfig, profile: &IdentityProfile) -> PurifyCategoryReport {
    let mut items = Vec::new();
    // Hermetic guard: never query real macOS Keychain when tests use a synthetic temp HOME.
    if is_real_home(cfg) {
        for (service, label) in keychain_services_for_profile(cfg, profile) {
            if keychain_service_exists(&service) {
                items.push(PurifyItem {
                    id: format!("keychain_{}", sha256_hex_prefix8(&service)),
                    label,
                    tier: 1,
                    bytes: 0,
                    count: 1,
                    kind: "keychain".to_string(),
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
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Read-only static audit of shell rc files. Strictly captures ONLY (file_label, var_name, line_number)
/// and NEVER extracts, stores, or returns the value after `=`.
pub fn scan_shell_env_warnings(home: &Path) -> Vec<EnvSecretWarning> {
    #[cfg(unix)] let files = [".zshrc", ".zprofile", ".bashrc", ".bash_profile", ".zshenv", ".config/fish/config.fish"];
    #[cfg(windows)] let files=[".zshrc",".bashrc","Documents/PowerShell/Microsoft.PowerShell_profile.ps1","Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1","Documents/PowerShell/profile.ps1","Documents/WindowsPowerShell/profile.ps1"];
    let mut warnings = Vec::new();
    for name in files {
        let path = home.join(name);
        let Ok(content) = fs::read_to_string(&path) else { continue };
        let is_fish = name.ends_with(".fish");
        for (idx, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if is_fish {
                let mut toks = trimmed.split_whitespace();
                if toks.next() == Some("set") {
                    if let Some(var) = toks.find(|t| !t.starts_with('-')) {
                        if AUDITED_ENV_VARS.contains(&var) {
                            warnings.push(EnvSecretWarning {
                                file_label: format!("~/{}", name),
                                var_name: var.to_string(),
                                line_number: (idx + 1) as u32,
                            });
                        }
                    }
                }
                continue;
            }
            let stripped = trimmed
                .strip_prefix("export ")
                .map(str::trim_start)
                .unwrap_or(trimmed);
            let Some(var_part) = stripped.split('=').next().map(str::trim) else {
                continue;
            };
            #[cfg(windows)] let var_part=var_part.strip_prefix("$env:").unwrap_or(var_part);
            if AUDITED_ENV_VARS.contains(&var_part) && stripped.contains('=') {
                warnings.push(EnvSecretWarning {
                    file_label: format!("~/{}", name),
                    var_name: var_part.to_string(),
                    line_number: (idx + 1) as u32,
                });
            }
        }
    }
    warnings
}

fn build_category(id: &str, title: &str, summary: String, items: Vec<PurifyItem>) -> PurifyCategoryReport {
    let tier1_count = items.iter().filter(|i| i.tier == 1).count() as u32;
    let tier2_count = items.iter().filter(|i| i.tier == 2).count() as u32;
    let bytes = items.iter().map(|i| i.bytes).fold(0u64, u64::saturating_add);
    PurifyCategoryReport {
        id: id.to_string(),
        title: title.to_string(),
        summary,
        tier1_count,
        tier2_count,
        bytes,
        items,
    }
}

pub fn short_uuid(uuid: &str) -> String {
    uuid.chars().take(8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::DEFAULT_PRIMARY_STORE_UUID;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_cfg(tag: &str) -> ShieldConfig {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let home = std::env::temp_dir().join(format!("cs-purify-scan-{}-{}", tag, nanos));
        fs::create_dir_all(home.join(".config/claude-guard")).unwrap();
        let mut cfg = ShieldConfig::from_home(home);
        cfg.expected_ip = "45.77.12.34".to_string();
        cfg.proxy_port = 7897;
        cfg.target_tz = "America/Los_Angeles".to_string();
        cfg
    }

    #[test]
    fn clean_home_scores_zero_and_env_audit_never_leaks_secret_values() {
        let cfg = temp_cfg("clean");
        let report = scan_space_traces(&cfg, None);
        assert_eq!(report.risk_score, 0);
        assert_eq!(report.risk_grade, "clean");
        assert_eq!(report.total_items, 0);

        // Write a .zshrc containing a mock API key and ensure secret never appears in JSON.
        let secret = "sk-ant-api03-SUPERSECRET-NEVER-LEAK-998877";
        fs::write(
            cfg.home_dir.join(".zshrc"),
            format!("# comment\nexport ANTHROPIC_API_KEY=\"{}\"\n", secret),
        )
        .unwrap();
        #[cfg(unix)]
        {
            fs::create_dir_all(cfg.home_dir.join(".config/fish")).unwrap();
            fs::write(cfg.home_dir.join(".config/fish/config.fish"), format!("set -gx CLAUDE_CODE_OAUTH_TOKEN {}\n", secret)).unwrap();
        }
        #[cfg(windows)]
        {
            fs::create_dir_all(cfg.home_dir.join("Documents/PowerShell")).unwrap();
            fs::write(cfg.home_dir.join("Documents/PowerShell/profile.ps1"), format!("$env:CLAUDE_CODE_OAUTH_TOKEN = \"{}\"\n", secret)).unwrap();
        }
        let report2 = scan_space_traces(&cfg, None);
        assert_eq!(report2.env_warnings.len(), 2);
        assert!(report2.env_warnings.iter().any(|w| w.var_name == "ANTHROPIC_API_KEY" && w.line_number == 2));
        assert!(report2.env_warnings.iter().any(|w| w.var_name == "CLAUDE_CODE_OAUTH_TOKEN"));
        let serialized = serde_json::to_string(&report2).unwrap();
        assert!(!serialized.contains(secret));
        let _ = fs::remove_dir_all(&cfg.home_dir);
    }

    #[test]
    fn scanner_detects_desktop_cli_aegis_and_preservable_assets() {
        let cfg = temp_cfg("dirty");
        let desk = desktop_dir_for_profile(&cfg,&active_profile(&cfg)).join("Network");
        fs::create_dir_all(&desk).unwrap();
        fs::write(desk.join("Cookies"), vec![1u8; 4096]).unwrap();

        fs::write(
            cfg.home_dir.join(".claude.json"),
            r#"{"userID":"u-123","oauthAccount":{"emailAddress":"a@b.com"}}"#,
        )
        .unwrap();
        let cli_dir = cfg.home_dir.join(".claude");
        fs::create_dir_all(cli_dir.join("skills/my-skill")).unwrap();
        fs::create_dir_all(cli_dir.join("statsig")).unwrap();
        fs::write(cli_dir.join("CLAUDE.md"), "# keep me").unwrap();
        fs::write(cli_dir.join("skills/my-skill/SKILL.md"), "# skill").unwrap();
        fs::write(cli_dir.join("statsig/cache.json"), "{}").unwrap();

        #[cfg(windows)] let webkit=crate::platform::windows::aegis_win::profiles_root(&cfg.home_dir).join(DEFAULT_PRIMARY_STORE_UUID);
        #[cfg(unix)] let webkit = cfg
            .home_dir
            .join("Library/WebKit/com.local.claude.shield.aegis/WebsiteData/DataStores")
            .join(DEFAULT_PRIMARY_STORE_UUID);
        fs::create_dir_all(&webkit).unwrap();
        fs::write(webkit.join("cookies.db"), vec![2u8; 2048]).unwrap();

        let report = scan_space_traces(&cfg, None);
        assert!(report.risk_score >= 60);
        assert_eq!(report.risk_grade, "critical");
        assert!(report.tier1_items >= 3);
        assert!(report.preservable_assets.iter().any(|s| s == "CLAUDE.md"));
        assert!(report.preservable_assets.iter().any(|s| s == "skills/"));
        let _ = fs::remove_dir_all(&cfg.home_dir);
    }

    #[test]
    fn purify_scans_and_wipes_claude_json_backups_aux_caches_and_ide_storage() {
        let cfg = temp_cfg("backups-ide");
        fs::write(cfg.home_dir.join(".claude.json.backup"), r#"{"userID":"old-1"}"#).unwrap();
        fs::write(cfg.home_dir.join(".claude.json.backup.1700000"), r#"{"userID":"old-2"}"#).unwrap();
        let cli_dir = cfg.home_dir.join(".claude");
        fs::create_dir_all(&cli_dir).unwrap();
        fs::write(cli_dir.join("CLAUDE.md"), "# keep").unwrap();
        #[cfg(unix)]
        let (aux, ide) = (
            cfg.home_dir.join(".cache/claude-cli-nodejs"),
            cfg.home_dir.join("Library/Application Support/Code/User/globalStorage/anthropic.claude-code"),
        );
        #[cfg(windows)]
        let (aux, ide) = (
            crate::platform::windows::app_data(&cfg.home_dir, true).join("claude-cli-nodejs"),
            crate::platform::windows::app_data(&cfg.home_dir, false).join("Code/User/globalStorage/anthropic.claude-code"),
        );
        fs::create_dir_all(&aux).unwrap();
        fs::write(aux.join("session.log"), "trace").unwrap();
        fs::create_dir_all(&ide).unwrap();
        fs::write(ide.join("state.vscdb"), "old-state").unwrap();

        let pre = scan_space_traces(&cfg, None);
        let cli_cat = pre.categories.iter().find(|c| c.id == "cli").expect("cli cat");
        assert!(cli_cat.items.iter().any(|i| i.id == "cli_json_backups" && i.count == 2));
        assert!(cli_cat.items.iter().any(|i| i.id == "cli_ide_extension"));
        assert!(cli_cat.items.iter().any(|i| i.id == "cli_aux_caches"));

        let res = crate::space_purify_exec::execute_space_purify(&cfg, &crate::space_purify::PurifyOptions::default());
        assert!(res.verified_clean, "residuals={:?}", res.residuals);
        assert!(!cfg.home_dir.join(".claude.json.backup").exists());
        assert!(!cfg.home_dir.join(".claude.json.backup.1700000").exists());
        assert!(!aux.exists() && !ide.exists());
        assert_eq!(fs::read_to_string(cli_dir.join("CLAUDE.md")).unwrap(), "# keep");
        let _ = fs::remove_dir_all(&cfg.home_dir);
    }
}
