use serde::{Deserialize, Serialize};

pub const PIPE: &str = r"\\.\pipe\claude-shield-fw";
pub const INPUT_LIMIT: usize = 16 * 1024;
pub const OUTPUT_LIMIT: usize = 256 * 1024;
pub const ANCHOR: &str = "com.local.claude.shield.wfp";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirewallRequest {
    pub cmd: String,
    #[serde(default)]
    pub expected_ip: Option<String>,
    #[serde(default)]
    pub proxy_port: Option<u16>,
    #[serde(default)]
    pub gate_port: Option<u16>,
    #[serde(default)]
    pub proxy_app_paths: Vec<String>,
}

impl FirewallRequest {
    pub fn decode(data: &[u8]) -> Result<Self, String> {
        if data.len() > INPUT_LIMIT {
            return Err("请求超过大小限制".into());
        }
        let req: Self = serde_json::from_slice(data).map_err(|e| e.to_string())?;
        req.validate()?;
        Ok(req)
    }
    pub fn validate(&self) -> Result<(), String> {
        match self.cmd.as_str() {
            "status" | "enable" | "reload" | "disable" => (),
            _ => return Err("未知的防火墙命令".into()),
        }
        if self.proxy_port == Some(0) || self.gate_port == Some(0) {
            return Err("端口必须介于 1 和 65535 之间".into());
        }
        if self.proxy_app_paths.len() > 16
            || self
                .proxy_app_paths
                .iter()
                .any(|p| p.len() > 1024 || p.chars().any(char::is_control))
        {
            return Err("代理程序路径过长、过多或包含控制字符".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FirewallStatusPayload {
    pub anchor_name: String,
    pub anchor_file_exists: bool,
    pub pf_conf_hooked: bool,
    pub launch_daemon_installed: bool,
    pub kernel_verified: bool,
    pub active_rules_count: usize,
    pub active: bool,
    pub loaded_rules: String,
    pub verified_at: Option<String>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirewallResponse {
    pub ok: bool,
    pub error: Option<String>,
    pub status: FirewallStatusPayload,
    pub boot_session_uuid: String,
    pub anchor_hash: String,
}

pub fn verified(registered: bool, expected: usize, matched: usize, enumerated: usize) -> bool {
    registered && expected != 0 && expected == matched && matched == enumerated
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wire_contract() {
        let req = FirewallRequest::decode(br#"{"cmd":"status"}"#).unwrap();
        assert!(FirewallRequest::decode(&vec![b' '; INPUT_LIMIT + 1]).is_err());
        assert!(req.validate().is_ok());
        assert!(FirewallRequest {
            cmd: "other".into(),
            ..req
        }
        .validate()
        .is_err());
        let payload = serde_json::to_value(FirewallStatusPayload::default()).unwrap();
        assert_eq!(payload.as_object().unwrap().len(), 10);
        assert!(payload["verified_at"].is_null());
    }
    #[test]
    fn proof_requires_full_nonempty_live_match() {
        assert!(!verified(true, 0, 0, 0));
        assert!(!verified(false, 3, 3, 3));
        assert!(!verified(true, 3, 2, 3));
        assert!(!verified(true, 3, 3, 4));
        assert!(verified(true, 3, 3, 3));
    }
}
