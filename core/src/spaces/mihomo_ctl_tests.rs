use super::*;
#[cfg(unix)] use std::os::unix::net::UnixListener;

#[cfg(test)]
fn complete_enough(raw: &[u8]) -> bool { parse_response(raw).is_some() }

#[test]
fn monitor_only_exports_group_selections() {
    let body = r#"{"proxies":{"GLOBAL":{"now":"DIRECT","all":["DIRECT"]},"地区":{"now":"香港"},"node":{"history":[{"delay":42}]}}}"#;
    let nodes = parse_selected_nodes(body).unwrap();
    assert_eq!(nodes.len(), 2);
    assert_eq!(nodes["GLOBAL"], "DIRECT");
    assert_eq!(nodes["地区"], "香港");
    assert!(parse_selected_nodes("{}").is_none());
}

#[test]
fn windows_controller_pipe_is_distinct_from_unix_socket() {
    assert_eq!(parse_transport_yaml("external-controller-unix: /tmp/test\nexternal-controller-pipe: '\\\\.\\pipe\\mihomo'\nsecret: token", "external-controller-pipe:"), (None,Some(r"\\.\pipe\mihomo".into()),Some("token".into())));
}

#[test]
fn yaml_parsing_reads_top_level_keys_and_skips_disabled_tcp() {
    let y = "mode: rule\nexternal-controller: ''\nexternal-controller-unix: /tmp/x.sock\nsecret: \"abc\" # c\n  secret: nested\n";
    assert_eq!(parse_controller_yaml(y), (None, Some("/tmp/x.sock".into()), Some("abc".into())));
}

#[test]
fn only_loopback_tcp_is_accepted() {
    assert!(loopback_addr(":9097").is_some());
    assert!(loopback_addr("0.0.0.0:9097").is_some());
    assert!(loopback_addr("127.0.0.1:9097").is_some());
    assert!(loopback_addr("192.168.1.5:9097").is_none());
    assert!(loopback_addr("10.0.0.1:9090").is_none());
}

