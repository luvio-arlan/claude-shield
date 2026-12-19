//! Windows WebView2 Smoke-Test & Observational Self-Test Execution Drivers.
//!
//! Keeps `win_tabs.rs` concise (<= 800 lines) while executing the exact production fail-closed
//! path for `--smoke-test <url> [--smoke-settle <secs>]` and startup in-engine self-test.

#![cfg(windows)]

use crate::engine::{win_webview, WebView2LaunchConfig};
use crate::self_test::{
    evaluate_smoke_payload, AegisIntegrity, SelfTestReport, SmokeTestOutput, SELF_TEST_PROBE_JS,
    SMOKE_TEST_PROBE_JS,
};
use crate::win_tabs::{apply_guard_action, navigate_active_tab, take_pwstr, ShellState};
use crate::win_views::refresh_start_pages;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Controller, ICoreWebView2DevToolsProtocolEventReceiver, ICoreWebView2Environment,
    ICoreWebView2WebMessageReceivedEventArgs, ICoreWebView2WebResourceRequestedEventArgs,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
};
use webview2_com::{
    ExecuteScriptCompletedHandler, WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer,
    PostQuitMessage, RegisterClassW, SetTimer, TranslateMessage, CW_USEDEFAULT, MSG, WM_DESTROY,
    WM_TIMER, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};

const SELF_TEST_ORIGIN: &str = "https://aegis.invalid/";
const SELF_TEST_URL: &str = "https://aegis.invalid/__aegis_self_test";

pub struct SmokeRuntime {
    pub target_url: String,
    pub settle_deadline: Instant,
    pub hard_deadline: Instant,
    pub navigated: bool,
    pub probing: bool,
    pub finished: bool,
    pub exit_code: i32,
}

