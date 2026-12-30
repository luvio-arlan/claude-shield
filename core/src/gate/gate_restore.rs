//! One restore policy for IPC, manual checks and autonomous recovery.
use super::*;
use crate::gate_sentinel::{
    direct_tun_compatible, fetch_direct_system_trace, CLAUDE_TRACE_URLS, TRANSIT_PROBE_TIMEOUT,
};

const POST_TRIP_OBSERVE_TIMEOUT: Duration = Duration::from_millis(1800);

/// Post-cut evidence is a neutral system-path sample only. Never reconnect to a
/// service through the very proxy or split route that just failed verification.
pub async fn observe_exit_ip_after_trip(
    verifier: &GateVerifierConfig,
    upstream_port: u16,
) -> Option<String> {
    if upstream_port == 0 { return None; }
    let dc = build_warm_direct_client(Duration::from_millis(900)).ok()?;
    let deadline = Instant::now() + POST_TRIP_OBSERVE_TIMEOUT;
    let observed = fetch_trace(&dc, verifier.trace_url_override.as_deref(), &[DIRECT_SAFE_TRACE_URL], deadline).await;
    Some(observed.map_or_else(|| "unreachable".into(), |t| t.0))
}

struct RestoreSnapshot {
    cfg: ShieldConfig,
    profile: crate::profiles::IdentityProfile,
    control: Option<MihomoControlState>,
    backend: ProxyBackendInfo,
    listener: Option<BackendListenerIdentity>,
    utun: BTreeMap<String, Vec<Ipv4Addr>>,
    topology: BTreeMap<String, Vec<Ipv4Addr>>,
}

// Profile files, optional controller reads and listener inspection must not block TCP resets.
async fn restore_snapshot(
    verifier: &GateVerifierConfig,
    port: u16,
) -> Result<RestoreSnapshot, Box<ExitVerifyFailure>> {
    let v = verifier.clone();
    tokio::task::spawn_blocking(move || {
        let cfg = v.fresh_config();
        if cfg.proxy_port != port { return None; }
        let profile = active_profile(&cfg);
        let group = profile.mihomo_group.as_deref();
        let control = bound_control_state(&cfg, v.mihomo_override.as_ref(), true).ok()?;
        let (backend, listener) = capture_backend_snapshot(port, control.as_ref(), group);
        let (utun, topology) = v.snapshot_interfaces();
        Some(RestoreSnapshot {
            cfg,
            profile,
            control,
            backend,
            listener,
            utun,
            topology,
        })
    })
    .await.ok().flatten()
    .ok_or_else(|| {
        Box::new(ExitVerifyFailure {
            reason: "network_unverified",
            observed_exit_ip: None,
            expected_ip: None,
            backend: port_only_backend(port, None),
            message: "无法读取网络状态，保持关闭".into(),
        })
    })
}

