//! Multi-Identity Spaces: 1 primary identity out of the box, N isolated identities on demand.
//!
//! Each identity space owns:
//! - a stable `store_uuid` for Aegis's persistent `WKWebsiteDataStore(forIdentifier:)`,
//! - its own whitelisted exit IP, upstream proxy port and pinned timezone,
//! - an isolated `CLAUDE_CONFIG_DIR` for non-primary profiles (primary keeps `~/.claude` and
//!   the legacy Aegis UUID so existing users upgrade with zero lost logins).

use crate::config::{tz_short_and_full, ShieldConfig};
use crate::gate_ipc::send_gate_control;
use crate::setup::{validate_ip_input, validate_tz_input};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Preserved verbatim from v4.0 so upgrading users keep their Aegis cookies & Claude session.
pub const DEFAULT_PRIMARY_STORE_UUID: &str = "6a3e615c-ae61-4c1d-9e3a-5a1d0000a361";
pub const PRIMARY_PROFILE_ID: &str = "primary";
const PROFILES_FILE: &str = "profiles.json";

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IdentityProfile {
    pub id: String,
    pub name: String,
    pub color: String,
    pub expected_ip: String,
    pub proxy_port: u16,
    pub target_tz: String,
    pub store_uuid: String,
    pub cli_config_dir: Option<String>,
    pub is_primary: bool,
    /// Optional mihomo Selector group + node this identity exits through. When set, switching to
    /// this identity also selects that node (loopback/Unix-socket controller only).
    #[serde(default)]
    pub mihomo_group: Option<String>,
    #[serde(default)]
    pub mihomo_node: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileStoreSnapshot {
    pub active_profile_id: String,
    pub profiles: Vec<IdentityProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileActionOutcome {
    pub ok: bool,
    pub message: String,
    pub store: ProfileStoreSnapshot,
}

#[derive(Debug, Clone)]
pub struct ProfileUpsertInput {
    pub id: Option<String>,
    pub name: String,
    pub color: String,
    pub expected_ip: String,
    pub proxy_port: u16,
    pub target_tz: String,
    /// `None` = keep the current binding; `Some("")` = clear; `Some(name)` = bind.
    pub mihomo_group: Option<String>,
    pub mihomo_node: Option<String>,
}

fn sanitize_color(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "jade" | "amber" | "indigo" | "violet" | "coral" | "teal" | "slate" => {
            raw.trim().to_ascii_lowercase()
        }
        _ => "jade".to_string(),
    }
}

fn default_profile_name(tz: &str) -> String {
    let (_, city) = tz_short_and_full(tz);
    if city.is_empty() {
        "主力身份".to_string()
    } else {
        format!("主力身份 · {}", city)
    }
}

/// Generate a cryptographic RFC 4122 v4 UUID using `/dev/urandom` (SplitMix64 fallback only).
fn generate_uuid_v4() -> String {
    let mut b = [0u8; 16];
    #[cfg(windows)] let got_os_rand=crate::platform::windows::random_bytes(&mut b);
    #[cfg(unix)] let got_os_rand = std::fs::File::open("/dev/urandom")
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b))
        .is_ok();
    if !got_os_rand {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed) as u128;
        let pid = std::process::id() as u128;
        let mut lo = (nanos ^ (seq.wrapping_mul(0x9e37_79b9_7f4a_7c15)) ^ (pid << 32)) as u64;
        let mut hi = ((nanos >> 64) ^ (seq.wrapping_mul(0xbf58_476d_1ce4_e5b9)) ^ (pid << 17)) as u64;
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

fn generate_profile_id(uuid: &str) -> String {
    let prefix: String = uuid.chars().filter(|c| c.is_ascii_hexdigit()).take(8).collect();
    format!("id-{}", prefix)
}

fn profiles_path(cfg: &ShieldConfig) -> PathBuf {
    cfg.config_dir.join(PROFILES_FILE)
}

