//! Windows WebView2 Controller Lifecycle, Chrome/Overlay Bridge, and Per-Tab Navigation &
//! Download Guard (with Mark-of-the-Web `Zone.Identifier`).
//!
//! Compiled exclusively on `#[cfg(windows)]` (cross-typechecked on macOS via
//! `cargo check --target x86_64-pc-windows-msvc`).

#![cfg(windows)]

use crate::chrome_ui::{render_chrome_html, ChromeCommand};
use crate::core_client::{
    aegis_config_dir, drain_local_inbox_dir, CoreClient, DEFAULT_PRIMARY_STORE_UUID,
};
use crate::engine::{win_webview, WebView2LaunchConfig};
use crate::guard::{AegisGuardState, GuardAction};
use crate::rules::{
    is_known_oauth_idp_host, is_private_or_loopback_host, is_trusted_claude_host,
    is_trusted_claude_oauth_callback, normalize_host, parse_url, upgrade_https_first,
    validate_launch_url,
};
use crate::store::AegisStore;
use crate::win_guards::{
    attach_browser_shortcuts, attach_download_guard, attach_frame_and_permission_guards,
    attach_popup_guard, drain_async_results, is_https_fallback_error, post_async_result,
    AsyncCoreResult,
};
use crate::win_smoke::{handle_smoke_probe_json, run_in_engine_self_test, SmokeRuntime};
use crate::win_views::{
    dispatch_chrome_command, push_chrome_state, refresh_overlay_visibility,
    relayout_all_controllers, render_start_page, sync_window_title,
};
use crate::window::{should_defer_pending_url, TabDeck};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Controller, ICoreWebView2DevToolsProtocolEventReceiver,
    ICoreWebView2Environment, ICoreWebView2NavigationCompletedEventArgs,
    ICoreWebView2NavigationStartingEventArgs, ICoreWebView2WebMessageReceivedEventArgs,
    COREWEBVIEW2_WEB_ERROR_STATUS,
};
use webview2_com::{
    DocumentTitleChangedEventHandler, HistoryChangedEventHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, SourceChangedEventHandler, WebMessageReceivedEventHandler,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::CoTaskMemFree;

pub struct LiveTab {
    pub controller: ICoreWebView2Controller,
    pub webview: ICoreWebView2,
    pub top_url: Rc<RefCell<String>>,
    pub tz_pinned: bool,
    pub _cdp_target_receiver: Option<ICoreWebView2DevToolsProtocolEventReceiver>,
}

pub struct ShellState {
    pub hwnd: HWND,
    pub client: CoreClient,
    pub profile_override: Option<String>,
    pub is_private: bool,
    pub private_downloads: Vec<PathBuf>,
    pub ephemeral_tag: Option<String>,
    pub guard: AegisGuardState,
    pub store: AegisStore,
    pub deck: TabDeck,
    pub env: Option<ICoreWebView2Environment>,
    pub chrome_ctrl: Option<ICoreWebView2Controller>,
    pub chrome_wv: Option<ICoreWebView2>,
    pub overlay_ctrl: Option<ICoreWebView2Controller>,
    pub overlay_wv: Option<ICoreWebView2>,
    pub overlay_html: RefCell<String>,
    pub live_tabs: HashMap<u64, LiveTab>,
    pub creating_tabs: std::collections::HashSet<u64>,
    pub self_test_started: bool,
    pub verify_in_flight: bool,
    pub heartbeat_in_flight: bool,
    pub inbox_in_flight: bool,
    pub smoke: Option<SmokeRuntime>,
}

pub fn take_pwstr(raw: PWSTR) -> String {
    if raw.is_null() {
        return String::new();
    }
    let text = unsafe { raw.to_string().unwrap_or_default() };
    unsafe { CoTaskMemFree(Some(raw.0 as *const _)) };
    text
}

pub fn bootstrap_guard_and_webview(state: Rc<RefCell<ShellState>>) {
    let (rt, profile_id, store_uuid, tz, proxy_port, is_private, ephemeral_tag) = {
        let st = state.borrow();
        let rt = st.client.aegis_runtime(st.profile_override.as_deref());
        let pid = rt.as_ref().map_or_else(|| "primary".to_string(), |r| r.identity.profile_id.clone());
        let uuid = rt.as_ref().map_or_else(|| DEFAULT_PRIMARY_STORE_UUID.to_string(), |r| r.identity.store_uuid.clone());
        let tz = rt.as_ref().map_or_default(|r| r.identity.timezone.clone());
        let port = rt.as_ref().map_or(0, |r| r.proxy_port);
        (rt, pid, uuid, tz, port, st.is_private, st.ephemeral_tag.clone())
    };
    state.borrow_mut().store.load_profile(&profile_id);
    let cfg = if is_private {
        WebView2LaunchConfig::build_private(&tz, proxy_port, ephemeral_tag.as_deref().unwrap_or(""))
    } else {
        WebView2LaunchConfig::build(&store_uuid, &tz, proxy_port)
    };
    let Ok(cfg) = cfg else {
        state.borrow_mut().guard.apply_runtime(rt, false, false, false);
        return;
    };
    let action = state.borrow_mut().guard.apply_runtime(rt, true, true, true);
    if matches!(action, GuardAction::NeedsExitVerify) {
        run_exit_verify(state.clone());
    } else if matches!(action, GuardAction::AllowNavigation) {
        let gate = state.borrow().client.gate_state();
        state.borrow_mut().guard.apply_heartbeat(gate, None);
    }
    let state_env = state.clone();
    if let Err(err) = win_webview::create_hardened_environment(&cfg, move |res| match res {
        Ok(env) => {
            state_env.borrow_mut().env = Some(env);
            mount_chrome_and_overlay(state_env.clone());
            materialize_active_tab(state_env.clone());
            run_in_engine_self_test(state_env);
        }
        Err(e) => {
            state_env.borrow_mut().guard.pause(&format!("WebView2 安全环境初始化失败：{}", e));
        }
    }) {
        state.borrow_mut().guard.pause(&format!("WebView2 启动失败：{}", err));
    }
}

pub fn run_exit_verify(state: Rc<RefCell<ShellState>>) {
    let (hwnd_raw, client, epoch, guard_snapshot) = {
        let mut st = state.borrow_mut();
        if st.verify_in_flight {
            return;
        }
        st.verify_in_flight = true;
        st.guard.recovery_ticks = 0;
        (
            st.hwnd.0 as isize,
            st.client.clone(),
            st.guard.phase_epoch,
            st.guard.clone(),
        )
    };
    std::thread::spawn(move || {
        let cut_before_probe = client.gate_state().is_some_and(|g| g.is_auto_cut());
        let exit = client.verify_exit();
        if exit.as_ref().is_some_and(|e| !e.ok) {
            let _ = client.control_gate("trip", "aegis_exit_check");
        }
        let profiles = client.profiles();
        let mut gate = client.gate_state();
        if guard_snapshot.can_auto_reopen_gate(
            exit.as_ref(),
            gate.as_ref(),
            profiles.as_ref(),
            cut_before_probe,
        ) {
            if let Some(reopened) = client.control_gate("open_auto", "aegis_verified") {
                gate = Some(reopened);
            }
        }
        post_async_result(
            hwnd_raw,
            AsyncCoreResult::ExitVerify {
                epoch,
                exit,
                gate,
                profiles,
            },
        );
    });
}

fn mount_chrome_and_overlay(state: Rc<RefCell<ShellState>>) {
    let (env, hwnd, dark_mode) = {
        let st = state.borrow();
        let Some(env) = st.env.clone() else { return };
        (env, st.hwnd, st.deck.dark_mode)
    };

    // Chrome strip & interception overlay render local HTML inside the isolated UDF and MUST stay
    // available even if WebView2 InPrivate controller creation fails so the fail-closed notice renders.
    let st_chrome = state.clone();
    let _ = win_webview::create_controller(&env, hwnd, move |res| {
        let Ok(ctrl) = res else { return };
        let Ok(wv) = (unsafe { ctrl.CoreWebView2() }) else { return };
        let _ = win_webview::apply_hardened_settings(&wv);
        attach_browser_shortcuts(&ctrl, hwnd);
        attach_chrome_message_handler(&wv, st_chrome.clone());
        let st_ready = st_chrome.clone();
        let ready = NavigationCompletedEventHandler::create(Box::new(move |_, _| {
            push_chrome_state(&st_ready.borrow());
            Ok(())
        }));
        let mut token = 0;
        unsafe { let _ = wv.add_NavigationCompleted(&ready, &mut token); }
        let html = HSTRING::from(render_chrome_html(dark_mode));
        unsafe { let _ = wv.NavigateToString(PCWSTR(html.as_ptr())); }
        {
            let mut st = st_chrome.borrow_mut();
            st.chrome_ctrl = Some(ctrl);
            st.chrome_wv = Some(wv);
        }
        relayout_all_controllers(&st_chrome.borrow());
        push_chrome_state(&st_chrome.borrow());
    });

    let st_ov = state.clone();
    let _ = win_webview::create_controller(&env, hwnd, move |res| {
        let Ok(ctrl) = res else { return };
        let Ok(wv) = (unsafe { ctrl.CoreWebView2() }) else { return };
        let _ = win_webview::apply_hardened_settings(&wv);
        attach_browser_shortcuts(&ctrl, hwnd);
        attach_chrome_message_handler(&wv, st_ov.clone());
        {
            let mut st = st_ov.borrow_mut();
            st.overlay_ctrl = Some(ctrl);
            st.overlay_wv = Some(wv);
        }
        refresh_overlay_visibility(&st_ov.borrow());
    });
}

fn attach_chrome_message_handler(wv: &ICoreWebView2, state: Rc<RefCell<ShellState>>) {
    let handler = WebMessageReceivedEventHandler::create(Box::new(
        move |_sender, args_opt: Option<ICoreWebView2WebMessageReceivedEventArgs>| {
            let Some(args) = args_opt else { return Ok(()) };
            if !is_local_page_message(&args) {
                return Ok(());
            }
            let mut raw = PWSTR::null();
            if unsafe { args.WebMessageAsJson(&mut raw) }.is_err() {
                return Ok(());
            }
            let text = take_pwstr(raw);
            if let Ok(cmd) = serde_json::from_str::<ChromeCommand>(&text) {
                dispatch_chrome_command(state.clone(), cmd);
            }
            Ok(())
        },
    ));
    let mut token = 0i64;
    unsafe { let _ = wv.add_WebMessageReceived(&handler, &mut token); }
}

fn is_local_page_message(args: &ICoreWebView2WebMessageReceivedEventArgs) -> bool {
    let mut source = PWSTR::null();
    unsafe { args.Source(&mut source) }.is_ok() && take_pwstr(source) == "about:blank"
}

pub fn navigate_active_tab(state: Rc<RefCell<ShellState>>, url: String) {
    let host = parse_url(&url).map(|p| normalize_host(&p.host));
    let aid = {
        let mut st = state.borrow_mut();
        let aid = match st.deck.active_id {
            Some(id) => id,
            None => st.deck.open_tab(None, true),
        };
        if let Some(tab) = st.deck.tab_mut(aid) {
            tab.url = Some(url.clone());
            tab.pending_url = Some(url.clone());
            tab.is_start_page = false;
            tab.pending_is_user_initiated = true;
            tab.explicit_user_load_host = host;
        }
        aid
    };
    load_pending_tab(state, aid);
}

fn live_tab_webview(live: &LiveTab) -> (ICoreWebView2, bool) {
    (live.webview.clone(), live.tz_pinned)
}

fn load_pending_tab(state: Rc<RefCell<ShellState>>, aid: u64) {
    if !state.borrow().guard.can_load_remote() {
        refresh_overlay_visibility(&state.borrow());
        push_chrome_state(&state.borrow());
        return;
    }
    let existing = state.borrow().live_tabs.get(&aid).map(live_tab_webview);
    if let Some((wv, true)) = existing {
        let url = state.borrow_mut().deck.tab_mut(aid).and_then(take_pending);
        if let Some(url) = url {
            let u = HSTRING::from(url);
            unsafe { let _ = wv.Navigate(PCWSTR(u.as_ptr())); }
        }
    } else {
        materialize_active_tab(state);
    }
}

fn take_pending(tab: &mut crate::window::TabMeta) -> Option<String> {
    let url = tab.pending_url.take()?;
    tab.explicit_user_load_host = if std::mem::take(&mut tab.pending_is_user_initiated) {
        parse_url(&url).map(|p| normalize_host(&p.host))
    } else {
        None
    };
    Some(url)
}

pub fn materialize_active_tab(state: Rc<RefCell<ShellState>>) {
    let (env, hwnd, aid, tz, is_private, already_live_pending) = {
        let mut st = state.borrow_mut();
        let Some(env) = st.env.clone() else { return };
        let Some(aid) = st.deck.active_id else { return };
        if st.live_tabs.contains_key(&aid) || st.creating_tabs.contains(&aid) {
            let has_pending = st.live_tabs.get(&aid).is_some_and(|l| l.tz_pinned)
                && st.guard.can_load_remote()
                && st.deck.tab_mut(aid).is_some_and(|t| t.pending_url.is_some());
            sync_window_title(&st);
            relayout_all_controllers(&st);
            push_chrome_state(&st);
            (env, st.hwnd, aid, String::new(), st.is_private, Some(has_pending))
        } else {
            st.creating_tabs.insert(aid);
            let tz = st.guard.active_timezone.clone().unwrap_or_default();
            (env, st.hwnd, aid, tz, st.is_private, None)
        }
    };
    if let Some(has_pending) = already_live_pending {
        if has_pending {
            load_pending_tab(state, aid);
        }
        return;
    }

    let st_cb = state.clone();
    let env_cb = env.clone();
    if let Err(err) = win_webview::create_controller_for_mode(&env, hwnd, is_private, move |res| {
        st_cb.borrow_mut().creating_tabs.remove(&aid);
        let Ok(ctrl) = res else {
            if is_private {
                st_cb.borrow_mut().guard.pause("无痕容器初始化失败（WebView2 InPrivate 不可用），已阻止联网");
                refresh_overlay_visibility(&st_cb.borrow());
            }
            return;
        };
        if !st_cb.borrow().deck.tabs.iter().any(|t| t.id == aid)
            || st_cb.borrow().live_tabs.contains_key(&aid)
        {
            unsafe { let _ = ctrl.Close(); }
            return;
        }
        let Ok(wv) = (unsafe { ctrl.CoreWebView2() }) else {
            unsafe { let _ = ctrl.Close(); }
            return;
        };
        let _ = win_webview::apply_hardened_settings(&wv);
        attach_browser_shortcuts(&ctrl, hwnd);

        let top_url_cell = Rc::new(RefCell::new(String::new()));
        if win_webview::attach_content_blocker(&env_cb, &wv, top_url_cell.clone()).is_err() {
            unsafe { let _ = ctrl.Close(); }
            st_cb.borrow_mut().guard.pause("本地防探测规则挂载失败，已暂停联网");
            refresh_overlay_visibility(&st_cb.borrow());
            return;
        }
        attach_tab_events(&wv, aid, top_url_cell.clone(), st_cb.clone());
        attach_frame_and_permission_guards(&wv, top_url_cell.clone(), st_cb.clone());
        attach_popup_guard(&wv, aid, top_url_cell.clone(), st_cb.clone());
        attach_download_guard(&wv, st_cb.clone());

        st_cb.borrow_mut().live_tabs.insert(
            aid,
            LiveTab {
                controller: ctrl,
                webview: wv.clone(),
                top_url: top_url_cell,
                tz_pinned: false,
                _cdp_target_receiver: None,
            },
        );
        relayout_all_controllers(&st_cb.borrow());

        // Pin Blink C++ timezone via CDP BEFORE first navigation (zero JS shims)!
        let st_tz = st_cb.clone();
        let wv_tz = wv.clone();
        match win_webview::pin_cdp_timezone(&wv, &tz, move |tz_res| {
            if let Err(err) = tz_res {
                st_tz.borrow_mut().guard.pause(&format!("时区引擎锁定失败（{}），已阻止联网", err));
                refresh_overlay_visibility(&st_tz.borrow());
                return;
            }
            let pending = {
                let mut st = st_tz.borrow_mut();
                let Some(live) = st.live_tabs.get_mut(&aid) else { return };
                live.tz_pinned = true;
                let ready = st.guard.can_load_remote();
                let Some(tab) = st.deck.tab_mut(aid) else { return };
                if tab.is_start_page {
                    render_start_page(&st, &wv_tz);
                    None
                } else if ready {
                    take_pending(tab)
                } else {
                    None
                }
            };
            if let Some(target) = pending {
                let u = HSTRING::from(&target);
                unsafe { let _ = wv_tz.Navigate(PCWSTR(u.as_ptr())); }
            }
            push_chrome_state(&st_tz.borrow());
        }) {
            Ok(receiver) => {
                if let Some(live) = st_cb.borrow_mut().live_tabs.get_mut(&aid) {
                    live._cdp_target_receiver = receiver;
                }
            }
            Err(err) => {
                st_cb.borrow_mut().guard.pause(&format!("时区引擎初始化失败（{}），已阻止联网", err));
                refresh_overlay_visibility(&st_cb.borrow());
                push_chrome_state(&st_cb.borrow());
            }
        }
    }) {
        state.borrow_mut().creating_tabs.remove(&aid);
        if is_private {
            state.borrow_mut().guard.pause(&format!("无痕容器初始化失败（{}），已阻止联网", err));
            refresh_overlay_visibility(&state.borrow());
        }
    }
}

fn attach_tab_events(
    wv: &ICoreWebView2,
    tab_id: u64,
    top_url_cell: Rc<RefCell<String>>,
    state: Rc<RefCell<ShellState>>,
) {
    // 1. NavigationStarting: fail-closed gate, private-host/OAuth guard, HTTPS-First
    let st_nav = state.clone();
    let wv_nav = wv.clone();
    let top_nav = top_url_cell.clone();
    let nav_handler = NavigationStartingEventHandler::create(Box::new(
        move |_sender, args_opt: Option<ICoreWebView2NavigationStartingEventArgs>| {
            let Some(args) = args_opt else { return Ok(()) };
            let mut uri_raw = PWSTR::null();
            if unsafe { args.Uri(&mut uri_raw) }.is_err() {
                return Ok(());
            }
            let uri = take_pwstr(uri_raw);
            if uri.starts_with("data:") || uri.starts_with("about:") {
                top_nav.borrow_mut().clear();
                return Ok(());
            }
            let mut st = st_nav.borrow_mut();
            let Some(parsed) = parse_url(&uri) else {
                unsafe { let _ = args.SetCancel(true); }
                return Ok(());
            };
            if parsed.scheme != "http" && parsed.scheme != "https" {
                unsafe { let _ = args.SetCancel(true); }
                return Ok(());
            }
            if !st.guard.can_load_remote() {
                if let Some(tab) = st.deck.tab_mut(tab_id) {
                    if should_defer_pending_url(&uri, tab.explicit_user_load_host.as_deref()) {
                        tab.pending_is_user_initiated = tab.explicit_user_load_host.as_deref()
                            == Some(normalize_host(&parsed.host).as_str());
                        tab.pending_url = Some(uri);
                    }
                    tab.explicit_user_load_host = None;
                }
                unsafe { let _ = args.SetCancel(true); }
                return Ok(());
            }
            let target_host = normalize_host(&parsed.host);
            let prev_host = parse_url(&top_nav.borrow())
                .map(|p| normalize_host(&p.host))
                .unwrap_or_default();
            if is_private_or_loopback_host(&target_host) {
                let active_proxy_port = st.guard.active_proxy_port;
                let known_gate_port = st.guard.known_gate_port;
                let (explicit_ok, saw_claude) = st
                    .deck
                    .tab_mut(tab_id)
                    .map(|t| {
                        let ok = t.explicit_user_load_host.as_deref() == Some(target_host.as_str());
                        t.explicit_user_load_host = None;
                        (ok, t.saw_trusted_claude)
                    })
                    .unwrap_or((false, false));
                let oauth_ok = is_trusted_claude_oauth_callback(
                    &uri, &prev_host, saw_claude, active_proxy_port, known_gate_port,
                );
                let hits_shield_port = parsed.port.is_some_and(|p| p == active_proxy_port || p == known_gate_port);
                let same_private_host = !hits_shield_port && !prev_host.is_empty() && prev_host == target_host;
                if !explicit_ok && !oauth_ok && !same_private_host {
                    unsafe { let _ = args.SetCancel(true); }
                    return Ok(());
                }
            } else if let Some(tab) = st.deck.tab_mut(tab_id) {
                tab.explicit_user_load_host = None;
                if tab.bypassed_http_host.as_deref() != Some(target_host.as_str()) {
                    tab.bypassed_http_host = None;
                }
                if is_trusted_claude_host(&target_host) {
                    tab.saw_trusted_claude = true;
                } else if !is_known_oauth_idp_host(&target_host) {
                    tab.saw_trusted_claude = false;
                }
            }
            let bypassed = st.deck.tab_mut(tab_id).and_then(|t| t.bypassed_http_host.clone());
            if let Some(upgraded) = upgrade_https_first(&uri, bypassed.as_deref()).filter(|_| {
                unsafe { args.RequestHeaders() }.is_ok_and(|headers| {
                    [windows::core::w!("Content-Length"), windows::core::w!("Content-Type")].iter().all(|name| {
                        let mut present = windows::core::BOOL::default();
                        unsafe { headers.Contains(*name, &mut present) }.is_ok() && !present.as_bool()
                    })
                })
            }) {
                if let Some(tab) = st.deck.tab_mut(tab_id) {
                    tab.upgraded_https_host = Some(target_host);
                }
                drop(st);
                unsafe { let _ = args.SetCancel(true); }
                let u = HSTRING::from(&upgraded);
                unsafe { let _ = wv_nav.Navigate(PCWSTR(u.as_ptr())); }
                return Ok(());
            }
            *top_nav.borrow_mut() = uri.split('#').next().unwrap_or(&uri).to_string();
            if let Some(tab) = st.deck.tab_mut(tab_id) {
                if tab.upgraded_https_host.as_deref() != Some(target_host.as_str()) {
                    tab.upgraded_https_host = None;
                }
                tab.url = Some(uri);
                tab.is_start_page = false;
                tab.is_loading = true;
            }
            push_chrome_state(&st);
            Ok(())
        },
    ));
    let mut nav_tok = 0i64;
    unsafe { let _ = wv.add_NavigationStarting(&nav_handler, &mut nav_tok); }

    // 2. NavigationCompleted: update title, back/forward, local history & 1-shot HTTPS fallback
    let st_done = state.clone();
    let wv_done = wv.clone();
    let done_handler = NavigationCompletedEventHandler::create(Box::new(
        move |_sender, args_opt: Option<ICoreWebView2NavigationCompletedEventArgs>| {
            let mut is_success = windows_core::BOOL(1);
            let mut web_err = COREWEBVIEW2_WEB_ERROR_STATUS::default();
            if let Some(ref args) = args_opt {
                unsafe {
                    let _ = args.IsSuccess(&mut is_success);
                    let _ = args.WebErrorStatus(&mut web_err);
                }
            }
            let mut uri_raw = PWSTR::null();
            let mut title_raw = PWSTR::null();
            let mut can_back = windows_core::BOOL(0);
            let mut can_fwd = windows_core::BOOL(0);
            unsafe {
                let _ = wv_done.Source(&mut uri_raw);
                let _ = wv_done.DocumentTitle(&mut title_raw);
                let _ = wv_done.CanGoBack(&mut can_back);
                let _ = wv_done.CanGoForward(&mut can_fwd);
            }
            let uri = take_pwstr(uri_raw);
            let doc_title = take_pwstr(title_raw);
            let fallback_http = {
                let mut st = st_done.borrow_mut();
                let mut retry_http = None;
                if let Some(tab) = st.deck.tab_mut(tab_id) {
                    tab.is_loading = false;
                    tab.can_go_back = can_back.as_bool();
                    tab.can_go_forward = can_fwd.as_bool();
                    if !is_success.as_bool() && is_https_fallback_error(web_err) {
                        if let Some(upgraded_host) = tab.upgraded_https_host.take() {
                            if let Some(rest) = uri.strip_prefix("https://") {
                                if parse_url(&uri).is_some_and(|p| normalize_host(&p.host) == upgraded_host) {
                                    tab.bypassed_http_host = Some(upgraded_host);
                                    retry_http = Some(format!("http://{}", rest));
                                }
                            }
                        }
                    } else if is_success.as_bool() {
                        tab.upgraded_https_host = None;
                    }
                    if retry_http.is_none() && !uri.is_empty() && !uri.starts_with("data:") && uri != "about:blank" {
                        tab.url = Some(uri.clone());
                        tab.is_start_page = false;
                        if !doc_title.trim().is_empty() {
                            tab.title = doc_title.clone();
                        }
                        if is_success.as_bool() {
                            st.store.record_visit(&uri, &doc_title);
                        }
                    }
                }
                if retry_http.is_none() && st.deck.active_id == Some(tab_id) {
                    sync_window_title(&st);
                }
                if retry_http.is_none() {
                    push_chrome_state(&st);
                }
                retry_http
            };
            if let Some(http_url) = fallback_http {
                let u = HSTRING::from(http_url);
                unsafe { let _ = wv_done.Navigate(PCWSTR(u.as_ptr())); }
            }
            Ok(())
        },
    ));
    let mut done_tok = 0i64;
    unsafe { let _ = wv.add_NavigationCompleted(&done_handler, &mut done_tok); }

    // 2b. SPA support (claude.ai history.pushState & dynamic title / back-forward sync).
    let (st_src, wv_src, top_src) = (state.clone(), wv.clone(), top_url_cell.clone());
    let src_h = SourceChangedEventHandler::create(Box::new(move |_, _| {
        let mut raw = PWSTR::null();
        if unsafe { wv_src.Source(&mut raw) }.is_ok() {
            let uri = take_pwstr(raw);
            if !uri.is_empty() && !uri.starts_with("data:") && uri != "about:blank" {
                *top_src.borrow_mut() = uri.split('#').next().unwrap_or(&uri).to_string();
                let mut st = st_src.borrow_mut();
                if let Some(t) = st.deck.tab_mut(tab_id) { t.url = Some(uri); t.is_start_page = false; }
                push_chrome_state(&st);
            }
        }
        Ok(())
    }));
    let (st_title, wv_title) = (state.clone(), wv.clone());
    let title_h = DocumentTitleChangedEventHandler::create(Box::new(move |_, _| {
        let mut raw = PWSTR::null();
        if unsafe { wv_title.DocumentTitle(&mut raw) }.is_ok() {
            let doc = take_pwstr(raw);
            if !doc.trim().is_empty() {
                let mut st = st_title.borrow_mut();
                if let Some(t) = st.deck.tab_mut(tab_id) { t.title = doc; }
                if st.deck.active_id == Some(tab_id) { sync_window_title(&st); }
                push_chrome_state(&st);
            }
        }
        Ok(())
    }));
    let (st_hist, wv_hist) = (state.clone(), wv.clone());
    let hist_h = HistoryChangedEventHandler::create(Box::new(move |_, _| {
        let (mut cb, mut cf) = (windows_core::BOOL(0), windows_core::BOOL(0));
        unsafe { let _ = wv_hist.CanGoBack(&mut cb); let _ = wv_hist.CanGoForward(&mut cf); }
        let mut st = st_hist.borrow_mut();
        if let Some(t) = st.deck.tab_mut(tab_id) { t.can_go_back = cb.as_bool(); t.can_go_forward = cf.as_bool(); }
        push_chrome_state(&st);
        Ok(())
    }));
    let (mut t1, mut t2, mut t3) = (0i64, 0i64, 0i64);
    unsafe {
        let _ = wv.add_SourceChanged(&src_h, &mut t1);
        let _ = wv.add_DocumentTitleChanged(&title_h, &mut t2);
        let _ = wv.add_HistoryChanged(&hist_h, &mut t3);
    }

    // 3. WebMessageReceived: start-page local commands + gated smoke-test probe only
    //    (Never accept `aegis_self_test` on content tabs; self-test runs solely on win_smoke's
    //     isolated synthetic https://aegis.invalid/ controller.)
    let st_msg = state.clone();
    let msg_handler = WebMessageReceivedEventHandler::create(Box::new(
        move |_sender, args_opt: Option<ICoreWebView2WebMessageReceivedEventArgs>| {
            let Some(args) = args_opt else { return Ok(()) };
            let mut raw = PWSTR::null();
            if unsafe { args.WebMessageAsJson(&mut raw) }.is_err() {
                return Ok(());
            }
            let text = take_pwstr(raw);
            if let Ok(cmd) = serde_json::from_str::<ChromeCommand>(&text) {
                if matches!(cmd, ChromeCommand::Navigate { .. } | ChromeCommand::SetSearchEngine { .. })
                    && st_msg.borrow().deck.active_tab().is_some_and(|tab| tab.id == tab_id && tab.is_start_page)
                    && is_local_page_message(&args)
                {
                    dispatch_chrome_command(st_msg.clone(), cmd);
                }
                return Ok(());
            }
            if st_msg.borrow().smoke.is_some() {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                    if val.get("type").and_then(|v| v.as_str()) == Some("aegis_smoke_result") {
                        if let Some(payload) = val.get("payload") {
                            handle_smoke_probe_json(st_msg.clone(), &payload.to_string());
                        }
                    }
                }
            }
            Ok(())
        },
    ));
    let mut msg_tok = 0i64;
    unsafe { let _ = wv.add_WebMessageReceived(&msg_handler, &mut msg_tok); }
}

