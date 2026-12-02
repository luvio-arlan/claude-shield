//! Unit & concurrency tests for `MobileProxyGate` (fail-closed start, generation TOCTOU guard,
//! 0ms TCP RST rebind cut, and loopback/private/link-local destination blocking).

#[cfg(test)]
mod suite {
    use super::super::*;

async fn spawn_echo_server() -> u16 {
    let ln = TcpListener::bind("127.0.0.1:0").await.expect("bind echo");
    let port = ln.local_addr().expect("addr").port();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = ln.accept().await {
            tokio::spawn(async move {
                let mut buf = [0u8; 256];
                while let Ok(n) = s.read(&mut buf).await {
                    if n == 0 || s.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    port
}

#[tokio::test]
async fn mobile_gate_starts_fail_closed_blocks_telemetry_self_loop_and_cuts_on_rebind() {
    let echo_port = spawn_echo_server().await;
    let (gate, srv) = MobileProxyGate::start("primary".into(), MobileUpstream::SystemTunDirect)
        .await
        .expect("start gate");
    gate.set_allow_local_dest_for_test(true);
    let port = gate.port();
    assert_eq!(gate.current_mode(), GateMode::FrozenSleep);
    let g_init = gate.current_generation();
    assert!(g_init >= 1);

    // Fail-closed by default -> 503
    let mut c0 = TcpStream::connect(("127.0.0.1", port)).await.expect("c0");
    let req = format!("CONNECT 127.0.0.1:{} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n", echo_port, echo_port);
    c0.write_all(req.as_bytes()).await.expect("w0");
    let mut buf = [0u8; 256];
    let n = c0.read(&mut buf).await.expect("r0");
    assert!(String::from_utf8_lossy(&buf[..n]).contains("503 Service Unavailable"));

    // Unguarded set_mode(Open) MUST stay closed; must use open_if_generation
    gate.set_mode(GateMode::Open, None);
    assert_eq!(gate.current_mode(), GateMode::FrozenSleep);
    assert!(gate.set_mode_guarded(GateMode::Open, None, Some("primary"), None).is_err());

    // Open gate with bound space + generation -> telemetry and self-loop still blocked
    let opened = gate.open_if_generation("primary", g_init, None).expect("open gen");
    assert_eq!(opened.mode, "open");
    assert_eq!(opened.generation, g_init);

    let mut tel = TcpStream::connect(("127.0.0.1", port)).await.expect("tel");
    tel.write_all(b"CONNECT statsig.anthropic.com:443 HTTP/1.1\r\nHost: statsig.anthropic.com:443\r\n\r\n")
        .await
        .expect("wtel");
    let n = tel.read(&mut buf).await.expect("rtel");
    assert!(String::from_utf8_lossy(&buf[..n]).contains("403 Forbidden"));

    let mut lp = TcpStream::connect(("127.0.0.1", port)).await.expect("lp");
    let lreq = format!("CONNECT 127.0.0.1:{} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n", port, port);
    lp.write_all(lreq.as_bytes()).await.expect("wlp");
    let n = lp.read(&mut buf).await.expect("rlp");
    assert!(String::from_utf8_lossy(&buf[..n]).contains("403 Forbidden"));

    // Active tunnel succeeds, then rebind_upstream atomically freezes + increments generation + RSTs live tunnel
    let mut live = TcpStream::connect(("127.0.0.1", port)).await.expect("live");
    live.write_all(req.as_bytes()).await.expect("wlive");
    let n = live.read(&mut buf).await.expect("rlive");
    assert!(String::from_utf8_lossy(&buf[..n]).contains("200 Connection Established"));
    live.write_all(b"ping-mobile").await.expect("ping");
    let mut echo = [0u8; 32];
    let m = live.read(&mut echo).await.expect("pong");
    assert_eq!(&echo[..m], b"ping-mobile");

    let rebind_st = gate
        .rebind_upstream(MobileUpstream::SystemTunDirect, "space-2".into())
        .expect("rebind");
    assert_eq!(rebind_st.mode, "frozen_sleep");
    assert_eq!(rebind_st.active_space_id, "space-2");
    assert!(rebind_st.generation > g_init);

    let cut = tokio::time::timeout(Duration::from_millis(250), live.read(&mut echo)).await;
    assert!(matches!(cut, Ok(Ok(0)) | Ok(Err(_))));

    gate.stop();
    let _ = srv.await;
}

#[tokio::test]
async fn stale_probe_cannot_reopen_gate_after_network_trip_toctou() {
    let (gate, srv) = MobileProxyGate::start("primary".into(), MobileUpstream::SystemTunDirect)
        .await
        .expect("start gate");
    let g1 = gate.status().generation;
    assert!(g1 >= 1);

    // Simulate concurrent probe started at generation g1, while network change trips gate -> g2.
    let gate_trip = Arc::clone(&gate);
    let trip_task = tokio::spawn(async move {
        let st = gate_trip
            .set_mode_guarded(GateMode::TrippedDrift, Some("network_change"), None, None)
            .expect("trip");
        st.generation
    });
    let g2 = trip_task.await.expect("join trip");
    assert!(g2 > g1);
    assert_eq!(gate.current_mode(), GateMode::TrippedDrift);

    // Delayed probe finishing with stale generation g1 MUST FAIL and gate MUST stay closed!
    let stale = gate.open_if_generation("primary", g1, None);
    assert!(stale.is_err());
    assert_eq!(gate.current_mode(), GateMode::TrippedDrift);

    // Wrong space_id even with fresh g2 MUST also fail
    assert!(gate.open_if_generation("other-space", g2, None).is_err());
    assert_eq!(gate.current_mode(), GateMode::TrippedDrift);

    // Fresh probe bound to (primary, g2) succeeds
    let fresh = gate.open_if_generation("primary", g2, None).expect("open g2");
    assert_eq!(fresh.mode, "open");

    gate.stop();
    let _ = srv.await;
}

#[tokio::test]
async fn mobile_gate_blocks_loopback_and_private_destinations_even_when_open() {
    let echo_port = spawn_echo_server().await;
    let (gate, srv) = MobileProxyGate::start("primary".into(), MobileUpstream::SystemTunDirect)
        .await
        .expect("start gate");
    let port = gate.port();
    let g1 = gate.current_generation();
    gate.open_if_generation("primary", g1, None).expect("open");

    let mut buf = [0u8; 256];
    for target in [
        format!("127.0.0.1:{}", echo_port),
        format!("localhost:{}", echo_port),
        "10.0.0.1:80".to_string(),
        "192.168.1.1:80".to_string(),
        "172.16.0.1:443".to_string(),
        "169.254.169.254:80".to_string(),
        "100.64.0.1:443".to_string(),
        "[::1]:80".to_string(),
        "[fe80::1]:80".to_string(),
        "[fd00::1]:80".to_string(),
    ] {
        let mut c = TcpStream::connect(("127.0.0.1", port)).await.expect("conn");
        let req = format!("CONNECT {} HTTP/1.1\r\nHost: {}\r\n\r\n", target, target);
        c.write_all(req.as_bytes()).await.expect("write");
        let n = c.read(&mut buf).await.expect("read");
        let resp = String::from_utf8_lossy(&buf[..n]);
        assert!(resp.contains("403 Forbidden"), "expected 403 for {}, got {}", target, resp);
    }

    // Plain HTTP to private IP blocked
    let mut h = TcpStream::connect(("127.0.0.1", port)).await.expect("http");
    h.write_all(b"GET http://192.168.1.1/admin HTTP/1.1\r\nHost: 192.168.1.1\r\n\r\n")
        .await
        .expect("whttp");
    let n = h.read(&mut buf).await.expect("rhttp");
    assert!(String::from_utf8_lossy(&buf[..n]).contains("403 Forbidden"));

    // SOCKS5 CONNECT to 127.0.0.1 blocked with REP=0x02
    let mut s5 = TcpStream::connect(("127.0.0.1", port)).await.expect("s5");
    s5.write_all(&[0x05, 0x01, 0x00]).await.expect("s5 hello");
    let mut m = [0u8; 2];
    s5.read_exact(&mut m).await.expect("s5 m");
    assert_eq!(m, [0x05, 0x00]);
    let p_bytes = echo_port.to_be_bytes();
    s5.write_all(&[0x05, 0x01, 0x00, 0x01, 127, 0, 0, 1, p_bytes[0], p_bytes[1]])
        .await
        .expect("s5 req");
    let mut rep = [0u8; 10];
    s5.read_exact(&mut rep).await.expect("s5 rep");
    assert_eq!(rep[1], 0x02);

    gate.stop();
    let _ = srv.await;
}

#[tokio::test]
async fn stale_probe_cannot_open_replacement_gate_instance() {
    let (gate1, srv1) = MobileProxyGate::start("primary".into(), MobileUpstream::SystemTunDirect)
        .await
        .expect("start gate1");
    let g1 = gate1.current_generation();
    gate1.stop();
    let _ = srv1.await;

    let (gate2, srv2) = MobileProxyGate::start("primary".into(), MobileUpstream::SystemTunDirect)
        .await
        .expect("start gate2");
    let g2 = gate2.current_generation();
    assert!(g2 > g1, "replacement gate must receive a strictly newer generation token");
    assert!(gate2.open_if_generation("primary", g1, None).is_err());
    assert_eq!(gate2.current_mode(), GateMode::FrozenSleep);
    assert!(gate2.open_if_generation("primary", g2, None).is_ok());

    gate2.stop();
    let _ = srv2.await;
}
}