fn synthesize_primary(cfg: &ShieldConfig) -> IdentityProfile {
    IdentityProfile {
        id: PRIMARY_PROFILE_ID.to_string(),
        name: default_profile_name(&cfg.target_tz),
        color: "jade".to_string(),
        expected_ip: cfg.expected_ip.clone(),
        proxy_port: cfg.proxy_port,
        target_tz: cfg.target_tz.clone(),
        store_uuid: DEFAULT_PRIMARY_STORE_UUID.to_string(),
        cli_config_dir: None,
        is_primary: true,
        mihomo_group: None,
        mihomo_node: None,
    }
}

fn save_profiles(cfg: &ShieldConfig, store: &ProfileStoreSnapshot) -> Result<(), String> {
    cfg.write_config_json(PROFILES_FILE, store)
}

fn is_safe_profile_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Sync the active profile's network parameters back to the flat config files read by the
/// 0ms gate, shell wrappers, radar and desktop launcher.
fn apply_active_profile_to_disk(
    cfg: &ShieldConfig,
    profile: &IdentityProfile,
    trip_gate_and_stop_aegis: bool,
) -> Result<(), String> {
    crate::fs_atomic::ensure_dir_private(&cfg.config_dir)
        .map_err(|e| format!("无法创建配置目录: {}", e))?;
    let cli_dir_path = profile
        .cli_config_dir
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| cfg.home_dir.join(".claude"));
    let _ = fs::create_dir_all(&cli_dir_path);
    ensure_profile_cli_settings(&cli_dir_path, cfg, profile)?;

    if !profile.expected_ip.is_empty() && profile.expected_ip != "未配置" {
        crate::fs_atomic::write_atomic(
            &cfg.config_dir.join("expected_ip"),
            format!("{}\n", profile.expected_ip).as_bytes(),
            0o600,
        )
        .map_err(|e| format!("写入 expected_ip 失败: {}", e))?;
    }
    crate::fs_atomic::write_atomic(
        &cfg.config_dir.join("proxy_port"),
        format!("{}\n", profile.proxy_port).as_bytes(),
        0o600,
    )
    .map_err(|e| format!("写入 proxy_port 失败: {}", e))?;
    crate::fs_atomic::write_atomic(
        &cfg.config_dir.join("target_tz"),
        format!("{}\n", profile.target_tz).as_bytes(),
        0o600,
    )
    .map_err(|e| format!("写入 target_tz 失败: {}", e))?;

    // Invalidate stale fast-path telemetry from previous profile so Aegis never reuses it.
    let _ = fs::remove_file(cfg.config_dir.join("last_telemetry.json"));

    // Reload upstream port cleanly (never shut down the gate), and trip on profile switch
    // to sever old-identity tunnels before switching proxy nodes.
    let mut updated_cfg = cfg.clone();
    updated_cfg.proxy_port = profile.proxy_port;
    if profile.proxy_port != cfg.proxy_port {
        let _ = send_gate_control(&updated_cfg, "reload", Some("profile_switch"));
    }
    if trip_gate_and_stop_aegis {
        let _ = send_gate_control(&updated_cfg, "trip", Some("profile_switch"));
        crate::space_switch::close_space_apps(cfg);
    }
    Ok(())
}

pub(crate) fn read_cli_settings(path: &Path) -> std::io::Result<serde_json::Value> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(serde_json::json!({})),
        Err(e) => Err(e),
    }
}

pub(crate) fn ensure_profile_cli_settings(dir: &Path, cfg: &ShieldConfig, profile: &IdentityProfile) -> Result<(), String> {
    let path = dir.join("settings.json");
    let value = read_cli_settings(&path).map_err(|e| e.to_string())?;
    let bytes = profile_settings_bytes(value, cfg, profile).map_err(|e| e.to_string())?;
    crate::fs_atomic::write_atomic(&path, &bytes, 0o600).map_err(|e| e.to_string())
}