#[test]
fn whitelist_blocks_everything_but_read_and_select() {
    assert!(allowed("GET", "/proxies/%F0%9F%87%BA%F0%9F%87%B8/delay?url=https%3A%2F%2Fcp.cloudflare.com%2Fgenerate_204&timeout=3000"));
    let sel: BTreeMap<String, String> = [("PROXY", "Auto"), ("Auto", "LA-1"), ("Netflix", "HK"), ("GLOBAL", "PROXY")]
        .into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    assert_eq!(route_chain(&sel, Some("PROXY"), false), ["PROXY=Auto", "Auto=LA-1"]);
    assert_eq!(route_chain(&sel, None, true), ["GLOBAL=PROXY", "PROXY=Auto", "Auto=LA-1"]);
    assert!(route_chain(&sel, None, false).is_empty(), "unknown binding must ignore unrelated groups");
    assert!(allowed("GET", "/proxies/AI%20%2F%20Claude"));
    assert!(allowed("PUT", "/proxies/AI%20%2F%20Claude"));
    assert!(!allowed("GET", "/configs%2f.."));
    assert!(allowed("PUT", "/proxies/Proxy"));
    assert!(allowed("GET", "/configs"));
    assert!(!allowed("PUT", "/configs"));
    assert!(!allowed("DELETE", "/connections"));
    assert!(!allowed("PATCH", "/configs"));
    assert!(!allowed("GET", "/configs\r\nX: y"));
    assert!(!allowed("PUT", "/proxies/a/b"));
    assert!(!allowed("GET", "/proxies/../configs"));
    assert!(!allowed("GET", "/proxies/%2e%2e/logs"));
    assert!(!allowed("PUT", "/proxies/.."));
    assert!(!allowed("PUT", "/proxies/"));
    assert!(!allowed("PUT", "/proxies/Proxy?x=1"));
    assert!(parse_response(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc").is_none());
}

#[test]
fn chunked_and_sized_responses_decode() {
    let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
    assert_eq!(parse_response(chunked), Some((200, b"hello world".to_vec())));
    assert!(complete_enough(chunked));
    let sized = b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n";
    assert_eq!(parse_response(sized), Some((204, Vec::new())));
    assert!(complete_enough(sized));
    let overflow = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\nabc\r\n0\r\n\r\n";
    assert_eq!(parse_response(overflow), None);
    let overflow2 = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nfffffffffffffffe\r\nabc\r\n0\r\n\r\n";
    assert_eq!(parse_response(overflow2), None);
}

#[test]
#[cfg(unix)] fn talks_http_over_an_owned_unix_socket() {
    let path = std::env::temp_dir().join(format!("cs-mihomo-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("bind");
    let srv = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().expect("accept");
        let mut buf = [0u8; 1024];
        let n = s.read(&mut buf).expect("read");
        let req = String::from_utf8_lossy(&buf[..n]).to_string();
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nf\r\n{\"version\":\"x\"}\r\n0\r\n\r\n");
        req
    });
    assert!(owned_socket(&path));
    let c = Controller { transport: Transport::Unix(path.clone()), secret: Some("s3".into()) };
    let (st, body) = send(&c, "GET", "/version", None, IO_TIMEOUT).expect("send");
    assert_eq!((st, body.as_str()), (200, "{\"version\":\"x\"}"));
    let req = srv.join().expect("join");
    assert!(req.starts_with("GET /version HTTP/1.1") && req.contains("Authorization: Bearer s3"));
    let _ = std::fs::remove_file(path);
}

#[test]
fn configs_mode_parser_normalizes_known_modes_and_rejects_unknown() {
    assert_eq!(parse_mode_from_configs(r#"{"mode":"Global"}"#).as_deref(), Some("global"));
    assert_eq!(parse_mode_from_configs(r#"{"mode":" rule "}"#).as_deref(), Some("rule"));
    assert_eq!(parse_mode_from_configs(r#"{"mode":"DIRECT"}"#).as_deref(), Some("direct"));
    assert_eq!(parse_mode_from_configs(r#"{"mode":"script"}"#).as_deref(), Some("script"));
    assert_eq!(parse_mode_from_configs(r#"{"mode":"custom"}"#), None);
    assert_eq!(parse_mode_from_configs(r#"{"port":7897}"#), None);
    assert_eq!(parse_mode_from_configs("not json"), None);
    assert_eq!(
        parse_runtime_config(r#"{"mode":"rule","mixed-port":7900,"port":0,"tun":{"enable":true}}"#),
        MihomoRuntimeConfig { mode: Some("rule".into()), tun_enabled: Some(true), listen_port: Some(7900) }
    );
    assert_eq!(
        parse_runtime_config(r#"{"mode":"global","mixed-port":0,"port":7890,"tun":{"enable":false}}"#),
        MihomoRuntimeConfig { mode: Some("global".into()), tun_enabled: Some(false), listen_port: Some(7890) }
    );
    assert_eq!(parse_runtime_config(r#"{"mixed-port":0,"socks-port":70000}"#).listen_port, None);
}

#[test]
fn connection_evidence_accepts_both_empty_slices_and_classifies_only_service_routes() {
    for body in [
        r#"{"connections":[]}"#,
        r#"{"downloadTotal":0,"uploadTotal":0,"connections":null}"#,
        r#"{"connections":[{"metadata":{"host":"example.com"},"chains":["DIRECT"]},{"metadata":{"host":"claude.ai","destinationIP":""},"chains":["node-A","not DIRECT"]}]}"#,
    ] {
        assert_eq!(parse_direct_claude_connection(body), Some(false), "{body}");
    }
    for body in [
        r#"{"connections":[{"metadata":{"host":"api.anthropic.com"},"chains":["group"," direct "]}]}"#,
        r#"{"connections":[{"metadata":{"sniffHost":"claude.ai"},"chains":["Pass"]}]}"#,
        r#"{"connections":[{"metadata":{"destinationIP":"2607:6bc0::1"},"chains":["COMPATIBLE"]}]}"#,
    ] {
        assert_eq!(parse_direct_claude_connection(body), Some(true), "{body}");
    }
}

#[test]
fn missing_or_malformed_connection_evidence_is_unknown() {
    for body in [
        "", "not json", "null", "{}", "[]", "[[]]", "[null]",
        r#"{"message":"Unauthorized"}"#,
        r#"{"connections":false}"#,
        r#"{"connections":{}}"#,
        r#"{"connections":[],"connections":null}"#,
        r#"{"connections":[null]}"#,
        r#"{"connections":[{}]}"#,
        r#"{"connections":[{"chains":["DIRECT"]}]}"#,
        r#"{"connections":[{"metadata":{},"chains":["DIRECT"]}]}"#,
        r#"{"connections":[{"metadata":{"host":"  ","destinationIP":""},"chains":["DIRECT"]}]}"#,
        r#"{"connections":[{"metadata":{"host":42},"chains":["DIRECT"]}]}"#,
        r#"{"connections":[[{"host":"claude.ai"},["DIRECT"]]]}"#,
        r#"{"connections":[{"metadata":["claude.ai",null,null],"chains":["DIRECT"]}]}"#,
        r#"{"connections":[{"metadata":{"host":"claude.ai"}}]}"#,
        r#"{"connections":[{"metadata":{"host":"claude.ai"},"chains":null}]}"#,
        r#"{"connections":[{"metadata":{"host":"claude.ai"},"chains":[]}]}"#,
        r#"{"connections":[{"metadata":{"host":"claude.ai"},"chains":["node"," "]}]}"#,
        r#"{"connections":[{"metadata":{"host":"claude.ai"},"chains":["DIRECT"]},{"metadata":{},"chains":[]}]}"#,
    ] {
        assert_eq!(parse_direct_claude_connection(body), None, "{body}");
    }
}

// Drive the actual gate-facing fetch over loopback. None means /connections must not be polled.
async fn control_with_reply(reply: Option<&[u8]>) -> Option<MihomoControlState> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let ctl = Controller { transport: Transport::Tcp(addr), secret: None };
    let cfg = ShieldConfig::from_home(std::env::temp_dir().join(format!("cs-ctl-{}-{}", std::process::id(), addr.port())));
    let check = reply.is_some();
    let client = tokio::task::spawn_blocking(move || fetch_control_state(&cfg, Some(&ctl), check));
    let server = async move {
        let configs = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"mode\":\"rule\"}";
        let proxies = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"proxies\":{\"PROXY\":{\"now\":\"node-A\"}}}";
        let responses = [("/configs", configs.as_slice()), ("/proxies", proxies.as_slice())];
        for (path, response) in responses.into_iter().chain(reply.map(|b| ("/connections", b))) {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut request = String::new();
            while !request.ends_with("\r\n\r\n") {
                assert_ne!(reader.read_line(&mut request).await.unwrap(), 0);
            }
            assert!(request.starts_with(&format!("GET {path} HTTP/1.1\r\n")));
            socket.write_all(response).await.unwrap();
        }
    };
    let (result, ()) = tokio::time::timeout(IO_TIMEOUT, async { tokio::join!(client, server) }).await.unwrap();
    result.unwrap()
}

#[tokio::test]
async fn requested_connections_distinguish_empty_direct_and_unknown() {
    let skipped = control_with_reply(None).await.unwrap();
    assert_eq!(skipped.mode, "rule");
    assert_eq!(skipped.selections["PROXY"], "node-A");
    assert!(!skipped.direct_claude_connection);
    let empty = b"HTTP/1.1 200 OK\r\nContent-Length: 18\r\n\r\n{\"connections\":[]}";
    assert_eq!(control_with_reply(Some(empty)).await, Some(skipped));
    let direct = b"HTTP/1.1 200 OK\r\n\r\n{\"connections\":[{\"metadata\":{\"host\":\"claude.ai\"},\"chains\":[\"DIRECT\"]}]}";
    assert!(control_with_reply(Some(direct)).await.unwrap().direct_claude_connection);
}

#[tokio::test]
async fn known_controller_cannot_supply_state_without_requested_connection_evidence() {
    for reply in [
        b"".as_slice(),
        b"HTTP/1.1 401 Unauthorized\r\n\r\n{\"connections\":[]}",
        b"HTTP/1.1 403 Forbidden\r\n\r\n{\"connections\":[]}",
        b"HTTP/1.1 500 Error\r\n\r\n{}",
        b"HTTP/1.1 204 No Content\r\n\r\n",
        b"HTTP/1.1 206 Partial Content\r\n\r\n{\"connections\":[]}",
        b"HTTP/1.1 200 OK\r\n\r\nnot json",
        b"HTTP/1.1 200 OK\r\n\r\n{}",
        b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n{\"connections\":[]}",
        b"HTTP/1.1 200 OK\r\n\r\n{\"connections\":[{\"metadata\":{\"host\":\"claude.ai\"},\"chains\":[\"DIRE\xffCT\"]}]}",
    ] {
        assert!(control_with_reply(Some(reply)).await.is_none(), "{reply:?}");
    }
    let mut oversized = b"HTTP/1.1 200 OK\r\n\r\n{\"connections\":[]}".to_vec();
    oversized.resize(MAX_RESPONSE + 1, b' ');
    assert!(control_with_reply(Some(&oversized)).await.is_none());
}

#[test]
fn direct_claude_connection_detector_flags_only_claude_direct_chains() {
    let leaked = r#"{"connections":[{"metadata":{"host":"api.anthropic.com"},"chains":["DIRECT"]}]}"#;
    let proxied = r#"{"connections":[{"metadata":{"host":"api.anthropic.com"},"chains":["PROXY","US-LA-01"]}]}"#;
    let unrelated = r#"{"connections":[{"metadata":{"host":"example.com"},"chains":["DIRECT"]}]}"#;
    assert!(has_direct_claude_connection(leaked));
    assert!(!has_direct_claude_connection(proxied));
    assert!(!has_direct_claude_connection(unrelated));
    assert!(!has_direct_claude_connection("not json"));
    assert!(has_direct_claude_connection(r#"{"connections":[{"metadata":{"host":"","sniffHost":"claude.ai"},"chains":["DIRECT"]}]}"#));
    assert!(has_direct_claude_connection(r#"{"connections":[{"metadata":{"host":"","destinationIP":"160.79.104.12"},"chains":["DIRECT"]}]}"#));
    assert!(has_direct_claude_connection(r#"{"connections":[{"metadata":{"host":"","destinationIP":"2607:6bc0::1"},"chains":["DIRECT"]}]}"#));
    assert_eq!(parse_response(b"HTTP/1.1 204 No Content\r\n\r\n"), Some((204, Vec::new())));
    assert_eq!(parse_response(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 5\r\n\r\n0\r\n\r\n"), None);
    assert!(!allowed("GET", "/proxies/US/delay?url=http%3A%2F%2F127.0.0.1%3A9090&timeout=3000"));
    assert!(!allowed("GET", "/proxies/US/delay?url=http%3A%2F%2F10.0.0.1&timeout=3000"));
    assert!(!allowed("GET", "/proxies/US/delay?url=http%3A%2F%2F192.168.1.1&timeout=3000"));
    assert!(!allowed("GET", "/proxies/US/delay?url=http%3A%2F%2F127%2E0%2E0%2E1&timeout=3000"));
    assert!(!allowed("GET", "/proxies/US/delay?url=http%3A%2F%2F%5B::ffff:127.0.0.1%5D&timeout=3000"));
    assert!(allowed("GET", "/proxies/US/delay?url=https%3A%2F%2Fapi.anthropic.com&timeout=3000"));
}
