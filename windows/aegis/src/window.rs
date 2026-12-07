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
                    tab.title.clone()
                }
            })
            .unwrap_or_else(|| "Aegis".to_string());
        let expected_tz = guard.active_timezone.as_deref().unwrap_or("");
        let shield_count = guard.integrity.active_shield_count(expected_tz);
        let space_name = guard
            .runtime
            .as_ref()
            .map(|r| r.identity.profile_name.clone())
            .unwrap_or_else(|| text(store.ui_language, "主力空间", "Primary space").into());
        let space_color = guard
            .runtime
            .as_ref()
            .map(|r| r.identity.profile_color.clone())
            .unwrap_or_else(|| "amber".to_string());

        let tab_summaries = self
            .tabs
            .iter()
            .map(|t| {
                let u = t.url.clone().unwrap_or_default();
                ChromeTabSummary {
                    id: t.id,
                    title: t.title.clone(),
                    url: u.clone(),
                    is_loading: t.is_loading,
                    is_active: Some(t.id) == self.active_id,
                    is_secure: t.is_secure(),
                    is_bookmarked: !u.is_empty() && store.is_bookmarked(&u),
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
    use crate::chrome_ui::ChromeCommand;
    use crate::core_client::CoreClient;
    use crate::guard::HEARTBEAT_INTERVAL;
    use crate::rules::validate_launch_url;
    use crate::win_smoke::{self, SmokeRuntime};
    use crate::win_tabs::{self, ShellState};
    use crate::win_views::{push_chrome_state, relayout_all_controllers};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;
    use std::time::{Duration, Instant};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Controller, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    };
    use webview2_com::AcceleratorKeyPressedEventHandler;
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
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VK_CONTROL, VK_F, VK_L, VK_N, VK_OEM_COMMA, VK_R, VK_SHIFT, VK_T, VK_TAB, VK_W,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW,
        GetMessageW, KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SendMessageW,
        SetForegroundWindow, SetTimer, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
        CW_USEDEFAULT, IDC_ARROW, MSG, SW_RESTORE, SW_SHOW, WM_CLOSE, WM_COPYDATA, WM_DESTROY,
        WM_APP, WM_KEYDOWN, WM_SIZE, WM_TIMER, WNDCLASSW, WS_OVERLAPPEDWINDOW,
    };

    thread_local! {
        static SHELL: RefCell<Option<Rc<RefCell<ShellState>>>> = const { RefCell::new(None) };
    }

    const WM_TOGGLE_SETTINGS: u32 = WM_APP + 1;

    pub(crate) fn attach_settings_shortcut(ctrl: &ICoreWebView2Controller, hwnd: HWND) {
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut key = 0;
            let mut kind = Default::default();
            unsafe {
                args.VirtualKey(&mut key)?;
                args.KeyEventKind(&mut kind)?;
                if key == u32::from(VK_OEM_COMMA.0) && kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    && (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0
                {
                    args.SetHandled(true)?;
                    let mut status = Default::default();
                    args.PhysicalKeyStatus(&mut status)?;
                    if !status.WasKeyDown.as_bool() {
                        let _ = PostMessageW(Some(hwnd), WM_TOGGLE_SETTINGS, WPARAM(0), LPARAM(0));
                    }
                }
            }
            Ok(())
        }));
        let mut token = 0;
        unsafe { let _ = ctrl.add_AcceleratorKeyPressed(&handler, &mut token); }
    }

    /// Forward URLs to an already-running Aegis window via Win32 `WM_COPYDATA` (single-instance).
    pub fn try_forward_to_existing_instance(urls: &[String]) -> bool {
        let cls = HSTRING::from(WINDOW_CLASS_NAME);
        let existing = unsafe { FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) };
        let Ok(hwnd) = existing else {
            return false;
        };
        if hwnd.0.is_null() {
            return false;
        }
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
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
        if !is_private && !initial_urls.is_empty() && try_forward_to_existing_instance(&initial_urls)
        {
            return 0;
        }
        run_shell_loop(profile, initial_urls, None, is_private)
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

        let hwnd = match create_main_window(dark_mode, is_smoke, is_private) {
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
            for (idx, u) in initial_urls.iter().enumerate() {
                deck.open_tab(Some(u.clone()), idx == 0);
            }
        }

        let mut store = AegisStore::new_default();
        store.set_read_only(is_private);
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
            self_test_started: false,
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
        }
        if !is_smoke && !is_private {
            let _ = state.borrow().client.mark_running(false);
            let _ = state.borrow_mut().store.save_if_loaded();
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

    fn create_main_window(dark_mode: bool, hidden: bool, is_private: bool) -> Result<HWND, String> {
        let hinstance = unsafe {
            GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW failed: {}", e))?
        };
        let cls_name = HSTRING::from(if is_private {
            WINDOW_CLASS_NAME_PRIVATE
        } else {
            WINDOW_CLASS_NAME
        });
        let title = HSTRING::from(if is_private {
            "无痕 — Aegis — Claude Shield 独立浏览器"
        } else {
            "Aegis — Claude Shield 独立浏览器"
        });
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() };

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hCursor: cursor,
            hbrBackground: HBRUSH::default(),
            lpszClassName: PCWSTR(cls_name.as_ptr()),
            ..Default::default()
        };
        unsafe {
            RegisterClassW(&wc);
        }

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
        let ctrl_down = unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 };
        if !ctrl_down {
            return false;
        }
        let shift_down = unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
        SHELL.with(|slot| {
            let Some(state) = slot.borrow().clone() else {
                return false;
            };
            if vk == VK_OEM_COMMA.0 {
                if !repeated {
                    win_tabs::dispatch_chrome_command(state, ChromeCommand::ToggleSettings);
                }
                return true;
            }
            if vk == VK_T.0 {
                win_tabs::dispatch_chrome_command(state, ChromeCommand::NewTab);
                return true;
            }
            if vk == VK_N.0 && shift_down {
                win_tabs::dispatch_chrome_command(state, ChromeCommand::NewPrivateWindow);
                return true;
            }
            if vk == VK_W.0 {
                let aid = state.borrow().deck.active_id;
                if let Some(id) = aid {
                    win_tabs::dispatch_chrome_command(state, ChromeCommand::CloseTab { id });
                }
                return true;
            }
            if vk == VK_L.0 {
                if let Some(ref wv) = state.borrow().chrome_wv {
                    let s = HSTRING::from(
                        "window.__aegisFocusOmnibox && window.__aegisFocusOmnibox()",
                    );
                    unsafe {
                        let _ = wv.ExecuteScript(PCWSTR(s.as_ptr()), None);
                    }
                }
                return true;
            }
            if vk == VK_R.0 {
                win_tabs::dispatch_chrome_command(state, ChromeCommand::Reload);
                return true;
            }
            if vk == VK_F.0 {
                state.borrow_mut().deck.find_visible = true;
                push_chrome_state(&state.borrow());
                if let Some(ref wv) = state.borrow().chrome_wv {
                    let s = HSTRING::from("window.__aegisFocusFind && window.__aegisFocusFind()");
                    unsafe {
                        let _ = wv.ExecuteScript(PCWSTR(s.as_ptr()), None);
                    }
                }
                return true;
            }
            if vk == VK_TAB.0 {
                state
                    .borrow_mut()
                    .deck
                    .select_next_tab(if shift_down { -1 } else { 1 });
                win_tabs::materialize_active_tab(state);
                return true;
            }
            false
        })
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_TOGGLE_SETTINGS => {
                SHELL.with(|slot| {
                    if let Some(state) = slot.borrow().clone() {
                        win_tabs::dispatch_chrome_command(state, ChromeCommand::ToggleSettings);
                    }
                });
                LRESULT(0)
            }
            WM_SIZE => {
                SHELL.with(|slot| {
                    if let Some(state) = slot.borrow().clone() {
                        relayout_all_controllers(&state.borrow());
                    }
                });
                LRESULT(0)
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
