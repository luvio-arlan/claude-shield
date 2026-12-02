//! LAN QR Desktop Co-op codec for Claude Shield Mobile:
//! 1. `SpaceBenchmarkQr`: compact `claudeshield://space-import/v1?d=<base64url>` payload for
//!    importing a desktop space benchmark (exit IP, timezone, country, minimum purity) with
//!    strict `#[serde(deny_unknown_fields)]` so credentials/cookies can never be smuggled.
//! 2. `DesktopPhoneCheckQr`: parses desktop `phone_check` LAN (`http://<lan-ip>:<port>/c/<token>`)
//!    or HTTPS relay (`https://.../c/<token>`) QR URLs so the mobile app can scan and submit
//!    native Rust check findings back.

use crate::setup::{validate_ip_input, validate_tz_input};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;

pub const SPACE_IMPORT_PREFIX: &str = "claudeshield://space-import/v1?d=";
pub const MAX_QR_URI_BYTES: usize = 2048;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SpaceBenchmarkQr {
    pub version: u8,
    pub space_name: String,
    pub expected_ip: String,
    pub target_tz: String,
    pub country_code: String,
    pub min_purity_score: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DesktopPhoneCheckQr {
    pub submit_url: String,
    pub token: String,
    pub is_lan: bool,
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ParsedCoopQr {
    SpaceBenchmark(SpaceBenchmarkQr),
    DesktopPhoneCheck(DesktopPhoneCheckQr),
}

fn base64url_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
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
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3f) as usize] as char);
        }
    }
    out
}

fn base64url_decode(input: &str) -> Result<Vec<u8>, String> {
    let bytes = input.trim().trim_end_matches('=').as_bytes();
    if bytes.is_empty() || bytes.len() % 4 == 1 {
        return Err("二维码编码数据格式无效".to_string());
    }
    let val = |b: u8| -> Result<u32, String> {
        match b {
            b'A'..=b'Z' => Ok((b - b'A') as u32),
            b'a'..=b'z' => Ok((b - b'a' + 26) as u32),
            b'0'..=b'9' => Ok((b - b'0' + 52) as u32),
            b'-' => Ok(62),
            b'_' => Ok(63),
            _ => Err("二维码包含非法 Base64URL 字符".to_string()),
        }
    };
    let mut out = Vec::with_capacity((bytes.len() * 3) / 4);
    for chunk in bytes.chunks(4) {
        let v0 = val(chunk[0])?;
        let v1 = val(chunk[1])?;
        out.push(((v0 << 2) | (v1 >> 4)) as u8);
        if chunk.len() > 2 {
            let v2 = val(chunk[2])?;
            out.push((((v1 & 0x0f) << 4) | (v2 >> 2)) as u8);
            if chunk.len() > 3 {
                let v3 = val(chunk[3])?;
                out.push((((v2 & 0x03) << 6) | v3) as u8);
            }
        }
    }
    Ok(out)
}

impl SpaceBenchmarkQr {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err(format!("不支持的二维码版本: v{}", self.version));
        }
        let name = self.space_name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err("空间名称不能为空且需在 40 字以内".to_string());
        }
        if name.chars().any(|c| c.is_control()) {
            return Err("空间名称包含非法控制字符".to_string());
        }
        validate_ip_input(&self.expected_ip)?;
        validate_tz_input(&self.target_tz)?;
        let cc = self.country_code.trim();
        if cc.len() != 2 || !cc.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err("国家/地区码必须为两位大写字母（如 US）".to_string());
        }
        if self.min_purity_score > 100 {
            return Err("最低纯净度阈值必须在 0~100 之间".to_string());
        }
        Ok(())
    }

    pub fn encode_uri(&self) -> Result<String, String> {
        self.validate()?;
        let json = serde_json::to_vec(self).map_err(|e| format!("编码二维码失败: {}", e))?;
        let uri = format!("{}{}", SPACE_IMPORT_PREFIX, base64url_encode(&json));
        if uri.len() > MAX_QR_URI_BYTES {
            return Err("二维码内容超过最大长度限制".to_string());
        }
        Ok(uri)
    }

    pub fn decode_uri(uri: &str) -> Result<Self, String> {
        let trimmed = uri.trim();
        if trimmed.len() > MAX_QR_URI_BYTES {
            return Err("二维码内容过长，已拒绝解析".to_string());
        }
        let encoded = trimmed
            .strip_prefix(SPACE_IMPORT_PREFIX)
            .ok_or_else(|| "不是有效的 Claude Shield 空间导入二维码".to_string())?;
        let raw = base64url_decode(encoded)?;
        let parsed: Self = serde_json::from_slice(&raw)
            .map_err(|e| format!("二维码字段无效或包含未允许字段: {}", e))?;
        parsed.validate()?;
        Ok(parsed)
    }
}

