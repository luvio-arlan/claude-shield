//! Publish the cut before any disk work. Port changes and ordinary trips share the same ordering.
use super::{
    format_mode_state_line, GateControlRequest, GateMode, GateRuntime, ModePersistWorker, Ordering,
    ShieldConfig,
};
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
    pub(crate) fn mark_verified_if_open(&self, seq: u64) -> bool {
        let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        if self.current_mode_seq() != seq || !self.fast_control().0.is_open() {
            return false;
        }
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
        let prev =
            self.update_ctrl(|_, up, tb| (mode, port.unwrap_or(up), telemetry.unwrap_or(tb)));
        self.cut_tx.send_modify(|gen| *gen = gen.wrapping_add(1));
        let stored_reason = reason;
        if let Ok(mut g) = self.reason.write() {
            g.clone_from(&stored_reason);
        }
        if let Ok(mut g) = self.observed_exit_ip.write() {
            if port.is_some() || observed_ip.is_some() || prev.is_open() || stored_reason.as_deref() == Some("exit_verifying") {
                *g = observed_ip;
            }
        }
        if prev.is_open() {
            self.flap_guard.record_trip(stored_reason.as_deref());
        }
        self.anomaly.clear_verified();
        crate::shield_events::record_gate_transition(
            prev.is_open(),
            false,
            stored_reason.as_deref(),
        );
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
                    req.telemetry_block_enabled
                        .unwrap_or(cfg.gate_block_telemetry),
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
    // A switch can occur between restore verification and the supervisor's
    // first sample. Retain the verified tunnel set even for a local proxy.
    pub(crate) fn utun_changed_since_open(&self, current: &crate::vpn::Route) -> bool {
        self.vpn_route.read().unwrap_or_else(|p| p.into_inner())
            .as_ref().is_some_and(|verified| verified != current)
    }

    pub(super) async fn connect_selected(&self, upstream: u16, host: &str, port: u16) -> Result<(tokio::net::TcpStream, Vec<u8>), String> {
        if upstream != 0 { return super::dial_upstream_connect(upstream, host, port).await; }
        let route = self.vpn_route.read().ok().and_then(|r| r.clone()).ok_or(crate::vpn::UNAVAILABLE)?;
        crate::vpn::dial(host, port, super::UPSTREAM_CONNECT_TIMEOUT, route).await
    }

    pub(crate) async fn try_open_checked_async(
        &self,
        expected_seq: Option<u64>,
        refuse_paused: bool,
        upstream_port: Option<u16>,
        telemetry_block: Option<bool>,
    ) -> std::io::Result<bool> {
        self.open_with_route(expected_seq, refuse_paused, upstream_port, telemetry_block, None).await
    }

    pub(crate) async fn open_with_route(
        &self, expected_seq: Option<u64>, refuse_paused: bool, upstream_port: Option<u16>,
        telemetry_block: Option<bool>, vpn_route: Option<crate::vpn::Route>,
    ) -> io::Result<bool> {
        let (seq, rx) = {
            let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
            if upstream_port.is_some_and(|p| !crate::vpn::valid_upstream(p, self.gate_port)) { return Ok(false); }
            if upstream_port.unwrap_or(self.fast_control().1) == 0 && vpn_route.is_none() { return Ok(false); }
            if *self.shutdown_tx.borrow() || expected_seq.is_some_and(|s| self.mode_seq.load(Ordering::Acquire) != s)
                || (refuse_paused && self.fast_control().0 == GateMode::Paused)
            { return Ok(false); }
            // A late UI recheck can finish just after autonomous recovery. An
            // identical verified open must not invalidate in-flight connections.
            let (mode, port, telemetry) = self.fast_control();
            if mode.is_open() && expected_seq.is_some() && vpn_route.is_some()
                && upstream_port == Some(port) && telemetry_block.unwrap_or(telemetry) == telemetry
                && *self.vpn_route.read().unwrap_or_else(|p| p.into_inner()) == vpn_route
            {
                return Ok(true);
            }
            let seq = self.mode_seq.fetch_add(1, Ordering::AcqRel) + 1;
            let rx = self.mode_state_path.as_ref().map(|path| {
                let bytes = format_mode_state_line(&crate::pf_guard::current_boot_session_uuid(), GateMode::Open, None).into_bytes();
                ModePersistWorker::enqueue_or_sync(&self.persist_worker, path, bytes, false)
            });
            (seq, rx)
        };
        if let Some(rx) = rx { rx.await.map_err(std::io::Error::other)??; }
        let _serial = self.mode_write.lock().unwrap_or_else(|p| p.into_inner());
        if self.mode_seq.load(Ordering::Acquire) != seq || (refuse_paused && self.fast_control().0 == GateMode::Paused) {
            return Ok(false);
        }
        *self.vpn_route.write().unwrap_or_else(|p| p.into_inner()) = vpn_route;
        self.reload_policy(upstream_port, telemetry_block);
        let prev = self.update_ctrl(|_, up, tb| (GateMode::Open, up, tb));
        if let Ok(mut g) = self.reason.write() { *g = None; }
        if let Ok(mut g) = self.observed_exit_ip.write() { *g = None; }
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

    #[tokio::test]
    async fn duplicate_verified_open_preserves_inflight_connect_but_never_supersedes_a_cut() {
        let rt = GateRuntime::new(17897, 7897, true);
        let route = Some(crate::vpn::Route::new());
        rt.set_mode(GateMode::FrozenSleep, Some("exit_verifying".into()));
        assert!(rt.open_with_route(Some(rt.current_mode_seq()), true, Some(7897), None, route.clone()).await.unwrap());
        let connect_seq = rt.current_mode_seq();
        assert!(rt.open_with_route(Some(connect_seq), true, Some(7897), None, route.clone()).await.unwrap());
        assert!(rt.mark_verified_if_open(connect_seq));
        rt.set_mode(GateMode::FrozenSleep, Some("exit_verifying".into()));
        assert!(!rt.open_with_route(Some(connect_seq), true, Some(7897), None, route).await.unwrap());
        assert!(!rt.mark_verified_if_open(connect_seq));
    }
}
