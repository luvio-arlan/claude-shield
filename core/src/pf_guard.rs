use crate::config::ShieldConfig;
use crate::setup::xml_escape;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::Ipv4Addr;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

pub const PF_ANCHOR_NAME: &str = "com.local.claude.shield";
pub const PF_ANCHOR_PATH: &str = "/etc/pf.anchors/com.local.claude.shield";
pub const PF_DAEMON_LABEL: &str = "com.local.claude.shield.pf";
pub const PF_DAEMON_PLIST: &str = "/Library/LaunchDaemons/com.local.claude.shield.pf.plist";
pub const PF_HELPER_DIR: &str = "/Library/PrivilegedHelperTools";
pub const PF_HELPER_PATH: &str = "/Library/PrivilegedHelperTools/com.local.claude.shield.pf";
pub const PF_RECEIPT_PATH: &str = "/var/run/claude-shield-pf.json";
pub const PF_TOKEN_PATH: &str = "/var/run/claude-shield-pf.token";
const PF_CONF_PATH: &str = "/etc/pf.conf";
const BEGIN_MARKER: &str = "# BEGIN claude-shield anchor";
const END_MARKER: &str = "# END claude-shield anchor";

extern "C" {
    fn geteuid() -> u32;
}

fn is_root() -> bool {
    unsafe { geteuid() == 0 }
}

