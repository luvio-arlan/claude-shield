use crate::config::ShieldConfig;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BrowserFingerprintProfile {
    pub profile_id: String,
    pub seed: u32,
    pub platform: String,
    pub platform_version: String,
    pub arch: String,
    pub screen_width: u32,
    pub screen_height: u32,
    pub color_depth: u8,
    pub hardware_concurrency: usize,
    pub timezone: String,
    pub lang: String,
    pub accept_lang: String,
    pub webgl_vendor: String,
    pub webgl_renderer: String,
    pub webrtc_policy: String,
}

/// Zero-fork macOS version detection directly from SystemVersion.plist.
pub fn detect_host_macos_version() -> String {
    let Ok(plist) = fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist") else {
        return "15.2".to_string();
    };
    let Some(key_pos) = plist.find("<key>ProductVersion</key>") else {
        return "15.2".to_string();
    };
    let rest = &plist[key_pos..];
    let Some(open) = rest.find("<string>") else {
        return "15.2".to_string();
    };
    let after = &rest[open + "<string>".len()..];
    let Some(close) = after.find("</string>") else {
        return "15.2".to_string();
    };
    let ver = after[..close].trim();
    if ver.is_empty() {
        "15.2".to_string()
    } else {
        ver.to_string()
    }
}

fn fnv1a_hash(input: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in input.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn realistic_mac_concurrency() -> usize {
    let raw = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(8);
    match raw {
        0..=8 => 8,
        9..=10 => 10,
        11..=12 => 12,
        13..=14 => 14,
        _ => 16,
    }
}

fn pick_mac_viewport(seed: u32) -> (u32, u32) {
    // Authentic Apple Silicon MacBook / Studio Display logical resolutions
    const TIERS: &[(u32, u32)] = &[
        (1440, 900),
        (1512, 982),
        (1680, 1050),
        (1728, 1117),
        (1920, 1080),
        (2560, 1440),
    ];
    TIERS[(seed as usize) % TIERS.len()]
}

pub fn sanitize_profile_id(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect();
    if clean.is_empty() {
        "primary".to_string()
    } else {
        clean
    }
}

pub fn profile_root_dir(cfg: &ShieldConfig, profile_id: &str) -> PathBuf {
    let clean = sanitize_profile_id(profile_id);
    cfg.home_dir
        .join(".local/share/claude-shield/browser-profiles")
        .join(clean)
}

fn generate_host_coherent_profile(
    profile_id: &str,
    target_tz: &str,
    salt: u64,
) -> BrowserFingerprintProfile {
    let clean_id = sanitize_profile_id(profile_id);
    let hash = fnv1a_hash(&format!("claude-shield:{}:{}", clean_id, salt));
    let raw_seed = ((hash ^ (hash >> 32)) as u32) & 0x7FFF_FFFF;
    let seed = if raw_seed < 1000 { raw_seed + 1000 } else { raw_seed };

    let arch = if std::env::consts::ARCH == "aarch64" {
        "arm64"
    } else {
        "x86_64"
    };
    let (screen_width, screen_height) = pick_mac_viewport(seed);
    let (webgl_vendor, webgl_renderer) = if arch == "arm64" {
        ("Apple Inc.", "Apple GPU")
    } else {
        ("Intel Inc.", "Intel(R) Iris(TM) Plus Graphics OpenGL Engine")
    };

    BrowserFingerprintProfile {
        profile_id: clean_id,
        seed,
        platform: "macos".to_string(),
        platform_version: detect_host_macos_version(),
        arch: arch.to_string(),
        screen_width,
        screen_height,
        color_depth: 30,
        hardware_concurrency: realistic_mac_concurrency(),
        timezone: target_tz.to_string(),
        lang: "en-US".to_string(),
        accept_lang: "en-US,en;q=0.9".to_string(),
        webgl_vendor: webgl_vendor.to_string(),
        webgl_renderer: webgl_renderer.to_string(),
        webrtc_policy: "disable_non_proxied_udp".to_string(),
    }
}

fn write_profile_atomic(path: &Path, fp: &BrowserFingerprintProfile) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(fp) {
        let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
        if fs::write(&tmp, format!("{}\n", json)).is_ok()
            && fs::rename(&tmp, path).is_err()
        {
            let _ = fs::remove_file(&tmp);
        }
    }
}

