#[cfg(test)]
mod suite {
    use super::super::*;
    use std::fs;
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
        store.finish_read("primary", Ok(Some(legacy.to_vec())));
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
        s1.flush().expect("history persisted before second reader");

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
        s2.finish_read("primary", Ok(Some(disk_raw.into_bytes())));
        assert!(s2.is_loaded());
        assert!(s2.is_bookmarked("https://claude.ai/chat"));
        assert!(s2
            .history
            .iter()
            .any(|h| h.url == "https://docs.claude.com/en/home"));
        assert!(s2
            .history
            .iter()
            .any(|h| h.url == "https://status.claude.com/"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_is_capped_at_1000_entries_and_search_engines_work() {
        let dir = temp_store_dir("cap");
        let mut store = AegisStore::new_in_dir(dir.clone());
        store.load_profile("id-abcd1234");
        for i in 0..1015 {
            store.record_visit(
                &format!("https://example.com/{}", i),
                &format!("Page {}", i),
            );
        }
        assert_eq!(store.history.len(), MAX_HISTORY_ENTRIES);
        assert_eq!(store.history[0].url, "https://example.com/1014");
        store.flush().expect("history flushed");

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
        assert_eq!(
            normal.add_favorite("Example", "https://example.com/"),
            AddFavoriteResult::Added
        );
        let disk_before =
            fs::read_to_string(normal.store_file_path("primary")).expect("disk before");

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

    const FIXTURE: &str = r#"{"search_engine":"bing","favorites":[],"bookmarks":[{"url":"https://example.com/","title":"saved","added_at":"2025-10-01T01:01:01Z"}],"history":[]}"#;

    #[test]
    fn failed_decode_or_read_never_authorizes_writes_and_can_retry() {
        let dir = temp_store_dir("load-failure");
        let mut store = AegisStore::new_in_dir(dir.clone());
        let path = store.store_file_path("primary");
        let bad = FIXTURE.replace("\"history\":[]", "\"history\":null");
        for denied in [false, true] {
            let original = if denied { FIXTURE } else { &bad };
            write_atomic(&path, original.as_bytes()).unwrap();
            if denied {
                store.begin_load("primary");
                store.finish_read("primary", Err(std::io::ErrorKind::PermissionDenied.into()));
            } else {
                store.load_profile("primary");
            }
            assert!(!store.is_loaded() && store.is_read_only());
            store.record_visit("https://example.org/", "visit");
            store.toggle_bookmark("https://example.org/", "bookmark");
            assert_eq!(store.save_if_loaded(), Ok(false));
            assert_eq!(store.flush(), Ok(0));
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
            write_atomic(&path, FIXTURE.as_bytes()).unwrap();
            store.load_profile("primary");
            assert!(store.is_loaded() && !store.is_read_only());
            assert!(store.is_bookmarked("https://example.com/"));
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn early_history_does_not_override_search_preferences() {
        let dir = temp_store_dir("early-engine");
        let mut store = AegisStore::new_in_dir(dir.clone());
        let path = store.store_file_path("primary");
        for override_engine in [false, true] {
            store.begin_load("primary");
            write_atomic(&path, FIXTURE.as_bytes()).unwrap();
            store.record_visit("https://example.org/", "visit");
            if override_engine {
                store.set_search_engine(SearchEngine::Google);
            }
            store.finish_read("primary", read_bytes(&path));
            store.load_profile("primary");
            assert_eq!(
                store.search_engine,
                if override_engine {
                    SearchEngine::Google
                } else {
                    SearchEngine::Bing
                }
            );
            assert_eq!(store.history.len(), 1);
            assert!(store.is_bookmarked("https://example.com/"));
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn history_batches_and_flushes_before_bookmarks_profile_switch_and_exit() {
        let dir = temp_store_dir("history");
        let mut store = AegisStore::new_in_dir(dir.clone());
        store.load_profile("primary");
        let start = std::time::Instant::now();
        for i in 0..1000 {
            store.record_visit(&format!("https://example.org/{i}"), "visit");
        }
        let elapsed = start.elapsed();
        let count = store.flush().unwrap();
        eprintln!("1000 record_visit calls: {elapsed:?}, {count} writes including flush");
        assert!((1..100).contains(&count));
        store.record_visit("https://example.org/1", "revisit");
        store.toggle_bookmark("https://example.org/1", "saved");
        let mut reader = AegisStore::new_in_dir(dir.clone());
        reader.load_profile("primary");
        assert!(reader.is_bookmarked("https://example.org/1"));
        assert_eq!(reader.history, store.history);
        assert_eq!(reader.history[0].visit_count, 2);
        store.record_visit("https://primary.example/", "switch");
        store.load_profile("other");
        assert!(store.history.is_empty());
        reader.load_profile("primary");
        assert_eq!(reader.history[0].title, "switch");
        store.record_visit("https://other.example/", "exit");
        drop(store);
        reader.load_profile("other");
        assert_eq!(reader.history.len(), 1);
        assert_eq!(reader.history[0].title, "exit");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn scheduled_history_does_not_overwrite_external_changes() {
        let dir = temp_store_dir("external-change");
        let mut store = AegisStore::new_in_dir(dir.clone());
        store.load_profile("primary");
        let path = store.store_file_path("primary");
        write_atomic(&path, FIXTURE.as_bytes()).unwrap();
        store.record_visit("https://other.example/", "would overwrite");
        assert!(store.flush().is_err());
        store.load_profile("primary");
        assert!(store.is_bookmarked("https://example.com/"));
        assert_eq!(fs::read_to_string(&path).unwrap(), FIXTURE);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn scheduled_history_commits_without_manual_flush() {
        let dir = temp_store_dir("scheduled");
        let mut store = AegisStore::new_in_dir(dir.clone());
        store.load_profile("primary");
        let path = store.store_file_path("primary");
        store.record_visit("https://example.org/", "background");
        let timeout = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !path.exists() && std::time::Instant::now() < timeout {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let saved: StoreSnapshot = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(saved.history, store.history);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }
}
