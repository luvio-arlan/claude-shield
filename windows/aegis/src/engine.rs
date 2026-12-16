//! WebView2 Environment Hardening, Engine Configuration, CDP Timezone Pinning,
//! and 0ms `WebResourceRequested` Content-Blocker Attachment.
//!
//! Pure-Rust configuration builders compile on ALL platforms (tested on macOS + Windows).
//! Win32/COM WebView2 creation compiles cleanly on `#[cfg(windows)]`.

use crate::cli::is_canonical_uuid;
use crate::core_client::{
    aegis_ephemeral_root, aegis_profiles_root, DEFAULT_PRIMARY_STORE_UUID,
};
use crate::purge::resolve_jailed_ephemeral_dir;
use crate::self_test::PINNED_LANGUAGE;
use std::path::PathBuf;

/// Exact Chromium flags required for fail-closed, anti-detect WebView2 initialization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebView2LaunchConfig {
    pub user_data_folder: PathBuf,
    pub store_uuid: String,
    pub timezone: String,
    pub language: String,
    pub proxy_port: u16,
    pub browser_args: String,
    pub is_private: bool,
    pub ephemeral_tag: Option<String>,
}

impl WebView2LaunchConfig {
    /// Build validated WebView2 environment parameters (fail-closed: refuses port 0 or empty TZ).
    pub fn build(
        store_uuid: &str,
        timezone: &str,
        proxy_port: u16,
    ) -> Result<Self, String> {
        if proxy_port == 0 {
            return Err("proxy_port must be > 0 (fail-closed)".to_string());
        }
        let tz = timezone.trim();
        if tz.is_empty() || tz.len() > 64 || !is_safe_timezone_id(tz) {
            return Err(format!("invalid timezone identifier: {}", tz));
        }

        let normalized_uuid = store_uuid.trim().to_ascii_lowercase();
        let effective_uuid = if normalized_uuid.is_empty() {
            DEFAULT_PRIMARY_STORE_UUID.to_string()
        } else if is_canonical_uuid(&normalized_uuid) {
            normalized_uuid
        } else {
            return Err(format!("invalid store_uuid (fail-closed): {}", store_uuid));
        };

        let root = aegis_profiles_root()
            .ok_or_else(|| "cannot resolve LocalAppData profiles directory".to_string())?;
        let user_data_folder = root.join(&effective_uuid);

        let browser_args = build_browser_args(proxy_port, PINNED_LANGUAGE);

        Ok(Self {
            user_data_folder,
            store_uuid: effective_uuid,
            timezone: tz.to_string(),
            language: PINNED_LANGUAGE.to_string(),
            proxy_port,
            browser_args,
            is_private: false,
            ephemeral_tag: None,
        })
    }

    /// Build a fail-closed Private Window WebView2 config backed by a jailed ephemeral UDF
    /// physically separate from `AegisProfiles` plus native `SetIsInPrivateModeEnabled(true)`.
    pub fn build_private(
        timezone: &str,
        proxy_port: u16,
        session_tag: &str,
    ) -> Result<Self, String> {
        if proxy_port == 0 {
            return Err("proxy_port must be > 0 (fail-closed)".to_string());
        }
        let tz = timezone.trim();
        if tz.is_empty() || tz.len() > 64 || !is_safe_timezone_id(tz) {
            return Err(format!("invalid timezone identifier: {}", tz));
        }
        let root = aegis_ephemeral_root()
            .ok_or_else(|| "cannot resolve LocalAppData ephemeral directory".to_string())?;
        let user_data_folder = resolve_jailed_ephemeral_dir(&root, session_tag)?;
        let browser_args = build_browser_args(proxy_port, PINNED_LANGUAGE);

        Ok(Self {
            user_data_folder,
            store_uuid: session_tag.trim().to_string(),
            timezone: tz.to_string(),
            language: PINNED_LANGUAGE.to_string(),
            proxy_port,
            browser_args,
            is_private: true,
            ephemeral_tag: Some(session_tag.trim().to_string()),
        })
    }
}

/// Validates IANA timezone identifiers (e.g. `America/Los_Angeles`, `Asia/Tokyo`, `Etc/GMT+8`, `UTC`).
pub fn is_safe_timezone_id(tz: &str) -> bool {
    !tz.is_empty()
        && tz
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'+'))
}

