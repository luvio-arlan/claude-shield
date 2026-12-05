//! Shared Mobile Engine for Claude Shield (Android & iOS).
//!
//! Stores non-secret mobile space metadata atomically in the app's injected private `data_dir`
//! (`0600` via `fs_atomic::write_atomic`). Proxy credentials are NEVER persisted here — they stay
//! strictly in Android Keystore / iOS Keychain and are passed only in memory to `MobileProxyGate`.

pub mod coop;
pub mod gate;
pub mod probe_mobile;
pub(crate) mod probe_mobile_score;
pub mod rules;
pub mod upstream;

use crate::config::ShieldConfig;
use crate::fs_atomic::{ensure_dir_private, write_atomic};
use crate::profiles::{DEFAULT_PRIMARY_STORE_UUID, PRIMARY_PROFILE_ID};
use crate::setup::{validate_ip_input, validate_tz_input};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MOBILE_SPACES_FILE: &str = "mobile_spaces.json";
static MOBILE_ID_SEQ: AtomicU64 = AtomicU64::new(1);
static SPACE_STORE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn space_store_lock() -> &'static Mutex<()> {
    SPACE_STORE_LOCK.get_or_init(|| Mutex::new(()))
}

/// Non-secret persisted configuration for one mobile identity space.
/// Note: upstream credentials (`username` / `password`) are intentionally absent here!
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MobileSpaceConfig {
    pub id: String,
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub expected_ip: String,
    pub target_tz: String,
    #[serde(default)]
    pub country_code: String,
    pub container_uuid: String,
    pub is_primary: bool,
    /// `"system_tun_direct"` | `"remote_http_connect"` | `"remote_socks5"`
    #[serde(default = "default_upstream_kind")]
    pub upstream_kind: String,
    #[serde(default)]
    pub upstream_host: Option<String>,
    #[serde(default)]
    pub upstream_port: Option<u16>,
    /// Keychain / Keystore alias only (never a secret value).
    #[serde(default)]
    pub credential_ref: Option<String>,
    #[serde(default = "default_min_purity")]
    pub min_purity_score: u8,
}

fn default_upstream_kind() -> String {
    "system_tun_direct".to_string()
}

