//! 用法守则 C ABI (strict switch, timeline alert, verified block).

use crate::config::ShieldConfig;
use crate::ffi::{c_str_opt, ffi_catch_ptr, into_raw_c_string};
use std::ffi::c_char;

/// 用法守则 actions: `set_strict` (`arg` = `1`/`0`), `alert` (`arg` = finding kind → one
/// `usage_alert` event), `block` (`arg` = CSV PIDs → end those still confirmed AI-driven).
///
/// # Safety
/// `action` / `arg` must each be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_usage_guard_json(action: *const c_char, arg: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        let arg = unsafe { c_str_opt(arg) }.unwrap_or("").trim().to_string();
        let out = match unsafe { c_str_opt(action) }.unwrap_or("") {
            "set_strict" => match arg.as_str() {
                "1" => serde_json::json!({ "ok": crate::usage_guard::set_strict(&cfg, true).is_ok(), "strict": true }),
                "0" => serde_json::json!({ "ok": crate::usage_guard::set_strict(&cfg, false).is_ok(), "strict": false }),
                _ => serde_json::json!({ "ok": false }),
            },
            "alert" if arg == crate::usage_guard::KIND_ORCHESTRATED || arg == crate::usage_guard::KIND_BURST => {
                let ok = crate::shield_events::record_now(&cfg, crate::shield_events::KIND_USAGE_ALERT, &arg);
                serde_json::json!({ "ok": ok })
            }
            "block" => {
                let pids: Vec<String> = arg.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
                serde_json::json!({ "ok": true, "killed": crate::usage_guard::block_orchestrated(&cfg, &pids) })
            }
            _ => serde_json::json!({ "ok": false }),
        };
        into_raw_c_string(Some(out.to_string()))
    })
}
