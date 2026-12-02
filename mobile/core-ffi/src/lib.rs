//! Panic-safe C ABI & Android JNI bridge for Claude Shield Mobile (iOS & Android).
//!
//! Every `extern "C"` entrypoint is wrapped in `std::panic::catch_unwind` and returns a newly
//! allocated UTF-8 JSON C-string (freed via `claude_shield_mobile_free_string`) or `bool`.

#[cfg(target_os = "android")]
mod jni_bridge;

use claude_shield_core::gate_policy::GateMode;
use claude_shield_core::mobile::coop::{
    parse_coop_qr, parse_desktop_phone_check_qr, submit_desktop_phone_check, SpaceBenchmarkQr,
};
use claude_shield_core::mobile::gate::{MobileGateStatus, MobileProxyGate};
use claude_shield_core::mobile::probe_mobile::{
    mobile_quick_gate_check, run_mobile_audit, MobileAuditReport,
};
use claude_shield_core::mobile::rules::{generate_mobile_rules, list_rule_clients};
use claude_shield_core::mobile::upstream::MobileUpstream;
use claude_shield_core::mobile::{MobileDataStore, MobileSpaceUpsertInput};
use claude_shield_core::shield_events;
use serde::Serialize;
use std::ffi::{c_char, CStr, CString};
use std::path::PathBuf;
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock};

struct ActiveGate {
    gate: Arc<MobileProxyGate>,
    handle: tokio::task::JoinHandle<()>,
}

struct MobileEngine {
    rt: tokio::runtime::Runtime,
    store: Mutex<Option<MobileDataStore>>,
    gate: Mutex<Option<ActiveGate>>,
}

impl MobileEngine {
    fn global() -> Option<&'static Self> {
        static ENGINE: OnceLock<Option<MobileEngine>> = OnceLock::new();
        ENGINE
            .get_or_init(|| {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .thread_name("cs-mobile-rt")
                    .build()
                    .ok()?;
                Some(MobileEngine {
                    rt,
                    store: Mutex::new(None),
                    gate: Mutex::new(None),
                })
            })
            .as_ref()
    }

    fn store(&self) -> Result<MobileDataStore, String> {
        self.store
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .ok_or_else(|| "移动端核心尚未初始化（请先调用 init(data_dir)）".to_string())
    }
}

#[derive(Serialize)]
struct ErrorEnvelope {
    ok: bool,
    error: String,
}

#[derive(Serialize)]
struct PurifyRotateResult {
    ok: bool,
    old_uuid: String,
    new_uuid: String,
    store: claude_shield_core::mobile::MobileSpaceStoreSnapshot,
}

#[derive(Serialize)]
struct ExportQrResult {
    ok: bool,
    uri: String,
    payload: SpaceBenchmarkQr,
}

fn json_err(msg: impl Into<String>) -> String {
    serde_json::to_string(&ErrorEnvelope {
        ok: false,
        error: msg.into(),
    })
    .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"serialization_failed\"}".to_string())
}

fn json_ok<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|e| json_err(format!("JSON 序列化失败: {}", e)))
}

fn into_c_string(s: String) -> *mut c_char {
    let clean = if s.as_bytes().contains(&0) {
        s.replace('\0', "")
    } else {
        s
    };
    CString::new(clean)
        .map(CString::into_raw)
        .unwrap_or(ptr::null_mut())
}

fn c_str_opt(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .ok()
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
}

fn parse_upstream_opt(raw: Option<&str>) -> Result<MobileUpstream, String> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(MobileUpstream::SystemTunDirect),
        Some(json) => serde_json::from_str::<MobileUpstream>(json)
            .map_err(|e| format!("解析上游代理配置失败: {}", e)),
    }
}

fn parse_gate_mode(raw: &str) -> Result<GateMode, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "open" | "resume" => Ok(GateMode::Open),
        "frozen_sleep" | "freeze" | "freeze_sleep" => Ok(GateMode::FrozenSleep),
        "tripped_drift" | "trip" | "trip_drift" => Ok(GateMode::TrippedDrift),
        "paused" | "pause" => Ok(GateMode::Paused),
        other => Err(format!("未知的闸门模式: {}", other)),
    }
}

