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
            if port.is_some() || observed_ip.is_some() || prev.is_open() {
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
                let cfg = tokio::task::spawn_blocking(ShieldConfig::load)
                    .await
                    .map_err(io::Error::other)?;
                (
                    req.upstream_port.unwrap_or(cfg.proxy_port),
                    req.telemetry_block_enabled
                        .unwrap_or(cfg.gate_block_telemetry),
                )
            }
        };
        if port == 0 || port == self.gate_port() {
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
