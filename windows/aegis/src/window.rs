//! Native Win32 Multi-Tab Window Shell, Single-Instance `WM_COPYDATA` URL Forwarding,
//! Per-Monitor V2 DPI Awareness, DWM Dark Mode Sync, and Message Loop.

use crate::chrome_ui::{ChromeStatePayload, ChromeTabSummary};
use crate::guard::AegisGuardState;
use crate::settings_ui::{guard_copy, text, NEW_TAB};
use crate::store::AegisStore;

pub const WINDOW_CLASS_NAME: &str = "ClaudeShieldAegisWindowClass";
pub const WINDOW_CLASS_NAME_PRIVATE: &str = "ClaudeShieldAegisPrivateWindowClass";
pub const COPYDATA_OPEN_URL_MAGIC: usize = 0x4145_4749; // "AEGI"
pub const CHROME_BAR_HEIGHT_PX: i32 = 84;
pub const TIMER_HEARTBEAT_ID: usize = 1001;
pub const TIMER_INBOX_POLL_ID: usize = 1002;
pub const TIMER_SMOKE_POLL_ID: usize = 1003;

/// Pure tab state tracked per browser tab (independent of COM handles so tests run everywhere).
#[derive(Debug, Clone)]
pub struct TabMeta {
    pub id: u64,
    pub title: String,
    pub url: Option<String>,
    pub pending_url: Option<String>,
    pub pending_is_user_initiated: bool,
    pub is_start_page: bool,
    pub is_loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub bypassed_http_host: Option<String>,
    pub upgraded_https_host: Option<String>,
    pub explicit_user_load_host: Option<String>,
    pub saw_trusted_claude: bool,
}

pub fn should_defer_pending_url(url: &str, explicit_user_load_host: Option<&str>) -> bool {
    crate::rules::parse_url(url).is_some_and(|parsed| {
        let host = crate::rules::normalize_host(&parsed.host);
        !crate::rules::is_private_or_loopback_host(&host) || explicit_user_load_host == Some(host.as_str())
    })
}

impl TabMeta {
    pub fn new(id: u64, url: Option<String>) -> Self {
        let is_start = url.is_none();
        let title = url
            .as_deref()
            .and_then(|u| crate::rules::parse_url(u).map(|p| p.host))
            .unwrap_or_default();
        Self {
            id,
            title,
            url: url.clone(),
            pending_url: url.filter(|u| should_defer_pending_url(u, None)),
            pending_is_user_initiated: false,
            is_start_page: is_start,
            is_loading: false,
            can_go_back: false,
            can_go_forward: false,
            bypassed_http_host: None,
            upgraded_https_host: None,
            explicit_user_load_host: None,
            saw_trusted_claude: false,
        }
    }

    pub fn is_secure(&self) -> bool {
        self.url
            .as_deref()
            .map(|u| u.to_ascii_lowercase().starts_with("https://"))
            .unwrap_or(false)
    }
}

/// Platform-independent multi-tab shell model.
#[derive(Debug)]
pub struct TabDeck {
    next_id: u64,
    pub tabs: Vec<TabMeta>,
    pub active_id: Option<u64>,
    pub find_visible: bool,
    pub settings_visible: bool,
    pub dark_mode: bool,
    pub is_private: bool,
}

impl Default for TabDeck {
    fn default() -> Self {
        Self::new()
    }
}

