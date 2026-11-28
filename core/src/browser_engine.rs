use crate::config::ShieldConfig;
use crate::fingerprint::{build_camoufox_config_json, BrowserFingerprintProfile};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserEngineInfo {
    pub id: String,
    pub name: String,
    pub tier: String,
    pub installed: bool,
    pub selected: bool,
    pub binary_path: Option<String>,
    pub hardware_spoof: bool,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserCapsuleSnapshot {
    pub configured_engine: String,
    pub active_engine: String,
    pub oauth_browser_mode: String,
    pub gate_port: u16,
    pub gate_enabled: bool,
    pub profile_dir: String,
    pub fingerprint: BrowserFingerprintProfile,
    pub engines: Vec<BrowserEngineInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserLaunchOutcome {
    pub ok: bool,
    pub engine_used: String,
    pub pid: Option<u32>,
    pub url: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct BrowserLaunchSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub envs: Vec<(String, String)>,
}

/// Pluggable Browser Engine abstraction so Native Chrome, Fingerprint-Chromium,
/// Camoufox (MPL-2.0), or future custom forks share identical security guarantees.
pub trait BrowserEngine {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn tier_label(&self) -> &'static str;
    fn supports_hardware_spoof(&self) -> bool;
    fn summary(&self) -> &'static str;
    fn detect_binary(&self, cfg: &ShieldConfig) -> Option<PathBuf>;
    fn prepare_profile(
        &self,
        profile_dir: &Path,
        cfg: &ShieldConfig,
        fp: &BrowserFingerprintProfile,
    ) -> Result<(), String>;
    fn build_launch_spec(
        &self,
        binary: &Path,
        profile_dir: &Path,
        cfg: &ShieldConfig,
        fp: &BrowserFingerprintProfile,
        url: &str,
    ) -> BrowserLaunchSpec;
}

fn is_exec(path: &Path) -> bool {
    path.is_file()
}

fn read_custom_engine_path(cfg: &ShieldConfig, file_name: &str) -> Option<PathBuf> {
    let raw = fs::read_to_string(cfg.config_dir.join(file_name)).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let p = PathBuf::from(trimmed);
    if is_exec(&p) {
        Some(p)
    } else {
        None
    }
}

fn seed_chromium_profile(profile_dir: &Path, fp: &BrowserFingerprintProfile) -> Result<(), String> {
    let default_dir = profile_dir.join("Default");
    fs::create_dir_all(&default_dir)
        .map_err(|e| format!("无法创建浏览器隔离目录 {}: {}", default_dir.display(), e))?;

    let prefs_path = default_dir.join("Preferences");
    let mut prefs: serde_json::Value = fs::read_to_string(&prefs_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));

    if let Some(root) = prefs.as_object_mut() {
        root.insert(
            "intl".to_string(),
            serde_json::json!({ "accept_languages": "en-US,en" }),
        );
        root.insert(
            "webrtc".to_string(),
            serde_json::json!({
                "ip_handling_policy": "disable_non_proxied_udp",
                "multiple_routes_enabled": false,
                "nonproxied_udp_enabled": false
            }),
        );
        root.insert(
            "dns_over_https".to_string(),
            serde_json::json!({ "mode": "off" }),
        );
        root.insert(
            "bookmark_bar".to_string(),
            serde_json::json!({ "show_on_all_tabs": true }),
        );
        root.insert(
            "browser".to_string(),
            serde_json::json!({ "has_seen_welcome_page": true }),
        );
        root.insert(
            "profile".to_string(),
            serde_json::json!({ "name": format!("Claude Shield · {}", fp.profile_id) }),
        );
    }

    if let Ok(pretty) = serde_json::to_string_pretty(&prefs) {
        let _ = fs::write(&prefs_path, format!("{}\n", pretty));
    }

    let bookmarks_path = default_dir.join("Bookmarks");
    if !bookmarks_path.exists() {
        let bookmarks = serde_json::json!({
            "checksum": "",
            "roots": {
                "bookmark_bar": {
                    "children": [
                        { "name": "Claude AI", "type": "url", "url": "https://claude.ai/" },
                        { "name": "Anthropic Console", "type": "url", "url": "https://console.anthropic.com/" },
                        { "name": "IP 纯净度自检", "type": "url", "url": "https://ip.net.coffee/" },
                        { "name": "WebRTC / 指纹自检", "type": "url", "url": "https://browserleaks.com/webrtc" }
                    ],
                    "name": "Bookmarks Bar",
                    "type": "folder"
                },
                "other": { "children": [], "name": "Other Bookmarks", "type": "folder" },
                "synced": { "children": [], "name": "Mobile Bookmarks", "type": "folder" }
            },
            "version": 1
        });
        if let Ok(pretty) = serde_json::to_string_pretty(&bookmarks) {
            let _ = fs::write(&bookmarks_path, format!("{}\n", pretty));
        }
    }

    Ok(())
}

fn base_chromium_hardened_args(
    profile_dir: &Path,
    cfg: &ShieldConfig,
    fp: &BrowserFingerprintProfile,
) -> Vec<String> {
    vec![
        format!("--user-data-dir={}", profile_dir.display()),
        format!("--proxy-server=http://127.0.0.1:{}", cfg.client_proxy_port()),
        "--proxy-bypass-list=<-loopback>".to_string(),
        "--disable-quic".to_string(),
        "--force-webrtc-ip-handling-policy=disable_non_proxied_udp".to_string(),
        format!("--lang={}", fp.lang),
        "--use-mock-keychain".to_string(),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--disable-sync".to_string(),
        "--disable-background-networking".to_string(),
        "--disable-component-update".to_string(),
        "--metrics-recording-only".to_string(),
    ]
}

fn base_locale_envs(fp: &BrowserFingerprintProfile) -> Vec<(String, String)> {
    vec![
        ("TZ".to_string(), fp.timezone.clone()),
        ("LANG".to_string(), "en_US.UTF-8".to_string()),
        ("LC_ALL".to_string(), "en_US.UTF-8".to_string()),
    ]
}

/// Tier 1 (0MB overhead): Official signed macOS Google Chrome / Brave / Edge isolated capsule.
pub struct NativeChromeEngine;

impl BrowserEngine for NativeChromeEngine {
    fn id(&self) -> &'static str {
        "native_chrome"
    }

    fn display_name(&self) -> &'static str {
        "原生 Chrome 零痕隔离舱"
    }

    fn tier_label(&self) -> &'static str {
        "Tier 1 · 0MB 极致原生"
    }

    fn supports_hardware_spoof(&self) -> bool {
        false
    }

    fn summary(&self) -> &'static str {
        "零增量体积，复用官方签名内核与真实 Mac 硬件特征；Google OAuth 与 Cloudflare Turnstile 100% 丝滑通行，独立目录与模拟 Keychain 彻底隔离日常浏览数据。"
    }

    fn detect_binary(&self, cfg: &ShieldConfig) -> Option<PathBuf> {
        if let Some(custom) = read_custom_engine_path(cfg, "native_chrome_path") {
            return Some(custom);
        }
        let home = &cfg.home_dir;
        let candidates = [
            PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
            home.join("Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
            PathBuf::from("/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"),
            PathBuf::from("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
            PathBuf::from("/Applications/Chromium.app/Contents/MacOS/Chromium"),
        ];
        candidates.into_iter().find(|p| is_exec(p))
    }

    fn prepare_profile(
        &self,
        profile_dir: &Path,
        _cfg: &ShieldConfig,
        fp: &BrowserFingerprintProfile,
    ) -> Result<(), String> {
        seed_chromium_profile(profile_dir, fp)
    }

    fn build_launch_spec(
        &self,
        binary: &Path,
        profile_dir: &Path,
        cfg: &ShieldConfig,
        fp: &BrowserFingerprintProfile,
        url: &str,
    ) -> BrowserLaunchSpec {
        let mut args = base_chromium_hardened_args(profile_dir, cfg, fp);
        args.push(url.to_string());
        BrowserLaunchSpec {
            program: binary.to_path_buf(),
            args,
            envs: base_locale_envs(fp),
        }
    }
}

/// Tier 2A: C++-level patched Chromium (`adryfish/fingerprint-chromium`) with deterministic macOS seeds.
pub struct FingerprintChromiumEngine;

impl BrowserEngine for FingerprintChromiumEngine {
    fn id(&self) -> &'static str {
        "fingerprint_chromium"
    }

    fn display_name(&self) -> &'static str {
        "Fingerprint-Chromium 内核"
    }

    fn tier_label(&self) -> &'static str {
        "Tier 2A · C++ Chromium 指纹核"
    }

    fn supports_hardware_spoof(&self) -> bool {
        true
    }

    fn summary(&self) -> &'static str {
        "基于开源 C++ 魔改 Chromium 内核，自动注入贴合本机 Mac 的确定性硬件指纹种子、时区与语言，极速流畅且支持多号独立 Canvas/WebGL 隔离。"
    }

    fn detect_binary(&self, cfg: &ShieldConfig) -> Option<PathBuf> {
        if let Some(custom) = read_custom_engine_path(cfg, "fingerprint_chromium_path") {
            return Some(custom);
        }
        let base = cfg
            .home_dir
            .join(".local/share/claude-shield/engines/fingerprint-chromium");
        let candidates = [
            base.join("Chromium.app/Contents/MacOS/Chromium"),
            base.join("Google Chrome.app/Contents/MacOS/Google Chrome"),
            base.join("chrome"),
            PathBuf::from("/Applications/Fingerprint Chromium.app/Contents/MacOS/Chromium"),
        ];
        candidates.into_iter().find(|p| is_exec(p))
    }

    fn prepare_profile(
        &self,
        profile_dir: &Path,
        _cfg: &ShieldConfig,
        fp: &BrowserFingerprintProfile,
    ) -> Result<(), String> {
        seed_chromium_profile(profile_dir, fp)
    }

    fn build_launch_spec(
        &self,
        binary: &Path,
        profile_dir: &Path,
        cfg: &ShieldConfig,
        fp: &BrowserFingerprintProfile,
        url: &str,
    ) -> BrowserLaunchSpec {
        let mut args = base_chromium_hardened_args(profile_dir, cfg, fp);
        args.extend([
            format!("--fingerprint={}", fp.seed),
            format!("--fingerprint-platform={}", fp.platform),
            format!("--fingerprint-platform-version={}", fp.platform_version),
            format!("--timezone={}", fp.timezone),
            "--accept-lang=en-US,en".to_string(),
            "--disable-non-proxied-udp".to_string(),
            url.to_string(),
        ]);
        BrowserLaunchSpec {
            program: binary.to_path_buf(),
            args,
            envs: base_locale_envs(fp),
        }
    }
}

