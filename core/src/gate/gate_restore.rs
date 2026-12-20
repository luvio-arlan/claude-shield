//! One restore policy for IPC, manual checks and autonomous recovery.
use super::*;
use crate::gate_sentinel::{
    direct_tun_compatible, fetch_direct_system_trace, CLAUDE_TRACE_URLS, TRANSIT_PROBE_TIMEOUT,
};

const POST_TRIP_OBSERVE_TIMEOUT: Duration = Duration::from_millis(1800);

/// Best-effort post-cut observation of the real drifted exit IP (always called AFTER 0ms TCP RST).
/// Checks both proxy and system route, preferring whichever channel differs from `expected_ip`.
pub async fn observe_exit_ip_after_trip(
    verifier: &GateVerifierConfig,
    upstream_port: u16,
) -> Option<String> {
    if upstream_port == 0 {
        return None;
    }
    let v_cfg = verifier.clone();
    let (expected, has_tun) = tokio::task::spawn_blocking(move || {
        let cfg = v_cfg.fresh_config();
        (cfg.is_ip_configured().then_some(cfg.expected_ip), !v_cfg.snapshot_utun().is_empty())
    })
    .await
    .ok()
    .unwrap_or((None, false));
    let deadline = Instant::now() + POST_TRIP_OBSERVE_TIMEOUT;
    let override_url = verifier.trace_url_override.as_deref();
    let exp_ref = expected.as_deref().unwrap_or("");
    let proxy_fut = async {
        let pc = build_warm_proxy_client(upstream_port, Duration::from_millis(1000)).ok()?;
        fetch_trace(&pc, override_url, CLAUDE_TRACE_URLS, deadline).await.map(|t| t.0)
    };
    let direct_fut = async {
        let dc = build_warm_direct_client(Duration::from_millis(900)).ok()?;
        if override_url.is_some() {
            fetch_trace(&dc, override_url, &[DIRECT_SAFE_TRACE_URL], deadline).await.map(|t| t.0)
        } else {
            fetch_direct_system_trace(&dc, exp_ref, has_tun, deadline).await.map(|t| t.0)
        }
    };
    let (proxy_ip, direct_ip) = tokio::join!(proxy_fut, direct_fut);
    if let Some(ref p) = proxy_ip {
        if expected.as_deref() != Some(p.as_str()) {
            return proxy_ip;
        }
    }
    if let Some(ref d) = direct_ip {
        if expected.as_deref() != Some(d.as_str()) {
            return direct_ip;
        }
    }
    proxy_ip.or(direct_ip).or_else(|| Some("unreachable".to_string()))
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
        let profile = active_profile(&cfg);
        let group = profile.mihomo_group.as_deref();
        let control = bound_control_state(&cfg, group, v.mihomo_override.as_ref(), false);
        let (backend, listener) = capture_backend_snapshot(port, control.as_ref(), group);
        let (utun, topology) = v.snapshot_interfaces();
        RestoreSnapshot {
            cfg,
            profile,
            control,
            backend,
            listener,
            utun,
            topology,
        }
    })
    .await
    .map_err(|_| {
        Box::new(ExitVerifyFailure {
            reason: "network_unverified",
            observed_exit_ip: None,
            expected_ip: None,
            backend: port_only_backend(port, None),
            message: "无法读取网络状态，保持关闭".into(),
        })
    })
}

/// Mandatory live exit-IP check strictly through `127.0.0.1:<upstream_port>` before `gate_restore`.
pub async fn verify_exit_for_restore(
    verifier: &GateVerifierConfig,
    upstream_port: u16,
) -> Result<VerifiedExit, Box<ExitVerifyFailure>> {
    verify_exit_for_restore_with_client(verifier, upstream_port, None).await
}
pub(crate) async fn verify_exit_for_restore_with_client(
    verifier: &GateVerifierConfig,
    upstream_port: u16,
    warm_client: Option<&reqwest::Client>,
) -> Result<VerifiedExit, Box<ExitVerifyFailure>> {
    let observed_at = crate::exit_lease::current_unix_ms();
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
        if check_mihomo_violation(state, bound_group, None) == Some("direct_mode") {
            let observed = observe_exit_ip_after_trip(verifier, upstream_port).await;
            return fail(
                "direct_mode",
                observed,
                Some(cfg.expected_ip),
                "代理当前处于直连模式或指向 DIRECT，拒绝恢复放行".to_string(),
            );
        }
    }

    let deadline = Instant::now() + RESTORE_VERIFY_TIMEOUT;
    let built;
    let client = match warm_client {
        Some(c) => c,
        None => match build_warm_proxy_client(upstream_port, RESTORE_VERIFY_TIMEOUT) {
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
    let check_tun = verifier.trace_url_override.is_none();
    let has_active_tun = !start.utun.is_empty();
    let expected_for_tun = cfg.expected_ip.clone();
    let direct = async {
        if !check_tun {
            return None;
        }
        let client = build_warm_direct_client(TRANSIT_PROBE_TIMEOUT).ok()?;
        let first = fetch_direct_system_trace(
            &client,
            &expected_for_tun,
            has_active_tun,
            Instant::now() + TRANSIT_PROBE_TIMEOUT,
        )
        .await;
        if first.is_some() {
            return first;
        }
        let retry_client = build_warm_direct_client(TRANSIT_PROBE_TIMEOUT).ok()?;
        fetch_direct_system_trace(
            &retry_client,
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
            format!(
                "无法经由本地代理 127.0.0.1:{} 校验真实出口 IP，拒绝恢复放行",
                upstream_port
            ),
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
    let end = restore_snapshot(verifier, upstream_port).await?;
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
        exit_ip,
        expected_ip: cfg.expected_ip,
        loc,
        colo,
        backend,
        observed_at,
        lease_epoch,
    })
}