/// Load a persistent, deterministic, host-coherent fingerprint profile for `profile_id`,
/// keeping `timezone` and `platform_version` dynamically aligned with live config & macOS host.
pub fn load_or_create_fingerprint(
    cfg: &ShieldConfig,
    profile_id: &str,
) -> BrowserFingerprintProfile {
    let clean_id = sanitize_profile_id(profile_id);
    let dir = profile_root_dir(cfg, &clean_id);
    let fp_path = dir.join("fingerprint.json");

    if let Ok(raw) = fs::read_to_string(&fp_path) {
        if let Ok(mut fp) = serde_json::from_str::<BrowserFingerprintProfile>(&raw) {
            let live_ver = detect_host_macos_version();
            let mut dirty = false;
            if fp.timezone != cfg.target_tz {
                fp.timezone = cfg.target_tz.clone();
                dirty = true;
            }
            if fp.platform_version != live_ver {
                fp.platform_version = live_ver;
                dirty = true;
            }
            if dirty {
                write_profile_atomic(&fp_path, &fp);
            }
            return fp;
        }
    }

    let host_salt = fnv1a_hash(&cfg.home_dir.to_string_lossy());
    let fp = generate_host_coherent_profile(&clean_id, &cfg.target_tz, host_salt);
    write_profile_atomic(&fp_path, &fp);
    fp
}

pub fn regenerate_fingerprint(cfg: &ShieldConfig, profile_id: &str) -> BrowserFingerprintProfile {
    let clean_id = sanitize_profile_id(profile_id);
    let dir = profile_root_dir(cfg, &clean_id);
    let fp_path = dir.join("fingerprint.json");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(42);
    let fp = generate_host_coherent_profile(&clean_id, &cfg.target_tz, nanos);
    write_profile_atomic(&fp_path, &fp);
    fp
}

/// Build a coherent macOS CAMOU_CONFIG JSON payload for bare-metal Camoufox launch (zero Playwright/CDP).
pub fn build_camoufox_config_json(fp: &BrowserFingerprintProfile) -> String {
    let cfg = serde_json::json!({
        "os": "macos",
        "navigator:platform": "MacIntel",
        "navigator:hardwareConcurrency": fp.hardware_concurrency,
        "navigator:language": fp.lang,
        "navigator:languages": ["en-US", "en"],
        "screen:width": fp.screen_width,
        "screen:height": fp.screen_height,
        "screen:availWidth": fp.screen_width,
        "screen:availHeight": fp.screen_height.saturating_sub(28),
        "screen:colorDepth": fp.color_depth,
        "screen:pixelDepth": fp.color_depth,
        "timezone": fp.timezone,
        "locale:language": "en",
        "locale:region": "US",
        "webGl:vendor": fp.webgl_vendor,
        "webGl:renderer": fp.webgl_renderer
    });
    cfg.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_coherent_fingerprint_is_deterministic_and_aligned_to_macos() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let home = std::env::temp_dir().join(format!(
            "cs-fp-test-{}-{}",
            std::process::id(),
            nanos
        ));
        let mut cfg = ShieldConfig::from_home(home.clone());
        cfg.target_tz = "America/Los_Angeles".to_string();

        let fp1 = load_or_create_fingerprint(&cfg, "primary");
        let fp2 = load_or_create_fingerprint(&cfg, "primary");
        assert_eq!(fp1, fp2);
        assert_eq!(fp1.platform, "macos");
        assert_eq!(fp1.color_depth, 30);
        assert_eq!(fp1.timezone, "America/Los_Angeles");
        assert!(fp1.seed >= 1000);

        cfg.target_tz = "Asia/Tokyo".to_string();
        let fp3 = load_or_create_fingerprint(&cfg, "primary");
        assert_eq!(fp3.seed, fp1.seed);
        assert_eq!(fp3.timezone, "Asia/Tokyo");

        let camou = build_camoufox_config_json(&fp3);
        let parsed: serde_json::Value = serde_json::from_str(&camou).expect("valid camou json");
        assert_eq!(parsed.get("os").and_then(|v| v.as_str()), Some("macos"));
        assert_eq!(parsed.get("screen:colorDepth").and_then(|v| v.as_u64()), Some(30));
        assert_eq!(parsed.get("timezone").and_then(|v| v.as_str()), Some("Asia/Tokyo"));

        let _ = fs::remove_dir_all(&home);
    }
}
