use crate::fs_atomic::{ensure_dir_private, write_atomic};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

static CONFIG_CACHE_EPOCH: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    mtime: Option<SystemTime>,
    len: u64,
    #[cfg(unix)]
    ino: u64,
}

fn file_stamp(path: &Path) -> FileStamp {
    match fs::metadata(path) {
        Ok(m) => {
            #[cfg(unix)]
            let ino = {
                use std::os::unix::fs::MetadataExt;
                m.ino()
            };
            FileStamp {
                mtime: m.modified().ok(),
                len: m.len(),
                #[cfg(unix)]
                ino,
            }
        }
        Err(_) => FileStamp {
            mtime: None,
            len: 0,
            #[cfg(unix)]
            ino: 0,
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ConfigStamps {
    home_dir: PathBuf,
    profile_journal: FileStamp,
    expected_ip: FileStamp,
    proxy_port: FileStamp,
    target_tz: FileStamp,
    hide_original: FileStamp,
    gate_port: FileStamp,
    gate_enabled: FileStamp,
    gate_keep_alive: FileStamp,
    gate_block_telemetry: FileStamp,
    oauth_browser_mode: FileStamp,
}

impl ConfigStamps {
    fn capture(home_dir: &Path) -> Self {
        let dir = home_dir.join(".config/claude-guard");
        Self {
            home_dir: home_dir.to_path_buf(),
            profile_journal: file_stamp(&dir.join(crate::profiles::commit::JOURNAL)),
            expected_ip: file_stamp(&dir.join("expected_ip")),
            proxy_port: file_stamp(&dir.join("proxy_port")),
            target_tz: file_stamp(&dir.join("target_tz")),
            hide_original: file_stamp(&dir.join("hide_original")),
            gate_port: file_stamp(&dir.join("gate_port")),
            gate_enabled: file_stamp(&dir.join("gate_enabled")),
            gate_keep_alive: file_stamp(&dir.join("gate_keep_alive")),
            gate_block_telemetry: file_stamp(&dir.join("gate_block_telemetry")),
            oauth_browser_mode: file_stamp(&dir.join("oauth_browser_mode")),
        }
    }
}

struct CachedConfigEntry {
    epoch: u64,
    stamps: ConfigStamps,
    cfg: ShieldConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShieldConfig {
    pub expected_ip: String,
    pub proxy_port: u16,
    pub gate_port: u16,
    pub gate_enabled: bool,
    pub gate_keep_alive: bool,
    pub gate_block_telemetry: bool,
    pub oauth_browser_mode: String,
    pub target_tz: String,
    pub hide_original: bool,
    pub home_dir: PathBuf,
    pub config_dir: PathBuf,
}

impl ShieldConfig {
    pub fn load() -> Self {
        let home_dir = crate::platform::default_home_dir();
        Self::from_home(home_dir)
    }

    /// Invalidate the process-local config cache after atomic config/profile mutations so coarse
    /// filesystem timestamps (e.g. 15.6ms NTFS ticks) never serve stale `expected_ip`.
    pub fn invalidate_cache() {
        CONFIG_CACHE_EPOCH.fetch_add(1, Ordering::Release);
    }

    /// Mtime-cached configuration loader for hot 1-15s supervisor/telemetry/defense ticks.
    /// Re-reads disk immediately whenever any config file changes or `invalidate_cache()` fires.
    pub fn load_cached() -> Self {
        Self::from_home_cached(crate::platform::default_home_dir())
    }

    pub fn from_home_cached(home_dir: PathBuf) -> Self {
        static CACHE: OnceLock<Mutex<Option<CachedConfigEntry>>> = OnceLock::new();
        let epoch = CONFIG_CACHE_EPOCH.load(Ordering::Acquire);
        let stamps = ConfigStamps::capture(&home_dir);
        let cache = CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(guard) = cache.lock() {
            if let Some(ref entry) = *guard {
                if entry.epoch == epoch
                    && entry.stamps == stamps
                    && stamps.profile_journal.mtime.is_none()
                {
                    return entry.cfg.clone();
                }
            }
        }
        let cfg = Self::from_home(home_dir);
        if let Ok(mut guard) = cache.lock() {
            *guard = Some(CachedConfigEntry {
                epoch,
                stamps,
                cfg: cfg.clone(),
            });
        }
        cfg
    }

    pub fn from_home(home_dir: PathBuf) -> Self {
        let config_dir = home_dir.join(".config/claude-guard");

        // Canonical form (`2001:DB8:0::1` → `2001:db8::1`) so a hand-edited IPv6 never false-trips
        // the string comparisons against Cloudflare's canonical trace output.
        let expected_ip = crate::profiles::commit::recover(&home_dir, &config_dir).ok()
            .and_then(|()| read_trimmed(&config_dir.join("expected_ip")))
            .map(|s| s.parse::<std::net::IpAddr>().map(|ip| ip.to_string()).unwrap_or(s))
            .unwrap_or_else(|| "未配置".to_string());
        let proxy_port = read_trimmed(&config_dir.join("proxy_port"))
            .and_then(|s| parse_upstream_port(&s))
            .unwrap_or(7897);
        let target_tz = read_trimmed(&config_dir.join("target_tz"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "America/Los_Angeles".to_string());
        let hide_original = read_trimmed(&config_dir.join("hide_original"))
            .map(|s| !matches!(s.to_ascii_lowercase().as_str(), "0" | "false"))
            .unwrap_or(true);
        let default_gate_port = if proxy_port == 17897 { 17898 } else { 17897 };
        let gate_port = read_trimmed(&config_dir.join("gate_port"))
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|&p| p > 0 && p != proxy_port)
            .unwrap_or(default_gate_port);
        // Since v4.0 the 0ms fail-closed gate is part of the default protection (no UI switch);
        // only an explicit `gate_enabled=0` (CLI `setup --no-gate`) opts out.
        let gate_enabled = read_trimmed(&config_dir.join("gate_enabled"))
            .map(|s| !matches!(s.to_ascii_lowercase().as_str(), "0" | "false"))
            .unwrap_or(true);
        let gate_keep_alive = read_trimmed(&config_dir.join("gate_keep_alive"))
            .map(|s| !matches!(s.to_ascii_lowercase().as_str(), "0" | "false"))
            .unwrap_or(true);
        let gate_block_telemetry = read_trimmed(&config_dir.join("gate_block_telemetry"))
            .map(|s| !matches!(s.to_ascii_lowercase().as_str(), "0" | "false"))
            .unwrap_or(true);
        // `aegis` (default) hands Claude OAuth links to Aegis; `clipboard` only copies them.
        // Legacy v3.8 value `capsule` is treated as `aegis`.
        let oauth_browser_mode = read_trimmed(&config_dir.join("oauth_browser_mode"))
            .map(|s| if s == "clipboard" { s } else { "aegis".to_string() })
            .unwrap_or_else(|| "aegis".to_string());

        Self {
            expected_ip,
            proxy_port,
            gate_port,
            gate_enabled,
            gate_keep_alive,
            gate_block_telemetry,
            oauth_browser_mode,
            target_tz,
            hide_original,
            home_dir,
            config_dir,
        }
    }

    /// Claude OAuth links open in Aegis (default) instead of only being copied.
    pub fn oauth_takeover(&self) -> bool {
        self.oauth_browser_mode != "clipboard"
    }

    pub fn proxy_http_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.proxy_port)
    }

    /// Port that Claude Desktop, Claude Code CLI and the Aegis browser bind to.
    /// When the 0ms Fail-Closed Gate is enabled, all client traffic funnels through `gate_port`.
    pub fn client_proxy_port(&self) -> u16 {
        if self.gate_enabled {
            self.gate_port
        } else {
            self.proxy_port
        }
    }

    pub fn client_proxy_http_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.client_proxy_port())
    }

    pub fn client_proxy_socks_url(&self) -> String {
        format!("socks5h://127.0.0.1:{}", self.client_proxy_port())
    }

    pub fn gate_socket_path(&self) -> PathBuf {
        #[cfg(windows)]
        { crate::platform::windows::ipc_win::pipe_path(&self.config_dir) }
        #[cfg(unix)]
        self.config_dir.join("gate.sock")
    }

    pub fn is_ip_configured(&self) -> bool {
        (self.proxy_port != 0 || (cfg!(target_os = "macos") && self.gate_enabled))
            && !self.expected_ip.is_empty() && self.expected_ip != "未配置"
    }

    pub fn write_cache_json<T: Serialize>(&self, name: &str, value: &T) {
        let _ = self.write_config_json(name, value);
    }

    pub fn write_config_json<T: Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        ensure_dir_private(&self.config_dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
        write_atomic(&self.config_dir.join(name), json.as_bytes(), 0o600).map_err(|e| e.to_string())
    }

    /// Append a JSON line while keeping the file bounded to `max_lines` most recent entries.
    pub fn append_jsonl_capped<T: Serialize>(&self, name: &str, value: &T, max_lines: usize) {
        if max_lines == 0 {
            return;
        }
        if ensure_dir_private(&self.config_dir).is_err() {
            return;
        }
        let dst = self.config_dir.join(name);
        let Ok(line) = serde_json::to_string(value) else {
            return;
        };
        let lock_path = self.config_dir.join(format!(".{}.lock", name));
        let Ok(lock) = crate::platform::open_private_lock(&lock_path) else {
            return;
        };
        if lock.lock().is_err() {
            return;
        }

        if let Ok(existing) = fs::read_to_string(&dst) {
            let mut lines: Vec<&str> = existing.lines().filter(|l| !l.trim().is_empty()).collect();
            if lines.len() >= max_lines {
                let drop_count = lines.len() + 1 - max_lines;
                lines.drain(0..drop_count);
                let mut rotated = lines.join("\n");
                if !rotated.is_empty() {
                    rotated.push('\n');
                }
                rotated.push_str(&line);
                rotated.push('\n');
                let _ = write_atomic(&dst, rotated.as_bytes(), 0o600);
                return;
            }
        }

        if let Ok(mut f) = crate::platform::open_private_append(&dst) {
            let _ = writeln!(f, "{}", line);
        }
    }
}

