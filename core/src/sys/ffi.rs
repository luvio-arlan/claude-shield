use crate::aegis::{
    aegis_runtime, aegis_status, drain_profile_inbox, handle_oauth_url, open_in_aegis, set_oauth_takeover,
};
use crate::exit_lease::{
    current_lease_epoch, current_unix_ms, is_timestamp_revoked,
    sync_verified_exit_lease_from_gate_at, sync_verified_exit_lease_from_telemetry_at,
};
use crate::aegis_install::mark_aegis_running;
use crate::autopilot::ensure_protection;
use crate::config::ShieldConfig;
use crate::detect::detect_environment;
use crate::guard::{audit_local_defenses, hide_original_claude_app, kill_claude_sessions, LaunchDesktopOutcome};
use crate::patrol::run_daily_patrol;
use crate::pf_guard::pf_guard_status;
use crate::probe::{ProbePool, ProbePreempt};
use crate::profiles::{delete_profile, load_profiles, upsert_profile_guarded, ProfileUpsertInput};
use crate::purity::run_purity_audit;
use crate::worker::{should_flush_telemetry_cache, telemetry_cache_signature};
use crate::{build_telemetry_payload, verify_gate};
use std::ffi::{c_char, CStr, CString};
use std::ptr;
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

enum EngineJob {
    Telemetry {
        light: bool,
        reset_pool: bool,
        skip_api: bool,
        /// `ProbePreempt::mark` at enqueue time: a later urgent check supersedes this routine tick.
        mark: u64,
        reply: mpsc::SyncSender<Option<String>>,
    },
    Gate {
        reset_pool: bool,
        reply: mpsc::SyncSender<Option<String>>,
    },
    LaunchDesktop {
        request: DesktopRequest,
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
    Shutdown,
}

const ENGINE_QUEUE_CAP: usize = 64;
const ENGINE_REPLY_TIMEOUT: Duration = Duration::from_secs(60);

#[allow(clippy::too_many_arguments)]
async fn handle_telemetry_job(
    pool: &mut ProbePool, preempt: &Arc<ProbePreempt>,
    last_cache_sig: &mut Option<String>, last_cache_written: &mut Option<Instant>,
    light: bool, reset_pool: bool, skip_api: bool, mark: u64,
    reply: mpsc::SyncSender<Option<String>>,
) {
    let cfg = ShieldConfig::load_cached();
    let (observed_ms, lease_epoch) = (current_unix_ms(), current_lease_epoch());
    let cfg_for_def = cfg.clone();
    let def_task = tokio::task::spawn_blocking(move || audit_local_defenses(&cfg_for_def));
    let net = pool.telemetry_preemptible(&cfg, reset_pool, !light, skip_api, preempt, mark).await;
    let Some(net) = net else {
        let _ = reply.send(Some("{\"superseded\":true}".to_string()));
        return;
    };
    let defenses = def_task.await.unwrap_or_else(|_| audit_local_defenses(&cfg));
    if preempt.mark() != mark {
        let _ = reply.send(Some("{\"superseded\":true}".to_string()));
        return;
    }
    let payload = build_telemetry_payload(&cfg, net, defenses);
    let (sig, now) = (telemetry_cache_signature(&payload), Instant::now());
    let flush_cache = !light
        || should_flush_telemetry_cache(last_cache_sig.as_deref(), &sig, *last_cache_written, now);
    let json = serde_json::to_string(&payload).ok();
    if flush_cache {
        *last_cache_sig = Some(sig);
        *last_cache_written = Some(now);
    }
    let _ = reply.send(json);
    tokio::task::spawn_blocking(move || {
        sync_verified_exit_lease_from_telemetry_at(&cfg, &payload, observed_ms, Some(lease_epoch));
        if flush_cache && !is_timestamp_revoked(&cfg, observed_ms) {
            cfg.write_cache_json("last_telemetry.json", &payload);
        }
    });
}

struct DesktopRequest {
    verified_ip: String,
    profile_id: String,
    proxy_port: u16,
    queued: Instant,
}

async fn handle_launch_desktop_job(
    pool: &mut ProbePool, request: DesktopRequest, reply: mpsc::SyncSender<Option<String>>,
) {
    let cfg = ShieldConfig::load();
    let fail = |message: &str| {
        let _ = reply.send(serde_json::to_string(&LaunchDesktopOutcome::failed(message)).ok());
    };
    if request.queued.elapsed() >= ENGINE_REPLY_TIMEOUT || !cfg.is_ip_configured()
        || cfg.expected_ip != request.verified_ip || cfg.proxy_port != request.proxy_port
    {
        return fail("启动请求已过期或出口已改变，请重新检测。");
    }
    if !cfg.gate_enabled || crate::exit_lease::check_verified_exit_lease(&cfg).is_none() {
        let (observed_ms, lease_epoch) = (current_unix_ms(), current_lease_epoch());
        pool.reset(&cfg);
        let gate = verify_gate(&cfg).await;
        let ok = gate.ok && gate.proxy_ip == request.verified_ip;
        let error = gate.error.clone();
        let cfg_lease = cfg.clone();
        tokio::task::spawn_blocking(move || {
            sync_verified_exit_lease_from_gate_at(&cfg_lease, &gate, observed_ms, Some(lease_epoch));
        });
        if !ok { return fail(error.as_deref().unwrap_or("出口 IP 校验未通过")); }
    }
    tokio::task::spawn_blocking(move || {
        if request.queued.elapsed() >= ENGINE_REPLY_TIMEOUT { return; }
        #[cfg(unix)]
        let out = crate::guard::launch_desktop_for_space(&cfg, Some(&request.verified_ip), Some(&request.profile_id), || {
            request.queued.elapsed() + Duration::from_secs(1) < ENGINE_REPLY_TIMEOUT
                && !FfiEngine::global().stopping.load(std::sync::atomic::Ordering::Acquire)
        });
        #[cfg(windows)]
        let out = crate::guard::spawn_hardened_claude_desktop(&cfg, Some(&request.verified_ip));
        let _ = reply.send(serde_json::to_string(&out).ok());
    });
}

struct FfiEngine {
    tx: Mutex<Option<(tokio::sync::mpsc::Sender<EngineJob>, std::thread::JoinHandle<()>)>>,
    preempt: Arc<ProbePreempt>,
    route_preempt: Arc<ProbePreempt>,
    stopping: std::sync::atomic::AtomicBool,
}

impl FfiEngine {
    fn global() -> &'static Self {
        static ENGINE: OnceLock<FfiEngine> = OnceLock::new();
        ENGINE.get_or_init(|| Self {
            tx: Mutex::new(None),
            preempt: Arc::new(ProbePreempt::default()),
            route_preempt: Arc::new(ProbePreempt::default()),
            stopping: std::sync::atomic::AtomicBool::new(false),
        })
    }