/// Construct the exact Chromium command-line arguments for WebView2:
/// - Fail-closed proxy pin to `127.0.0.1:<effective_port>` (loopback bypass for local CLI OAuth only)
/// - Language pinned to `en-US`
/// - Native WebRTC IP handling policy (`disable_non_proxied_udp`) — ZERO JS prototype shims
/// - QUIC disabled so traffic cannot escape TCP proxy gate
/// - Background telemetry/autofill/optimization hints/mDNS MediaRouter disabled
pub fn build_browser_args(proxy_port: u16, language: &str) -> String {
    format!(
        "--proxy-server=http://127.0.0.1:{} \
         --proxy-bypass-list=localhost;127.0.0.1;[::1] \
         --lang={} \
         --force-webrtc-ip-handling-policy=disable_non_proxied_udp \
         --disable-quic \
         --disable-features=AutofillServerCommunication,OptimizationHints,MediaRouter,DnsOverHttps",
        proxy_port, language
    )
}

/// JSON payload for CDP `Emulation.setTimezoneOverride` (C++ Blink layer, zero JS shims).
pub fn cdp_set_timezone_params(timezone: &str) -> String {
    serde_json::json!({ "timezoneId": timezone }).to_string()
}

/// JSON payload for CDP `Target.setAutoAttach` so iframes & Web Workers inherit the timezone override.
pub fn cdp_auto_attach_params() -> String {
    serde_json::json!({
        "autoAttach": true,
        "waitForDebuggerOnStart": false,
        "flatten": true
    })
    .to_string()
}

