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
    let spec = req.as_ref().map(config::spec).transpose()?;
    let proof = engine.inspect(spec.as_ref())?;
    let summary = spec.as_ref().map(render_rules_summary).unwrap_or_default();
    let status = FirewallStatusPayload {
        anchor_name: ANCHOR.into(),
        anchor_file_exists: req.is_some(),
        pf_conf_hooked: proof.registered,
        launch_daemon_installed: service::installed()?,
        kernel_verified: proof.verified,
        active_rules_count: proof.count,
        active: proof.verified,
        loaded_rules: if proof.verified {
            summary.clone()
        } else {
            String::new()
        },
        verified_at: proof.verified.then(|| chrono::Utc::now().to_rfc3339()),
        note: if proof.verified {
            format!("系统级防泄露已验证生效（{} 条规则）", proof.count)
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
        anchor_hash: if req.is_some() {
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
    let Some(saved) = config::load()? else {
        return Ok(());
    };
    let spec = config::spec(&saved)?;
    let engine = Engine::open()?;
    let verified = engine.transaction(true, || Ok(engine.inspect(Some(&spec))?.verified))?;
    if verified {
        return Ok(());
    }
    execute(saved, false).map(|_| ())
}
