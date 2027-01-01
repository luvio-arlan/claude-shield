//! Gate push channel (`watch` IPC): the radar learns about mode changes and upstream health flips
//! the moment they happen, instead of discovering them on its next poll tick.

use crate::gate_ipc::GateControlResponse;
use crate::proxy_gate::GateRuntime;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Watch subscribers are long-lived; cap them so control IPC always has free permits.
const MAX_WATCHERS: usize = 8;
/// Coalesce bursts (Claude retries many sockets at once) into one pushed line.
const WATCH_COALESCE: Duration = Duration::from_millis(25);
/// Heartbeat keeps idle subscribers honest: a dead peer is reaped on the next failed write.
const WATCH_HEARTBEAT: Duration = Duration::from_secs(20);
const WRITE_DEADLINE: Duration = Duration::from_secs(5);

struct WatcherSlot<'a>(&'a AtomicUsize);
impl Drop for WatcherSlot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Push channel for the radar: one brief status line now, then one per mode change / upstream
/// health flip (coalesced), plus a heartbeat. Zero wakeups while nothing changes.
pub(crate) async fn serve_watch<R, W>(mut reader: R, mut writer: W, rt: &GateRuntime)
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    if rt.watcher_slots().fetch_add(1, Ordering::AcqRel) >= MAX_WATCHERS {
        rt.watcher_slots().fetch_sub(1, Ordering::AcqRel);
        return;
    }
    let _slot = WatcherSlot(rt.watcher_slots());
    let mut rx = rt.subscribe_signal();
    let mut shutdown_rx = rt.subscribe_shutdown();
    let mut sink = [0u8; 64];
    let mut coalesce_after = false;
    loop {
        if *shutdown_rx.borrow() {
            return;
        }
        rx.borrow_and_update();
        let pushed_seq = rt.current_mode_seq();
        let pushed_mode = rt.fast_control().0;
        let resp = GateControlResponse { ok: true, error: None, status: rt.status_brief() };
        let Ok(mut json) = serde_json::to_string(&resp) else { return };
        json.push('\n');
        let wrote = tokio::time::timeout(WRITE_DEADLINE, async {
            writer.write_all(json.as_bytes()).await?;
            writer.flush().await
        })
        .await;
        if !matches!(wrote, Ok(Ok(()))) {
            return;
        }
        if coalesce_after {
            // Only debounce health counters. A route cut or verified reopen must preempt the timer.
            let until = tokio::time::sleep(WATCH_COALESCE);
            tokio::pin!(until);
            let mut pending = false;
            loop {
                tokio::select! {
                    biased;
                    _ = shutdown_rx.changed() => return,
                    _ = &mut until => break,
                    changed = rx.changed() => {
                        if changed.is_err() { return; }
                        pending = true;
                        if rt.current_mode_seq() != pushed_seq || rt.fast_control().0 != pushed_mode { break; }
                    }
                }
            }
            if pending { continue; }
        }
        coalesce_after = false;
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    return;
                }
            }
            changed = rx.changed() => {
                if changed.is_err() {
                    return;
                }
                coalesce_after = true;
            }
            _ = tokio::time::sleep(WATCH_HEARTBEAT) => {}
            n = reader.read(&mut sink) => {
                if matches!(n, Ok(0) | Err(_)) {
                    return;
                }
            }
        }
    }
}

// The watch channel's IPC transport under test is the Unix socket (the named pipe is Windows-only).
#[cfg(test)]
#[cfg(unix)]
mod tests {
    use crate::gate_ipc::{GateControlResponse, ProxyGateStatus};
    use crate::proxy_gate::GateMode;
    use std::time::Duration;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    use tokio::net::{TcpListener, TcpStream};

    #[tokio::test]
    async fn telemetry_policy_updates_reach_subscribers_without_a_route_cut() {
        let rt = crate::proxy_gate::GateRuntime::new(17897, 7897, true);
        let mut signal = rt.subscribe_signal();
        let initial = rt.status_brief();
        rt.reload_policy(None, Some(false));
        assert!(signal.has_changed().expect("live gate"));
        signal.borrow_and_update();
        let updated = rt.status_brief();
        assert!(!updated.telemetry_block_enabled);
        assert!(updated.status_revision > initial.status_revision);
        assert_eq!(updated.cut_revision, initial.cut_revision);
        rt.reload_policy(None, Some(false));
        assert!(!signal.has_changed().expect("no redundant notification"));
    }

    #[tokio::test]
    async fn rapid_switch_push_latency_across_200_transitions() {
        let (_, rt, srv, sock) = crate::proxy_gate::tests::suite::spawn_gate_with_socket("fast").await;
        let mut w = BufReader::new(tokio::net::UnixStream::connect(sock).await.unwrap());
        w.get_mut().write_all(b"{\"cmd\":\"watch\"}\n").await.unwrap();
        let mut line = String::new();
        w.read_line(&mut line).await.unwrap();
        let mut samples = Vec::new();
        for i in 0..200 {
            let mode = if i % 2 == 0 { GateMode::TrippedDrift } else { GateMode::Open };
            let started = std::time::Instant::now();
            rt.set_mode(mode, Some("ip_drift".into()));
            line.clear();
            tokio::time::timeout(Duration::from_secs(1), w.read_line(&mut line)).await.unwrap().unwrap();
            let pushed = serde_json::from_str::<GateControlResponse>(&line).unwrap().status;
            samples.push(started.elapsed());
            assert_eq!(pushed.mode, mode.as_str());
            assert_eq!(pushed.cut_revision, Some(i / 2 + 1));
        }
        rt.trigger_shutdown();
        srv.await.unwrap();
        samples.sort_unstable();
        eprintln!("watch IPC n=200 p50={:?} p95={:?} p99={:?}", samples[99], samples[189], samples[197]);
        assert!(samples[189] < Duration::from_millis(20), "mode changes waited for health coalescing");
    }

