//! Validate a desktop setup request against the active space under the route lock.
use super::{SetupOptions, SetupReport};
use crate::{config::ShieldConfig, profiles::IdentityProfile};
use serde::Deserialize;
use std::io::Read;

// The two disjoint shapes prevent a preference change from being interpreted as
// a full installation. Neither may contain unknown fields.
#[derive(Deserialize)]
#[serde(untagged)]
enum Request {
    Setup(Form),
    Change(PreferenceChange),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Preference {
    DailyPatrol,
    HideOriginal,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreferenceChange {
    original: IdentityProfile,
    preference: Preference,
    enabled: bool,
}

const STALE: &str = "当前身份空间或出口已变化。请返回控制台，重新打开设置并核对。";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Form {
    expected_ip: String,
    proxy_port: u16,
    target_tz: String,
    hide_original: bool,
    enable_autostart: bool,
    enable_daily_patrol: bool,
    app_bundle_path: String,
    profile_name: Option<String>,
    original: Option<IdentityProfile>,
}

fn failed(reason: String) -> SetupReport {
    SetupReport {
        ok: false,
        actions: vec![],
        warnings: vec![reason],
        expected_ip: String::new(),
        proxy_port: 0,
        target_tz: String::new(),
    }
}

pub(crate) fn lock_idle_route(
    cfg: &ShieldConfig,
) -> Result<crate::platform::OperationLock, String> {
    let route = crate::space_switch::acquire_route_op_lock(cfg)?;
    if crate::space_switch::load_inflight(cfg).is_some()
        || crate::node_switch_exec::load_inflight(cfg).is_some()
        || crate::space_exit::probe_in_progress_locked(cfg)
    {
        return Err("正在切换或检测线路，请稍后重试。".into());
    }
    crate::profiles::commit::recover(&cfg.home_dir, &cfg.config_dir)
        .map_err(|e| format!("无法恢复未完成的身份配置，已停止操作：{e}"))?;
    Ok(route)
}

// Lock ordering matches space switching and profile edits. Re-read after acquiring
// the lock so an in-flight form never writes its old binding to another identity.
pub(super) fn with_route(
    cfg: &ShieldConfig,
    apply: impl FnOnce(&ShieldConfig, &IdentityProfile) -> Result<SetupReport, String>,
) -> SetupReport {
    let transaction = || {
        crate::fs_atomic::ensure_dir_private(&cfg.config_dir).map_err(|e| e.to_string())?;
        let _route = lock_idle_route(cfg)?;
        let fresh = ShieldConfig::from_home(cfg.home_dir.clone());
        let current = crate::profiles::strict_active_profile(&fresh)?;
        apply(&fresh, &current)
    };
    transaction().unwrap_or_else(failed)
}

impl Form {
    fn options(
        &self,
        cfg: &ShieldConfig,
        current: &IdentityProfile,
    ) -> Result<SetupOptions, String> {
        let first = !cfg.is_ip_configured()
            && current.is_primary
            && !cfg
                .config_dir
                .join("setup_complete")
                .try_exists()
                .unwrap_or(true)
            && !cfg
                .config_dir
                .join("profiles.json")
                .try_exists()
                .unwrap_or(true);
        let same = self.original.as_ref().map_or(first, |p| p == current);
        if !same {
            return Err(STALE.into());
        }
        let opts = SetupOptions {
            expected_ip: self.expected_ip.clone(),
            proxy_port: self.proxy_port,
            target_tz: self.target_tz.clone(),
            hide_original: self.hide_original,
            enable_autostart: self.enable_autostart,
            enable_daily_patrol: self.enable_daily_patrol,
            enable_proxy_gate: true,
            gate_keep_alive: cfg.gate_keep_alive,
            gate_block_telemetry: cfg.gate_block_telemetry,
            oauth_browser_mode: cfg.oauth_browser_mode.clone(),
            app_bundle_path: self.app_bundle_path.clone(),
            install_aegis: true,
            profile_name: self.profile_name.clone(),
        };
        if let Some(name) = opts.profile_name.as_deref().map(str::trim) {
            if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
                return Err("请输入 1 到 40 个字的身份名称，请勿换行。".into());
            }
        }
        Ok(opts)
    }
}

impl PreferenceChange {
    fn apply(self, cfg: &ShieldConfig, current: &IdentityProfile) -> Result<SetupReport, String> {
        if self.original != *current || !cfg.is_ip_configured() {
            return Err(STALE.into());
        }
        let mut actions = vec![];
        match self.preference {
            Preference::DailyPatrol => actions.push(super::set_daily_patrol(cfg, self.enabled)?),
            Preference::HideOriginal => {
                let bit = if self.enabled { b"1\n" } else { b"0\n" };
                crate::fs_atomic::write_atomic(&cfg.config_dir.join("hide_original"), bit, 0o600)
                    .map_err(|e| format!("无法保存自动隐藏设置：{e}"))?;
                ShieldConfig::invalidate_cache();
                if self.enabled {
                    actions.extend(super::hide_original_claude_app(cfg));
                }
            }
        }
        Ok(SetupReport {
            ok: true,
            actions,
            warnings: vec![],
            expected_ip: current.expected_ip.clone(),
            proxy_port: current.proxy_port,
            target_tz: current.target_tz.clone(),
        })
    }
}

/// The desktop passes one bounded JSON object over stdin, never sensitive values in argv.
pub fn run_app_setup(cfg: &ShieldConfig, input: impl Read) -> SetupReport {
    const LIMIT: u64 = 64 * 1024;
    let mut bytes = Vec::new();
    if input.take(LIMIT + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > LIMIT {
        return failed("无法读取设置或设置过长，请检查后重试。".into());
    }
    let Ok(request) = serde_json::from_slice::<Request>(&bytes) else {
        return failed("设置格式错误，请检查应用和核心版本。".into());
    };
    with_route(cfg, |fresh, current| match request {
        Request::Setup(form) => {
            let opts = form.options(fresh, current)?;
            Ok(super::deploy(fresh, &opts, current))
        }
        Request::Change(change) => change.apply(fresh, current),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture(name: &str) -> (crate::TestTempPath, ShieldConfig, IdentityProfile, Form) {
        let home = crate::TestTempPath(
            std::env::temp_dir().join(format!("setup-{name}-{}", std::process::id())),
        );
        fs::create_dir(&*home).unwrap();
        let mut cfg = ShieldConfig::from_home(home.to_path_buf());
        cfg.expected_ip = "192.0.2.44".into();
        cfg.gate_keep_alive = false;
        let profile = crate::profiles::strict_active_profile(&cfg).unwrap();
        let form = Form {
            expected_ip: "192.0.2.55".into(),
            proxy_port: 9944,
            target_tz: "UTC".into(),
            app_bundle_path: "/Applications/Claude Shield.app".into(),
            enable_autostart: false,
            enable_daily_patrol: false,
            hide_original: false,
            profile_name: Some("工作空间".into()),
            original: Some(profile.clone()),
        };
        (home, cfg, profile, form)
    }

    #[test]
    fn setup_preserves_gate_policy_and_rejects_stale_forms() {
        let (_home, cfg, original, mut form) = fixture("preferences");
        let opts = form.options(&cfg, &original).unwrap();
        assert_eq!(
            (opts.expected_ip, opts.proxy_port, opts.target_tz),
            ("192.0.2.55".to_string(), 9944, "UTC".to_string())
        );
        assert!(!opts.gate_keep_alive && opts.enable_proxy_gate && opts.profile_name.is_some());
        for field in ["name", "store", "id", "ip", "port", "tz"] {
            let mut changed = original.clone();
            match field {
                "name" => changed.name.push('2'),
                "store" => changed.store_uuid.push('2'),
                "id" => changed.id.push('2'),
                "ip" => changed.expected_ip.push('2'),
                "port" => changed.proxy_port = 8000,
                _ => changed.target_tz = "UTC".into(),
            }
            assert!(form.options(&cfg, &changed).is_err(), "{field}");
        }
        form.original = None;
        assert!(form.options(&cfg, &original).is_err());
        form.original = Some(original.clone());
        for name in ["   ", "two\nlines", &"测".repeat(41)] {
            form.profile_name = Some(name.to_owned());
            assert!(form.options(&cfg, &original).is_err());
        }
    }

    #[test]
    fn desktop_setup_and_preference_toggles_are_isolated() {
        use std::os::unix::fs::MetadataExt;
        let (home, cfg, _, _) = fixture("desktop-request");
        let submit = |value: serde_json::Value| {
            run_app_setup(&cfg, serde_json::to_vec(&value).unwrap().as_slice())
        };
        assert!(!crate::aegis_install::is_real_home(&cfg));
        let request = serde_json::json!({
            "expected_ip": "192.0.2.33", "target_tz": "Asia/Tokyo", "proxy_port": 8290,
            "app_bundle_path": "/Applications/Claude Shield.app", "hide_original": false,
            "enable_autostart": false, "enable_daily_patrol": false, "profile_name": "--no-gate"
        });
        let report = submit(request.clone());
        assert!(report.ok, "{:?}", report.warnings);
        let fresh = || ShieldConfig::from_home(home.to_path_buf());
        let current = crate::profiles::strict_active_profile(&fresh()).unwrap();
        assert_eq!(current.name, "--no-gate");
        assert_eq!(current.expected_ip, "192.0.2.33");
        assert_eq!(current.proxy_port, 8290);
        assert_eq!(current.target_tz, "Asia/Tokyo");
        assert!(fresh().gate_enabled);
        assert!(
            !submit(request).ok,
            "a first-run form must not replace an existing space"
        );
        let dir = &cfg.config_dir;
        let protected = [
            dir.join("expected_ip"),
            dir.join("gate_port"),
            dir.join("profiles.json"),
            home.join(".claude/settings.json"),
            home.join(".local/bin/claude"),
            home.join(".local/bin/claude-shield-core"),
            home.join(".zshrc"),
        ];
        let stamps = || {
            protected
                .each_ref()
                .map(|path| fs::metadata(path).unwrap().ino())
        };
        let before = stamps();
        assert_eq!(fs::metadata(&protected[0]).unwrap().mode() & 0o777, 0o600);
        let change = |key: &str, enabled: bool| {
            serde_json::json!({
                "original": current, "preference": key, "enabled": enabled
            })
        };
        let patrol = home.join("Library/LaunchAgents/com.local.claude.shield.patrol.plist");
        assert!(submit(change("daily_patrol", true)).ok);
        assert!(patrol.is_file() && !fresh().hide_original);
        let patrol_inode = fs::metadata(&patrol).unwrap().ino();
        assert!(submit(change("hide_original", true)).ok);
        assert_eq!(fs::metadata(&patrol).unwrap().ino(), patrol_inode);
        assert!(fresh().hide_original);
        let mut invalid = change("hide_original", false);
        invalid["original"]["name"] = "stale".into();
        assert!(!submit(invalid).ok);
        assert!(!submit(change("gate_enabled", false)).ok);
        let mut mixed = change("daily_patrol", false);
        mixed["proxy_port"] = 17897.into();
        assert!(!submit(mixed).ok);
        assert!(patrol.is_file());
        assert!(submit(change("daily_patrol", false)).ok);
        assert!(!patrol.exists() && fresh().hide_original && fresh().gate_enabled);
        assert_eq!(before, stamps());
    }

    #[test]
    fn incomplete_or_oversize_input_and_route_contention_cannot_write_configuration() {
        let (_home, cfg, _, _) = fixture("invalid-form");
        for data in [vec![], b"{}".to_vec(), vec![b' '; 65537], vec![0xff]] {
            assert!(!run_app_setup(&cfg, data.as_slice()).ok);
        }
        let _lock = crate::space_switch::acquire_route_op_lock(&cfg).unwrap();
        let report = with_route(&cfg, |_, _| {
            panic!("should not enter setup while switching")
        });
        assert!(!report.ok);
        assert!(!cfg.config_dir.join("expected_ip").exists());
        assert!(!cfg.config_dir.join("setup_complete").exists());
    }
}