pub fn apply_guard_action(state: Rc<RefCell<ShellState>>, action: GuardAction) {
    match action {
        GuardAction::FreezeActiveTabs(_) | GuardAction::RequireRelaunch(_) => {
            let webviews: Vec<_> = state.borrow().live_tabs.values().map(|l| l.webview.clone()).collect();
            for wv in webviews {
                unsafe { let _ = wv.Stop(); }
            }
        }
        GuardAction::AllowNavigation => {
            let pending = state.borrow().deck.active_tab().filter(|t| t.pending_url.is_some()).map(|t| t.id);
            if let Some(id) = pending {
                load_pending_tab(state.clone(), id);
            }
        }
        GuardAction::NeedsExitVerify | GuardAction::None => {}
    }
    refresh_overlay_visibility(&state.borrow());
    push_chrome_state(&state.borrow());
}

pub fn poll_heartbeat_timer(state: Rc<RefCell<ShellState>>) {
    let (hwnd_raw, client, ready) = {
        let mut st = state.borrow_mut();
        if st.heartbeat_in_flight { return; }
        st.heartbeat_in_flight = true;
        (st.hwnd.0 as isize, st.client.clone(), st.guard.is_ready())
    };
    std::thread::spawn(move || {
        let gate = client.gate_state();
        let profiles = if ready { client.profiles() } else { None };
        post_async_result(hwnd_raw, AsyncCoreResult::Heartbeat { ready_snapshot: ready, gate, profiles });
    });
}

