//! Gate-daemon C ABI: status, control and the blocking push channel (`watch`).

use crate::config::ShieldConfig;
use crate::ffi::{c_str_opt, ffi_catch_ptr, into_raw_c_string};
use crate::gate_ipc::{ensure_gate_daemon_started, query_gate_status_brief, send_gate_control, GateWatch};
use std::ffi::c_char;
use std::ptr;
use std::sync::Mutex;

#[no_mangle]
pub extern "C" fn claude_shield_gate_daemon_status_json() -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        into_raw_c_string(serde_json::to_string(&query_gate_status_brief(&cfg)).ok())
    })
}

/// One batched status read for the popover / console chrome: gate, firewall, Aegis and identity
/// spaces are returned together so a UI refresh costs one FFI crossing instead of four.
#[no_mangle]
pub extern "C" fn claude_shield_protection_status_json() -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        let gate = query_gate_status_brief(&cfg);
        let pf = crate::pf_guard::pf_guard_status();
        let aegis = crate::aegis::aegis_status(&cfg);
        let profiles = crate::profiles::load_profiles_strict(&cfg).ok();
        let payload = serde_json::json!({
            "gate": gate,
            "pf": pf,
            "aegis": aegis,
            "profiles": profiles,
        });
        into_raw_c_string(serde_json::to_string(&payload).ok())
    })
}

/// Blocking: wait for the gate daemon's next pushed status (mode change, upstream health flip or
/// 20s heartbeat). Call from ONE dedicated background thread; NULL = channel lost, back off & retry.
#[no_mangle]
pub extern "C" fn claude_shield_gate_watch_next_json() -> *mut c_char {
    static WATCH: Mutex<Option<GateWatch>> = Mutex::new(None);
    ffi_catch_ptr(|| {
        let mut slot = WATCH.lock().unwrap_or_else(|e| {
            let mut g = e.into_inner();
            *g = None;
            g
        });
        if slot.is_none() {
            *slot = GateWatch::open(&ShieldConfig::load_cached()).ok();
        }
        let Some(watch) = slot.as_mut() else { return ptr::null_mut() };
        match watch.next_status() {
            Ok(status) => into_raw_c_string(serde_json::to_string(&status).ok()),
            Err(_) => {
                *slot = None;
                ptr::null_mut()
            }
        }
    })
}

/// Control the 0ms Fail-Closed Proxy Gate daemon synchronously over local Unix IPC.
///
/// # Safety
/// `action` and `reason` must either be null or valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_gate_daemon_control_json(
    action: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        let act = unsafe { c_str_opt(action) }.unwrap_or("status");
        let rsn = unsafe { c_str_opt(reason) };
        let out = match act {
            "start" => ensure_gate_daemon_started(&cfg),
            "status" | "status_brief" => Ok(query_gate_status_brief(&cfg)),
            "open" | "resume" | "resume_manual" | "open_auto" | "open_switch" | "verify_now"
            | "freeze" | "freeze_sleep" | "freeze_if_open"
            | "trip" | "trip_drift" | "trip_if_open" | "trip_switch"
            | "pause" | "pause_switch" | "reload" | "shutdown" => send_gate_control(&cfg, act, rsn),
            _ => Err("不支持的闸门控制指令".into()),
        };
        match out {
            Ok(st) => into_raw_c_string(serde_json::to_string(&st).ok()),
            Err(_) => into_raw_c_string(serde_json::to_string(&query_gate_status_brief(&cfg)).ok()),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    #[test]
    fn protection_status_batch_is_valid_json_with_all_sections() {
        let raw = claude_shield_protection_status_json();
        assert!(!raw.is_null());
        let json = unsafe { CStr::from_ptr(raw) }.to_str().expect("valid utf8").to_string();
        unsafe { crate::ffi::claude_shield_free_string(raw) };
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        for key in ["gate", "pf", "aegis", "profiles"] {
            assert!(parsed.get(key).is_some(), "missing section {key}");
        }
    }
}
