//! Android JNI bindings for `com.claudeshield.mobile.core.NativeCoreBridge`.
//! Delegates strictly to the shared internal Rust helpers with `std::panic::catch_unwind`.

use crate::{
    core_audit, core_clash_profile, core_coop_export_space_qr, core_coop_parse_qr,
    core_coop_submit_phone_check, core_events, core_events_summary, core_gate_open_verified,
    core_gate_rebind, core_gate_set_mode, core_gate_start, core_gate_status, core_gate_stop,
    core_init, core_quick_gate_check, core_rules_generate, core_rules_list, core_space_delete,
    core_space_purify_rotate, core_space_switch, core_space_upsert, core_spaces_list, core_version,
    json_err,
};
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jlong, jstring, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;
use std::ptr;

fn opt_str(env: &mut JNIEnv, s: JString) -> Option<String> {
    if s.is_null() {
        return None;
    }
    env.get_string(&s)
        .ok()
        .map(|js| js.to_string_lossy().into_owned())
        .filter(|v| !v.is_empty())
}

fn to_jstring(env: &mut JNIEnv, s: String) -> jstring {
    env.new_string(s)
        .map(|js| js.into_raw())
        .unwrap_or(ptr::null_mut())
}

fn guard_jstring(env: &mut JNIEnv, f: impl FnOnce(&mut JNIEnv) -> String) -> jstring {
    let out = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(env))) {
        Ok(s) => s,
        Err(_) => json_err("JNI 核心调用发生内部异常（已安全拦截）"),
    };
    to_jstring(env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeInit(
    mut env: JNIEnv,
    _class: JClass,
    data_dir: JString,
) -> jboolean {
    let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        opt_str(&mut env, data_dir)
            .map(|d| core_init(&d))
            .unwrap_or(false)
    }))
    .unwrap_or(false);
    if ok {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeVersion(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    guard_jstring(&mut env, |_| core_version())
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeGateStart(
    mut env: JNIEnv,
    _class: JClass,
    space_id: JString,
    upstream_json: JString,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let sp = opt_str(e, space_id);
        let up = opt_str(e, upstream_json);
        core_gate_start(sp.as_deref(), up.as_deref())
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeGateStatusJson(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    guard_jstring(&mut env, |_| core_gate_status())
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeGateSetModeJson(
    mut env: JNIEnv,
    _class: JClass,
    mode: JString,
    reason: JString,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let Some(m) = opt_str(e, mode) else {
            return json_err("闸门模式不能为空");
        };
        let r = opt_str(e, reason);
        core_gate_set_mode(&m, r.as_deref())
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeGateOpenVerifiedJson(
    mut env: JNIEnv,
    _class: JClass,
    space_id: JString,
    expected_generation: jlong,
    reason: JString,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let Some(sp) = opt_str(e, space_id) else {
            return json_err("空间 ID 不能为空");
        };
        if expected_generation <= 0 {
            return json_err("闸门世代号无效");
        }
        let r = opt_str(e, reason);
        core_gate_open_verified(&sp, expected_generation as u64, r.as_deref())
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeGateRebindJson(
    mut env: JNIEnv,
    _class: JClass,
    space_id: JString,
    upstream_json: JString,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let sp = opt_str(e, space_id).unwrap_or_else(|| "primary".to_string());
        let up = opt_str(e, upstream_json);
        core_gate_rebind(&sp, up.as_deref())
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeGateStop(
    _env: JNIEnv,
    _class: JClass,
) -> jboolean {
    let ok =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(core_gate_stop)).unwrap_or(false);
    if ok {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeAuditJson(
    mut env: JNIEnv,
    _class: JClass,
    expected_ip: JString,
    device_tz: JString,
    upstream_json: JString,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let exp = opt_str(e, expected_ip);
        let tz = opt_str(e, device_tz);
        let up = opt_str(e, upstream_json);
        core_audit(exp.as_deref(), tz.as_deref(), up.as_deref())
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeQuickGateCheckJson(
    mut env: JNIEnv,
    _class: JClass,
    expected_ip: JString,
    upstream_json: JString,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let exp = opt_str(e, expected_ip);
        let up = opt_str(e, upstream_json);
        core_quick_gate_check(exp.as_deref(), up.as_deref())
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeRulesGenerateJson(
    mut env: JNIEnv,
    _class: JClass,
    client_id: JString,
    proxy_group: JString,
    block_telemetry: jboolean,
    block_ipv6: jboolean,
    block_quic: jboolean,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let cid = opt_str(e, client_id).unwrap_or_default();
        let pg = opt_str(e, proxy_group);
        core_rules_generate(
            &cid,
            pg.as_deref(),
            block_telemetry != JNI_FALSE,
            block_ipv6 != JNI_FALSE,
            block_quic != JNI_FALSE,
        )
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeClashProfileJson(
    mut env: JNIEnv,
    _class: JClass,
    subscription_url: JString,
    block_telemetry: jboolean,
    block_ipv6: jboolean,
    block_quic: jboolean,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let url = opt_str(e, subscription_url).unwrap_or_default();
        core_clash_profile(
            &url,
            block_telemetry != JNI_FALSE,
            block_ipv6 != JNI_FALSE,
            block_quic != JNI_FALSE,
        )
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeRulesListJson(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    guard_jstring(&mut env, |_| core_rules_list())
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeSpacesJson(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    guard_jstring(&mut env, |_| core_spaces_list())
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeSpaceUpsertJson(
    mut env: JNIEnv,
    _class: JClass,
    payload_json: JString,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let Some(p) = opt_str(e, payload_json) else {
            return json_err("空间参数不能为空");
        };
        core_space_upsert(&p)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeSpaceSwitchJson(
    mut env: JNIEnv,
    _class: JClass,
    space_id: JString,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let Some(id) = opt_str(e, space_id) else {
            return json_err("空间 ID 不能为空");
        };
        core_space_switch(&id)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeSpacePurifyRotateJson(
    mut env: JNIEnv,
    _class: JClass,
    space_id: JString,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let Some(id) = opt_str(e, space_id) else {
            return json_err("空间 ID 不能为空");
        };
        core_space_purify_rotate(&id)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeSpaceDeleteJson(
    mut env: JNIEnv,
    _class: JClass,
    space_id: JString,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let Some(id) = opt_str(e, space_id) else {
            return json_err("空间 ID 不能为空");
        };
        core_space_delete(&id)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeEventsJson(
    mut env: JNIEnv,
    _class: JClass,
    since_ts: jlong,
) -> jstring {
    guard_jstring(&mut env, |_| core_events(since_ts))
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeEventsSummaryJson(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    guard_jstring(&mut env, |_| core_events_summary())
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeCoopParseQrJson(
    mut env: JNIEnv,
    _class: JClass,
    qr_text: JString,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let Some(q) = opt_str(e, qr_text) else {
            return json_err("二维码内容不能为空");
        };
        core_coop_parse_qr(&q)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeCoopExportSpaceQrJson(
    mut env: JNIEnv,
    _class: JClass,
    space_id: JString,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let Some(id) = opt_str(e, space_id) else {
            return json_err("空间 ID 不能为空");
        };
        core_coop_export_space_qr(&id)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudeshield_mobile_core_NativeCoreBridge_nativeCoopSubmitPhoneCheckJson(
    mut env: JNIEnv,
    _class: JClass,
    qr_url: JString,
    report_json: JString,
    languages_csv: JString,
    allow_untrusted: jboolean,
) -> jstring {
    guard_jstring(&mut env, |e| {
        let Some(url) = opt_str(e, qr_url) else {
            return json_err("体检二维码链接不能为空");
        };
        let Some(rep) = opt_str(e, report_json) else {
            return json_err("移动端体检报告不能为空");
        };
        let langs = opt_str(e, languages_csv);
        core_coop_submit_phone_check(&url, &rep, langs.as_deref(), allow_untrusted != JNI_FALSE)
    })
}