/// Stable kernel boot session UUID (`kern.bootsessionuuid`). Changes on every macOS reboot.
pub(crate) fn current_boot_session_uuid() -> String {
    static BOOT_UUID: OnceLock<String> = OnceLock::new();
    BOOT_UUID
        .get_or_init(|| {
            Command::new("/usr/sbin/sysctl")
                .args(["-n", "kern.bootsessionuuid"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_default()
        })
        .clone()
}

/// Deterministic 64-bit FNV-1a hash of the anchor file content so any external tampering
/// or drift immediately invalidates the kernel verification receipt.
pub(crate) fn anchor_content_hash(content: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in content.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", hash)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PfKernelReceipt {
    boot_session_uuid: String,
    pf_enabled: bool,
    anchor_name: String,
    active_rules_count: usize,
    anchor_hash: String,
    loaded_rules: String,
    verified_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PfGuardStatus {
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

#[derive(Clone)]
struct CachedPfStatus {
    mtimes: [Option<SystemTime>; 4],
    cached_at: Instant,
    status: PfGuardStatus,
}

fn pf_status_cache() -> &'static Mutex<Option<CachedPfStatus>> {
    static CACHE: OnceLock<Mutex<Option<CachedPfStatus>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn current_pf_mtimes() -> [Option<SystemTime>; 4] {
    [
        fs::metadata(PF_ANCHOR_PATH).and_then(|m| m.modified()).ok(),
        fs::metadata(PF_CONF_PATH).and_then(|m| m.modified()).ok(),
        fs::metadata(PF_RECEIPT_PATH).and_then(|m| m.modified()).ok(),
        fs::metadata(PF_DAEMON_PLIST).and_then(|m| m.modified()).ok(),
    ]
}

fn invalidate_pf_cache() {
    if let Ok(mut g) = pf_status_cache().lock() {
        *g = None;
    }
}

fn discover_utun_interfaces() -> Vec<String> {
    let mut indices: BTreeSet<u32> = (0..=15).collect();
    // Clash Verge Rev / Mihomo commonly creates utun1024 on macOS
    indices.insert(1024);

    if let Ok(output) = Command::new("/sbin/ifconfig").arg("-l").output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            for iface in text.split_whitespace() {
                if let Some(num_str) = iface.strip_prefix("utun") {
                    if let Ok(n) = num_str.parse::<u32>() {
                        indices.insert(n);
                    }
                }
            }
        }
    }

    indices.into_iter().map(|n| format!("utun{}", n)).collect()
}

/// Generate a minimal, self-contained macOS `pf` anti-leak anchor:
/// - Permits loopback (`lo0`) and local proxy / 0ms gate ports
/// - Permits `utun` interface group + active `utun*` (including `utun1024`)
/// - Preserves IPv6 link-local (`fe80::/10`) & Bonjour/mDNS (`ff02::/16`), drops all global IPv6 (TCP/UDP/ICMPv6)
/// - Drops direct public IPv4 DNS (UDP/TCP 53) & DoT (TCP 853) on physical interfaces while allowing local/RFC1918/Fake-IP resolvers
/// - Drops user-space QUIC (UDP/443) & WebRTC STUN/TURN (UDP 3478/5349/19302-19309) while allowing root Clash/Mihomo Service upstream Hysteria2/TUIC tunnels
pub fn generate_anchor_rules(cfg: &ShieldConfig) -> String {
    let utuns = discover_utun_interfaces();
    let mut rules = format!(
        "# Claude Shield Kernel-Level Anti-Leak PF Anchor ({anchor})\n\
         # Managed by `claude-shield-core pf-guard`. Safe to inspect or remove.\n\
         pass quick on lo0 all\n\
         pass out quick inet proto tcp from 127.0.0.1 to 127.0.0.1 port {port}\n",
        anchor = PF_ANCHOR_NAME,
        port = cfg.proxy_port
    );
    if cfg.gate_port != cfg.proxy_port {
        rules.push_str(&format!(
            "pass out quick inet proto tcp from 127.0.0.1 to 127.0.0.1 port {}\n",
            cfg.gate_port
        ));
    }
    rules.push_str("pass quick on utun all\n");
    for iface in utuns {
        rules.push_str(&format!("pass quick on {} all\n", iface));
    }
    rules.push_str(
        "# Preserve link-local IPv6 (fe80::/10) and Bonjour/mDNS multicast (ff02::/16), block all global IPv6 leaks\n\
         pass out quick inet6 from any to fe80::/10\n\
         pass out quick inet6 from any to ff02::/16\n\
         block drop out quick inet6 from any to any\n\
         # Allow local/LAN/Fake-IP DNS resolvers; block direct public IPv4 DNS (53) & DoT (853) leaks on physical interfaces\n\
         pass out quick inet proto { udp, tcp } from any to { 127.0.0.0/8, 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 198.18.0.0/15 } port { 53, 853 }\n\
         block drop out quick inet proto { udp, tcp } from any to any port { 53, 853 }\n\
         # Preserve root-owned Clash/Mihomo TUN Service upstream Hysteria2/TUIC (UDP/443) tunnels\n\
         pass out quick inet proto udp from any to any port 443 user root\n",
    );
    if let Ok(ip) = cfg.expected_ip.trim().parse::<Ipv4Addr>() {
        rules.push_str(&format!(
            "pass out quick inet proto udp from any to {} port 443\n",
            ip
        ));
    }
    rules.push_str(
        "# Block user-space QUIC (UDP/443) & WebRTC STUN/TURN leaks (including full Google STUN 19302-19309)\n\
         block drop out quick inet proto udp from any to any port { 443, 3478, 5349, 19302:19309 }\n",
    );
    rules
}

pub(crate) fn insert_pf_conf_anchor_block(existing: &str) -> String {
    let cleaned = remove_pf_conf_anchor_block(existing);
    let mut out = cleaned.trim_end().to_string();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(&format!(
        "{begin}\nanchor \"{anchor}\"\nload anchor \"{anchor}\" from \"{path}\"\n{end}\n",
        begin = BEGIN_MARKER,
        anchor = PF_ANCHOR_NAME,
        path = PF_ANCHOR_PATH,
        end = END_MARKER
    ));
    out
}

pub(crate) fn remove_pf_conf_anchor_block(existing: &str) -> String {
    let mut out = Vec::new();
    let mut skipping = false;
    for line in existing.lines() {
        if line.trim() == BEGIN_MARKER {
            skipping = true;
            continue;
        }
        if line.trim() == END_MARKER {
            skipping = false;
            continue;
        }
        if !skipping {
            out.push(line);
        }
    }
    let mut joined = out.join("\n");
    if !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

/// Query live kernel `pf` status and loaded anchor rules (requires root).
fn query_live_kernel_pf() -> Option<(bool, usize, String)> {
    let info = Command::new("/sbin/pfctl").args(["-s", "info"]).output().ok()?;
    if !info.status.success() {
        return None;
    }
    let info_text = String::from_utf8_lossy(&info.stdout);
    let pf_enabled = info_text
        .lines()
        .any(|line| line.trim().starts_with("Status:") && line.contains("Enabled"));

    let rules_out = Command::new("/sbin/pfctl")
        .args(["-a", PF_ANCHOR_NAME, "-sr"])
        .output()
        .ok()?;
    if !rules_out.status.success() {
        return Some((pf_enabled, 0, String::new()));
    }
    let loaded_rules = String::from_utf8_lossy(&rules_out.stdout)
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let count = if loaded_rules.is_empty() {
        0
    } else {
        loaded_rules.lines().count()
    };
    Some((pf_enabled, count, loaded_rules))
}

fn read_verified_receipt(expected_anchor_hash: &str) -> Option<PfKernelReceipt> {
    let path = Path::new(PF_RECEIPT_PATH);
    let meta = fs::metadata(path).ok()?;
    // Receipt MUST be root-owned and non-writable by non-root users (prevents spoofing).
    if meta.uid() != 0 || (meta.mode() & 0o022) != 0 {
        return None;
    }
    let raw = fs::read_to_string(path).ok()?;
    let receipt: PfKernelReceipt = serde_json::from_str(&raw).ok()?;
    let boot_uuid = current_boot_session_uuid();
    if boot_uuid.is_empty() || receipt.boot_session_uuid != boot_uuid {
        return None;
    }
    if !receipt.pf_enabled
        || receipt.anchor_name != PF_ANCHOR_NAME
        || receipt.active_rules_count == 0
        || receipt.anchor_hash != expected_anchor_hash
    {
        return None;
    }
    Some(receipt)
}

fn write_atomic_root_file(path: &str, content: &[u8], mode: u32) -> Result<(), String> {
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = format!("{}.tmp.{}.{}", path, std::process::id(), nanos);
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&tmp)
        .map_err(|e| format!("无法安全创建临时文件 {}: {}", tmp, e))?;
    if let Err(e) = f.write_all(content) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("无法写入 {}: {}", path, e));
    }
    drop(f);
    let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(mode));
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("无法原子落盘 {}: {}", path, e)
    })
}

