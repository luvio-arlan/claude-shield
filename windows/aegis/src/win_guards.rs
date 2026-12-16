//! WebView2 Runtime Guards (subframe navigation, permissions, popup adoption,
//! completed-only Mark-of-the-Web downloads, browser shortcuts, and non-blocking async IPC bridge).

#![cfg(windows)]

use crate::chrome_ui::ChromeCommand;
use crate::core_client::{AegisExitCheckModel, AegisGateStateModel, AegisProfileStoreModel};
use crate::engine::write_mark_of_the_web;
use crate::rules::{
    evaluate_resource_request, is_private_or_loopback_host, is_trusted_claude_oauth_callback,
    normalize_host, parse_url, RequestDecision,
};
use crate::win_tabs::{materialize_active_tab, take_pwstr, ShellState};
use crate::win_views::{dispatch_chrome_command, push_chrome_state, relayout_all_controllers};
use crate::window::should_defer_pending_url;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Controller, ICoreWebView2DownloadOperation,
    ICoreWebView2DownloadStartingEventArgs, ICoreWebView2NavigationStartingEventArgs,
    ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2PermissionRequestedEventArgs,
    ICoreWebView2_4, COREWEBVIEW2_DOWNLOAD_STATE, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
    COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC,
    COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY,
    COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE,
    COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION, COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS,
    COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES,
    COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS,
    COREWEBVIEW2_PERMISSION_STATE_DENY, COREWEBVIEW2_WEB_ERROR_STATUS,
    COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT,
    COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED,
    COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, DownloadStartingEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler, StateChangedEventHandler,
};
use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_D, VK_ESCAPE, VK_F, VK_F5, VK_L, VK_LEFT, VK_MENU, VK_N,
    VK_OEM_COMMA, VK_R, VK_RIGHT, VK_SHIFT, VK_T, VK_TAB, VK_W,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_ASYNC_RESULT: u32 = WM_APP + 2;
pub const WM_APP_SHORTCUT: u32 = WM_APP + 3;

pub const MOD_CTRL: isize = 1 << 0;
pub const MOD_SHIFT: isize = 1 << 1;
pub const MOD_ALT: isize = 1 << 2;
pub const MOD_REPEATED: isize = 1 << 3;

pub enum AsyncCoreResult {
    ExitVerify {
        epoch: u64,
        exit: Option<AegisExitCheckModel>,
        gate: Option<AegisGateStateModel>,
        profiles: Option<AegisProfileStoreModel>,
    },
    Heartbeat {
        ready_snapshot: bool,
        gate: Option<AegisGateStateModel>,
        profiles: Option<AegisProfileStoreModel>,
    },
    Inbox {
        urls: Vec<String>,
    },
}

fn async_queue() -> &'static Mutex<VecDeque<AsyncCoreResult>> {
    static QUEUE: OnceLock<Mutex<VecDeque<AsyncCoreResult>>> = OnceLock::new();
    QUEUE.get_or_init(|| Mutex::new(VecDeque::new()))
}

pub fn post_async_result(hwnd_raw: isize, item: AsyncCoreResult) {
    if let Ok(mut q) = async_queue().lock() {
        q.push_back(item);
    }
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_APP_ASYNC_RESULT, WPARAM(0), LPARAM(0));
    }
}

pub fn drain_async_results() -> Vec<AsyncCoreResult> {
    async_queue()
        .lock()
        .map(|mut q| q.drain(..).collect())
        .unwrap_or_default()
}

pub fn is_https_fallback_error(status: COREWEBVIEW2_WEB_ERROR_STATUS) -> bool {
    // Never downgrade to plaintext HTTP on TLS certificate trust/expiry/revocation errors.
    matches!(
        status,
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
            | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED
            | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET
    )
}

