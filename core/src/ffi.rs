use crate::aegis::{
    aegis_runtime, aegis_status, drain_inbox, handle_oauth_url, open_in_aegis, set_oauth_takeover,
    sync_verified_exit_lease_from_gate, sync_verified_exit_lease_from_telemetry,
};
use crate::aegis_install::mark_aegis_running;
use crate::autopilot::ensure_protection;
use crate::config::ShieldConfig;
use crate::detect::detect_environment;
use crate::gate_ipc::{ensure_gate_daemon_started, query_gate_status_brief, send_gate_control};
use crate::guard::{
    audit_local_defenses, hide_original_claude_app, kill_claude_sessions,
    spawn_hardened_claude_desktop, LaunchDesktopOutcome,
};
use crate::patrol::run_daily_patrol;
use crate::pf_guard::pf_guard_status;
use crate::probe::ProbePool;
use crate::profiles::{
    delete_profile, load_profiles, switch_active_profile, upsert_profile, ProfileUpsertInput,
};
use crate::purity::run_purity_audit;
use crate::worker::{should_flush_telemetry_cache, telemetry_cache_signature};
use crate::{build_telemetry_payload, evaluate_gate_with_probes};
use std::ffi::{c_char, CStr, CString};
use std::ptr;
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Instant;

enum EngineJob {
    Telemetry {
        light: bool,
        reset_pool: bool,
        skip_api: bool,
        reply: mpsc::SyncSender<Option<String>>,
    },
    Gate {
        reset_pool: bool,
        reply: mpsc::SyncSender<Option<String>>,
    },
    LaunchDesktop {
        skip_gate: bool,
        verified_ip: Option<String>,
        reply: mpsc::SyncSender<Option<String>>,
    },
    Purity {
        reply: mpsc::SyncSender<Option<String>>,
    },
    Patrol {
        notify: bool,
        auto_kill: bool,
        reply: mpsc::SyncSender<Option<String>>,
    },
    Detect {
        preferred_port: Option<u16>,
        reply: mpsc::SyncSender<Option<String>>,
    },
    ResetPool {
        reply: mpsc::SyncSender<bool>,
    },
    Shutdown,
}

struct FfiEngine {
    tx: Mutex<Option<tokio::sync::mpsc::UnboundedSender<EngineJob>>>,
}