pub(crate) fn profile_settings_bytes(mut val: serde_json::Value, cfg: &ShieldConfig, profile: &IdentityProfile) -> std::io::Result<Vec<u8>> {
    if !val.is_object() || ["sandbox", "env"].iter().any(|k| val.get(*k).is_some_and(|v| !v.is_object())) {
        return Err(std::io::Error::other("命令行配置格式不兼容，已保留原文件"));
    }
    let client_port = cfg.client_proxy_port();
    let proxy_http = format!("http://127.0.0.1:{}", client_port);
    let proxy_socks = format!("socks5h://127.0.0.1:{}", client_port);
    if let Some(obj) = val.as_object_mut() {
        let sb = obj
            .entry("sandbox")
            .or_insert_with(|| serde_json::json!({}));
        if let Some(sb_obj) = sb.as_object_mut() {
            sb_obj.insert("enabled".to_string(), serde_json::json!(true));
            sb_obj
                .entry("autoAllowBashIfSandboxed")
                .or_insert_with(|| serde_json::json!(true));
        }
        let env = obj.entry("env").or_insert_with(|| serde_json::json!({}));
        if let Some(env_obj) = env.as_object_mut() {
            env_obj.insert("TZ".to_string(), serde_json::json!(&profile.target_tz));
            env_obj.insert("LANG".to_string(), serde_json::json!("en_US.UTF-8"));
            env_obj.insert("LC_ALL".to_string(), serde_json::json!("en_US.UTF-8"));
            env_obj.insert("HTTP_PROXY".to_string(), serde_json::json!(&proxy_http));
            env_obj.insert("HTTPS_PROXY".to_string(), serde_json::json!(&proxy_http));
            env_obj.insert("ALL_PROXY".to_string(), serde_json::json!(&proxy_socks));
            env_obj.insert("http_proxy".to_string(), serde_json::json!(&proxy_http));
            env_obj.insert("https_proxy".to_string(), serde_json::json!(&proxy_http));
            env_obj.insert("all_proxy".to_string(), serde_json::json!(&proxy_socks));
            env_obj.insert("NO_PROXY".to_string(), serde_json::json!("localhost,127.0.0.1,::1"));
            env_obj.insert("no_proxy".to_string(), serde_json::json!("localhost,127.0.0.1,::1"));
            env_obj.insert("NODE_OPTIONS".to_string(), serde_json::json!("--dns-result-order=ipv4first"));
            env_obj.insert("NODE_USE_ENV_PROXY".to_string(), serde_json::json!("1"));
            env_obj.insert("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC".to_string(), serde_json::json!("1"));
            env_obj.insert("CLAUDE_CODE_DISABLE_FEEDBACK_SURVEY".to_string(), serde_json::json!("1"));
            env_obj.insert("CLAUDE_CODE_ENABLE_TELEMETRY".to_string(), serde_json::json!("0"));
            env_obj.insert("DISABLE_TELEMETRY".to_string(), serde_json::json!("1"));
            env_obj.insert("DISABLE_ERROR_REPORTING".to_string(), serde_json::json!("1"));
            env_obj.insert("DISABLE_BUG_COMMAND".to_string(), serde_json::json!("1"));
            env_obj.insert("DISABLE_AUTOUPDATER".to_string(), serde_json::json!("1"));
            env_obj.insert("OTEL_SDK_DISABLED".to_string(), serde_json::json!("1"));
            env_obj.insert("DO_NOT_TRACK".to_string(), serde_json::json!("1"));
        }
    }
    let mut bytes = serde_json::to_vec_pretty(&val)?;
    bytes.push(b'\n');
    Ok(bytes)
}

pub fn load_profiles(cfg: &ShieldConfig) -> ProfileStoreSnapshot {
    load_profiles_strict(cfg).unwrap_or_else(|_| initial_store(cfg))
}

pub fn load_profiles_strict(cfg: &ShieldConfig) -> Result<ProfileStoreSnapshot, String> {
    let bytes = match fs::read(profiles_path(cfg)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(initial_store(cfg)),
        Err(e) => return Err(format!("读取身份空间失败：{e}")),
    };
    let mut store: ProfileStoreSnapshot = serde_json::from_slice(&bytes).map_err(|e| format!("身份空间配置损坏：{e}"))?;
    if store.profiles.is_empty() { return Err("身份空间列表为空".into()); }
    if !store.profiles.iter().any(|p| p.id == store.active_profile_id) {
        store.active_profile_id = store.profiles[0].id.clone();
    }
    // Keep active profile consistent if flat files were updated via CLI setup
    if let Some(active) = store
        .profiles
        .iter_mut()
        .find(|p| p.id == store.active_profile_id)
    {
        if cfg.is_ip_configured() {
            active.expected_ip = cfg.expected_ip.clone();
            active.proxy_port = cfg.proxy_port;
            active.target_tz = cfg.target_tz.clone();
        }
    }
    Ok(store)
}

