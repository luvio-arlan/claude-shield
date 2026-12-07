use crate::commands::{blocking, config, Reply};
use claude_shield_core::config::ShieldConfig;
use serde::{Deserialize, Serialize};

const FILE: &str = "guardian_serial.json";

#[derive(Serialize, Deserialize)]
pub struct GuardianSerialClaimResult {
    serial: u64,
    source: String,
}

fn resolve(cfg: &ShieldConfig) -> Reply<GuardianSerialClaimResult> {
    match std::fs::read(cfg.config_dir.join(FILE)) {
        Ok(bytes) => {
            if let Ok(record) = serde_json::from_slice::<GuardianSerialClaimResult>(&bytes) {
                if record.serial > 0 {
                    return Ok(record);
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    let record = GuardianSerialClaimResult {
        serial: 1,
        source: "founder".into(),
    };
    cfg.write_config_json(FILE, &record)?;
    Ok(record)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claim_guardian_serial(_proxy_port: Option<u16>) -> Reply<GuardianSerialClaimResult> {
    blocking(|| resolve(&config())).await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_local_record() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = ShieldConfig::from_home(dir.path().into());
        assert_eq!(resolve(&cfg).unwrap().serial, 1);
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(cfg.config_dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(saved, serde_json::json!({"serial":1,"source":"founder"}));
        cfg.write_config_json(
            FILE,
            &serde_json::json!({"serial":42,"source":"github_releases"}),
        )
        .unwrap();
        assert_eq!(resolve(&cfg).unwrap().serial, 42);
    }
}