impl FfiEngine {
    fn global() -> &'static Self {
        static ENGINE: OnceLock<FfiEngine> = OnceLock::new();
        ENGINE.get_or_init(|| Self {
            tx: Mutex::new(None),
        })
    }

    fn ensure_sender(&self) -> Option<tokio::sync::mpsc::UnboundedSender<EngineJob>> {
        let mut guard = self.tx.lock().ok()?;
        if let Some(ref sender) = *guard {
            if !sender.is_closed() {
                return Some(sender.clone());
            }
        }

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<EngineJob>();
        let spawn_ok = std::thread::Builder::new()
            .name("claude-shield-core-rt".to_string())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return;
                };
                rt.block_on(async move {
                    let initial_cfg = ShieldConfig::load();
                    let mut pool = ProbePool::new(&initial_cfg);
                    let mut last_cache_sig: Option<String> = None;
                    let mut last_cache_written: Option<Instant> = None;

                    while let Some(job) = rx.recv().await {
                        match job {
                            EngineJob::Telemetry {
                                light,
                                reset_pool,
                                skip_api,
                                reply,
                            } => {
                                let cfg = ShieldConfig::load_cached();
                                let cfg_for_def = cfg.clone();
                                let def_task = tokio::task::spawn_blocking(move || {
                                    audit_local_defenses(&cfg_for_def)
                                });
                                let net = if light {
                                    pool.probe_light_opts(&cfg, reset_pool, skip_api).await
                                } else {
                                    pool.probe_full(&cfg, reset_pool).await
                                };
                                let defenses = def_task
                                    .await
                                    .unwrap_or_else(|_| audit_local_defenses(&cfg));
                                let payload = build_telemetry_payload(&cfg, net, defenses);
                                let sig = telemetry_cache_signature(&payload);
                                let now = Instant::now();
                                let flush_cache = !light
                                    || should_flush_telemetry_cache(
                                        last_cache_sig.as_deref(),
                                        &sig,
                                        last_cache_written,
                                        now,
                                    );
                                let json = serde_json::to_string(&payload).ok();
                                if flush_cache {
                                    last_cache_sig = Some(sig);
                                    last_cache_written = Some(now);
                                }
                                let _ = reply.send(json);
                                tokio::task::spawn_blocking(move || {
                                    sync_verified_exit_lease_from_telemetry(&cfg, &payload);
                                    if flush_cache {
                                        cfg.write_cache_json("last_telemetry.json", &payload);
                                    }
                                });
                            }
                            EngineJob::Gate { reset_pool, reply } => {
                                let cfg = ShieldConfig::load_cached();
                                let t0 = Instant::now();
                                let (proxy, tun, edge) = pool.probe_gate(&cfg, reset_pool).await;
                                let elapsed_ms = t0.elapsed().as_millis() as u64;
                                let gate = evaluate_gate_with_probes(&cfg, proxy, tun, edge, elapsed_ms);
                                let _ = reply.send(serde_json::to_string(&gate).ok());
                                tokio::task::spawn_blocking(move || {
                                    sync_verified_exit_lease_from_gate(&cfg, &gate);
                                });
                            }
                            EngineJob::LaunchDesktop {
                                skip_gate,
                                verified_ip,
                                reply,
                            } => {
                                let cfg = ShieldConfig::load();
                                let mut approved_ip = verified_ip;
                                if !skip_gate {
                                    let t0 = Instant::now();
                                    let (proxy, tun, edge) = pool.probe_gate(&cfg, false).await;
                                    let elapsed_ms = t0.elapsed().as_millis() as u64;
                                    let gate =
                                        evaluate_gate_with_probes(&cfg, proxy, tun, edge, elapsed_ms);
                                    if !gate.ok {
                                        let out = LaunchDesktopOutcome {
                                            ok: false,
                                            already_running: false,
                                            pid: None,
                                            message: gate
                                                .error
                                                .unwrap_or_else(|| "出口 IP 校验未通过".into()),
                                        };
                                        let _ = reply.send(serde_json::to_string(&out).ok());
                                        continue;
                                    }
                                    if !gate.proxy_ip.is_empty() && gate.proxy_ip != "无法连通" {
                                        approved_ip = Some(gate.proxy_ip);
                                    }
                                }
                                tokio::task::spawn_blocking(move || {
                                    let out =
                                        spawn_hardened_claude_desktop(&cfg, approved_ip.as_deref());
                                    let _ = reply.send(serde_json::to_string(&out).ok());
                                });
                            }
                            // Independent long-running jobs spawn concurrently on the same single-threaded
                            // Tokio reactor so they NEVER head-of-line block Telemetry or Gate checks.
                            EngineJob::Purity { reply } => {
                                tokio::spawn(async move {
                                    let cfg = ShieldConfig::load();
                                    let report = run_purity_audit(&cfg).await;
                                    let _ = reply.send(serde_json::to_string(&report).ok());
                                });
                            }
                            EngineJob::Patrol {
                                notify,
                                auto_kill,
                                reply,
                            } => {
                                tokio::spawn(async move {
                                    let cfg = ShieldConfig::load();
                                    let report = run_daily_patrol(&cfg, notify, auto_kill).await;
                                    let _ = reply.send(serde_json::to_string(&report).ok());
                                });
                            }
                            EngineJob::Detect {
                                preferred_port,
                                reply,
                            } => {
                                tokio::spawn(async move {
                                    let cfg = ShieldConfig::load();
                                    let res = detect_environment(&cfg, preferred_port).await;
                                    let _ = reply.send(serde_json::to_string(&res).ok());
                                });
                            }
                            EngineJob::ResetPool { reply } => {
                                let cfg = ShieldConfig::load();
                                pool.reset(&cfg);
                                let _ = reply.send(true);
                            }
                            EngineJob::Shutdown => break,
                        }
                    }
                });
            })
            .is_ok();

        if !spawn_ok {
            return None;
        }
        *guard = Some(tx.clone());
        Some(tx)
    }

    fn shutdown(&self) {
        if let Ok(mut guard) = self.tx.lock() {
            if let Some(tx) = guard.take() {
                let _ = tx.send(EngineJob::Shutdown);
            }
        }
    }
}