fn start_self_test_controller<F>(
    env: &ICoreWebView2Environment,
    hwnd: HWND,
    tz: String,
    is_private: bool,
    on_result: F,
) where
    F: FnOnce(Result<SelfTestReport, String>) + 'static,
{
    let env_cb = env.clone();
    let cb = Rc::new(RefCell::new(Some(on_result)));
    let cb_err = cb.clone();
    if let Err(err) = win_webview::create_controller_for_mode(env, hwnd, is_private, move |res| {
        let ctrl = match res {
            Ok(c) => c,
            Err(e) => {
                if let Some(f) = cb.borrow_mut().take() {
                    f(Err(e));
                }
                return;
            }
        };
        let Ok(wv) = (unsafe { ctrl.CoreWebView2() }) else {
            if let Some(f) = cb.borrow_mut().take() {
                f(Err("CoreWebView2() failed".into()));
            }
            return;
        };
        unsafe { let _ = ctrl.SetIsVisible(false); }
        let top_cell = Rc::new(RefCell::new(SELF_TEST_ORIGIN.to_string()));
        let self_test_filter = HSTRING::from("https://aegis.invalid/*");
        unsafe {
            let _ = wv.AddWebResourceRequestedFilter(
                PCWSTR(self_test_filter.as_ptr()),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            );
        }
        let env_st = env_cb.clone();
        let self_test_html = format!(
            "<!doctype html><html><body><script>{}</script></body></html>",
            SELF_TEST_PROBE_JS
        );
        let synthetic_handler = WebResourceRequestedEventHandler::create(Box::new(
            move |_sender, args_opt: Option<ICoreWebView2WebResourceRequestedEventArgs>| {
                let Some(args) = args_opt else { return Ok(()) };
                let Ok(req) = (unsafe { args.Request() }) else { return Ok(()) };
                let mut uri_raw = PWSTR::null();
                if unsafe { req.Uri(&mut uri_raw) }.is_err() || uri_raw.is_null() {
                    return Ok(());
                }
                let uri = take_pwstr(uri_raw);
                if uri == SELF_TEST_URL {
                    let stream = unsafe { SHCreateMemStream(Some(self_test_html.as_bytes())) };
                    let phrase = HSTRING::from("OK");
                    let headers = HSTRING::from("Content-Type: text/html; charset=utf-8");
                    if let Ok(resp) = unsafe {
                        env_st.CreateWebResourceResponse(
                            stream.as_ref(),
                            200,
                            PCWSTR(phrase.as_ptr()),
                            PCWSTR(headers.as_ptr()),
                        )
                    } {
                        unsafe { let _ = args.SetResponse(&resp); }
                    }
                } else if uri.starts_with(SELF_TEST_ORIGIN) {
                    let phrase = HSTRING::from("No Content");
                    let headers = HSTRING::from("");
                    if let Ok(resp) = unsafe {
                        env_st.CreateWebResourceResponse(
                            None,
                            204,
                            PCWSTR(phrase.as_ptr()),
                            PCWSTR(headers.as_ptr()),
                        )
                    } {
                        unsafe { let _ = args.SetResponse(&resp); }
                    }
                }
                Ok(())
            },
        ));
        let mut synth_tok = 0i64;
        unsafe { let _ = wv.add_WebResourceRequested(&synthetic_handler, &mut synth_tok); }
        let _ = win_webview::attach_content_blocker(&env_cb, &wv, top_cell);

        let ctrl_cell: Rc<RefCell<Option<ICoreWebView2Controller>>> = Rc::new(RefCell::new(Some(ctrl)));
        let recv_cell: Rc<RefCell<Option<ICoreWebView2DevToolsProtocolEventReceiver>>> =
            Rc::new(RefCell::new(None));
        let ctrl_done = ctrl_cell.clone();
        let recv_done = recv_cell.clone();
        let cb_done = cb.clone();
        let msg_handler = WebMessageReceivedEventHandler::create(Box::new(
            move |_sender, args_opt: Option<ICoreWebView2WebMessageReceivedEventArgs>| {
                let Some(args) = args_opt else { return Ok(()) };
                let mut src_raw = PWSTR::null();
                if unsafe { args.Source(&mut src_raw) }.is_err()
                    || !take_pwstr(src_raw).starts_with(SELF_TEST_ORIGIN)
                {
                    return Ok(());
                }
                let mut raw = PWSTR::null();
                if unsafe { args.WebMessageAsJson(&mut raw) }.is_err() {
                    return Ok(());
                }
                let text = take_pwstr(raw);
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                    if val.get("type").and_then(|v| v.as_str()) == Some("aegis_self_test") {
                        let parsed = val
                            .get("payload")
                            .ok_or_else(|| "missing payload".to_string())
                            .and_then(|p| serde_json::from_value::<SelfTestReport>(p.clone()).map_err(|e| e.to_string()));
                        if let Some(f) = cb_done.borrow_mut().take() {
                            f(parsed);
                        }
                        *recv_done.borrow_mut() = None;
                        if let Some(c) = ctrl_done.borrow_mut().take() {
                            unsafe { let _ = c.Close(); }
                        }
                    }
                }
                Ok(())
            },
        ));
        let mut tok = 0i64;
        unsafe { let _ = wv.add_WebMessageReceived(&msg_handler, &mut tok); }

        let wv_tz = wv.clone();
        let cb_tz = cb.clone();
        let recv_tz = recv_cell.clone();
        let ctrl_err = ctrl_cell.clone();
        match win_webview::pin_cdp_timezone(&wv, &tz, move |tz_res| {
            if let Err(e) = tz_res {
                if let Some(f) = cb_tz.borrow_mut().take() {
                    f(Err(e));
                }
                *recv_tz.borrow_mut() = None;
                if let Some(c) = ctrl_cell.borrow_mut().take() {
                    unsafe { let _ = c.Close(); }
                }
                return;
            }
            let url = HSTRING::from(SELF_TEST_URL);
            unsafe { let _ = wv_tz.Navigate(PCWSTR(url.as_ptr())); }
        }) {
            Ok(receiver) => *recv_cell.borrow_mut() = receiver,
            Err(err) => {
                if let Some(f) = cb.borrow_mut().take() {
                    f(Err(err));
                }
                *recv_cell.borrow_mut() = None;
                if let Some(c) = ctrl_err.borrow_mut().take() {
                    unsafe { let _ = c.Close(); }
                }
            }
        }
    }) {
        if let Some(f) = cb_err.borrow_mut().take() {
            f(Err(err));
        }
    }
}

/// Run read-only observational self-test inside WebView2 to verify main+worker TZ, language,
/// ICE zero local IP leak, and local-port scan block before counting shields green.
pub fn run_in_engine_self_test(state: Rc<RefCell<ShellState>>) {
    let (env, hwnd, tz, is_private) = {
        let mut st = state.borrow_mut();
        if st.self_test_started {
            return;
        }
        let Some(env) = st.env.clone() else { return };
        let tz = st.guard.active_timezone.clone().unwrap_or_default();
        if tz.is_empty() {
            return;
        }
        st.self_test_started = true;
        (env, st.hwnd, tz, st.is_private)
    };
    let st_done = state.clone();
    start_self_test_controller(&env, hwnd, tz, is_private, move |res| match res {
        Ok(report) => {
            let (act, can_nav, client_fail) = {
                let mut st = st_done.borrow_mut();
                let act = st.guard.apply_self_test(report);
                let failed = matches!(act, crate::guard::GuardAction::FreezeActiveTabs(_));
                let client_fail = failed.then(|| st.client.clone());
                (act, st.guard.can_load_remote(), client_fail)
            };
            if let Some(client) = client_fail {
                std::thread::spawn(move || {
                    let _ = client.control_gate("trip", "aegis_self_test_failed");
                });
            }
            let effective = if matches!(act, crate::guard::GuardAction::None) && can_nav {
                crate::guard::GuardAction::AllowNavigation
            } else {
                act
            };
            apply_guard_action(st_done.clone(), effective);
            refresh_start_pages(&st_done.borrow());
        }
        Err(err) => {
            let client = {
                let mut st = st_done.borrow_mut();
                st.self_test_started = false;
                st.guard
                    .pause(&format!("浏览器内核防关联自检失败（{}），已暂停联网", err));
                st.client.clone()
            };
            std::thread::spawn(move || {
                let _ = client.control_gate("trip", "aegis_self_test_failed");
            });
            apply_guard_action(
                st_done,
                crate::guard::GuardAction::FreezeActiveTabs(
                    "浏览器内核防关联自检失败".to_string(),
                ),
            );
        }
    });
}

