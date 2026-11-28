use crate::browser_engine::{
    BrowserCapsuleSnapshot, BrowserEngine, BrowserEngineInfo, BrowserLaunchOutcome, CamoufoxEngine,
    FingerprintChromiumEngine, NativeChromeEngine,
};
use crate::config::ShieldConfig;
use crate::fingerprint::{
    load_or_create_fingerprint, profile_root_dir, regenerate_fingerprint, sanitize_profile_id,
    BrowserFingerprintProfile,
};
use crate::gate_ipc::ensure_gate_daemon_started;
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

fn all_engines() -> [Box<dyn BrowserEngine>; 3] {
    [
        Box::new(NativeChromeEngine),
        Box::new(FingerprintChromiumEngine),
        Box::new(CamoufoxEngine),
    ]
}

fn find_engine_by_id(id: &str) -> Option<Box<dyn BrowserEngine>> {
    all_engines().into_iter().find(|e| e.id() == id)
}

fn resolve_active_engine_id(cfg: &ShieldConfig, requested: &str) -> String {
    if requested == "external_clipboard" {
        return "external_clipboard".to_string();
    }
    if requested != "auto" {
        if let Some(eng) = find_engine_by_id(requested) {
            if eng.detect_binary(cfg).is_some() {
                return requested.to_string();
            }
        }
    }
    // Auto priority: Native Chrome (0MB ultra-stable) -> Fingerprint-Chromium -> Camoufox -> Clipboard
    for id in ["native_chrome", "fingerprint_chromium", "camoufox"] {
        if let Some(eng) = find_engine_by_id(id) {
            if eng.detect_binary(cfg).is_some() {
                return id.to_string();
            }
        }
    }
    "external_clipboard".to_string()
}

pub fn inspect_browser_capsule(cfg: &ShieldConfig, profile_id: &str) -> BrowserCapsuleSnapshot {
    let clean_id = sanitize_profile_id(profile_id);
    let fp = load_or_create_fingerprint(cfg, &clean_id);
    let active_engine = resolve_active_engine_id(cfg, &cfg.browser_engine);
    let pdir = profile_root_dir(cfg, &clean_id);

    let mut engines: Vec<BrowserEngineInfo> = all_engines()
        .into_iter()
        .map(|eng| {
            let detected = eng.detect_binary(cfg);
            let id = eng.id().to_string();
            BrowserEngineInfo {
                selected: active_engine == id || cfg.browser_engine == id,
                installed: detected.is_some(),
                binary_path: detected.map(|p| p.display().to_string()),
                id,
                name: eng.display_name().to_string(),
                tier: eng.tier_label().to_string(),
                hardware_spoof: eng.supports_hardware_spoof(),
                summary: eng.summary().to_string(),
            }
        })
        .collect();

    engines.push(BrowserEngineInfo {
        id: "external_clipboard".to_string(),
        name: "外部指纹浏览器（剪贴板）".to_string(),
        tier: "Tier 3 · 兼容模式".to_string(),
        installed: true,
        selected: active_engine == "external_clipboard"
            || cfg.browser_engine == "external_clipboard",
        binary_path: None,
        hardware_spoof: true,
        summary: "保留传统剪贴板拦截模式，将 OAuth 授权链接复制后交由 AdsPower 等外部商业指纹浏览器打开。".to_string(),
    });

    BrowserCapsuleSnapshot {
        configured_engine: cfg.browser_engine.clone(),
        active_engine,
        oauth_browser_mode: cfg.oauth_browser_mode.clone(),
        gate_port: cfg.client_proxy_port(),
        gate_enabled: cfg.gate_enabled,
        profile_dir: pdir.display().to_string(),
        fingerprint: fp,
        engines,
    }
}

pub fn set_browser_engine_preference(
    cfg: &ShieldConfig,
    engine_id: &str,
) -> Result<BrowserCapsuleSnapshot, String> {
    let trimmed = engine_id.trim();
    if !matches!(
        trimmed,
        "auto" | "native_chrome" | "fingerprint_chromium" | "camoufox" | "external_clipboard"
    ) {
        return Err(format!("不支持的浏览器引擎标识: {}", trimmed));
    }
    let _ = fs::create_dir_all(&cfg.config_dir);
    fs::write(cfg.config_dir.join("browser_engine"), format!("{}\n", trimmed))
        .map_err(|e| format!("写入浏览器引擎配置失败: {}", e))?;
    let updated = ShieldConfig::from_home(cfg.home_dir.clone());
    Ok(inspect_browser_capsule(&updated, "primary"))
}

