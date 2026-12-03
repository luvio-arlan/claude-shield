//! Mobile upstream definitions (`SystemTunDirect`, `RemoteHttpConnect`, `RemoteSocks5`),
//! strict input validation, credential-redacting `Debug`, and async TCP dialers.

use crate::fs_atomic::is_public_global_ip;
use crate::gate_policy::{format_connect_authority, is_self_loop_target, is_valid_proxy_host};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub const MOBILE_DIAL_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_CRED_BYTES: usize = 255;

/// Returns `true` if `raw_host` refers to a local loopback address (`localhost`, `127.0.0.0/8`,
/// `::1`, or IPv4-mapped loopback).
pub fn is_loopback_host(raw_host: &str) -> bool {
    let trimmed = raw_host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.');
    if trimmed.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => v4.is_loopback(),
            IpAddr::V6(v6) => {
                v6.is_loopback() || v6.to_ipv4_mapped().map(|v4| v4.is_loopback()).unwrap_or(false)
            }
        };
    }
    false
}

/// Returns `true` if `raw_host` is a literal loopback, private, link-local, CGNAT, ULA, or
/// unspecified address that browser destinations must never reach through `MobileProxyGate`.
pub fn is_private_or_local_destination(raw_host: &str) -> bool {
    let trimmed = raw_host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.');
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("localhost")
        || trimmed.to_ascii_lowercase().ends_with(".localhost")
    {
        return true;
    }
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return !is_public_global_ip(ip);
    }
    // Also reject numeric shorthand IPv4 literals (e.g. `2130706433` or `0x7f000001`).
    if let Ok(num) = trimmed.parse::<u32>() {
        return !is_public_global_ip(IpAddr::V4(std::net::Ipv4Addr::from(num)));
    }
    false
}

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
        /// `true` when the OS currently has an active encrypted VPN tunnel (or loopback/local
        /// protected transport) so remote proxy credentials cannot traverse public Wi-Fi in cleartext.
        #[serde(default)]
        transport_protected: bool,
    },
    /// Per-space authenticated remote SOCKS5 proxy (always uses ATYP=0x03 domain so DNS resolves remotely).
    RemoteSocks5 {
        host: String,
        port: u16,
        #[serde(default)]
        username: Option<String>,
        #[serde(default)]
        password: Option<String>,
        /// `true` when the OS currently has an active encrypted VPN tunnel (or loopback/local
        /// protected transport) so remote proxy credentials cannot traverse public Wi-Fi in cleartext.
        #[serde(default)]
        transport_protected: bool,
    },
}

fn has_non_empty_credentials(username: &Option<String>, password: &Option<String>) -> bool {
    username.as_deref().map(|s| !s.is_empty()).unwrap_or(false)
        || password.as_deref().map(|s| !s.is_empty()).unwrap_or(false)
}

