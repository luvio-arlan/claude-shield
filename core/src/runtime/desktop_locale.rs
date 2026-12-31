//! Claude Desktop language/region pin (per-app Cocoa defaults, nothing global).
//!
//! Evidence (Electron 45.3.3 / Chromium 156, macOS `AppleLanguages=[zh-Hans-CN]`, `AppleLocale=zh_CN`,
//! Desktop launched exactly like `spawn_hardened_claude_desktop` with `--lang=en-US` + `TZ` + `LC_ALL`):
//! `navigator.language`, `Intl` and `Date()` are `en-US`, but Chromium appends Cocoa's language list
//! (`navigator.languages = ["en-US","zh-Hans-CN"]`), Claude Desktop hands
//! `app.getPreferredSystemLanguages()` to claude.ai as `window.desktopPreferredLanguages` (and picks
//! its UI locale / directory `Accept-Language` from it), and `getSystemLocale()` /
//! `getLocaleCountryCode()` report `zh-CN` / `CN`. `--lang` cannot reach any of these.
//!
//! Fix: pin `AppleLanguages=[en-US]` + `AppleLocale=en_US` in Claude Desktop's OWN bundle domain
//! (`defaults write com.anthropic.claudefordesktop …`), before it starts. Every value above becomes
//! `en-US` / `US`; the global domain and every other app stay untouched. The pre-Shield values are
//! recorded once in `backup/meta.json`; uninstall restores them exactly (absent keys are deleted).
//! Never pass `-AppleLanguages (en-US)` on Desktop's argv: Chromium treats `(en-US)` as a URL/file.

use crate::aegis_install::is_real_home;
use crate::config::ShieldConfig;
use crate::setup::BackupMeta;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const CLAUDE_DESKTOP_BUNDLE_ID: &str = "com.anthropic.claudefordesktop";
pub const DESKTOP_LANGUAGES: &[&str] = &["en-US"];
pub const DESKTOP_LOCALE: &str = "en_US";
const KEY_LANGUAGES: &str = "AppleLanguages";
const KEY_LOCALE: &str = "AppleLocale";
const DEFAULTS_BIN: &str = "/usr/bin/defaults";

/// Plain-language outcome shown by setup / autopilot.
pub const DESKTOP_LOCALE_PINNED_ACTION: &str =
    "已将 Claude 桌面版的语言与地区固定为英语（美国）（仅作用于 Claude 桌面版，下次启动生效）";

/// Claude Desktop's own locale keys as they were before Claude Shield first pinned them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopLocaleBackup {
    /// `AppleLanguages` (`None` = the key did not exist).
    pub languages: Option<Vec<String>>,
    /// `AppleLocale` (`None` = the key did not exist).
    pub locale: Option<String>,
}

/// Typed access to one preferences domain (real: `/usr/bin/defaults`; tests: in-memory).
pub(crate) trait PrefStore {
    fn read_array(&self, key: &str) -> Result<Option<Vec<String>>, String>;
    fn read_string(&self, key: &str) -> Result<Option<String>, String>;
    fn write_array(&mut self, key: &str, value: &[String]) -> Result<(), String>;
    fn write_string(&mut self, key: &str, value: &str) -> Result<(), String>;
    fn delete(&mut self, key: &str) -> Result<(), String>;
}

/// Claude Desktop's own bundle domain, through `/usr/bin/defaults` (cfprefsd-coherent).
struct DefaultsDomain {
    domain: &'static str,
}

fn is_missing_key_message(stderr: &str) -> bool {
    stderr.contains("does not exist") || stderr.contains("Could not find") || stderr.contains("not found")
}

impl DefaultsDomain {
    fn run(&self, args: &[&str]) -> Result<std::process::Output, String> {
        Command::new(DEFAULTS_BIN)
            .args(args)
            .env("LC_ALL", "C")
            .env("LANG", "C")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("无法执行 defaults: {}", e))
    }

    fn read_raw(&self, key: &str) -> Result<Option<String>, String> {
        let out = self.run(&["read", self.domain, key])?;
        if out.status.success() {
            return Ok(Some(String::from_utf8_lossy(&out.stdout).into_owned()));
        }
        let err = String::from_utf8_lossy(&out.stderr);
        if is_missing_key_message(&err) {
            Ok(None)
        } else {
            Err(format!("读取 Claude 桌面版 {} 失败: {}", key, err.trim()))
        }
    }

    fn checked(&self, args: &[&str], what: &str) -> Result<(), String> {
        let out = self.run(args)?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!("{}失败: {}", what, String::from_utf8_lossy(&out.stderr).trim()))
        }
    }
}

