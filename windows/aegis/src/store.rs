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
use std::path::PathBuf;

#[path = "store_io.rs"]
mod store_io;
pub use store_io::write_atomic;
use store_io::{read_bytes, Writer};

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
#[derive(Debug)]
pub struct AegisStore {
    writer: Option<Writer>,
    baseline: Option<Vec<u8>>,
    load_failed: bool,
    search_changed_before_load: bool,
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
            writer: None,
            baseline: None,
            load_failed: false,
            search_changed_before_load: false,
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
        if read_only && self.writer.is_some() {
            self.writer = None;
            self.loaded_profile_id = None;
        }
        self.read_only = read_only;
    }

    pub fn load_failed(&self) -> bool {
        self.load_failed
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only || self.load_failed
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
        self.finish_read(pid, read_bytes(&path));
    }

    fn finish_read(&mut self, pid: &str, result: std::io::Result<Option<Vec<u8>>>) {
        if self.profile_id != pid {
            return;
        }
        match result {
            Ok(None) => self.finish_load(pid, None),
            Ok(Some(bytes)) => match serde_json::from_slice(&bytes) {
                Ok(snapshot) => {
                    self.baseline = Some(bytes);
                    self.finish_load(pid, Some(snapshot));
                }
                Err(_) => self.load_failed = true,
            },
            Err(_) => self.load_failed = true,
        }
    }

    /// Separate step for testing/async flows: clears in-memory state and marks unloaded.
    pub fn begin_load(&mut self, pid: &str) {
        // Disconnect and join before the next profile can read or publish a snapshot.
        self.writer = None;
        self.baseline = None;
        self.load_failed = false;
        self.search_changed_before_load = false;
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
        if !self.search_changed_before_load {
            self.search_engine = snap.search_engine;
        }
        if !self.changed_before_load {
            self.favorites = if snap.favorites.is_empty() {
                Self::default_favorites()
            } else {
                snap.favorites
            };
            self.bookmarks = snap.bookmarks;
            self.bookmark_urls = self.bookmarks.iter().map(|b| b.url.to_owned()).collect();
            self.history = snap.history;
            self.history.truncate(MAX_HISTORY_ENTRIES);
            if self.language_changed_before_load {
                let _ = self.save_if_loaded();
            }
            return;
        }

        // Merge early in-memory changes made while disk load was still in flight.
        let early_hist: HashSet<String> = self.history.iter().map(|h| h.url.to_owned()).collect();
        for item in snap.history {
            if !early_hist.contains(&item.url) {
                self.history.push(item);
            }
        }
        self.history.truncate(MAX_HISTORY_ENTRIES);

        let early_bm: HashSet<String> = self.bookmarks.iter().map(|b| b.url.to_owned()).collect();
        for bm in snap.bookmarks {
            if !early_bm.contains(&bm.url) {
                self.bookmarks.push(bm);
            }
        }
        self.bookmark_urls = self.bookmarks.iter().map(|b| b.url.to_owned()).collect();

        if self.favorites == Self::default_favorites() && !snap.favorites.is_empty() {
            self.favorites = snap.favorites;
        }
        let _ = self.save_if_loaded();
    }

    /// LOAD-BEFORE-SAVE INVARIANT: refuses to write to disk until `loaded_profile_id == profile_id`.
    /// Also refuses all writes in `read_only` mode (Private Windows never mutate `store.json`).
    pub fn save_if_loaded(&mut self) -> Result<bool, String> {
        if self.is_read_only() {
            return Ok(false);
        }
        if self.loaded_profile_id.as_deref() != Some(self.profile_id.as_str()) {
            self.changed_before_load = true;
            return Ok(false);
        }
        if let Some(writer) = &self.writer {
            writer.flush(Some(self.snapshot()))?;
        } else {
            self.start_writer()?;
            self.flush()?;
        }
        Ok(true)
    }

    fn snapshot(&self) -> StoreSnapshot {
        StoreSnapshot {
            search_engine: self.search_engine,
            ui_language: self.ui_language,
            favorites: self.favorites.clone(),
            bookmarks: self.bookmarks.clone(),
            history: self.history.clone(),
        }
    }

    fn start_writer(&mut self) -> Result<(), String> {
        let path = self.store_file_path(&self.profile_id);
        self.writer = Some(Writer::start(path, self.baseline.clone(), self.snapshot())?);
        self.baseline = None;
        Ok(())
    }

    pub fn flush(&self) -> Result<usize, String> {
        self.writer
            .as_ref()
            .map_or(Ok(0), |writer| writer.flush(None))
    }

    pub fn set_search_engine(&mut self, engine: SearchEngine) {
        if !self.is_loaded() {
            self.search_changed_before_load = true;
        }
        self.search_engine = engine;
        let _ = self.save_if_loaded();
    }

    pub fn set_ui_language(&mut self, lang: UiLanguage) {
        if self.is_read_only() {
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
        if self.is_read_only() {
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
        if !self.is_loaded() {
            self.changed_before_load = true;
            return;
        }
        let queued = match &self.writer {
            Some(writer) => writer.visit(self.history[0].clone()),
            None => self.start_writer(),
        };
        if let Err(err) = queued {
            eprintln!("Aegis history save failed: {err}");
        }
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
        if self.is_read_only() {
            return false;
        }
        let abs = raw_url.trim().to_string();
        if let Some(pos) = self.bookmarks.iter().position(|b| b.url == abs) {
            self.bookmarks.remove(pos);
            self.bookmark_urls.remove(&abs);
            let _ = self.save_if_loaded();
            return false;
        }
        let label = if title.trim().is_empty() {
            parse_url(&abs)
                .map(|u| u.host)
                .unwrap_or_else(|| abs.clone())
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
        if self.is_read_only() {
            return AddFavoriteResult::InvalidInput;
        }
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
        if self.is_read_only() || id == "claude" {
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

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
