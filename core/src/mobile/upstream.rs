//! Mobile upstream definitions (`SystemTunDirect`, `RemoteHttpConnect`, `RemoteSocks5`),
//! strict input validation, credential-redacting `Debug`, and async TCP dialers.

use crate::gate_policy::{format_connect_authority, is_self_loop_target, is_valid_proxy_host};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub const MOBILE_DIAL_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_CRED_BYTES: usize = 255;

/// Upstream transport for a mobile identity space.
///
/// Credentials (`username` / `password`) live in memory only (loaded from Android Keystore or
/// iOS Keychain by the mobile shell) and are NEVER written to plaintext config files or logs.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MobileUpstream {
    /// TCP connects directly to the target host:port through the OS's active VPN TUN interface.
    #[default]
    SystemTunDirect,
    /// Per-space authenticated remote HTTP CONNECT proxy.
    RemoteHttpConnect {
        host: String,
        port: u16,
        #[serde(default)]
        username: Option<String>,
        #[serde(default)]
        password: Option<String>,
    },
    /// Per-space authenticated remote SOCKS5 proxy (always uses ATYP=0x03 domain so DNS resolves remotely).
    RemoteSocks5 {
        host: String,
        port: u16,
        #[serde(default)]
        username: Option<String>,
        #[serde(default)]
        password: Option<String>,
    },
}

impl MobileUpstream {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::SystemTunDirect => "system_tun_direct",
            Self::RemoteHttpConnect { .. } => "remote_http_connect",
            Self::RemoteSocks5 { .. } => "remote_socks5",
        }
    }

    /// Strict validation against empty/invalid hosts, port 0, self-loop into the local gate,
    /// and CRLF/control-byte injection in host or credentials.
    pub fn validate(&self, gate_port: u16) -> Result<(), String> {
        match self {
            Self::SystemTunDirect => Ok(()),
            Self::RemoteHttpConnect { host, port, username, password }
            | Self::RemoteSocks5 { host, port, username, password } => {
                let h = host.trim();
                if *port == 0 {
                    return Err("上游代理端口不能为 0".to_string());
                }
                if !is_valid_proxy_host(h) {
                    return Err("上游代理主机地址格式无效".to_string());
                }
                if gate_port > 0 && is_self_loop_target(h, *port, gate_port) {
                    return Err("上游代理不能指向本地 0ms 安全闸门自身端口".to_string());
                }
                validate_opt_cred("用户名", username.as_deref())?;
                validate_opt_cred("密码", password.as_deref())?;
                Ok(())
            }
        }
    }
}

/// Custom `Debug` that ALWAYS redacts `username` and `password` (`***`) so credentials
/// can never leak into crash reports, diagnostics, or structured logs.
impl fmt::Debug for MobileUpstream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SystemTunDirect => write!(f, "MobileUpstream::SystemTunDirect"),
            Self::RemoteHttpConnect { host, port, username, password } => f
                .debug_struct("MobileUpstream::RemoteHttpConnect")
                .field("host", host)
                .field("port", port)
                .field("username", &redact_opt(username.as_deref()))
                .field("password", &redact_opt(password.as_deref()))
                .finish(),
            Self::RemoteSocks5 { host, port, username, password } => f
                .debug_struct("MobileUpstream::RemoteSocks5")
                .field("host", host)
                .field("port", port)
                .field("username", &redact_opt(username.as_deref()))
                .field("password", &redact_opt(password.as_deref()))
                .finish(),
        }
    }
}

fn redact_opt(v: Option<&str>) -> &'static str {
    if v.is_some() { "***" } else { "<none>" }
}

fn validate_opt_cred(label: &str, v: Option<&str>) -> Result<(), String> {
    let Some(s) = v else { return Ok(()) };
    if s.len() > MAX_CRED_BYTES {
        return Err(format!("上游代理{}过长（上限 255 字节）", label));
    }
    if s.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
        return Err(format!("上游代理{}包含非法控制字符", label));
    }
    Ok(())
}