fn locked_profiles(cfg: &ShieldConfig) -> Result<(fs::File, ProfileStoreSnapshot), String> {
    let lock = crate::platform::open_private_lock(&cfg.config_dir.join("profiles.lock")).map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    Ok((lock, load_profiles_strict(cfg)?))
}

fn initial_store(cfg: &ShieldConfig) -> ProfileStoreSnapshot {
    let primary = synthesize_primary(cfg);
    ProfileStoreSnapshot {
        active_profile_id: primary.id.clone(),
        profiles: vec![primary],
    }
}

pub fn active_profile(cfg: &ShieldConfig) -> IdentityProfile {
    let store = load_profiles(cfg);
    store
        .profiles
        .into_iter()
        .find(|p| p.id == store.active_profile_id)
        .unwrap_or_else(|| synthesize_primary(cfg))
}

/// Called by `run_setup` so first-run / settings saves keep the active profile synced on disk.
pub fn sync_primary_on_setup(
    cfg: &ShieldConfig,
    expected_ip: &str,
    proxy_port: u16,
    target_tz: &str,
    preferred_name: Option<&str>,
) -> bool {
    let Ok((_lock, mut store)) = locked_profiles(cfg) else { return false };
    let clean_name = preferred_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    if let Some(active) = store
        .profiles
        .iter_mut()
        .find(|p| p.id == store.active_profile_id)
    {
        active.expected_ip = expected_ip.to_string();
        active.proxy_port = proxy_port;
        active.target_tz = target_tz.to_string();
        if let Some(name) = clean_name {
            active.name = name;
        }
    }
    save_profiles(cfg, &store).is_ok()
}

