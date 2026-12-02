//! Windows WebView2 Controller Lifecycle, Chrome/Overlay Bridge, and Per-Tab Navigation &
//! Download Guard (with Mark-of-the-Web `Zone.Identifier`).
//!
//! Compiled exclusively on `#[cfg(windows)]` (cross-typechecked on macOS via
//! `cargo check --target x86_64-pc-windows-msvc`).

#![cfg(windows)]

use crate::chrome_ui::{
    render_chrome_html, render_interception_html, render_start_page_html, ChromeCommand,
};
use crate::core_client::{
    aegis_config_dir, drain_local_inbox_dir, CoreClient, DEFAULT_PRIMARY_STORE_UUID,
};
use crate::engine::{win_webview, write_mark_of_the_web, WebView2LaunchConfig};
use crate::guard::{AegisGuardState, GuardAction};
use crate::rules::{
    is_known_oauth_idp_host, is_private_or_loopback_host, is_trusted_claude_host,
    is_trusted_claude_oauth_callback, normalize_host, parse_url, upgrade_https_first,
    validate_launch_url,
};
use crate::self_test::SelfTestReport;
use crate::store::{resolve_omnibox_input, AegisStore, SearchEngine};
use crate::win_smoke::{handle_smoke_probe_json, run_in_engine_self_test, SmokeRuntime};
use crate::window::{win_shell::scaled_chrome_height, TabDeck};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Controller, ICoreWebView2DownloadStartingEventArgs,
    ICoreWebView2Environment, ICoreWebView2NavigationCompletedEventArgs,
    ICoreWebView2NavigationStartingEventArgs, ICoreWebView2WebMessageReceivedEventArgs,
    ICoreWebView2_4,
};
use webview2_com::{
    DownloadStartingEventHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler,
    WebMessageReceivedEventHandler,
};
use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, GetClientRect, SetWindowTextW};

pub struct LiveTab {
    pub controller: ICoreWebView2Controller,
    pub webview: ICoreWebView2,
    pub top_url: Rc<RefCell<String>>,
    pub tz_pinned: bool,
}

pub struct ShellState {
    pub hwnd: HWND,
    pub client: CoreClient,
    pub profile_override: Option<String>,
    pub is_private: bool,
    pub ephemeral_tag: Option<String>,
    pub guard: AegisGuardState,
    pub store: AegisStore,
    pub deck: TabDeck,
    pub env: Option<ICoreWebView2Environment>,
    pub chrome_ctrl: Option<ICoreWebView2Controller>,
    pub chrome_wv: Option<ICoreWebView2>,
    pub overlay_ctrl: Option<ICoreWebView2Controller>,
    pub overlay_wv: Option<ICoreWebView2>,
    pub live_tabs: HashMap<u64, LiveTab>,
    pub self_test_started: bool,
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
        let pid = rt
            .as_ref()
            .map(|r| r.identity.profile_id.clone())
            .unwrap_or_else(|| "primary".to_string());
        let uuid = rt
            .as_ref()
            .map(|r| r.identity.store_uuid.clone())
            .unwrap_or_else(|| DEFAULT_PRIMARY_STORE_UUID.to_string());
        let tz = rt
            .as_ref()
            .map(|r| r.identity.timezone.clone())
            .unwrap_or_default();
        let port = rt.as_ref().map(|r| r.proxy_port).unwrap_or(0);
        (rt, pid, uuid, tz, port, st.is_private, st.ephemeral_tag.clone())
    };

    state.borrow_mut().store.load_profile(&profile_id);

    let cfg = if is_private {
        let tag = ephemeral_tag.as_deref().unwrap_or("");
        WebView2LaunchConfig::build_private(&tz, proxy_port, tag)
    } else {
        WebView2LaunchConfig::build(&store_uuid, &tz, proxy_port)
    };
    let cfg = match cfg {
        Ok(c) => c,
        Err(_) => {
            state.borrow_mut().guard.apply_runtime(rt, false, false, false);
            return;
        }
    };

    let action = state.borrow_mut().guard.apply_runtime(rt, true, true, true);
    if matches!(action, GuardAction::NeedsExitVerify) {
        run_exit_verify(state.clone());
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
            state_env
                .borrow_mut()
                .guard
                .pause(&format!("WebView2 安全环境初始化失败：{}", e));
        }
    }) {
        state
            .borrow_mut()
            .guard
            .pause(&format!("WebView2 启动失败：{}", err));
    }
}