fn into_raw_c_string(opt: Option<String>) -> *mut c_char {
    let Some(s) = opt else {
        return ptr::null_mut();
    };
    let sanitized = if s.as_bytes().contains(&0) {
        s.replace('\0', "")
    } else {
        s
    };
    CString::new(sanitized)
        .map(CString::into_raw)
        .unwrap_or(ptr::null_mut())
}

fn ffi_catch_ptr<F: FnOnce() -> *mut c_char>(f: F) -> *mut c_char {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(ptr::null_mut())
}

fn ffi_catch_bool<F: FnOnce() -> bool>(f: F) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(false)
}

fn ffi_catch_unit<F: FnOnce()>(f: F) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
}

fn send_engine_job_json(make_job: impl FnOnce(mpsc::SyncSender<Option<String>>) -> EngineJob) -> *mut c_char {
    let Some(tx) = FfiEngine::global().ensure_sender() else {
        return ptr::null_mut();
    };
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    if tx.send(make_job(reply_tx)).is_err() {
        return ptr::null_mut();
    }
    into_raw_c_string(reply_rx.recv().ok().flatten())
}

/// # Safety
/// `ptr` must be null or point to a valid NUL-terminated C string.
unsafe fn c_str_opt<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .ok()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Like `c_str_opt`, but preserves `Some("")` for non-null empty C strings so callers can
/// distinguish "leave field untouched" (`NULL`) from "explicitly clear binding" (`""`).
///
/// # Safety
/// `ptr` must be null or point to a valid NUL-terminated C string.
unsafe fn c_str_opt_allow_empty<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().ok().map(str::trim)
}

#[no_mangle]
pub extern "C" fn claude_shield_telemetry_json(
    light: bool,
    reset_pool: bool,
    skip_api: bool,
) -> *mut c_char {
    ffi_catch_ptr(|| {
        send_engine_job_json(|reply| EngineJob::Telemetry { light, reset_pool, skip_api, reply })
    })
}

/// Synchronous zero-fork local defense audit (< 1ms directly on caller's background thread).
#[no_mangle]
pub extern "C" fn claude_shield_defenses_json() -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        into_raw_c_string(serde_json::to_string(&audit_local_defenses(&cfg)).ok())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_gate_json(reset_pool: bool) -> *mut c_char {
    ffi_catch_ptr(|| send_engine_job_json(|reply| EngineJob::Gate { reset_pool, reply }))
}

#[no_mangle]
pub extern "C" fn claude_shield_purity_json() -> *mut c_char {
    ffi_catch_ptr(|| send_engine_job_json(|reply| EngineJob::Purity { reply }))
}

#[no_mangle]
pub extern "C" fn claude_shield_patrol_json(notify: bool, auto_kill: bool) -> *mut c_char {
    ffi_catch_ptr(|| send_engine_job_json(|reply| EngineJob::Patrol { notify, auto_kill, reply }))
}

