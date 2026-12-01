use crate::commands::{blocking, config, Reply};
use crate::updater::{client, github_get};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

#[cfg(any(test, windows))]
fn digest(guid: &str) -> Reply<String> {
    let guid = guid.trim();
    if guid.is_empty() {
        return Err("设备标识不可用".into());
    }
    Ok(hex::encode(Sha256::digest(format!(
        "claude-shield-guardian-v1:{guid}"
    ))))
}
#[cfg(windows)]
fn device_hash() -> Reply<String> {
    use crate::commands::err;
    use winreg::{enums::*, RegKey};
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Cryptography",
            KEY_READ | KEY_WOW64_64KEY,
        )
        .map_err(err)?;
    digest(&key.get_value::<String, _>("MachineGuid").map_err(err)?)
}
#[cfg(not(windows))]
fn device_hash() -> Reply<String> {
    Err("Windows 设备标识不可用".into())
}

#[derive(Serialize)]
struct Claim {
    h: String,
    n: u64,
}
impl Claim {
    fn new(h: String) -> Reply<Self> {
        let prefix = Sha256::new().chain_update(&h).chain_update(":");
        for n in 0u64..4_000_000 {
            let hash = prefix.clone().chain_update(n.to_string()).finalize();
            if hash[..2] == [0, 0] {
                return Ok(Self { h, n });
            }
        }
        Err("设备登记校验未完成".into())
    }
}
#[derive(Serialize, Deserialize)]
pub struct GuardianSerialClaimResult {
    serial: u64,
    source: String,
}
#[derive(Deserialize)]
struct Assigned {
    serial: u64,
}

async fn claim(port: u16) -> Reply<GuardianSerialClaimResult> {
    let body = blocking(|| Claim::new(device_hash()?)).await??;
    for candidate in [port, 0] {
        let client = client(candidate, reqwest::redirect::Policy::none()).await?;
        if let Ok(r) = client
            .post("https://claudeshield.cn/api/guardian/claim")
            .json(&body)
            .send()
            .await
        {
            if r.status().is_success() {
                if let Ok(Assigned {
                    serial: serial @ 2..,
                }) = r.json().await
                {
                    return Ok(GuardianSerialClaimResult {
                        serial,
                        source: "guardian_registry".into(),
                    });
                }
            }
        }
    }
    Err("暂时无法连接守护编号登记服务".into())
}

async fn download_estimate(port: u16) -> Option<GuardianSerialClaimResult> {
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        download_count: u64,
    }
    #[derive(Deserialize)]
    struct Release {
        draft: bool,
        assets: Vec<Asset>,
    }
    let releases: Vec<Release> = github_get(
        "https://api.github.com/repos/luvio-arlan/claude-shield/releases?per_page=100",
        port,
    )
    .await
    .ok()?
    .error_for_status()
    .ok()?
    .json()
    .await
    .ok()?;
    let total = releases
        .into_iter()
        .filter(|r| !r.draft)
        .flat_map(|r| r.assets)
        .filter(|a| {
            let name = a.name.to_ascii_lowercase();
            name.ends_with(".dmg") || name.ends_with(".zip")
        })
        .fold(1u64, |total, a| total.saturating_add(a.download_count));
    Some(GuardianSerialClaimResult {
        serial: total.max(2),
        source: "github_releases".into(),
    })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claim_guardian_serial(proxy_port: Option<u16>) -> Reply<GuardianSerialClaimResult> {
    const FILE: &str = "guardian_serial.json";
    static FAILED: tokio::sync::Mutex<Option<Instant>> = tokio::sync::Mutex::const_new(None);
    let mut failed = FAILED.lock().await;
    let cfg = config();
    let cached = std::fs::read(cfg.config_dir.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<GuardianSerialClaimResult>(&b).ok())
        .filter(|r| r.serial > 0);
    if cached
        .as_ref()
        .is_some_and(|r| r.serial == 1 || r.source == "founder" || r.source == "guardian_registry")
        || failed.is_some_and(|t| t.elapsed() < Duration::from_secs(600))
    {
        return cached.ok_or_else(|| "编号暂未分配，稍后将再试".into());
    }
    let port = proxy_port.unwrap_or(cfg.proxy_port);
    let record = match claim(port).await {
        Ok(record) => {
            *failed = None;
            record
        }
        Err(message) => {
            *failed = Some(Instant::now());
            if let Some(record) = cached {
                return Ok(record);
            }
            download_estimate(port).await.ok_or(message)?
        }
    };
    cfg.write_config_json(FILE,&serde_json::json!({"serial":record.serial,"source":record.source,"assigned_at":chrono::Utc::now().timestamp()}))?;
    Ok(record)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn salted_hash_and_wire_payload() -> Reply<()> {
        let h = digest(" test-guid\n")?;
        assert_eq!(
            h,
            "add988d0075772882fd85ff115203486d9f3d9f196b15fc7f5324796f4adb381"
        );
        assert!(digest(" ").is_err());
        let body = Claim::new(h.clone())?;
        assert_eq!(
            serde_json::json!(body),
            serde_json::json!({"h":h,"n":body.n})
        );
        assert_eq!(&Sha256::digest(format!("{h}:{}", body.n))[..2], &[0, 0]);
        Ok(())
    }
}
