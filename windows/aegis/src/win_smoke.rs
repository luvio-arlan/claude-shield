//! Windows WebView2 Smoke-Test & Observational Self-Test Execution Drivers.
//!
//! Keeps `win_tabs.rs` concise (<= 800 lines) while executing the exact production fail-closed
//! path for `--smoke-test <url> [--smoke-settle <secs>]` and startup in-engine self-test.

#![cfg(windows)]

use crate::engine::win_webview;
use crate::self_test::{
    evaluate_smoke_payload, SelfTestReport, SmokeTestOutput, SELF_TEST_PROBE_JS,
    SMOKE_TEST_PROBE_JS,
};
use crate::win_tabs::{apply_guard_action, navigate_active_tab, take_pwstr, ShellState};
use crate::win_views::refresh_start_pages;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2WebMessageReceivedEventArgs, ICoreWebView2WebResourceRequestedEventArgs,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
};
use webview2_com::{
    ExecuteScriptCompletedHandler, WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;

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
    let env_cb = env.clone();
    let st_cb = state.clone();
    let _ = win_webview::create_controller_for_mode(&env, hwnd, is_private, move |res| {
        let Ok(ctrl) = res else { return };
        let Ok(wv) = (unsafe { ctrl.CoreWebView2() }) else { return };
        unsafe { let _ = ctrl.SetIsVisible(false); }
        let top_cell = Rc::new(RefCell::new(SELF_TEST_ORIGIN.to_string()));
        // Serve the self-test document on a real synthetic HTTPS origin (`https://aegis.invalid`)
        // before network/DNS/proxy so `new Worker(URL.createObjectURL(blob))` never fails with an
        // opaque `about:blank` SecurityError (1:1 parity with macOS `baseURL: https://aegis.invalid/`).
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

        let ctrl_cell = Rc::new(RefCell::new(Some(ctrl)));
        let ctrl_done = ctrl_cell.clone();
        let st_done = st_cb.clone();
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
                        if let Some(payload) = val.get("payload") {
                            if let Ok(report) =
                                serde_json::from_value::<SelfTestReport>(payload.clone())
                            {
                                let act = st_done.borrow_mut().guard.apply_self_test(report);
                                apply_guard_action(st_done.clone(), act);
                                refresh_start_pages(&st_done.borrow());
                            }
                        }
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
        let _ = win_webview::pin_cdp_timezone(&wv, &tz, move |tz_res| {
            if tz_res.is_err() {
                if let Some(c) = ctrl_cell.borrow_mut().take() {
                    unsafe { let _ = c.Close(); }
                }
                return;
            }
            let url = HSTRING::from(SELF_TEST_URL);
            unsafe { let _ = wv_tz.Navigate(PCWSTR(url.as_ptr())); }
        });
    });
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
    let wv_opt = state.borrow().live_tabs.get(&aid).map(|l| l.webview.clone());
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