    fn ensure_sender(&self) -> Option<tokio::sync::mpsc::Sender<EngineJob>> {
        let mut guard = self.tx.lock().ok()?;
        if self.stopping.load(std::sync::atomic::Ordering::Acquire) { return None; }
        if let Some((ref sender, _)) = *guard {
            if !sender.is_closed() {
                return Some(sender.clone());
            }
        }

        let (tx, mut rx) = tokio::sync::mpsc::channel::<EngineJob>(ENGINE_QUEUE_CAP);
        let preempt = Arc::clone(&self.preempt);
        let route_preempt = Arc::clone(&self.route_preempt);
        let handle = std::thread::Builder::new()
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
                            EngineJob::Telemetry { light, reset_pool, skip_api, mark, reply } => {
                                let cancel = if light && !reset_pool { &preempt } else { &route_preempt };
                                handle_telemetry_job(&mut pool, cancel, &mut last_cache_sig, &mut last_cache_written, light, reset_pool, skip_api, mark, reply).await;
                            }
                            EngineJob::Gate { reset_pool, reply } => {
                                let cfg = ShieldConfig::load_cached();
                                let observed_ms = current_unix_ms();
                                let lease_epoch = current_lease_epoch();
                                if reset_pool { pool.reset(&cfg); }
                                let gate = verify_gate(&cfg).await;
                                let _ = reply.send(serde_json::to_string(&gate).ok());
                                tokio::task::spawn_blocking(move || {
                                    sync_verified_exit_lease_from_gate_at(&cfg, &gate, observed_ms, Some(lease_epoch));
                                });
                            }
                            EngineJob::LaunchDesktop { request, reply } => {
                                handle_launch_desktop_job(&mut pool, request, reply).await;
                            }
                            EngineJob::Purity { reply } => {
                                tokio::spawn(async move {
                                    let cfg = ShieldConfig::load();
                                    let report = run_purity_audit(&cfg).await;
                                    let _ = reply.send(serde_json::to_string(&report).ok());
                                });
                            }
                            EngineJob::Patrol { notify, auto_kill, reply } => {
                                tokio::spawn(async move {
                                    let cfg = ShieldConfig::load();
                                    let report = run_daily_patrol(&cfg, notify, auto_kill).await;
                                    let _ = reply.send(serde_json::to_string(&report).ok());
                                });
                            }
                            EngineJob::Detect { preferred_port, reply } => {
                                tokio::spawn(async move {
                                    let cfg = ShieldConfig::load();
                                    let res = detect_environment(&cfg, preferred_port).await;
                                    let _ = reply.send(serde_json::to_string(&res).ok());
                                });
                            }
                            EngineJob::Shutdown => break,
                        }
                    }
                });
            })
            .ok()?;

        *guard = Some((tx.clone(), handle));
        Some(tx)
    }

    fn shutdown(&self) {
        self.stopping.store(true, std::sync::atomic::Ordering::Release);
        self.preempt.fire();
        self.route_preempt.fire();
        let taken = self.tx.lock().ok().and_then(|mut g| g.take());
        if let Some((tx, handle)) = taken {
            let _ = tx.try_send(EngineJob::Shutdown);
            drop(tx);
            // AppKit calls this while terminating. A stalled network probe must not block quit.
            let deadline = Instant::now() + Duration::from_millis(750);
            while !handle.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            if handle.is_finished() { let _ = handle.join(); }
        }
    }
}

