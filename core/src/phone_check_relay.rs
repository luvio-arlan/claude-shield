//! Ephemeral HTTPS relay client for 扫码给手机体检 (Cloudflare Workers + Durable Objects).
//!
//! Lets phones scan QR codes over corporate Wi‑Fi (with AP isolation) or 4G/5G cellular on both
//! macOS and Windows while keeping ALL scoring, Mac exit comparison, and purity intel strictly
//! local on the desktop. Falls back seamlessly to the local LAN server when unreachable.

use crate::config::ShieldConfig;
use crate::phone_check::{
    expire_session, finish_session, is_session_current, mark_checking, mint_csprng_token,
    register_relay_session, run_check, snapshot, PhoneCheckSession, PHONE_CHECK_TTL_SECS,
};
use crate::phone_check_verdict::PhoneReport;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

pub const DEFAULT_RELAY_BASE: &str = "https://check.claudeshield.cn";
pub const FALLBACK_RELAY_BASE: &str = "https://claudeshield-phone-check-relay.luvio8888.workers.dev";
const RELAY_ENV_KEY: &str = "CLAUDE_SHIELD_PHONE_CHECK_RELAY";
const CREATE_TIMEOUT: Duration = Duration::from_secs(4);
const POLL_WAIT_SECS: u64 = 12;
const POLL_HTTP_TIMEOUT: Duration = Duration::from_secs(18);
const RESULT_TIMEOUT: Duration = Duration::from_secs(6);
const DELETE_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_POLL_ERRORS: u32 = 8;

#[derive(Debug, Clone)]
pub(crate) struct RelayCleanup {
    base: String,
    token: String,
    secret: String,
    proxy_url: Option<String>,
}

impl RelayCleanup {
    pub(crate) fn delete_async(self) {
        let _ = std::thread::Builder::new()
            .name("shield-phone-relay-del".into())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
                    return;
                };
                rt.block_on(async move {
                    let client = match self.proxy_url {
                        Some(ref p) => build_client_with_proxy(p, DELETE_TIMEOUT.as_secs()),
                        None => crate::probe::build_direct_v4_client(DELETE_TIMEOUT.as_secs()),
                    };
                    if let Ok(c) = client {
                        let url = format!("{}/api/phone-check/sessions/{}", self.base, self.token);
                        let _ = c
                            .delete(url)
                            .header("X-Session-Secret", &self.secret)
                            .timeout(DELETE_TIMEOUT)
                            .send()
                            .await;
                    }
                });
            });
    }
}

#[derive(Serialize)]
struct CreateSessionReq<'a> {
    token: &'a str,
    secret: &'a str,
    ttl: u64,
}

#[derive(Deserialize)]
struct PollResp {
    phase: String,
    #[serde(default)]
    report: Option<PhoneReport>,
}