// MARK: - Internal Rust API shared by C ABI & Android JNI

pub(crate) fn core_init(data_dir: &str) -> bool {
    let Some(engine) = MobileEngine::global() else {
        return false;
    };
    let Ok(store) = MobileDataStore::new(PathBuf::from(data_dir.trim())) else {
        return false;
    };
    if let Ok(mut guard) = engine.store.lock() {
        *guard = Some(store);
        true
    } else {
        false
    }
}

pub(crate) fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

pub(crate) fn core_gate_start(space_id: Option<&str>, upstream_json: Option<&str>) -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let upstream = match parse_upstream_opt(upstream_json) {
        Ok(u) => u,
        Err(e) => return json_err(e),
    };
    let space = space_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("primary")
        .to_string();

    if let Ok(mut guard) = engine.gate.lock() {
        if let Some(old) = guard.take() {
            old.gate.stop();
            old.handle.abort();
        }
        match engine.rt.block_on(MobileProxyGate::start(space, upstream)) {
            Ok((gate, handle)) => {
                let status = gate.status();
                *guard = Some(ActiveGate { gate, handle });
                json_ok(&status)
            }
            Err(e) => json_err(e),
        }
    } else {
        json_err("闸门状态锁异常")
    }
}

pub(crate) fn core_gate_status() -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_ok(&MobileGateStatus::stopped());
    };
    let status = engine
        .gate
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|a| a.gate.status()))
        .unwrap_or_else(MobileGateStatus::stopped);
    json_ok(&status)
}

pub(crate) fn core_gate_set_mode(mode: &str, reason: Option<&str>) -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let parsed_mode = match parse_gate_mode(mode) {
        Ok(m) => m,
        Err(e) => return json_err(e),
    };
    if parsed_mode.is_open() {
        return json_err("禁止无校验放行闸门，请调用 gate_open_verified 并绑定 space_id 与 generation");
    }
    let gate = engine
        .gate
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|a| Arc::clone(&a.gate)));
    let Some(gate) = gate else {
        return json_err("移动端安全闸门尚未启动");
    };
    match gate.set_mode_guarded(parsed_mode, reason, None, None) {
        Ok(st) => {
            if let Ok(store) = engine.store() {
                shield_events::flush(&store.shield_config());
            }
            json_ok(&st)
        }
        Err(e) => json_err(e),
    }
}

pub(crate) fn core_gate_open_verified(
    space_id: &str,
    expected_generation: u64,
    reason: Option<&str>,
) -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let gate = engine
        .gate
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|a| Arc::clone(&a.gate)));
    let Some(gate) = gate else {
        return json_err("移动端安全闸门尚未启动");
    };
    match gate.open_if_generation(space_id, expected_generation, reason) {
        Ok(st) => {
            if let Ok(store) = engine.store() {
                shield_events::flush(&store.shield_config());
            }
            json_ok(&st)
        }
        Err(e) => json_err(e),
    }
}

pub(crate) fn core_gate_rebind(space_id: &str, upstream_json: Option<&str>) -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let upstream = match parse_upstream_opt(upstream_json) {
        Ok(u) => u,
        Err(e) => return json_err(e),
    };
    let gate = engine
        .gate
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|a| Arc::clone(&a.gate)));
    let Some(gate) = gate else {
        return json_err("移动端安全闸门尚未启动");
    };
    match gate.rebind_upstream(upstream, space_id.trim().to_string()) {
        Ok(st) => {
            if let Ok(store) = engine.store() {
                shield_events::flush(&store.shield_config());
            }
            json_ok(&st)
        }
        Err(e) => json_err(e),
    }
}