pub(crate) fn into_raw_c_string(opt: Option<String>) -> *mut c_char {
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

pub(crate) fn ffi_catch_ptr<F: FnOnce() -> *mut c_char>(f: F) -> *mut c_char {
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
    if tx.try_send(make_job(reply_tx)).is_err() {
        return ptr::null_mut();
    }
    into_raw_c_string(reply_rx.recv_timeout(ENGINE_REPLY_TIMEOUT).ok().flatten())
}

/// # Safety
/// `ptr` must be null or point to a valid NUL-terminated C string.
pub(crate) unsafe fn c_str_opt<'a>(ptr: *const c_char) -> Option<&'a str> {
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
        let engine = FfiEngine::global();
        if reset_pool {
            engine.preempt.fire();
        }
        let mark = if light && !reset_pool { engine.preempt.mark() } else { engine.route_preempt.mark() };
        send_engine_job_json(|reply| EngineJob::Telemetry { light, reset_pool, skip_api, mark, reply })
    })
}

/// Called when Swift queues a replacement probe. Ordinary gate requests only
/// preempt background ticks, never a reset or manual recalibration.
#[no_mangle]
pub extern "C" fn claude_shield_preempt_probes() {
    ffi_catch_unit(|| {
        let engine = FfiEngine::global();
        engine.preempt.fire();
        engine.route_preempt.fire();
    });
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
    ffi_catch_ptr(|| {
        FfiEngine::global().preempt.fire();
        send_engine_job_json(|reply| EngineJob::Gate { reset_pool, reply })
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_purity_json() -> *mut c_char {
    ffi_catch_ptr(|| send_engine_job_json(|reply| EngineJob::Purity { reply }))
}

#[no_mangle]
pub extern "C" fn claude_shield_patrol_json(notify: bool, auto_kill: bool) -> *mut c_char {
    ffi_catch_ptr(|| send_engine_job_json(|reply| EngineJob::Patrol { notify, auto_kill, reply }))
}

/// -1 requests automatic detection; 0 explicitly selects the macOS system VPN.
#[no_mangle]
pub extern "C" fn claude_shield_detect_json(preferred_port: i32) -> *mut c_char {
    ffi_catch_ptr(|| {
        let port_opt = match preferred_port {
            -1 => None,
            0 if cfg!(target_os = "macos") => Some(0),
            1..=65535 => Some(preferred_port as u16),
            _ => return ptr::null_mut(),
        };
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
/// Both pointers must be null or point to valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_launch_desktop_json(
    verified_ip: *const c_char, profile_id: *const c_char, proxy_port: u16,
) -> *mut c_char {
    ffi_catch_ptr(|| {
        let (Some(ip), Some(id)) = (unsafe { c_str_opt(verified_ip) }, unsafe { c_str_opt(profile_id) }) else {
            return into_raw_c_string(serde_json::to_string(&LaunchDesktopOutcome::failed("请先核验当前空间和出口。")).ok());
        };
        let request = DesktopRequest {
            verified_ip: ip.to_owned(), profile_id: id.to_owned(), proxy_port, queued: Instant::now(),
        };
        FfiEngine::global().preempt.fire();
        send_engine_job_json(|reply| EngineJob::LaunchDesktop { request, reply })
    })
}

/// Record a launch only after AppKit has confirmed readiness for this PID and bundle.
/// # Safety
/// The strings must be null or valid NUL-terminated UTF-8 strings.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_desktop_ready(pid: i32, ip: *const c_char, id: *const c_char, port: u16) -> bool {
    ffi_catch_bool(|| {
        #[cfg(unix)]
        {
            let (Some(ip), Some(id)) = (unsafe { c_str_opt(ip) }, unsafe { c_str_opt(id) }) else { return false };
            let cfg = ShieldConfig::load();
            if pid <= 1 || port != cfg.proxy_port { return false; }
            let Ok(_route) = crate::space_switch::acquire_route_op_lock(&cfg) else { return false };
            let Ok((_lock, profile)) = crate::profiles::verified_launch_profile(&cfg, Some(ip)) else { return false };
            if profile.id != id || (cfg.gate_enabled && crate::gate_ipc::query_gate_status_brief(&cfg).desktop_launch_port(&cfg) != Ok(cfg.gate_port)) {
                return false;
            }
            let dir = crate::profiles::desktop_user_data_dir(&cfg, &profile);
            let audit = crate::proc_audit::inspect_desktop(cfg.client_proxy_port());
            if audit.desktop_pids != [pid.to_string()] || !audit.desktop_proxy_bound || !audit.desktop_bypass_locked
                || !audit.desktop_quic_disabled || !audit.desktop_webrtc_locked
                || !crate::proc_audit::desktop_pid_matches_space(pid, dir.as_deref(), &cfg.target_tz) { return false; }
            let _ = crate::fs_atomic::write_atomic(&cfg.config_dir.join("last_launch_ip"), format!("{ip}\n").as_bytes(), 0o600);
            true
        }
        #[cfg(windows)]
        { let _ = (pid, ip, id, port); false }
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
pub extern "C" fn claude_shield_pf_status_json() -> *mut c_char {
    ffi_catch_ptr(|| into_raw_c_string(serde_json::to_string(&pf_guard_status()).ok()))
}

#[no_mangle]
pub extern "C" fn claude_shield_aegis_status_json() -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        into_raw_c_string(serde_json::to_string(&aegis_status(&cfg)).ok())
    })
}

/// # Safety
/// `url` must either be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_aegis_open_json(url: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        into_raw_c_string(serde_json::to_string(&open_in_aegis(&cfg, unsafe { c_str_opt(url) })).ok())
    })
}

/// # Safety
/// `url` must either be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_aegis_handle_oauth_json(url: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        into_raw_c_string(serde_json::to_string(&handle_oauth_url(&cfg, unsafe { c_str_opt(url) }.unwrap_or(""))).ok())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_aegis_set_oauth_json(enabled: bool) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        let _ = set_oauth_takeover(&cfg, enabled);
        into_raw_c_string(serde_json::to_string(&aegis_status(&ShieldConfig::load())).ok())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_aegis_runtime_json() -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        into_raw_c_string(serde_json::to_string(&aegis_runtime(&cfg)).ok())
    })
}