pub fn upsert_profile(cfg: &ShieldConfig, input: ProfileUpsertInput) -> ProfileActionOutcome {
    let (_lock, mut store) = match locked_profiles(cfg) {
        Ok(locked) => locked,
        Err(message) => return ProfileActionOutcome { ok: false, message, store: load_profiles(cfg) },
    };
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 40 {
        return ProfileActionOutcome {
            ok: false,
            message: "身份名称不能为空且需在 40 字以内".to_string(),
            store,
        };
    }
    let clean_ip = match validate_ip_input(&input.expected_ip) {
        Ok(ip) => ip,
        Err(e) => {
            return ProfileActionOutcome {
                ok: false,
                message: e,
                store,
            }
        }
    };
    let clean_tz = match validate_tz_input(&input.target_tz) {
        Ok(tz) => tz,
        Err(e) => {
            return ProfileActionOutcome {
                ok: false,
                message: e,
                store,
            }
        }
    };
    if input.proxy_port == 0 || (cfg.gate_enabled && input.proxy_port == cfg.gate_port) {
        return ProfileActionOutcome {
            ok: false,
            message: format!("本地代理端口不能为 0 或与 0ms 保护闸门端口（{}）相同", cfg.gate_port),
            store,
        };
    }
    let color = sanitize_color(&input.color);

    let target_id = input
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let shared_with: Option<String> = {
        let peers: Vec<String> = store
            .profiles
            .iter()
            .filter(|p| p.expected_ip == clean_ip && Some(&p.id) != target_id.as_ref())
            .map(|p| p.name.clone())
            .collect();
        if peers.is_empty() { None } else { Some(peers.join("、")) }
    };
    let clean_binding = |v: &Option<String>| v.as_ref().map(|s| s.trim().chars().take(128).collect::<String>());
    let (new_group, new_node) = (clean_binding(&input.mihomo_group), clean_binding(&input.mihomo_node));

    let before_net = target_id.as_ref().and_then(|id| store.profiles.iter().find(|p| &p.id == id)).map(|p| (p.expected_ip.clone(), p.proxy_port, p.target_tz.clone()));
    let (is_update, saved_profile) = if let Some(ref existing_id) = target_id {
        if let Some(existing) = store.profiles.iter_mut().find(|p| &p.id == existing_id) {
            existing.name = name;
            existing.color = color;
            existing.expected_ip = clean_ip;
            existing.proxy_port = input.proxy_port;
            existing.target_tz = clean_tz;
            if let Some(g) = new_group {
                existing.mihomo_group = Some(g).filter(|s| !s.is_empty());
            }
            if let Some(n) = new_node {
                existing.mihomo_node = Some(n).filter(|s| !s.is_empty());
            }
            (true, existing.clone())
        } else {
            return ProfileActionOutcome {
                ok: false,
                message: format!("未找到要更新的身份空间: {}", existing_id),
                store,
            };
        }
    } else {
        let store_uuid = generate_uuid_v4();
        let id = generate_profile_id(&store_uuid);
        let cli_dir = cfg
            .config_dir
            .join("profiles")
            .join(&id)
            .join("claude-home")
            .display()
            .to_string();
        let created = IdentityProfile {
            id,
            name,
            color,
            expected_ip: clean_ip,
            proxy_port: input.proxy_port,
            target_tz: clean_tz,
            store_uuid,
            cli_config_dir: Some(cli_dir),
            is_primary: false,
            mihomo_group: new_group.filter(|s| !s.is_empty()),
            mihomo_node: new_node.filter(|s| !s.is_empty()),
        };
        store.profiles.push(created.clone());
        (false, created)
    };

    if let Err(e) = save_profiles(cfg, &store) {
        return ProfileActionOutcome {
            ok: false,
            message: e,
            store,
        };
    }

    let network_changed = before_net != Some((saved_profile.expected_ip.clone(), saved_profile.proxy_port, saved_profile.target_tz.clone()));
    if saved_profile.id == store.active_profile_id && network_changed {
        if let Err(e) = apply_active_profile_to_disk(cfg, &saved_profile, false) {
            return ProfileActionOutcome {
                ok: false,
                message: e,
                store,
            };
        }
    } else if saved_profile.id == store.active_profile_id {
        // Cosmetic / binding-only edit of the active identity: nothing on disk to re-apply.
    } else if let Some(ref cli_dir) = saved_profile.cli_config_dir {
        let dir_path = PathBuf::from(cli_dir);
        let _ = fs::create_dir_all(&dir_path);
        if let Err(message) = ensure_profile_cli_settings(&dir_path, cfg, &saved_profile) {
            return ProfileActionOutcome { ok: false, message, store };
        }
    }

    ProfileActionOutcome {
        ok: true,
        message: match (is_update, shared_with) {
            (true, Some(other)) => format!(
                "已更新身份空间「{}」（与「{}」共用出口 {}，切换时会自动关闭旧空间进程）",
                saved_profile.name, other, saved_profile.expected_ip
            ),
            (false, Some(other)) => format!(
                "已创建独立身份空间「{}」（与「{}」共用出口 {}，切换时会自动关闭旧空间进程）",
                saved_profile.name, other, saved_profile.expected_ip
            ),
            (true, None) => format!("已更新身份空间「{}」", saved_profile.name),
            (false, None) => format!("已创建独立身份空间「{}」", saved_profile.name),
        },
        store,
    }
}

pub fn switch_active_profile(cfg: &ShieldConfig, profile_id: &str) -> ProfileActionOutcome {
    switch_active_inner(cfg, profile_id, true)
}

/// Space-entry transaction (`space_switch.rs`): the gate is already PAUSED and the old space's
/// apps are closed by the caller, so only rewrite the active identity on disk.
pub(crate) fn switch_active_profile_paused(cfg: &ShieldConfig, profile_id: &str) -> ProfileActionOutcome {
    switch_active_inner(cfg, profile_id, false)
}

/// Claude Desktop (Electron) data folder of a space: `None` for the primary identity, which keeps
/// Desktop's own default folder so existing logins survive untouched.
pub fn desktop_user_data_dir(cfg: &ShieldConfig, profile: &IdentityProfile) -> Option<PathBuf> {
    (!profile.is_primary).then(|| cfg.config_dir.join("profiles").join(&profile.id).join("desktop-data"))
}