/// Only the literal `0` opts into system VPN mode. Missing or malformed input is not a route.
pub fn parse_upstream_port(raw: &str) -> Option<u16> {
    let raw = raw.trim();
    if raw == "0" && cfg!(target_os = "macos") {
        return Some(0);
    }
    raw.parse::<u16>().ok().filter(|&p| p != 0)
}

pub fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn tz_short_and_full(tz: &str) -> (String, String) {
    let city_raw = tz.rsplit('/').next().unwrap_or(tz);
    let full = city_raw.replace('_', " ");
    let short = match full.as_str() {
        "Los Angeles" => "LA",
        "New York" => "NY",
        "San Francisco" => "SF",
        "Chicago" => "CHI",
        "Singapore" => "SG",
        "Hong Kong" => "HK",
        "Tokyo" => "TYO",
        "London" => "LDN",
        "Frankfurt" => "FRA",
        "Amsterdam" => "AMS",
        "Seattle" => "SEA",
        "Dallas" => "DAL",
        "Phoenix" => "PHX",
        "Denver" => "DEN",
        "San Jose" => "SJC",
        "Ashburn" => "IAD",
        "Miami" => "MIA",
        "Toronto" => "YYZ",
        "Sydney" => "SYD",
        _ => "",
    };
    let short_str = if !short.is_empty() {
        short.to_string()
    } else {
        full.chars().take(6).collect()
    };
    (short_str, full)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_home(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "claude-shield-cfg-{}-{}-{}",
            tag,
            std::process::id(),
            nanos
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp home");
        dir
    }

    #[test]
    fn only_explicit_zero_selects_system_vpn() {
        let home = temp_home("vpn");
        let dir = ShieldConfig::from_home(home.clone()).config_dir;
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("expected_ip"), "203.0.113.8").unwrap();
        for raw in ["", "invalid", "-1", "+0", "00", "65536"] {
            fs::write(dir.join("proxy_port"), raw).unwrap();
            assert_eq!(ShieldConfig::from_home(home.clone()).proxy_port, 7897);
        }
        fs::write(dir.join("proxy_port"), "0\n").unwrap();
        let cfg = ShieldConfig::from_home(home.clone());
        assert_eq!(cfg.proxy_port, if cfg!(target_os = "macos") { 0 } else { 7897 });
        assert_eq!(cfg.client_proxy_port(), cfg.gate_port);
        if cfg!(target_os = "macos") {
            fs::write(dir.join("gate_enabled"), "0").unwrap();
            assert!(!ShieldConfig::from_home(home.clone()).is_ip_configured());
        }
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn from_home_defaults_and_overrides() {
        let home = temp_home("defaults");
        let cfg = ShieldConfig::from_home(home.clone());
        assert_eq!(cfg.expected_ip, "未配置");
        assert!(!cfg.is_ip_configured());
        assert_eq!(cfg.proxy_port, 7897);
        assert_eq!(cfg.target_tz, "America/Los_Angeles");
        assert!(cfg.hide_original);

        fs::create_dir_all(&cfg.config_dir).expect("mkdir config");
        fs::write(cfg.config_dir.join("expected_ip"), " 45.77.12.34 \n").expect("write ip");
        fs::write(cfg.config_dir.join("proxy_port"), "7890\n").expect("write port");
        fs::write(cfg.config_dir.join("target_tz"), "Asia/Tokyo\n").expect("write tz");
        fs::write(cfg.config_dir.join("hide_original"), "0\n").expect("write hide");

        let reloaded = ShieldConfig::from_home(home.clone());
        assert_eq!(reloaded.expected_ip, "45.77.12.34");
        assert!(reloaded.is_ip_configured());
        assert_eq!(reloaded.proxy_port, 7890);
        assert_eq!(reloaded.target_tz, "Asia/Tokyo");
        assert!(!reloaded.hide_original);

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn tz_short_and_full_maps_known_and_fallback_cities() {
        assert_eq!(
            tz_short_and_full("America/Los_Angeles"),
            ("LA".to_string(), "Los Angeles".to_string())
        );
        assert_eq!(
            tz_short_and_full("Asia/Tokyo"),
            ("TYO".to_string(), "Tokyo".to_string())
        );
        assert_eq!(
            tz_short_and_full("America/Indianapolis"),
            ("Indian".to_string(), "Indianapolis".to_string())
        );
    }

    #[test]
    fn write_cache_and_append_jsonl_capped_rotate_cleanly() {
        let home = temp_home("jsonl");
        let cfg = ShieldConfig::from_home(home.clone());

        cfg.write_cache_json("sample.json", &serde_json::json!({"ok": true}));
        let cached = fs::read_to_string(cfg.config_dir.join("sample.json")).expect("read cache");
        assert!(cached.contains("\"ok\": true"));

        for i in 1..=5 {
            cfg.append_jsonl_capped("history.jsonl", &serde_json::json!({"seq": i}), 3);
        }
        let body = fs::read_to_string(cfg.config_dir.join("history.jsonl")).expect("read jsonl");
        let lines: Vec<&str> = body.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains("\"seq\":3"));
        assert!(lines[2].contains("\"seq\":5"));

        let lock_path = cfg.config_dir.join(".history.jsonl.lock");
        fs::remove_file(&lock_path).unwrap();
        fs::create_dir(&lock_path).unwrap();
        cfg.append_jsonl_capped("history.jsonl", &serde_json::json!({"seq": 6}), 3);
        assert_eq!(fs::read_to_string(cfg.config_dir.join("history.jsonl")).unwrap(), body);

        let _ = fs::remove_dir_all(&home);
    }
}