fn write_kernel_receipt(
    anchor_content: &str,
    pf_enabled: bool,
    active_rules_count: usize,
    loaded_rules: &str,
) -> Result<(), String> {
    let boot_uuid = current_boot_session_uuid();
    let receipt = PfKernelReceipt {
        boot_session_uuid: boot_uuid,
        pf_enabled,
        anchor_name: PF_ANCHOR_NAME.to_string(),
        active_rules_count,
        anchor_hash: anchor_content_hash(anchor_content),
        loaded_rules: loaded_rules.to_string(),
        verified_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    };
    let json = serde_json::to_string_pretty(&receipt)
        .map_err(|e| format!("无法序列化内核验证凭据: {}", e))?;
    write_atomic_root_file(PF_RECEIPT_PATH, format!("{}\n", json).as_bytes(), 0o644)
}

fn parse_pf_enable_token(output: &str) -> Option<String> {
    for line in output.lines() {
        if let Some((_, rhs)) = line.split_once("Token") {
            if let Some((_, tok)) = rhs.split_once(':') {
                let clean = tok.trim();
                if !clean.is_empty() && clean.chars().all(|c| c.is_ascii_digit()) {
                    return Some(clean.to_string());
                }
            }
        }
    }
    None
}

fn acquire_pf_enable_token() {
    // Only acquire a new reference token if we don't already hold one from this boot.
    if let Ok(existing) = fs::read_to_string(PF_TOKEN_PATH) {
        if !existing.trim().is_empty() {
            return;
        }
    }
    if let Ok(out) = Command::new("/sbin/pfctl").arg("-E").output() {
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        if let Some(tok) = parse_pf_enable_token(&combined) {
            let _ = write_atomic_root_file(PF_TOKEN_PATH, format!("{}\n", tok).as_bytes(), 0o600);
        }
    }
}

