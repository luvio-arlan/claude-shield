//! Plain-HTTP (non-CONNECT) request bounding for the fail-closed gate: the gate vets exactly ONE
//! request per connection, so a keep-alive client can never pipeline a second request (for
//! example to a telemetry host) past the host/telemetry policy.

use crate::gate_policy::{abort_tcp_stream, rewrite_http_head_connection_close};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::watch;

/// A fully read HTTP/1.x request head: `bytes[..end]` is the head, `bytes[end..]` already-read body.
pub(crate) struct HttpHead {
    pub bytes: Vec<u8>,
    pub end: usize,
    pub method: String,
    pub target: String,
}

/// Reads one request head within `deadline` and `max` bytes (shared by desktop and mobile gates).
/// Answers 431 / 400 itself and returns `None` on oversize, timeout, EOF or a malformed request line.
pub(crate) async fn read_http_head(client: &mut TcpStream, first: &[u8], max: usize, deadline: Duration) -> Option<HttpHead> {
    let mut bytes = Vec::with_capacity(first.len().max(512));
    bytes.extend_from_slice(first);
    let until = Instant::now() + deadline;
    let mut chunk = [0u8; 1024];
    let mut scan_from = 0usize;
    let end = loop {
        if let Some(pos) = bytes[scan_from..].windows(4).position(|w| w == b"\r\n\r\n") {
            let found = scan_from + pos + 4;
            if found > max {
                let _ = tokio::time::timeout(
                    Duration::from_secs(2),
                    client.write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\nConnection: close\r\n\r\n"),
                )
                .await;
                return None;
            }
            break found;
        }
        scan_from = bytes.len().saturating_sub(3);
        if bytes.len() >= max {
            let _ = tokio::time::timeout(
                Duration::from_secs(2),
                client.write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\nConnection: close\r\n\r\n"),
            )
            .await;
            return None;
        }
        let rem = until.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return None;
        }
        match tokio::time::timeout(rem, client.read(&mut chunk)).await {
            Ok(Ok(n)) if n > 0 => bytes.extend_from_slice(&chunk[..n]),
            _ => return None,
        }
    };
    if has_bare_cr_or_lf(&bytes[..end - 4]) {
        let _ = tokio::time::timeout(
            Duration::from_secs(2),
            client.write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n"),
        )
        .await;
        return None;
    }
    let line = String::from_utf8_lossy(&bytes[..end]).split("\r\n").next().unwrap_or("").to_string();
    let mut parts = line.split(' ');
    let (method, target, version, extra) = (parts.next(), parts.next(), parts.next(), parts.next());
    let valid_method = method.is_some_and(|m| !m.is_empty() && m.bytes().all(|b| b.is_ascii_uppercase() || b == b'-'));
    let valid_target = target.is_some_and(|t| !t.is_empty() && t.bytes().all(|b| (0x21..=0x7e).contains(&b)));
    let valid_version = version.is_some_and(|v| v == "HTTP/1.1" || v == "HTTP/1.0");
    if !valid_method || !valid_target || !valid_version || extra.is_some() {
        let _ = tokio::time::timeout(
            Duration::from_secs(2),
            client.write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n"),
        )
        .await;
        return None;
    }
    Some(HttpHead {
        bytes,
        end,
        method: method.unwrap_or_default().to_string(),
        target: target.unwrap_or_default().to_string(),
    })
}

fn has_bare_cr_or_lf(header_body: &[u8]) -> bool {
    let mut i = 0;
    while i < header_body.len() {
        match header_body[i] {
            b'\r' => {
                if header_body.get(i + 1) != Some(&b'\n') {
                    return true;
                }
                i += 2;
            }
            b'\n' => return true,
            _ => i += 1,
        }
    }
    false
}

/// RAII guard for `active_tunnels` so early returns and task cancellations never leak tunnel counts.
pub(crate) struct ActiveTunnelGuard<'a>(&'a AtomicUsize);

impl<'a> ActiveTunnelGuard<'a> {
    pub(crate) fn enter(counter: &'a AtomicUsize) -> Self {
        counter.fetch_add(1, Ordering::Relaxed);
        Self(counter)
    }
}

impl Drop for ActiveTunnelGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Result of relaying a tunnel until completion, 0ms gate cut, or upstream disconnect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RelayOutcome {
    Normal,
    Cut,
    UpstreamReset,
    UpstreamEarlyEof,
}

fn is_reset_err(err: &std::io::Error) -> bool {
    use std::io::ErrorKind::*;
    matches!(err.kind(), ConnectionReset | BrokenPipe | ConnectionAborted | UnexpectedEof)
}