fn switch_active_inner(cfg: &ShieldConfig, profile_id: &str, trip: bool) -> ProfileActionOutcome {
    let (_lock, mut store) = match locked_profiles(cfg) {
        Ok(locked) => locked,
        Err(message) => return ProfileActionOutcome { ok: false, message, store: load_profiles(cfg) },
    };
    let trimmed = profile_id.trim();
    let Some(target) = store.profiles.iter().find(|p| p.id == trimmed).cloned() else {
        return ProfileActionOutcome {
            ok: false,
            message: "未找到指定的身份空间".to_string(),
            store,
        };
    };

    store.active_profile_id = target.id.clone();
    if let Err(e) = save_profiles(cfg, &store) {
        return ProfileActionOutcome {
            ok: false,
            message: e,
            store,
        };
    }
    if let Err(e) = apply_active_profile_to_disk(cfg, &target, trip) {
        return ProfileActionOutcome {
            ok: false,
            message: e,
            store,
        };
    }
    crate::aegis::invalidate_verified_exit_lease(cfg);
    crate::shield_events::record_now(cfg, crate::shield_events::kind::PROFILE_SWITCH, "");

    ProfileActionOutcome {
        ok: true,
        message: match target.mihomo_node.as_deref() {
            Some(node) => format!("已切换到「{}」，正在把代理切到节点「{}」，出口 {} 核验通过后自动恢复访问", target.name, node, target.expected_ip),
            None => format!("已切换到「{}」。请在代理软件里切到出口为 {} 的节点，核验通过后会自动恢复访问", target.name, target.expected_ip),
        },
        store,
    }
}

pub fn delete_profile(cfg: &ShieldConfig, profile_id: &str) -> ProfileActionOutcome {
    let (_lock, mut store) = match locked_profiles(cfg) {
        Ok(locked) => locked,
        Err(message) => return ProfileActionOutcome { ok: false, message, store: load_profiles(cfg) },
    };
    let trimmed = profile_id.trim();
    if store.profiles.len() <= 1 {
        return ProfileActionOutcome {
            ok: false,
            message: "至少需要保留 1 个主身份空间".to_string(),
            store,
        };
    }
    let Some(idx) = store.profiles.iter().position(|p| p.id == trimmed) else {
        return ProfileActionOutcome {
            ok: false,
            message: "未找到要删除的身份空间".to_string(),
            store,
        };
    };
    if store.profiles[idx].is_primary {
        return ProfileActionOutcome {
            ok: false,
            message: "主身份空间不可删除，你可以直接编辑它的 IP 与时区".to_string(),
            store,
        };
    }
    // The space you're in still has Claude Desktop / Aegis running on its data: leave it first.
    if store.profiles[idx].id == store.active_profile_id || crate::space_switch::load_inflight(cfg).is_some() {
        return ProfileActionOutcome { ok: false, message: "你正在使用这个空间（或正在切换中），请先进入其他空间再删除它".to_string(), store };
    }

    let removed = store.profiles.remove(idx);
    if let Err(e) = save_profiles(cfg, &store) {
        // Report what is really on disk (the space is still there), not the in-memory removal.
        return ProfileActionOutcome { ok: false, message: e, store: load_profiles(cfg) };
    }

    // Only after the list no longer references it: a failed save must never leave a listed space
    // whose login data is already gone.
    crate::space_purify::enqueue_pending_webkit_purge(cfg, &removed.store_uuid);
    if is_safe_profile_id(&removed.id) {
        if let Some(ref cli_dir) = removed.cli_config_dir {
            let dir_path = PathBuf::from(cli_dir);
            let safe_root = cfg.config_dir.join("profiles");
            let has_parent_dir = dir_path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir));
            if !has_parent_dir && dir_path.starts_with(&safe_root) {
                if let Some(parent) = dir_path.parent() {
                    if parent != safe_root && parent.starts_with(&safe_root) {
                        let _ = fs::remove_dir_all(parent);
                    }
                }
            }
        }
        let aegis_prof_dir = cfg
            .home_dir
            .join("Library/Application Support/Aegis/profiles")
            .join(&removed.id);
        if aegis_prof_dir.exists() {
            let _ = fs::remove_dir_all(&aegis_prof_dir);
        }
        let cache_roots = crate::space_purify::allowed_roots_for_profile(cfg, &removed);
        for cache_entry in crate::space_purify::scoped_cli_cache_entries(&cfg.home_dir, &removed.id) {
            if let Ok(target) = crate::space_purify::SafePurifyTarget::resolve(&cache_roots, cache_entry) {
                let _ = target.remove_safely();
            }
        }
    }

    ProfileActionOutcome {
        ok: true,
        message: format!("已移除身份空间「{}」", removed.name),
        store,
    }
}