fn release_pf_enable_token() {
    if let Ok(tok) = fs::read_to_string(PF_TOKEN_PATH) {
        let clean = tok.trim();
        if !clean.is_empty() && clean.chars().all(|c| c.is_ascii_digit()) {
            let _ = Command::new("/sbin/pfctl").args(["-X", clean]).output();
        }
        let _ = fs::remove_file(PF_TOKEN_PATH);
    }
}

fn build_launch_daemon_plist(exec_path: &str, proxy_port: u16) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n<dict>\n\
  <key>Label</key><string>{label}</string>\n\
  <key>ProgramArguments</key>\n  <array>\n\
    <string>{exec}</string>\n    <string>pf-guard</string>\n    <string>boot-reload</string>\n    <string>--port</string>\n    <string>{port}</string>\n  </array>\n\
  <key>RunAtLoad</key><true/>\n  <key>KeepAlive</key><false/>\n\
  <key>StandardOutPath</key><string>/var/log/claude-shield-pf.log</string>\n\
  <key>StandardErrorPath</key><string>/var/log/claude-shield-pf.log</string>\n\
</dict>\n</plist>\n",
        label = PF_DAEMON_LABEL, exec = xml_escape(exec_path), port = proxy_port
    )
}

/// Copy the verified binary into root-owned `/Library/PrivilegedHelperTools` (`0755`, root:wheel)
/// so the boot LaunchDaemon NEVER executes a user-writable binary (prevents local root LPE).
fn install_root_helper_binary() -> Result<String, String> {
    let source = std::env::current_exe()
        .ok()
        .filter(|p| p.exists())
        .or_else(|| {
            let bundled = PathBuf::from("/Applications/Claude Shield.app/Contents/MacOS/claude-shield-core");
            bundled.exists().then_some(bundled)
        })
        .ok_or_else(|| "未找到可安装的系统防火墙助手程序".to_string())?;

    if source.as_path() == Path::new(PF_HELPER_PATH) {
        if let Ok(meta) = fs::metadata(PF_HELPER_PATH) {
            if meta.uid() == 0 && (meta.mode() & 0o022) == 0 {
                return Ok(PF_HELPER_PATH.to_string());
            }
        }
    }

    fs::create_dir_all(PF_HELPER_DIR)
        .map_err(|e| format!("无法创建 {}: {}", PF_HELPER_DIR, e))?;
    let _ = fs::set_permissions(PF_HELPER_DIR, fs::Permissions::from_mode(0o755));

    let bytes = fs::read(&source)
        .map_err(|e| format!("无法读取助手程序 {}: {}", source.display(), e))?;
    write_atomic_root_file(PF_HELPER_PATH, &bytes, 0o755)?;

    let meta = fs::metadata(PF_HELPER_PATH).map_err(|e| format!("无法校验助手程序权限: {}", e))?;
    if meta.uid() != 0 || (meta.mode() & 0o022) != 0 {
        let _ = fs::remove_file(PF_HELPER_PATH);
        return Err("系统防火墙助手权限校验失败（必须仅 root 可写）".to_string());
    }
    crate::pf_sign_verify::enforce_installed_helper(PF_HELPER_PATH).map(|_| PF_HELPER_PATH.to_string())
}