/// Minimal RFC 4648 standard base64 encoder (zero extra crate dependencies).
pub(crate) fn base64_encode_standard(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Dial `target_host:target_port` via `upstream`, returning `(connected_stream, trailing_bytes)`.
pub async fn dial_mobile_upstream(
    upstream: &MobileUpstream,
    target_host: &str,
    target_port: u16,
    gate_port: u16,
) -> Result<(TcpStream, Vec<u8>), String> {
    upstream.validate(gate_port)?;
    if !is_valid_proxy_host(target_host) || target_port == 0 {
        return Err("目标主机或端口无效".to_string());
    }
    match upstream {
        MobileUpstream::SystemTunDirect => dial_direct_tun(target_host, target_port).await,
        MobileUpstream::RemoteHttpConnect { host, port, username, password } => {
            dial_remote_http_connect(
                host.trim(),
                *port,
                username.as_deref(),
                password.as_deref(),
                target_host,
                target_port,
            )
            .await
        }
        MobileUpstream::RemoteSocks5 { host, port, username, password } => {
            dial_remote_socks5(
                host.trim(),
                *port,
                username.as_deref(),
                password.as_deref(),
                target_host,
                target_port,
            )
            .await
        }
    }
}

async fn dial_direct_tun(target_host: &str, target_port: u16) -> Result<(TcpStream, Vec<u8>), String> {
    let authority = format_connect_authority(target_host, target_port);
    let stream = tokio::time::timeout(MOBILE_DIAL_TIMEOUT, TcpStream::connect(&authority))
        .await
        .map_err(|_| "直连目标超时".to_string())?
        .map_err(|e| format!("直连目标失败: {}", e))?;
    let _ = stream.set_nodelay(true);
    Ok((stream, Vec::new()))
}

async fn dial_remote_http_connect(
    proxy_host: &str,
    proxy_port: u16,
    username: Option<&str>,
    password: Option<&str>,
    target_host: &str,
    target_port: u16,
) -> Result<(TcpStream, Vec<u8>), String> {
    let deadline = Instant::now() + MOBILE_DIAL_TIMEOUT;
    let proxy_addr = format_connect_authority(proxy_host, proxy_port);
    let mut stream = tokio::time::timeout(MOBILE_DIAL_TIMEOUT, TcpStream::connect(&proxy_addr))
        .await
        .map_err(|_| "连接上游 HTTP 代理超时".to_string())?
        .map_err(|e| format!("连接上游 HTTP 代理失败: {}", e))?;
    let _ = stream.set_nodelay(true);

    let auth_target = format_connect_authority(target_host, target_port);
    let mut req = format!(
        "CONNECT {} HTTP/1.1\r\nHost: {}\r\nProxy-Connection: Keep-Alive\r\n",
        auth_target, auth_target
    );
    if username.is_some() || password.is_some() {
        let cred = format!("{}:{}", username.unwrap_or(""), password.unwrap_or(""));
        let b64 = base64_encode_standard(cred.as_bytes());
        req.push_str(&format!("Proxy-Authorization: Basic {}\r\n", b64));
    }
    req.push_str("\r\n");

    let rem = deadline.saturating_duration_since(Instant::now());
    if rem.is_zero() {
        return Err("上游 HTTP 代理握手超时".to_string());
    }
    tokio::time::timeout(rem, stream.write_all(req.as_bytes()))
        .await
        .map_err(|_| "发送上游 HTTP CONNECT 超时".to_string())?
        .map_err(|e| format!("发送上游 HTTP CONNECT 失败: {}", e))?;

    let mut resp_buf = Vec::with_capacity(256);
    let mut chunk = [0u8; 512];
    let mut scan_from = 0usize;
    let header_end = loop {
        if resp_buf.len() >= 4096 {
            return Err("上游 HTTP 代理响应头超长".to_string());
        }
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return Err("读取上游 HTTP 代理响应超时".to_string());
        }
        let n = tokio::time::timeout(rem, stream.read(&mut chunk))
            .await
            .map_err(|_| "读取上游 HTTP 代理响应超时".to_string())?
            .map_err(|e| format!("读取上游 HTTP 代理响应失败: {}", e))?;
        if n == 0 {
            return Err("上游 HTTP 代理提前关闭连接".to_string());
        }
        resp_buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = resp_buf[scan_from..].windows(4).position(|w| w == b"\r\n\r\n") {
            break scan_from + pos + 4;
        }
        scan_from = resp_buf.len().saturating_sub(3);
    };
    let first_line = String::from_utf8_lossy(&resp_buf[..header_end])
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    if first_line.split_whitespace().nth(1) != Some("200") {
        return Err(format!("上游 HTTP 代理拒绝隧道: {}", first_line));
    }
    let trailing = if resp_buf.len() > header_end {
        resp_buf[header_end..].to_vec()
    } else {
        Vec::new()
    };
    Ok((stream, trailing))
}

async fn read_exact_deadline(stream: &mut TcpStream, buf: &mut [u8], deadline: Instant) -> Result<(), String> {
    let rem = deadline.saturating_duration_since(Instant::now());
    if rem.is_zero() {
        return Err("上游 SOCKS5 握手超时".to_string());
    }
    tokio::time::timeout(rem, stream.read_exact(buf))
        .await
        .map_err(|_| "上游 SOCKS5 握手超时".to_string())?
        .map_err(|e| format!("读取上游 SOCKS5 响应失败: {}", e))?;
    Ok(())
}