/// Extract attached child target `sessionId` from a CDP `Target.attachedToTarget` event payload.
pub fn extract_cdp_attached_session_id(event_json: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(event_json)
        .ok()?
        .get("sessionId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// Set `TZ` environment variable before WebView2 environment creation so child utility/renderer
/// processes start with the pinned timezone even prior to CDP attachment.
pub fn pin_process_timezone_env(timezone: &str) {
    if is_safe_timezone_id(timezone) {
        // SAFETY: Called once on the main thread during startup before spawning WebView2 threads.
        std::env::set_var("TZ", timezone);
    }
}

/// Apply Windows NTFS Mark-of-the-Web (`Zone.Identifier` Alternate Data Stream) to downloaded files,
/// achieving 1:1 security parity with macOS `LSFileQuarantine` in `AegisTabDelegates.swift`.
pub fn write_mark_of_the_web(file_path: &std::path::Path, source_url: Option<&str>) {
    let mut content = String::from("[ZoneTransfer]\r\nZoneId=3\r\n");
    if let Some(url) = source_url.filter(|u| {
        let lower = u.to_ascii_lowercase();
        lower.starts_with("http://") || lower.starts_with("https://")
    }) {
        let safe_url: String = url.chars().filter(|&c| c != '\r' && c != '\n').collect();
        content.push_str(&format!("HostUrl={}\r\n", safe_url));
    }
    #[cfg(windows)]
    {
        let ads_path = format!("{}:Zone.Identifier", file_path.display());
        let _ = std::fs::write(ads_path, content.as_bytes());
    }
    #[cfg(not(windows))]
    {
        let _ = (file_path, content);
    }
}

/// Windows WebView2 COM runtime helpers (compiled on Windows & cross-checked on macOS).
#[cfg(windows)]
pub mod win_webview {
    use super::*;
    use crate::rules::{evaluate_resource_request, RequestDecision};
    use std::cell::RefCell;
    use std::rc::Rc;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller,
        ICoreWebView2DevToolsProtocolEventReceivedEventArgs,
        ICoreWebView2DevToolsProtocolEventReceiver, ICoreWebView2Environment,
        ICoreWebView2Environment10, ICoreWebView2EnvironmentOptions, ICoreWebView2Settings4,
        ICoreWebView2WebResourceRequestedEventArgs, ICoreWebView2_11,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
    };
    use webview2_com::{
        CallDevToolsProtocolMethodCompletedHandler, CoreWebView2EnvironmentOptions,
        CreateCoreWebView2ControllerCompletedHandler,
        CreateCoreWebView2EnvironmentCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
        WebResourceRequestedEventHandler,
    };
    use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::HWND;

    /// Create the hardened `ICoreWebView2Environment` asynchronously with all anti-detect flags
    /// and `SetLanguage("en-US")` BEFORE any WebView2 controller is spawned.
    pub fn create_hardened_environment<F>(
        cfg: &WebView2LaunchConfig,
        on_ready: F,
    ) -> Result<(), String>
    where
        F: FnOnce(Result<ICoreWebView2Environment, String>) + 'static,
    {
        pin_process_timezone_env(&cfg.timezone);
        let _ = std::fs::create_dir_all(&cfg.user_data_folder);

        let options: ICoreWebView2EnvironmentOptions = CoreWebView2EnvironmentOptions::default().into();
        let args_h = HSTRING::from(&cfg.browser_args);
        let lang_h = HSTRING::from(&cfg.language);
        let udf_h = HSTRING::from(cfg.user_data_folder.as_os_str());

        unsafe {
            options
                .SetAdditionalBrowserArguments(PCWSTR(args_h.as_ptr()))
                .map_err(|e| format!("SetAdditionalBrowserArguments failed: {}", e))?;
            options
                .SetLanguage(PCWSTR(lang_h.as_ptr()))
                .map_err(|e| format!("SetLanguage failed: {}", e))?;
        }

        let cb = RefCell::new(Some(on_ready));
        let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |hr, env_opt| {
                if let Some(f) = cb.borrow_mut().take() {
                    if let Err(e) = hr {
                        f(Err(format!("WebView2 env init failed: {}", e)));
                    } else if let Some(env) = env_opt {
                        f(Ok(env));
                    } else {
                        f(Err("WebView2 returned null environment".to_string()));
                    }
                }
                Ok(())
            },
        ));

        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                PCWSTR(udf_h.as_ptr()),
                &options,
                &handler,
            )
            .map_err(|e| format!("CreateCoreWebView2EnvironmentWithOptions failed: {}", e))
        }
    }

    pub const PRIVATE_PROFILE_NAME: &str = "aegis-private";

    /// Spawn a new isolated `ICoreWebView2Controller` bound to `parent_hwnd` (standard or native InPrivate).
    /// When `is_private == true`, fails closed if `ICoreWebView2Environment10` / `SetIsInPrivateModeEnabled`
    /// is unavailable — never silently degrades to a persistent WebView2 profile.
    pub fn create_controller_for_mode<F>(
        env: &ICoreWebView2Environment,
        parent_hwnd: HWND,
        is_private: bool,
        on_ready: F,
    ) -> Result<(), String>
    where
        F: FnOnce(Result<ICoreWebView2Controller, String>) + 'static,
    {
        if !is_private {
            return create_controller(env, parent_hwnd, on_ready);
        }
        let env10: ICoreWebView2Environment10 = env
            .cast()
            .map_err(|e| format!("WebView2 Environment10 unavailable for InPrivate mode: {}", e))?;
        let opts = unsafe { env10.CreateCoreWebView2ControllerOptions() }
            .map_err(|e| format!("CreateCoreWebView2ControllerOptions failed: {}", e))?;
        let prof_h = HSTRING::from(PRIVATE_PROFILE_NAME);
        unsafe {
            opts.SetProfileName(PCWSTR(prof_h.as_ptr()))
                .map_err(|e| format!("SetProfileName failed: {}", e))?;
            opts.SetIsInPrivateModeEnabled(true)
                .map_err(|e| format!("SetIsInPrivateModeEnabled failed: {}", e))?;
        }
        let cb = RefCell::new(Some(on_ready));
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |hr, ctrl_opt| {
                if let Some(f) = cb.borrow_mut().take() {
                    if let Err(e) = hr {
                        f(Err(format!(
                            "CreateCoreWebView2ControllerWithOptions failed: {}",
                            e
                        )));
                    } else if let Some(ctrl) = ctrl_opt {
                        f(Ok(ctrl));
                    } else {
                        f(Err("WebView2 returned null InPrivate controller".to_string()));
                    }
                }
                Ok(())
            },
        ));
        unsafe {
            env10
                .CreateCoreWebView2ControllerWithOptions(parent_hwnd, &opts, &handler)
                .map_err(|e| format!("CreateCoreWebView2ControllerWithOptions call failed: {}", e))
        }
    }

    /// Spawn a new isolated `ICoreWebView2Controller` bound to `parent_hwnd`.
    pub fn create_controller<F>(
        env: &ICoreWebView2Environment,
        parent_hwnd: HWND,
        on_ready: F,
    ) -> Result<(), String>
    where
        F: FnOnce(Result<ICoreWebView2Controller, String>) + 'static,
    {
        let cb = RefCell::new(Some(on_ready));
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |hr, ctrl_opt| {
                if let Some(f) = cb.borrow_mut().take() {
                    if let Err(e) = hr {
                        f(Err(format!("CreateCoreWebView2Controller failed: {}", e)));
                    } else if let Some(ctrl) = ctrl_opt {
                        f(Ok(ctrl));
                    } else {
                        f(Err("WebView2 returned null controller".to_string()));
                    }
                }
                Ok(())
            },
        ));
        unsafe {
            env.CreateCoreWebView2Controller(parent_hwnd, &handler)
                .map_err(|e| format!("CreateCoreWebView2Controller call failed: {}", e))
        }
    }

    /// Harden per-tab `ICoreWebView2Settings`: disable autofill telemetry & status bar noise.
    pub fn apply_hardened_settings(webview: &ICoreWebView2) -> Result<(), String> {
        unsafe {
            let settings = webview
                .Settings()
                .map_err(|e| format!("Settings() failed: {}", e))?;
            let _ = settings.SetIsStatusBarEnabled(false);
            let _ = settings.SetAreDefaultContextMenusEnabled(true);
            let _ = settings.SetAreDevToolsEnabled(false);
            if let Ok(s4) = settings.cast::<ICoreWebView2Settings4>() {
                let _ = s4.SetIsGeneralAutofillEnabled(false);
                let _ = s4.SetIsPasswordAutosaveEnabled(false);
            }
        }
        Ok(())
    }

    /// Pin Chromium/Blink C++ timezone via CDP BEFORE first navigation:
    /// 1. `Emulation.setTimezoneOverride` (`{"timezoneId": "<target_tz>"}`) on the page session
    /// 2. Subscribe to `Target.attachedToTarget` and push `Emulation.setTimezoneOverride` to every
    ///    child session (Web Workers / iframes) via `ICoreWebView2_11::CallDevToolsProtocolMethodForSession`
    /// 3. `Target.setAutoAttach` (`autoAttach: true, waitForDebuggerOnStart: false, flatten: true`)
    pub fn pin_cdp_timezone<F>(
        webview: &ICoreWebView2,
        timezone: &str,
        on_done: F,
    ) -> Result<Option<ICoreWebView2DevToolsProtocolEventReceiver>, String>
    where
        F: FnOnce(Result<(), String>) + 'static,
    {
        let tz_params_str = cdp_set_timezone_params(timezone);
        let tz_method = HSTRING::from("Emulation.setTimezoneOverride");
        let tz_params = HSTRING::from(&tz_params_str);
        let receiver = attach_child_target_timezone_pin(webview, &tz_params_str);
        let webview_clone = webview.clone();
        let done_cb = RefCell::new(Some(on_done));

        let tz_handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
            move |hr, _result| {
                if let Err(e) = hr {
                    if let Some(f) = done_cb.borrow_mut().take() {
                        f(Err(format!("Emulation.setTimezoneOverride failed: {}", e)));
                    }
                    return Ok(());
                }
                let attach_method = HSTRING::from("Target.setAutoAttach");
                let attach_params = HSTRING::from(cdp_auto_attach_params());
                let done_inner = Rc::new(RefCell::new(done_cb.borrow_mut().take()));
                let done_for_handler = Rc::clone(&done_inner);
                let attach_handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                    move |hr2, _res2| {
                        if let Some(f) = done_for_handler.borrow_mut().take() {
                            match hr2 {
                                Ok(()) => f(Ok(())),
                                Err(e) => f(Err(format!("Target.setAutoAttach failed: {}", e))),
                            }
                        }
                        Ok(())
                    },
                ));
                unsafe {
                    if let Err(e) = webview_clone.CallDevToolsProtocolMethod(
                        PCWSTR(attach_method.as_ptr()),
                        PCWSTR(attach_params.as_ptr()),
                        &attach_handler,
                    ) {
                        if let Some(f) = done_inner.borrow_mut().take() {
                            f(Err(format!("Target.setAutoAttach call failed: {}", e)));
                        }
                    }
                }
                Ok(())
            },
        ));

        unsafe {
            webview
                .CallDevToolsProtocolMethod(
                    PCWSTR(tz_method.as_ptr()),
                    PCWSTR(tz_params.as_ptr()),
                    &tz_handler,
                )
                .map_err(|e| format!("CallDevToolsProtocolMethod failed: {}", e))?;
        }
        Ok(receiver)
    }

    fn attach_child_target_timezone_pin(
        webview: &ICoreWebView2,
        tz_params_json: &str,
    ) -> Option<ICoreWebView2DevToolsProtocolEventReceiver> {
        let wv11 = webview.cast::<ICoreWebView2_11>().ok()?;
        let event_name = HSTRING::from("Target.attachedToTarget");
        let receiver = unsafe {
            webview.GetDevToolsProtocolEventReceiver(PCWSTR(event_name.as_ptr()))
        }
        .ok()?;
        let tz_params = HSTRING::from(tz_params_json);
        let tz_method = HSTRING::from("Emulation.setTimezoneOverride");
        let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(
            move |_sender, args_opt: Option<ICoreWebView2DevToolsProtocolEventReceivedEventArgs>| {
                let Some(args) = args_opt else { return Ok(()) };
                let mut raw = PWSTR::null();
                if unsafe { args.ParameterObjectAsJson(&mut raw) }.is_err() || raw.is_null() {
                    return Ok(());
                }
                let json = unsafe { raw.to_string().unwrap_or_default() };
                unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(raw.0 as *const _)) };
                if let Some(session_id) = extract_cdp_attached_session_id(&json) {
                    let sid = HSTRING::from(session_id);
                    unsafe {
                        let _ = wv11.CallDevToolsProtocolMethodForSession(
                            PCWSTR(sid.as_ptr()),
                            PCWSTR(tz_method.as_ptr()),
                            PCWSTR(tz_params.as_ptr()),
                            None,
                        );
                    }
                }
                Ok(())
            },
        ));
        let mut token = 0i64;
        unsafe {
            receiver
                .add_DevToolsProtocolEventReceived(&handler, &mut token)
                .ok()?;
        }
        Some(receiver)
    }

    /// Attach the 0ms `WebResourceRequested` content blocker to `webview`.
    /// Every blocked telemetry/tracker/local-port-scan request receives an immediate empty
    /// `403 Blocked by Aegis` response before any socket opens!
    pub fn attach_content_blocker(
        env: &ICoreWebView2Environment,
        webview: &ICoreWebView2,
        top_url_cell: Rc<RefCell<String>>,
    ) -> Result<(), String> {
        let star = HSTRING::from("*");
        unsafe {
            webview
                .AddWebResourceRequestedFilter(
                    PCWSTR(star.as_ptr()),
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                )
                .map_err(|e| format!("AddWebResourceRequestedFilter failed: {}", e))?;
        }

        let env_clone = env.clone();
        let handler = WebResourceRequestedEventHandler::create(Box::new(
            move |_sender, args_opt: Option<ICoreWebView2WebResourceRequestedEventArgs>| {
                let Some(args) = args_opt else {
                    return Ok(());
                };
                unsafe {
                    let Ok(req) = args.Request() else {
                        return Ok(());
                    };
                    let mut uri_raw = PWSTR::null();
                    if req.Uri(&mut uri_raw).is_err() || uri_raw.is_null() {
                        return Ok(());
                    }
                    let req_url = uri_raw.to_string().unwrap_or_default();
                    windows::Win32::System::Com::CoTaskMemFree(Some(uri_raw.0 as *const _));

                    let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
                    let _ = args.ResourceContext(&mut ctx);
                    let top_url = top_url_cell.borrow().clone();
                    let req_no_frag = req_url.split('#').next().unwrap_or(&req_url);
                    let top_no_frag = top_url.split('#').next().unwrap_or(&top_url);
                    // COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT fires for both top-level and child
                    // iframes; only treat it as top-level when it matches NavigationStarting's top URL.
                    let is_top_doc = ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
                        && !top_no_frag.is_empty()
                        && req_no_frag == top_no_frag;

                    if let RequestDecision::Block(_reason) =
                        evaluate_resource_request(&req_url, &top_url, is_top_doc)
                    {
                        let phrase = HSTRING::from("Blocked by Aegis");
                        // Expose X-Aegis-Blocked over CORS solely to the isolated synthetic self-test origin.
                        let headers = if top_url.starts_with("https://aegis.invalid/") {
                            HSTRING::from("Content-Type: text/plain\r\nAccess-Control-Allow-Origin: https://aegis.invalid\r\nAccess-Control-Expose-Headers: X-Aegis-Blocked\r\nX-Aegis-Blocked: 1")
                        } else {
                            HSTRING::from("Content-Type: text/plain\r\nX-Aegis-Blocked: 1")
                        };
                        if let Ok(resp) = env_clone.CreateWebResourceResponse(
                            None,
                            403,
                            PCWSTR(phrase.as_ptr()),
                            PCWSTR(headers.as_ptr()),
                        ) {
                            let _ = args.SetResponse(&resp);
                        }
                    }
                }
                Ok(())
            },
        ));

        let mut token = 0i64;
        unsafe {
            webview
                .add_WebResourceRequested(&handler, &mut token)
                .map_err(|e| format!("add_WebResourceRequested failed: {}", e))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_exact_hardened_webview2_args_and_cdp_payloads() {
        let args = build_browser_args(17897, "en-US");
        assert!(args.contains("--proxy-server=http://127.0.0.1:17897"));
        assert!(args.contains("--proxy-bypass-list=localhost;127.0.0.1;[::1]"));
        assert!(args.contains("--lang=en-US"));
        assert!(args.contains("--force-webrtc-ip-handling-policy=disable_non_proxied_udp"));
        assert!(args.contains("--disable-quic"));
        assert!(args.contains("--disable-features=AutofillServerCommunication,OptimizationHints,MediaRouter"));

        let tz_json: serde_json::Value =
            serde_json::from_str(&cdp_set_timezone_params("America/Los_Angeles")).expect("tz json");
        assert_eq!(tz_json["timezoneId"], "America/Los_Angeles");

        let attach_json: serde_json::Value =
            serde_json::from_str(&cdp_auto_attach_params()).expect("attach json");
        assert_eq!(attach_json["autoAttach"], true);
        assert_eq!(attach_json["waitForDebuggerOnStart"], false);
        assert_eq!(attach_json["flatten"], true);
        assert_eq!(
            extract_cdp_attached_session_id(r#"{"sessionId":"ABC-123","targetInfo":{"type":"worker"}}"#).as_deref(),
            Some("ABC-123")
        );
        assert_eq!(extract_cdp_attached_session_id(r#"{"sessionId":"  "}"#), None);
    }

    #[test]
    fn launch_config_fails_closed_on_zero_port_or_bad_tz() {
        assert!(WebView2LaunchConfig::build(DEFAULT_PRIMARY_STORE_UUID, "Asia/Tokyo", 0).is_err());
        assert!(WebView2LaunchConfig::build(DEFAULT_PRIMARY_STORE_UUID, "", 17897).is_err());
        assert!(WebView2LaunchConfig::build(DEFAULT_PRIMARY_STORE_UUID, "Asia/Tokyo;rm -rf", 17897).is_err());

        assert!(WebView2LaunchConfig::build("invalid-uuid", "America/New_York", 17897).is_err());
        let cfg = WebView2LaunchConfig::build("", "America/New_York", 17897).expect("empty falls back to primary");
        assert_eq!(cfg.store_uuid, DEFAULT_PRIMARY_STORE_UUID);
        assert!(cfg.user_data_folder.ends_with(DEFAULT_PRIMARY_STORE_UUID));
        assert!(!cfg.is_private);

        assert!(WebView2LaunchConfig::build_private("Asia/Tokyo", 0, "private-1234-abcd").is_err());
        assert!(WebView2LaunchConfig::build_private("Asia/Tokyo", 17897, "../escape").is_err());
        let pcfg = WebView2LaunchConfig::build_private("Asia/Tokyo", 17897, "private-1234-abcd").expect("private ok");
        assert!(pcfg.is_private);
        assert_eq!(pcfg.ephemeral_tag.as_deref(), Some("private-1234-abcd"));
        assert!(pcfg.user_data_folder.ends_with("private-1234-abcd"));
        assert!(pcfg.browser_args.contains("--proxy-server=http://127.0.0.1:17897"));
        assert!(pcfg.browser_args.contains("--force-webrtc-ip-handling-policy=disable_non_proxied_udp"));
    }
}
