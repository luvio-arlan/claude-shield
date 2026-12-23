pub(super) fn upstream_arg(args: &[String]) -> Option<u16> {
    let index = args.iter().position(|arg| arg == "--port")?;
    let port = args
        .get(index + 1)
        .and_then(|raw| claude_shield_core::config::parse_upstream_port(raw));
    if port.is_none() {
        eprintln!("--port 需要有效的本地代理端口（1–65535）或 macOS 系统 VPN 模式（0）");
        std::process::exit(2);
    }
    port
}

pub(super) fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].to_owned())
}
