//! Desktop gate tests (split from `proxy_gate.rs` to keep the module under the line ratchet).

#[cfg(test)]
pub(crate) mod suite {
    use super::super::*;

    fn unique_sock(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("claude-shield-gate-{}-{}.sock", tag, nanos))
    }

    async fn spawn_mock_upstream_proxy() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    if matches!(s.read(&mut buf).await, Ok(n) if n > 0) {
                        let _ = s.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await;
                        let mut echo = [0u8; 256];
                        while let Ok(m) = s.read(&mut echo).await {
                            if m == 0 || s.write_all(&echo[..m]).await.is_err() { break; }
                        }
                    }
                });
            }
        });
        port
    }

    async fn spawn_gate_for_test(tag: &str) -> (u16, Arc<GateRuntime>, tokio::task::JoinHandle<()>) {
        let (gate_port, rt, srv, _) = spawn_gate_with_socket(tag).await;
        (gate_port, rt, srv)
    }

    pub(crate) async fn spawn_gate_with_socket(tag: &str) -> (u16, Arc<GateRuntime>, tokio::task::JoinHandle<()>, PathBuf) {
        let upstream_port = spawn_mock_upstream_proxy().await;
        let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gate_port = tcp_listener.local_addr().unwrap().port();
        let sock_path = unique_sock(tag);
        let ipc_listener = ControlListener::bind(&sock_path).unwrap();
        let rt = GateRuntime::new(gate_port, upstream_port, true);
        let rt_srv = Arc::clone(&rt);
        let srv_path = sock_path.clone();
        let srv = tokio::spawn(async move {
            run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &srv_path, rt_srv).await;
        });
        (gate_port, rt, srv, sock_path)
    }

    #[tokio::test]
    async fn http_connect_tunnel_forwards_blocks_telemetry_and_cuts_in_zero_ms() {
        let (gate_port, rt, srv) = spawn_gate_for_test("connect").await;

        let mut t = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        t.write_all(b"CONNECT statsig.anthropic.com:443 HTTP/1.1\r\nHost: statsig.anthropic.com:443\r\n\r\n").await.unwrap();
        let mut resp = [0u8; 256];
        let n = t.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("403 Forbidden"));

        let mut lp = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        let req = format!("CONNECT 127.0.0.1:{} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n", gate_port, gate_port);
        lp.write_all(req.as_bytes()).await.unwrap();
        let n = lp.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("403 Forbidden"));

        let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        c.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n").await.unwrap();
        let n = c.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("200 Connection Established"));

        c.write_all(b"ping-claude").await.unwrap();
        let mut echo = [0u8; 32];
        let m = c.read(&mut echo).await.unwrap();
        assert_eq!(&echo[..m], b"ping-claude");
        rt.set_mode(GateMode::TrippedDrift, Some("ip_drift".to_string()));
        let cut_res = tokio::time::timeout(Duration::from_millis(250), c.read(&mut echo)).await;
        assert!(matches!(cut_res, Ok(Ok(0)) | Ok(Err(_))));
        rt.trigger_shutdown();
        let _ = srv.await;
    }

    #[tokio::test]
    async fn socks5_blocks_crlf_smuggling_and_forwards_clean_domains() {
        let (gate_port, rt, srv) = spawn_gate_for_test("socks5").await;
        let (mut mrep, mut srep) = ([0u8; 2], [0u8; 10]);

        let mut bad = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        bad.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
        bad.read_exact(&mut mrep).await.unwrap();
        let smuggled = b"evil.com\r\nX-Smuggle: 1";
        let mut req = vec![0x05, 0x01, 0x00, 0x03, smuggled.len() as u8];
        req.extend_from_slice(smuggled);
        req.extend_from_slice(&443u16.to_be_bytes());
        bad.write_all(&req).await.unwrap();
        bad.read_exact(&mut srep).await.unwrap();
        assert_eq!(srep[1], 0x02);

        let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        c.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
        c.read_exact(&mut mrep).await.unwrap();
        let dom = b"claude.ai";
        let mut req = vec![0x05, 0x01, 0x00, 0x03, dom.len() as u8];
        req.extend_from_slice(dom);
        req.extend_from_slice(&443u16.to_be_bytes());
        c.write_all(&req).await.unwrap();
        c.read_exact(&mut srep).await.unwrap();
        assert_eq!(srep[1], 0x00);

        rt.trigger_shutdown();
        let _ = srv.await;
    }
}