fn install_pf_launch_daemon(proxy_port: u16) -> Result<(), String> {
    let helper_exec = install_root_helper_binary()?;
    let plist_xml = build_launch_daemon_plist(&helper_exec, proxy_port);
    write_atomic_root_file(PF_DAEMON_PLIST, plist_xml.as_bytes(), 0o644)?;
    let _ = Command::new("/bin/launchctl")
        .args(["bootout", "system", PF_DAEMON_PLIST])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = Command::new("/bin/launchctl")
        .args(["bootstrap", "system", PF_DAEMON_PLIST])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    Ok(())
}

fn remove_pf_launch_daemon() {
    if Path::new(PF_DAEMON_PLIST).exists() {
        let _ = Command::new("/bin/launchctl")
            .args(["bootout", "system", PF_DAEMON_PLIST])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = fs::remove_file(PF_DAEMON_PLIST);
    }
    let _ = fs::remove_file(PF_HELPER_PATH);
}

/// Fast zero-fake boolean used by local defense audit: true ONLY when kernel proof is valid.
pub fn is_pf_kernel_verified() -> bool {
    pf_guard_status().kernel_verified
}

/// Honest kernel status query: NEVER fakes `active = true` on permission errors.
pub fn pf_guard_status() -> PfGuardStatus {
    if !is_root() {
        let mtimes = current_pf_mtimes();
        if let Ok(g) = pf_status_cache().lock() {
            if let Some(ref c) = *g {
                if c.mtimes == mtimes && c.cached_at.elapsed() < Duration::from_secs(5) {
                    return c.status.clone();
                }
            }
        }
        let status = compute_pf_guard_status();
        if let Ok(mut g) = pf_status_cache().lock() {
            *g = Some(CachedPfStatus {
                mtimes,
                cached_at: Instant::now(),
                status: status.clone(),
            });
        }
        return status;
    }
    compute_pf_guard_status()
}

#[allow(clippy::too_many_arguments)]
fn make_status(
    anchor_file_exists: bool,
    pf_conf_hooked: bool,
    launch_daemon_installed: bool,
    kernel_verified: bool,
    active_rules_count: usize,
    loaded_rules: String,
    verified_at: Option<String>,
    note: String,
) -> PfGuardStatus {
    PfGuardStatus {
        anchor_name: PF_ANCHOR_NAME.to_string(),
        anchor_file_exists,
        pf_conf_hooked,
        launch_daemon_installed,
        kernel_verified,
        active_rules_count,
        active: kernel_verified,
        loaded_rules,
        verified_at,
        note,
    }
}

fn compute_pf_guard_status() -> PfGuardStatus {
    let anchor_content = fs::read_to_string(PF_ANCHOR_PATH).ok();
    let anchor_file_exists = anchor_content.is_some();
    let pf_conf_hooked = fs::read_to_string(PF_CONF_PATH)
        .map(|s| s.contains(PF_ANCHOR_NAME) && s.contains(BEGIN_MARKER))
        .unwrap_or(false);
    let launch_daemon_installed = Path::new(PF_DAEMON_PLIST).exists();
    let configured = anchor_file_exists && pf_conf_hooked;

    if is_root() {
        if let Some((pf_enabled, count, loaded_rules)) = query_live_kernel_pf() {
            let kernel_verified = configured && pf_enabled && count > 0;
            let verified_at = if kernel_verified {
                if let Some(ref content) = anchor_content {
                    let _ = write_kernel_receipt(content, pf_enabled, count, &loaded_rules);
                }
                Some(Local::now().format("%Y-%m-%d %H:%M:%S").to_string())
            } else {
                None
            };
            let note = if kernel_verified {
                format!("系统级防泄露已验证生效（{} 条规则运行中）", count)
            } else if configured {
                "规则文件已就绪，但系统防火墙尚未激活".to_string()
            } else {
                "尚未开启系统级防泄露（建议开启，从系统底层阻断 IPv6、DNS 与 QUIC 旁路）".to_string()
            };
            return make_status(anchor_file_exists, pf_conf_hooked, launch_daemon_installed, kernel_verified, count, loaded_rules, verified_at, note);
        }
    }

    if configured {
        if let Some(ref content) = anchor_content {
            let expected_hash = anchor_content_hash(content);
            if let Some(receipt) = read_verified_receipt(&expected_hash) {
                let note = format!("系统级防泄露已验证生效（{} 条规则 · 本次开机已校验）", receipt.active_rules_count);
                return make_status(anchor_file_exists, pf_conf_hooked, launch_daemon_installed, true, receipt.active_rules_count, receipt.loaded_rules, Some(receipt.verified_at), note);
            }
        }
        return make_status(anchor_file_exists, pf_conf_hooked, launch_daemon_installed, false, 0, String::new(), None, "规则文件存在，但本次开机尚未确认生效（请重新开启或一键还原）".to_string());
    }

    make_status(anchor_file_exists, pf_conf_hooked, launch_daemon_installed, false, 0, String::new(), None, "尚未开启系统级防泄露（建议开启，从系统底层阻断 IPv6、DNS 与 QUIC 旁路）".to_string())
}