/// # Safety
/// Both arguments must be null or valid NUL-terminated UTF-8 strings.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_aegis_drain_profile_inbox_json(profile: *const c_char, store: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let (Some(id), Some(uuid)) = (unsafe { c_str_opt(profile) }, unsafe { c_str_opt(store) }) else { return ptr::null_mut() };
        let cfg = ShieldConfig::load_cached();
        into_raw_c_string(serde_json::to_string(&drain_profile_inbox(&cfg, id, uuid)).ok())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_aegis_mark_running(running: bool) -> bool {
    ffi_catch_bool(|| mark_aegis_running(&ShieldConfig::load_cached(), running))
}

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
    ffi_catch_ptr(|| {
        let profiles = crate::profiles::load_profiles_strict(&ShieldConfig::load_cached()).ok();
        into_raw_c_string(profiles.and_then(|p| serde_json::to_string(&p).ok()))
    })
}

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
        into_raw_c_string(serde_json::to_string(&upsert_profile_guarded(&cfg, input)).ok())
    })
}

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

/// # Safety
/// `id` must either be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_profile_delete_json(id: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load();
        into_raw_c_string(serde_json::to_string(&delete_profile(&cfg, unsafe { c_str_opt(id) }.unwrap_or(""))).ok())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_events_json(since_ts: i64) -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        crate::shield_events::flush(&cfg);
        into_raw_c_string(serde_json::to_string(&crate::shield_events::load_events(&cfg, since_ts)).ok())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_events_weekly_summary_json() -> *mut c_char {
    ffi_catch_ptr(|| {
        let cfg = ShieldConfig::load_cached();
        crate::shield_events::flush(&cfg);
        into_raw_c_string(serde_json::to_string(&crate::shield_events::weekly_summary(&cfg)).ok())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_phone_check_start_json() -> *mut c_char {
    ffi_catch_ptr(|| into_raw_c_string(serde_json::to_string(&crate::phone_check::start(&ShieldConfig::load())).ok()))
}

#[no_mangle]
pub extern "C" fn claude_shield_phone_check_status_json() -> *mut c_char {
    ffi_catch_ptr(|| into_raw_c_string(serde_json::to_string(&crate::phone_check::snapshot()).ok()))
}

#[no_mangle]
pub extern "C" fn claude_shield_phone_check_stop() {
    ffi_catch_unit(crate::phone_check::stop);
}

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

#[no_mangle]
pub extern "C" fn claude_shield_mihomo_selections_json() -> *mut c_char {
    ffi_catch_ptr(|| into_raw_c_string(crate::mihomo_ctl::selected_nodes(&ShieldConfig::load_cached()).and_then(|nodes| serde_json::to_string(&nodes).ok())))
}

#[no_mangle]
pub extern "C" fn claude_shield_mihomo_available() -> bool {
    ffi_catch_bool(|| crate::mihomo_ctl::discover(&ShieldConfig::load_cached()).is_some())
}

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

/// # Safety
/// `input` must be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_node_switch_run_json(input: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let Some(req) = unsafe { c_str_opt(input) }.and_then(|s| serde_json::from_str(s).ok()) else { return ptr::null_mut(); };
        into_raw_c_string(serde_json::to_string(&crate::node_switch_exec::run(&ShieldConfig::load(), req)).ok())
    })
}

