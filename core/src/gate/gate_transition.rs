//! Publish the cut before any disk work. Port changes and ordinary trips share the same ordering.
use super::{
    format_mode_state_line, GateControlRequest, GateMode, GateRuntime, ModePersistWorker, Ordering, ShieldConfig,
};
use crate::gate_supervisor::VerifiedRoute;
use std::io;

pub(super) struct PendingCut {
    seq: u64,
    write: Option<tokio::sync::oneshot::Receiver<io::Result<()>>>,
}

impl PendingCut {
    pub(super) async fn finish(self) -> io::Result<u64> {
        tokio::task::yield_now().await;
        if let Some(rx) = self.write {
            rx.await.map_err(io::Error::other)??;
        }
        Ok(self.seq)
    }
}

impl GateRuntime {
    pub(crate) fn manual_pause_seq(&self, observed: Option<&str>) -> Option<u64> {
        let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        let token = format!("{}:{}", std::process::id(), *self.cut_tx.borrow());
        (self.fast_control().0 == GateMode::Paused
            && self.current_reason().as_deref() == Some("manual_pause")
            && observed == Some(&token))
            .then(|| self.current_mode_seq())
    }

    pub(crate) fn mark_verified_if_open(&self, seq: u64) -> bool {
        let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        if self.current_mode_seq() != seq || !self.fast_control().0.is_open() {
            return false;
        }
        // A successful independent route probe must also recover UI clients
        // that wait for a healthy upstream before initiating more traffic.
        self.note_upstream_ok();
        self.anomaly.mark_exit_verified();
        true
    }

    // Call only under mode_write, including the check for a paused or superseded transition.
    pub(super) fn begin_cut_locked(
        &self,
        mode: GateMode,
        reason: Option<String>,
        observed_ip: Option<String>,
        port: Option<u16>,
        telemetry: Option<bool>,
    ) -> PendingCut {
        let seq = self.mode_seq.fetch_add(1, Ordering::AcqRel) + 1;
        let (prev, _, _) = self.update_ctrl(|_, up, tb| (mode, port.unwrap_or(up), telemetry.unwrap_or(tb)));
        self.cut_tx.send_modify(|gen| *gen = gen.wrapping_add(1));
        let stored_reason = reason;
        if let Ok(mut g) = self.reason.write() {
            g.clone_from(&stored_reason);
        }
        if let Ok(mut g) = self.observed_exit_ip.write() {
            if port.is_some()
                || observed_ip.is_some()
                || prev.is_open()
                || stored_reason.as_deref() == Some("exit_verifying")
            {
                *g = observed_ip;
            }
        }
        if prev.is_open() {
            self.flap_guard.record_trip(stored_reason.as_deref());
        }
        self.anomaly.clear_verified();
        crate::shield_events::record_gate_transition(prev.is_open(), false, stored_reason.as_deref());
        self.event_notify.notify_one();
        self.bump_signal();
        let write = self.mode_state_path.as_ref().map(|path| {
            let boot = crate::pf_guard::current_boot_session_uuid();
            let bytes = format_mode_state_line(&boot, mode, stored_reason.as_deref()).into_bytes();
            ModePersistWorker::enqueue_or_sync(&self.persist_worker, path, bytes, true)
        });
        PendingCut { seq, write }
    }

    pub(super) async fn reload_checked(&self, req: &GateControlRequest) -> io::Result<()> {
        let (port, telemetry) = match (req.upstream_port, req.telemetry_block_enabled) {
            (Some(port), Some(block)) => (port, block),
            _ => {
                let verifier = self.verifier();
                let cfg = tokio::task::spawn_blocking(move || {
                    verifier.map_or_else(ShieldConfig::load, |v| v.fresh_config())
                })
                .await
                .map_err(io::Error::other)?;
                (
                    req.upstream_port.unwrap_or(cfg.proxy_port),
                    req.telemetry_block_enabled.unwrap_or(cfg.gate_block_telemetry),
                )
            }
        };
        if !crate::vpn::valid_upstream(port, self.gate_port()) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "无效上游端口"));
        }
        let pending = {
            let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
            let (mode, old, _) = self.fast_control();
            if old == port {
                self.reload_policy(None, Some(telemetry));
                return Ok(());
            }
            let (hold, reason) = if mode.is_open() {
                (GateMode::FrozenSleep, Some("exit_verifying".into()))
            } else {
                (mode, self.current_reason())
            };
            self.begin_cut_locked(hold, reason, None, Some(port), Some(telemetry))
        };
        pending.finish().await.map(|_| ())
    }
}

