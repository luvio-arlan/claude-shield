//! 100% Local-Only Browser Store: Search Engines · Favorites · Bookmarks · History.
//!
//! Strictly local to this PC & identity profile: zero keystroke leakage to external search APIs.
//! Enforces the LOAD-BEFORE-SAVE invariant (`loaded_profile_id == Some(profile_id)` required
//! before any disk write) so startup never overwrites history/bookmarks with an empty list.

use crate::core_client::aegis_config_dir;
use crate::rules::parse_url;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const MAX_HISTORY_ENTRIES: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UiLanguage {
    #[default]
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "en")]
    En,
}

impl UiLanguage {
    pub fn id(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::En => "en",
        }
    }

    pub fn from_id(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("en") {
            Self::En
        } else {
            Self::ZhCn
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SearchEngine {
    #[default]
    Google,
    DuckDuckGo,
    Bing,
    Perplexity,
    GitHub,
}

impl SearchEngine {
    pub const ALL: &'static [SearchEngine] = &[
        SearchEngine::Google,
        SearchEngine::DuckDuckGo,
        SearchEngine::Bing,
        SearchEngine::Perplexity,
        SearchEngine::GitHub,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::DuckDuckGo => "duckduckgo",
            Self::Bing => "bing",
            Self::Perplexity => "perplexity",
            Self::GitHub => "github",
        }
    }

    pub fn from_id(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "duckduckgo" => Self::DuckDuckGo,
            "bing" => Self::Bing,
            "perplexity" => Self::Perplexity,
            "github" => Self::GitHub,
            _ => Self::Google,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Bing => "Bing",
            Self::Perplexity => "Perplexity",
            Self::GitHub => "GitHub",
        }
    }

    pub fn search_url(self, query: &str) -> String {
        let encoded = url_encode_query(query.trim());
        match self {
            Self::Google => format!("https://www.google.com/search?q={}", encoded),
            Self::DuckDuckGo => format!("https://duckduckgo.com/?q={}", encoded),
            Self::Bing => format!("https://www.bing.com/search?q={}", encoded),
            Self::Perplexity => format!("https://www.perplexity.ai/search?q={}", encoded),
            Self::GitHub => format!("https://github.com/search?q={}", encoded),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AegisFavorite {
    pub id: String,
    pub title: String,
    pub url: String,
    pub symbol: String,
    pub is_builtin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AegisBookmark {
    pub url: String,
    pub title: String,
    pub added_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AegisHistoryEntry {
    pub url: String,
    pub title: String,
    pub visit_count: u32,
    pub last_visited: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddFavoriteResult {
    Added,
    InvalidInput,
    Duplicate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoreSnapshot {
    search_engine: SearchEngine,
    #[serde(default)]
    ui_language: UiLanguage,
    favorites: Vec<AegisFavorite>,
    bookmarks: Vec<AegisBookmark>,
    history: Vec<AegisHistoryEntry>,
}

/// 100% local per-profile store with strict load-before-save protection and atomic persistence.
#[derive(Debug, Clone)]
pub struct AegisStore {
    base_dir: PathBuf,
    profile_id: String,
    loaded_profile_id: Option<String>,
    changed_before_load: bool,
    language_changed_before_load: bool,
    read_only: bool,
    pub search_engine: SearchEngine,
    pub ui_language: UiLanguage,
    pub favorites: Vec<AegisFavorite>,
    pub bookmarks: Vec<AegisBookmark>,
    bookmark_urls: HashSet<String>,
    pub history: Vec<AegisHistoryEntry>,
}

impl AegisStore {
    pub fn default_favorites() -> Vec<AegisFavorite> {
        vec![
            AegisFavorite {
                id: "claude".to_string(),
                title: "Claude.ai".to_string(),
                url: "https://claude.ai/".to_string(),
                symbol: "sparkle".to_string(),
                is_builtin: true,
            },
            AegisFavorite {
                id: "console".to_string(),
                title: "Console".to_string(),
                url: "https://console.anthropic.com/".to_string(),
                symbol: "terminal".to_string(),
                is_builtin: true,
            },
            AegisFavorite {
                id: "docs".to_string(),
                title: "Docs".to_string(),
                url: "https://docs.claude.com/".to_string(),
                symbol: "book".to_string(),
                is_builtin: true,
            },
            AegisFavorite {
                id: "billing".to_string(),
                title: "Billing".to_string(),
                url: "https://claude.ai/settings/billing".to_string(),
                symbol: "creditcard".to_string(),
                is_builtin: true,
            },
            AegisFavorite {
                id: "status".to_string(),
                title: "Status".to_string(),
                url: "https://status.claude.com/".to_string(),
                symbol: "activity".to_string(),
                is_builtin: true,
            },
        ]
    }

    pub fn new_default() -> Self {
        let base = aegis_config_dir().unwrap_or_else(|| PathBuf::from("."));
        Self::new_in_dir(base)
    }

    pub fn new_in_dir(base_dir: PathBuf) -> Self {
        Self {
            base_dir,
            profile_id: "primary".to_string(),
            loaded_profile_id: None,
            changed_before_load: false,
            language_changed_before_load: false,
            read_only: false,
            search_engine: SearchEngine::Google,
            ui_language: UiLanguage::default(),
            favorites: Self::default_favorites(),
            bookmarks: Vec::new(),
            bookmark_urls: HashSet::new(),
            history: Vec::new(),
        }
    }

    pub fn profile_id(&self) -> &str {
        &self.profile_id
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded_profile_id.as_deref() == Some(self.profile_id.as_str())
    }

    /// Private-window invariant: loads shortcuts read-only and refuses every visit/disk write.
    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub fn store_file_path(&self, pid: &str) -> PathBuf {
        let safe: String = pid
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let folder = if safe.is_empty() {
            "primary".to_string()
        } else {
            safe
        };
        self.base_dir
            .join("profiles")
            .join(folder)
            .join("store.json")
    }

    /// Begin switching to `pid` (resets in-memory state first so spaces never leak into each other),
    /// then reads & merges disk snapshot synchronously.
    pub fn load_profile(&mut self, pid: &str) {
        self.begin_load(pid);
        let path = self.store_file_path(pid);
        let snap = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<StoreSnapshot>(&raw).ok());
        self.finish_load(pid, snap);
    }

    /// Separate step for testing/async flows: clears in-memory state and marks unloaded.
    pub fn begin_load(&mut self, pid: &str) {
        self.profile_id = pid.to_string();
        self.loaded_profile_id = None;
        self.changed_before_load = false;
        self.language_changed_before_load = false;
        self.search_engine = SearchEngine::Google;
        self.ui_language = UiLanguage::default();
        self.favorites = Self::default_favorites();
        self.bookmarks.clear();
        self.bookmark_urls.clear();
        self.history.clear();
    }

    fn finish_load(&mut self, pid: &str, snap: Option<StoreSnapshot>) {
        if self.profile_id != pid {
            return;
        }
        self.loaded_profile_id = Some(pid.to_string());
        let Some(snap) = snap else {
            if self.changed_before_load || self.language_changed_before_load {
                let _ = self.save_if_loaded();
            }
            return;
        };

        if !self.language_changed_before_load {
            self.ui_language = snap.ui_language;
        }
        if !self.changed_before_load {
            self.search_engine = snap.search_engine;
            self.favorites = if snap.favorites.is_empty() {
                Self::default_favorites()
            } else {
                snap.favorites
            };
            self.bookmarks = snap.bookmarks;
            self.bookmark_urls = self.bookmarks.iter().map(|b| b.url.clone()).collect();
            self.history = snap.history;
            self.history.truncate(MAX_HISTORY_ENTRIES);
            if self.language_changed_before_load {
                let _ = self.save_if_loaded();
            }
            return;
        }

        // Merge early in-memory changes made while disk load was still in flight.
        let early_hist: HashSet<String> = self.history.iter().map(|h| h.url.clone()).collect();
        for item in snap.history {
            if !early_hist.contains(&item.url) {
                self.history.push(item);
            }
        }
        self.history.truncate(MAX_HISTORY_ENTRIES);

        let early_bm: HashSet<String> = self.bookmarks.iter().map(|b| b.url.clone()).collect();
        for bm in snap.bookmarks {
            if !early_bm.contains(&bm.url) {
                self.bookmarks.push(bm);
            }
        }
        self.bookmark_urls = self.bookmarks.iter().map(|b| b.url.clone()).collect();

        if self.favorites == Self::default_favorites() && !snap.favorites.is_empty() {
            self.favorites = snap.favorites;
        }
        let _ = self.save_if_loaded();
    }

    /// LOAD-BEFORE-SAVE INVARIANT: refuses to write to disk until `loaded_profile_id == profile_id`.
    /// Also refuses all writes in `read_only` mode (Private Windows never mutate `store.json`).
    pub fn save_if_loaded(&mut self) -> Result<bool, String> {
        if self.read_only {
            return Ok(false);
        }
        if self.loaded_profile_id.as_deref() != Some(self.profile_id.as_str()) {
            self.changed_before_load = true;
            return Ok(false);
        }
        let snap = StoreSnapshot {
            search_engine: self.search_engine,
            ui_language: self.ui_language,
            favorites: self.favorites.clone(),
            bookmarks: self.bookmarks.clone(),
            history: self.history.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&snap)
            .map_err(|e| format!("failed to serialize store: {}", e))?;
        let dst = self.store_file_path(&self.profile_id);
        write_atomic(&dst, &bytes)?;
        Ok(true)
    }

    pub fn set_search_engine(&mut self, engine: SearchEngine) {
        self.search_engine = engine;
        let _ = self.save_if_loaded();
    }

    pub fn set_ui_language(&mut self, lang: UiLanguage) {
        if self.read_only {
            return;
        }
        self.ui_language = lang;
        if !self.is_loaded() {
            self.language_changed_before_load = true;
            return;
        }
        let _ = self.save_if_loaded();
    }

    pub fn record_visit(&mut self, raw_url: &str, title: &str) {
        if self.read_only {
            return;
        }
        let Some(parsed) = parse_url(raw_url) else {
            return;
        };
        if parsed.scheme != "http" && parsed.scheme != "https" {
            return;
        }
        let abs = raw_url.trim().to_string();
        let clean_title = title.trim();
        let label = if clean_title.is_empty() {
            parsed.host
        } else {
            clean_title.to_string()
        };
        let now = Utc::now();
        if let Some(pos) = self.history.iter().position(|h| h.url == abs) {
            let mut item = self.history.remove(pos);
            item.title = label;
            item.visit_count = item.visit_count.saturating_add(1);
            item.last_visited = now;
            self.history.insert(0, item);
        } else {
            self.history.insert(
                0,
                AegisHistoryEntry {
                    url: abs,
                    title: label,
                    visit_count: 1,
                    last_visited: now,
                },
            );
            if self.history.len() > MAX_HISTORY_ENTRIES {
                self.history.truncate(MAX_HISTORY_ENTRIES);
            }
        }
        let _ = self.save_if_loaded();
    }

    pub fn clear_history(&mut self) {
        if self.read_only || !self.is_loaded() {
            return;
        }
        self.history.clear();
        let _ = self.save_if_loaded();
    }

    pub fn restore_default_favorites(&mut self) {
        if self.read_only || !self.is_loaded() {
            return;
        }
        self.favorites = Self::default_favorites();
        let _ = self.save_if_loaded();
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmark_urls.contains(url.trim())
    }

    /// Toggle bookmark status; returns `true` if added, `false` if removed.
    pub fn toggle_bookmark(&mut self, raw_url: &str, title: &str) -> bool {
        let abs = raw_url.trim().to_string();
        if let Some(pos) = self.bookmarks.iter().position(|b| b.url == abs) {
            self.bookmarks.remove(pos);
            self.bookmark_urls.remove(&abs);
            let _ = self.save_if_loaded();
            return false;
        }
        let label = if title.trim().is_empty() {
            parse_url(&abs).map(|u| u.host).unwrap_or_else(|| abs.clone())
        } else {
            title.trim().to_string()
        };
        self.bookmarks.insert(
            0,
            AegisBookmark {
                url: abs.clone(),
                title: label,
                added_at: Utc::now(),
            },
        );
        self.bookmark_urls.insert(abs);
        let _ = self.save_if_loaded();
        true
    }

    pub fn add_favorite(&mut self, title: &str, raw_url: &str) -> AddFavoriteResult {
        let clean_title = title.trim();
        let Some(resolved) = direct_url_if_host_like(raw_url) else {
            return AddFavoriteResult::InvalidInput;
        };
        if clean_title.is_empty() {
            return AddFavoriteResult::InvalidInput;
        }
        let key = normalized_url_key(&resolved);
        if self
            .favorites
            .iter()
            .any(|f| normalized_url_key(&f.url) == key)
        {
            return AddFavoriteResult::Duplicate;
        }
        let id = format!("fav-{}", Utc::now().timestamp_nanos_opt().unwrap_or(0));
        self.favorites.push(AegisFavorite {
            id,
            title: clean_title.to_string(),
            url: resolved,
            symbol: "globe".to_string(),
            is_builtin: false,
        });
        let _ = self.save_if_loaded();
        AddFavoriteResult::Added
    }

    pub fn remove_favorite(&mut self, id: &str) {
        if id == "claude" {
            return;
        }
        self.favorites.retain(|f| f.id != id);
        if self.favorites.is_empty() {
            self.favorites = Self::default_favorites();
        }
        let _ = self.save_if_loaded();
    }
}

/// Resolve omnibox input to a navigable URL (matches macOS `AegisAddress.resolve`).
pub fn resolve_omnibox_input(raw: &str, engine: SearchEngine) -> Option<String> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(direct) = direct_url_if_host_like(text) {
        return Some(direct);
    }
    Some(engine.search_url(text))
}

/// Convert explicit `http(s)://...`, `localhost[:port]`, `127.0.0.1[:port]`, `[::1][:port]`,
/// or dot-containing hostnames into a full URL; returns `None` for search phrases.
pub fn direct_url_if_host_like(raw: &str) -> Option<String> {
    let text = raw.trim();
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let parsed = parse_url(text)?;
        if parsed.host.is_empty() {
            return None;
        }
        return Some(text.to_string());
    }
    let host_part = text.split('/').next().unwrap_or(text);
    let lower_host = host_part.to_ascii_lowercase();
    if lower_host == "localhost"
        || lower_host.starts_with("localhost:")
        || lower_host == "127.0.0.1"
        || lower_host.starts_with("127.0.0.1:")
        || lower_host == "[::1]"
        || lower_host.starts_with("[::1]:")
    {
        return Some(format!("http://{}", text));
    }
    if host_part.contains('.') && !host_part.starts_with('.') && !host_part.ends_with('.') {
        let candidate = format!("https://{}", text);
        if parse_url(&candidate).is_some() {
            return Some(candidate);
        }
    }
    None
}

fn normalized_url_key(url: &str) -> String {
    url.trim()
        .to_ascii_lowercase()
        .trim_end_matches('/')
        .to_string()
}

fn url_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Crash-atomic file write (create_new temp file + sync_all + rename, Windows-safe replace).
pub fn write_atomic(dst: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {}", e))?;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let leaf = dst
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("store.json");
    let tmp = dst.with_file_name(format!(".{}.{}.{}.tmp", leaf, std::process::id(), nanos));

    let write_res = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        });
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("atomic write failed: {}", e));
    }

    // On Windows `fs::rename` fails if destination exists; remove destination first on retry.
    if let Err(first_err) = fs::rename(&tmp, dst) {
        #[cfg(windows)]
        {
            let _ = fs::remove_file(dst);
            if let Err(second_err) = fs::rename(&tmp, dst) {
                let _ = fs::remove_file(&tmp);
                return Err(format!("atomic rename failed: {}", second_err));
            }
            let _ = first_err;
        }
        #[cfg(not(windows))]
        {
            let _ = fs::remove_file(&tmp);
            return Err(format!("atomic rename failed: {}", first_err));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_store_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("aegis-store-{}-{}", tag, nanos))
    }

    #[test]
    fn ui_language_parses_supported_ids_and_defaults_to_chinese() {
        assert_eq!(UiLanguage::from_id("zh-CN"), UiLanguage::ZhCn);
        assert_eq!(UiLanguage::from_id(" EN ").id(), "en");
        assert_eq!(UiLanguage::from_id("en-US").id(), "zh-CN");
    }

    #[test]
    fn ui_language_loads_legacy_data_and_round_trips_without_losing_it() {
        let dir = temp_store_dir("ui-language");
        let mut store = AegisStore::new_in_dir(dir.clone());
        let path = store.store_file_path("primary");
        let legacy = br#"{"search_engine":"bing","favorites":[],"bookmarks":[],"history":[]}"#;
        write_atomic(&path, legacy).expect("legacy fixture");
        store.load_profile("primary");
        assert_eq!(store.ui_language, UiLanguage::ZhCn);
        assert_eq!(store.search_engine, SearchEngine::Bing);

        store.begin_load("primary");
        store.set_ui_language(UiLanguage::En);
        assert_eq!(fs::read(&path).expect("legacy bytes"), legacy);
        store.finish_load(
            "primary",
            Some(serde_json::from_slice(legacy).expect("snapshot")),
        );
        store.set_read_only(true);
        store.load_profile("primary");
        store.set_ui_language(UiLanguage::ZhCn);
        assert_eq!(store.ui_language, UiLanguage::En);
        assert_eq!(store.search_engine, SearchEngine::Bing);
        let saved: serde_json::Value =
            serde_json::from_slice(&fs::read(path).expect("saved")).expect("JSON");
        assert_eq!(saved["ui_language"], "en");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn load_before_save_invariant_prevents_wiping_disk_history() {
        let dir = temp_store_dir("load-before-save");

        // 1. Create and persist initial store with bookmark + history
        let mut s1 = AegisStore::new_in_dir(dir.clone());
        s1.load_profile("primary");
        assert!(s1.is_loaded());
        s1.toggle_bookmark("https://claude.ai/chat", "Claude Chat");
        s1.record_visit("https://docs.claude.com/en/home", "Claude Docs");
        assert_eq!(s1.bookmarks.len(), 1);
        assert_eq!(s1.history.len(), 1);

        // 2. New instance BEFORE load_profile(): mutating MUST NOT overwrite disk!
        let mut s2 = AegisStore::new_in_dir(dir.clone());
        assert!(!s2.is_loaded());
        s2.record_visit("https://status.claude.com/", "Status");
        assert!(!s2.save_if_loaded().expect("no error"));

        // Disk file MUST still retain the original bookmark + docs history
        let disk_raw = fs::read_to_string(s2.store_file_path("primary")).expect("read disk");
        assert!(disk_raw.contains("https://claude.ai/chat"));
        assert!(disk_raw.contains("https://docs.claude.com/en/home"));

        // 3. When finish_load merges disk into an unloaded instance with early edits, BOTH survive!
        let snap: StoreSnapshot = serde_json::from_str(&disk_raw).expect("parse disk");
        s2.finish_load("primary", Some(snap));
        assert!(s2.is_loaded());
        assert!(s2.is_bookmarked("https://claude.ai/chat"));
        assert!(s2.history.iter().any(|h| h.url == "https://docs.claude.com/en/home"));
        assert!(s2.history.iter().any(|h| h.url == "https://status.claude.com/"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_is_capped_at_1000_entries_and_search_engines_work() {
        let dir = temp_store_dir("cap");
        let mut store = AegisStore::new_in_dir(dir.clone());
        store.load_profile("id-abcd1234");
        for i in 0..1015 {
            store.record_visit(&format!("https://example.com/{}", i), &format!("Page {}", i));
        }
        assert_eq!(store.history.len(), MAX_HISTORY_ENTRIES);
        assert_eq!(store.history[0].url, "https://example.com/1014");

        assert_eq!(
            resolve_omnibox_input("claude.ai", SearchEngine::Google),
            Some("https://claude.ai".to_string())
        );
        assert_eq!(
            resolve_omnibox_input("localhost:3000", SearchEngine::Google),
            Some("http://localhost:3000".to_string())
        );
        assert_eq!(
            resolve_omnibox_input("rust webview2", SearchEngine::DuckDuckGo),
            Some("https://duckduckgo.com/?q=rust+webview2".to_string())
        );
        assert_eq!(
            resolve_omnibox_input("aegis browser", SearchEngine::GitHub),
            Some("https://github.com/search?q=aegis+browser".to_string())
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_only_private_store_never_records_visits_or_writes_disk() {
        let dir = temp_store_dir("readonly");
        let mut normal = AegisStore::new_in_dir(dir.clone());
        normal.load_profile("primary");
        normal.toggle_bookmark("https://claude.ai/", "Claude");
        normal.record_visit("https://claude.ai/", "Claude");
        assert_eq!(normal.add_favorite("Example", "https://example.com/"), AddFavoriteResult::Added);
        let disk_before = fs::read_to_string(normal.store_file_path("primary")).expect("disk before");

        let mut priv_store = AegisStore::new_in_dir(dir.clone());
        priv_store.set_read_only(true);
        priv_store.load_profile("primary");
        assert!(priv_store.is_read_only());
        assert!(priv_store.is_bookmarked("https://claude.ai/"));
        priv_store.record_visit("https://secret.example.com/", "Secret");
        priv_store.clear_history();
        priv_store.restore_default_favorites();
        assert_eq!(priv_store.history, normal.history);
        assert_eq!(priv_store.favorites, normal.favorites);
        assert_eq!(priv_store.save_if_loaded(), Ok(false));

        let disk_after = fs::read_to_string(normal.store_file_path("primary")).expect("disk after");
        assert_eq!(disk_before, disk_after);
        normal.clear_history();
        normal.restore_default_favorites();
        normal.load_profile("primary");
        assert!(normal.history.is_empty());
        assert_eq!(normal.favorites, AegisStore::default_favorites());
        assert!(normal.is_bookmarked("https://claude.ai/"));
        let _ = fs::remove_dir_all(&dir);
    }
}