impl TabDeck {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            tabs: Vec::new(),
            active_id: None,
            find_visible: false,
            settings_visible: false,
            dark_mode: false,
            is_private: false,
        }
    }

    pub fn open_tab(&mut self, url: Option<String>, select: bool) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.tabs.push(TabMeta::new(id, url));
        if select || self.active_id.is_none() {
            self.active_id = Some(id);
        }
        id
    }

    pub fn close_tab(&mut self, id: u64) -> bool {
        let Some(pos) = self.tabs.iter().position(|t| t.id == id) else {
            return false;
        };
        self.tabs.remove(pos);
        if self.active_id == Some(id) {
            self.active_id = if self.tabs.is_empty() {
                None
            } else {
                Some(self.tabs[pos.min(self.tabs.len() - 1)].id)
            };
        }
        true
    }

    pub fn select_tab(&mut self, id: u64) -> bool {
        if self.tabs.iter().any(|t| t.id == id) {
            self.active_id = Some(id);
            true
        } else {
            false
        }
    }

    pub fn select_next_tab(&mut self, delta: isize) {
        if self.tabs.is_empty() {
            return;
        }
        let cur = self
            .active_id
            .and_then(|aid| self.tabs.iter().position(|t| t.id == aid))
            .unwrap_or(0) as isize;
        let len = self.tabs.len() as isize;
        let next = ((cur + delta) % len + len) % len;
        self.active_id = Some(self.tabs[next as usize].id);
    }

    pub fn active_tab(&self) -> Option<&TabMeta> {
        let aid = self.active_id?;
        self.tabs.iter().find(|t| t.id == aid)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut TabMeta> {
        let aid = self.active_id?;
        self.tabs.iter_mut().find(|t| t.id == aid)
    }

    pub fn tab_mut(&mut self, id: u64) -> Option<&mut TabMeta> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub(crate) fn shows_settings(&self, guard: &AegisGuardState) -> bool {
        self.settings_visible && guard.can_load_remote()
    }

    pub fn chrome_payload(&self, guard: &AegisGuardState, store: &AegisStore) -> ChromeStatePayload {
        let active = self.active_tab();
        let active_url = active
            .and_then(|t| if t.is_start_page { None } else { t.url.clone() })
            .unwrap_or_default();
        let active_title = active
            .map(|tab| {
                if tab.title.is_empty() {
                    text(store.ui_language, NEW_TAB[0], NEW_TAB[1]).into()
                } else {
                    tab.title.to_owned()
                }
            })
            .unwrap_or_else(|| "Aegis".to_string());
        let expected_tz = guard.active_timezone.as_deref().unwrap_or("");
        let shield_count = guard.integrity.active_shield_count(expected_tz);
        let space_name = guard
            .runtime
            .as_ref()
            .map(|r| r.identity.profile_name.to_owned())
            .unwrap_or_else(|| text(store.ui_language, "主力空间", "Primary space").into());
        let space_color = guard
            .runtime
            .as_ref()
            .map(|r| r.identity.profile_color.to_owned())
            .unwrap_or_else(|| "amber".to_string());

        let tab_summaries = self
            .tabs
            .iter()
            .map(|t| {
                let url = t.url.as_deref().unwrap_or_default();
                let is_bookmarked = !url.is_empty() && store.is_bookmarked(url);
                ChromeTabSummary {
                    id: t.id,
                    title: t.title.to_owned(),
                    url: url.to_owned(),
                    is_loading: t.is_loading,
                    is_active: Some(t.id) == self.active_id,
                    is_secure: t.is_secure(),
                    is_bookmarked,
                    can_go_back: t.can_go_back,
                    can_go_forward: t.can_go_forward,
                }
            })
            .collect();

        let (guard_status_title, guard_status_detail) = guard_copy(guard, store.ui_language);
        let guard_ready = guard.can_load_remote();
        ChromeStatePayload {
            tabs: tab_summaries,
            active_url: active_url.clone(),
            active_title,
            is_secure: active.map(TabMeta::is_secure).unwrap_or(false),
            is_bookmarked: !active_url.is_empty() && store.is_bookmarked(&active_url),
            can_go_back: active.map(|t| t.can_go_back).unwrap_or(false),
            can_go_forward: active.map(|t| t.can_go_forward).unwrap_or(false),
            is_loading: active.map(|t| t.is_loading).unwrap_or(false),
            shield_count,
            shield_total: 6,
            guard_status_title: guard_status_title.into(),
            guard_status_detail,
            guard_ready,
            space_name,
            space_color,
            search_engine: store.search_engine.id().to_string(),
            ui_language: store.ui_language.id().into(),
            settings_visible: self.shows_settings(guard),
            find_visible: self.find_visible,
            dark_mode: self.dark_mode,
            is_private: self.is_private,
        }
    }
}