pub(crate) fn core_gate_stop() -> bool {
    let Some(engine) = MobileEngine::global() else {
        return false;
    };
    if let Ok(mut guard) = engine.gate.lock() {
        if let Some(active) = guard.take() {
            active.gate.stop();
            active.handle.abort();
            return true;
        }
    }
    false
}

pub(crate) fn core_audit(
    expected_ip: Option<&str>,
    device_tz: Option<&str>,
    upstream_json: Option<&str>,
) -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let upstream = match parse_upstream_opt(upstream_json) {
        Ok(u) => u,
        Err(e) => return json_err(e),
    };
    let report = engine
        .rt
        .block_on(run_mobile_audit(expected_ip, device_tz, &upstream));
    if let Ok(store) = engine.store() {
        let complete = report.combined_fraud_score.is_some() && report.grade != "?";
        shield_events::record_purity(&store.shield_config(), report.purity_score, &report.grade, complete);
    }
    json_ok(&report)
}

pub(crate) fn core_quick_gate_check(
    expected_ip: Option<&str>,
    upstream_json: Option<&str>,
) -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let upstream = match parse_upstream_opt(upstream_json) {
        Ok(u) => u,
        Err(e) => return json_err(e),
    };
    let check = engine
        .rt
        .block_on(mobile_quick_gate_check(expected_ip, &upstream));
    json_ok(&check)
}

pub(crate) fn core_rules_generate(
    client_id: &str,
    proxy_group: Option<&str>,
    block_telemetry: bool,
    block_ipv6: bool,
    block_quic: bool,
) -> String {
    match generate_mobile_rules(
        client_id,
        proxy_group.unwrap_or("Claude"),
        block_telemetry,
        block_ipv6,
        block_quic,
    ) {
        Ok(bundle) => json_ok(&bundle),
        Err(e) => json_err(e),
    }
}

pub(crate) fn core_rules_list() -> String {
    json_ok(&list_rule_clients())
}

pub(crate) fn core_spaces_list() -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    match engine.store() {
        Ok(store) => match store.load_strict() {
            Ok(snapshot) => json_ok(&snapshot),
            Err(e) => json_err(e),
        },
        Err(e) => json_err(e),
    }
}

pub(crate) fn core_space_upsert(payload_json: &str) -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let store = match engine.store() {
        Ok(s) => s,
        Err(e) => return json_err(e),
    };
    let input = match serde_json::from_str::<MobileSpaceUpsertInput>(payload_json) {
        Ok(i) => i,
        Err(e) => return json_err(format!("空间参数 JSON 无效: {}", e)),
    };
    json_ok(&store.upsert_space(input))
}

pub(crate) fn core_space_switch(space_id: &str) -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let store = match engine.store() {
        Ok(s) => s,
        Err(e) => return json_err(e),
    };
    json_ok(&store.switch_space(space_id))
}

pub(crate) fn core_space_purify_rotate(space_id: &str) -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let store = match engine.store() {
        Ok(s) => s,
        Err(e) => return json_err(e),
    };
    match store.rotate_container_uuid(space_id) {
        Ok((old_uuid, new_uuid, snapshot)) => json_ok(&PurifyRotateResult {
            ok: true,
            old_uuid,
            new_uuid,
            store: snapshot,
        }),
        Err(e) => json_err(e),
    }
}

pub(crate) fn core_space_delete(space_id: &str) -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let store = match engine.store() {
        Ok(s) => s,
        Err(e) => return json_err(e),
    };
    json_ok(&store.delete_space(space_id))
}

pub(crate) fn core_events(since_ts: i64) -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let store = match engine.store() {
        Ok(s) => s,
        Err(e) => return json_err(e),
    };
    let cfg = store.shield_config();
    shield_events::flush(&cfg);
    json_ok(&shield_events::load_events(&cfg, since_ts))
}

pub(crate) fn core_events_summary() -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let store = match engine.store() {
        Ok(s) => s,
        Err(e) => return json_err(e),
    };
    let cfg = store.shield_config();
    shield_events::flush(&cfg);
    json_ok(&shield_events::weekly_summary(&cfg))
}