    #[tokio::test]
    async fn watch_pushes_mode_changes_and_upstream_health_flips_without_polling() {
        let (gate_port, rt, srv, sock) = crate::proxy_gate::tests::suite::spawn_gate_with_socket("watch").await;
        let good_upstream = rt.fast_control().1;
        let mut w = BufReader::new(tokio::net::UnixStream::connect(&sock).await.unwrap());
        w.get_mut().write_all(b"{\"cmd\":\"watch\"}\n").await.unwrap();
        async fn next(w: &mut BufReader<tokio::net::UnixStream>) -> ProxyGateStatus {
            let mut line = String::new();
            tokio::time::timeout(Duration::from_secs(2), w.read_line(&mut line)).await.unwrap().unwrap();
            serde_json::from_str::<GateControlResponse>(line.trim()).unwrap().status
        }
        async fn next_raw(w: &mut BufReader<tokio::net::UnixStream>) -> String {
            let mut line = String::new();
            let _ = w.read_line(&mut line).await;
            line
        }
        let first = next(&mut w).await;
        assert_eq!(first.mode, "open");
        assert!(!first.upstream_failing);

        // Upstream proxy dies: the first failing Claude dial is pushed at once.
        let dead = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dead_port = dead.local_addr().unwrap().port();
        drop(dead);
        rt.reload_policy(Some(dead_port), None);
        let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        c.write_all(b"CONNECT claude.ai:443 HTTP/1.1\r\nHost: claude.ai:443\r\n\r\n").await.unwrap();
        let down = next(&mut w).await;
        assert!(down.upstream_failing);
        assert!(down.upstream_errors >= 1);

        // The local proxy answers `200` but the node is dead (closes with zero bytes back): that
        // is a failing exit too, even though the dial "succeeded".
        let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let silent_port = silent.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = silent.accept().await {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf).await;
                let _ = s.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await;
                let _ = s.read(&mut buf).await; // swallow the ClientHello, then hang up silently
            }
        });
        rt.reload_policy(Some(silent_port), None);
        let mut ad = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        ad.write_all(b"CONNECT ads.example.com:443 HTTP/1.1\r\nHost: ads.example.com:443\r\n\r\n").await.unwrap();
        let mut resp = [0u8; 128];
        let _ = ad.read(&mut resp).await.unwrap();
        let _ = ad.write_all(b"hello").await;
        assert_eq!(ad.read(&mut resp).await.unwrap(), 0, "rejected non-Claude host closes");
        let mut c2 = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        c2.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n").await.unwrap();
        let _ = c2.read(&mut resp).await.unwrap();
        c2.write_all(b"hello").await.unwrap();
        let silent_down = next(&mut w).await;
        assert!(silent_down.upstream_failing);
        assert_eq!(silent_down.upstream_errors, down.upstream_errors + 1, "only the Claude tunnel counts");

        // Node back: the `200` alone proves nothing; the node's FIRST byte flips health and is pushed.
        rt.reload_policy(Some(good_upstream), None);
        let mut ok = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        ok.write_all(b"CONNECT claude.ai:443 HTTP/1.1\r\nHost: claude.ai:443\r\n\r\n").await.unwrap();
        let _ = ok.read(&mut resp).await.unwrap();
        assert!(tokio::time::timeout(Duration::from_millis(150), next_raw(&mut w)).await.is_err(), "no push on 200 alone");
        ok.write_all(b"ping").await.unwrap();
        let recovered = next(&mut w).await;
        assert!(!recovered.upstream_failing);
        let n = ok.read(&mut resp).await.unwrap();
        assert_eq!(&resp[..n], b"ping", "the peeked first byte still reaches the client");

        rt.set_mode(GateMode::TrippedDrift, Some("ip_drift".to_string()));
        let tripped = next(&mut w).await;
        assert_eq!(tripped.mode, "tripped_drift");
        assert_eq!(tripped.reason.as_deref(), Some("ip_drift"));

        rt.trigger_shutdown();
        let _ = srv.await;
    }

    #[tokio::test]
    async fn serve_watch_exits_promptly_on_trigger_shutdown() {
        let (_gate_port, rt, srv, sock) = crate::proxy_gate::tests::suite::spawn_gate_with_socket("ws").await;
        let mut w = BufReader::new(tokio::net::UnixStream::connect(&sock).await.unwrap());
        w.get_mut().write_all(b"{\"cmd\":\"watch\"}\n").await.unwrap();
        let mut line = String::new();
        tokio::time::timeout(Duration::from_secs(2), w.read_line(&mut line)).await.unwrap().unwrap();
        assert!(!line.is_empty());
        rt.trigger_shutdown();
        // Watch task must terminate and close its writer even while client keeps socket open.
        line.clear();
        let eof = tokio::time::timeout(Duration::from_secs(2), w.read_line(&mut line)).await.unwrap().unwrap();
        assert_eq!(eof, 0);
        let _ = srv.await;
    }
}