/// Rotate an identity space's Aegis `store_uuid` to a fresh CSPRNG RFC-4122 v4 UUID so Aegis
/// immediately opens a physically virgin `WKWebsiteDataStore` container (Space Purify).
pub fn rotate_profile_store_uuid(cfg: &ShieldConfig, profile_id: &str) -> Result<String, String> {
    let (_lock, mut store) = locked_profiles(cfg)?;
    let trimmed = profile_id.trim();
    let target = store
        .profiles
        .iter_mut()
        .find(|p| p.id == trimmed)
        .ok_or_else(|| "未找到指定的身份空间".to_string())?;
    let old = target.store_uuid.clone();
    let mut fresh = generate_uuid_v4();
    if fresh.eq_ignore_ascii_case(&old) {
        fresh = generate_uuid_v4();
    }
    target.store_uuid = fresh.clone();
    save_profiles(cfg, &store)?;
    Ok(fresh)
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
        let dir = std::env::temp_dir().join(format!("cs-profiles-{}-{}-{}", tag, std::process::id(), nanos));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn corrupt_profiles_and_incompatible_settings_are_never_overwritten() {
        let cfg = ShieldConfig::from_home(temp_home("corrupt"));
        fs::create_dir_all(&cfg.config_dir).unwrap();
        fs::write(profiles_path(&cfg), "{").unwrap();
        sync_primary_on_setup(&cfg, "1.2.3.4", 7897, "UTC", None);
        assert!(!switch_active_profile_paused(&cfg, "primary").ok);
        assert!(rotate_profile_store_uuid(&cfg, "primary").is_err());
        assert_eq!(fs::read(profiles_path(&cfg)).unwrap(), b"{");
        let path = cfg.home_dir.join("settings.json");
        for value in ["[]", r#"{"env":null}"#, r#"{"sandbox":false}"#, "{"] {
            fs::write(&path, value).unwrap();
            assert!(ensure_profile_cli_settings(&cfg.home_dir, &cfg, &active_profile(&cfg)).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), value);
        }
        fs::remove_dir_all(cfg.home_dir).unwrap();
    }

    #[test]
    fn upgrades_existing_single_config_preserving_legacy_aegis_uuid() {
        let home = temp_home("legacy");
        let cfg_dir = home.join(".config/claude-guard");
        fs::create_dir_all(&cfg_dir).expect("mkdir");
        fs::write(cfg_dir.join("expected_ip"), "45.77.12.34\n").expect("ip");
        fs::write(cfg_dir.join("target_tz"), "Asia/Tokyo\n").expect("tz");

        let cfg = ShieldConfig::from_home(home.clone());
        let store = load_profiles(&cfg);
        assert_eq!(store.profiles.len(), 1);
        assert_eq!(store.active_profile_id, PRIMARY_PROFILE_ID);
        assert_eq!(store.profiles[0].store_uuid, DEFAULT_PRIMARY_STORE_UUID);
        assert_eq!(store.profiles[0].expected_ip, "45.77.12.34");
        assert!(store.profiles[0].cli_config_dir.is_none());

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn create_switch_and_delete_isolated_profiles_roundtrip() {
        let home = temp_home("crud");
        let cfg = ShieldConfig::from_home(home.clone());
        sync_primary_on_setup(&cfg, "45.77.12.34", 7897, "America/Los_Angeles", Some("主力 · 洛杉矶"));

        let created = upsert_profile(
            &cfg,
            ProfileUpsertInput {
                id: None,
                name: "工作备用 · 东京".to_string(),
                color: "indigo".to_string(),
                expected_ip: "104.28.1.9".to_string(),
                proxy_port: 7898,
                target_tz: "Asia/Tokyo".to_string(),
                mihomo_group: Some("Proxy".to_string()),
                mihomo_node: Some("🇯🇵 日本 01".to_string()),
            },
        );
        assert!(created.ok);
        assert_eq!(created.store.profiles[1].mihomo_node.as_deref(), Some("🇯🇵 日本 01"));

        // A second identity on the primary's exit IP is allowed with an explicit shared-exit notice
        // and still gets its own isolated Aegis container UUID and CLI config dir.
        let shared = upsert_profile(&cfg, ProfileUpsertInput { id: None, name: "备用 · 同出口".into(), color: "coral".into(), expected_ip: "45.77.12.34".into(), proxy_port: 7897, target_tz: "America/Los_Angeles".into(), mihomo_group: None, mihomo_node: None });
        assert!(shared.ok && shared.message.contains("共用出口"));
        assert_eq!(shared.store.profiles.len(), 3);
        let shared_prof = shared.store.profiles[2].clone();
        assert_ne!(shared_prof.store_uuid, DEFAULT_PRIMARY_STORE_UUID);
        assert!(shared_prof.cli_config_dir.is_some());
        assert!(delete_profile(&cfg, &shared_prof.id).ok);
        assert_eq!(created.store.profiles.len(), 2);
        let second = created.store.profiles[1].clone();
        assert_ne!(second.store_uuid, DEFAULT_PRIMARY_STORE_UUID);
        assert!(second.cli_config_dir.is_some());

        // Binding-only edit of the ACTIVE identity must leave the live network files alone.
        fs::write(cfg.config_dir.join("last_telemetry.json"), "{}").expect("seed cache");
        let primary = load_profiles(&cfg).profiles.into_iter().find(|p| p.is_primary).expect("primary");
        let bound = upsert_profile(&cfg, ProfileUpsertInput { id: Some(primary.id.clone()), name: primary.name.clone(), color: primary.color.clone(), expected_ip: primary.expected_ip.clone(), proxy_port: primary.proxy_port, target_tz: primary.target_tz.clone(), mihomo_group: Some("Proxy".into()), mihomo_node: Some("🇺🇸 美国 01".into()) });
        assert!(bound.ok);
        assert!(cfg.config_dir.join("last_telemetry.json").exists(), "binding-only edit wiped the telemetry cache");

        // Editing without touching the binding keeps it; "" clears it.
        let keep = upsert_profile(&cfg, ProfileUpsertInput { id: Some(second.id.clone()), name: second.name.clone(), color: second.color.clone(), expected_ip: second.expected_ip.clone(), proxy_port: 7898, target_tz: "Asia/Tokyo".into(), mihomo_group: None, mihomo_node: None });
        assert_eq!(keep.store.profiles[1].mihomo_node.as_deref(), Some("🇯🇵 日本 01"));

        let switched = switch_active_profile(&cfg, &second.id);
        assert!(switched.ok);
        assert!(switched.message.contains("日本 01"));
        assert_eq!(switched.store.active_profile_id, second.id);
        let reloaded = ShieldConfig::from_home(home.clone());
        assert_eq!(reloaded.expected_ip, "104.28.1.9");
        assert_eq!(reloaded.proxy_port, 7898);
        assert_eq!(reloaded.target_tz, "Asia/Tokyo");

        let del_primary = delete_profile(&reloaded, PRIMARY_PROFILE_ID);
        assert!(!del_primary.ok);

        let in_use = delete_profile(&reloaded, &second.id);
        assert!(!in_use.ok, "deleting the space you're in must be refused");
        assert!(switch_active_profile(&reloaded, PRIMARY_PROFILE_ID).ok);
        let deleted = delete_profile(&reloaded, &second.id);
        assert!(deleted.ok);
        assert_eq!(deleted.store.profiles.len(), 1);
        assert_eq!(deleted.store.active_profile_id, PRIMARY_PROFILE_ID);

        let _ = fs::remove_dir_all(&home);
    }
}