#[no_mangle]
pub extern "C" fn claude_shield_detect_json(preferred_port: i32) -> *mut c_char {
    ffi_catch_ptr(|| {
        let port_opt = (1..=65535).contains(&preferred_port).then_some(preferred_port as u16);
        send_engine_job_json(|reply| EngineJob::Detect { preferred_port: port_opt, reply })
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_hide_original_json() -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        into_raw_c_string(serde_json::to_string(&hide_original_claude_app(&cfg)).ok())
    })
}

/// Launch or focus hardened Claude Desktop in-process.
///
/// # Safety
/// `verified_ip` must either be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_launch_desktop_json(
    skip_gate: bool,
    verified_ip: *const c_char,
) -> *mut c_char {
    ffi_catch_ptr(|| {
        let ip_opt = unsafe { c_str_opt(verified_ip) }.map(String::from);
        send_engine_job_json(|reply| EngineJob::LaunchDesktop { skip_gate, verified_ip: ip_opt, reply })
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_kill_claude_json(include_cli: bool) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        into_raw_c_string(serde_json::to_string(&kill_claude_sessions(&cfg, include_cli)).ok())
    })
}

/// Kill specific comma-separated PIDs using direct POSIX `kill(pid, SIGKILL)`.
///
/// # Safety
/// `csv_pids` must either be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_kill_pids_json(csv_pids: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let pids: Vec<String> = unsafe { c_str_opt(csv_pids) }
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        into_raw_c_string(Some(serde_json::json!({ "killed": crate::proc_audit::kill_live_claude_pids(&pids) }).to_string()))
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_reset_pool() -> bool {
    ffi_catch_bool(|| {
        let Some(tx) = FfiEngine::global().ensure_sender() else {
            return false;
        };
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        if tx.send(EngineJob::ResetPool { reply: reply_tx }).is_err() {
            return false;
        }
        reply_rx.recv().unwrap_or(false)
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_gate_daemon_status_json() -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        into_raw_c_string(serde_json::to_string(&query_gate_status_brief(&cfg)).ok())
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
            "status" => Ok(query_gate_status_brief(&cfg)),
            other => send_gate_control(&cfg, other, rsn),
        };
        match out {
            Ok(st) => into_raw_c_string(serde_json::to_string(&st).ok()),
            Err(_) => into_raw_c_string(serde_json::to_string(&query_gate_status_brief(&cfg)).ok()),
        }
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_pf_status_json() -> *mut c_char {
    ffi_catch_ptr(|| into_raw_c_string(serde_json::to_string(&pf_guard_status()).ok()))
}

/// Console snapshot of the single Aegis browser (installed / running / protected / identity).
#[no_mangle]
pub extern "C" fn claude_shield_aegis_status_json() -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        into_raw_c_string(serde_json::to_string(&aegis_status(&cfg)).ok())
    })
}

/// Open Aegis, optionally on `url` (fail-closed: refuses when the gate cannot be ensured).
///
/// # Safety
/// `url` must either be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_aegis_open_json(url: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        into_raw_c_string(serde_json::to_string(&open_in_aegis(&cfg, unsafe { c_str_opt(url) })).ok())
    })
}

/// Handle an intercepted Claude/Anthropic login or OAuth URL (shared by Desktop URL router & CLI).
///
/// # Safety
/// `url` must either be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_aegis_handle_oauth_json(url: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        into_raw_c_string(serde_json::to_string(&handle_oauth_url(&cfg, unsafe { c_str_opt(url) }.unwrap_or(""))).ok())
    })
}

/// Persist the single "Claude login opens in Aegis" switch and return the fresh status.
#[no_mangle]
pub extern "C" fn claude_shield_aegis_set_oauth_json(enabled: bool) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        let _ = set_oauth_takeover(&cfg, enabled);
        into_raw_c_string(serde_json::to_string(&aegis_status(&ShieldConfig::load())).ok())
    })
}

/// Runtime contract for the Aegis app itself (ensures the gate before any page loads).
#[no_mangle]
pub extern "C" fn claude_shield_aegis_runtime_json() -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        into_raw_c_string(serde_json::to_string(&aegis_runtime(&cfg)).ok())
    })
}

