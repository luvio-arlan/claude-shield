#[cfg(test)]
use super::*;
use std::ffi::CStr;

#[test]
fn ffi_launch_needs_the_verified_identity() {
    let ip = c"192.0.2.1";
    let profile = c"primary";
    for (ip, id) in [(ip.as_ptr(), ptr::null()), (ptr::null(), profile.as_ptr())] {
        let raw = unsafe { claude_shield_launch_desktop_json(ip, id, 0) };
        assert!(!raw.is_null());
        let out: LaunchDesktopOutcome =
            serde_json::from_slice(unsafe { CStr::from_ptr(raw) }.to_bytes()).unwrap();
        unsafe { claude_shield_free_string(raw) };
        assert!(!out.ok && out.pid.is_none());
    }
}

#[test]
fn ffi_defenses_roundtrip_returns_valid_json_and_frees_cleanly() {
    let raw = claude_shield_defenses_json();
    assert!(!raw.is_null());
    let json = unsafe { CStr::from_ptr(raw) }
        .to_str()
        .expect("valid utf8")
        .to_string();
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

#[test]
fn gate_reply_waits_for_lease_sync_without_blocking_the_runtime() {
    use crate::exit_lease::check_verified_exit_lease;
    use crate::probe::ChannelProbe;
    use std::fs;

    let home = std::env::temp_dir().join(format!("shield-gate-reply-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let home = crate::TestTempPath(home);
    let mut cfg = ShieldConfig::from_home(home.to_path_buf());
    cfg.expected_ip = "192.0.2.20".into();
    let good = ChannelProbe {
        ip: cfg.expected_ip.clone(),
        loc: Some("US".into()),
        reachable: true,
        ..ChannelProbe::unreachable()
    };
    let mut gate =
        crate::evaluate_gate_with_probes(&cfg, good.clone(), good.clone(), good.clone(), 42);
    gate.api_edge = Some(good);
    assert!(gate.ok);

    // Occupy the only blocking worker so a queued disk write cannot win a timing race.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    let _entered = runtime.enter();
    let (resume, blocked) = mpsc::channel::<()>();
    let (started, ready) = mpsc::channel();
    tokio::task::spawn_blocking(move || {
        started.send(()).unwrap();
        let _ = blocked.recv_timeout(Duration::from_secs(5));
    });
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    let observed = current_unix_ms() - 500;
    let epoch = current_lease_epoch();
    let submit = |result: &crate::GateJson| {
        let (tx, rx) = mpsc::sync_channel(1);
        finish_gate(cfg.clone(), result.clone(), observed, epoch, tx);
        rx
    };
    let receive = |rx: mpsc::Receiver<Option<String>>, result: &crate::GateJson| {
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            serde_json::to_string(result).ok()
        );
    };
    let reply = submit(&gate);
    assert_eq!(reply.try_recv(), Err(mpsc::TryRecvError::Empty));
    drop(resume);
    receive(reply, &gate);
    assert!(check_verified_exit_lease(&cfg).is_some());
    let path = cfg.config_dir.join("verified_exit_lease.json");
    let lease: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(lease["verified_at_unix_ms"], observed);

    let mut failed = gate.clone();
    failed.ok = false;
    receive(submit(&failed), &failed);
    assert!(check_verified_exit_lease(&cfg).is_none());
    // Even without the disk marker, the captured pre-cut epoch is stale.
    fs::remove_file(cfg.config_dir.join("verified_exit_lease.revoked")).unwrap();
    receive(submit(&gate), &gate);
    assert!(
        check_verified_exit_lease(&cfg).is_none(),
        "late probe revived a revoked lease"
    );
}