async fn relay_bidirectional_classified(
    client: &mut TcpStream,
    upstream: &mut TcpStream,
    buf: usize,
) -> RelayOutcome {
    let (mut cr, mut cw) = client.split();
    let (mut ur, mut uw) = upstream.split();
    let client_eof = std::sync::atomic::AtomicBool::new(false);
    let c2u = async {
        let mut tmp = vec![0u8; buf];
        loop {
            match cr.read(&mut tmp).await {
                Ok(0) | Err(_) => {
                    client_eof.store(true, Ordering::Release);
                    let _ = uw.shutdown().await;
                    return false;
                }
                Ok(n) => {
                    if let Err(e) = uw.write_all(&tmp[..n]).await {
                        return is_reset_err(&e);
                    }
                }
            }
        }
    };
    let u2c = async {
        let mut tmp = vec![0u8; buf];
        loop {
            match ur.read(&mut tmp).await {
                Ok(0) => {
                    let _ = cw.shutdown().await;
                    return if client_eof.load(Ordering::Acquire) {
                        RelayOutcome::Normal
                    } else {
                        RelayOutcome::UpstreamEarlyEof
                    };
                }
                Ok(n) => {
                    if cw.write_all(&tmp[..n]).await.is_err() {
                        client_eof.store(true, Ordering::Release);
                        return RelayOutcome::Normal;
                    }
                }
                Err(e) => {
                    return if is_reset_err(&e) && !client_eof.load(Ordering::Acquire) {
                        RelayOutcome::UpstreamReset
                    } else {
                        RelayOutcome::Normal
                    };
                }
            }
        }
    };
    // An upstream reset/EOF must reach the sentinel even if the client never writes again.
    // Preserve the opposite half-close: a client can finish uploading and wait for the reply.
    tokio::pin!(u2c);
    tokio::select! {
        biased;
        reset = c2u => if reset { RelayOutcome::UpstreamReset } else { u2c.await },
        outcome = &mut u2c => outcome,
    }
}

/// The shared tunnel body of both gates: relay until done or until the 0ms cut fires, then RST
/// both sockets on a cut. `single_request_body` bounds plain HTTP to exactly one request.
pub(crate) async fn relay_until_cut(
    mut client: TcpStream,
    mut upstream: TcpStream,
    mut cut_rx: watch::Receiver<u64>,
    single_request_body: Option<u64>,
    active: &AtomicUsize,
    buf: usize,
) -> RelayOutcome {
    let _tunnel = ActiveTunnelGuard::enter(active);
    let outcome = if let Some(body) = single_request_body {
        if relay_single_http_request(&mut client, &mut upstream, body, &mut cut_rx, buf).await {
            RelayOutcome::Cut
        } else {
            RelayOutcome::Normal
        }
    } else {
        tokio::select! {
            biased;
            _ = cut_rx.changed() => RelayOutcome::Cut,
            out = relay_bidirectional_classified(&mut client, &mut upstream, buf) => out,
        }
    };
    if outcome == RelayOutcome::Cut {
        abort_tcp_stream(client);
        abort_tcp_stream(upstream);
    }
    outcome
}

/// A dead node (the local proxy answered `200` before dialing it, then failed) closes the tunnel
/// within its dial timeout; a live TLS server never closes a fresh tunnel without sending a byte.
const SILENT_CLOSE_WINDOW: Duration = Duration::from_secs(20);

/// How the far end first answered a freshly opened tunnel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FirstReply {
    /// The node sent its first byte: the exit carries traffic right now.
    Answered,
    /// Upstream aborted with a hard TCP RST before replying: dead node / abrupt cut.
    DiedReset,
    /// Upstream closed with a clean EOF after the client sent bytes, before replying.
    DiedSilentEof,
    /// The client hung up first or never wrote bytes (e.g. speculative preconnect socket).
    Unknown,
    /// The 0ms gate fired while waiting.
    Cut,
}

/// Forward client → upstream until the upstream's FIRST byte (peeked, never consumed) or its
/// close, so every real Claude tunnel doubles as a zero-cost node-health probe that reports the
/// moment the node answers — not when a minutes-long HTTP/2 connection finally ends.
pub(crate) async fn await_first_reply(
    client: &mut TcpStream,
    upstream: &mut TcpStream,
    cut_rx: &mut watch::Receiver<u64>,
) -> FirstReply {
    let started = Instant::now();
    let (mut cr, _) = client.split();
    let (mut ur, mut uw) = upstream.split();
    let (mut peek, mut buf) = ([0u8; 1], [0u8; 4096]);
    let mut client_wrote = false;
    loop {
        tokio::select! {
            biased;
            _ = cut_rx.changed() => return FirstReply::Cut,
            r = ur.peek(&mut peek) => return match r {
                Ok(n) if n > 0 => FirstReply::Answered,
                Err(ref e) if is_reset_err(e) && started.elapsed() < SILENT_CLOSE_WINDOW => FirstReply::DiedReset,
                _ if client_wrote && started.elapsed() < SILENT_CLOSE_WINDOW => FirstReply::DiedSilentEof,
                _ => FirstReply::Unknown,
            },
            r = cr.read(&mut buf) => match r {
                Ok(n) if n > 0 => {
                    client_wrote = true;
                    tokio::select! {
                        biased;
                        _ = cut_rx.changed() => return FirstReply::Cut,
                        w = uw.write_all(&buf[..n]) => if let Err(e) = w {
                            return if is_reset_err(&e) && started.elapsed() < SILENT_CLOSE_WINDOW {
                                FirstReply::DiedReset
                            } else if started.elapsed() < SILENT_CLOSE_WINDOW {
                                FirstReply::DiedSilentEof
                            } else {
                                FirstReply::Unknown
                            };
                        },
                    }
                }
                // Client half-closed or failed: the full relay takes over (it re-reads the EOF).
                _ => return FirstReply::Unknown,
            },
        }
    }
}