fn enable_and_verify_kernel_pf(anchor_content: &str, reload_main_conf: bool) -> Result<(usize, String), String> {
    if reload_main_conf {
        let load = Command::new("/sbin/pfctl")
            .args(["-f", PF_CONF_PATH])
            .output()
            .map_err(|e| format!("调用 pfctl 失败: {}", e))?;
        if !load.status.success() {
            return Err(format!(
                "pfctl 加载配置失败: {}",
                String::from_utf8_lossy(&load.stderr).trim()
            ));
        }
    } else {
        let load = Command::new("/sbin/pfctl")
            .args(["-a", PF_ANCHOR_NAME, "-f", PF_ANCHOR_PATH])
            .output()
            .map_err(|e| format!("调用 pfctl 加载锚点失败: {}", e))?;
        if !load.status.success() {
            return Err(format!(
                "pfctl 加载专属锚点失败: {}",
                String::from_utf8_lossy(&load.stderr).trim()
            ));
        }
    }

    // Use Apple's reference-counted `-E` enable model so we never fight macOS system anchors.
    acquire_pf_enable_token();

    let Some((pf_enabled, count, loaded_rules)) = query_live_kernel_pf() else {
        return Err("无法读取 macOS 系统防火墙实时状态（需要管理员权限）".to_string());
    };
    if !pf_enabled || count == 0 {
        return Err(format!(
            "防火墙生效校验未通过（pf_enabled={}, active_rules={}），已中止并回滚",
            pf_enabled, count
        ));
    }
    write_kernel_receipt(anchor_content, pf_enabled, count, &loaded_rules)?;
    invalidate_pf_cache();
    Ok((count, loaded_rules))
}