pub fn run_exit_verify(state: Rc<RefCell<ShellState>>) {
    let (client, epoch) = {
        let st = state.borrow();
        (st.client.clone(), st.guard.phase_epoch)
    };
    let exit = client.verify_exit();
    let gate = client.gate_state();
    let action = state.borrow_mut().guard.apply_exit_check(exit, gate, epoch);
    apply_guard_action(state, action);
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
        attach_chrome_message_handler(&wv, st_chrome.clone());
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
        attach_chrome_message_handler(&wv, st_ov.clone());
        {
            let mut st = st_ov.borrow_mut();
            st.overlay_ctrl = Some(ctrl);
            st.overlay_wv = Some(wv);
        }
        refresh_overlay_visibility(&st_ov.borrow());
        relayout_all_controllers(&st_ov.borrow());
    });
}

fn attach_chrome_message_handler(wv: &ICoreWebView2, state: Rc<RefCell<ShellState>>) {
    let handler = WebMessageReceivedEventHandler::create(Box::new(
        move |_sender, args_opt: Option<ICoreWebView2WebMessageReceivedEventArgs>| {
            let Some(args) = args_opt else { return Ok(()) };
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

pub fn dispatch_chrome_command(state: Rc<RefCell<ShellState>>, cmd: ChromeCommand) {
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
                .and_then(|t| t.url.clone().map(|u| (u, t.title.clone())))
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
        ChromeCommand::ShowBookmarks => {}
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
                let _ = state.borrow_mut().store.save_if_loaded();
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
    relayout_all_controllers(&state.borrow());
    push_chrome_state(&state.borrow());
}

pub fn navigate_active_tab(state: Rc<RefCell<ShellState>>, url: String) {
    let host = parse_url(&url).map(|p| normalize_host(&p.host));
    let (aid, can_load) = {
        let mut st = state.borrow_mut();
        let aid = match st.deck.active_id {
            Some(id) => id,
            None => st.deck.open_tab(None, true),
        };
        if let Some(tab) = st.deck.tab_mut(aid) {
            tab.url = Some(url.clone());
            tab.pending_url = Some(url.clone());
            tab.is_start_page = false;
            tab.explicit_user_load_host = host;
        }
        (aid, st.guard.can_load_remote())
    };
    if !can_load {
        refresh_overlay_visibility(&state.borrow());
        push_chrome_state(&state.borrow());
        return;
    }
    let existing = state.borrow().live_tabs.get(&aid).map(|l| (l.webview.clone(), l.tz_pinned));
    if let Some((wv, true)) = existing {
        let u = HSTRING::from(&url);
        unsafe { let _ = wv.Navigate(PCWSTR(u.as_ptr())); }
        if let Some(tab) = state.borrow_mut().deck.tab_mut(aid) {
            tab.pending_url = None;
        }
    } else {
        materialize_active_tab(state);
    }
}

pub fn materialize_active_tab(state: Rc<RefCell<ShellState>>) {
    let (env, hwnd, aid, tz, is_start, is_private) = {
        let st = state.borrow();
        let Some(env) = st.env.clone() else { return };
        let Some(aid) = st.deck.active_id else { return };
        if st.live_tabs.contains_key(&aid) {
            relayout_all_controllers(&st);
            push_chrome_state(&st);
            return;
        }
        let tz = st.guard.active_timezone.clone().unwrap_or_default();
        let is_start = st.deck.active_tab().map(|t| t.is_start_page).unwrap_or(true);
        (env, st.hwnd, aid, tz, is_start, st.is_private)
    };

    let st_cb = state.clone();
    let env_cb = env.clone();
    if let Err(err) = win_webview::create_controller_for_mode(&env, hwnd, is_private, move |res| {
        let Ok(ctrl) = res else {
            if is_private {
                st_cb.borrow_mut().guard.pause("无痕容器初始化失败（WebView2 InPrivate 不可用），已阻止联网");
                refresh_overlay_visibility(&st_cb.borrow());
            }
            return;
        };
        let Ok(wv) = (unsafe { ctrl.CoreWebView2() }) else { return };
        let _ = win_webview::apply_hardened_settings(&wv);

        let top_url_cell = Rc::new(RefCell::new(String::new()));
        if win_webview::attach_content_blocker(&env_cb, &wv, top_url_cell.clone()).is_err() {
            st_cb.borrow_mut().guard.pause("本地防探测规则挂载失败，已暂停联网");
            refresh_overlay_visibility(&st_cb.borrow());
            return;
        }
        attach_tab_events(&wv, aid, top_url_cell.clone(), st_cb.clone());

        st_cb.borrow_mut().live_tabs.insert(
            aid,
            LiveTab {
                controller: ctrl,
                webview: wv.clone(),
                top_url: top_url_cell,
                tz_pinned: false,
            },
        );
        relayout_all_controllers(&st_cb.borrow());

        // Pin Blink C++ timezone via CDP BEFORE first navigation (zero JS shims)!
        let st_tz = st_cb.clone();
        let wv_tz = wv.clone();
        let _ = win_webview::pin_cdp_timezone(&wv, &tz, move |tz_res| {
            if let Err(err) = tz_res {
                st_tz.borrow_mut().guard.pause(&format!("时区引擎锁定失败（{}），已阻止联网", err));
                refresh_overlay_visibility(&st_tz.borrow());
                return;
            }
            if let Some(live) = st_tz.borrow_mut().live_tabs.get_mut(&aid) {
                live.tz_pinned = true;
            }
            let pending = {
                let mut st = st_tz.borrow_mut();
                let ready = st.guard.can_load_remote();
                if is_start {
                    let space = st
                        .guard
                        .runtime
                        .as_ref()
                        .map(|r| r.identity.profile_name.clone())
                        .unwrap_or_else(|| "主力空间".to_string());
                    let expected_tz = st.guard.active_timezone.as_deref().unwrap_or("");
                    let shields = st.guard.integrity.active_shield_count(expected_tz);
                    let exit_ip = st
                        .guard
                        .exit
                        .as_ref()
                        .map(|e| e.proxy_ip.clone())
                        .or_else(|| st.guard.runtime.as_ref().map(|r| r.expected_ip.clone()))
                        .unwrap_or_default();
                    let html = render_start_page_html(
                        &space,
                        shields,
                        st.store.search_engine,
                        &st.store.favorites,
                        st.deck.dark_mode,
                        st.is_private,
                        &exit_ip,
                    );
                    let h = HSTRING::from(html);
                    unsafe { let _ = wv_tz.NavigateToString(PCWSTR(h.as_ptr())); }
                    None
                } else if ready {
                    st.deck.tab_mut(aid).and_then(|t| t.pending_url.take())
                } else {
                    None
                }
            };
            if let Some(target) = pending {
                let u = HSTRING::from(&target);
                unsafe { let _ = wv_tz.Navigate(PCWSTR(u.as_ptr())); }
            }
            push_chrome_state(&st_tz.borrow());
        });
    }) {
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
                    tab.pending_url = Some(uri);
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
                if !explicit_ok && !oauth_ok && !is_private_or_loopback_host(&prev_host) {
                    unsafe { let _ = args.SetCancel(true); }
                    return Ok(());
                }
            } else if let Some(tab) = st.deck.tab_mut(tab_id) {
                tab.explicit_user_load_host = None;
                if is_trusted_claude_host(&target_host) {
                    tab.saw_trusted_claude = true;
                } else if !is_known_oauth_idp_host(&target_host) {
                    tab.saw_trusted_claude = false;
                }
            }
            let bypassed = st.deck.tab_mut(tab_id).and_then(|t| t.bypassed_http_host.clone());
            if let Some(upgraded) = upgrade_https_first(&uri, bypassed.as_deref()) {
                unsafe { let _ = args.SetCancel(true); }
                let u = HSTRING::from(&upgraded);
                unsafe { let _ = wv_nav.Navigate(PCWSTR(u.as_ptr())); }
                return Ok(());
            }
            *top_nav.borrow_mut() = uri.clone();
            if let Some(tab) = st.deck.tab_mut(tab_id) {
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

    // 2. NavigationCompleted: update title, back/forward, local history
    let st_done = state.clone();
    let wv_done = wv.clone();
    let done_handler = NavigationCompletedEventHandler::create(Box::new(
        move |_sender, _args: Option<ICoreWebView2NavigationCompletedEventArgs>| {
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
            let mut st = st_done.borrow_mut();
            if let Some(tab) = st.deck.tab_mut(tab_id) {
                tab.is_loading = false;
                tab.can_go_back = can_back.as_bool();
                tab.can_go_forward = can_fwd.as_bool();
                if !uri.is_empty() && !uri.starts_with("data:") && uri != "about:blank" {
                    tab.url = Some(uri.clone());
                    tab.is_start_page = false;
                    if !doc_title.trim().is_empty() {
                        tab.title = doc_title.clone();
                    }
                    st.store.record_visit(&uri, &doc_title);
                }
            }
            if st.deck.active_id == Some(tab_id) {
                let prefix = if st.is_private { "[无痕] " } else { "" };
                let win_title = HSTRING::from(format!("{}{} — Aegis", prefix, doc_title));
                unsafe { let _ = SetWindowTextW(st.hwnd, PCWSTR(win_title.as_ptr())); }
            }
            push_chrome_state(&st);
            Ok(())
        },
    ));
    let mut done_tok = 0i64;
    unsafe { let _ = wv.add_NavigationCompleted(&done_handler, &mut done_tok); }

    // 3. WebMessageReceived: start-page commands + smoke/self-test callbacks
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
                dispatch_chrome_command(st_msg.clone(), cmd);
                return Ok(());
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                match val.get("type").and_then(|v| v.as_str()) {
                    Some("aegis_self_test") => {
                        if let Some(payload) = val.get("payload") {
                            if let Ok(report) = serde_json::from_value::<SelfTestReport>(payload.clone()) {
                                let act = st_msg.borrow_mut().guard.apply_self_test(report);
                                apply_guard_action(st_msg.clone(), act);
                            }
                        }
                    }
                    Some("aegis_smoke_result") => {
                        if let Some(payload) = val.get("payload") {
                            handle_smoke_probe_json(st_msg.clone(), &payload.to_string());
                        }
                    }
                    _ => {}
                }
            }
            Ok(())
        },
    ));
    let mut msg_tok = 0i64;
    unsafe { let _ = wv.add_WebMessageReceived(&msg_handler, &mut msg_tok); }

    // 4. Downloads with Windows NTFS Mark-of-the-Web (`Zone.Identifier`)
    if let Ok(wv4) = wv.cast::<ICoreWebView2_4>() {
        let dl_handler = DownloadStartingEventHandler::create(Box::new(
            move |_sender, args_opt: Option<ICoreWebView2DownloadStartingEventArgs>| {
                let Some(args) = args_opt else { return Ok(()) };
                let mut path_raw = PWSTR::null();
                if unsafe { args.ResultFilePath(&mut path_raw) }.is_ok() && !path_raw.is_null() {
                    let path_str = take_pwstr(path_raw);
                    let source_url = unsafe { args.DownloadOperation().ok() }.and_then(|op| {
                        let mut u = PWSTR::null();
                        if unsafe { op.Uri(&mut u) }.is_ok() && !u.is_null() {
                            Some(take_pwstr(u))
                        } else {
                            None
                        }
                    });
                    write_mark_of_the_web(&PathBuf::from(path_str), source_url.as_deref());
                }
                Ok(())
            },
        ));
        let mut dl_tok = 0i64;
        unsafe { let _ = wv4.add_DownloadStarting(&dl_handler, &mut dl_tok); }
    }
}

pub fn apply_guard_action(state: Rc<RefCell<ShellState>>, action: GuardAction) {
    match action {
        GuardAction::FreezeActiveTabs(_) | GuardAction::RequireRelaunch(_) => {
            for live in state.borrow().live_tabs.values() {
                unsafe { let _ = live.webview.Stop(); }
            }
        }
        GuardAction::AllowNavigation => {
            let pending = state
                .borrow_mut()
                .deck
                .active_tab_mut()
                .and_then(|t| t.pending_url.take());
            if let Some(url) = pending {
                navigate_active_tab(state.clone(), url);
            }
        }
        GuardAction::NeedsExitVerify | GuardAction::None => {}
    }
    refresh_overlay_visibility(&state.borrow());
    relayout_all_controllers(&state.borrow());
    push_chrome_state(&state.borrow());
}

pub fn refresh_overlay_visibility(st: &ShellState) {
    let Some(ref ov_ctrl) = st.overlay_ctrl else { return };
    let Some(ref ov_wv) = st.overlay_wv else { return };
    let show_overlay = !st.guard.can_load_remote();
    if show_overlay {
        let html = render_interception_html(
            st.guard.status_title(),
            &st.guard.status_detail(),
            st.guard.is_profile_changed(),
            st.deck.dark_mode,
        );
        let h = HSTRING::from(html);
        unsafe {
            let _ = ov_wv.NavigateToString(PCWSTR(h.as_ptr()));
            let _ = ov_ctrl.SetIsVisible(true);
        }
        for live in st.live_tabs.values() {
            unsafe { let _ = live.controller.SetIsVisible(false); }
        }
    } else {
        unsafe { let _ = ov_ctrl.SetIsVisible(false); }
        for (&tid, live) in &st.live_tabs {
            let visible = Some(tid) == st.deck.active_id;
            unsafe { let _ = live.controller.SetIsVisible(visible); }
        }
    }
}

pub fn relayout_all_controllers(st: &ShellState) {
    let mut rect = RECT::default();
    unsafe { let _ = GetClientRect(st.hwnd, &mut rect); }
    let chrome_h = scaled_chrome_height(st.hwnd).min(rect.bottom);
    let chrome_rect = RECT { left: 0, top: 0, right: rect.right, bottom: chrome_h };
    let content_rect = RECT { left: 0, top: chrome_h, right: rect.right, bottom: rect.bottom };

    if let Some(ref ctrl) = st.chrome_ctrl {
        unsafe {
            let _ = ctrl.SetBounds(chrome_rect);
            let _ = ctrl.SetIsVisible(true);
        }
    }
    let show_overlay = !st.guard.can_load_remote();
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

pub fn push_chrome_state(st: &ShellState) {
    let Some(ref wv) = st.chrome_wv else { return };
    let payload = st.deck.chrome_payload(&st.guard, &st.store);
    if let Ok(json) = serde_json::to_string(&payload) {
        let script = HSTRING::from(format!("window.__aegisUpdate && window.__aegisUpdate({})", json));
        unsafe { let _ = wv.ExecuteScript(PCWSTR(script.as_ptr()), None); }
    }
}

pub fn poll_heartbeat_timer(state: Rc<RefCell<ShellState>>) {
    let (client, ready) = {
        let st = state.borrow();
        (st.client.clone(), st.guard.is_ready())
    };
    if !ready {
        return;
    }
    let gate = client.gate_state();
    let profiles = client.profiles();
    let act = state.borrow_mut().guard.apply_heartbeat(gate, profiles);
    apply_guard_action(state, act);
}

pub fn poll_inbox_timer(state: Rc<RefCell<ShellState>>) {
    let client = state.borrow().client.clone();
    let mut urls = client.drain_inbox();
    if urls.is_empty() {
        if let Some(cfg_dir) = aegis_config_dir() {
            urls = drain_local_inbox_dir(&cfg_dir.join("inbox"));
        }
    }
    for url in urls {
        if let Ok(clean) = validate_launch_url(&url) {
            state.borrow_mut().deck.open_tab(Some(clean), true);
            materialize_active_tab(state.clone());
        }
    }
}
