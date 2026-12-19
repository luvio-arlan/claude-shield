use super::{blocking, config, err, Reply};
use claude_shield_core::{
    self as core, detect, guard, patrol,
    probe::{ProbePool, ProbePreempt},
    purity, GateJson, TelemetryJson,
};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::{mpsc, oneshot};

#[derive(Clone, Default, Serialize)]
pub struct CachedSnapshotPayload {
    pub telemetry: Option<serde_json::Value>,
    pub purity: Option<purity::PurityReport>,
}

enum ProbeJob {
    Telemetry {
        light: bool,
        reset: bool,
        skip_api: bool,
        /// `ProbePreempt::mark` at enqueue: an urgent check fired later supersedes this routine tick.
        mark: u64,
        reply: oneshot::Sender<Reply<TelemetryJson>>,
    },
    Gate {
        reset: bool,
        reply: oneshot::Sender<GateJson>,
    },
}

pub struct Engine {
    tx: mpsc::Sender<ProbeJob>,
    preempt: Arc<ProbePreempt>,
    cache: Arc<Mutex<CachedSnapshotPayload>>,
}

impl Engine {
    pub fn start() -> std::io::Result<Self> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (tx, mut rx) = mpsc::channel(16);
        let preempt = Arc::new(ProbePreempt::default());
        let worker_preempt = Arc::clone(&preempt);
        let cache = Arc::new(Mutex::new(CachedSnapshotPayload::default()));
        let worker_cache = Arc::clone(&cache);
        std::thread::Builder::new()
            .name("shield-probes".into())
            .spawn(move || {
                rt.block_on(async move {
                    let mut pool = ProbePool::new(&config());
                    while let Some(job) = rx.recv().await {
                        let cfg = config();
                        match job {
                            ProbeJob::Telemetry {
                                light,
                                reset,
                                skip_api,
                                mark,
                                reply,
                            } => {
                                let observed_ms = core::exit_lease::current_unix_ms();
                                let lease_epoch = core::exit_lease::current_lease_epoch();
                                let defenses = spawn_defenses_audit(&cfg);
                                let net = if light {
                                    pool.probe_light_preemptible(
                                        &cfg,
                                        reset,
                                        skip_api,
                                        &worker_preempt,
                                        mark,
                                    )
                                    .await
                                } else {
                                    Some(pool.probe_full(&cfg, reset).await)
                                };
                                let Some(net) = net else {
                                    // Superseded by an urgent post-change check right behind it.
                                    let _ = reply.send(Err("superseded".into()));
                                    continue;
                                };
                                let payload = defenses.await.map_err(err).map(|audit| {
                                    let t = core::build_telemetry_payload(&cfg, net, audit);
                                    if let Ok(mut guard) = worker_cache.lock() {
                                        guard.telemetry = serde_json::to_value(&t).ok();
                                    }
                                    t
                                });
                                let persist_t = payload.as_ref().ok().cloned();
                                let _ = reply.send(payload);
                                if let Some(t) = persist_t {
                                    persist_telemetry_async(cfg, t, observed_ms, lease_epoch, light);
                                }
                            }
                            ProbeJob::Gate { reset, reply } => {
                                let observed_ms = core::exit_lease::current_unix_ms();
                                let lease_epoch = core::exit_lease::current_lease_epoch();
                                let start = Instant::now();
                                let (p, t, e) = pool.probe_gate(&cfg, reset).await;
                                let g = core::evaluate_gate_with_probes(
                                    &cfg,
                                    p,
                                    t,
                                    e,
                                    start.elapsed().as_millis() as u64,
                                );
                                persist_gate_and_reply(cfg, g, observed_ms, lease_epoch, reply).await;
                            }
                        }
                    }
                })
            })?;
        Ok(Self { tx, preempt, cache })
    }
    /// Supersede the routine light tick in flight (urgent route change / gate push).
    pub fn preempt(&self) {
        self.preempt.fire();
    }
    pub fn store_purity(&self, report: &purity::PurityReport) {
        if let Ok(mut guard) = self.cache.lock() {
            guard.purity = Some(report.clone());
        }
    }
    pub fn cached(&self) -> CachedSnapshotPayload {
        match self.cache.lock() {
            Ok(g) => g.clone(),
            Err(_) => CachedSnapshotPayload::default(),
        }
    }
    pub async fn telemetry(
        &self,
        light: bool,
        reset: bool,
        skip_api: bool,
    ) -> Reply<TelemetryJson> {
        let (reply, rx) = oneshot::channel();
        if reset {
            self.preempt.fire();
        }
        let mark = self.preempt.mark();
        self.tx
            .send(ProbeJob::Telemetry {
                light,
                reset,
                skip_api,
                mark,
                reply,
            })
            .await
            .map_err(err)?;
        rx.await.map_err(err)?
    }
    pub(crate) async fn gate(&self, reset: bool) -> Reply<GateJson> {
        let (reply, rx) = oneshot::channel();
        self.preempt.fire();
        self.tx
            .send(ProbeJob::Gate { reset, reply })
            .await
            .map_err(err)?;
        rx.await.map_err(err)
    }
}