/// Forward all browser shortcuts from WebView2 controllers back to the Win32 shell.
pub fn attach_browser_shortcuts(ctrl: &ICoreWebView2Controller, hwnd: HWND) {
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut key = 0u32;
        let mut kind = Default::default();
        unsafe {
            args.VirtualKey(&mut key)?;
            args.KeyEventKind(&mut kind)?;
            if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
            {
                return Ok(());
            }
            let ctrl_down = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let shift_down = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            let alt_down = (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
            let vk = key as u16;
            let is_browser_key = (ctrl_down
                && matches!(
                    vk,
                    x if x == VK_OEM_COMMA.0
                        || x == VK_T.0
                        || x == VK_W.0
                        || x == VK_L.0
                        || x == VK_R.0
                        || x == VK_F.0
                        || x == VK_TAB.0
                        || (x == VK_N.0 && shift_down)
                ))
                || (alt_down && (vk == VK_LEFT.0 || vk == VK_RIGHT.0))
                || (!ctrl_down && !alt_down && vk == VK_F5.0);
            if is_browser_key {
                args.SetHandled(true)?;
                let mut status = Default::default();
                args.PhysicalKeyStatus(&mut status)?;
                let mut mods = 0isize;
                if ctrl_down {
                    mods |= MOD_CTRL;
                }
                if shift_down {
                    mods |= MOD_SHIFT;
                }
                if alt_down {
                    mods |= MOD_ALT;
                }
                if status.WasKeyDown.as_bool() {
                    mods |= MOD_REPEATED;
                }
                let _ = PostMessageW(Some(hwnd), WM_APP_SHORTCUT, WPARAM(vk as usize), LPARAM(mods));
            }
        }
        Ok(())
    }));
    let mut token = 0;
    unsafe {
        let _ = ctrl.add_AcceleratorKeyPressed(&handler, &mut token);
    }
}

/// Guard child `<iframe>` navigations & fail-closed high-risk web permissions.
pub fn attach_frame_and_permission_guards(
    wv: &ICoreWebView2,
    top_url_cell: Rc<RefCell<String>>,
    state: Rc<RefCell<ShellState>>,
) {
    let st_frame = state.clone();
    let top_frame = top_url_cell;
    let frame_handler = NavigationStartingEventHandler::create(Box::new(
        move |_sender, args_opt: Option<ICoreWebView2NavigationStartingEventArgs>| {
            let Some(args) = args_opt else { return Ok(()) };
            let mut uri_raw = PWSTR::null();
            if unsafe { args.Uri(&mut uri_raw) }.is_err() {
                return Ok(());
            }
            let uri = take_pwstr(uri_raw);
            if uri.starts_with("about:") || uri.starts_with("data:") || uri.starts_with("blob:") {
                return Ok(());
            }
            let Some(parsed) = parse_url(&uri) else {
                unsafe { let _ = args.SetCancel(true); }
                return Ok(());
            };
            if (parsed.scheme != "http" && parsed.scheme != "https")
                || !st_frame.borrow().guard.can_load_remote()
            {
                unsafe { let _ = args.SetCancel(true); }
                return Ok(());
            }
            let top_url = top_frame.borrow().clone();
            if matches!(
                evaluate_resource_request(&uri, &top_url, false),
                RequestDecision::Block(_)
            ) {
                unsafe { let _ = args.SetCancel(true); }
            }
            Ok(())
        },
    ));
    let mut frame_tok = 0i64;
    unsafe {
        let _ = wv.add_FrameNavigationStarting(&frame_handler, &mut frame_tok);
    }

    let perm_handler = PermissionRequestedEventHandler::create(Box::new(
        move |_sender, args_opt: Option<ICoreWebView2PermissionRequestedEventArgs>| {
            let Some(args) = args_opt else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
            if unsafe { args.PermissionKind(&mut kind) }.is_ok() {
                let deny = matches!(
                    kind,
                    COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION
                        | COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS
                        | COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ
                        | COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS
                        | COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS
                        | COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY
                        | COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS
                        | COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE
                        | COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES
                );
                if deny {
                    unsafe {
                        let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                    }
                }
            }
            Ok(())
        },
    ));
    let mut perm_tok = 0i64;
    unsafe {
        let _ = wv.add_PermissionRequested(&perm_handler, &mut perm_tok);
    }
}