fn default_min_purity() -> u8 {
    78
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MobileSpaceStoreSnapshot {
    pub active_space_id: String,
    pub spaces: Vec<MobileSpaceConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileSpaceActionOutcome {
    pub ok: bool,
    pub message: String,
    pub store: MobileSpaceStoreSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MobileSpaceUpsertInput {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub expected_ip: String,
    pub target_tz: String,
    #[serde(default)]
    pub country_code: String,
    #[serde(default = "default_upstream_kind")]
    pub upstream_kind: String,
    #[serde(default)]
    pub upstream_host: Option<String>,
    #[serde(default)]
    pub upstream_port: Option<u16>,
    #[serde(default)]
    pub credential_ref: Option<String>,
    #[serde(default = "default_min_purity")]
    pub min_purity_score: u8,
}

fn sanitize_color(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "jade" | "amber" | "indigo" | "violet" | "coral" | "teal" | "slate" => {
            raw.trim().to_ascii_lowercase()
        }
        _ => "jade".to_string(),
    }
}

fn sanitize_upstream_kind(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "remote_http_connect" => "remote_http_connect".to_string(),
        "remote_socks5" => "remote_socks5".to_string(),
        _ => "system_tun_direct".to_string(),
    }
}

pub fn generate_mobile_uuid_v4() -> String {
    let mut b = [0u8; 16];
    #[cfg(unix)]
    let got_os_rand = std::fs::File::open("/dev/urandom")
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b))
        .is_ok();
    #[cfg(windows)]
    let got_os_rand = crate::platform::windows::random_bytes(&mut b);
    #[cfg(not(any(unix, windows)))]
    let got_os_rand = false;

    if !got_os_rand {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = MOBILE_ID_SEQ.fetch_add(1, Ordering::Relaxed) as u128;
        let pid = std::process::id() as u128;
        let mut lo = (nanos ^ seq.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (pid << 32)) as u64;
        let mut hi = ((nanos >> 64) ^ seq.wrapping_mul(0xbf58_476d_1ce4_e5b9) ^ (pid << 17)) as u64;
        for v in [&mut lo, &mut hi] {
            *v = v.wrapping_add(0x9e37_79b9_7f4a_7c15);
            *v = (*v ^ (*v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            *v = (*v ^ (*v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            *v = *v ^ (*v >> 31);
        }
        b[..8].copy_from_slice(&hi.to_be_bytes());
        b[8..].copy_from_slice(&lo.to_be_bytes());
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

fn default_primary_space() -> MobileSpaceConfig {
    MobileSpaceConfig {
        id: PRIMARY_PROFILE_ID.to_string(),
        name: "主力身份".to_string(),
        color: "jade".to_string(),
        expected_ip: String::new(),
        target_tz: "America/Los_Angeles".to_string(),
        country_code: "US".to_string(),
        container_uuid: DEFAULT_PRIMARY_STORE_UUID.to_string(),
        is_primary: true,
        upstream_kind: default_upstream_kind(),
        upstream_host: None,
        upstream_port: None,
        credential_ref: None,
        min_purity_score: default_min_purity(),
    }
}

/// Persistent mobile data store rooted at the app's private `data_dir`.
#[derive(Debug, Clone)]
pub struct MobileDataStore {
    data_dir: PathBuf,
}

impl MobileDataStore {
    pub fn new(data_dir: PathBuf) -> Result<Self, String> {
        if data_dir.as_os_str().is_empty() {
            return Err("移动端数据目录不能为空".to_string());
        }
        ensure_dir_private(&data_dir)
            .map_err(|e| format!("初始化移动端私有数据目录失败: {}", e))?;
        Ok(Self { data_dir })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Construct a hermetic `ShieldConfig` rooted inside `data_dir` for reusing `shield_events`.
    pub fn shield_config(&self) -> ShieldConfig {
        let mut cfg = ShieldConfig::from_home(self.data_dir.clone());
        cfg.config_dir = self.data_dir.clone();
        cfg
    }

    fn spaces_path(&self) -> PathBuf {
        self.data_dir.join(MOBILE_SPACES_FILE)
    }

    fn default_snapshot() -> MobileSpaceStoreSnapshot {
        let primary = default_primary_space();
        MobileSpaceStoreSnapshot {
            active_space_id: primary.id.clone(),
            spaces: vec![primary],
        }
    }

    fn load_spaces_unlocked(&self) -> Result<MobileSpaceStoreSnapshot, String> {
        let path = self.spaces_path();
        match fs::read_to_string(&path) {
            Ok(raw) => {
                let mut store = serde_json::from_str::<MobileSpaceStoreSnapshot>(&raw)
                    .map_err(|e| format!("移动空间配置文件已损坏，已阻止覆盖以防丢失数据: {}", e))?;
                if store.spaces.is_empty() {
                    return Err("移动空间配置文件中缺少任何空间记录，已阻止覆盖".to_string());
                }
                if !store.spaces.iter().any(|s| s.id == store.active_space_id) {
                    store.active_space_id = store.spaces[0].id.clone();
                }
                Ok(store)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default_snapshot()),
            Err(e) => Err(format!("读取移动空间配置失败，已阻止覆盖: {}", e)),
        }
    }

    /// Strict load: distinguishes `NotFound` (bootstraps default primary space) from I/O errors
    /// or corrupt JSON (returns explicit `Err` so existing user data is never silently reset).
    pub fn load_strict(&self) -> Result<MobileSpaceStoreSnapshot, String> {
        let _guard = space_store_lock().lock().unwrap_or_else(|p| p.into_inner());
        self.load_spaces_unlocked()
    }

    /// Error-aware read-only load (alias for `load_strict`).
    pub fn load(&self) -> Result<MobileSpaceStoreSnapshot, String> {
        self.load_strict()
    }

    pub fn load_spaces(&self) -> MobileSpaceStoreSnapshot {
        self.load_strict().unwrap_or_else(|_| Self::default_snapshot())
    }

    fn save_spaces(&self, store: &MobileSpaceStoreSnapshot) -> Result<(), String> {
        let mut bytes = serde_json::to_vec_pretty(store)
            .map_err(|e| format!("序列化移动空间配置失败: {}", e))?;
        bytes.push(b'\n');
        write_atomic(&self.spaces_path(), &bytes, 0o600)
            .map_err(|e| format!("保存移动空间配置失败: {}", e))
    }

    pub fn get_space(&self, space_id: &str) -> Option<MobileSpaceConfig> {
        let trimmed = space_id.trim();
        self.load_strict()
            .ok()?
            .spaces
            .into_iter()
            .find(|s| s.id == trimmed)
    }

    pub fn upsert_space(&self, input: MobileSpaceUpsertInput) -> MobileSpaceActionOutcome {
        let _guard = space_store_lock().lock().unwrap_or_else(|p| p.into_inner());
        let mut store = match self.load_spaces_unlocked() {
            Ok(s) => s,
            Err(e) => {
                return MobileSpaceActionOutcome {
                    ok: false,
                    message: e,
                    store: Self::default_snapshot(),
                };
            }
        };
        let name = input.name.trim().to_string();
        if name.is_empty() || name.chars().count() > 40 {
            return MobileSpaceActionOutcome {
                ok: false,
                message: "空间名称不能为空且需在 40 字以内".into(),
                store,
            };
        }
        let clean_ip = if input.expected_ip.trim().is_empty() {
            String::new()
        } else {
            match validate_ip_input(&input.expected_ip) {
                Ok(ip) => ip,
                Err(e) => return MobileSpaceActionOutcome { ok: false, message: e, store },
            }
        };
        let clean_tz = match validate_tz_input(&input.target_tz) {
            Ok(tz) => tz,
            Err(e) => return MobileSpaceActionOutcome { ok: false, message: e, store },
        };
        let target_id = input
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);

        let shared_with: Option<String> = if clean_ip.is_empty() {
            None
        } else {
            let peers: Vec<String> = store
                .spaces
                .iter()
                .filter(|s| s.expected_ip == clean_ip && Some(&s.id) != target_id.as_ref())
                .map(|s| s.name.clone())
                .collect();
            if peers.is_empty() { None } else { Some(peers.join("、")) }
        };

        let upstream_kind = sanitize_upstream_kind(&input.upstream_kind);
        let (upstream_host, upstream_port) = if upstream_kind == "system_tun_direct" {
            (None, None)
        } else {
            let host = input.upstream_host.as_deref().map(str::trim).unwrap_or("");
            let port = input.upstream_port.unwrap_or(0);
            if !crate::gate_policy::is_valid_proxy_host(host) || port == 0 {
                return MobileSpaceActionOutcome {
                    ok: false,
                    message: "独立上游代理必须提供合法的主机地址和非 0 端口".into(),
                    store,
                };
            }
            (Some(host.to_string()), Some(port))
        };
        let color = sanitize_color(&input.color);
        let country_code = input
            .country_code
            .trim()
            .to_ascii_uppercase()
            .chars()
            .filter(|c| c.is_ascii_uppercase())
            .take(2)
            .collect::<String>();
        let cred_ref = input
            .credential_ref
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 128)
            .map(String::from);
        let min_purity = input.min_purity_score.min(100);

        let saved_ip = clean_ip.clone();
        let (is_update, saved_name) = if let Some(ref eid) = target_id {
            if let Some(existing) = store.spaces.iter_mut().find(|s| &s.id == eid) {
                existing.name = name.clone();
                existing.color = color;
                existing.expected_ip = clean_ip;
                existing.target_tz = clean_tz;
                if !country_code.is_empty() {
                    existing.country_code = country_code;
                }
                existing.upstream_kind = upstream_kind;
                existing.upstream_host = upstream_host;
                existing.upstream_port = upstream_port;
                existing.credential_ref = cred_ref;
                existing.min_purity_score = min_purity;
                (true, existing.name.clone())
            } else {
                return MobileSpaceActionOutcome {
                    ok: false,
                    message: format!("未找到要更新的身份空间: {}", eid),
                    store,
                };
            }
        } else {
            let uuid = generate_mobile_uuid_v4();
            let prefix: String = uuid.chars().filter(|c| c.is_ascii_hexdigit()).take(8).collect();
            let id = format!("ms-{}", prefix);
            store.spaces.push(MobileSpaceConfig {
                id,
                name: name.clone(),
                color,
                expected_ip: clean_ip,
                target_tz: clean_tz,
                country_code: if country_code.is_empty() { "US".into() } else { country_code },
                container_uuid: uuid,
                is_primary: false,
                upstream_kind,
                upstream_host,
                upstream_port,
                credential_ref: cred_ref,
                min_purity_score: min_purity,
            });
            (false, name)
        };

        if let Err(e) = self.save_spaces(&store) {
            return MobileSpaceActionOutcome { ok: false, message: e, store };
        }
        MobileSpaceActionOutcome {
            ok: true,
            message: match (is_update, shared_with) {
                (true, Some(other)) => format!("已更新身份空间「{}」（与「{}」共用出口 {}）", saved_name, other, saved_ip),
                (false, Some(other)) => format!("已创建独立身份空间「{}」（与「{}」共用出口 {}）", saved_name, other, saved_ip),
                (true, None) => format!("已更新身份空间「{}」", saved_name),
                (false, None) => format!("已创建独立身份空间「{}」", saved_name),
            },
            store,
        }
    }

    pub fn switch_space(&self, space_id: &str) -> MobileSpaceActionOutcome {
        let _guard = space_store_lock().lock().unwrap_or_else(|p| p.into_inner());
        let mut store = match self.load_spaces_unlocked() {
            Ok(s) => s,
            Err(e) => {
                return MobileSpaceActionOutcome {
                    ok: false,
                    message: e,
                    store: Self::default_snapshot(),
                };
            }
        };
        let trimmed = space_id.trim();
        let Some(target) = store.spaces.iter().find(|s| s.id == trimmed).cloned() else {
            return MobileSpaceActionOutcome {
                ok: false,
                message: "未找到指定的身份空间".into(),
                store,
            };
        };
        store.active_space_id = target.id.clone();
        if let Err(e) = self.save_spaces(&store) {
            return MobileSpaceActionOutcome { ok: false, message: e, store };
        }
        crate::shield_events::record_now(
            &self.shield_config(),
            crate::shield_events::kind::PROFILE_SWITCH,
            "",
        );
        MobileSpaceActionOutcome {
            ok: true,
            message: format!("已切换到空间「{}」", target.name),
            store,
        }
    }

    /// Space Purify: rotate container UUID to a fresh CSPRNG v4 UUID so iOS `WKWebsiteDataStore`
    /// or Android `ProfileStore` opens a brand-new virgin browser container.
    pub fn rotate_container_uuid(&self, space_id: &str) -> Result<(String, String, MobileSpaceStoreSnapshot), String> {
        let _guard = space_store_lock().lock().unwrap_or_else(|p| p.into_inner());
        let mut store = self.load_spaces_unlocked()?;
        let trimmed = space_id.trim();
        let target = store
            .spaces
            .iter_mut()
            .find(|s| s.id == trimmed)
            .ok_or_else(|| "未找到指定的身份空间".to_string())?;
        let old_uuid = target.container_uuid.clone();
        let mut new_uuid = generate_mobile_uuid_v4();
        if new_uuid.eq_ignore_ascii_case(&old_uuid) {
            new_uuid = generate_mobile_uuid_v4();
        }
        target.container_uuid = new_uuid.clone();
        self.save_spaces(&store)?;
        crate::shield_events::record_now(
            &self.shield_config(),
            crate::shield_events::kind::SPACE_PURIFY,
            "",
        );
        Ok((old_uuid, new_uuid, store))
    }

    pub fn delete_space(&self, space_id: &str) -> MobileSpaceActionOutcome {
        let _guard = space_store_lock().lock().unwrap_or_else(|p| p.into_inner());
        let mut store = match self.load_spaces_unlocked() {
            Ok(s) => s,
            Err(e) => {
                return MobileSpaceActionOutcome {
                    ok: false,
                    message: e,
                    store: Self::default_snapshot(),
                };
            }
        };
        let trimmed = space_id.trim();
        let Some(idx) = store.spaces.iter().position(|s| s.id == trimmed) else {
            return MobileSpaceActionOutcome {
                ok: false,
                message: "未找到要删除的身份空间".into(),
                store,
            };
        };
        if store.spaces[idx].is_primary {
            return MobileSpaceActionOutcome {
                ok: false,
                message: "主力身份空间不可删除".into(),
                store,
            };
        }
        if store.spaces[idx].id == store.active_space_id {
            return MobileSpaceActionOutcome {
                ok: false,
                message: "请先切换到其他空间后再删除当前空间".into(),
                store,
            };
        }
        let removed = store.spaces.remove(idx);
        if let Err(e) = self.save_spaces(&store) {
            return MobileSpaceActionOutcome {
                ok: false,
                message: e,
                store: self.load_spaces_unlocked().unwrap_or_else(|_| Self::default_snapshot()),
            };
        }
        MobileSpaceActionOutcome {
            ok: true,
            message: format!("已删除身份空间「{}」", removed.name),
            store,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("cs-mobile-{}-{}-{}", tag, std::process::id(), nanos));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn mobile_store_crud_uuid_rotation_and_zero_credential_persistence() {
        let dir = temp_dir("store");
        let store = MobileDataStore::new(dir.clone()).expect("init store");
        let initial = store.load_spaces();
        assert_eq!(initial.spaces.len(), 1);
        assert_eq!(initial.spaces[0].id, PRIMARY_PROFILE_ID);
        assert_eq!(initial.spaces[0].container_uuid, DEFAULT_PRIMARY_STORE_UUID);

        let created = store.upsert_space(MobileSpaceUpsertInput {
            id: None,
            name: "工作备用 · 东京".into(),
            color: "indigo".into(),
            expected_ip: "104.28.1.9".into(),
            target_tz: "Asia/Tokyo".into(),
            country_code: "JP".into(),
            upstream_kind: "remote_socks5".into(),
            upstream_host: Some("jp.proxy.example".into()),
            upstream_port: Some(1080),
            credential_ref: Some("keychain:space-jp".into()),
            min_purity_score: 80,
        });
        assert!(created.ok);
        assert_eq!(created.store.spaces.len(), 2);
        let second = created.store.spaces[1].clone();

        // Disk file contains NO password/username keys
        let on_disk = fs::read_to_string(dir.join(MOBILE_SPACES_FILE)).expect("read json");
        assert!(!on_disk.contains("\"password\""));
        assert!(!on_disk.contains("\"username\""));

        // Rotate container UUID for Space Purify
        let (old_u, new_u, after_rot) = store.rotate_container_uuid(&second.id).expect("rotate");
        assert_eq!(old_u, second.container_uuid);
        assert_ne!(old_u, new_u);
        assert_eq!(after_rot.spaces[1].container_uuid, new_u);

        // Shared-IP space is allowed with an explicit notice and its own isolated container UUID
        let shared = store.upsert_space(MobileSpaceUpsertInput {
            id: None,
            name: "副号 · 同出口".into(),
            color: "coral".into(),
            expected_ip: "104.28.1.9".into(),
            target_tz: "Asia/Tokyo".into(),
            country_code: "JP".into(),
            upstream_kind: "system_tun_direct".into(),
            upstream_host: None,
            upstream_port: None,
            credential_ref: None,
            min_purity_score: 78,
        });
        assert!(shared.ok && shared.message.contains("共用出口"));
        assert_ne!(shared.store.spaces[2].container_uuid, second.container_uuid);
        assert!(store.delete_space(&shared.store.spaces[2].id).ok);

        // Switch & protect active deletion
        assert!(store.switch_space(&second.id).ok);
        assert!(!store.delete_space(&second.id).ok);
        assert!(store.switch_space(PRIMARY_PROFILE_ID).ok);
        assert!(store.delete_space(&second.id).ok);
        assert_eq!(store.load_spaces().spaces.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_spaces_file_is_never_silently_overwritten_and_concurrent_mutations_preserve_uuid() {
        let dir = temp_dir("corrupt-and-race");
        let store = MobileDataStore::new(dir.clone()).expect("init store");
        let spaces_path = dir.join(MOBILE_SPACES_FILE);

        // 1. Corrupt JSON -> load_strict() returns Err AND subsequent mutations refuse to overwrite!
        let corrupt_payload = "{corrupt-user-data-must-not-be-wiped";
        fs::write(&spaces_path, corrupt_payload).expect("write corrupt");
        assert!(store.load_strict().is_err());
        assert!(store.load().is_err());

        let up_res = store.upsert_space(MobileSpaceUpsertInput {
            id: None,
            name: "不应覆盖".into(),
            color: "jade".into(),
            expected_ip: String::new(),
            target_tz: "America/Los_Angeles".into(),
            country_code: "US".into(),
            upstream_kind: "system_tun_direct".into(),
            upstream_host: None,
            upstream_port: None,
            credential_ref: None,
            min_purity_score: 78,
        });
        assert!(!up_res.ok);
        assert!(store.rotate_container_uuid(PRIMARY_PROFILE_ID).is_err());
        assert!(!store.switch_space(PRIMARY_PROFILE_ID).ok);
        assert!(!store.delete_space("ms-none").ok);
        // Verify original corrupt file bytes remain untouched on disk for recovery
        assert_eq!(
            fs::read_to_string(&spaces_path).expect("read back"),
            corrupt_payload
        );

        // 2. Concurrent upsert_space + rotate_container_uuid never lose the rotated UUID
        fs::remove_file(&spaces_path).expect("remove corrupt");
        let _ = store.upsert_space(MobileSpaceUpsertInput {
            id: Some(PRIMARY_PROFILE_ID.into()),
            name: "主力初始".into(),
            color: "jade".into(),
            expected_ip: "45.77.12.34".into(),
            target_tz: "America/Los_Angeles".into(),
            country_code: "US".into(),
            upstream_kind: "system_tun_direct".into(),
            upstream_host: None,
            upstream_port: None,
            credential_ref: None,
            min_purity_score: 78,
        });

        let s_rot = store.clone();
        let s_up = store.clone();
        let h1 = std::thread::spawn(move || {
            let mut last_uuid = String::new();
            for _ in 0..8 {
                let (_, nu, _) = s_rot
                    .rotate_container_uuid(PRIMARY_PROFILE_ID)
                    .expect("rotate");
                last_uuid = nu;
            }
            last_uuid
        });
        let h2 = std::thread::spawn(move || {
            for i in 0..8 {
                let out = s_up.upsert_space(MobileSpaceUpsertInput {
                    id: Some(PRIMARY_PROFILE_ID.into()),
                    name: format!("主力更新-{}", i),
                    color: "teal".into(),
                    expected_ip: "45.77.12.34".into(),
                    target_tz: "America/Los_Angeles".into(),
                    country_code: "US".into(),
                    upstream_kind: "system_tun_direct".into(),
                    upstream_host: None,
                    upstream_port: None,
                    credential_ref: None,
                    min_purity_score: 80,
                });
                assert!(out.ok);
            }
        });
        let final_rotated_uuid = h1.join().expect("join rotate");
        h2.join().expect("join upsert");

        let final_store = store.load_strict().expect("load final");
        let primary = final_store
            .spaces
            .iter()
            .find(|s| s.id == PRIMARY_PROFILE_ID)
            .expect("primary");
        assert_eq!(primary.container_uuid, final_rotated_uuid);
        assert_ne!(primary.container_uuid, DEFAULT_PRIMARY_STORE_UUID);

        let _ = fs::remove_dir_all(&dir);
    }
}
