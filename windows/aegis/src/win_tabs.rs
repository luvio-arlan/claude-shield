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
use crate::engine::{win_webview, write_mark_of_the_web, WebView2LaunchConfig};
use crate::guard::{AegisGuardState, GuardAction};
use crate::rules::{
    is_known_oauth_idp_host, is_private_or_loopback_host, is_trusted_claude_host,
    is_trusted_claude_oauth_callback, normalize_host, parse_url, upgrade_https_first,
    validate_launch_url,
};
use crate::self_test::SelfTestReport;
use crate::store::{resolve_omnibox_input, AegisStore, SearchEngine, UiLanguage};
use crate::win_smoke::{handle_smoke_probe_json, run_in_engine_self_test, SmokeRuntime};
use crate::win_views::{push_chrome_state, refresh_overlay_visibility, refresh_start_pages, relayout_all_controllers, render_start_page};
use crate::window::{should_defer_pending_url, win_shell::attach_settings_shortcut, TabDeck};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Controller, ICoreWebView2DevToolsProtocolEventReceiver,
    ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Environment,
    ICoreWebView2NavigationCompletedEventArgs, ICoreWebView2NavigationStartingEventArgs,
    ICoreWebView2WebMessageReceivedEventArgs, ICoreWebView2_4,
};
use webview2_com::{
    DownloadStartingEventHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler,
    WebMessageReceivedEventHandler,
};
use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, SetWindowTextW};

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
    let (client, epoch) = {
        let mut st = state.borrow_mut();
        st.guard.recovery_ticks = 0;
        (st.client.clone(), st.guard.phase_epoch)
    };
    let cut_before_probe = client.gate_state().is_some_and(|g| g.is_auto_cut());
    let exit = client.verify_exit();
    if exit.as_ref().is_some_and(|e| !e.ok) {
        let _ = client.control_gate("trip", "aegis_exit_check");
    }
    let profiles = client.profiles();
    let mut gate = client.gate_state();
    if state.borrow().guard.can_auto_reopen_gate(
        exit.as_ref(),
        gate.as_ref(),
        profiles.as_ref(),
        cut_before_probe,
    ) {
        if let Some(reopened) = client.control_gate("open_auto", "aegis_verified") {
            gate = Some(reopened);
        }
    }
    let action = state.borrow_mut().guard.apply_exit_check(exit, gate, profiles, epoch);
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
        attach_settings_shortcut(&ctrl, hwnd);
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
        attach_settings_shortcut(&ctrl, hwnd);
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

pub fn dispatch_chrome_command(state: Rc<RefCell<ShellState>>, cmd: ChromeCommand) {
    let refresh_start = matches!(cmd, ChromeCommand::SetUiLanguage { .. } | ChromeCommand::RestoreDefaultFavorites)
        || matches!(cmd, ChromeCommand::SetSearchEngine { .. }) && state.borrow().deck.settings_visible;
    let refresh_overlay = refresh_start || matches!(cmd, ChromeCommand::ToggleSettings);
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
        ChromeCommand::ToggleSettings => {
            let mut st = state.borrow_mut();
            if st.guard.can_load_remote() {
                st.deck.settings_visible = !st.deck.settings_visible;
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

fn load_pending_tab(state: Rc<RefCell<ShellState>>, aid: u64) {
    if !state.borrow().guard.can_load_remote() {
        refresh_overlay_visibility(&state.borrow());
        push_chrome_state(&state.borrow());
        return;
    }
    let existing = state.borrow().live_tabs.get(&aid).map(|l| (l.webview.clone(), l.tz_pinned));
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
    let (env, hwnd, aid, tz, is_private) = {
        let st = state.borrow();
        let Some(env) = st.env.clone() else { return };
        let Some(aid) = st.deck.active_id else { return };
        if st.live_tabs.contains_key(&aid) {
            relayout_all_controllers(&st);
            push_chrome_state(&st);
            return;
        }
        let tz = st.guard.active_timezone.clone().unwrap_or_default();
        (env, st.hwnd, aid, tz, st.is_private)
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
        attach_settings_shortcut(&ctrl, hwnd);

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
                _cdp_target_receiver: None,
            },
        );
        relayout_all_controllers(&st_cb.borrow());

        // Pin Blink C++ timezone via CDP BEFORE first navigation (zero JS shims)!
        let st_tz = st_cb.clone();
        let wv_tz = wv.clone();
        if let Ok(receiver) = win_webview::pin_cdp_timezone(&wv, &tz, move |tz_res| {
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
            if let Some(live) = st_cb.borrow_mut().live_tabs.get_mut(&aid) {
                live._cdp_target_receiver = receiver;
            }
        }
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
            if let Some(upgraded) = upgrade_https_first(&uri, bypassed.as_deref()).filter(|_| {
                unsafe { args.RequestHeaders() }.is_ok_and(|headers| {
                    [windows::core::w!("Content-Length"), windows::core::w!("Content-Type")].iter().all(|name| {
                        let mut present = windows::core::BOOL::default();
                        unsafe { headers.Contains(*name, &mut present) }.is_ok() && !present.as_bool()
                    })
                })
            }) {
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
                let prefix = if st.is_private { crate::settings_ui::text(st.store.ui_language, "[无痕] ", "[Private] ") } else { "" };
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
                if matches!(cmd, ChromeCommand::Navigate { .. } | ChromeCommand::SetSearchEngine { .. })
                    && st_msg.borrow().deck.active_tab().is_some_and(|tab| tab.id == tab_id && tab.is_start_page)
                    && is_local_page_message(&args)
                {
                    dispatch_chrome_command(st_msg.clone(), cmd);
                }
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
                    let path = PathBuf::from(path_str);
                    let mut st = state.borrow_mut();
                    let is_private = st.is_private;
                    if is_private {
                        st.private_downloads.push(path.clone());
                    }
                    drop(st);
                    write_mark_of_the_web(&path, if is_private { None } else { source_url.as_deref() });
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
    let (client, ready, configured) = {
        let st = state.borrow();
        (st.client.clone(), st.guard.is_ready(), st.guard.engine_configured)
    };
    let gate = client.gate_state();
    if !ready {
        if configured && state.borrow_mut().guard.tick_recovery(gate.as_ref()) {
            run_exit_verify(state);
        }
        return;
    }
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
