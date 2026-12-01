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

#[tokio::test]
async fn persistence_failure_reports_error_without_undoing_trip() {
    let (cfg, dir) = temp_cfg("write-error");
    let rt = GateRuntime::new_for_config(&cfg);
    rt.set_mode_async(GateMode::Open, None).await.unwrap();
    let path = dir.join("gate_mode.state");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap(); // deterministic write failure, even when running as root
    let lease = dir.join("verified_exit_lease.json");
    fs::write(&lease, b"test").unwrap();
    assert!(rt.set_mode_async(GateMode::TrippedDrift, Some("ip_drift".into())).await.is_err());
    assert_eq!(rt.status_brief().mode, "tripped_drift");
    assert!(!lease.exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[cfg(unix)] fn shell_rc_symlink_and_mode_survive_setup_and_uninstall_blocks() {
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

/// Plain HTTP through the gate is vetted per request. A client that pipelines a second request
/// (telemetry host) on the same connection must never get it to the upstream proxy.
#[tokio::test]
async fn pipelined_second_http_request_never_reaches_upstream() {
    use claude_shield_core::proxy_gate::run_gate_daemon_with_listeners;
    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};
    #[cfg(unix)] use tokio::net::UnixListener;
    #[cfg(windows)] use claude_shield_core::platform::windows::ipc_win::ControlListener as UnixListener;

    let seen: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
    let up = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let up_port = up.local_addr().unwrap().port();
    let seen_up = Arc::clone(&seen);
    tokio::spawn(async move {
        // Deliberately misbehaving upstream: keeps reading after the first request, like a
        // proxy that ignores `Connection: close`.
        while let Ok((mut s, _)) = up.accept().await {
            let seen = Arc::clone(&seen_up);
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let mut replied = false;
                while let Ok(n) = s.read(&mut buf).await {
                    if n == 0 { break; }
                    seen.lock().unwrap().extend_from_slice(&buf[..n]);
                    if !replied {
                        replied = true;
                        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").await;
                    }
                }
            });
        }
    });

    let gate = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gate_port = gate.local_addr().unwrap().port();
    let sock = std::env::temp_dir().join(format!(
        "cs-pipe-{}.sock",
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    ));
    let ipc = UnixListener::bind(&sock).unwrap();
    let rt = GateRuntime::new(gate_port, up_port, true);
    let rt_srv = Arc::clone(&rt);
    let srv = tokio::spawn(async move { run_gate_daemon_with_listeners(gate, ipc, &sock, rt_srv).await });

    let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
    c.write_all(
        b"GET http://claude.ai/a HTTP/1.1\r\nHost: claude.ai\r\n\r\nGET http://statsig.anthropic.com/x HTTP/1.1\r\nHost: statsig.anthropic.com\r\n\r\n",
    )
    .await
    .unwrap();
    let mut resp = [0u8; 256];
    let n = c.read(&mut resp).await.unwrap();
    assert!(String::from_utf8_lossy(&resp[..n]).contains("200 OK"));
    // A second request sent later on the same connection is ignored as well.
    let _ = c.write_all(b"GET http://statsig.anthropic.com/y HTTP/1.1\r\nHost: statsig.anthropic.com\r\n\r\n").await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let got = String::from_utf8_lossy(&seen.lock().unwrap()).to_string();
    assert!(got.contains("claude.ai/a"), "first request must be forwarded: {got}");
    assert!(!got.contains("statsig"), "pipelined telemetry request leaked upstream: {got}");

    // Chunked uploads cannot be bounded, so the gate refuses them instead of guessing.
    let mut ch = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
    ch.write_all(b"POST http://claude.ai/p HTTP/1.1\r\nHost: claude.ai\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n").await.unwrap();
    let n = ch.read(&mut resp).await.unwrap();
    assert!(String::from_utf8_lossy(&resp[..n]).contains("501"));

    rt.trigger_shutdown();
    let _ = srv.await;
}