/// Tier 2B: MPL-2.0 open-source C++ patched Firefox (`daijro/camoufox`), launched bare-metal (zero Playwright/CDP).
pub struct CamoufoxEngine;

impl BrowserEngine for CamoufoxEngine {
    fn id(&self) -> &'static str {
        "camoufox"
    }

    fn display_name(&self) -> &'static str {
        "Camoufox 开源指纹核"
    }

    fn tier_label(&self) -> &'static str {
        "Tier 2B · MPL-2.0 C++ 魔改核"
    }

    fn supports_hardware_spoof(&self) -> bool {
        true
    }

    fn summary(&self) -> &'static str {
        "全开源 MPL-2.0 Firefox C++ 反检测内核，纯裸跑模式（零 Playwright/零 CDP）通过 CAMOU_CONFIG 直驱底层硬件伪装，专治多号关联与严苛风控。"
    }

    fn detect_binary(&self, cfg: &ShieldConfig) -> Option<PathBuf> {
        if let Some(custom) = read_custom_engine_path(cfg, "camoufox_path") {
            return Some(custom);
        }
        let engines_base = cfg.home_dir.join(".local/share/claude-shield/engines/camoufox");
        let cache_base = cfg.home_dir.join(".cache/camoufox");
        let candidates = [
            engines_base.join("Camoufox.app/Contents/MacOS/camoufox"),
            engines_base.join("Camoufox.app/Contents/MacOS/firefox"),
            cache_base.join("Camoufox.app/Contents/MacOS/camoufox"),
            cache_base.join("Camoufox.app/Contents/MacOS/firefox"),
            PathBuf::from("/Applications/Camoufox.app/Contents/MacOS/camoufox"),
        ];
        candidates.into_iter().find(|p| is_exec(p))
    }

    fn prepare_profile(
        &self,
        profile_dir: &Path,
        cfg: &ShieldConfig,
        _fp: &BrowserFingerprintProfile,
    ) -> Result<(), String> {
        fs::create_dir_all(profile_dir)
            .map_err(|e| format!("无法创建 Camoufox 隔离目录 {}: {}", profile_dir.display(), e))?;
        let port = cfg.client_proxy_port();
        let user_js = format!(
            r#"// Claude Shield Hardened Bare-Metal Camoufox Profile (Zero CDP)
user_pref("network.proxy.type", 1);
user_pref("network.proxy.http", "127.0.0.1");
user_pref("network.proxy.http_port", {port});
user_pref("network.proxy.ssl", "127.0.0.1");
user_pref("network.proxy.ssl_port", {port});
user_pref("network.proxy.socks", "127.0.0.1");
user_pref("network.proxy.socks_port", {port});
user_pref("network.proxy.socks_version", 5);
user_pref("network.proxy.socks_remote_dns", true);
user_pref("network.proxy.no_proxies_on", "localhost, 127.0.0.1, ::1");
user_pref("network.http.http3.enabled", false);
user_pref("media.peerconnection.enabled", false);
user_pref("network.trr.mode", 5);
user_pref("intl.accept_languages", "en-US, en");
user_pref("datareporting.healthreport.uploadEnabled", false);
user_pref("toolkit.telemetry.enabled", false);
user_pref("browser.shell.checkDefaultBrowser", false);
"#,
            port = port
        );
        fs::write(profile_dir.join("user.js"), user_js)
            .map_err(|e| format!("写入 Camoufox user.js 失败: {}", e))
    }

    fn build_launch_spec(
        &self,
        binary: &Path,
        profile_dir: &Path,
        _cfg: &ShieldConfig,
        fp: &BrowserFingerprintProfile,
        url: &str,
    ) -> BrowserLaunchSpec {
        let mut envs = base_locale_envs(fp);
        envs.push(("CAMOU_CONFIG".to_string(), build_camoufox_config_json(fp)));
        BrowserLaunchSpec {
            program: binary.to_path_buf(),
            args: vec![
                "--no-remote".to_string(),
                "-profile".to_string(),
                profile_dir.display().to_string(),
                url.to_string(),
            ],
            envs,
        }
    }
}