/// Mandatory live exit-IP check through the selected proxy or bound VPN before `gate_restore`.
pub async fn verify_exit_for_restore(
    verifier: &GateVerifierConfig,
    upstream_port: u16,
) -> Result<VerifiedExit, Box<ExitVerifyFailure>> {
    verify_exit_for_restore_with_client(verifier, upstream_port, None, None).await
}
pub(crate) async fn verify_exit_for_restore_with_client(
    verifier: &GateVerifierConfig,
    upstream_port: u16,
    warm_client: Option<&reqwest::Client>,
    previous_reason: Option<&str>,
) -> Result<VerifiedExit, Box<ExitVerifyFailure>> {

    let lease_epoch = crate::exit_lease::current_lease_epoch();
    let start = restore_snapshot(verifier, upstream_port).await?;
    let cfg = start.cfg;
    let backend = start.backend;
    let bound_group = start.profile.mihomo_group.as_deref();
    let fail =
        |reason: &'static str, observed: Option<String>, exp: Option<String>, msg: String| {
            Err(Box::new(ExitVerifyFailure {
                reason,
                observed_exit_ip: observed,
                expected_ip: exp,
                backend: backend.clone(),
                message: msg,
            }))
        };
    if !cfg.is_ip_configured() {
        return fail(
            "unknown_exit",
            None,
            None,
            "未配置期望出口 IP，拒绝恢复放行".to_string(),
        );
    }
    if let Some(ref state) = start.control {
        if let Some(reason) = check_mihomo_violation(state, bound_group, None) {
            let observed = observe_exit_ip_after_trip(verifier, upstream_port).await;
            return fail(reason, observed, Some(cfg.expected_ip),
                "代理处于直连模式或策略无法确认，保持关闭".into());
        }
    }

    // When a client reloads, rule/global can alternate while GLOBAL is still DIRECT.
    // Wait out the short safe interval before sending service probes, then re-snapshot.
    let settled_delay = upstream_port != 0 && matches!(previous_reason, Some("direct_mode" | "route_changed" | "binding_changed"));
    if settled_delay {
        tokio::time::sleep(Duration::from_millis(2250)).await;
        let settled = restore_snapshot(verifier, upstream_port).await?;
        if let Some(reason) = settled.control.as_ref().and_then(|s| check_mihomo_violation(s, bound_group, None)) {
            return fail(reason, None, Some(cfg.expected_ip), "代理策略尚未稳定，保持关闭".into());
        }
        if settled.backend != backend || settled.listener != start.listener || settled.utun != start.utun
            || settled.topology != start.topology || settled.cfg.expected_ip != cfg.expected_ip
            || settled.cfg.proxy_port != upstream_port || settled.profile.id != start.profile.id
        {
            return fail("route_changed", None, Some(cfg.expected_ip), "出口配置尚未稳定，保持关闭".into());
        }
    }
    let observed_at = crate::exit_lease::current_unix_ms();
    let verify_budget = if settled_delay { Duration::from_millis(3200) } else { RESTORE_VERIFY_TIMEOUT };
    let deadline = Instant::now() + verify_budget;
    let built;
    let client = match warm_client.filter(|_| upstream_port != 0) {
        Some(c) => c,
        None => match build_warm_proxy_client(upstream_port, verify_budget) {
            Ok(c) => {
                built = c;
                &built
            }
            Err(_) => {
                return fail(
                    "unknown_exit",
                    None,
                    Some(cfg.expected_ip),
                    "无法初始化代理出口校验客户端，拒绝恢复放行".to_string(),
                )
            }
        },
    };
    // A proxy-mode canary is independent; in VPN mode it must be bound to
    // the same tunnel. A raw physical-interface probe is never a VPN fallback.
    let check_tun = verifier.trace_url_override.is_none();
    let has_active_tun = !start.utun.is_empty();
    let expected_for_tun = cfg.expected_ip.clone();
    let direct = async {
        if !check_tun {
            return None;
        }
        let system_client = || if upstream_port == 0 {
            build_warm_proxy_client(0, TRANSIT_PROBE_TIMEOUT).ok()
        } else {
            build_warm_direct_client(TRANSIT_PROBE_TIMEOUT).ok()
        };
        let client = system_client()?;
        let first = fetch_direct_system_trace(
            &client,
            upstream_port,
            &expected_for_tun,
            has_active_tun,
            Instant::now() + TRANSIT_PROBE_TIMEOUT,
        )
        .await;
        if first.is_some() {
            return first;
        }
        let retry_client = system_client()?;
        fetch_direct_system_trace(
            &retry_client,
            upstream_port,
            &expected_for_tun,
            has_active_tun,
            Instant::now() + TRANSIT_PROBE_TIMEOUT,
        )
        .await
    };
    let probe = fetch_trace(
        client,
        verifier.trace_url_override.as_deref(),
        CLAUDE_TRACE_URLS,
        deadline,
    );
    let (probed, tun) = tokio::join!(probe, direct);
    let Some((exit_ip, loc, colo)) = probed else {
        return fail(
            "offline",
            Some("unreachable".into()),
            Some(cfg.expected_ip),
            if upstream_port == 0 { crate::vpn::UNAVAILABLE.into() } else {
                format!("无法经由本地代理 127.0.0.1:{} 校验真实出口 IP，拒绝恢复放行", upstream_port)
            },
        );
    };
    if exit_ip != cfg.expected_ip {
        let msg = format!(
            "出口 IP 校验未通过（实际: {}，期望: {}），拒绝恢复放行",
            exit_ip, cfg.expected_ip
        );
        return fail("drift", Some(exit_ip), Some(cfg.expected_ip), msg);
    }
    let Some(country) = loc.as_deref() else {
        return fail(
            "unknown_exit",
            Some(exit_ip),
            Some(cfg.expected_ip),
            "出口地区核验结果不完整，保持关闭".into(),
        );
    };
    if !is_region_supported(country) {
        return fail(
            "drift",
            Some(exit_ip),
            Some(cfg.expected_ip),
            format!("出口地区 ({country}) 不受支持，保持关闭"),
        );
    }
    if check_tun && tun.is_none() {
        return fail(
            "offline",
            None,
            Some(cfg.expected_ip),
            "系统通道未能完成核验，保持关闭".into(),
        );
    }
    if let Some((ref dip, ref dloc, _)) = tun {
        if !dloc.as_deref().is_some_and(is_region_supported) {
            return fail(
                "tun_region_leak",
                Some(dip.clone()),
                Some(cfg.expected_ip),
                "系统全局通道出口地区不受支持，保持关闭".into(),
            );
        }
    }
    if !direct_tun_compatible(&exit_ip, tun.as_ref()) {
        return fail(
            "route_changed",
            tun.map(|t| t.0),
            Some(cfg.expected_ip),
            "系统通道与当前出口不一致，保持关闭".into(),
        );
    }
    // A successful web trace does not verify a separately routed API hostname.
    if let Err(api) = crate::service_route::verify_api(upstream_port, &cfg.expected_ip, verifier.trace_url_override.as_deref()).await {
        return fail(api.reason, api.observed_ip, Some(cfg.expected_ip), api.message);
    }
    let end = restore_snapshot(verifier, upstream_port).await?;
    if let Some(reason) = end.control.as_ref().and_then(|s| check_mihomo_violation(s, bound_group, None)) {
        return fail(reason, None, Some(cfg.expected_ip), "核验期间代理策略不安全，保持关闭".into());
    }
    if end.cfg.expected_ip != cfg.expected_ip
        || end.cfg.proxy_port != upstream_port
        || end.profile.id != start.profile.id
        || end.profile.mihomo_group != start.profile.mihomo_group
        || end.profile.mihomo_node != start.profile.mihomo_node
        || end.backend.selected_node != backend.selected_node
        || end.backend.mihomo_mode != backend.mihomo_mode
        || end.listener != start.listener
        || end.utun != start.utun
        || end.topology != start.topology
        || cfg.proxy_port != upstream_port
    {
        return fail(
            "route_changed",
            Some(exit_ip),
            Some(end.cfg.expected_ip),
            "核验期间出口配置已变化，等待重新核验".into(),
        );
    }
    Ok(VerifiedExit {
        vpn_route: (upstream_port == 0).then_some(end.utun),
        exit_ip,
        expected_ip: cfg.expected_ip,
        loc,
        colo,
        backend,
        observed_at,
        lease_epoch,
    })
}