pub fn set_oauth_browser_mode(cfg: &ShieldConfig, mode: &str) -> Result<String, String> {
    let trimmed = mode.trim();
    if !matches!(trimmed, "capsule" | "clipboard") {
        return Err(format!("不支持的 OAuth 接管模式: {}", trimmed));
    }
    let _ = fs::create_dir_all(&cfg.config_dir);
    fs::write(
        cfg.config_dir.join("oauth_browser_mode"),
        format!("{}\n", trimmed),
    )
    .map_err(|e| format!("写入 OAuth 接管模式失败: {}", e))?;
    Ok(trimmed.to_string())
}

pub fn regenerate_capsule_fingerprint(
    cfg: &ShieldConfig,
    profile_id: &str,
) -> BrowserFingerprintProfile {
    regenerate_fingerprint(cfg, profile_id)
}

fn validate_launch_url(raw: Option<&str>) -> Result<String, String> {
    let url = raw.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("https://claude.ai/");
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(format!("仅允许打开 http(s) 安全链接，已拒绝: {}", url));
    }
    if url.contains('\n') || url.contains('\r') || url.contains('\0') {
        return Err("链接包含非法控制字符，已拒绝打开".to_string());
    }
    Ok(url.to_string())
}

fn copy_to_clipboard(text: &str) {
    if let Ok(mut child) = Command::new("/usr/bin/pbcopy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

pub fn launch_browser_capsule(
    cfg: &ShieldConfig,
    profile_id: &str,
    raw_url: Option<&str>,
    engine_override: Option<&str>,
) -> BrowserLaunchOutcome {
    let url = match validate_launch_url(raw_url) {
        Ok(u) => u,
        Err(msg) => {
            return BrowserLaunchOutcome {
                ok: false,
                engine_used: "none".to_string(),
                pid: None,
                url: String::new(),
                message: msg,
            };
        }
    };

    let requested = engine_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(cfg.browser_engine.as_str());
    let resolved_id = resolve_active_engine_id(cfg, requested);

    if resolved_id == "external_clipboard" {
        copy_to_clipboard(&url);
        return BrowserLaunchOutcome {
            ok: true,
            engine_used: "external_clipboard".to_string(),
            pid: None,
            url,
            message: "已将链接复制到剪贴板，请粘贴到您的外部指纹浏览器中打开".to_string(),
        };
    }

    if cfg.gate_enabled {
        if let Err(err) = ensure_gate_daemon_started(cfg) {
            return BrowserLaunchOutcome {
                ok: false,
                engine_used: resolved_id,
                pid: None,
                url,
                message: format!("本地 0ms 安全闸门未就绪，已阻止启动浏览器防裸连：{}", err),
            };
        }
    }

    let Some(engine) = find_engine_by_id(&resolved_id) else {
        return BrowserLaunchOutcome {
            ok: false,
            engine_used: resolved_id,
            pid: None,
            url,
            message: "未找到匹配的浏览器引擎适配器".to_string(),
        };
    };

    let Some(binary) = engine.detect_binary(cfg) else {
        return BrowserLaunchOutcome {
            ok: false,
            engine_used: resolved_id,
            pid: None,
            url,
            message: format!("未检测到 {} 内核，请先安装或切换至本机 Chrome 隔离舱", engine.display_name()),
        };
    };

    let clean_id = sanitize_profile_id(profile_id);
    let fp = load_or_create_fingerprint(cfg, &clean_id);
    let profile_dir = profile_root_dir(cfg, &clean_id).join(engine.id());

    if let Err(err) = engine.prepare_profile(&profile_dir, cfg, &fp) {
        return BrowserLaunchOutcome {
            ok: false,
            engine_used: resolved_id,
            pid: None,
            url,
            message: err,
        };
    }

    let spec = engine.build_launch_spec(&binary, &profile_dir, cfg, &fp, &url);
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args);
    for (k, v) in &spec.envs {
        cmd.env(k, v);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    match cmd.spawn() {
        Ok(child) => BrowserLaunchOutcome {
            ok: true,
            engine_used: engine.id().to_string(),
            pid: Some(child.id()),
            url,
            message: format!(
                "已在 {} 中打开（代理 :{} · 时区 {} · 零 CDP）",
                engine.display_name(),
                cfg.client_proxy_port(),
                fp.timezone
            ),
        },
        Err(e) => BrowserLaunchOutcome {
            ok: false,
            engine_used: engine.id().to_string(),
            pid: None,
            url,
            message: format!("启动 {} 失败: {}", engine.display_name(), e),
        },
    }
}

pub fn handle_oauth_url(cfg: &ShieldConfig, url: &str) -> BrowserLaunchOutcome {
    copy_to_clipboard(url);
    if cfg.oauth_browser_mode == "clipboard" || cfg.browser_engine == "external_clipboard" {
        return BrowserLaunchOutcome {
            ok: true,
            engine_used: "external_clipboard".to_string(),
            pid: None,
            url: url.to_string(),
            message: "OAuth 授权链接已自动复制到剪贴板，请粘贴至指纹浏览器完成登录".to_string(),
        };
    }
    launch_browser_capsule(cfg, "primary", Some(url), None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_home(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "cs-browser-{}-{}-{}",
            tag,
            std::process::id(),
            nanos
        ))
    }

    #[test]
    fn native_chrome_and_fingerprint_chromium_specs_are_hardened_and_zero_cdp() {
        let home = temp_home("specs");
        let mut cfg = ShieldConfig::from_home(home.clone());
        cfg.gate_enabled = true;
        cfg.gate_port = 17897;
        cfg.target_tz = "America/Los_Angeles".to_string();

        let fp = load_or_create_fingerprint(&cfg, "primary");
        let profile_dir = profile_root_dir(&cfg, "primary").join("native_chrome");

        let native = NativeChromeEngine;
        native
            .prepare_profile(&profile_dir, &cfg, &fp)
            .expect("seed chrome profile");
        let prefs_raw =
            fs::read_to_string(profile_dir.join("Default/Preferences")).expect("read prefs");
        assert!(prefs_raw.contains("disable_non_proxied_udp"));
        assert!(prefs_raw.contains("en-US,en"));

        let spec = native.build_launch_spec(
            &PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
            &profile_dir,
            &cfg,
            &fp,
            "https://claude.ai/",
        );
        assert!(spec.args.iter().any(|a| a == "--proxy-server=http://127.0.0.1:17897"));
        assert!(spec.args.iter().any(|a| a == "--disable-quic"));
        assert!(spec.args.iter().any(|a| a == "--use-mock-keychain"));
        assert!(!spec.args.iter().any(|a| a.contains("remote-debugging")));
        assert!(!spec.args.iter().any(|a| a.contains("enable-automation")));
        assert!(spec.envs.iter().any(|(k, v)| k == "TZ" && v == "America/Los_Angeles"));

        let fp_chr = FingerprintChromiumEngine;
        let fp_spec = fp_chr.build_launch_spec(
            &PathBuf::from("/tmp/Chromium"),
            &profile_dir,
            &cfg,
            &fp,
            "https://claude.ai/",
        );
        assert!(fp_spec.args.iter().any(|a| a == &format!("--fingerprint={}", fp.seed)));
        assert!(fp_spec.args.iter().any(|a| a == "--fingerprint-platform=macos"));
        assert!(fp_spec.args.iter().any(|a| a == "--timezone=America/Los_Angeles"));
        assert!(!fp_spec.args.iter().any(|a| a.contains("remote-debugging")));

        let camou = CamoufoxEngine;
        let camou_dir = profile_root_dir(&cfg, "primary").join("camoufox");
        camou
            .prepare_profile(&camou_dir, &cfg, &fp)
            .expect("seed camoufox");
        let user_js = fs::read_to_string(camou_dir.join("user.js")).expect("read user.js");
        assert!(user_js.contains("network.proxy.http_port\", 17897"));
        assert!(user_js.contains("media.peerconnection.enabled\", false"));
        assert!(user_js.contains("network.http.http3.enabled\", false"));
        let camou_spec = camou.build_launch_spec(
            &PathBuf::from("/tmp/camoufox"),
            &camou_dir,
            &cfg,
            &fp,
            "https://claude.ai/",
        );
        assert!(camou_spec.envs.iter().any(|(k, _)| k == "CAMOU_CONFIG"));
        assert!(!camou_spec.args.iter().any(|a| a.contains("remote-debugging")));

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn url_validator_rejects_non_http_schemes() {
        assert!(validate_launch_url(Some("https://claude.ai/login")).is_ok());
        assert!(validate_launch_url(Some("file:///etc/passwd")).is_err());
        assert!(validate_launch_url(Some("javascript:alert(1)")).is_err());
    }
}
