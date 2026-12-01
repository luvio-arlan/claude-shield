use crate::{
    config::ShieldConfig,
    mihomo_ctl::{loopback_addr, parse_transport_yaml, Controller, Transport},
};
use std::{io, time::Duration};
fn local_pipe(s: &str) -> bool {
    s.strip_prefix(r"\\.\pipe\").is_some_and(|n| {
        !n.is_empty()
            && n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    })
}
pub(crate) fn candidates(cfg: &ShieldConfig) -> Vec<Controller> {
    let app = super::app_data(&cfg.home_dir, false);
    let verge = app.join("io.github.clash-verge-rev.clash-verge-rev");
    let configs = [
        verge.join("clash-verge.yaml"),
        verge.join("config.yaml"),
        app.join("mihomo-party/config.yaml"),
        app.join("FlClash/config.yaml"),
        cfg.home_dir.join(".config/mihomo/config.yaml"),
        cfg.home_dir.join(".config/clash/config.yaml"),
    ];
    let parsed: Vec<_> = configs
        .iter()
        .map(|p| {
            std::fs::read_to_string(p)
                .ok()
                .map(|s| parse_transport_yaml(&s, "external-controller-pipe:"))
        })
        .collect();
    let mut out = Vec::new();
    for (name, idx) in [
        ("verge-mihomo", 0),
        ("clash-verge", 1),
        ("mihomo-party", 2),
        ("flclash", 3),
    ] {
        out.push(Controller {
            transport: Transport::Pipe(format!(r"\\.\pipe\{name}")),
            secret: parsed[idx].as_ref().and_then(|p| p.2.clone()),
        });
    }
    for (tcp, pipe, secret) in parsed.into_iter().flatten() {
        if let Some(name) = pipe.filter(|p| local_pipe(p)) {
            out.push(Controller {
                transport: Transport::Pipe(name),
                secret: secret.clone(),
            });
        }
        if let Some(addr) = tcp.as_deref().and_then(loopback_addr) {
            out.push(Controller {
                transport: Transport::Tcp(addr),
                secret,
            });
        }
    }
    out
}
pub(crate) fn connect(name: &str, timeout: Duration) -> io::Result<impl io::Read + io::Write> {
    if !local_pipe(name) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let pipe = super::pipe::Pipe::connect(name, timeout)?;
    pipe.require_local_owner()?;
    Ok(pipe)
}
