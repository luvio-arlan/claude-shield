use super::{blocking, config, err, Reply};
use claude_shield_core::{
    self as core, detect, guard, patrol, probe::ProbePool, purity, GateJson, TelemetryJson,
};
use std::time::Instant;
use tokio::sync::{mpsc, oneshot};

enum ProbeJob {
    Telemetry {
        light: bool,
        reset: bool,
        skip_api: bool,
        reply: oneshot::Sender<Reply<TelemetryJson>>,
    },
    Gate {
        reset: bool,
        reply: oneshot::Sender<GateJson>,
    },
}

pub struct Engine(mpsc::Sender<ProbeJob>);

impl Engine {
    pub fn start() -> std::io::Result<Self> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (tx, mut rx) = mpsc::channel(16);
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
                                reply,
                            } => {
                                let audit_cfg = cfg.clone();
                                let defenses = tokio::task::spawn_blocking(move || {
                                    guard::audit_local_defenses(&audit_cfg)
                                });
                                let net = if light {
                                    pool.probe_light_opts(&cfg, reset, skip_api).await
                                } else {
                                    pool.probe_full(&cfg, reset).await
                                };
                                let payload = defenses.await.map_err(err).map(|audit| {
                                    let t = core::build_telemetry_payload(&cfg, net, audit);
                                    core::exit_lease::sync_verified_exit_lease_from_telemetry(
                                        &cfg, &t,
                                    );
                                    if !light {
                                        cfg.write_cache_json("last_telemetry.json", &t);
                                    }
                                    t
                                });
                                let _ = reply.send(payload);
                            }
                            ProbeJob::Gate { reset, reply } => {
                                let start = Instant::now();
                                let (p, t, e) = pool.probe_gate(&cfg, reset).await;
                                let g = core::evaluate_gate_with_probes(
                                    &cfg,
                                    p,
                                    t,
                                    e,
                                    start.elapsed().as_millis() as u64,
                                );
                                core::exit_lease::sync_verified_exit_lease_from_gate(&cfg, &g);
                                let _ = reply.send(g);
                            }
                        }
                    }
                })
            })?;
        Ok(Self(tx))
    }
    pub async fn telemetry(
        &self,
        light: bool,
        reset: bool,
        skip_api: bool,
    ) -> Reply<TelemetryJson> {
        let (reply, rx) = oneshot::channel();
        self.0
            .send(ProbeJob::Telemetry {
                light,
                reset,
                skip_api,
                reply,
            })
            .await
            .map_err(err)?;
        rx.await.map_err(err)?
    }
    pub(super) async fn gate(&self, reset: bool) -> Reply<GateJson> {
        let (reply, rx) = oneshot::channel();
        self.0
            .send(ProbeJob::Gate { reset, reply })
            .await
            .map_err(err)?;
        rx.await.map_err(err)
    }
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
pub async fn run_purity_audit() -> purity::PurityReport {
    purity::run_purity_audit(&config()).await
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
    let ip = if skip_gate == Some(true) {
        verified_ip
    } else {
        let gate = engine.gate(false).await?;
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
    blocking(move || guard::spawn_hardened_claude_desktop(&config(), ip.as_deref())).await
}