pub(crate) fn core_coop_parse_qr(qr_text: &str) -> String {
    match parse_coop_qr(qr_text) {
        Ok(parsed) => json_ok(&parsed),
        Err(e) => json_err(e),
    }
}

pub(crate) fn core_coop_export_space_qr(space_id: &str) -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let store = match engine.store() {
        Ok(s) => s,
        Err(e) => return json_err(e),
    };
    let Some(sp) = store.get_space(space_id) else {
        return json_err("未找到要导出的身份空间");
    };
    let payload = SpaceBenchmarkQr {
        version: 1,
        space_name: sp.name,
        expected_ip: sp.expected_ip,
        target_tz: sp.target_tz,
        country_code: sp.country_code,
        min_purity_score: sp.min_purity_score,
    };
    match payload.encode_uri() {
        Ok(uri) => json_ok(&ExportQrResult {
            ok: true,
            uri,
            payload,
        }),
        Err(e) => json_err(e),
    }
}

pub(crate) fn core_coop_submit_phone_check(
    qr_url: &str,
    report_json: &str,
    languages_csv: Option<&str>,
    allow_untrusted: bool,
) -> String {
    let Some(engine) = MobileEngine::global() else {
        return json_err("移动端运行时不可用");
    };
    let qr = match parse_desktop_phone_check_qr(qr_url) {
        Ok(q) => q,
        Err(e) => return json_err(e),
    };
    let report = match serde_json::from_str::<MobileAuditReport>(report_json) {
        Ok(r) => r,
        Err(e) => return json_err(format!("解析移动端体检报告失败: {}", e)),
    };
    let langs: Vec<String> = languages_csv
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    match engine.rt.block_on(submit_desktop_phone_check(
        &qr,
        &report,
        &langs,
        allow_untrusted,
    )) {
        Ok(outcome) => json_ok(&outcome),
        Err(e) => json_err(e),
    }
}

// MARK: - C ABI exports (`claude_shield_mobile_*`)