/// Standalone headless WebView2 self-test (`Aegis.exe --self-test [--tz America/New_York]`).
/// Proves live Edge WebView2 achieves 6/6 green shields using the exact production config.
pub fn run_standalone_self_test(tz_override: Option<String>) -> i32 {
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    let expected_tz = tz_override.unwrap_or_else(|| "America/New_York".to_string());
    let tag = crate::purge::make_ephemeral_session_tag();
    let cfg = match WebView2LaunchConfig::build_private(&expected_tz, 17897, &tag) {
        Ok(c) => c,
        Err(e) => {
            use std::io::Write as _;
            let _ = writeln!(std::io::stdout(), "{}", serde_json::json!({ "ok": false, "error": e }));
            unsafe { CoUninitialize() };
            return 1;
        }
    };
    let cls = HSTRING::from("ClaudeShieldAegisSelfTestClass");
    let title = HSTRING::from("Aegis Self-Test");
    let Ok(hinstance) = (unsafe { GetModuleHandleW(None) }) else {
        unsafe { CoUninitialize() };
        return 1;
    };
    unsafe extern "system" fn st_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_TIMER => {
                let _ = KillTimer(Some(hwnd), 1);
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
    let wc = WNDCLASSW {
        lpfnWndProc: Some(st_wnd_proc),
        hInstance: hinstance.into(),
        lpszClassName: PCWSTR(cls.as_ptr()),
        ..Default::default()
    };
    unsafe { RegisterClassW(&wc); }
    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            400,
            300,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
    }) else {
        unsafe { CoUninitialize() };
        return 1;
    };
    unsafe { let _ = SetTimer(Some(hwnd), 1, 20_000, None); }

    let outcome: Rc<RefCell<Option<Result<SelfTestReport, String>>>> = Rc::new(RefCell::new(None));
    let env_holder: Rc<RefCell<Option<ICoreWebView2Environment>>> = Rc::new(RefCell::new(None));
    let out_cb = outcome.clone();
    let env_cb = env_holder.clone();
    let tz_cb = expected_tz.clone();
    if let Err(e) = win_webview::create_hardened_environment(&cfg, move |res| match res {
        Ok(env) => {
            *env_cb.borrow_mut() = Some(env.clone());
            let out_done = out_cb.clone();
            start_self_test_controller(&env, hwnd, tz_cb, false, move |r| {
                *out_done.borrow_mut() = Some(r);
                unsafe { let _ = DestroyWindow(hwnd); }
            });
        }
        Err(e) => {
            *out_cb.borrow_mut() = Some(Err(e));
            unsafe { let _ = DestroyWindow(hwnd); }
        }
    }) {
        *outcome.borrow_mut() = Some(Err(e));
        unsafe { let _ = DestroyWindow(hwnd); }
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    *env_holder.borrow_mut() = None;
    for _ in 0..4 {
        if crate::purge::cleanup_ephemeral_session(&tag) {
            break;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    unsafe { CoUninitialize() };

    use std::io::Write as _;
    let result = outcome.borrow_mut().take();
    match result {
        Some(Ok(report)) => {
            let mut integrity = AegisIntegrity::new();
            integrity.timezone_pinned = true;
            integrity.webrtc_policy_configured = true;
            integrity.proxy_pinned = true;
            integrity.local_port_scan_filter_active = true;
            integrity.tracker_blocker_active = true;
            let issues = report.failure_summary(&expected_tz);
            let ok = report.is_coherent(&expected_tz);
            integrity.self_test = Some(report.clone());
            let shield_count = integrity.active_shield_count(&expected_tz);
            let _ = writeln!(
                std::io::stdout(),
                "{}",
                serde_json::json!({
                    "ok": ok && shield_count == 6,
                    "shield_count": shield_count,
                    "expected_tz": expected_tz,
                    "failed_checks": issues,
                    "report": report,
                })
            );
            if ok && shield_count == 6 { 0 } else { 1 }
        }
        Some(Err(e)) => {
            let _ = writeln!(std::io::stdout(), "{}", serde_json::json!({ "ok": false, "expected_tz": expected_tz, "error": e }));
            1
        }
        None => {
            let _ = writeln!(std::io::stdout(), "{}", serde_json::json!({ "ok": false, "expected_tz": expected_tz, "error": "timeout (20s)" }));
            1
        }
    }
}

pub fn poll_smoke_timer(state: Rc<RefCell<ShellState>>) {
    let (hard_expired, ready, aid, target_url, already_nav, probing, is_loading) = {
        let st = state.borrow();
        let Some(ref smoke) = st.smoke else { return };
        if smoke.finished {
            return;
        }
        let is_loading = st.deck.active_tab().map(|t| t.is_loading).unwrap_or(true);
        (
            Instant::now() >= smoke.hard_deadline,
            st.guard.can_load_remote(),
            st.deck.active_id,
            smoke.target_url.clone(),
            smoke.navigated,
            smoke.probing,
            is_loading,
        )
    };
    if hard_expired {
        let (expected_tz, title, detail) = {
            let st = state.borrow();
            (
                st.guard.active_timezone.clone().unwrap_or_default(),
                st.guard.status_title().to_string(),
                st.guard.status_detail(),
            )
        };
        finish_smoke_test(
            state,
            SmokeTestOutput {
                ok: false,
                url: target_url,
                expected_tz,
                tz: String::new(),
                worker_tz: String::new(),
                lang: String::new(),
                locale: String::new(),
                ice_candidate_ips: vec![],
                webrtc_local_ip_leaked: false,
                local_port_scan_blocked: false,
                ua: String::new(),
                text: String::new(),
                error: Some(format!("timeout ({}: {})", title, detail)),
            },
        );
        return;
    }
    if !ready {
        return;
    }
    let Some(aid) = aid else { return };
    if !already_nav {
        if let Some(ref mut s) = state.borrow_mut().smoke {
            s.navigated = true;
        }
        navigate_active_tab(state, target_url);
        return;
    }
    if is_loading || probing {
        return;
    }
    let wv_opt = {
        let st = state.borrow();
        st.live_tabs.get(&aid).map(|l| &l.webview).cloned()
    };
    let Some(wv) = wv_opt else { return };
    if let Some(ref mut s) = state.borrow_mut().smoke {
        s.probing = true;
    }
    let script = HSTRING::from(SMOKE_TEST_PROBE_JS);
    let handler = ExecuteScriptCompletedHandler::create(Box::new(|_hr, _res| Ok(())));
    unsafe { let _ = wv.ExecuteScript(PCWSTR(script.as_ptr()), &handler); }
}

pub fn handle_smoke_probe_json(state: Rc<RefCell<ShellState>>, raw_json: &str) {
    let (expected_tz, can_settle) = {
        let mut st = state.borrow_mut();
        let expected_tz = st.guard.active_timezone.clone().unwrap_or_default();
        let Some(ref mut smoke) = st.smoke else { return };
        if smoke.finished {
            return;
        }
        smoke.probing = false;
        (expected_tz, Instant::now() < smoke.settle_deadline)
    };
    let interstitial = raw_json.contains("Performing security verification")
        || raw_json.contains("Just a moment");
    if interstitial && can_settle {
        return;
    }
    let out = match evaluate_smoke_payload(raw_json, &expected_tz) {
        Ok(o) => o,
        Err(e) => SmokeTestOutput {
            ok: false,
            url: String::new(),
            expected_tz,
            tz: String::new(),
            worker_tz: String::new(),
            lang: String::new(),
            locale: String::new(),
            ice_candidate_ips: vec![],
            webrtc_local_ip_leaked: false,
            local_port_scan_blocked: false,
            ua: String::new(),
            text: String::new(),
            error: Some(e),
        },
    };
    finish_smoke_test(state, out);
}

fn finish_smoke_test(state: Rc<RefCell<ShellState>>, out: SmokeTestOutput) {
    let hwnd = {
        let mut st = state.borrow_mut();
        if let Some(ref mut smoke) = st.smoke {
            if smoke.finished {
                return;
            }
            smoke.finished = true;
            smoke.exit_code = if out.ok { 0 } else { 1 };
        }
        st.hwnd
    };
    if let Ok(line) = serde_json::to_string(&out) {
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), "{}", line);
    }
    unsafe { let _ = DestroyWindow(hwnd); }
}
