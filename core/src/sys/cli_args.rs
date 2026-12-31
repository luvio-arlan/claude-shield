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

/// The built-in interceptor uses a pipe so the child process does not publish
/// the authorization URL as an argument. Retain --url for older wrappers.
pub(super) fn oauth_url(args: &[String]) -> String {
    if args.get(3).is_some_and(|s| s == "--url-stdin") {
        return read_url(std::io::stdin().lock()).unwrap_or_default();
    }
    arg_value(args, "--url")
        .or_else(|| args.get(3).filter(|a| !a.starts_with("--")).cloned())
        .unwrap_or_else(|| "https://claude.ai/login".to_string())
}

fn read_url(input: impl std::io::Read) -> Option<String> {
    use std::io::Read;
    let limit = claude_shield_core::aegis::MAX_URL_LEN;
    let mut url = String::new();
    input.take(limit as u64 + 1).read_to_string(&mut url).ok()?;
    (url.len() <= limit && !url.is_empty()).then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oauth_pipe_rejects_oversize_and_non_utf8_input_without_truncating() {
        let url = "https://example.org/oauth?state=a%20b#fragment";
        assert_eq!(read_url(url.as_bytes()).as_deref(), Some(url));
        assert!(read_url(&[255][..]).is_none());
        assert!(read_url("".as_bytes()).is_none());
        assert!(read_url("a".repeat(claude_shield_core::aegis::MAX_URL_LEN + 1).as_bytes()).is_none());
        let old: Vec<_> = ["core", "aegis", "open-oauth", "--url", url].map(String::from).into();
        assert_eq!(oauth_url(&old), url);
    }
}