/// Drain URLs queued for Aegis (JSON array of validated http(s) strings).
#[no_mangle]
pub extern "C" fn claude_shield_aegis_drain_inbox_json() -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        into_raw_c_string(serde_json::to_string(&drain_inbox(&cfg)).ok())
    })
}

/// Record (or clear) the calling process as the running Aegis instance.
#[no_mangle]
pub extern "C" fn claude_shield_aegis_mark_running(running: bool) -> bool {
    ffi_catch_bool(|| mark_aegis_running(&ShieldConfig::load_cached(), running))
}

/// Autopilot: converge gate + Aegis to the protected state (no user-facing switches).
///
/// # Safety
/// `app_bundle` must either be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_ensure_protection_json(app_bundle: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        let bundle = unsafe { c_str_opt(app_bundle) }.map(std::path::Path::new);
        into_raw_c_string(serde_json::to_string(&ensure_protection(&cfg, bundle)).ok())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_profiles_json() -> *mut c_char {
    ffi_catch_ptr(|| into_raw_c_string(serde_json::to_string(&load_profiles(&ShieldConfig::load_cached())).ok()))
}

/// Create or update an isolated identity profile.
///
/// # Safety
/// All non-null pointers must be valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_profile_upsert_json(
    id: *const c_char,
    name: *const c_char,
    color: *const c_char,
    expected_ip: *const c_char,
    proxy_port: u16,
    target_tz: *const c_char,
    mihomo_group: *const c_char,
    mihomo_node: *const c_char,
) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        let input = ProfileUpsertInput {
            id: unsafe { c_str_opt(id) }.map(String::from),
            name: unsafe { c_str_opt(name) }.unwrap_or("").to_string(),
            color: unsafe { c_str_opt(color) }.unwrap_or("jade").to_string(),
            expected_ip: unsafe { c_str_opt(expected_ip) }.unwrap_or("").to_string(),
            proxy_port,
            target_tz: unsafe { c_str_opt(target_tz) }.unwrap_or("").to_string(),
            mihomo_group: unsafe { c_str_opt_allow_empty(mihomo_group) }.map(String::from),
            mihomo_node: unsafe { c_str_opt_allow_empty(mihomo_node) }.map(String::from),
        };
        if let Err(message) = crate::space_exit::guard_upsert(&cfg, input.id.as_deref(), &input.expected_ip) {
            let out = crate::profiles::ProfileActionOutcome { ok: false, message, store: load_profiles(&cfg) };
            return into_raw_c_string(serde_json::to_string(&out).ok());
        }
        into_raw_c_string(serde_json::to_string(&upsert_profile(&cfg, input)).ok())
    })
}

/// 身份空间 actions: `begin`(id) · `verify` · `rollback` · `inflight` · `verified` ·
/// `measure`(port, group, node, editing id). Blocking; call off the main thread.
///
/// # Safety
/// Every pointer must either be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_space_json(action: *const c_char, a: *const c_char, b: *const c_char, c: *const c_char, d: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        into_raw_c_string(crate::space_exit::dispatch(
            &cfg,
            unsafe { c_str_opt(action) }.unwrap_or(""),
            [unsafe { c_str_opt(a) }, unsafe { c_str_opt(b) }, unsafe { c_str_opt(c) }, unsafe { c_str_opt(d) }],
        ))
    })
}

/// Switch the active identity space across Claude Shield, CLI, Desktop and Aegis.
///
/// # Safety
/// `id` must either be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_profile_switch_json(id: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        into_raw_c_string(serde_json::to_string(&switch_active_profile(&cfg, unsafe { c_str_opt(id) }.unwrap_or(""))).ok())
    })
}

/// Delete a non-primary identity space and its isolated CLI home.
///
/// # Safety
/// `id` must either be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_profile_delete_json(id: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        into_raw_c_string(serde_json::to_string(&delete_profile(&cfg, unsafe { c_str_opt(id) }.unwrap_or(""))).ok())
    })
}