pub fn parse_desktop_phone_check_qr(raw_url: &str) -> Result<DesktopPhoneCheckQr, String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_QR_URI_BYTES {
        return Err("体检二维码链接长度无效".to_string());
    }
    if trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err("体检二维码链接包含空白或控制字符".to_string());
    }
    let (is_https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        return Err("体检二维码必须为 http:// 局域网或 https:// 中继地址".to_string());
    };
    let Some((authority, path_with_q)) = rest.split_once('/') else {
        return Err("体检二维码缺少路径".to_string());
    };
    if authority.contains('@') || authority.is_empty() {
        return Err("体检二维码主机地址无效".to_string());
    }
    let path = path_with_q.split(['?', '#']).next().unwrap_or(path_with_q);
    let token = path
        .strip_prefix("c/")
        .filter(|t| !t.contains('/'))
        .ok_or_else(|| "体检二维码路径必须为 /c/<token>".to_string())?;
    if !(16..=64).contains(&token.len()) || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("体检二维码令牌格式无效（需 16~64 位十六进制）".to_string());
    }

    let (host, port) = if let Some((h, p_str)) = authority.rsplit_once(':') {
        let port = p_str
            .parse::<u16>()
            .map_err(|_| "体检二维码端口无效".to_string())?;
        if port == 0 {
            return Err("体检二维码端口不能为 0".to_string());
        }
        (h.to_string(), port)
    } else {
        (authority.to_string(), if is_https { 443 } else { 80 })
    };

    if host.is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    {
        return Err("体检二维码主机名无效".to_string());
    }

    let is_lan = if let Ok(IpAddr::V4(v4)) = host.parse::<IpAddr>() {
        v4.is_private() || v4.is_loopback()
    } else {
        false
    };
    if !is_https && !is_lan {
        return Err("明文 HTTP 体检二维码仅允许私有局域网 IPv4 地址".to_string());
    }

    let scheme = if is_https { "https" } else { "http" };
    let submit_url = format!("{}://{}/c/{}", scheme, authority, token);
    Ok(DesktopPhoneCheckQr {
        submit_url,
        token: token.to_string(),
        is_lan,
        host,
        port,
    })
}

pub fn parse_coop_qr(qr_text: &str) -> Result<ParsedCoopQr, String> {
    let trimmed = qr_text.trim();
    if trimmed.starts_with(SPACE_IMPORT_PREFIX) {
        return SpaceBenchmarkQr::decode_uri(trimmed).map(ParsedCoopQr::SpaceBenchmark);
    }
    parse_desktop_phone_check_qr(trimmed).map(ParsedCoopQr::DesktopPhoneCheck)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_benchmark_qr_roundtrips_and_rejects_unknown_credential_fields() {
        let qr = SpaceBenchmarkQr {
            version: 1,
            space_name: "主力 · 洛杉矶".into(),
            expected_ip: "45.77.12.34".into(),
            target_tz: "America/Los_Angeles".into(),
            country_code: "US".into(),
            min_purity_score: 78,
        };
        let uri = qr.encode_uri().expect("encode");
        assert!(uri.starts_with(SPACE_IMPORT_PREFIX));
        let decoded = parse_coop_qr(&uri).expect("decode");
        assert_eq!(decoded, ParsedCoopQr::SpaceBenchmark(qr));

        // Attempt to smuggle a password/cookie field -> MUST be rejected by deny_unknown_fields
        let evil = serde_json::json!({
            "version": 1,
            "space_name": "Evil",
            "expected_ip": "45.77.12.34",
            "target_tz": "America/Los_Angeles",
            "country_code": "US",
            "min_purity_score": 78,
            "password": "leak"
        });
        let evil_uri = format!(
            "{}{}",
            SPACE_IMPORT_PREFIX,
            base64url_encode(&serde_json::to_vec(&evil).expect("json"))
        );
        assert!(SpaceBenchmarkQr::decode_uri(&evil_uri).is_err());

        // Oversized payload rejected
        let huge = format!("{}{}", SPACE_IMPORT_PREFIX, "A".repeat(MAX_QR_URI_BYTES + 10));
        assert!(SpaceBenchmarkQr::decode_uri(&huge).is_err());
    }

    #[test]
    fn desktop_phone_check_qr_parses_lan_and_https_relay_and_rejects_public_http() {
        let lan = parse_coop_qr("http://192.168.1.42:54321/c/0123456789abcdef0123456789abcdef")
            .expect("lan qr");
        match lan {
            ParsedCoopQr::DesktopPhoneCheck(p) => {
                assert!(p.is_lan);
                assert_eq!(p.host, "192.168.1.42");
                assert_eq!(p.port, 54321);
                assert_eq!(p.token.len(), 32);
            }
            _ => panic!("expected phone check"),
        }

        let relay = parse_coop_qr("https://relay.claudeshield.cn/c/abcdef0123456789abcdef0123456789")
            .expect("relay qr");
        match relay {
            ParsedCoopQr::DesktopPhoneCheck(p) => {
                assert!(!p.is_lan);
                assert_eq!(p.port, 443);
            }
            _ => panic!("expected relay"),
        }

        // Plaintext HTTP on public IP/host must be rejected
        assert!(parse_desktop_phone_check_qr("http://8.8.8.8:8080/c/0123456789abcdef0123456789abcdef").is_err());
        // Invalid non-hex token rejected
        assert!(parse_desktop_phone_check_qr("http://192.168.1.5:8080/c/not-a-hex-token!").is_err());
    }
}