fn guard_c_str(f: impl FnOnce() -> String) -> *mut c_char {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(s) => into_c_string(s),
        Err(_) => into_c_string(json_err("核心调用发生内部异常（已安全拦截）")),
    }
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_init(data_dir: *const c_char) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Some(dir) = c_str_opt(data_dir) else {
            return false;
        };
        core_init(&dir)
    }))
    .unwrap_or(false)
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_version() -> *mut c_char {
    guard_c_str(core_version)
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_gate_start(
    space_id: *const c_char,
    upstream_json: *const c_char,
) -> *mut c_char {
    guard_c_str(|| {
        let sp = c_str_opt(space_id);
        let up = c_str_opt(upstream_json);
        core_gate_start(sp.as_deref(), up.as_deref())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_gate_status_json() -> *mut c_char {
    guard_c_str(core_gate_status)
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_gate_set_mode_json(
    mode: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    guard_c_str(|| {
        let Some(m) = c_str_opt(mode) else {
            return json_err("闸门模式不能为空");
        };
        let r = c_str_opt(reason);
        core_gate_set_mode(&m, r.as_deref())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_gate_open_verified_json(
    space_id: *const c_char,
    expected_generation: u64,
    reason: *const c_char,
) -> *mut c_char {
    guard_c_str(|| {
        let Some(sp) = c_str_opt(space_id) else {
            return json_err("空间 ID 不能为空");
        };
        let r = c_str_opt(reason);
        core_gate_open_verified(&sp, expected_generation, r.as_deref())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_gate_rebind_json(
    space_id: *const c_char,
    upstream_json: *const c_char,
) -> *mut c_char {
    guard_c_str(|| {
        let sp = c_str_opt(space_id).unwrap_or_else(|| "primary".to_string());
        let up = c_str_opt(upstream_json);
        core_gate_rebind(&sp, up.as_deref())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_gate_stop() -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(core_gate_stop)).unwrap_or(false)
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_audit_json(
    expected_ip: *const c_char,
    device_tz: *const c_char,
    upstream_json: *const c_char,
) -> *mut c_char {
    guard_c_str(|| {
        let exp = c_str_opt(expected_ip);
        let tz = c_str_opt(device_tz);
        let up = c_str_opt(upstream_json);
        core_audit(exp.as_deref(), tz.as_deref(), up.as_deref())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_quick_gate_check_json(
    expected_ip: *const c_char,
    upstream_json: *const c_char,
) -> *mut c_char {
    guard_c_str(|| {
        let exp = c_str_opt(expected_ip);
        let up = c_str_opt(upstream_json);
        core_quick_gate_check(exp.as_deref(), up.as_deref())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_rules_generate_json(
    client_id: *const c_char,
    proxy_group: *const c_char,
    block_telemetry: bool,
    block_ipv6: bool,
    block_quic: bool,
) -> *mut c_char {
    guard_c_str(|| {
        let cid = c_str_opt(client_id).unwrap_or_default();
        let pg = c_str_opt(proxy_group);
        core_rules_generate(&cid, pg.as_deref(), block_telemetry, block_ipv6, block_quic)
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_rules_list_json() -> *mut c_char {
    guard_c_str(core_rules_list)
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_spaces_json() -> *mut c_char {
    guard_c_str(core_spaces_list)
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_space_upsert_json(
    payload_json: *const c_char,
) -> *mut c_char {
    guard_c_str(|| {
        let Some(p) = c_str_opt(payload_json) else {
            return json_err("空间参数不能为空");
        };
        core_space_upsert(&p)
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_space_switch_json(
    space_id: *const c_char,
) -> *mut c_char {
    guard_c_str(|| {
        let Some(id) = c_str_opt(space_id) else {
            return json_err("空间 ID 不能为空");
        };
        core_space_switch(&id)
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_space_purify_rotate_json(
    space_id: *const c_char,
) -> *mut c_char {
    guard_c_str(|| {
        let Some(id) = c_str_opt(space_id) else {
            return json_err("空间 ID 不能为空");
        };
        core_space_purify_rotate(&id)
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_space_delete_json(
    space_id: *const c_char,
) -> *mut c_char {
    guard_c_str(|| {
        let Some(id) = c_str_opt(space_id) else {
            return json_err("空间 ID 不能为空");
        };
        core_space_delete(&id)
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_events_json(since_ts: i64) -> *mut c_char {
    guard_c_str(|| core_events(since_ts))
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_events_summary_json() -> *mut c_char {
    guard_c_str(core_events_summary)
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_coop_parse_qr_json(
    qr_text: *const c_char,
) -> *mut c_char {
    guard_c_str(|| {
        let Some(q) = c_str_opt(qr_text) else {
            return json_err("二维码内容不能为空");
        };
        core_coop_parse_qr(&q)
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_coop_export_space_qr_json(
    space_id: *const c_char,
) -> *mut c_char {
    guard_c_str(|| {
        let Some(id) = c_str_opt(space_id) else {
            return json_err("空间 ID 不能为空");
        };
        core_coop_export_space_qr(&id)
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_mobile_coop_submit_phone_check_json(
    qr_url: *const c_char,
    report_json: *const c_char,
    languages_csv: *const c_char,
    allow_untrusted: bool,
) -> *mut c_char {
    guard_c_str(|| {
        let Some(url) = c_str_opt(qr_url) else {
            return json_err("体检二维码链接不能为空");
        };
        let Some(rep) = c_str_opt(report_json) else {
            return json_err("移动端体检报告不能为空");
        };
        let langs = c_str_opt(languages_csv);
        core_coop_submit_phone_check(&url, &rep, langs.as_deref(), allow_untrusted)
    })
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn claude_shield_mobile_free_string(ptr: *mut c_char) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if !ptr.is_null() {
            unsafe {
                let _ = CString::from_raw(ptr);
            }
        }
    }));
}

#[cfg(test)]
#[path = "ffi_tests.rs"]
mod tests;
