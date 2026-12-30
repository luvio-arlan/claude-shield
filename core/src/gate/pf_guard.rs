use crate::config::ShieldConfig;
pub use crate::pf_rules::generate_anchor_rules;
use crate::pf_rules::{
    acquire_pf_enable_token, anchor_content_hash, extract_anchor_ipv6_upstreams,
    generate_anchor_rules_with_v6, has_pf_conf_anchor_block, insert_pf_conf_anchor_block,
    load_ipv6_upstreams, release_pf_enable_token, remove_pf_conf_anchor_block,
    syntax_check_anchor_rules, write_atomic_root_file, BEGIN_MARKER,
};
use crate::setup::xml_escape;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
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

extern "C" {
    fn geteuid() -> u32;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn sysctlbyname(
        name: *const std::ffi::c_char,
        oldp: *mut std::ffi::c_void,
        oldlenp: *mut usize,
        newp: *mut std::ffi::c_void,
        newlen: usize,
    ) -> i32;
}

fn is_root() -> bool {
    unsafe { geteuid() == 0 }
}

/// Stable kernel boot session UUID (`kern.bootsessionuuid`). Changes on every macOS reboot.
/// Direct libc `sysctlbyname` (~3µs, zero subprocess fork).
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) fn current_boot_session_uuid() -> String {
    static BOOT_UUID: OnceLock<String> = OnceLock::new();
    BOOT_UUID
        .get_or_init(|| {
            let mut buf = [0u8; 64];
            let mut len = buf.len();
            let rc = unsafe {
                sysctlbyname(
                    c"kern.bootsessionuuid".as_ptr(),
                    buf.as_mut_ptr().cast(),
                    &mut len,
                    std::ptr::null_mut(),
                    0,
                )
            };
            if rc == 0 && len > 0 {
                let end = buf[..len.min(buf.len())]
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(len.min(buf.len()));
                let s = String::from_utf8_lossy(&buf[..end]).trim().to_string();
                if !s.is_empty() {
                    return s;
                }
            }
            String::new()
        })
        .clone()
}

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
pub(crate) fn current_boot_session_uuid() -> String {
    fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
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

pub use crate::platform::PfGuardStatus;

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

/// Query live kernel `pf` status, main-ruleset anchor mount, and loaded anchor rules (requires root).
fn query_live_kernel_pf() -> Option<(bool, bool, usize, String)> {
    let info = Command::new("/sbin/pfctl").args(["-s", "info"]).output().ok()?;
    if !info.status.success() {
        return None;
    }
    let info_text = String::from_utf8_lossy(&info.stdout);
    let pf_enabled = info_text
        .lines()
        .any(|line| line.trim().starts_with("Status:") && line.contains("Enabled"));

    let main_rules = Command::new("/sbin/pfctl").args(["-sr"]).output().ok()?;
    let anchor_mounted = main_rules.status.success()
        && String::from_utf8_lossy(&main_rules.stdout)
            .lines()
            .any(|l| l.contains(&format!("anchor \"{}\"", PF_ANCHOR_NAME)));

    let rules_out = Command::new("/sbin/pfctl")
        .args(["-a", PF_ANCHOR_NAME, "-sr"])
        .output()
        .ok()?;
    if !rules_out.status.success() {
        return Some((pf_enabled, anchor_mounted, 0, String::new()));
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
    Some((pf_enabled, anchor_mounted, count, loaded_rules))
}

fn read_verified_receipt(expected_anchor_hash: &str) -> Option<PfKernelReceipt> {
    let path = Path::new(PF_RECEIPT_PATH);
    let meta = fs::symlink_metadata(path).ok()?;
    // Receipt MUST be root-owned and non-writable by non-root users (prevents spoofing).
    if !meta.is_file() || meta.uid() != 0 || (meta.mode() & 0o022) != 0 {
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
        || !kernel_rules_complete(&receipt.loaded_rules, receipt.active_rules_count)
        || receipt.anchor_hash != expected_anchor_hash
    {
        return None;
    }
    Some(receipt)
}

fn write_kernel_receipt(
    anchor_content: &str,
    pf_enabled: bool,
    active_rules_count: usize,
    loaded_rules: &str,
) -> Result<(), String> {
    let receipt = PfKernelReceipt {
        boot_session_uuid: current_boot_session_uuid(),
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

/// Verify signature on a root-owned 0700 staged copy BEFORE publishing into `/Library/PrivilegedHelperTools`
/// (`0755`, root:wheel) so a tampered or ad-hoc-stripped binary is never exposed (zero TOCTOU).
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
                crate::pf_sign_verify::enforce_installed_helper(PF_HELPER_PATH)?;
                return Ok(PF_HELPER_PATH.to_string());
            }
        }
    }

    fs::create_dir_all(PF_HELPER_DIR)
        .map_err(|e| format!("无法创建 {}: {}", PF_HELPER_DIR, e))?;
    let _ = fs::set_permissions(PF_HELPER_DIR, fs::Permissions::from_mode(0o755));

    let bytes = fs::read(&source)
        .map_err(|e| format!("无法读取助手程序 {}: {}", source.display(), e))?;

    // Pre-verify signature on a private root-only staged file before publishing PF_HELPER_PATH.
    let stage_path = format!("{}/.stage.{}.bin", PF_HELPER_DIR, std::process::id());
    write_atomic_root_file(&stage_path, &bytes, 0o700)?;
    if let Err(e) = crate::pf_sign_verify::enforce_installed_helper(&stage_path) {
        let _ = fs::remove_file(&stage_path);
        return Err(e);
    }
    let _ = fs::remove_file(&stage_path);

    write_atomic_root_file(PF_HELPER_PATH, &bytes, 0o755)?;
    let meta = fs::metadata(PF_HELPER_PATH).map_err(|e| format!("无法校验助手程序权限: {}", e))?;
    if !meta.is_file() || meta.uid() != 0 || (meta.mode() & 0o022) != 0 {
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
    let st = Command::new("/bin/launchctl")
        .args(["bootstrap", "system", PF_DAEMON_PLIST])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("无法执行 launchctl bootstrap: {}", e))?;
    if !st.success() {
        return Err("launchctl bootstrap 系统守护失败".to_string());
    }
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

fn anchor_is_current(content: &str) -> bool {
    let Some((before, after)) = content.split_once("pass quick on utun inet all") else { return false };
    let has_catchall_pass = before.lines().any(|l| {
        let t = l.trim();
        t == "pass out quick all" || t == "pass quick all" || t == "pass out quick inet all"
    });
    if has_catchall_pass {
        return false;
    }
    let has_v6 = before.lines().any(|l| l.trim() == "block drop out quick inet6 from any to any");
    let has_udp = before.lines().any(|l| {
        l.trim() == "block drop out quick inet proto udp from any to any port { 443, 784, 8443, 8853, 3478, 3479, 5349, 5350, 19302:19309 }"
    });
    let has_tcp = before.lines().any(|l| {
        l.trim() == "block drop out quick inet proto tcp from any to any port { 3478, 3479, 5349, 5350 }"
    });
    let has_anthropic = after.lines().any(|l| {
        l.trim() == "block drop out quick inet proto tcp from any to 160.79.104.0/23 port { 80, 443, 8443 }"
    });
    has_v6
        && has_udp
        && has_tcp
        && has_anthropic
        && after.lines().any(|l| l.trim() == "block drop out quick inet proto { udp, tcp } from any to any port { 53, 853 }")
        && after.lines().any(|l| l.starts_with("block drop out quick inet proto tcp from any to { 223.5.5.5,") && l.ends_with(" port 443"))
}

// pfctl expands port sets and replaces address lists with generated tables.
fn kernel_rules_complete(loaded: &str, count: usize) -> bool {
    let lines: Vec<_> = loaded.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.len() != count { return false; }
    let Some(tun) = lines.iter().position(|l| l.starts_with("pass quick on utun ")) else { return false };
    let (before, after) = lines.split_at(tun);
    if before.iter().any(|l| matches!(*l, "pass out quick all" | "pass quick all" | "pass out quick inet all")) {
        return false;
    }
    let covers = |rules: &[&str], proto: &str, ports: &[&str]| {
        ports.iter().all(|port| {
            let rule = format!("block drop out quick inet proto {proto} from any to any port {port}");
            rules.contains(&rule.as_str())
        })
    };
    before.contains(&"block drop out quick inet6 all")
        && covers(before, "udp", &["= 443", "= 784", "= 8443", "= 8853", "= 3478", "= 3479", "= 5349", "= 5350", "19302:19309"])
        && covers(before, "tcp", &["= 3478", "= 3479", "= 5349", "= 5350"])
        && covers(after, "tcp", &["= 53", "= 853"])
        && covers(after, "udp", &["= 53", "= 853"])
        && after.iter().any(|l| l.starts_with("block drop out quick inet proto tcp from any to <") && l.ends_with("> port = 443"))
        && after.iter().any(|l| l.starts_with("block drop out quick inet proto tcp from any to 160.79.104.0/23 port = 443"))
}

fn compute_pf_guard_status() -> PfGuardStatus {
    let anchor_content = fs::read_to_string(PF_ANCHOR_PATH).ok();
    let anchor_file_exists = anchor_content.is_some();
    let rules_current = anchor_content.as_deref().is_some_and(anchor_is_current);
    let pf_conf_hooked = fs::read_to_string(PF_CONF_PATH)
        .map(|s| has_pf_conf_anchor_block(&s))
        .unwrap_or(false);
    let launch_daemon_installed = Path::new(PF_DAEMON_PLIST).exists();
    let configured = anchor_file_exists && pf_conf_hooked;

    if is_root() {
        if let Some((pf_enabled, anchor_mounted, count, loaded_rules)) = query_live_kernel_pf() {
            let kernel_verified = configured && rules_current && pf_enabled && anchor_mounted && kernel_rules_complete(&loaded_rules, count);
            let verified_at = if kernel_verified {
                if let Some(ref content) = anchor_content {
                    let _ = write_kernel_receipt(content, pf_enabled, count, &loaded_rules);
                }
                Some(Local::now().format("%Y-%m-%d %H:%M:%S").to_string())
            } else {
                let _ = fs::remove_file(PF_RECEIPT_PATH);
                None
            };
            let note = if kernel_verified {
                format!("系统级防泄露已验证生效（{} 条规则运行中）", count)
            } else if configured {
                "无法确认防火墙规则完整生效，请重新启用".to_string()
            } else {
                "尚未开启系统级防泄露（建议开启，从系统底层阻断 IPv6、DNS 与 QUIC 旁路）".to_string()
            };
            return make_status(anchor_file_exists, pf_conf_hooked, launch_daemon_installed, kernel_verified, count, loaded_rules, verified_at, note);
        }
        // A failed live query supersedes a previous receipt, including within the same boot.
        let _ = fs::remove_file(PF_RECEIPT_PATH);
        return make_status(anchor_file_exists, pf_conf_hooked, launch_daemon_installed, false, 0,
            String::new(), None, "无法读取当前防火墙规则，尚未确认生效".into());
    }

    if configured {
        if let Some(ref content) = anchor_content {
            let expected_hash = anchor_content_hash(content);
            if let Some(receipt) = read_verified_receipt(&expected_hash).filter(|_| rules_current) {
                let desired_v6 = load_ipv6_upstreams(&ShieldConfig::load_cached().config_dir);
                let active_v6 = extract_anchor_ipv6_upstreams(content);
                let note = if desired_v6 != active_v6 {
                    format!("本次开机已校验 {} 条规则，但 pf_ipv6_upstreams 列表已变更，请重新启用以同步白名单", receipt.active_rules_count)
                } else {
                    format!("本次开机已校验 {} 条防火墙规则，当前显示最近一次校验记录", receipt.active_rules_count)
                };
                return make_status(anchor_file_exists, pf_conf_hooked, launch_daemon_installed, true, receipt.active_rules_count, receipt.loaded_rules, Some(receipt.verified_at), note);
            }
        }
        return make_status(anchor_file_exists, pf_conf_hooked, launch_daemon_installed, false, 0, String::new(), None, "规则文件存在，但本次开机尚未确认生效（请重新开启或一键还原）".to_string());
    }

    make_status(anchor_file_exists, pf_conf_hooked, launch_daemon_installed, false, 0, String::new(), None, "尚未开启系统级防泄露（建议开启，从系统底层阻断 IPv6、DNS 与 QUIC 旁路）".to_string())
}

fn enable_and_verify_kernel_pf(anchor_content: &str, reload_main_conf: bool, pre_enabled: Option<bool>) -> Result<(usize, String), (String, bool)> {
    if reload_main_conf {
        let load = Command::new("/sbin/pfctl")
            .args(["-f", PF_CONF_PATH])
            .output()
            .map_err(|e| (format!("调用 pfctl 失败: {}", e), false))?;
        if !load.status.success() {
            return Err((format!(
                "pfctl 加载配置失败: {}",
                String::from_utf8_lossy(&load.stderr).trim()
            ), false));
        }
    } else {
        let load = Command::new("/sbin/pfctl")
            .args(["-a", PF_ANCHOR_NAME, "-f", PF_ANCHOR_PATH])
            .output()
            .map_err(|e| (format!("调用 pfctl 加载锚点失败: {}", e), false))?;
        if !load.status.success() {
            return Err((format!(
                "pfctl 加载专属锚点失败: {}",
                String::from_utf8_lossy(&load.stderr).trim()
            ), false));
        }
    }

    // Use Apple's reference-counted `-E` enable model; re-acquire if pf was disabled externally.
    let currently_enabled = pre_enabled.unwrap_or_else(|| query_live_kernel_pf().map(|(e, _, _, _)| e).unwrap_or(false));
    let acquired_new_token = acquire_pf_enable_token(currently_enabled);

    let Some((pf_enabled, anchor_mounted, count, loaded_rules)) = query_live_kernel_pf() else {
        return Err(("无法读取 macOS 系统防火墙实时状态（需要管理员权限）".to_string(), acquired_new_token));
    };
    if !pf_enabled || !anchor_mounted || !anchor_is_current(anchor_content) || !kernel_rules_complete(&loaded_rules, count) {
        return Err((format!(
            "防火墙生效校验未通过（pf_enabled={}, mounted={}, active_rules={}），已中止并回滚",
            pf_enabled, anchor_mounted, count
        ), acquired_new_token));
    }
    write_kernel_receipt(anchor_content, pf_enabled, count, &loaded_rules)
        .map_err(|e| (e, acquired_new_token))?;
    invalidate_pf_cache();
    Ok((count, loaded_rules))
}

pub fn enable_pf_guard(cfg: &ShieldConfig) -> Result<String, String> {
    let rules = generate_anchor_rules(cfg);
    syntax_check_anchor_rules(&rules, is_root())?;

    let prev_anchor = fs::read_to_string(PF_ANCHOR_PATH).ok();
    let original_pf_conf = fs::read_to_string(PF_CONF_PATH)
        .map_err(|e| format!("无法读取 {}: {}", PF_CONF_PATH, e))?;
    let already_hooked = has_pf_conf_anchor_block(&original_pf_conf);
    write_atomic_root_file(PF_ANCHOR_PATH, rules.as_bytes(), 0o644)
        .map_err(|e| format!("无法写入 {}（需要管理员权限）: {}", PF_ANCHOR_PATH, e))?;
    let updated_conf = insert_pf_conf_anchor_block(&original_pf_conf);
    if !already_hooked || updated_conf != original_pf_conf {
        if let Err(e) = write_atomic_root_file(PF_CONF_PATH, updated_conf.as_bytes(), 0o644) {
            if let Some(old) = prev_anchor {
                let _ = write_atomic_root_file(PF_ANCHOR_PATH, old.as_bytes(), 0o644);
            } else {
                let _ = fs::remove_file(PF_ANCHOR_PATH);
            }
            return Err(format!("无法更新 {}: {}", PF_CONF_PATH, e));
        }
    }

    let live_pre = query_live_kernel_pf();
    let anchor_mounted = live_pre.as_ref().map(|(_, m, _, _)| *m).unwrap_or(false);
    let pre_enabled = live_pre.as_ref().map(|(e, _, _, _)| *e);
    let (count, _) = match enable_and_verify_kernel_pf(&rules, !already_hooked || !anchor_mounted, pre_enabled) {
        Ok(ok) => ok,
        Err((err, acquired_new_token)) => {
            let _ = write_atomic_root_file(PF_CONF_PATH, original_pf_conf.as_bytes(), 0o644);
            if let Some(old) = prev_anchor {
                let _ = write_atomic_root_file(PF_ANCHOR_PATH, old.as_bytes(), 0o644);
            } else {
                let _ = fs::remove_file(PF_ANCHOR_PATH);
            }
            let _ = Command::new("/sbin/pfctl").args(["-f", PF_CONF_PATH]).output();
            let _ = fs::remove_file(PF_RECEIPT_PATH);
            if acquired_new_token {
                release_pf_enable_token();
            }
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
/// Preserves the root-owned anchor written by `enable_pf_guard` (never clobbers `expected_ip`
/// or `gate_port` with `/var/root` defaults!).
pub fn boot_reload_pf_guard(cfg: &ShieldConfig) -> Result<String, String> {
    let existing = fs::read_to_string(PF_ANCHOR_PATH)
        .map_err(|_| "未找到防火墙锚点文件，跳过开机加载".to_string())?;
    let rules = if !existing.trim().is_empty()
        && anchor_is_current(&existing)
        && syntax_check_anchor_rules(&existing, is_root()).is_ok()
    {
        existing
    } else {
        // Preserve root-owned IPv6 upstream allowlist literals across schema upgrades under HOME=/var/root.
        let preserved_v6 = extract_anchor_ipv6_upstreams(&existing);
        let generated = if preserved_v6.is_empty() {
            generate_anchor_rules(cfg)
        } else {
            generate_anchor_rules_with_v6(cfg, &preserved_v6)
        };
        syntax_check_anchor_rules(&generated, is_root())?;
        write_atomic_root_file(PF_ANCHOR_PATH, generated.as_bytes(), 0o644)
            .map_err(|e| format!("开机刷新锚点失败: {}", e))?;
        generated
    };

    let mut need_main_reload = false;
    if let Ok(pf_conf) = fs::read_to_string(PF_CONF_PATH) {
        if !has_pf_conf_anchor_block(&pf_conf) {
            let updated = insert_pf_conf_anchor_block(&pf_conf);
            let _ = write_atomic_root_file(PF_CONF_PATH, updated.as_bytes(), 0o644);
            need_main_reload = true;
        }
    }
    let live_pre = query_live_kernel_pf();
    let anchor_mounted = live_pre.as_ref().map(|(_, m, c, _)| *m && *c > 0).unwrap_or(false);
    let pre_enabled = live_pre.as_ref().map(|(e, _, _, _)| *e);
    let (count, _) = enable_and_verify_kernel_pf(&rules, need_main_reload || !anchor_mounted, pre_enabled)
        .map_err(|(e, _)| e)?;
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
            write_atomic_root_file(PF_CONF_PATH, cleaned.as_bytes(), 0o644)
                .map_err(|e| format!("无法还原 {}: {}", PF_CONF_PATH, e))?;
            let _ = Command::new("/sbin/pfctl").args(["-f", PF_CONF_PATH]).output();
        }
    }

    release_pf_enable_token();
    let _ = fs::remove_file(PF_RECEIPT_PATH);
    invalidate_pf_cache();

    // Post-reset verification: confirm 0 residual rules in our anchor.
    if let Some((_, _, remaining, _)) = query_live_kernel_pf() {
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
    use crate::pf_rules::parse_pf_enable_token;

    #[test]
    fn pf_proof_requires_the_complete_ordered_kernel_blocks() {
        let rules = "block drop out quick inet6 all
block drop out quick inet proto udp from any to any port = 443
block drop out quick inet proto udp from any to any port = 784
block drop out quick inet proto udp from any to any port = 8443
block drop out quick inet proto udp from any to any port = 8853
block drop out quick inet proto udp from any to any port = 3478
block drop out quick inet proto udp from any to any port = 3479
block drop out quick inet proto udp from any to any port = 5349
block drop out quick inet proto udp from any to any port = 5350
block drop out quick inet proto udp from any to any port 19302:19309
block drop out quick inet proto tcp from any to any port = 3478
block drop out quick inet proto tcp from any to any port = 3479
block drop out quick inet proto tcp from any to any port = 5349
block drop out quick inet proto tcp from any to any port = 5350
pass quick on utun inet all flags S/SA keep state
block drop out quick inet proto tcp from any to any port = 53
block drop out quick inet proto tcp from any to any port = 853
block drop out quick inet proto tcp from any to <__automatic_1> port = 443
block drop out quick inet proto tcp from any to 160.79.104.0/23 port = 443
block drop out quick inet proto udp from any to any port = 53
block drop out quick inet proto udp from any to any port = 853";
        assert!(kernel_rules_complete(rules, 21));
        assert!(!kernel_rules_complete(rules, 22));
        for rule in rules.lines() {
            assert!(!kernel_rules_complete(&rules.replace(rule, "pass all"), 21));
        }
        assert!(!kernel_rules_complete(&format!("pass out quick all\n{}", rules), 22));
    }

    #[test]
    fn incomplete_anchor_is_never_current_even_if_dns_strings_remain() {
        let rules = generate_anchor_rules(&ShieldConfig::from_home(std::env::temp_dir()));
        assert!(anchor_is_current(&rules));
        assert!(!anchor_is_current(&format!("pass out quick all\n{}", rules)));
        for marker in [
            "block drop out quick inet6",
            "proto udp from any to any port { 443",
            "block drop out quick inet proto { udp, tcp }",
            "block drop out quick inet proto tcp from any to {",
            "160.79.104.0/23",
        ] {
            let damaged = rules.lines().filter(|l| !l.contains(marker)).collect::<Vec<_>>().join("\n");
            assert!(!anchor_is_current(&damaged), "missing {marker}");
        }
    }

    #[test]
    fn generate_anchor_rules_blocks_ipv6_dns_quic_webrtc_before_utun_and_preserves_root_proxy() {
        let mut cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-pf-test"));
        cfg.expected_ip = "203.0.113.10".to_string();
        let rules = generate_anchor_rules(&cfg);
        assert!(rules.contains("pass quick on lo0 all"));
        assert!(rules.contains("port 7897"));
        assert!(rules.contains("port 17897"));
        assert!(rules.contains("pass quick on utun inet all"));
        assert!(rules.contains("pass quick on utun1024 inet all"));
        assert!(rules.contains("pass out quick inet6 from any to fe80::/10"));
        assert!(rules.contains("pass out quick inet6 from any to ff02::/16"));
        assert!(rules.contains("block drop out quick inet6 from any to any"));
        assert!(rules.contains("port { 53, 853 } user root"));
        assert!(rules.contains("port 443 user root"));
        assert!(rules.contains("203.0.113.10 port 443 user root"));
        assert!(rules.contains("443, 784, 8443, 8853, 3478, 3479, 5349, 5350, 19302:19309"));
        assert!(rules.contains("proto tcp from any to any port { 3478, 3479, 5349, 5350 }"));
        assert!(rules.contains("block drop out quick inet proto tcp from any to 160.79.104.0/23 port { 80, 443, 8443 }"));
        // Critical ordering: IPv6 and QUIC/WebRTC blocks must precede `pass quick on utun`;
        // root DoH permit precedes `utun`, while physical-NIC DoH block follows `utun` (and never blocks 1.1.1.1).
        let v6_idx = rules.find("block drop out quick inet6").expect("v6");
        let quic_idx = rules.find("block drop out quick inet proto udp").expect("quic");
        let utun_idx = rules.find("pass quick on utun inet all").expect("utun");
        let root_doh_idx = rules.find("223.5.5.5, 223.6.6.6").expect("root doh");
        let block_doh_idx = rules.find("block drop out quick inet proto tcp from any to { 223.5.5.5").expect("block doh");
        assert!(v6_idx < utun_idx && quic_idx < utun_idx && root_doh_idx < utun_idx && utun_idx < block_doh_idx);
        assert!(!rules[block_doh_idx..].contains("1.1.1.1"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn generated_anchor_rules_pass_real_macos_pfctl_syntax_check() {
        let mut cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-pf-syntax"));
        cfg.expected_ip = "203.0.113.10".to_string();
        let rules = generate_anchor_rules(&cfg);
        assert!(syntax_check_anchor_rules(&rules, false).is_ok());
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