impl MobileUpstream {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::SystemTunDirect => "system_tun_direct",
            Self::RemoteHttpConnect { .. } => "remote_http_connect",
            Self::RemoteSocks5 { .. } => "remote_socks5",
        }
    }

    /// Returns `true` when this upstream sends credentials to a non-loopback host, meaning it
    /// must only run inside an active encrypted OS VPN tunnel (`transport_protected == true`).
    pub fn requires_encrypted_transport(&self) -> bool {
        match self {
            Self::SystemTunDirect => false,
            Self::RemoteHttpConnect { host, username, password, .. }
            | Self::RemoteSocks5 { host, username, password, .. } => {
                has_non_empty_credentials(username, password) && !is_loopback_host(host)
            }
        }
    }

    /// Strict validation against empty/invalid hosts, port 0, self-loop into the local gate,
    /// CRLF/control-byte injection, and plaintext credential transmission outside an encrypted tunnel.
    pub fn validate(&self, gate_port: u16) -> Result<(), String> {
        let protected = match self {
            Self::SystemTunDirect => true,
            Self::RemoteHttpConnect { transport_protected, .. }
            | Self::RemoteSocks5 { transport_protected, .. } => *transport_protected,
        };
        self.validate_for_transport(gate_port, protected)
    }

    /// Explicit transport validation allowing callers to supply `active_vpn_tunnel` directly.
    pub fn validate_for_transport(&self, gate_port: u16, active_vpn_tunnel: bool) -> Result<(), String> {
        match self {
            Self::SystemTunDirect => Ok(()),
            Self::RemoteHttpConnect { host, port, username, password, .. }
            | Self::RemoteSocks5 { host, port, username, password, .. } => {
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
                if self.requires_encrypted_transport() && !active_vpn_tunnel {
                    return Err(
                        "带账密认证的远端代理不可在未开启系统加密 VPN 的 Wi-Fi/蜂窝网络下明文直连；请先开启系统 VPN 或改用无明文口令通道"
                            .to_string(),
                    );
                }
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
            Self::RemoteHttpConnect { host, port, username, password, transport_protected } => f
                .debug_struct("MobileUpstream::RemoteHttpConnect")
                .field("host", host)
                .field("port", port)
                .field("username", &redact_opt(username.as_deref()))
                .field("password", &redact_opt(password.as_deref()))
                .field("transport_protected", transport_protected)
                .finish(),
            Self::RemoteSocks5 { host, port, username, password, transport_protected } => f
                .debug_struct("MobileUpstream::RemoteSocks5")
                .field("host", host)
                .field("port", port)
                .field("username", &redact_opt(username.as_deref()))
                .field("password", &redact_opt(password.as_deref()))
                .field("transport_protected", transport_protected)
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
/// Production builds strictly reject loopback / private / link-local / CGNAT / ULA destinations
/// (including DNS-rebinding targets resolved via `SystemTunDirect`).
pub async fn dial_mobile_upstream(
    upstream: &MobileUpstream,
    target_host: &str,
    target_port: u16,
    gate_port: u16,
) -> Result<(TcpStream, Vec<u8>), String> {
    dial_mobile_upstream_inner(upstream, target_host, target_port, gate_port, false).await
}

#[cfg(test)]
pub(crate) async fn dial_mobile_upstream_allow_local_for_test(
    upstream: &MobileUpstream,
    target_host: &str,
    target_port: u16,
    gate_port: u16,
) -> Result<(TcpStream, Vec<u8>), String> {
    dial_mobile_upstream_inner(upstream, target_host, target_port, gate_port, true).await
}

async fn dial_mobile_upstream_inner(
    upstream: &MobileUpstream,
    target_host: &str,
    target_port: u16,
    gate_port: u16,
    allow_local_test: bool,
) -> Result<(TcpStream, Vec<u8>), String> {
    upstream.validate(gate_port)?;
    if !is_valid_proxy_host(target_host) || target_port == 0 {
        return Err("目标主机或端口无效".to_string());
    }
    if !allow_local_test && is_private_or_local_destination(target_host) {
        return Err("已拦截对本地回环或私有内网地址的访问".to_string());
    }
    match upstream {
        MobileUpstream::SystemTunDirect => {
            dial_direct_tun(target_host, target_port, allow_local_test).await
        }
        MobileUpstream::RemoteHttpConnect { host, port, username, password, .. } => {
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
        MobileUpstream::RemoteSocks5 { host, port, username, password, .. } => {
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

async fn dial_direct_tun(
    target_host: &str,
    target_port: u16,
    allow_local_test: bool,
) -> Result<(TcpStream, Vec<u8>), String> {
    let authority = format_connect_authority(target_host, target_port);
    if allow_local_test {
        let stream = tokio::time::timeout(MOBILE_DIAL_TIMEOUT, TcpStream::connect(&authority))
            .await
            .map_err(|_| "直连目标超时".to_string())?
            .map_err(|e| format!("直连目标失败: {}", e))?;
        let _ = stream.set_nodelay(true);
        return Ok((stream, Vec::new()));
    }
    let resolved: Vec<SocketAddr> =
        tokio::time::timeout(MOBILE_DIAL_TIMEOUT, tokio::net::lookup_host(&authority))
            .await
            .map_err(|_| "解析目标地址超时".to_string())?
            .map_err(|e| format!("解析目标地址失败: {}", e))?
            .collect();
    let resolved = select_tun_dial_addrs(resolved)?;
    // System resolvers also accept legacy numeric IPv4 spellings (short, octal, hex).
    if resolved.iter().any(|addr| is_tun_fake_ip(addr.ip()))
        && !reqwest::Url::parse(&format!("http://{authority}")).is_ok_and(|url| url.domain().is_some())
    {
        return Err("已拦截对保留地址的访问".into());
    }
    let stream = tokio::time::timeout(MOBILE_DIAL_TIMEOUT, TcpStream::connect(&resolved[..]))
        .await
        .map_err(|_| "直连目标超时".to_string())?
        .map_err(|e| format!("直连目标失败: {}", e))?;
    let _ = stream.set_nodelay(true);
    Ok((stream, Vec::new()))
}

fn is_tun_fake_ip(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(v4) if matches!(v4.octets(), [198, 18 | 19, ..]))
}

fn is_allowed_tun_resolved_ip(ip: IpAddr) -> bool {
    is_public_global_ip(ip) || is_tun_fake_ip(ip)
}

fn select_tun_dial_addrs(mut resolved: Vec<SocketAddr>) -> Result<Vec<SocketAddr>, String> {
    if resolved.is_empty() {
        return Err("未解析到可用的目标地址".to_string());
    }
    // Anti-DNS-rebinding: reject if ANY resolved address is loopback / RFC1918 / link-local / CGNAT / ULA.
    if resolved.iter().any(|addr| !is_allowed_tun_resolved_ip(addr.ip())) {
        return Err("目标网站指向本地或内网地址，已阻止连接".into());
    }
    if resolved.iter().any(SocketAddr::is_ipv4) {
        resolved.retain(SocketAddr::is_ipv4);
    }
    Ok(resolved)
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
    fn tun_fake_ip_exception_is_only_for_resolved_ipv4() {
        for ip in ["198.18.0.42", "198.19.255.1", "104.18.32.7", "2606:4700:4700::1111"] {
            assert!(is_allowed_tun_resolved_ip(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["127.0.0.1", "10.0.0.1", "172.16.0.1", "192.168.1.1", "169.254.169.254",
            "100.64.0.1", "0.0.0.0", "::1", "fe80::1", "fc00::1", "::ffff:127.0.0.1"] {
            assert!(!is_allowed_tun_resolved_ip(ip.parse().unwrap()), "{ip}");
        }
        assert!(is_private_or_local_destination("198.18.0.1"));
    }

    #[test]
    fn tun_validates_all_answers_before_ipv4_preference() {
        let v6 = "[2606:4700:4700::1111]:443".parse().unwrap();
        let v4 = "198.18.1.1:443".parse().unwrap();
        assert_eq!(select_tun_dial_addrs(vec![v6, v4]).unwrap(), [v4]);
        assert_eq!(select_tun_dial_addrs(vec![v6]).unwrap(), [v6]);
        assert!(select_tun_dial_addrs(vec![v4, "[fc00::1]:443".parse().unwrap()]).is_err());
        assert!(select_tun_dial_addrs(vec![v6, "10.0.0.1:443".parse().unwrap()]).is_err());
    }

    #[test]
    fn debug_redacts_credentials_and_validation_rejects_bad_inputs() {
        let up = MobileUpstream::RemoteSocks5 {
            host: "proxy.example.com".into(),
            port: 1080,
            username: Some("alice-secret".into()),
            password: Some("s3cr3t-pass!".into()),
            transport_protected: true,
        };
        let dbg = format!("{:?}", up);
        assert!(!dbg.contains("alice-secret"));
        assert!(!dbg.contains("s3cr3t-pass!"));
        assert!(dbg.contains("***"));
        assert!(up.requires_encrypted_transport());
        assert!(up.validate(17897).is_ok());

        // #013: authenticated remote proxy MUST be rejected when transport_protected is false
        let unprotected = MobileUpstream::RemoteSocks5 {
            host: "proxy.example.com".into(),
            port: 1080,
            username: Some("alice".into()),
            password: Some("secret".into()),
            transport_protected: false,
        };
        assert!(unprotected.requires_encrypted_transport());
        let err = unprotected.validate(17897).expect_err("must reject unprotected creds");
        assert!(err.contains("系统加密 VPN"));
        assert!(unprotected.validate_for_transport(17897, true).is_ok());

        let unprotected_http = MobileUpstream::RemoteHttpConnect {
            host: "proxy.example.com".into(),
            port: 8080,
            username: Some("alice".into()),
            password: Some("secret".into()),
            transport_protected: false,
        };
        assert!(unprotected_http.validate(17897).is_err());

        // Loopback authenticated proxy (e.g. local tunnel) does not traverse public Wi-Fi
        let loopback_auth = MobileUpstream::RemoteHttpConnect {
            host: "127.0.0.1".into(),
            port: 7890,
            username: Some("u".into()),
            password: Some("p".into()),
            transport_protected: false,
        };
        assert!(!loopback_auth.requires_encrypted_transport());
        assert!(loopback_auth.validate(17897).is_ok());

        // Unauthenticated remote proxy does not expose credentials
        let no_auth_remote = MobileUpstream::RemoteSocks5 {
            host: "proxy.example.com".into(),
            port: 1080,
            username: None,
            password: None,
            transport_protected: false,
        };
        assert!(!no_auth_remote.requires_encrypted_transport());
        assert!(no_auth_remote.validate(17897).is_ok());

        let http_up = MobileUpstream::RemoteHttpConnect {
            host: "127.0.0.1".into(),
            port: 17897,
            username: Some("u".into()),
            password: Some("p".into()),
            transport_protected: false,
        };
        assert!(http_up.validate(17897).is_err());

        let crlf_up = MobileUpstream::RemoteHttpConnect {
            host: "proxy.example.com".into(),
            port: 8080,
            username: Some("u\r\nX-Inject: 1".into()),
            password: None,
            transport_protected: true,
        };
        assert!(crlf_up.validate(17897).is_err());

        let zero_port = MobileUpstream::RemoteSocks5 {
            host: "proxy.example.com".into(),
            port: 0,
            username: None,
            password: None,
            transport_protected: false,
        };
        assert!(zero_port.validate(17897).is_err());

        assert_eq!(base64_encode_standard(b"user:pass"), "dXNlcjpwYXNz");

        // #023: private/local destination classifier blocks loopback, RFC1918, CGNAT, link-local, ULA
        for bad in [
            "127.0.0.1",
            "localhost",
            "sub.localhost",
            "::1",
            "10.0.0.1",
            "172.16.0.5",
            "192.168.1.1",
            "100.64.0.1",
            "169.254.169.254",
            "fe80::1",
            "fc00::1",
            "fd12::1",
            "0.0.0.0",
            "::",
            "2130706433",
        ] {
            assert!(is_private_or_local_destination(bad), "must block {}", bad);
        }
        assert!(!is_private_or_local_destination("claude.ai"));
        assert!(!is_private_or_local_destination("1.1.1.1"));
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
            transport_protected: false,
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
            transport_protected: false,
        };
        let (mut st2, _) = dial_mobile_upstream(&up_s5, "api.anthropic.com", 443, 19999).await.expect("dial s5");
        st2.write_all(b"hello-s5").await.expect("w2");
        let n = st2.read(&mut out).await.expect("r2");
        assert_eq!(&out[..n], b"hello-s5");
    }
}
