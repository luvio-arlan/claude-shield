//! Plain-HTTP (non-CONNECT) request bounding for the fail-closed gate: the gate vets exactly ONE
//! request per connection, so a keep-alive client can never pipeline a second request (for
//! example to a telemetry host) past the host/telemetry policy.

use crate::gate_policy::rewrite_http_head_connection_close;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;
use tokio::sync::watch;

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