/// Protection timeline events with `ts >= since_ts` (local-only, category + count, no URLs/hosts).
#[no_mangle]
pub extern "C" fn claude_shield_events_json(since_ts: i64) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        crate::shield_events::flush(&cfg);
        into_raw_c_string(serde_json::to_string(&crate::shield_events::load_events(&cfg, since_ts)).ok())
    })
}

/// This week's protection counters (+ last week's total for the Monday notification).
#[no_mangle]
pub extern "C" fn claude_shield_events_weekly_summary_json() -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        crate::shield_events::flush(&cfg);
        into_raw_c_string(serde_json::to_string(&crate::shield_events::weekly_summary(&cfg)).ok())
    })
}

/// Open the one-time LAN phone-check page (new 128-bit token, random port, 5-minute window).
#[no_mangle]
pub extern "C" fn claude_shield_phone_check_start_json() -> *mut c_char {
    ffi_catch_ptr(|| into_raw_c_string(serde_json::to_string(&crate::phone_check::start(&ShieldConfig::load())).ok()))
}

/// Poll the phone check: waiting (with remaining seconds) → checking → done (result) / expired.
#[no_mangle]
pub extern "C" fn claude_shield_phone_check_status_json() -> *mut c_char {
    ffi_catch_ptr(|| into_raw_c_string(serde_json::to_string(&crate::phone_check::snapshot()).ok()))
}

/// Close the phone-check page immediately (sheet dismissed).
#[no_mangle]
pub extern "C" fn claude_shield_phone_check_stop() {
    ffi_catch_unit(crate::phone_check::stop);
}

/// One whitelisted request (GET/PUT, /proxies & /connections only) to the user's own mihomo
/// controller over its per-user Unix socket or loopback TCP. Never dials anything else.
///
/// # Safety
/// All pointers must be null or valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_mihomo_request_json(method: *const c_char, path: *const c_char, body: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        let out = crate::mihomo_ctl::request(
            &cfg,
            unsafe { c_str_opt(method) }.unwrap_or("GET"),
            unsafe { c_str_opt(path) }.unwrap_or("/"),
            unsafe { c_str_opt(body) },
        );
        into_raw_c_string(serde_json::to_string(&out).ok())
    })
}

/// Whether the user's own mihomo controller answers (discovers + caches it).
#[no_mangle]
pub extern "C" fn claude_shield_mihomo_available() -> bool {
    ffi_catch_bool(|| crate::mihomo_ctl::discover(&ShieldConfig::load_cached()).is_some())
}

/// Same-region node failover: decide (none / notify / switch) from mihomo candidates + signals.
///
/// # Safety
/// `input_json` must be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_node_switch_plan_json(input_json: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        let Some(input) = unsafe { c_str_opt(input_json) }
            .and_then(|s| serde_json::from_str::<crate::node_switch::PlanInput>(s).ok())
        else {
            return ptr::null_mut();
        };
        into_raw_c_string(serde_json::to_string(&crate::node_switch::plan(&cfg, &input)).ok())
    })
}

/// Pause the gate and record the attempt before Swift selects the new node (fail closed).
///
/// # Safety
/// All pointers must be null or valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_node_switch_begin_json(group: *const c_char, from: *const c_char, to: *const c_char, country: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        let s = |p| unsafe { c_str_opt(p) }.unwrap_or("");
        into_raw_c_string(serde_json::to_string(&crate::node_switch_exec::begin(&cfg, s(group), s(from), s(to), s(country))).ok())
    })
}

/// Verify the new exit (three points, same country), rebind the identity and reopen.
#[no_mangle]
pub extern "C" fn claude_shield_node_switch_complete_json() -> *mut c_char {
    ffi_catch_ptr(|| into_raw_c_string(serde_json::to_string(&crate::node_switch_exec::complete(&ShieldConfig::load())).ok()))
}

