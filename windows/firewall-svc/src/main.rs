#[cfg(windows)]
mod config;
#[cfg(windows)]
mod control;
#[cfg(windows)]
mod pipe_server;
#[cfg(windows)]
mod service;
#[cfg(windows)]
mod wfp_engine;
#[cfg(windows)]
mod wfp_filter;
#[cfg(windows)]
mod win;

#[cfg(windows)]
fn run() -> Result<(), String> {
    use claude_shield_fw::protocol::FirewallRequest;
    let mut args = std::env::args().skip(1);
    let cmd = args.next().ok_or("请指定防火墙命令")?;
    if matches!(
        cmd.as_str(),
        "--service" | "--install-service" | "--uninstall-service"
    ) {
        if args.next().is_some() {
            return Err("服务命令不接受其他参数".into());
        }
        return match cmd.as_str() {
            "--service" => service::dispatch(),
            "--install-service" => service::install(),
            _ => service::uninstall(),
        };
    }
    let mut req = FirewallRequest {
        cmd: cmd.strip_prefix("--").ok_or("无效的命令")?.into(),
        ..Default::default()
    };
    req.validate()?;
    while let Some(key) = args.next() {
        if !matches!(req.cmd.as_str(), "enable" | "reload") {
            return Err("此命令不接受参数".into());
        }
        let value = args.next().ok_or("缺少参数值")?;
        match key.as_str() {
            "--expected-ip" => req.expected_ip = Some(value),
            "--proxy-port" => req.proxy_port = Some(value.parse().map_err(|_| "代理端口无效")?),
            "--gate-port" => req.gate_port = Some(value.parse().map_err(|_| "网关端口无效")?),
            "--allow-app" => req.proxy_app_paths.push(value),
            _ => return Err(format!("未知参数：{key}")),
        }
    }
    req.validate()?;
    let response = if unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() } != 0 {
        control::run(req)
    } else {
        pipe_server::client(&req).unwrap_or_else(control::error)
    };
    println!(
        "{}",
        serde_json::to_string(&response).map_err(|e| e.to_string())?
    );
    if response.ok {
        Ok(())
    } else {
        Err(response.error.unwrap_or(response.status.note))
    }
}
#[cfg(not(windows))]
fn run() -> Result<(), String> {
    Err("Windows Filtering Platform requires Windows".into())
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
