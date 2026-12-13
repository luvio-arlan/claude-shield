//! Win32 WebView2 layout and local page rendering.

use crate::chrome_ui::{render_interception_html, render_start_page_html, ChromeCommand};
use crate::settings_ui::{guard_copy, render_settings_html, text};
use crate::store::{resolve_omnibox_input, SearchEngine, UiLanguage};
use crate::win_tabs::{materialize_active_tab, navigate_active_tab, run_exit_verify, ShellState};
use crate::window::win_shell::scaled_chrome_height;
use std::cell::RefCell;
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, GetClientRect};

pub(crate) fn render_start_page(st: &ShellState, wv: &ICoreWebView2) {
    let runtime = st.guard.runtime.as_ref();
    let space = runtime.map_or_else(
        || text(st.store.ui_language, "主力空间", "Primary space"),
        |r| r.identity.profile_name.as_str(),
    );
    let tz = st.guard.active_timezone.as_deref().unwrap_or("");
    let exit_ip = st
        .guard
        .exit
        .as_ref()
        .map(|e| e.proxy_ip.as_str())
        .or_else(|| runtime.map(|r| r.expected_ip.as_str()))
        .unwrap_or("");
    let html = HSTRING::from(render_start_page_html(
        space,
        st.guard.integrity.active_shield_count(tz),
        &st.store,
        st.deck.dark_mode,
        st.is_private,
        exit_ip,
    ));
    unsafe {
        let _ = wv.NavigateToString(PCWSTR(html.as_ptr()));
    }
}

pub(crate) fn refresh_start_pages(st: &ShellState) {
    for tab in st.deck.tabs.iter().filter(|tab| tab.is_start_page) {
        if let Some(live) = st.live_tabs.get(&tab.id).filter(|live| live.tz_pinned) {
            render_start_page(st, &live.webview);
        }
    }
}

pub(crate) fn refresh_overlay_visibility(st: &ShellState) {
    if let Some(ref wv) = st.overlay_wv {
        let html = if !st.guard.can_load_remote() {
            let lang = st.store.ui_language;
            let (title, detail) = guard_copy(&st.guard, lang);
            render_interception_html(
                title,
                &detail,
                st.guard.is_profile_changed(),
                st.deck.dark_mode,
                lang,
            )
        } else if st.deck.shows_settings(&st.guard) {
            render_settings_html(&st.store, &st.guard, st.deck.dark_mode)
        } else {
            String::new()
        };
        let mut current = st.overlay_html.borrow_mut();
        if !html.is_empty() && *current != html {
            let page = HSTRING::from(&html);
            if unsafe { wv.NavigateToString(PCWSTR(page.as_ptr())) }.is_ok() {
                *current = html;
            }
        }
    }
    relayout_all_controllers(st);
}

pub(crate) fn relayout_all_controllers(st: &ShellState) {
    let mut rect = RECT::default();
    unsafe {
        let _ = GetClientRect(st.hwnd, &mut rect);
    }
    let chrome_h = scaled_chrome_height(st.hwnd).min(rect.bottom);
    let chrome_rect = RECT {
        left: 0,
        top: 0,
        right: rect.right,
        bottom: chrome_h,
    };
    let content_rect = RECT {
        left: 0,
        top: chrome_h,
        right: rect.right,
        bottom: rect.bottom,
    };

    if let Some(ref ctrl) = st.chrome_ctrl {
        unsafe {
            let _ = ctrl.SetBounds(chrome_rect);
            let _ = ctrl.SetIsVisible(true);
        }
    }
    let show_overlay = !st.guard.can_load_remote() || st.deck.settings_visible;
    if let Some(ref ctrl) = st.overlay_ctrl {
        unsafe {
            let _ = ctrl.SetBounds(content_rect);
            let _ = ctrl.SetIsVisible(show_overlay);
        }
    }
    for (&tid, live) in &st.live_tabs {
        let visible = !show_overlay && Some(tid) == st.deck.active_id;
        unsafe {
            let _ = live.controller.SetBounds(content_rect);
            let _ = live.controller.SetIsVisible(visible);
        }
    }
}

pub(crate) fn push_chrome_state(st: &ShellState) {
    let Some(ref wv) = st.chrome_wv else { return };
    let payload = st.deck.chrome_payload(&st.guard, &st.store);
    if let Ok(json) = serde_json::to_string(&payload) {
        let script = HSTRING::from(format!(
            "window.__aegisUpdate && window.__aegisUpdate({})",
            json
        ));
        unsafe {
            let _ = wv.ExecuteScript(PCWSTR(script.as_ptr()), None);
        }
    }
}