/// Adopt `window.open` / `target="_blank"` inside managed hardened Aegis tabs instead of
/// allowing an unhardened Chromium popup window to spawn without CDP timezone pin or rules.
pub fn attach_popup_guard(
    wv: &ICoreWebView2,
    tab_id: u64,
    top_url_cell: Rc<RefCell<String>>,
    state: Rc<RefCell<ShellState>>,
) {
    let handler = NewWindowRequestedEventHandler::create(Box::new(
        move |_sender, args_opt: Option<ICoreWebView2NewWindowRequestedEventArgs>| {
            let Some(args) = args_opt else { return Ok(()) };
            unsafe {
                let _ = args.SetHandled(true);
            }
            let mut uri_raw = PWSTR::null();
            if unsafe { args.Uri(&mut uri_raw) }.is_err() || uri_raw.is_null() {
                return Ok(());
            }
            let uri = take_pwstr(uri_raw);
            let Some(parsed) = parse_url(&uri) else {
                return Ok(());
            };
            if parsed.scheme != "http" && parsed.scheme != "https" {
                return Ok(());
            }
            let target_host = normalize_host(&parsed.host);
            let prev_host = parse_url(&top_url_cell.borrow())
                .map(|p| normalize_host(&p.host))
                .unwrap_or_default();
            let allow = {
                let st = state.borrow();
                if is_private_or_loopback_host(&target_host) {
                    let saw_claude = st
                        .deck
                        .tabs
                        .iter()
                        .find(|t| t.id == tab_id)
                        .is_some_and(|t| t.saw_trusted_claude);
                    is_trusted_claude_oauth_callback(
                        &uri,
                        &prev_host,
                        saw_claude,
                        st.guard.active_proxy_port,
                        st.guard.known_gate_port,
                    ) || is_private_or_loopback_host(&prev_host)
                } else {
                    true
                }
            };
            if !allow {
                return Ok(());
            }
            let should_materialize = {
                let mut st = state.borrow_mut();
                if st.guard.can_load_remote() {
                    st.deck.open_tab(Some(uri), true);
                    true
                } else if should_defer_pending_url(&uri, None) {
                    st.deck.open_tab(Some(uri), true);
                    false
                } else {
                    false
                }
            };
            if should_materialize {
                materialize_active_tab(state.clone());
            }
            Ok(())
        },
    ));
    let mut tok = 0i64;
    unsafe {
        let _ = wv.add_NewWindowRequested(&handler, &mut tok);
    }
}

/// Track private downloads eagerly and write NTFS Mark-of-the-Web ONLY when download completes
/// (after Edge/Chromium renames `.crdownload` to the final target path).
pub fn attach_download_guard(wv: &ICoreWebView2, state: Rc<RefCell<ShellState>>) {
    let Ok(wv4) = wv.cast::<ICoreWebView2_4>() else {
        return;
    };
    let dl_handler = DownloadStartingEventHandler::create(Box::new(
        move |_sender, args_opt: Option<ICoreWebView2DownloadStartingEventArgs>| {
            let Some(args) = args_opt else { return Ok(()) };
            let mut path_raw = PWSTR::null();
            if unsafe { args.ResultFilePath(&mut path_raw) }.is_err() || path_raw.is_null() {
                return Ok(());
            }
            let path = PathBuf::from(take_pwstr(path_raw));
            let op_opt = unsafe { args.DownloadOperation().ok() };
            let source_url = op_opt.as_ref().and_then(|op| {
                let mut u = PWSTR::null();
                if unsafe { op.Uri(&mut u) }.is_ok() && !u.is_null() {
                    Some(take_pwstr(u))
                } else {
                    None
                }
            });
            let is_private = {
                let mut st = state.borrow_mut();
                if st.is_private {
                    st.private_downloads.push(path.clone());
                }
                st.is_private
            };
            if let Some(op) = op_opt {
                let final_path = path.clone();
                let final_url = if is_private { None } else { source_url };
                let state_handler = StateChangedEventHandler::create(Box::new(
                    move |op_sender: Option<ICoreWebView2DownloadOperation>, _| {
                        let Some(op_now) = op_sender else { return Ok(()) };
                        let mut dl_state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                        if unsafe { op_now.State(&mut dl_state) }.is_ok()
                            && dl_state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED
                        {
                            let mut actual_raw = PWSTR::null();
                            let target = if unsafe { op_now.ResultFilePath(&mut actual_raw) }.is_ok()
                                && !actual_raw.is_null()
                            {
                                PathBuf::from(take_pwstr(actual_raw))
                            } else {
                                final_path.clone()
                            };
                            write_mark_of_the_web(&target, final_url.as_deref());
                        }
                        Ok(())
                    },
                ));
                let mut st_tok = 0i64;
                unsafe {
                    let _ = op.add_StateChanged(&state_handler, &mut st_tok);
                }
            }
            Ok(())
        },
    ));
    let mut dl_tok = 0i64;
    unsafe {
        let _ = wv4.add_DownloadStarting(&dl_handler, &mut dl_tok);
    }
}

