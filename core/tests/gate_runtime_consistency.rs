//! Gate fail-closed invariants that need `GateRuntime` from many OS threads at once.

mod common;

use common::TempPath;
use claude_shield_core::config::ShieldConfig;
use claude_shield_core::proxy_gate::{GateMode, GateRuntime};
use std::fs;
use std::sync::{Arc, Barrier};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_cfg(tag: &str) -> (ShieldConfig, TempPath) {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = TempPath(std::env::temp_dir().join(format!("claude-shield-gate-{}-{}-{}", tag, std::process::id(), nanos)));
    fs::create_dir_all(&dir).expect("mkdir");
    let mut cfg = ShieldConfig::from_home(dir.to_path_buf());
    cfg.config_dir = dir.to_path_buf();
    (cfg, dir)
}

/// Racing `open` against `trip` must never leave the disk saying `open` while memory is closed
/// (a restart would then resurrect `Open` without a verified exit).
#[test]
fn concurrent_set_mode_keeps_persisted_state_identical_to_memory() {
    let (cfg, _dir) = temp_cfg("race");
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
}

#[test]
fn ipv6_expected_ip_is_canonicalised_on_load() {
    let (_, dir) = temp_cfg("v6");
    let cfg_dir = dir.join(".config/claude-guard");
    fs::create_dir_all(&cfg_dir).expect("mkdir");
    fs::write(cfg_dir.join("expected_ip"), "2606:4700:0:0::1111\n").expect("write");
    assert_eq!(ShieldConfig::from_home(dir.to_path_buf()).expected_ip, "2606:4700::1111");
    fs::write(cfg_dir.join("expected_ip"), "未配置").expect("write");
    assert!(!ShieldConfig::from_home(dir.to_path_buf()).is_ip_configured());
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
    let sock = TempPath(std::env::temp_dir().join(format!(
        "cs-pipe-{}.sock",
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    )));
    let ipc = UnixListener::bind(&sock).unwrap();
    let rt = GateRuntime::new(gate_port, up_port, true);
    let rt_srv = Arc::clone(&rt);
    let srv_sock = sock.to_path_buf();
    let srv = tokio::spawn(async move { run_gate_daemon_with_listeners(gate, ipc, &srv_sock, rt_srv).await });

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

#[test]
fn proxy_validates_the_entire_host_and_keeps_numeric_loopback_checks() {
    use claude_shield_core::gate_policy::{is_valid_proxy_host, is_forbidden_local_target, parse_host_port};
    for valid in ["api.example.org.", "abc123", "2001:db8::1", "[::1]", "local_proxy"] {
        assert!(is_valid_proxy_host(valid), "{valid:?}");
    }
    for invalid in [" example.org", "example.org\r\n", "a..org", ".", "a.-b.org", "[example.org]", &"x".repeat(64)] {
        assert!(!is_valid_proxy_host(invalid), "{invalid:?}");
    }
    assert_eq!(parse_host_port("example.org:+80", 80).1, 0);
    for host in ["LOCALHOST.", "127.1", "0X7f.0.1", "0177.0.0.1", "2130706433", "[::1]"] {
        assert!(is_forbidden_local_target(host, 17897, 17897, 7897), "{host}");
    }
}

#[test]
fn origin_form_accepts_a_url_in_the_query_without_changing_host() {
    use claude_shield_core::gate_policy::extract_http_target_host_port;
    let target = "/preview?site=https://example.org/docs";
    let head = format!("GET {target} HTTP/1.1\r\nHost: example.com\r\n\r\n");
    assert_eq!(extract_http_target_host_port("GET", target, &head), ("example.com".into(), 80));
    assert_eq!(extract_http_target_host_port("GET", "bad-target", &head).1, 0);
}

#[tokio::test]
async fn connect_reply_requires_http_success_within_the_header_limit() {
    use claude_shield_core::gate_policy::dial_upstream_connect;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listen");
    let port = listener.local_addr().expect("address").port();
    for (protocol, size, allowed) in [("HTTP/1.1", 4096, true), ("HTTP/1.0", 80, true), ("invalid", 80, false), ("HTTP/1.1", 4097, false)] {
        let serve = async {
            let (mut stream, _) = listener.accept().await.expect("accept");
            assert!(stream.read(&mut [0; 1024]).await.expect("request") > 0);
            let mut reply = format!("{protocol} 200 OK\r\nX-Pad: ").into_bytes();
            reply.resize(size - 4, b'a');
            reply.extend_from_slice(b"\r\n\r\n");
            stream.write_all(&reply[..size - 8]).await.expect("head");
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            stream.write_all(&reply[size - 8..]).await.expect("end");
        };
        let ((), answer) = tokio::join!(serve, dial_upstream_connect(port, "example.org", 443));
        assert_eq!(answer.is_ok(), allowed, "{protocol} length {size}");
    }
}

#[test]
fn gate_log_trim_preserves_inode_and_line_boundary() {
    use claude_shield_core::gate_lifecycle::trim_gate_log_in_place;
    use std::io::Write;
    let (_, dir) = temp_cfg("logtrim");
    let log = dir.join("gate.log");
    let mut initial = String::new();
    for i in 0..200 {
        initial.push_str(&format!("[2026-12-13 00:00:00] line-{i:03}\n"));
    }
    fs::write(&log, &initial).unwrap();
    let mut append_fd = fs::OpenOptions::new().append(true).open(&log).unwrap();
    #[cfg(unix)]
    let ino_before = {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(&log).unwrap().ino()
    };

    trim_gate_log_in_place(&log, 1024, 512);
    let after = fs::read_to_string(&log).unwrap();
    assert!(after.len() <= 512 && !after.is_empty());
    assert!(after.starts_with("[2026-12-13 00:00:00] line-"), "trimmed log must start on a line boundary: {after:?}");
    assert!(after.ends_with("line-199\n"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(fs::metadata(&log).unwrap().ino(), ino_before, "in-place trim must preserve inode for launchd fd");
    }

    writeln!(append_fd, "[2026-12-13 00:00:01] live-after-trim").unwrap();
    assert!(fs::read_to_string(&log).unwrap().ends_with("live-after-trim\n"));

    fs::write(&log, b"older\nlast\n").unwrap();
    trim_gate_log_in_place(&log, 8, 5);
    assert_eq!(fs::read(&log).unwrap(), b"last\n");
}

#[cfg(unix)]
#[test]
fn gate_files_never_modify_linked_data_or_replace_unrelated_socket_paths() {
    use claude_shield_core::{gate_ipc, gate_lifecycle::trim_gate_log_in_place, platform};
    use std::os::unix::fs::{symlink, PermissionsExt};
    let (cfg, dir) = temp_cfg("links");
    let original = dir.join("original");
    let log = dir.join("gate.log");
    let installed = dir.join(".local/bin/claude-shield-core");
    fs::create_dir_all(installed.parent().unwrap()).unwrap();
    fs::write(&installed, b"test").unwrap();
    fs::write(&original, b"older\nlast\n").unwrap();
    fs::set_permissions(&original, fs::Permissions::from_mode(0o640)).unwrap();
    for hard in [false, true] {
        if hard { fs::hard_link(&original, &log).unwrap(); } else { symlink(&original, &log).unwrap(); }
        trim_gate_log_in_place(&log, 8, 5);
        assert_eq!(fs::read(&original).unwrap(), b"older\nlast\n");
        assert!(platform::open_private_lock(&log).is_err());
        assert!(!gate_ipc::install_gate_launch_agent(&cfg, true));
        assert_eq!(fs::metadata(&original).unwrap().permissions().mode() & 0o777, 0o640);
        fs::remove_file(&log).unwrap();
    }
    assert!(gate_ipc::install_gate_launch_agent(&cfg, true));
    fs::write(cfg.gate_socket_path(), b"unrelated").unwrap();
    gate_ipc::remove_gate_launch_agent(&cfg);
    assert_eq!(fs::read(cfg.gate_socket_path()).unwrap(), b"unrelated");
}

#[tokio::test]
async fn gate_flusher_preserves_the_first_batch_on_immediate_shutdown() {
    use claude_shield_core::{gate_audit, shield_events};
    let (cfg, _dir) = temp_cfg("shutdown");
    let rt = GateRuntime::new(17897, 7897, true);
    let worker = shield_events::spawn_gate_flusher(cfg.clone(), rt.clone());
    rt.audit_ring().record_leak_blocked(Some("ip_drift"), "example.org:443".into(), "CONNECT", None);
    rt.trigger_shutdown();
    tokio::time::timeout(std::time::Duration::from_secs(1), worker)
        .await.expect("worker missed shutdown").expect("flush task");
    assert_eq!(gate_audit::load_records(&cfg, 0).len(), 1);
}

#[tokio::test]
async fn bind_gate_tcp_retries_transient_addr_in_use_and_fails_when_held() {
    use claude_shield_core::gate_lifecycle::bind_gate_tcp_with_retry;
    use tokio::net::TcpListener;

    let holder = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = holder.local_addr().unwrap().port();
    let release = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        drop(holder);
    });
    let rebound = bind_gate_tcp_with_retry(port).await.expect("must absorb transient handoff");
    release.await.unwrap();

    let err = bind_gate_tcp_with_retry(port).await.expect_err("permanently held port must fail closed");
    assert!(err.contains("无法绑定本地保护端口"), "unexpected err: {err}");
    drop(rebound);
}