#[tauri::command]
pub async fn get_cached_snapshot(
    engine: tauri::State<'_, Engine>,
) -> Reply<CachedSnapshotPayload> {
    Ok(engine.cached())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_telemetry(
    engine: tauri::State<'_, Engine>,
    light: Option<bool>,
    reset_pool: Option<bool>,
    skip_api: Option<bool>,
) -> Reply<TelemetryJson> {
    engine
        .telemetry(
            light.unwrap_or(false),
            reset_pool.unwrap_or(false),
            skip_api.unwrap_or(false),
        )
        .await
}
#[tauri::command(rename_all = "snake_case")]
pub async fn evaluate_gate(
    engine: tauri::State<'_, Engine>,
    reset_pool: Option<bool>,
) -> Reply<GateJson> {
    engine.gate(reset_pool.unwrap_or(false)).await
}
#[tauri::command]
pub async fn get_defenses() -> Reply<guard::LocalDefenseAudit> {
    blocking(|| guard::audit_local_defenses(&config())).await
}
#[tauri::command]
pub async fn run_purity_audit(
    engine: tauri::State<'_, Engine>,
) -> Reply<purity::PurityReport> {
    let report = purity::run_purity_audit(&config()).await;
    engine.store_purity(&report);
    Ok(report)
}
#[tauri::command(rename_all = "snake_case")]
pub async fn run_patrol(notify: Option<bool>, auto_kill: Option<bool>) -> patrol::PatrolReport {
    patrol::run_daily_patrol(
        &config(),
        notify.unwrap_or(false),
        auto_kill.unwrap_or(false),
    )
    .await
}
#[tauri::command(rename_all = "snake_case")]
pub async fn detect_environment(preferred_port: Option<u16>) -> detect::DetectResult {
    detect::detect_environment(&config(), preferred_port).await
}
#[tauri::command(rename_all = "snake_case")]
pub async fn launch_desktop(
    engine: tauri::State<'_, Engine>,
    skip_gate: Option<bool>,
    verified_ip: Option<String>,
) -> Reply<guard::LaunchDesktopOutcome> {
    let freshly_verified = skip_gate != Some(true);
    let ip = if !freshly_verified {
        verified_ip
    } else {
        let reset = blocking(|| {
            let cfg = config();
            cfg.gate_enabled && core::gate_ipc::query_gate_status_brief(&cfg).mode != "open"
        })
        .await
        .unwrap_or(false);
        let gate = engine.gate(reset).await?;
        if !gate.ok {
            return Ok(guard::LaunchDesktopOutcome {
                ok: false,
                already_running: false,
                pid: None,
                message: gate.error.unwrap_or_else(|| "出口校验失败".into()),
            });
        }
        Some(gate.proxy_ip)
    };
    blocking(move || {
        let cfg = config();
        if cfg.gate_enabled && ip.as_deref() == Some(cfg.expected_ip.as_str()) {
            let should_open = freshly_verified || {
                let st = core::gate_ipc::query_gate_status_brief(&cfg);
                st.running && matches!(st.mode.as_str(), "tripped_drift" | "frozen_sleep")
            };
            if should_open {
                let _ = core::gate_ipc::ensure_gate_open_after_verified_exit(&cfg, "launch_verified");
            }
        }
        guard::spawn_hardened_claude_desktop(&cfg, ip.as_deref())
    })
    .await
}

fn spawn_defenses_audit(
    cfg: &core::config::ShieldConfig,
) -> tokio::task::JoinHandle<guard::LocalDefenseAudit> {
    let audit_cfg = cfg.clone();
    tokio::task::spawn_blocking(move || guard::audit_local_defenses(&audit_cfg))
}

fn persist_telemetry_async(
    cfg: core::config::ShieldConfig,
    snapshot: TelemetryJson,
    observed_ms: u64,
    lease_epoch: u64,
    light: bool,
) {
    tokio::task::spawn_blocking(move || {
        core::exit_lease::sync_verified_exit_lease_from_telemetry_at(
            &cfg,
            &snapshot,
            observed_ms,
            Some(lease_epoch),
        );
        if !light && !core::exit_lease::is_timestamp_revoked(&cfg, observed_ms) {
            cfg.write_cache_json("last_telemetry.json", &snapshot);
        }
    });
}

async fn persist_gate_and_reply(
    cfg: core::config::ShieldConfig,
    gate: GateJson,
    observed_ms: u64,
    lease_epoch: u64,
    reply: oneshot::Sender<GateJson>,
) {
    let persist_g = gate.clone();
    let _ = tokio::task::spawn_blocking(move || {
        core::exit_lease::sync_verified_exit_lease_from_gate_at(
            &cfg,
            &persist_g,
            observed_ms,
            Some(lease_epoch),
        );
    })
    .await;
    let _ = reply.send(gate);
}
