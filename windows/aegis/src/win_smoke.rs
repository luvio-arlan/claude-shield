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
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2WebMessageReceivedEventArgs;
use webview2_com::{ExecuteScriptCompletedHandler, WebMessageReceivedEventHandler};
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;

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
        let top_cell = Rc::new(RefCell::new("https://aegis.invalid/".to_string()));
        let _ = win_webview::attach_content_blocker(&env_cb, &wv, top_cell);

        let ctrl_cell = Rc::new(RefCell::new(Some(ctrl)));
        let ctrl_done = ctrl_cell.clone();
        let st_done = st_cb.clone();
        let msg_handler = WebMessageReceivedEventHandler::create(Box::new(
            move |_sender, args_opt: Option<ICoreWebView2WebMessageReceivedEventArgs>| {
                let Some(args) = args_opt else { return Ok(()) };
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
            let html = HSTRING::from(format!(
                "<!doctype html><html><body><script>{}</script></body></html>",
                SELF_TEST_PROBE_JS
            ));
            unsafe { let _ = wv_tz.NavigateToString(PCWSTR(html.as_ptr())); }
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
