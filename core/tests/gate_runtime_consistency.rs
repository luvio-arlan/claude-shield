//! Gate fail-closed invariants that need `GateRuntime` from many OS threads at once.

use claude_shield_core::config::ShieldConfig;
use claude_shield_core::proxy_gate::{GateMode, GateRuntime};
use std::fs;
use std::sync::{Arc, Barrier};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_cfg(tag: &str) -> (ShieldConfig, std::path::PathBuf) {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("claude-shield-gate-{}-{}-{}", tag, std::process::id(), nanos));
    fs::create_dir_all(&dir).expect("mkdir");
    let mut cfg = ShieldConfig::from_home(dir.clone());
    cfg.config_dir = dir.clone();
    (cfg, dir)
}

/// Racing `open` against `trip` must never leave the disk saying `open` while memory is closed
/// (a restart would then resurrect `Open` without a verified exit).
#[test]
fn concurrent_set_mode_keeps_persisted_state_identical_to_memory() {
    let (cfg, dir) = temp_cfg("race");
    let rt = GateRuntime::new_for_config(&cfg);
    for round in 0..12 {
        let barrier = Arc::new(Barrier::new(2));
        let spawn = |mode: GateMode, reason: Option<&'static str>| {
            let (rt, barrier) = (Arc::clone(&rt), Arc::clone(&barrier));
            std::thread::spawn(move || {
                barrier.wait();
                for _ in 0..12 {
                    rt.set_mode(mode, reason.map(String::from));
                }
            })
        };
        let a = spawn(GateMode::Open, None);
        let b = spawn(GateMode::TrippedDrift, Some("ip_drift"));
        a.join().expect("join open");
        b.join().expect("join trip");

        let in_memory = rt.status_brief().mode;
        let restored = GateRuntime::new_for_config(&cfg).status_brief().mode;
        assert_eq!(restored, in_memory, "round {round}: disk and memory disagree");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ipv6_expected_ip_is_canonicalised_on_load() {
    let (_, dir) = temp_cfg("v6");
    let cfg_dir = dir.join(".config/claude-guard");
    fs::create_dir_all(&cfg_dir).expect("mkdir");
    fs::write(cfg_dir.join("expected_ip"), "2606:4700:0:0::1111\n").expect("write");
    assert_eq!(ShieldConfig::from_home(dir.clone()).expected_ip, "2606:4700::1111");
    fs::write(cfg_dir.join("expected_ip"), "未配置").expect("write");
    assert!(!ShieldConfig::from_home(dir.clone()).is_ip_configured());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn shell_rc_symlink_and_mode_survive_setup_and_uninstall_blocks() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let (_, dir) = temp_cfg("rc");
    let real = dir.join("dotfiles-zshrc");
    fs::write(&real, "export FOO=1\n").expect("write");
    fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).expect("chmod");
    let link = dir.join(".zshrc");
    symlink(&real, &link).expect("symlink");

    assert!(claude_shield_core::setup::ensure_shell_path_block_for_test(&link));
    assert!(claude_shield_core::uninstall::remove_shell_path_block_for_test(&link));
    assert!(fs::symlink_metadata(&link).expect("lstat").file_type().is_symlink(), "rc symlink was replaced by a file");
    assert_eq!(fs::read_to_string(&real).expect("read"), "export FOO=1\n");
    assert_eq!(fs::metadata(&real).expect("stat").permissions().mode() & 0o777, 0o600);
    let _ = fs::remove_dir_all(&dir);
}