/// Windows Win32 frame + message pump + single-instance IPC + keyboard shortcuts.
#[cfg(windows)]
pub mod win_shell {
    use super::*;
    use crate::core_client::CoreClient;
    use crate::guard::HEARTBEAT_INTERVAL;
    use crate::rules::validate_launch_url;
    use crate::win_guards::{
        current_key_mods, handle_shortcut_event, purge_private_downloads, WM_APP_ASYNC_RESULT,
        WM_APP_SHORTCUT,
    };
    use crate::win_smoke::{self, SmokeRuntime};
    use crate::win_tabs::{self, ShellState};
    use crate::win_views::relayout_all_controllers;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;
    use std::time::{Duration, Instant};
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
    use windows::Win32::Graphics::Gdi::{UpdateWindow, HBRUSH};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
    };
    use windows::Win32::UI::HiDpi::{
        GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW,
        GetMessageW, IsIconic, KillTimer, LoadCursorW, PostQuitMessage, RegisterClassW,
        SendMessageW, SetForegroundWindow, SetTimer, ShowWindow, TranslateMessage, CS_HREDRAW,
        CS_VREDRAW, CW_USEDEFAULT, IDC_ARROW, MSG, SW_RESTORE, SW_SHOW, WM_CLOSE, WM_COPYDATA,
        WM_DESTROY, WM_KEYDOWN, WM_SIZE, WM_TIMER, WNDCLASSW, WS_OVERLAPPEDWINDOW,
    };

    thread_local! {
        static SHELL: RefCell<Option<Rc<RefCell<ShellState>>>> = const { RefCell::new(None) };
    }

    fn window_class_for(is_private: bool, profile: Option<&str>) -> String {
        if is_private {
            return WINDOW_CLASS_NAME_PRIVATE.to_string();
        }
        match profile.map(str::trim).filter(|s| !s.is_empty()) {
            Some(pid) => format!("{}:{}", WINDOW_CLASS_NAME, pid),
            None => WINDOW_CLASS_NAME.to_string(),
        }
    }

    /// Forward URLs to an already-running Aegis window for the same space via `WM_COPYDATA`.
    pub fn try_forward_to_existing_instance(profile: Option<&str>, urls: &[String]) -> bool {
        let cls = HSTRING::from(window_class_for(false, profile));
        let existing = unsafe { FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) };
        let Ok(hwnd) = existing else {
            return false;
        };
        if hwnd.0.is_null() {
            return false;
        }
        unsafe {
            let cmd = if IsIconic(hwnd).as_bool() { SW_RESTORE } else { SW_SHOW };
            let _ = ShowWindow(hwnd, cmd);
            let _ = SetForegroundWindow(hwnd);
        }
        for url in urls {
            let bytes = url.as_bytes();
            let cds = COPYDATASTRUCT {
                dwData: COPYDATA_OPEN_URL_MAGIC,
                cbData: bytes.len() as u32,
                lpData: bytes.as_ptr() as *mut std::ffi::c_void,
            };
            unsafe {
                SendMessageW(
                    hwnd,
                    WM_COPYDATA,
                    Some(WPARAM(0)),
                    Some(LPARAM(&cds as *const COPYDATASTRUCT as isize)),
                );
            }
        }
        true
    }

    fn detect_windows_dark_mode() -> bool {
        let subkey = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let value_name = HSTRING::from("AppsUseLightTheme");
        let mut data: u32 = 1;
        let mut size = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                PCWSTR(value_name.as_ptr()),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut data as *mut u32 as *mut std::ffi::c_void),
                Some(&mut size),
            )
        };
        status.is_ok() && data == 0
    }

    fn apply_dwm_dark_titlebar(hwnd: HWND, dark: bool) {
        let enabled: i32 = if dark { 1 } else { 0 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &enabled as *const i32 as *const std::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }
    }

    pub fn scaled_chrome_height(hwnd: HWND) -> i32 {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let scale = if dpi == 0 { 96 } else { dpi };
        (CHROME_BAR_HEIGHT_PX * scale as i32) / 96
    }

    /// Run normal interactive Aegis browser window (or isolated `--private` window).
    pub fn run_browser(profile: Option<String>, initial_urls: Vec<String>, is_private: bool) -> i32 {
        let resolved_profile = profile.or_else(|| {
            CoreClient::discover()
                .profiles()
                .map(|p| p.active_profile_id)
                .filter(|id| !id.trim().is_empty())
        });
        if !is_private
            && !initial_urls.is_empty()
            && try_forward_to_existing_instance(resolved_profile.as_deref(), &initial_urls)
        {
            return 0;
        }
        run_shell_loop(resolved_profile, initial_urls, None, is_private)
    }

    /// Run automated `--smoke-test <url> [--smoke-settle <secs>]` verification loop.
    pub fn run_smoke_test(
        profile: Option<String>,
        url: String,
        settle_secs: f64,
        is_private: bool,
    ) -> i32 {
        let now = Instant::now();
        let smoke = SmokeRuntime {
            target_url: url.clone(),
            settle_deadline: now + Duration::from_secs_f64(settle_secs + 8.0),
            hard_deadline: now + Duration::from_secs_f64(45.0 + settle_secs),
            navigated: false,
            probing: false,
            finished: false,
            exit_code: 1,
        };
        run_shell_loop(profile, vec![url], Some(smoke), is_private)
    }

    fn run_shell_loop(
        profile: Option<String>,
        initial_urls: Vec<String>,
        smoke: Option<SmokeRuntime>,
        is_private: bool,
    ) -> i32 {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }

        let is_smoke = smoke.is_some();
        let ephemeral_tag = is_private.then(crate::purge::make_ephemeral_session_tag);
        // Sweep orphaned ephemeral folders from any previously crashed private windows.
        let _ = crate::purge::sweep_stale_ephemeral_sessions(ephemeral_tag.as_deref());

        let dark_mode = detect_windows_dark_mode();
        let client = CoreClient::discover();
        if !is_smoke && !is_private {
            let _ = client.mark_running(true);
        }

        let hwnd = match create_main_window(dark_mode, is_smoke, is_private, profile.as_deref()) {
            Ok(h) => h,
            Err(err) => {
                use std::io::Write as _;
                let _ = writeln!(std::io::stderr(), "Aegis window creation failed: {}", err);
                unsafe { CoUninitialize() };
                return 1;
            }
        };

        let mut deck = TabDeck::new();
        deck.dark_mode = dark_mode;
        deck.is_private = is_private;
        if initial_urls.is_empty() {
            deck.open_tab(None, true);
        } else {
            for (idx, u) in initial_urls.into_iter().enumerate() {
                deck.open_tab(Some(u), idx == 0);
            }
        }

        let mut store = AegisStore::new_default();
        store.set_read_only(is_private || is_smoke);
        let state = Rc::new(RefCell::new(ShellState {
            hwnd,
            client,
            profile_override: profile,
            is_private,
            ephemeral_tag: ephemeral_tag.clone(),
            private_downloads: Vec::new(),
            guard: AegisGuardState::new(),
            store,
            deck,
            env: None,
            chrome_ctrl: None,
            chrome_wv: None,
            overlay_ctrl: None,
            overlay_wv: None,
            overlay_html: RefCell::default(),
            live_tabs: HashMap::new(),
            creating_tabs: std::collections::HashSet::new(),
            self_test_started: false,
            verify_in_flight: false,
            heartbeat_in_flight: false,
            inbox_in_flight: false,
            smoke,
        }));

        SHELL.with(|slot| *slot.borrow_mut() = Some(state.clone()));

        win_tabs::bootstrap_guard_and_webview(state.clone());

        unsafe {
            let _ = SetTimer(
                Some(hwnd),
                TIMER_HEARTBEAT_ID,
                HEARTBEAT_INTERVAL.as_millis() as u32,
                None,
            );
            if !is_smoke && !is_private {
                let _ = SetTimer(Some(hwnd), TIMER_INBOX_POLL_ID, 2_000, None);
            } else if is_smoke {
                let _ = SetTimer(Some(hwnd), TIMER_SMOKE_POLL_ID, 300, None);
            }
        }

        let mut msg = MSG::default();
        unsafe {
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_KEYDOWN {
                    let repeated = msg.lParam.0 & (1 << 30) != 0;
                    if handle_keyboard_shortcut(msg.wParam.0 as u16, repeated) {
                        continue;
                    }
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        let exit_code = state
            .borrow()
            .smoke
            .as_ref()
            .map(|s| s.exit_code)
            .unwrap_or(0);

        // Close WebView2 controllers & environment before removing ephemeral private UDF.
        {
            let mut st = state.borrow_mut();
            for (_, live) in st.live_tabs.drain() {
                unsafe { let _ = live.controller.Close(); }
            }
            if let Some(ctrl) = st.chrome_ctrl.take() {
                unsafe { let _ = ctrl.Close(); }
            }
            if let Some(ctrl) = st.overlay_ctrl.take() {
                unsafe { let _ = ctrl.Close(); }
            }
            st.chrome_wv = None;
            st.overlay_wv = None;
            st.env = None;
            if is_private {
                purge_private_downloads(&mut st.private_downloads);
            }
        }
        if !is_smoke && !is_private {
            if let Err(err) = state.borrow().store.flush() {
                eprintln!("Aegis store flush failed: {err}");
            }
            let _ = state.borrow().client.mark_running(false);
        }
        if let Some(tag) = ephemeral_tag {
            for _ in 0..4 {
                if crate::purge::cleanup_ephemeral_session(&tag) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(80));
            }
        }
        SHELL.with(|slot| *slot.borrow_mut() = None);
        unsafe { CoUninitialize() };
        exit_code
    }

    fn create_main_window(
        dark_mode: bool,
        hidden: bool,
        is_private: bool,
        profile: Option<&str>,
    ) -> Result<HWND, String> {
        let hinstance = unsafe {
            GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW failed: {}", e))?
        };
        let cls_name = HSTRING::from(window_class_for(is_private, profile));
        let title = HSTRING::from(if is_private {
            "无痕 — Aegis — Claude Shield 独立浏览器"
        } else {
            "Aegis — Claude Shield 独立浏览器"
        });
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() };
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW, lpfnWndProc: Some(wnd_proc), hInstance: hinstance.into(),
            hCursor: cursor, hbrBackground: HBRUSH::default(), lpszClassName: PCWSTR(cls_name.as_ptr()),
            ..Default::default()
        };
        unsafe { RegisterClassW(&wc); }

        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                PCWSTR(cls_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                1280,
                840,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .map_err(|e| format!("CreateWindowExW failed: {}", e))?
        };

        apply_dwm_dark_titlebar(hwnd, dark_mode);
        if !hidden {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = UpdateWindow(hwnd);
            }
        }
        Ok(hwnd)
    }

    fn handle_keyboard_shortcut(vk: u16, repeated: bool) -> bool {
        let mods = current_key_mods(repeated);
        SHELL.with(|slot| {
            slot.borrow()
                .clone()
                .is_some_and(|st| handle_shortcut_event(st, vk, mods))
        })
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_APP_ASYNC_RESULT => {
                SHELL.with(|slot| {
                    if let Some(state) = slot.borrow().clone() {
                        win_tabs::handle_async_results(state);
                    }
                });
                LRESULT(0)
            }
            WM_APP_SHORTCUT => {
                SHELL.with(|slot| {
                    if let Some(state) = slot.borrow().clone() {
                        handle_shortcut_event(state, wparam.0 as u16, lparam.0);
                    }
                });
                LRESULT(0)
            }
            WM_SIZE | 0x02E0 /* WM_DPICHANGED */ => {
                SHELL.with(|slot| {
                    if let Some(state) = slot.borrow().clone() {
                        relayout_all_controllers(&state.borrow());
                    }
                });
                LRESULT(0)
            }
            0x001A /* WM_SETTINGCHANGE */ => {
                let dark = detect_windows_dark_mode();
                let dark_val: i32 = i32::from(dark);
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    &dark_val as *const i32 as *const std::ffi::c_void,
                    size_of::<i32>() as u32,
                );
                SHELL.with(|slot| {
                    if let Some(state) = slot.borrow().clone() {
                        let changed = {
                            let mut st = state.borrow_mut();
                            let prev = st.deck.dark_mode;
                            st.deck.dark_mode = dark;
                            prev != dark
                        };
                        if changed {
                            crate::win_views::refresh_start_pages(&state.borrow());
                            crate::win_views::refresh_overlay_visibility(&state.borrow());
                            crate::win_views::push_chrome_state(&state.borrow());
                        }
                    }
                });
                LRESULT(0)
            }
            0x0218 /* WM_POWERBROADCAST */ => {
                const PBT_APMSUSPEND: usize = 0x0004;
                const PBT_APMRESUMESUSPEND: usize = 0x0007;
                const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
                SHELL.with(|slot| {
                    if let Some(state) = slot.borrow().clone() {
                        if wparam.0 == PBT_APMSUSPEND {
                            let (client, webviews) = {
                                let mut st = state.borrow_mut();
                                st.guard.pause("系统休眠期间已自动断网");
                                (st.client.clone(), st.live_webviews())
                            };
                            let _ = client.control_gate("freeze", "system_sleep");
                            for wv in webviews {
                                let _ = wv.Stop();
                            }
                            crate::win_views::refresh_overlay_visibility(&state.borrow());
                            crate::win_views::push_chrome_state(&state.borrow());
                        } else if wparam.0 == PBT_APMRESUMEAUTOMATIC || wparam.0 == PBT_APMRESUMESUSPEND {
                            win_tabs::run_exit_verify(state);
                        }
                    }
                });
                LRESULT(1)
            }
            WM_TIMER => {
                SHELL.with(|slot| {
                    if let Some(state) = slot.borrow().clone() {
                        match wparam.0 {
                            TIMER_HEARTBEAT_ID => win_tabs::poll_heartbeat_timer(state),
                            TIMER_INBOX_POLL_ID => win_tabs::poll_inbox_timer(state),
                            TIMER_SMOKE_POLL_ID => win_smoke::poll_smoke_timer(state),
                            _ => {}
                        }
                    }
                });
                LRESULT(0)
            }
            WM_COPYDATA => {
                let cds_ptr = lparam.0 as *const COPYDATASTRUCT;
                if !cds_ptr.is_null() {
                    let cds = &*cds_ptr;
                    if cds.dwData == COPYDATA_OPEN_URL_MAGIC
                        && !cds.lpData.is_null()
                        && cds.cbData > 0
                        && cds.cbData <= 8192
                    {
                        let slice = std::slice::from_raw_parts(
                            cds.lpData as *const u8,
                            cds.cbData as usize,
                        );
                        if let Ok(raw_url) = std::str::from_utf8(slice) {
                            if let Ok(clean) = validate_launch_url(raw_url) {
                                SHELL.with(|slot| {
                                    if let Some(state) = slot.borrow().clone() {
                                        state.borrow_mut().deck.open_tab(Some(clean), true);
                                        win_tabs::materialize_active_tab(state);
                                    }
                                });
                            }
                        }
                    }
                }
                LRESULT(1)
            }
            WM_CLOSE => {
                let _ = KillTimer(Some(hwnd), TIMER_HEARTBEAT_ID);
                let _ = KillTimer(Some(hwnd), TIMER_INBOX_POLL_ID);
                let _ = KillTimer(Some(hwnd), TIMER_SMOKE_POLL_ID);
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_deferral_requires_exact_intent() {
        assert!(!should_defer_pending_url("http://127.0.0.1/a", Some("example.com")));
        assert!(!should_defer_pending_url("http://192.168.1.1", None));
        assert!(should_defer_pending_url("http://localhost/a", Some("localhost")));
    }
    #[test]
    fn unready_guard_takes_priority_over_open_settings() {
        let mut deck = TabDeck::new();
        deck.settings_visible = true;
        let guard = AegisGuardState::new();
        let payload = deck.chrome_payload(&guard, &AegisStore::new_default());
        assert!(!payload.guard_ready);
        assert!(!payload.settings_visible);
    }

    #[test]
    fn tab_deck_handles_open_switch_cycle_and_close() {
        let mut deck = TabDeck::new();
        let t1 = deck.open_tab(Some("https://claude.ai/".to_string()), true);
        let t2 = deck.open_tab(Some("https://docs.claude.com/".to_string()), true);
        let t3 = deck.open_tab(None, false);
        assert_eq!(deck.tabs.len(), 3);
        assert_eq!(deck.active_id, Some(t2));

        deck.select_next_tab(1);
        assert_eq!(deck.active_id, Some(t3));
        deck.select_next_tab(1);
        assert_eq!(deck.active_id, Some(t1));
        deck.select_next_tab(-1);
        assert_eq!(deck.active_id, Some(t3));

        assert!(deck.close_tab(t3));
        assert_eq!(deck.active_id, Some(t2));
        assert_eq!(deck.tabs.len(), 2);
    }
}