impl PrefStore for DefaultsDomain {
    fn read_array(&self, key: &str) -> Result<Option<Vec<String>>, String> {
        match self.read_raw(key)? {
            None => Ok(None),
            Some(raw) => parse_defaults_array(&raw)
                .map(Some)
                .ok_or_else(|| format!("Claude 桌面版 {} 不是字符串数组，已跳过", key)),
        }
    }

    fn read_string(&self, key: &str) -> Result<Option<String>, String> {
        match self.read_raw(key)? {
            None => Ok(None),
            Some(raw) => parse_defaults_string(&raw)
                .map(Some)
                .ok_or_else(|| format!("Claude 桌面版 {} 不是字符串，已跳过", key)),
        }
    }

    fn write_array(&mut self, key: &str, value: &[String]) -> Result<(), String> {
        let quoted: Vec<String> = value.iter().map(|v| quote_plist_string(v)).collect();
        let mut args = vec!["write", self.domain, key, "-array"];
        args.extend(quoted.iter().map(String::as_str));
        self.checked(&args, &format!("写入 Claude 桌面版 {} ", key))
    }

    fn write_string(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.checked(&["write", self.domain, key, "-string", value], &format!("写入 Claude 桌面版 {} ", key))
    }

    fn delete(&mut self, key: &str) -> Result<(), String> {
        let out = self.run(&["delete", self.domain, key])?;
        let err = String::from_utf8_lossy(&out.stderr);
        if out.status.success() || is_missing_key_message(&err) {
            Ok(())
        } else {
            Err(format!("还原 Claude 桌面版 {} 失败: {}", key, err.trim()))
        }
    }
}

/// `-array` items are parsed as old-style plist values: quote them so any string round-trips.
fn quote_plist_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Parse `defaults read <domain> <key>` output for an array of strings, e.g.
/// `(\n    "zh-Hans-CN",\n    en\n)` (items quoted only when needed; `\"`, `\\`, `\Uxxxx` escapes).
pub(crate) fn parse_defaults_array(raw: &str) -> Option<Vec<String>> {
    let inner = raw.trim().strip_prefix('(')?.strip_suffix(')')?;
    let mut chars = inner.chars().peekable();
    let mut items = Vec::new();
    loop {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        let Some(&first) = chars.peek() else { break };
        let item = if first == '"' {
            chars.next();
            let mut units: Vec<u16> = Vec::new();
            loop {
                match chars.next()? {
                    '"' => break,
                    '\\' => match chars.next()? {
                        '"' => units.push(u16::from(b'"')),
                        '\'' => units.push(u16::from(b'\'')),
                        '\\' => units.push(u16::from(b'\\')),
                        'n' => units.push(u16::from(b'\n')),
                        'r' => units.push(u16::from(b'\r')),
                        't' => units.push(u16::from(b'\t')),
                        'a' => units.push(0x07),
                        'b' => units.push(0x08),
                        'f' => units.push(0x0c),
                        'v' => units.push(0x0b),
                        'U' => {
                            let hex: String = (0..4).filter_map(|_| chars.next()).collect();
                            units.push(u16::from_str_radix(&hex, 16).ok().filter(|_| hex.len() == 4)?);
                        }
                        d @ '0'..='7' => {
                            let mut val = (d as u16) - (b'0' as u16);
                            for _ in 0..2 {
                                if let Some(&nd @ '0'..='7') = chars.peek() {
                                    chars.next();
                                    val = (val << 3) | ((nd as u16) - (b'0' as u16));
                                } else {
                                    break;
                                }
                            }
                            units.push(val);
                        }
                        _ => return None,
                    },
                    c => {
                        let mut buf = [0u16; 2];
                        units.extend_from_slice(c.encode_utf16(&mut buf));
                    }
                }
            }
            String::from_utf16(&units).ok()?
        } else {
            let mut s = String::new();
            while let Some(&c) = chars.peek() {
                if c == ',' || c.is_whitespace() {
                    break;
                }
                if matches!(c, '(' | ')' | '{' | '}' | '"' | ';' | '=') {
                    return None;
                }
                s.push(c);
                chars.next();
            }
            s
        };
        items.push(item);
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        match chars.next() {
            None => break,
            Some(',') => continue,
            Some(_) => return None,
        }
    }
    Some(items)
}