pub fn dispatch_chrome_command(state: Rc<RefCell<ShellState>>, cmd: ChromeCommand) {
    let refresh_start = matches!(
        cmd,
        ChromeCommand::SetUiLanguage { .. } | ChromeCommand::RestoreDefaultFavorites
    ) || matches!(cmd, ChromeCommand::SetSearchEngine { .. })
        && state.borrow().deck.settings_visible;
    let refresh_overlay = refresh_start
        || matches!(
            cmd,
            ChromeCommand::ToggleSettings
                | ChromeCommand::ShowBookmarks
                | ChromeCommand::ToggleBookmark
        );
    match cmd {
        ChromeCommand::NewTab => {
            state.borrow_mut().deck.open_tab(None, true);
            materialize_active_tab(state.clone());
        }
        ChromeCommand::NewPrivateWindow => {
            if let Ok(exe) = std::env::current_exe() {
                let mut cmd = std::process::Command::new(exe);
                cmd.arg("--private");
                if let Some(ref pid) = state.borrow().profile_override {
                    cmd.args(["--profile", pid]);
                }
                let _ = cmd.spawn();
            }
        }
        ChromeCommand::CloseTab { id } => {
            let empty = {
                let mut st = state.borrow_mut();
                if let Some(live) = st.live_tabs.remove(&id) {
                    unsafe { let _ = live.controller.Close(); }
                }
                st.deck.close_tab(id);
                st.deck.tabs.is_empty()
            };
            if empty {
                let hwnd = state.borrow().hwnd;
                unsafe { let _ = DestroyWindow(hwnd); }
                return;
            }
            materialize_active_tab(state.clone());
        }
        ChromeCommand::SelectTab { id } => {
            state.borrow_mut().deck.select_tab(id);
            materialize_active_tab(state.clone());
        }
        ChromeCommand::GoBack => {
            let st = state.borrow();
            if let Some(live) = st.deck.active_id.and_then(|id| st.live_tabs.get(&id)) {
                unsafe { let _ = live.webview.GoBack(); }
            }
        }
        ChromeCommand::GoForward => {
            let st = state.borrow();
            if let Some(live) = st.deck.active_id.and_then(|id| st.live_tabs.get(&id)) {
                unsafe { let _ = live.webview.GoForward(); }
            }
        }
        ChromeCommand::Reload => {
            let st = state.borrow();
            if let Some(live) = st.deck.active_id.and_then(|id| st.live_tabs.get(&id)) {
                unsafe { let _ = live.webview.Reload(); }
            }
        }
        ChromeCommand::Stop => {
            let mut st = state.borrow_mut();
            if let Some(aid) = st.deck.active_id {
                if let Some(live) = st.live_tabs.get(&aid) {
                    unsafe { let _ = live.webview.Stop(); }
                }
                if let Some(tab) = st.deck.tab_mut(aid) {
                    tab.is_loading = false;
                }
            }
        }
        ChromeCommand::Navigate { input } => {
            let target = resolve_omnibox_input(&input, state.borrow().store.search_engine);
            if let Some(url) = target {
                navigate_active_tab(state.clone(), url);
            }
        }
        ChromeCommand::ToggleBookmark => {
            let mut st = state.borrow_mut();
            if let Some((url, title)) = st
                .deck
                .active_tab()
                .and_then(|t| t.url.as_deref().map(|u| (u.to_owned(), t.title.to_owned())))
            {
                st.store.toggle_bookmark(&url, &title);
            }
        }
        ChromeCommand::ShowDownloads => {
            if let Some(home) = crate::core_client::user_home_dir() {
                let _ = std::process::Command::new("explorer.exe")
                    .arg(home.join("Downloads"))
                    .spawn();
            }
        }
        ChromeCommand::ShowBookmarks => {
            let mut st = state.borrow_mut();
            if st.guard.can_load_remote() {
                st.deck.settings_visible = !st.deck.settings_visible;
            }
        }
        ChromeCommand::RecheckExit => run_exit_verify(state.clone()),
        ChromeCommand::OpenConsole => {
            if let Ok(exe) = std::env::current_exe() {
                if let Some(shield) = exe.parent().map(|d| d.join("Claude Shield.exe")) {
                    if shield.is_file() {
                        let _ = std::process::Command::new(shield).spawn();
                    }
                }
            }
        }
        ChromeCommand::RelaunchForSpace => {
            let is_priv = state.borrow().is_private;
            if !is_priv {
                if let Err(err) = state.borrow().store.flush() {
                    eprintln!("Aegis store flush failed: {err}");
                }
            }
            if let Ok(exe) = std::env::current_exe() {
                let mut cmd = std::process::Command::new(exe);
                if is_priv {
                    cmd.arg("--private");
                }
                let _ = cmd.spawn();
            }
            let hwnd = state.borrow().hwnd;
            unsafe { let _ = DestroyWindow(hwnd); }
            return;
        }
        ChromeCommand::SetSearchEngine { engine } => {
            state.borrow_mut().store.set_search_engine(SearchEngine::from_id(&engine));
        }
        ChromeCommand::ToggleSettings => {
            let mut st = state.borrow_mut();
            if st.guard.can_load_remote() {
                st.deck.settings_visible = !st.deck.settings_visible;
                if st.deck.settings_visible && st.store.load_failed() {
                    let profile = st.store.profile_id().to_owned();
                    st.store.load_profile(&profile);
                }
            }
        }
        ChromeCommand::SetUiLanguage { language } => {
            state.borrow_mut().store.set_ui_language(UiLanguage::from_id(&language));
        }
        ChromeCommand::ClearHistory => state.borrow_mut().store.clear_history(),
        ChromeCommand::RestoreDefaultFavorites => state.borrow_mut().store.restore_default_favorites(),
        ChromeCommand::Find { query, backwards } => {
            let st = state.borrow();
            if let Some(live) = st.deck.active_id.and_then(|id| st.live_tabs.get(&id)) {
                let escaped = serde_json::to_string(&query).unwrap_or_else(|_| "\"\"".to_string());
                let js = HSTRING::from(format!("window.find({}, false, {}, true)", escaped, backwards));
                unsafe { let _ = live.webview.ExecuteScript(PCWSTR(js.as_ptr()), None); }
            }
        }
        ChromeCommand::CloseFind => {
            state.borrow_mut().deck.find_visible = false;
        }
    }
    let st = state.borrow();
    if refresh_start {
        refresh_start_pages(&st);
    }
    if refresh_overlay {
        refresh_overlay_visibility(&st);
    } else {
        relayout_all_controllers(&st);
    }
    push_chrome_state(&st);
}