pub fn poll_inbox_timer(state: Rc<RefCell<ShellState>>) {
    let hwnd_raw = {
        let mut st = state.borrow_mut();
        if st.inbox_in_flight { return; }
        st.inbox_in_flight = true;
        st.hwnd.0 as isize
    };
    std::thread::spawn(move || {
        let urls = aegis_config_dir().map(|d| drain_local_inbox_dir(&d.join("inbox"))).unwrap_or_default();
        post_async_result(hwnd_raw, AsyncCoreResult::Inbox { urls });
    });
}

fn open_inbox_url(state: &Rc<RefCell<ShellState>>, url: &str) {
    if let Ok(clean) = validate_launch_url(url) {
        state.borrow_mut().deck.open_tab(Some(clean), true);
        materialize_active_tab(state.clone());
    }
}

fn dispatch_async_result(state: &Rc<RefCell<ShellState>>, item: AsyncCoreResult) {
    match item {
        AsyncCoreResult::ExitVerify { epoch, exit, gate, profiles } => {
            let action = {
                let mut st = state.borrow_mut();
                st.verify_in_flight = false;
                st.guard.apply_exit_check(exit, gate, profiles, epoch)
            };
            apply_guard_action(state.clone(), action);
        }
        AsyncCoreResult::Heartbeat { ready_snapshot, gate, profiles } => {
            let (should_verify, action) = {
                let mut st = state.borrow_mut();
                st.heartbeat_in_flight = false;
                if !st.guard.is_ready() {
                    let trigger = st.guard.engine_configured
                        && st.guard.tick_recovery(gate.as_ref());
                    (trigger, None)
                } else if ready_snapshot {
                    let act = st.guard.apply_heartbeat(gate, profiles);
                    (false, Some(act))
                } else {
                    (false, None)
                }
            };
            if should_verify {
                run_exit_verify(state.clone());
            } else if let Some(act) = action {
                apply_guard_action(state.clone(), act);
            }
        }
        AsyncCoreResult::Inbox { urls } => {
            state.borrow_mut().inbox_in_flight = false;
            for url in urls {
                open_inbox_url(state, &url);
            }
        }
    }
}

pub fn handle_async_results(state: Rc<RefCell<ShellState>>) {
    for item in drain_async_results() {
        dispatch_async_result(&state, item);
    }
}