/// # Safety
/// `input` must be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_reconnect_bound_json(input: *const c_char) -> *mut c_char {
    ffi_catch_ptr(|| {
        let Some(profile) = unsafe { c_str_opt(input) }.and_then(|s| serde_json::from_str(s).ok()) else { return ptr::null_mut(); };
        into_raw_c_string(serde_json::to_string(&crate::node_switch_exec::reconnect(&ShieldConfig::load(), profile)).ok())
    })
}

#[no_mangle]
pub extern "C" fn claude_shield_node_switch_restore_json() -> *mut c_char {
    ffi_catch_ptr(|| into_raw_c_string(serde_json::to_string(&crate::node_switch_exec::restore(&ShieldConfig::load())).ok()))
}

#[no_mangle]
pub extern "C" fn claude_shield_node_switch_inflight_json() -> *mut c_char {
    ffi_catch_ptr(|| into_raw_c_string(serde_json::to_string(&crate::node_switch_exec::load_inflight(&ShieldConfig::load())).ok()))
}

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

/// # Safety
/// `ptr` must either be null or a pointer previously returned by this library and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn claude_shield_free_string(ptr: *mut c_char) {
    if !ptr.is_null() { drop(unsafe { CString::from_raw(ptr) }); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    #[test]
    fn ffi_launch_needs_the_verified_identity() {
        let ip = c"192.0.2.1";
        let profile = c"primary";
        for (ip, id) in [(ip.as_ptr(), ptr::null()), (ptr::null(), profile.as_ptr())] {
            let raw = unsafe { claude_shield_launch_desktop_json(ip, id, 0) };
            assert!(!raw.is_null());
            let out: LaunchDesktopOutcome = serde_json::from_slice(unsafe { CStr::from_ptr(raw) }.to_bytes()).unwrap();
            unsafe { claude_shield_free_string(raw) };
            assert!(!out.ok && out.pid.is_none());
        }
    }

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
