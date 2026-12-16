use crate::{config, service, wfp_engine::Engine, win::boot_session_uuid};
use claude_shield_fw::{
    protocol::*,
    wfp_rules::{render_rules_summary, rules_content_hash},
};

pub fn error(message: String) -> FirewallResponse {
    FirewallResponse {
        ok: false,
        error: Some(message.clone()),
        status: FirewallStatusPayload {
            anchor_name: ANCHOR.into(),
            note: message,
            ..Default::default()
        },
        boot_session_uuid: boot_session_uuid(),
        anchor_hash: String::new(),
    }
}

fn inspect(engine: &Engine) -> Result<FirewallResponse, String> {
    let req = config::load()?;
    let (spec, spec_err) = match req.as_ref().map(config::spec) {
        Some(Ok(s)) => (Some(s), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };
    let proof = engine.inspect(spec.as_ref())?;
    let summary = spec.as_ref().map(render_rules_summary).unwrap_or_default();
    let verified = spec_err.is_none() && proof.verified;
    let status = FirewallStatusPayload {
        anchor_name: ANCHOR.into(),
        anchor_file_exists: req.is_some(),
        pf_conf_hooked: proof.registered,
        launch_daemon_installed: service::installed()?,
        kernel_verified: verified,
        active_rules_count: proof.count,
        active: verified,
        loaded_rules: if verified {
            summary.clone()
        } else {
            String::new()
        },
        verified_at: verified.then(|| chrono::Utc::now().to_rfc3339()),
        note: if verified {
            format!("系统级防泄露已验证生效（{} 条规则）", proof.count)
        } else if let Some(err) = spec_err {
            format!("防火墙规则配置漂移（{}）：当前存在 {} 条内核规则，请重新加载或关闭", err, proof.count)
        } else if req.is_none() && proof.count == 0 {
            "系统级防泄露未开启".into()
        } else {
            "运行中的防火墙规则与配置不一致，请重新加载".into()
        },
    };
    Ok(FirewallResponse {
        ok: true,
        error: None,
        status,
        boot_session_uuid: boot_session_uuid(),
        anchor_hash: if req.is_some() && !summary.is_empty() {
            rules_content_hash(&summary)
        } else {
            String::new()
        },
    })
}

fn execute(mut req: FirewallRequest, boot: bool) -> Result<FirewallResponse, String> {
    req.validate()?;
    let engine = Engine::open()?;
    if req.cmd != "status" {
        engine.transaction(false, || {
            if req.cmd == "disable" {
                engine.remove()?;
                return config::save(None);
            }
            if req.cmd == "reload"
                && req.expected_ip.is_none()
                && req.proxy_port.is_none()
                && req.gate_port.is_none()
                && req.proxy_app_paths.is_empty()
            {
                match config::load()? {
                    Some(old) => req = old,
                    None if boot => {
                        return engine.remove();
                    }
                    None => return Err("尚无可重新加载的配置".into()),
                }
            }
            req.cmd = "enable".into();
            let spec = config::spec(&req)?;
            engine.replace(&spec)?;
            if !engine.inspect(Some(&spec))?.verified {
                return Err("内核规则校验失败，已中止更新".into());
            }
            // Publish durable intent last inside the write transaction. On interruption
            // startup reconciles that intent, including an interrupted disable.
            config::save(Some(&req))
        })?;
    }
    let response = engine.transaction(true, || inspect(&engine))?;
    if req.cmd == "disable"
        && (response.status.active_rules_count != 0
            || response.status.pf_conf_hooked
            || response.status.anchor_file_exists)
    {
        return Err("还原后仍检测到防火墙配置或规则".into());
    }
    if req.cmd == "enable" && !response.status.kernel_verified {
        return Err(response.status.note);
    }
    Ok(response)
}

pub fn run(req: FirewallRequest) -> FirewallResponse {
    execute(req, false).unwrap_or_else(error)
}
pub fn restore() -> Result<(), String> {
    execute(
        FirewallRequest {
            cmd: "reload".into(),
            ..Default::default()
        },
        true,
    )
    .map(|_| ())
}

/// Re-apply saved WFP rules only when active protection drifted (e.g. TUN adapter LUID changed).
pub fn reconcile_tunnels() -> Result<(), String> {
    let Some(mut saved) = config::load()? else {
        return Ok(());
    };
    // Drop proxy binaries that were uninstalled since enabling WFP so TUN LUID reconciliation continues.
    saved.proxy_app_paths.retain(|p| std::path::Path::new(p).is_file());
    let spec = config::spec(&saved)?;
    let engine = Engine::open()?;
    let verified = engine.transaction(true, || Ok(engine.inspect(Some(&spec))?.verified))?;
    if verified {
        return Ok(());
    }
    execute(saved, false).map(|_| ())
}
