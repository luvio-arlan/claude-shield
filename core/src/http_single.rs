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
        // Incremental scan: only re-check the new tail (+3 overlap bytes), never O(n^2) rescans.
        if let Some(pos) = bytes[scan_from..].windows(4).position(|w| w == b"\r\n\r\n") {
            break scan_from + pos + 4;
        }
        scan_from = bytes.len().saturating_sub(3);
        if bytes.len() >= max {
            let _ = client.write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\nConnection: close\r\n\r\n").await;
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
    let line = String::from_utf8_lossy(&bytes[..end]).lines().next().unwrap_or("").to_string();
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").to_string());
    if method.is_empty() || target.is_empty() {
        let _ = client.write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n").await;
        return None;
    }
    Some(HttpHead { bytes, end, method, target })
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

/// The shared tunnel body of both gates: relay until done or until the 0ms cut fires, then RST
/// both sockets on a cut. `single_request_body` bounds plain HTTP to exactly one request.
pub(crate) async fn relay_until_cut(
    mut client: TcpStream,
    mut upstream: TcpStream,
    mut cut_rx: watch::Receiver<u64>,
    single_request_body: Option<u64>,
    active: &AtomicUsize,
    buf: usize,
) {
    let _tunnel = ActiveTunnelGuard::enter(active);
    let was_cut = if let Some(body) = single_request_body {
        relay_single_http_request(&mut client, &mut upstream, body, &mut cut_rx, buf).await
    } else {
        tokio::select! {
            biased;
            _ = cut_rx.changed() => true,
            _ = tokio::io::copy_bidirectional_with_sizes(&mut client, &mut upstream, buf, buf) => false,
        }
    };
    if was_cut {
        abort_tcp_stream(client);
        abort_tcp_stream(upstream);
    }
}

/// A dead node (the local proxy answered `200` before dialing it, then failed) closes the tunnel
/// within its dial timeout; a live TLS server never closes a fresh tunnel without sending a byte.
const SILENT_CLOSE_WINDOW: Duration = Duration::from_secs(20);

/// How the far end first answered a freshly opened tunnel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FirstReply {
    /// The node sent its first byte: the exit carries traffic right now.
    Answered,
    /// The tunnel closed with zero bytes back, soon after opening: the node is dead.
    DiedSilent,
    /// The client hung up first, or the result says nothing about the node.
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
    loop {
        tokio::select! {
            biased;
            _ = cut_rx.changed() => return FirstReply::Cut,
            r = ur.peek(&mut peek) => return match r {
                Ok(n) if n > 0 => FirstReply::Answered,
                _ if started.elapsed() < SILENT_CLOSE_WINDOW => FirstReply::DiedSilent,
                _ => FirstReply::Unknown,
            },
            r = cr.read(&mut buf) => match r {
                Ok(n) if n > 0 => tokio::select! {
                    biased;
                    _ = cut_rx.changed() => return FirstReply::Cut,
                    w = uw.write_all(&buf[..n]) => if w.is_err() { return FirstReply::Unknown },
                },
                // Client half-closed or failed: the full relay takes over (it re-reads the EOF).
                _ => return FirstReply::Unknown,
            },
        }
    }
}

/// Body length of a plain-HTTP request head (`Content-Length`, else 0). `None` for framings the
/// gate cannot bound (`Transfer-Encoding`, repeated/invalid/conflicting `Content-Length`).
pub fn http_request_body_len(head: &str) -> Option<u64> {
    let mut len: Option<u64> = None;
    for line in head.lines().skip(1) {
        let Some((key, value)) = line.split_once(':') else { continue };
        let key = key.trim();
        if key.eq_ignore_ascii_case("transfer-encoding") {
            return None;
        }
        if key.eq_ignore_ascii_case("content-length") {
            let n = value.trim().parse::<u64>().ok()?;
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
    let have = (head.len() - header_end) as u64;
    let sent_end = header_end + have.min(body_len) as usize;
    (rewrite_http_head_connection_close(&head[..sent_end], header_end), body_len - have.min(body_len))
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
    // the client never finished its body; skip allocating the 64KB upload buffer for GET/HEAD.
    let exchange = async {
        if body_remaining == 0 {
            down.await;
            return;
        }
        let up = async {
            let mut body = (&mut cr).take(body_remaining);
            let _ = tokio::io::copy_buf(&mut tokio::io::BufReader::with_capacity(buf_size, &mut body), &mut uw).await;
        };
        tokio::pin!(down);
        tokio::select! {
            _ = &mut down => {}
            _ = up => { down.await; }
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

    #[test]
    fn http_body_len_rejects_unbounded_or_conflicting_framing() {
        let h = |x: &str| format!("POST http://a/ HTTP/1.1\r\nHost: a\r\n{}\r\n", x);
        assert_eq!(http_request_body_len(&h("")), Some(0));
        assert_eq!(http_request_body_len(&h("Content-Length: 5\r\n")), Some(5));
        assert_eq!(http_request_body_len(&h("Content-Length: 5\r\ncontent-length: 5\r\n")), Some(5));
        assert_eq!(http_request_body_len(&h("Content-Length: 5\r\nContent-Length: 6\r\n")), None);
        assert_eq!(http_request_body_len(&h("Content-Length: x\r\n")), None);
        assert_eq!(http_request_body_len(&h("Transfer-Encoding: chunked\r\n")), None);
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
}
