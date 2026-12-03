//! Win32 WebView2 layout and local page rendering.

use crate::chrome_ui::{render_interception_html, render_start_page_html};
use crate::settings_ui::{guard_copy, render_settings_html, text};
use crate::win_tabs::ShellState;
use crate::window::win_shell::scaled_chrome_height;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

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
            render_settings_html(&st.store, st.deck.dark_mode)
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