fn syntax_check_anchor_rules(rules: &str) -> Result<(), String> {
    let dir = if is_root() && Path::new("/var/run").is_dir() {
        PathBuf::from("/var/run")
    } else {
        std::env::temp_dir()
    };
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_anchor = dir.join(format!("claude-shield-pf-check-{}-{}.conf", std::process::id(), nanos));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp_anchor)
        .map_err(|e| format!("无法安全创建规则校验临时文件: {}", e))?;
    if let Err(e) = f.write_all(rules.as_bytes()) {
        let _ = fs::remove_file(&tmp_anchor);
        return Err(format!("无法写入规则校验临时文件: {}", e));
    }
    drop(f);
    let syntax_check = Command::new("/sbin/pfctl")
        .args(["-nf", tmp_anchor.to_str().unwrap_or("")])
        .output();
    let _ = fs::remove_file(&tmp_anchor);
    if let Ok(out) = syntax_check {
        if !out.status.success() {
            return Err(format!(
                "防火墙规则语法预检未通过，已中止写入: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
    }
    Ok(())
}

pub fn enable_pf_guard(cfg: &ShieldConfig) -> Result<String, String> {
    let rules = generate_anchor_rules(cfg);
    syntax_check_anchor_rules(&rules)?;

    let prev_anchor = fs::read_to_string(PF_ANCHOR_PATH).ok();
    write_atomic_root_file(PF_ANCHOR_PATH, rules.as_bytes(), 0o644)
        .map_err(|e| format!("无法写入 {}（需要管理员权限）: {}", PF_ANCHOR_PATH, e))?;

    let original_pf_conf = fs::read_to_string(PF_CONF_PATH)
        .map_err(|e| format!("无法读取 {}: {}", PF_CONF_PATH, e))?;
    let already_hooked = original_pf_conf.contains(BEGIN_MARKER) && original_pf_conf.contains(PF_ANCHOR_NAME);
    let updated_conf = insert_pf_conf_anchor_block(&original_pf_conf);
    if !already_hooked || updated_conf != original_pf_conf {
        if let Err(e) = fs::write(PF_CONF_PATH, &updated_conf) {
            if let Some(old) = prev_anchor {
                let _ = fs::write(PF_ANCHOR_PATH, old);
            } else {
                let _ = fs::remove_file(PF_ANCHOR_PATH);
            }
            return Err(format!("无法更新 {}: {}", PF_CONF_PATH, e));
        }
    }

    let (count, _) = match enable_and_verify_kernel_pf(&rules, !already_hooked) {
        Ok(ok) => ok,
        Err(err) => {
            let _ = fs::write(PF_CONF_PATH, &original_pf_conf);
            if let Some(old) = prev_anchor {
                let _ = fs::write(PF_ANCHOR_PATH, old);
            } else {
                let _ = fs::remove_file(PF_ANCHOR_PATH);
            }
            let _ = Command::new("/sbin/pfctl").args(["-f", PF_CONF_PATH]).output();
            let _ = fs::remove_file(PF_RECEIPT_PATH);
            release_pf_enable_token();
            invalidate_pf_cache();
            return Err(err);
        }
    };

    if let Err(daemon_err) = install_pf_launch_daemon(cfg.proxy_port) {
        return Ok(format!(
            "系统级防泄露已验证生效（{} 条规则），但开机自恢复守护写入失败：{}",
            count, daemon_err
        ));
    }

    Ok(format!(
        "系统级防泄露已验证生效（{} 条规则，重启后自动保持）",
        count
    ))
}

/// Invoked at macOS boot by `/Library/LaunchDaemons/com.local.claude.shield.pf.plist`.
pub fn boot_reload_pf_guard(cfg: &ShieldConfig) -> Result<String, String> {
    if !Path::new(PF_ANCHOR_PATH).exists() {
        return Err("未找到防火墙锚点文件，跳过开机加载".to_string());
    }
    let rules = generate_anchor_rules(cfg);
    write_atomic_root_file(PF_ANCHOR_PATH, rules.as_bytes(), 0o644)
        .map_err(|e| format!("开机刷新锚点失败: {}", e))?;

    let mut need_main_reload = false;
    if let Ok(pf_conf) = fs::read_to_string(PF_CONF_PATH) {
        if !pf_conf.contains(BEGIN_MARKER) {
            let updated = insert_pf_conf_anchor_block(&pf_conf);
            let _ = fs::write(PF_CONF_PATH, updated);
            need_main_reload = true;
        }
    }
    // Always load main conf on fresh boot if anchor wasn't already mounted into live pf.
    let anchor_mounted = query_live_kernel_pf().map(|(_, c, _)| c > 0).unwrap_or(false);
    let (count, _) = enable_and_verify_kernel_pf(&rules, need_main_reload || !anchor_mounted)?;
    Ok(format!("开机已恢复系统级防泄露（{} 条规则生效）", count))
}

/// Complete, verified one-click reset and restoration of macOS system firewall.
pub fn disable_pf_guard() -> Result<String, String> {
    remove_pf_launch_daemon();

    let _ = Command::new("/sbin/pfctl")
        .args(["-a", PF_ANCHOR_NAME, "-F", "all"])
        .output();

    if Path::new(PF_ANCHOR_PATH).exists() {
        fs::remove_file(PF_ANCHOR_PATH)
            .map_err(|e| format!("无法删除 {}（需要管理员权限）: {}", PF_ANCHOR_PATH, e))?;
    }

    if let Ok(pf_conf) = fs::read_to_string(PF_CONF_PATH) {
        if pf_conf.contains(BEGIN_MARKER) || pf_conf.contains(PF_ANCHOR_NAME) {
            let cleaned = remove_pf_conf_anchor_block(&pf_conf);
            fs::write(PF_CONF_PATH, cleaned)
                .map_err(|e| format!("无法还原 {}: {}", PF_CONF_PATH, e))?;
            let _ = Command::new("/sbin/pfctl").args(["-f", PF_CONF_PATH]).output();
        }
    }

    release_pf_enable_token();
    let _ = fs::remove_file(PF_RECEIPT_PATH);
    invalidate_pf_cache();

    // Post-reset verification: confirm 0 residual rules in our anchor.
    if let Some((_, remaining, _)) = query_live_kernel_pf() {
        if remaining > 0 {
            return Err(format!(
                "还原后仍检测到 {} 条残留规则，请重试",
                remaining
            ));
        }
    }

    Ok("已彻底清除规则并无损还原 macOS 系统防火墙配置".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_anchor_rules_blocks_ipv6_dns_quic_webrtc_and_preserves_bonjour_and_root_proxy() {
        let mut cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-pf-test"));
        cfg.expected_ip = "203.0.113.10".to_string();
        let rules = generate_anchor_rules(&cfg);
        assert!(rules.contains("pass quick on lo0 all"));
        assert!(rules.contains("port 7897"));
        assert!(rules.contains("port 17897"));
        assert!(rules.contains("pass quick on utun all"));
        assert!(rules.contains("pass quick on utun1024 all"));
        assert!(rules.contains("pass out quick inet6 from any to fe80::/10"));
        assert!(rules.contains("pass out quick inet6 from any to ff02::/16"));
        assert!(rules.contains("block drop out quick inet6 from any to any"));
        assert!(rules.contains("port { 53, 853 }"));
        assert!(rules.contains("port 443 user root"));
        assert!(rules.contains("203.0.113.10 port 443"));
        assert!(rules.contains("443, 3478, 5349, 19302:19309"));
    }

    #[test]
    fn generated_anchor_rules_pass_real_macos_pfctl_syntax_check() {
        let mut cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-pf-syntax"));
        cfg.expected_ip = "203.0.113.10".to_string();
        let rules = generate_anchor_rules(&cfg);
        assert!(syntax_check_anchor_rules(&rules).is_ok());
    }

    #[test]
    fn pf_conf_anchor_insert_and_remove_are_idempotent() {
        let base = "scrub-anchor \"com.apple/*\"\nnat-anchor \"com.apple/*\"\n";
        let once = insert_pf_conf_anchor_block(base);
        assert_eq!(once, insert_pf_conf_anchor_block(&once));
        assert!(once.contains(PF_ANCHOR_NAME) && once.contains(PF_ANCHOR_PATH));
        let restored = remove_pf_conf_anchor_block(&once);
        assert!(!restored.contains(PF_ANCHOR_NAME) && restored.contains("scrub-anchor"));
    }

    #[test]
    fn anchor_hash_and_plist_and_token_parser() {
        assert_eq!(anchor_content_hash("pass quick on lo0 all\n").len(), 16);
        assert_ne!(anchor_content_hash("pass quick on lo0 all\n"), anchor_content_hash("pass quick on lo0 all \n"));
        let plist = build_launch_daemon_plist(PF_HELPER_PATH, 7897);
        assert!(plist.contains(PF_DAEMON_LABEL) && plist.contains(PF_HELPER_PATH) && plist.contains("<string>boot-reload</string>") && plist.contains("<string>7897</string>"));
        assert_eq!(parse_pf_enable_token("pf enabled\nToken : 15810184776007202521\n").as_deref(), Some("15810184776007202521"));
    }
}
