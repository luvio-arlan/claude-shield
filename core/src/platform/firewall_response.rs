use super::PfGuardStatus;

#[derive(serde::Deserialize)]
pub(super) struct FirewallResponse {
    ok: bool,
    error: Option<String>,
    status: PfGuardStatus,
    boot_session_uuid: String,
    anchor_hash: String,
}

impl FirewallResponse {
    pub(super) fn validate(self, boot: &str) -> Result<PfGuardStatus, String> {
        if !self.ok {
            return Err(self.error.unwrap_or(self.status.note));
        }
        if boot.is_empty() || boot == "win-boot-unknown" || self.boot_session_uuid != boot {
            return Err("无法确认当前启动会话的防火墙状态".into());
        }
        if self.status.active || self.status.kernel_verified {
            let hash = self
                .status
                .loaded_rules
                .bytes()
                .fold(0xcbf29ce484222325u64, |h, b| {
                    (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
                });
            if !self.status.active
                || !self.status.kernel_verified
                || self.status.active_rules_count == 0
                || self.status.loaded_rules.is_empty()
                || format!("{hash:016x}") != self.anchor_hash
            {
                return Err("防火墙内核规则未通过校验".into());
            }
        }
        Ok(self.status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn active_reply_requires_nonempty_kernel_rules_and_matching_hash() {
        let raw = serde_json::json!({"ok":true,"error":null,"boot_session_uuid":"boot","anchor_hash":"a430d84680aabd0b","status":{"anchor_name":"com.local.claude.shield.wfp","anchor_file_exists":true,"pf_conf_hooked":true,"launch_daemon_installed":true,"kernel_verified":true,"active_rules_count":2,"active":true,"loaded_rules":"hello","verified_at":"now","note":"ok"}});
        let verify = |v| {
            serde_json::from_value::<FirewallResponse>(v)
                .unwrap()
                .validate("boot")
                .is_ok()
        };
        assert!(verify(raw.clone()));
        for (key, value) in [
            ("kernel_verified", false.into()),
            ("active_rules_count", 0.into()),
            ("loaded_rules", "changed".into()),
        ] {
            let mut changed = raw.clone();
            changed["status"][key] = value;
            assert!(!verify(changed));
        }
        let mut stale = raw;
        stale["boot_session_uuid"] = "old".into();
        assert!(!verify(stale));
    }
    #[test]
    fn inactive_reply_never_authenticates_an_unknown_or_stale_boot() {
        for (service, core, valid) in [
            ("a", "b", false),
            ("win-boot-unknown", "win-boot-unknown", false),
            ("a", "a", true),
        ] {
            let response = FirewallResponse {
                ok: true,
                error: None,
                status: PfGuardStatus::default(),
                boot_session_uuid: service.into(),
                anchor_hash: String::new(),
            };
            assert_eq!(response.validate(core).is_ok(), valid);
        }
    }
}