/// Check controller state independently of the IP lease, including the fresh-lease
/// path. Non-Mihomo proxies still require the normal two-path exit verification.
async fn unsafe_route(cfg: ShieldConfig, ctl: Option<Controller>) -> Option<&'static str> {
    tokio::task::spawn_blocking(move || {
        let state = bound_control_state(&cfg, ctl.as_ref(), true);
        match state {
            Ok(Some(state)) => check_mihomo_violation(&state, active_profile(&cfg).mihomo_group.as_deref(), None),
            Err(()) => Some("network_unverified"),
            Ok(None) => None,
        }
    }).await.unwrap_or(Some("network_unverified"))
}

pub(crate) async fn block_service_probe(cfg: &ShieldConfig) -> bool {
    if !crate::aegis_install::is_real_home(cfg) { return false; }
    unsafe_route(cfg.clone(), None).await.is_some()
}

pub(crate) async fn check_connect_policy(
    rt: &Arc<GateRuntime>, verifier: &Arc<GateVerifierConfig>, port: u16,
) -> bool {
    const POLICY_CACHE_TTL: Duration = Duration::from_millis(500);
    type PolicyCacheSlot = std::sync::Mutex<Option<(usize, u64, u16, Instant)>>;
    static POLICY_OK_CACHE: std::sync::OnceLock<PolicyCacheSlot> = std::sync::OnceLock::new();

    let seq = rt.current_mode_seq();
    if !rt.fast_control().0.is_open() { return false; }
    let rt_id = Arc::as_ptr(rt) as usize;
    let cache = POLICY_OK_CACHE.get_or_init(|| std::sync::Mutex::new(None));
    if !rt.anomaly().needs_pre_connect_fence() {
        if let Ok(g) = cache.lock() {
            if let Some((id, cached_seq, cached_port, at)) = *g {
                if id == rt_id && cached_seq == seq && cached_port == port && at.elapsed() < POLICY_CACHE_TTL {
                    return true;
                }
            }
        }
    }
    let mut cut = rt.subscribe_cut();
    let v_cfg = Arc::clone(verifier);
    let cfg_res = tokio::select! {
        biased;
        _ = cut.changed() => return false,
        res = tokio::task::spawn_blocking(move || v_cfg.fresh_config()) => res,
    };
    let Ok(cfg) = cfg_res else { return false };
    // A queued fresh probe re-reads and validates the binding under the singleflight
    // lock. Do not start an out-of-band trip/audit while waiting for that lock.
    if !rt.anomaly().needs_pre_connect_fence() && (!cfg.is_ip_configured() || cfg.proxy_port != port) {
        trip_from_supervisor_observed(rt, verifier, Some(seq), "route_changed", port, port_only_backend(port, None), None).await;
        return false;
    }
    let reason = tokio::select! {
        biased;
        _ = cut.changed() => return false,
        result = unsafe_route(cfg, verifier.mihomo_override.clone()) => result,
    };
    if let Some(reason) = reason {
        trip_from_supervisor(rt, verifier, Some(seq), reason, port, port_only_backend(port, None), None).await;
        return false;
    }
    let ok = rt.current_mode_seq() == seq && rt.fast_control().0.is_open();
    if ok {
        if let Ok(mut g) = cache.lock() { *g = Some((rt_id, seq, port, Instant::now())); }
    }
    ok
}