#[test]
#[cfg(unix)]
fn gate_daemon_handles_sigterm_cleanly_and_timestamps_port_conflict() {
    use claude_shield_core::gate_ipc::query_gate_status_brief;
    use std::net::TcpListener;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    struct ChildGuard(std::process::Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }

    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let home = TempPath(std::path::PathBuf::from(format!("/tmp/cs-gd-{}-{}", std::process::id(), nanos)));
    let cfg_dir = home.join(".config/claude-guard");
    fs::create_dir_all(&cfg_dir).unwrap();
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let gate_port = probe.local_addr().unwrap().port();
    drop(probe);
    fs::write(cfg_dir.join("gate_port"), format!("{gate_port}\n")).unwrap();
    fs::write(cfg_dir.join("expected_ip"), "192.220.61.94\n").unwrap();
    let cfg = ShieldConfig::from_home(home.to_path_buf());
    let bin = env!("CARGO_BIN_EXE_claude-shield-core");

    let mut daemon = ChildGuard(
        Command::new(bin)
            .arg("gate-daemon")
            .env("HOME", home.as_ref())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn gate-daemon"),
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && !query_gate_status_brief(&cfg).running {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(query_gate_status_brief(&cfg).running, "gate-daemon failed to start");

    let conflict = Command::new(bin)
        .arg("gate-daemon")
        .env("HOME", home.as_ref())
        .stdin(Stdio::null())
        .output()
        .expect("spawn conflicting gate-daemon");
    assert!(!conflict.status.success(), "conflicting daemon must exit non-zero");
    let stderr = String::from_utf8_lossy(&conflict.stderr);
    assert!(
        stderr.starts_with("[20") && stderr.contains("] ❌ 已有运行中的断线保护守护进程"),
        "duplicate daemon must log a timestamped error: {stderr:?}"
    );
    assert!(query_gate_status_brief(&cfg).running, "duplicate daemon must not disrupt running gate.sock");

    assert_eq!(unsafe { kill(daemon.0.id() as i32, 15) }, 0);
    let wait_deadline = Instant::now() + Duration::from_secs(3);
    let status = loop {
        if let Some(st) = daemon.0.try_wait().unwrap() {
            break st;
        }
        assert!(Instant::now() < wait_deadline, "gate-daemon did not exit promptly on SIGTERM");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(status.code(), Some(0), "SIGTERM must exit 0 cleanly instead of -15: {status:?}");
    assert!(!cfg.gate_socket_path().exists(), "clean SIGTERM shutdown must remove gate.sock");
    assert!(TcpListener::bind(("127.0.0.1", gate_port)).is_ok(), "gate_port must be free after SIGTERM");
}

#[test]
#[cfg(unix)]
fn gate_daemon_auto_relocates_when_foreign_process_holds_gate_port() {
    use claude_shield_core::gate_ipc::query_gate_status_brief;
    use std::net::TcpListener;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    struct ChildGuard(Option<std::process::Child>);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            if let Some(mut child) = self.0.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }

    let foreign = TcpListener::bind("127.0.0.1:0").expect("bind foreign listener");
    let occupied_port = foreign.local_addr().expect("foreign local_addr").port();

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let home = TempPath(std::path::PathBuf::from(format!("/tmp/cs-reloc-{}-{}", std::process::id(), nanos)));
    let cfg_dir = home.join(".config/claude-guard");
    let claude_dir = home.join(".claude");
    fs::create_dir_all(&cfg_dir).expect("mkdir config");
    fs::create_dir_all(&claude_dir).expect("mkdir .claude");
    fs::write(cfg_dir.join("gate_port"), format!("{occupied_port}\n")).expect("write gate_port");
    fs::write(cfg_dir.join("expected_ip"), "192.220.61.94\n").expect("write expected_ip");
    fs::write(cfg_dir.join("setup_complete"), "1\n").expect("write setup_complete");
    fs::write(
        claude_dir.join("settings.json"),
        format!(
            "{{\"env\":{{\"HTTP_PROXY\":\"http://127.0.0.1:{occupied_port}\",\"HTTPS_PROXY\":\"http://127.0.0.1:{occupied_port}\"}}}}\n"
        ),
    )
    .expect("seed settings.json");
    let cfg = ShieldConfig::from_home(home.to_path_buf());
    let bin = env!("CARGO_BIN_EXE_claude-shield-core");

    let mut daemon = ChildGuard(Some(
        Command::new(bin)
            .arg("gate-daemon")
            .env("HOME", home.as_ref())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn gate-daemon under foreign conflict"),
    ));
    let deadline = Instant::now() + Duration::from_secs(4);
    let live = loop {
        let st = query_gate_status_brief(&cfg);
        if st.running {
            break st;
        }
        assert!(Instant::now() < deadline, "gate-daemon failed to relocate away from occupied port {occupied_port}");
        std::thread::sleep(Duration::from_millis(30));
    };
    assert_ne!(live.gate_port, occupied_port, "relocated gate must pick a free port");
    assert_eq!(
        ShieldConfig::from_home(home.to_path_buf()).gate_port,
        live.gate_port,
        "relocated gate_port must be persisted to disk"
    );
    let synced_settings = fs::read_to_string(claude_dir.join("settings.json")).expect("read synced settings");
    assert!(
        synced_settings.contains(&format!("http://127.0.0.1:{}", live.gate_port)),
        "CLI settings.json must sync to relocated gate port: {synced_settings}"
    );

    let child = daemon.0.take().expect("daemon child");
    assert_eq!(unsafe { kill(child.id() as i32, 15) }, 0);
    let out = child.wait_with_output().expect("wait relocated daemon");
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(&format!("已自动切换至 127.0.0.1:{}", live.gate_port)),
        "stderr must record automatic port relocation: {stderr:?}"
    );
    drop(foreign);
}

#[test]
#[cfg(unix)]
fn ensure_gate_daemon_started_heals_foreign_port_conflict_and_stays_idempotent() {
    use claude_shield_core::gate_ipc::{ensure_gate_daemon_started, send_gate_control};
    use std::net::TcpListener;

    let foreign = TcpListener::bind("127.0.0.1:0").expect("bind foreign listener");
    let occupied_port = foreign.local_addr().expect("foreign local_addr").port();

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let home = TempPath(std::path::PathBuf::from(format!("/tmp/cs-ensure-{}-{}", std::process::id(), nanos)));
    let cfg_dir = home.join(".config/claude-guard");
    let bin_dir = home.join(".local/bin");
    fs::create_dir_all(&cfg_dir).expect("mkdir config");
    fs::create_dir_all(&bin_dir).expect("mkdir bin");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_claude-shield-core"), bin_dir.join("claude-shield-core"))
        .expect("symlink core binary");
    fs::write(cfg_dir.join("gate_port"), format!("{occupied_port}\n")).expect("write gate_port");
    fs::write(cfg_dir.join("gate_keep_alive"), "0\n").expect("disable launchd in temp test");
    fs::write(cfg_dir.join("expected_ip"), "192.220.61.94\n").expect("write expected_ip");

    let stale_cfg = ShieldConfig::from_home(home.to_path_buf());
    let started = ensure_gate_daemon_started(&stale_cfg).expect("must auto-heal foreign port conflict");
    assert!(started.running);
    assert_ne!(started.gate_port, occupied_port);
    assert_eq!(ShieldConfig::from_home(home.to_path_buf()).gate_port, started.gate_port);

    // A caller still holding the pre-relocation config snapshot must reuse the live relocated daemon.
    let second = ensure_gate_daemon_started(&stale_cfg).expect("idempotent reuse with stale cfg");
    assert_eq!(second.gate_port, started.gate_port);
    assert_eq!(second.daemon_pid, started.daemon_pid);

    let _ = send_gate_control(&ShieldConfig::from_home(home.to_path_buf()), "shutdown", Some("test_done"));
    drop(foreign);
}