impl GateRuntime {
    pub(crate) fn route_change_reason(&self, current: &VerifiedRoute) -> Option<&'static str> {
        self.verified_route
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .and_then(|verified| verified.change_reason(current))
    }

    pub(super) async fn connect_selected(
        &self,
        upstream: u16,
        host: &str,
        port: u16,
    ) -> Result<(tokio::net::TcpStream, Vec<u8>), String> {
        if upstream != 0 {
            return super::dial_upstream_connect(upstream, host, port).await;
        }
        let route = self
            .verified_route
            .read()
            .ok()
            .and_then(|r| r.as_ref().map(|v| v.utun.clone()))
            .ok_or(crate::vpn::UNAVAILABLE)?;
        crate::vpn::dial(host, port, super::UPSTREAM_CONNECT_TIMEOUT, route).await
    }

    pub(crate) async fn try_open_checked_async(
        &self,
        expected_seq: Option<u64>,
        refuse_paused: bool,
        upstream_port: Option<u16>,
        telemetry_block: Option<bool>,
    ) -> std::io::Result<bool> {
        self.open_with_route(expected_seq, refuse_paused, upstream_port, telemetry_block, None)
            .await
    }

    pub(crate) async fn open_with_route(
        &self,
        expected_seq: Option<u64>,
        refuse_paused: bool,
        upstream_port: Option<u16>,
        telemetry_block: Option<bool>,
        route: Option<VerifiedRoute>,
    ) -> io::Result<bool> {
        let transition = {
            let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
            if upstream_port.is_some_and(|p| !crate::vpn::valid_upstream(p, self.gate_port)) {
                return Ok(false);
            }
            if upstream_port.unwrap_or(self.fast_control().1) == 0 && route.is_none() {
                return Ok(false);
            }
            if *self.shutdown_tx.borrow()
                || expected_seq.is_some_and(|s| self.mode_seq.load(Ordering::Acquire) != s)
                || (refuse_paused && self.fast_control().0 == GateMode::Paused)
            {
                return Ok(false);
            }
            // A late UI recheck can finish just after autonomous recovery. An
            // identical verified open must not invalidate in-flight connections.
            let (mode, port, telemetry) = self.fast_control();
            let previous = self.verified_route.read().unwrap_or_else(|p| p.into_inner());
            let change = previous.as_ref().zip(route.as_ref()).filter(|_| mode.is_open());
            if let Some(reason) = change.and_then(|(old, new)| old.change_reason(new)) {
                Err(self.begin_cut_locked(GateMode::TrippedDrift, Some(reason.into()), None, None, None))
            } else if change.is_some() && expected_seq.is_some() && upstream_port == Some(port) {
                self.note_upstream_ok();
                if telemetry_block.unwrap_or(telemetry) != telemetry {
                    self.reload_policy(None, telemetry_block);
                }
                return Ok(true);
            } else {
                let seq = self.mode_seq.fetch_add(1, Ordering::AcqRel) + 1;
                let rx = self.mode_state_path.as_ref().map(|path| {
                    let bytes =
                        format_mode_state_line(&crate::pf_guard::current_boot_session_uuid(), GateMode::Open, None)
                            .into_bytes();
                    ModePersistWorker::enqueue_or_sync(&self.persist_worker, path, bytes, false)
                });
                Ok((seq, rx))
            }
        };
        let (seq, rx) = match transition {
            Ok(open) => open,
            Err(cut) => {
                cut.finish().await?;
                return Ok(false);
            }
        };
        if let Some(rx) = rx {
            rx.await.map_err(std::io::Error::other)??;
        }
        let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        if self.mode_seq.load(Ordering::Acquire) != seq
            || (refuse_paused && self.fast_control().0 == GateMode::Paused)
        {
            return Ok(false);
        }
        if route.is_some() { self.note_upstream_ok(); }
        *self.verified_route.write().unwrap_or_else(|p| p.into_inner()) = route;
        self.reload_policy(upstream_port, telemetry_block);
        let (prev, _, _) = self.update_ctrl(|_, up, tb| (GateMode::Open, up, tb));
        if let Ok(mut g) = self.reason.write() {
            *g = None;
        }
        if let Ok(mut g) = self.observed_exit_ip.write() {
            *g = None;
        }
        self.anomaly.reset();
        crate::shield_events::record_gate_transition(prev.is_open(), true, None);
        self.event_notify.notify_one();
        self.bump_signal();
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn rapid_switch_same_port_change_must_cut_before_adopting_a_new_baseline() {
        use crate::gate_supervisor::{apply_ipc_open, spawn_gate_supervisor, GateVerifierConfig};
        use std::time::Duration;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let home = crate::TestTempPath(std::env::temp_dir().join(format!("cs-route-{}", std::process::id())));
        let cfg = ShieldConfig::from_home(home.to_path_buf());
        std::fs::create_dir_all(&cfg.config_dir).unwrap();
        let expected = cfg.config_dir.join("expected_ip");
        std::fs::write(&expected, "192.0.2.1").unwrap();
        std::fs::write(cfg.config_dir.join("proxy_port"), port.to_string()).unwrap();
        let path = expected.clone();
        let proxy = tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                let mut buf = [0; 2048];
                if !matches!(s.read(&mut buf).await, Ok(n) if n > 0) {
                    continue;
                }
                let ip = std::fs::read_to_string(&path).unwrap();
                let body = format!("ip={ip}\nloc=US\ncolo=LAX\n");
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                s.write_all(response.as_bytes()).await.unwrap();
            }
        });
        let verifier = Arc::new(GateVerifierConfig {
            home_dir: home.to_path_buf(),
            trace_url_override: Some("http://probe.invalid/cdn-cgi/trace".into()),
            mihomo_override: None,
            utun_override: Some(Arc::new(std::collections::BTreeMap::new)),
        });
        let rt = GateRuntime::new_for_config(&verifier.fresh_config());
        rt.set_verifier(Arc::clone(&verifier));
        let request = GateControlRequest {
            cmd: "open".into(),
            reason: None,
            upstream_port: None,
            telemetry_block_enabled: None,
            observed_exit_ip: None,
        };
        // A resume button is valid for exactly the pause the user saw.
        let resume = || GateControlRequest {
            cmd: "resume_manual".into(),
            reason: Some(format!("{}:{}", std::process::id(), rt.status_brief().cut_revision.unwrap())),
            upstream_port: None,
            telemetry_block_enabled: None,
            observed_exit_ip: None,
        };
        rt.set_mode(GateMode::Paused, Some("space_switch".into()));
        assert!(!apply_ipc_open(&rt, &resume(), false).await.0);
        rt.set_mode(GateMode::Paused, Some("manual_pause".into()));
        let stale = resume();
        rt.set_mode(GateMode::Paused, Some("manual_pause".into()));
        assert!(!apply_ipc_open(&rt, &stale, false).await.0);
        assert_eq!(rt.fast_control().0, GateMode::Paused);
        assert!(apply_ipc_open(&rt, &resume(), false).await.0);
        assert!(rt.fast_control().0.is_open());

        for (index, phase) in ["recheck", "connect", "supervisor"].into_iter().enumerate() {
            assert!(apply_ipc_open(&rt, &request, false).await.0);
            let cut = rt.subscribe_cut();
            std::fs::write(&expected, format!("192.0.2.{}", index + 2)).unwrap();
            ShieldConfig::invalidate_cache();
            match phase {
                "recheck" => assert!(!apply_ipc_open(&rt, &request, false).await.0),
                "connect" => assert!(!crate::gate_sentinel::fence_claude_pre_connect(&rt, port).await),
                _ => {
                    let supervisor =
                        spawn_gate_supervisor(Arc::clone(&rt), Arc::clone(&verifier), Duration::from_secs(10));
                    tokio::time::timeout(Duration::from_secs(2), cut.clone().changed())
                        .await
                        .unwrap()
                        .unwrap();
                    rt.trigger_shutdown();
                    supervisor.await.unwrap();
                }
            }
            assert!(!rt.fast_control().0.is_open());
            assert_eq!(rt.current_reason().as_deref(), Some("route_changed"));
            assert!(cut.has_changed().unwrap());
        }
        proxy.abort();
    }

    #[tokio::test]
    async fn duplicate_verified_open_preserves_inflight_connect_but_never_supersedes_a_cut() {
        let rt = GateRuntime::new(17897, 7897, true);
        let route = Some(VerifiedRoute::default());
        rt.set_mode(GateMode::FrozenSleep, Some("exit_verifying".into()));
        assert!(rt
            .open_with_route(Some(rt.current_mode_seq()), true, Some(7897), None, route.clone())
            .await
            .unwrap());
        let connect_seq = rt.current_mode_seq();
        assert!(rt
            .open_with_route(Some(connect_seq), true, Some(7897), None, route.clone())
            .await
            .unwrap());
        rt.note_upstream_error();
        assert!(rt.status().upstream_failing);
        assert!(rt.mark_verified_if_open(connect_seq));
        assert!(!rt.status().upstream_failing);
        rt.note_upstream_error();
        rt.set_mode(GateMode::FrozenSleep, Some("exit_verifying".into()));
        assert!(!rt
            .open_with_route(Some(connect_seq), true, Some(7897), None, route)
            .await
            .unwrap());
        assert!(!rt.mark_verified_if_open(connect_seq));
        assert!(rt.status().upstream_failing);
    }
}