async fn dial_remote_socks5(
    proxy_host: &str,
    proxy_port: u16,
    username: Option<&str>,
    password: Option<&str>,
    target_host: &str,
    target_port: u16,
) -> Result<(TcpStream, Vec<u8>), String> {
    let deadline = Instant::now() + MOBILE_DIAL_TIMEOUT;
    let proxy_addr = format_connect_authority(proxy_host, proxy_port);
    let mut stream = tokio::time::timeout(MOBILE_DIAL_TIMEOUT, TcpStream::connect(&proxy_addr))
        .await
        .map_err(|_| "连接上游 SOCKS5 代理超时".to_string())?
        .map_err(|e| format!("连接上游 SOCKS5 代理失败: {}", e))?;
    let _ = stream.set_nodelay(true);

    let has_auth = username.is_some() || password.is_some();
    let methods: &[u8] = if has_auth { &[0x05, 0x02, 0x00, 0x02] } else { &[0x05, 0x01, 0x00] };
    let rem = deadline.saturating_duration_since(Instant::now());
    tokio::time::timeout(rem, stream.write_all(methods))
        .await
        .map_err(|_| "发送 SOCKS5 握手超时".to_string())?
        .map_err(|e| format!("发送 SOCKS5 握手失败: {}", e))?;

    let mut method_resp = [0u8; 2];
    read_exact_deadline(&mut stream, &mut method_resp, deadline).await?;
    if method_resp[0] != 0x05 {
        return Err("上游 SOCKS5 版本不匹配".to_string());
    }
    match method_resp[1] {
        0x00 => {}
        0x02 if has_auth => {
            let u = username.unwrap_or("").as_bytes();
            let p = password.unwrap_or("").as_bytes();
            if u.len() > MAX_CRED_BYTES || p.len() > MAX_CRED_BYTES {
                return Err("SOCKS5 凭据超长".to_string());
            }
            let mut auth = Vec::with_capacity(3 + u.len() + p.len());
            auth.push(0x01);
            auth.push(u.len() as u8);
            auth.extend_from_slice(u);
            auth.push(p.len() as u8);
            auth.extend_from_slice(p);
            let rem = deadline.saturating_duration_since(Instant::now());
            tokio::time::timeout(rem, stream.write_all(&auth))
                .await
                .map_err(|_| "发送 SOCKS5 认证超时".to_string())?
                .map_err(|e| format!("发送 SOCKS5 认证失败: {}", e))?;
            let mut auth_resp = [0u8; 2];
            read_exact_deadline(&mut stream, &mut auth_resp, deadline).await?;
            if auth_resp[1] != 0x00 {
                return Err("上游 SOCKS5 用户名/密码认证失败".to_string());
            }
        }
        0xFF => return Err("上游 SOCKS5 拒绝客户端认证方式".to_string()),
        other => return Err(format!("上游 SOCKS5 返回不支持的认证方式: 0x{:02x}", other)),
    }

    // Always send ATYP 0x03 (domain name) so DNS resolves strictly on the remote proxy (0 local DNS leak).
    let host_clean = target_host.trim().trim_start_matches('[').trim_end_matches(']');
    let host_bytes = host_clean.as_bytes();
    if host_bytes.is_empty() || host_bytes.len() > 255 {
        return Err("SOCKS5 目标域名长度无效".to_string());
    }
    let mut req = Vec::with_capacity(7 + host_bytes.len());
    req.extend_from_slice(&[0x05, 0x01, 0x00, 0x03, host_bytes.len() as u8]);
    req.extend_from_slice(host_bytes);
    req.extend_from_slice(&target_port.to_be_bytes());

    let rem = deadline.saturating_duration_since(Instant::now());
    tokio::time::timeout(rem, stream.write_all(&req))
        .await
        .map_err(|_| "发送 SOCKS5 CONNECT 超时".to_string())?
        .map_err(|e| format!("发送 SOCKS5 CONNECT 失败: {}", e))?;

    let mut head = [0u8; 4];
    read_exact_deadline(&mut stream, &mut head, deadline).await?;
    if head[0] != 0x05 || head[1] != 0x00 {
        return Err(format!("上游 SOCKS5 拒绝连接 (REP=0x{:02x})", head[1]));
    }
    match head[3] {
        0x01 => {
            let mut skip = [0u8; 6];
            read_exact_deadline(&mut stream, &mut skip, deadline).await?;
        }
        0x03 => {
            let mut len = [0u8; 1];
            read_exact_deadline(&mut stream, &mut len, deadline).await?;
            let mut skip = vec![0u8; len[0] as usize + 2];
            read_exact_deadline(&mut stream, &mut skip, deadline).await?;
        }
        0x04 => {
            let mut skip = [0u8; 18];
            read_exact_deadline(&mut stream, &mut skip, deadline).await?;
        }
        other => return Err(format!("上游 SOCKS5 响应未知地址类型: 0x{:02x}", other)),
    }
    Ok((stream, Vec::new()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn debug_redacts_credentials_and_validation_rejects_bad_inputs() {
        let up = MobileUpstream::RemoteSocks5 {
            host: "proxy.example.com".into(),
            port: 1080,
            username: Some("alice-secret".into()),
            password: Some("s3cr3t-pass!".into()),
        };
        let dbg = format!("{:?}", up);
        assert!(!dbg.contains("alice-secret"));
        assert!(!dbg.contains("s3cr3t-pass!"));
        assert!(dbg.contains("***"));
        assert!(up.validate(17897).is_ok());

        let http_up = MobileUpstream::RemoteHttpConnect {
            host: "127.0.0.1".into(),
            port: 17897,
            username: Some("u".into()),
            password: Some("p".into()),
        };
        assert!(http_up.validate(17897).is_err());

        let crlf_up = MobileUpstream::RemoteHttpConnect {
            host: "proxy.example.com".into(),
            port: 8080,
            username: Some("u\r\nX-Inject: 1".into()),
            password: None,
        };
        assert!(crlf_up.validate(17897).is_err());

        let zero_port = MobileUpstream::RemoteSocks5 {
            host: "proxy.example.com".into(),
            port: 0,
            username: None,
            password: None,
        };
        assert!(zero_port.validate(17897).is_err());

        assert_eq!(base64_encode_standard(b"user:pass"), "dXNlcjpwYXNz");
    }

    #[tokio::test]
    async fn remote_http_connect_and_socks5_dialers_authenticate_and_tunnel() {
        // Mock authenticated HTTP CONNECT proxy
        let http_ln = TcpListener::bind("127.0.0.1:0").await.expect("bind http");
        let http_port = http_ln.local_addr().expect("addr").port();
        tokio::spawn(async move {
            let (mut s, _) = http_ln.accept().await.expect("accept");
            let mut buf = [0u8; 1024];
            let n = s.read(&mut buf).await.expect("read");
            let req = String::from_utf8_lossy(&buf[..n]);
            assert!(req.contains("CONNECT claude.ai:443 HTTP/1.1"));
            assert!(req.contains("Proxy-Authorization: Basic dXNlcjpwYXNz"));
            s.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await.expect("write");
            let mut echo = [0u8; 32];
            let m = s.read(&mut echo).await.expect("echo");
            s.write_all(&echo[..m]).await.expect("reply");
        });
        let up_http = MobileUpstream::RemoteHttpConnect {
            host: "127.0.0.1".into(),
            port: http_port,
            username: Some("user".into()),
            password: Some("pass".into()),
        };
        let (mut st, _) = dial_mobile_upstream(&up_http, "claude.ai", 443, 19999).await.expect("dial http");
        st.write_all(b"hello-http").await.expect("w");
        let mut out = [0u8; 16];
        let n = st.read(&mut out).await.expect("r");
        assert_eq!(&out[..n], b"hello-http");

        // Mock authenticated SOCKS5 proxy verifying ATYP=0x03 domain forwarding
        let s5_ln = TcpListener::bind("127.0.0.1:0").await.expect("bind s5");
        let s5_port = s5_ln.local_addr().expect("addr").port();
        tokio::spawn(async move {
            let (mut s, _) = s5_ln.accept().await.expect("accept");
            let mut hdr = [0u8; 4];
            s.read_exact(&mut hdr).await.expect("methods");
            assert_eq!(&hdr, &[0x05, 0x02, 0x00, 0x02]);
            s.write_all(&[0x05, 0x02]).await.expect("choose userpass");
            let mut auth = [0u8; 11];
            s.read_exact(&mut auth).await.expect("auth");
            assert_eq!(&auth, b"\x01\x04user\x04pass");
            s.write_all(&[0x01, 0x00]).await.expect("auth ok");
            let mut req_h = [0u8; 5];
            s.read_exact(&mut req_h).await.expect("req_h");
            assert_eq!(req_h[3], 0x03);
            let mut dom = vec![0u8; req_h[4] as usize + 2];
            s.read_exact(&mut dom).await.expect("dom");
            assert_eq!(&dom[..req_h[4] as usize], b"api.anthropic.com");
            s.write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0]).await.expect("ok");
            let mut echo = [0u8; 32];
            let m = s.read(&mut echo).await.expect("echo");
            s.write_all(&echo[..m]).await.expect("reply");
        });
        let up_s5 = MobileUpstream::RemoteSocks5 {
            host: "127.0.0.1".into(),
            port: s5_port,
            username: Some("user".into()),
            password: Some("pass".into()),
        };
        let (mut st2, _) = dial_mobile_upstream(&up_s5, "api.anthropic.com", 443, 19999).await.expect("dial s5");
        st2.write_all(b"hello-s5").await.expect("w2");
        let n = st2.read(&mut out).await.expect("r2");
        assert_eq!(&out[..n], b"hello-s5");
    }
}