/// Remove files downloaded during a Private Window session on window exit.
pub fn purge_private_downloads(paths: &mut Vec<PathBuf>) {
    for path in paths.drain(..) {
        let _ = std::fs::remove_file(&path);
        let mut crdownload = path.as_os_str().to_os_string();
        crdownload.push(".crdownload");
        let _ = std::fs::remove_file(PathBuf::from(crdownload));
    }
}

pub fn current_key_mods(repeated: bool) -> isize {
    let mut mods = 0isize;
    unsafe {
        if (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 {
            mods |= MOD_CTRL;
        }
        if (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 {
            mods |= MOD_SHIFT;
        }
        if (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 {
            mods |= MOD_ALT;
        }
    }
    if repeated {
        mods |= MOD_REPEATED;
    }
    mods
}

pub fn handle_shortcut_event(state: Rc<RefCell<ShellState>>, vk: u16, mods: isize) -> bool {
    let ctrl_down = mods & MOD_CTRL != 0;
    let shift_down = mods & MOD_SHIFT != 0;
    let alt_down = mods & MOD_ALT != 0;
    let repeated = mods & MOD_REPEATED != 0;
    if alt_down && !ctrl_down {
        if vk == VK_LEFT.0 {
            dispatch_chrome_command(state, ChromeCommand::GoBack);
            return true;
        }
        if vk == VK_RIGHT.0 {
            dispatch_chrome_command(state, ChromeCommand::GoForward);
            return true;
        }
        return false;
    }
    if !ctrl_down && !alt_down && vk == VK_ESCAPE.0 {
        if state.borrow().deck.find_visible {
            dispatch_chrome_command(state, ChromeCommand::CloseFind);
            return true;
        }
        return false;
    }
    if !ctrl_down && !alt_down && vk == VK_F5.0 {
        dispatch_chrome_command(state, ChromeCommand::Reload);
        return true;
    }
    if !ctrl_down {
        return false;
    }
    if vk == VK_D.0 {
        if !repeated {
            dispatch_chrome_command(state, ChromeCommand::ToggleBookmark);
        }
        return true;
    }
    if vk == VK_OEM_COMMA.0 {
        if !repeated {
            dispatch_chrome_command(state, ChromeCommand::ToggleSettings);
        }
        return true;
    }
    if vk == VK_T.0 {
        dispatch_chrome_command(state, ChromeCommand::NewTab);
        return true;
    }
    if vk == VK_N.0 && shift_down {
        dispatch_chrome_command(state, ChromeCommand::NewPrivateWindow);
        return true;
    }
    if vk == VK_W.0 {
        let aid = state.borrow().deck.active_id;
        if let Some(id) = aid {
            dispatch_chrome_command(state, ChromeCommand::CloseTab { id });
        }
        return true;
    }
    if vk == VK_L.0 {
        let (ctrl, wv) = {
            let st = state.borrow();
            (st.chrome_ctrl.clone(), st.chrome_wv.clone())
        };
        if let Some(c) = ctrl {
            unsafe { let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC); }
        }
        if let Some(wv) = wv {
            let s = HSTRING::from("window.__aegisFocusOmnibox && window.__aegisFocusOmnibox()");
            unsafe {
                let _ = wv.ExecuteScript(PCWSTR(s.as_ptr()), None);
            }
        }
        return true;
    }
    if vk == VK_R.0 {
        dispatch_chrome_command(state, ChromeCommand::Reload);
        return true;
    }
    if vk == VK_F.0 {
        let (ctrl, wv) = {
            let mut st = state.borrow_mut();
            st.deck.find_visible = true;
            (st.chrome_ctrl.clone(), st.chrome_wv.clone())
        };
        relayout_all_controllers(&state.borrow());
        push_chrome_state(&state.borrow());
        if let Some(c) = ctrl {
            unsafe { let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC); }
        }
        if let Some(wv) = wv {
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
        materialize_active_tab(state);
        return true;
    }
    false
}