/// `defaults read` prints a string value verbatim plus a newline; arrays/dicts are rejected.
pub(crate) fn parse_defaults_string(raw: &str) -> Option<String> {
    let value = raw.strip_suffix('\n').unwrap_or(raw);
    let t = value.trim();
    if (t.starts_with('(') && t.ends_with(')')) || (t.starts_with('{') && t.ends_with('}')) {
        return None;
    }
    Some(value.to_string())
}

pub(crate) fn backup_meta_path(cfg: &ShieldConfig) -> PathBuf {
    cfg.config_dir.join("backup").join("meta.json")
}

pub(crate) fn load_meta_strict(path: &Path) -> Result<BackupMeta, String> {
    match crate::fs_atomic::open_regular_file(path) {
        Ok((file, _)) => serde_json::from_reader(std::io::BufReader::new(file))
            .map_err(|e| format!("备份元数据 {} 已损坏，已跳过修改以防覆盖原值: {}", path.display(), e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BackupMeta::default()),
        Err(e) => Err(format!("无法读取备份元数据 {}: {}", path.display(), e)),
    }
}

pub(crate) fn save_meta(path: &Path, meta: &BackupMeta) -> Result<(), String> {
    let json = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
    crate::fs_atomic::write_atomic(path, json.as_bytes(), 0o600)
        .map_err(|e| format!("无法写入 {}: {}", path.display(), e))
}

fn pinned_languages() -> Vec<String> {
    DESKTOP_LANGUAGES.iter().map(|s| (*s).to_string()).collect()
}

/// Converge `store` to the pin. The pre-pin state is recorded in `meta_path` before the first write
/// (and never overwritten afterwards). Returns `Ok(true)` when something was changed now.
pub(crate) fn pin_desktop_locale(store: &mut dyn PrefStore, meta_path: &Path) -> Result<bool, String> {
    let lock = meta_path.parent().ok_or("缺少备份目录")?.join("meta.lock");
    let _lock = crate::platform::open_private_lock(&lock).map_err(|e| e.to_string())?;
    _lock.try_lock().map_err(|_| "语言设置正在更新，请稍后重试。")?;
    let want = pinned_languages();
    let languages = store.read_array(KEY_LANGUAGES)?;
    let locale = store.read_string(KEY_LOCALE)?;
    let languages_ok = languages.as_deref() == Some(want.as_slice());
    let locale_ok = locale.as_deref() == Some(DESKTOP_LOCALE);
    if languages_ok && locale_ok {
        return Ok(false);
    }
    let mut meta = load_meta_strict(meta_path)?;
    if meta.desktop_locale.is_none() {
        meta.desktop_locale = Some(DesktopLocaleBackup { languages, locale });
        save_meta(meta_path, &meta)?;
    }
    if !languages_ok {
        store.write_array(KEY_LANGUAGES, &want)?;
    }
    if !locale_ok {
        store.write_string(KEY_LOCALE, DESKTOP_LOCALE)?;
    }
    if store.read_array(KEY_LANGUAGES)?.as_deref() != Some(want.as_slice())
        || store.read_string(KEY_LOCALE)?.as_deref() != Some(DESKTOP_LOCALE)
    {
        return Err("Claude 桌面版语言固定未生效".to_string());
    }
    Ok(true)
}

/// Put back exactly what was there before the first pin (absent keys are deleted again).
pub(crate) fn restore_with(store: &mut dyn PrefStore, backup: &DesktopLocaleBackup) -> Result<(), String> {
    match &backup.languages {
        Some(v) => store.write_array(KEY_LANGUAGES, v)?,
        None => store.delete(KEY_LANGUAGES)?,
    }
    match &backup.locale {
        Some(v) => store.write_string(KEY_LOCALE, v),
        None => store.delete(KEY_LOCALE),
    }
}

fn desktop_locale_verified_cache() -> &'static std::sync::Mutex<Option<std::time::Instant>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<std::time::Instant>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

/// Pin Claude Desktop to `en-US` / `en_US` (setup, autopilot — 60s verification cache).
/// Hermetic: configs rooted outside the real `$HOME` never touch real defaults.
pub fn ensure_desktop_locale_pin(cfg: &ShieldConfig) -> Result<bool, String> {
    ensure_desktop_locale_pin_inner(cfg, true)
}

/// Uncached variant used immediately before launching Claude Desktop so mid-session changes
/// in System Settings cannot survive a 60s window.
pub fn ensure_desktop_locale_pin_fresh(cfg: &ShieldConfig) -> Result<bool, String> {
    ensure_desktop_locale_pin_inner(cfg, false)
}

/// Evict any cached `cfprefsd` keys for Claude Desktop's bundle domain after purging its plist
/// so re-pinning `AppleLanguages`/`AppleLocale` never resurrects stale Electron/Cocoa state.
pub(crate) fn clear_desktop_prefs_domain(cfg: &ShieldConfig) {
    if !is_real_home(cfg) {
        return;
    }
    if let Ok(mut g) = desktop_locale_verified_cache().lock() {
        *g = None;
    }
    let _ = Command::new(DEFAULTS_BIN)
        .args(["delete", CLAUDE_DESKTOP_BUNDLE_ID])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn is_shield_locale_pin_only_json(val: &serde_json::Value) -> bool {
    let Some(obj) = val.as_object() else {
        return false;
    };
    if obj.is_empty() {
        return false;
    }
    obj.iter().all(|(k, v)| match k.as_str() {
        KEY_LANGUAGES => v
            .as_array()
            .is_some_and(|arr| {
                arr.len() == DESKTOP_LANGUAGES.len()
                    && arr
                        .iter()
                        .zip(DESKTOP_LANGUAGES.iter())
                        .all(|(item, want)| item.as_str() == Some(*want))
            }),
        KEY_LOCALE => v.as_str() == Some(DESKTOP_LOCALE),
        _ => false,
    })
}

/// Returns `true` strictly when `path` is `.../Preferences/com.anthropic.claudefordesktop.plist`,
/// a regular file (never a symlink) whose entire contents are Claude Shield's own English locale pin.
pub(crate) fn is_shield_locale_pin_only_plist(path: &Path) -> bool {
    let is_target_name = path.file_name().and_then(|n| n.to_str())
        == Some("com.anthropic.claudefordesktop.plist")
        && path.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()) == Some("Preferences");
    if !is_target_name {
        return false;
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() > 4096 {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        let Ok(out) = Command::new("/usr/bin/plutil")
            .args(["-convert", "json", "-o", "-", "--"])
            .arg(path)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        else {
            return false;
        };
        if !out.status.success() {
            return false;
        }
        serde_json::from_slice::<serde_json::Value>(&out.stdout)
            .map(|v| is_shield_locale_pin_only_json(&v))
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

fn ensure_desktop_locale_pin_inner(cfg: &ShieldConfig, use_cache: bool) -> Result<bool, String> {
    if !is_real_home(cfg) {
        return Ok(false);
    }
    if use_cache {
        if let Ok(g) = desktop_locale_verified_cache().lock() {
            if let Some(ts) = *g {
                if ts.elapsed() < std::time::Duration::from_secs(60) {
                    return Ok(false);
                }
            }
        }
    }
    let mut store = DefaultsDomain { domain: CLAUDE_DESKTOP_BUNDLE_ID };
    let res = pin_desktop_locale(&mut store, &backup_meta_path(cfg));
    if res.is_ok() {
        if let Ok(mut g) = desktop_locale_verified_cache().lock() {
            *g = Some(std::time::Instant::now());
        }
    }
    res
}

/// Uninstall: restore Claude Desktop's own locale keys from the backup record (if Shield set them).
pub fn restore_desktop_locale(cfg: &ShieldConfig, backup: Option<&DesktopLocaleBackup>) -> Result<bool, String> {
    let Some(backup) = backup else {
        return Ok(false);
    };
    if !is_real_home(cfg) {
        return Ok(false);
    }
    if let Ok(mut g) = desktop_locale_verified_cache().lock() {
        *g = None;
    }
    let mut store = DefaultsDomain { domain: CLAUDE_DESKTOP_BUNDLE_ID };
    restore_with(&mut store, backup).map(|_| true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[derive(Debug, Clone, PartialEq)]
    enum Val {
        Array(Vec<String>),
        Str(String),
    }

    #[derive(Default)]
    struct MemoryStore {
        values: HashMap<String, Val>,
        fail_reads: bool,
        writes: usize,
    }

    impl PrefStore for MemoryStore {
        fn read_array(&self, key: &str) -> Result<Option<Vec<String>>, String> {
            if self.fail_reads {
                return Err("cfprefsd unavailable".into());
            }
            match self.values.get(key) {
                None => Ok(None),
                Some(Val::Array(v)) => Ok(Some(v.clone())),
                Some(Val::Str(_)) => Err("type".into()),
            }
        }
        fn read_string(&self, key: &str) -> Result<Option<String>, String> {
            if self.fail_reads {
                return Err("cfprefsd unavailable".into());
            }
            match self.values.get(key) {
                None => Ok(None),
                Some(Val::Str(v)) => Ok(Some(v.clone())),
                Some(Val::Array(_)) => Err("type".into()),
            }
        }
        fn write_array(&mut self, key: &str, value: &[String]) -> Result<(), String> {
            self.writes += 1;
            self.values.insert(key.into(), Val::Array(value.to_vec()));
            Ok(())
        }
        fn write_string(&mut self, key: &str, value: &str) -> Result<(), String> {
            self.writes += 1;
            self.values.insert(key.into(), Val::Str(value.into()));
            Ok(())
        }
        fn delete(&mut self, key: &str) -> Result<(), String> {
            self.writes += 1;
            self.values.remove(key);
            Ok(())
        }
    }

    fn temp_home(tag: &str) -> crate::TestTempPath {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        crate::TestTempPath(std::env::temp_dir().join(format!(
            "cs-desktop-locale-{}-{}-{}", tag, std::process::id(), nanos
        )))
    }

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn parses_real_defaults_output_formats() {
        // Captured from `/usr/bin/defaults read` on macOS 27.
        assert_eq!(parse_defaults_array("(\n    \"en-US\"\n)\n"), Some(s(&["en-US"])));
        assert_eq!(
            parse_defaults_array(
                "(\n    \"zh-Hans-CN\",\n    en,\n    \"en-GB\",\n    \"we\\\"ird\\\\x\",\n    \"x@rg=uszzzz\",\n    \"\\U00e9\\U4e2d\"\n)\n"
            ),
            Some(s(&["zh-Hans-CN", "en", "en-GB", "we\"ird\\x", "x@rg=uszzzz", "é中"]))
        );
        assert_eq!(parse_defaults_array("(\n)\n"), Some(Vec::new()));
        assert_eq!(parse_defaults_array("en_US\n"), None);
        assert_eq!(parse_defaults_array("{\n    a = 1;\n}\n"), None);
        assert_eq!(parse_defaults_array("(\n    \"unterminated\n)\n"), None);
        assert_eq!(parse_defaults_string("en_US\n").as_deref(), Some("en_US"));
        assert_eq!(parse_defaults_string("en_US@rg=uszzzz\n").as_deref(), Some("en_US@rg=uszzzz"));
        assert_eq!(parse_defaults_string("(\n    en\n)\n"), None);
        assert_eq!(quote_plist_string("we\"ird\\x"), "\"we\\\"ird\\\\x\"");
        assert!(is_missing_key_message("Error: Could not find key 'AppleLanguages' in domain 'x'."));
        assert!(is_missing_key_message("Error: Domain 'x' not found."));
        assert!(is_missing_key_message("The domain/default pair of (x, AppleLanguages) does not exist"));
    }

    #[test]
    fn pin_records_pristine_state_once_and_restore_deletes_absent_keys() {
        let home = temp_home("absent");
        let meta = home.join("backup/meta.json");
        let mut store = MemoryStore::default();
        assert_eq!(pin_desktop_locale(&mut store, &meta), Ok(true));
        assert_eq!(store.values.get(KEY_LANGUAGES), Some(&Val::Array(s(&["en-US"]))));
        assert_eq!(store.values.get(KEY_LOCALE), Some(&Val::Str("en_US".into())));
        let backup = load_meta_strict(&meta).expect("meta").desktop_locale.expect("recorded");
        assert_eq!(backup, DesktopLocaleBackup { languages: None, locale: None });

        // Idempotent: already pinned => no writes.
        let writes = store.writes;
        assert_eq!(pin_desktop_locale(&mut store, &meta), Ok(false));
        assert_eq!(store.writes, writes);

        // Drift (e.g. per-app language changed in System Settings) is re-pinned; the record keeps the pristine state.
        store.values.insert(KEY_LANGUAGES.into(), Val::Array(s(&["zh-Hans-CN"])));
        assert_eq!(pin_desktop_locale(&mut store, &meta), Ok(true));
        assert_eq!(load_meta_strict(&meta).expect("meta").desktop_locale, Some(backup.clone()));

        restore_with(&mut store, &backup).expect("restore");
        assert!(store.values.is_empty());
    }

    #[test]
    fn restore_puts_back_preexisting_values_exactly_and_keeps_settings_meta() {
        let home = temp_home("existing");
        let meta = home.join("backup/meta.json");
        fs::create_dir_all(meta.parent().expect("parent")).expect("mkdir");
        fs::write(&meta, r#"{"had_settings_file":true,"had_sandbox_enabled":true,"had_auto_allow_bash":false}"#)
            .expect("seed meta");
        let mut store = MemoryStore::default();
        store.values.insert(KEY_LANGUAGES.into(), Val::Array(s(&["ja-JP", "en"])));
        store.values.insert(KEY_LOCALE.into(), Val::Str("ja_JP".into()));
        let original = store.values.clone();

        assert_eq!(pin_desktop_locale(&mut store, &meta), Ok(true));
        let recorded = load_meta_strict(&meta).expect("meta");
        assert!(recorded.had_settings_file && recorded.had_sandbox_enabled && !recorded.had_auto_allow_bash);
        let backup = recorded.desktop_locale.expect("recorded");
        assert_eq!(backup.languages, Some(s(&["ja-JP", "en"])));
        assert_eq!(backup.locale.as_deref(), Some("ja_JP"));

        restore_with(&mut store, &backup).expect("restore");
        assert_eq!(store.values, original);
    }

    #[test]
    fn unreadable_domain_is_never_overwritten_or_recorded() {
        let home = temp_home("unreadable");
        let meta = home.join("backup/meta.json");
        let mut store = MemoryStore { fail_reads: true, ..MemoryStore::default() };
        assert!(pin_desktop_locale(&mut store, &meta).is_err());
        assert_eq!(store.writes, 0);
        assert!(!meta.exists());
    }

    #[test]
    fn foreign_home_configs_never_touch_real_defaults() {
        let cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-desktop-locale-home"));
        assert_eq!(ensure_desktop_locale_pin(&cfg), Ok(false));
        let backup = DesktopLocaleBackup::default();
        assert_eq!(restore_desktop_locale(&cfg, Some(&backup)), Ok(false));
        assert!(!cfg.config_dir.exists());
    }

    #[test]
    fn shield_locale_pin_only_json_accepts_only_exact_pinned_keys() {
        assert!(is_shield_locale_pin_only_json(&serde_json::json!({
            "AppleLanguages": ["en-US"],
            "AppleLocale": "en_US"
        })));
        assert!(is_shield_locale_pin_only_json(&serde_json::json!({
            "AppleLanguages": ["en-US"]
        })));
        assert!(!is_shield_locale_pin_only_json(&serde_json::json!({})));
        assert!(!is_shield_locale_pin_only_json(&serde_json::json!({
            "AppleLanguages": ["zh-Hans-CN"],
            "AppleLocale": "zh_CN"
        })));
        assert!(!is_shield_locale_pin_only_json(&serde_json::json!({
            "AppleLanguages": ["en-US"],
            "AppleLocale": "en_US",
            "SUHasLaunchedBefore": true
        })));
    }
}