/// Body length of a plain-HTTP request head (`Content-Length`, else 0). `None` for framings the
/// gate cannot bound (`Transfer-Encoding`, `Upgrade`, obs-fold, malformed headers, or conflicting `Content-Length`).
pub fn http_request_body_len(head: &str) -> Option<u64> {
    if has_bare_cr_or_lf(head.trim_end_matches("\r\n\r\n").as_bytes()) {
        return None;
    }
    let mut len: Option<u64> = None;
    for line in head.split("\r\n").skip(1) {
        if line.is_empty() {
            break;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            return None;
        }
        let (key, value) = line.split_once(':')?;
        if key.is_empty()
            || !key.bytes().all(|b| {
                b.is_ascii_alphanumeric()
                    || matches!(b, b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~')
            })
        {
            return None;
        }
        if value.bytes().any(|b| b.is_ascii_control() && b != b'\t')
            || key.eq_ignore_ascii_case("transfer-encoding") || key.eq_ignore_ascii_case("upgrade") {
            return None;
        }
        if key.eq_ignore_ascii_case("content-length") {
            let trimmed = value.trim_matches([' ', '\t']);
            if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let n = trimmed.parse::<u64>().ok()?;
            if len.is_some_and(|prev| prev != n) {
                return None;
            }
            len = Some(n);
        }
    }
    Some(len.unwrap_or(0))
}

/// Upstream payload for one plain-HTTP request: rewritten head plus only the body bytes the client
/// promised (pipelined extras are dropped), and how many body bytes are still to come.
pub(crate) fn single_request_payload(head: &[u8], header_end: usize, body_len: u64) -> (Vec<u8>, u64) {
    let end = header_end.min(head.len());
    let have = (head.len() - end) as u64;
    let sent_end = end + have.min(body_len) as usize;
    (rewrite_http_head_connection_close(&head[..sent_end], end), body_len - have.min(body_len))
}

/// Relay exactly ONE plain-HTTP request: the client may send at most `body_remaining` more bytes,
/// then its read side is ignored. Without this bound a keep-alive client could pipeline a second
/// request (a telemetry host) over a connection the gate only vetted for the first one.
/// Returns `true` when the relay ended because the gate was cut.
pub(crate) async fn relay_single_http_request(
    client: &mut TcpStream,
    upstream: &mut TcpStream,
    body_remaining: u64,
    cut_rx: &mut watch::Receiver<u64>,
    buf_size: usize,
) -> bool {
    let (mut cr, mut cw) = client.split();
    let (mut ur, mut uw) = upstream.split();
    let down = async {
        let _ = tokio::io::copy_buf(&mut tokio::io::BufReader::with_capacity(buf_size, &mut ur), &mut cw).await;
    };
    // The response ending (upstream closes after `Connection: close`) ends the exchange even if
    // the client never finished its body; skip allocating the upload buffer for GET/HEAD.
    let exchange = async {
        if body_remaining == 0 {
            down.await;
            return;
        }
        let up = async {
            let mut body = (&mut cr).take(body_remaining);
            matches!(
                tokio::io::copy_buf(&mut tokio::io::BufReader::with_capacity(buf_size, &mut body), &mut uw).await,
                Ok(n) if n == body_remaining
            )
        };
        tokio::pin!(down);
        tokio::select! {
            _ = &mut down => {}
            complete = up => {
                if complete {
                    down.await;
                }
            }
        }
    };
    tokio::select! {
        biased;
        _ = cut_rx.changed() => true,
        _ = exchange => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rapid_switch_upstream_close_is_reported_while_client_is_idle() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let _idle = TcpStream::connect(addr).await.unwrap();
        let (mut client, _) = listener.accept().await.unwrap();
        let mut upstream = TcpStream::connect(addr).await.unwrap();
        drop(listener.accept().await.unwrap());
        let outcome = tokio::time::timeout(Duration::from_secs(1), relay_bidirectional_classified(&mut client, &mut upstream, 512)).await;
        assert_eq!(outcome.unwrap(), RelayOutcome::UpstreamEarlyEof);
    }

    #[test]
    fn http_body_len_rejects_unbounded_or_conflicting_framing() {
        let h = |x: &str| format!("POST http://a/ HTTP/1.1\r\nHost: a\r\n{}\r\n", x);
        assert_eq!(http_request_body_len(&h("")), Some(0));
        assert_eq!(http_request_body_len(&h("Content-Length: 5\r\n")), Some(5));
        assert_eq!(http_request_body_len(&h("Content-Length: 5\r\ncontent-length: 5\r\n")), Some(5));
        assert_eq!(http_request_body_len(&h("Content-Length: 5\r\nContent-Length: 6\r\n")), None);
        assert_eq!(http_request_body_len(&h("Content-Length: x\r\n")), None);
        assert_eq!(http_request_body_len(&h("Content-Length: +5\r\n")), None);
        assert_eq!(http_request_body_len(&h("Content-Length: \t5\t\r\n")), Some(5));
        assert_eq!(http_request_body_len(&h("Content-Length: \u{a0}5\r\n")), None);
        assert_eq!(http_request_body_len(&h("X-Test: a\0b\r\n")), None);
        assert_eq!(http_request_body_len("POST http://a/ HTTP/1.1\r\nHost: a\nConnection: keep-alive\r\n\r\n"), None);
        assert_eq!(http_request_body_len(&h("Transfer-Encoding: chunked\r\n")), None);
        assert_eq!(http_request_body_len(&h("Upgrade: websocket\r\n")), None);
        assert_eq!(http_request_body_len("POST http://a/ HTTP/1.1\r\nHost: a\r\n obs-fold: 1\r\n\r\n"), None);
        assert_eq!(http_request_body_len(&h("Content-Length : 5\r\n")), None);
        assert_eq!(http_request_body_len(&h("MalformedNoColon\r\n")), None);
    }

    #[test]
    fn single_request_payload_drops_pipelined_bytes_and_keeps_body() {
        let raw = b"POST http://a/ HTTP/1.1\r\nHost: a\r\nContent-Length: 3\r\n\r\nabcGET http://b/ HTTP/1.1\r\n\r\n";
        let end = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        let (out, left) = single_request_payload(raw, end, 3);
        assert!(out.ends_with(b"\r\n\r\nabc") && left == 0);
        let (out, left) = single_request_payload(&raw[..end + 1], end, 3);
        assert!(out.ends_with(b"\r\n\r\na") && left == 2);
    }

    #[tokio::test]
    async fn read_http_head_enforces_exact_cap_and_incomplete_upload_does_not_hang() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let client_fut = tokio::net::TcpStream::connect(addr);
        let (srv, cli) = tokio::join!(listener.accept(), client_fut);
        let (mut srv_s, _) = srv.unwrap();
        let mut cli_s = cli.unwrap();
        let exact = b"GET / HTTP/1.1\r\nHost: a\r\n\r\n";
        let over = b"GET / HTTP/1.1\r\nHost: ab\r\n\r\n";
        assert!(read_http_head(&mut srv_s, exact, exact.len(), Duration::from_secs(1)).await.is_some());
        assert!(read_http_head(&mut srv_s, over, exact.len(), Duration::from_secs(1)).await.is_none());
        let mut resp = [0u8; 64];
        let n = cli_s.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).starts_with("HTTP/1.1 431"));

        // Incomplete upload: client promises 100 bytes, sends 3 and closes; upstream waits for all 100.
        let l1 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let l2 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (a1, a2) = (l1.local_addr().unwrap(), l2.local_addr().unwrap());
        let (c_res, s_res) = tokio::join!(tokio::net::TcpStream::connect(a1), l1.accept());
        let (u_res, us_res) = tokio::join!(tokio::net::TcpStream::connect(a2), l2.accept());
        let (mut cli_end, (mut gate_cli, _)) = (c_res.unwrap(), s_res.unwrap());
        let (mut gate_up, (mut up_srv, _)) = (u_res.unwrap(), us_res.unwrap());
        cli_end.write_all(b"abc").await.unwrap();
        drop(cli_end);
        let _up_hold = tokio::spawn(async move {
            let mut b = [0u8; 16];
            while let Ok(n) = up_srv.read(&mut b).await {
                if n == 0 { break; }
            }
        });
        let (_tx, mut rx) = watch::channel(0u64);
        let cut = tokio::time::timeout(
            Duration::from_secs(1),
            relay_single_http_request(&mut gate_cli, &mut gate_up, 100, &mut rx, 4096),
        )
        .await
        .expect("incomplete upload must terminate promptly");
        assert!(!cut);
    }
}