/// After a failed switch or a crash mid-switch: verify the bound exit, reopen or hand to the radar.
#[no_mangle]
pub extern "C" fn claude_shield_node_switch_restore_json() -> *mut c_char {
    ffi_catch_ptr(|| into_raw_c_string(serde_json::to_string(&crate::node_switch_exec::restore(&ShieldConfig::load())).ok()))
}

/// In-flight switch marker (JSON object) or `null`.
#[no_mangle]
pub extern "C" fn claude_shield_node_switch_inflight_json() -> *mut c_char {
    ffi_catch_ptr(|| into_raw_c_string(serde_json::to_string(&crate::node_switch_exec::load_inflight(&ShieldConfig::load())).ok()))
}

/// Remember a node's purity after a COMPLETE audit (ranking input for same-region failover).
///
/// # Safety
/// All pointers must be null or valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_node_reputation_record(node: *const c_char, exit_ip: *const c_char, country: *const c_char, score: u8) -> bool {
    ffi_catch_bool(|| {
        let cfg = ShieldConfig::load_cached();
        let s = |p| unsafe { c_str_opt(p) }.unwrap_or("").to_string();
        crate::node_reputation::record(&cfg, crate::node_reputation::NodeReputation { node_name: s(node), exit_ip: s(exit_ip), country: s(country).to_ascii_uppercase(), score, ts: crate::shield_events::now_ts() })
    })
}

/// Space Purify FFI dispatcher: `scan` · `exec` · `webkit_queue`. Blocking; call off main thread.
/// # Safety
/// Every pointer must be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_purify_json(action: *const c_char, a: *const c_char, b: *const c_char, c: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        into_raw_c_string(crate::space_purify_exec::dispatch_ffi(&cfg, unsafe { c_str_opt(action) }.unwrap_or(""), [unsafe { c_str_opt(a) }, unsafe { c_str_opt(b) }, unsafe { c_str_opt(c) }]))
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_shutdown() {
    ffi_catch_unit(|| FfiEngine::global().shutdown());
}

/// Free a UTF-8 JSON string returned by any `claude_shield_*_json` FFI function.
///
/// # Safety
/// `ptr` must either be null or a pointer previously returned by this library and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(unsafe { CString::from_raw(ptr) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    #[test]
    fn ffi_defenses_roundtrip_returns_valid_json_and_frees_cleanly() {
        let raw = claude_shield_defenses_json();
        assert!(!raw.is_null());
        let json = unsafe { CStr::from_ptr(raw) }.to_str().expect("valid utf8").to_string();
        unsafe { claude_shield_free_string(raw) };
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert!(parsed.get("oauth_locked").is_some());
        assert!(parsed.get("desktop_proxy_bound").is_some());
        assert!(parsed.get("desktop_bypass_locked").is_some());
        assert!(parsed.get("active_cli_pids").is_some());
    }

    #[test]
    fn ffi_helpers_preserve_empty_strings_for_clearing_and_contain_panics() {
        let empty = CString::new("").expect("empty");
        let spaces = CString::new("  ").expect("spaces");
        let val = CString::new(" US-01 ").expect("val");
        unsafe {
            assert_eq!(c_str_opt(ptr::null()), None);
            assert_eq!(c_str_opt(empty.as_ptr()), None);
            assert_eq!(c_str_opt_allow_empty(ptr::null()), None);
            assert_eq!(c_str_opt_allow_empty(empty.as_ptr()), Some(""));
            assert_eq!(c_str_opt_allow_empty(spaces.as_ptr()), Some(""));
            assert_eq!(c_str_opt_allow_empty(val.as_ptr()), Some("US-01"));
        }
        assert!(ffi_catch_ptr(|| panic!("boom")).is_null());
        assert!(!ffi_catch_bool(|| panic!("boom")));
    }
}