/// Strictly validate relay base URL: HTTPS only in production; loopback HTTP allowed for tests.
pub(crate) fn parse_relay_base(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("off")
        || trimmed.eq_ignore_ascii_case("local")
    {
        return None;
    }
    if trimmed.chars().any(|c| c.is_whitespace() || matches!(c, '@' | '?' | '#')) {
        return None;
    }
    let is_https = trimmed.strip_prefix("https://").is_some_and(|h| !h.is_empty());
    let is_loopback_http = trimmed
        .strip_prefix("http://")
        .is_some_and(|h| h.starts_with("127.0.0.1:") || h.starts_with("localhost:"));
    if is_https || is_loopback_http {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn resolved_relay_bases(cfg: &ShieldConfig) -> Vec<String> {
    if let Ok(val) = std::env::var(RELAY_ENV_KEY) {
        return parse_relay_base(&val).into_iter().collect();
    }
    // Stay strictly hermetic in temp-home tests unless explicitly overridden by env.
    if !crate::platform::is_real_home_path(&cfg.home_dir) {
        return Vec::new();
    }
    vec![DEFAULT_RELAY_BASE.to_string(), FALLBACK_RELAY_BASE.to_string()]
}

fn build_client_with_proxy(proxy_url: &str, timeout_secs: u64) -> Result<Client, reqwest::Error> {
    Client::builder()
        .proxy(reqwest::Proxy::all(proxy_url)?)
        .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(timeout_secs.min(3)))
        .build()
}

async fn try_create_with_client(
    client: &Client,
    base: &str,
    token: &str,
    secret: &str,
) -> bool {
    let url = format!("{base}/api/phone-check/sessions");
    let body = CreateSessionReq { token, secret, ttl: PHONE_CHECK_TTL_SECS };
    match client.post(url).json(&body).timeout(CREATE_TIMEOUT).send().await {
        Ok(resp) => resp.status().is_success(),
        Err(_) => false,
    }
}

/// Attempts to open an ephemeral HTTPS relay session (custom domain first, then non-`.cn`
/// Cloudflare Workers fallback for corporate Wi‑Fi that SNI-blocks direct `.cn` domains).
/// Returns `None` on total failure so the caller falls back cleanly to the local LAN listener.
pub(crate) fn try_start_relay(cfg: &ShieldConfig) -> Option<PhoneCheckSession> {
    for base in resolved_relay_bases(cfg) {
        if let Some(session) = start_relay_with_base(cfg, &base) {
            return Some(session);
        }
    }
    None
}

pub(crate) fn start_relay_with_base(cfg: &ShieldConfig, base_raw: &str) -> Option<PhoneCheckSession> {
    let base = parse_relay_base(base_raw)?;
    let token = mint_csprng_token()?;
    let secret = mint_csprng_token()?;

    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
    let is_loopback = base.starts_with("http://");
    let (client, proxy_url) = rt.block_on(async {
        if let Ok(direct) = crate::probe::build_direct_v4_client(POLL_HTTP_TIMEOUT.as_secs()) {
            if try_create_with_client(&direct, &base, &token, &secret).await {
                return Some((direct, None));
            }
        }
        if !is_loopback && cfg.proxy_port > 0 {
            let purl = cfg.proxy_http_url();
            if let Ok(proxied) = build_client_with_proxy(&purl, POLL_HTTP_TIMEOUT.as_secs()) {
                if try_create_with_client(&proxied, &base, &token, &secret).await {
                    return Some((proxied, Some(purl)));
                }
            }
        }
        None
    })?;

    let deadline = Instant::now() + Duration::from_secs(PHONE_CHECK_TTL_SECS);
    let phone_url = format!("{base}/c/{token}");
    let cleanup = RelayCleanup {
        base: base.clone(),
        token: token.clone(),
        secret: secret.clone(),
        proxy_url,
    };
    let generation = register_relay_session(phone_url, deadline, cleanup.clone())?;
    let cfg_owned = cfg.clone();

    let spawned = std::thread::Builder::new()
        .name("shield-phone-relay".into())
        .spawn(move || {
            poll_loop(rt, client, base, token, secret, generation, deadline, cfg_owned);
        });
    if spawned.is_err() {
        cleanup.delete_async();
        return None;
    }
    Some(snapshot())
}

#[allow(clippy::too_many_arguments)]
fn poll_loop(
    rt: tokio::runtime::Runtime,
    client: Client,
    base: String,
    token: String,
    secret: String,
    generation: u64,
    deadline: Instant,
    cfg: ShieldConfig,
) {
    let poll_url = format!("{base}/api/phone-check/sessions/{token}?wait={POLL_WAIT_SECS}");
    let result_url = format!("{base}/api/phone-check/sessions/{token}/result");
    let mut consecutive_errs = 0u32;

    while is_session_current(generation) && Instant::now() < deadline {
        let resp = rt.block_on(async {
            client
                .get(&poll_url)
                .header("X-Session-Secret", &secret)
                .timeout(POLL_HTTP_TIMEOUT)
                .send()
                .await
        });
        match resp {
            Ok(r) if r.status().as_u16() == 404 => {
                expire_session(generation);
                return;
            }
            Ok(r) if r.status().is_success() => {
                consecutive_errs = 0;
                let parsed = rt.block_on(async { r.json::<PollResp>().await.ok() });
                if let Some(p) = parsed {
                    if p.phase == "checking" {
                        if let Some(report) = p.report {
                            if !mark_checking(generation) {
                                return;
                            }
                            let verdict = run_check(&cfg, &report);
                            let _ = rt.block_on(async {
                                client
                                    .post(&result_url)
                                    .header("X-Session-Secret", &secret)
                                    .json(&verdict)
                                    .timeout(RESULT_TIMEOUT)
                                    .send()
                                    .await
                            });
                            finish_session(generation, verdict);
                            return;
                        }
                    }
                }
            }
            _ => {
                consecutive_errs = consecutive_errs.saturating_add(1);
                if consecutive_errs >= MAX_POLL_ERRORS {
                    expire_session(generation);
                    return;
                }
                std::thread::sleep(Duration::from_millis(600));
            }
        }
    }
    let _ = snapshot();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    #[test]
    fn relay_base_url_validation_rejects_cleartext_public_hosts() {
        assert_eq!(parse_relay_base("https://check.claudeshield.cn/"), Some("https://check.claudeshield.cn".into()));
        assert_eq!(parse_relay_base("http://127.0.0.1:8787/"), Some("http://127.0.0.1:8787".into()));
        assert_eq!(parse_relay_base("http://localhost:8787"), Some("http://localhost:8787".into()));
        assert_eq!(parse_relay_base("http://check.claudeshield.cn"), None);
        assert_eq!(parse_relay_base("https://user@evil.example"), None);
        assert_eq!(parse_relay_base("off"), None);
        assert_eq!(parse_relay_base("local"), None);
        assert_eq!(parse_relay_base(""), None);
    }

    fn read_http_req(stream: &mut std::net::TcpStream) -> (String, String) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
        let mut buf = Vec::new();
        let mut tmp = [0u8; 2048];
        let head_end = loop {
            let n = stream.read(&mut tmp).unwrap_or(0);
            if n == 0 {
                return (String::from_utf8_lossy(&buf).into_owned(), String::new());
            }
            buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
        };
        let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
        let cl = head
            .lines()
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case("content-length"))
            .and_then(|(_, v)| v.trim().parse::<usize>().ok())
            .unwrap_or(0);
        while buf.len() < head_end + cl {
            let n = stream.read(&mut tmp).unwrap_or(0);
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
        }
        let body = String::from_utf8_lossy(&buf[head_end..buf.len().min(head_end + cl)]).into_owned();
        (head, body)
    }

    #[test]
    fn relay_roundtrip_scores_report_and_delivers_verdict() {
        let _guard = crate::phone_check::test_lock().lock().unwrap_or_else(|e| e.into_inner());
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock relay");
        let port = listener.local_addr().unwrap().port();
        let delivered = Arc::new(Mutex::new(Option::<String>::None));
        let delivered_srv = Arc::clone(&delivered);

        let srv = std::thread::spawn(move || {
            let mut stored_secret = String::new();
            for step in 0..3 {
                let (mut stream, _) = listener.accept().expect("accept");
                let (head, body) = read_http_req(&mut stream);
                let first = head.lines().next().unwrap_or("");
                if step == 0 && first.starts_with("POST /api/phone-check/sessions ") {
                    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
                    stored_secret = v["secret"].as_str().unwrap().to_string();
                    let _ = stream.write_all(b"HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}");
                } else if step == 1 && first.starts_with("GET /api/phone-check/sessions/") {
                    assert!(head.contains(&stored_secret));
                    let resp_body = r#"{"phase":"checking","report":{"webrtc_status":"unsupported","languages":["en-US"]}}"#;
                    let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", resp_body.len(), resp_body);
                    let _ = stream.write_all(resp.as_bytes());
                } else if step == 2 && first.contains("/result ") {
                    assert!(head.contains(&stored_secret));
                    *delivered_srv.lock().unwrap() = Some(body);
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}");
                }
            }
        });

        let home = std::env::temp_dir().join(format!("cs-relay-{}", std::process::id()));
        let cfg = ShieldConfig::from_home(home.clone());
        let base = format!("http://127.0.0.1:{port}");
        let s = start_relay_with_base(&cfg, &base).expect("relay started");
        assert_eq!(s.phase, "waiting");
        assert!(s.url.as_deref().unwrap().starts_with(&format!("{base}/c/")));

        for _ in 0..40 {
            if snapshot().phase == "done" {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let done = snapshot();
        assert_eq!(done.phase, "done");
        assert!(done.result.is_some());
        srv.join().expect("mock relay server exited");
        let posted = delivered.lock().unwrap().clone().expect("verdict posted to relay");
        assert!(posted.contains("\"items\""));

        crate::phone_check::stop();
        let _ = std::fs::remove_dir_all(home);
    }
}
