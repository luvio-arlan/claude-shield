use crate::config::ShieldConfig;
pub use crate::pf_rules::generate_anchor_rules;
use crate::pf_rules::{
    acquire_pf_enable_token, anchor_content_hash, extract_anchor_ipv6_upstreams,
    generate_anchor_rules_with_v6, has_pf_conf_anchor_block, insert_pf_conf_anchor_block,
    load_ipv6_upstreams, release_pf_enable_token, remove_pf_conf_anchor_block,
    syntax_check_anchor_rules, write_atomic_root_file, ANTHROPIC_DIRECT_IPV4_CIDR,
    BEGIN_MARKER, DOH_IPV4_LIST, DOH_TABLE,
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
    mtimes: [Option<SystemTime>; 5],
    cached_at: Instant,
    status: PfGuardStatus,
}

fn pf_status_cache() -> &'static Mutex<Option<CachedPfStatus>> {
    static CACHE: OnceLock<Mutex<Option<CachedPfStatus>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn current_pf_mtimes() -> [Option<SystemTime>; 5] {
    [
        fs::metadata(PF_ANCHOR_PATH).and_then(|m| m.modified()).ok(),
        fs::metadata(PF_CONF_PATH).and_then(|m| m.modified()).ok(),
        fs::metadata(PF_RECEIPT_PATH).and_then(|m| m.modified()).ok(),
        fs::symlink_metadata(PF_HELPER_PATH).and_then(|m| m.modified()).ok(),
        fs::metadata(PF_DAEMON_PLIST).and_then(|m| m.modified()).ok(),
    ]
}

fn invalidate_pf_cache() {
    if let Ok(mut g) = pf_status_cache().lock() {
        *g = None;
    }
}

/// Read the main ruleset before touching a potentially absent anchor (requires root).
fn query_pf_mount() -> Option<(bool, bool)> {
    let info = Command::new("/sbin/pfctl").args(["-s", "info"]).output().ok()?;
    if !info.status.success() {
        return None;
    }
    let info_text = String::from_utf8_lossy(&info.stdout);
    let pf_enabled = info_text
        .lines()
        .any(|line| line.trim().starts_with("Status:") && line.contains("Enabled"));

    let main_rules = Command::new("/sbin/pfctl").args(["-sr"]).output().ok()?;
    if !main_rules.status.success() { return None; }
    let anchor = format!("anchor \"{PF_ANCHOR_NAME}\"");
    let anchor_mounted = String::from_utf8_lossy(&main_rules.stdout)
        .lines()
        .any(|l| l.trim_start().starts_with(&anchor));

    Some((pf_enabled, anchor_mounted))
}

fn query_live_kernel_pf() -> Option<(bool, bool, usize, String)> {
    let (pf_enabled, anchor_mounted) = query_pf_mount()?;
    let rules_out = Command::new("/sbin/pfctl")
        .args(["-a", PF_ANCHOR_NAME, "-sr"])
        .output()
        .ok()?;
    if !rules_out.status.success() {
        return None;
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
    let boot_session_uuid = current_boot_session_uuid();
    if boot_session_uuid.is_empty() {
        return Err("无法读取本次开机标识，未生成防火墙验证记录".into());
    }
    let receipt = PfKernelReceipt {
        boot_session_uuid,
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

fn catchall_pass(line: &str) -> bool {
    // pfctl may append flags and state options to an unconditional quick pass.
    ["pass out quick all", "pass quick all", "pass out quick inet all",
     "pass quick inet all", "pass out quick inet6 all", "pass quick inet6 all"]
        .iter().any(|prefix| line.strip_prefix(prefix).is_some_and(|s| s.is_empty() || s.starts_with(' ')))
}

fn anchor_is_current(content: &str) -> bool {
    let Some((before, after)) = content.split_once("\npass quick on utun inet all\n") else { return false };
    if content.lines().any(|l| catchall_pass(l.trim())) { return false; }
    let has_v6 = before.lines().any(|l| l.trim() == "block drop out quick inet6 from any to any");
    let has_udp = before.lines().any(|l| {
        l.trim() == "block drop out quick inet proto udp from any to any port { 443, 784, 8443, 8853, 3478, 3479, 5349, 5350, 19302:19309 }"
    });
    let has_tcp = before.lines().any(|l| {
        l.trim() == "block drop out quick inet proto tcp from any to any port { 3478, 3479, 5349, 5350 }"
    });
    let direct = format!("block drop out quick inet proto tcp from any to {ANTHROPIC_DIRECT_IPV4_CIDR} port {{ 80, 443, 8443 }}");
    let table = format!("table <{DOH_TABLE}> const {{ {DOH_IPV4_LIST} }}");
    let doh_allow = format!("pass out quick inet proto tcp from any to <{DOH_TABLE}> port 443 user root");
    let doh_block = format!("block drop out quick inet proto tcp from any to <{DOH_TABLE}> port 443");
    has_v6
        && has_udp
        && has_tcp
        && before.lines().any(|l| l.trim() == table)
        && before.lines().any(|l| l.trim() == doh_allow)
        && after.lines().any(|l| l.trim() == direct)
        && after.lines().any(|l| l.trim() == "block drop out quick inet proto { udp, tcp } from any to any port { 53, 853 }")
        && after.lines().any(|l| l.trim() == doh_block)
}

// Compare whole rules: a user-qualified block or an unrelated table is not equivalent.
fn kernel_rules_complete(loaded: &str, count: usize) -> bool {
    let lines: Vec<_> = loaded.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.len() != count { return false; }
    let Some(tun) = lines.iter().position(|l| l.starts_with("pass quick on utun ")) else { return false };
    let (before, after) = lines.split_at(tun);
    if lines.iter().any(|l| catchall_pass(l)) {
        return false;
    }
    let covers = |rules: &[&str], proto: &str, dest: &str, ports: &[&str]| {
        ports.iter().all(|port| {
            let rule = format!("block drop out quick inet proto {proto} from any to {dest} port {port}");
            rules.contains(&rule.as_str())
        })
    };
    before.contains(&"block drop out quick inet6 all")
        && covers(before, "udp", "any", &["= 443", "= 784", "= 8443", "= 8853", "= 3478", "= 3479", "= 5349", "= 5350", "19302:19309"])
        && covers(before, "tcp", "any", &["= 3478", "= 3479", "= 5349", "= 5350"])
        && covers(after, "tcp", "any", &["= 53", "= 853"])
        && covers(after, "udp", "any", &["= 53", "= 853"])
        && covers(after, "tcp", &format!("<{DOH_TABLE}>"), &["= 443"])
        && covers(after, "tcp", ANTHROPIC_DIRECT_IPV4_CIDR, &["= 80", "= 443", "= 8443"])
}

fn doh_table_complete(entries: &str) -> bool {
    use std::collections::BTreeSet;
    let expected: BTreeSet<_> = DOH_IPV4_LIST.split(", ").collect();
    let actual: BTreeSet<_> = entries.split_whitespace()
        .map(|s| s.strip_suffix("/32").unwrap_or(s)).collect();
    actual == expected
}

// Only a root process can issue a receipt. Check the actual addresses as well as the
// table reference before writing it, both on activation and on live status refresh.
fn verify_live_rules(enabled: bool, mounted: bool, loaded: &str, count: usize) -> Result<(), String> {
    if !enabled { return Err("系统防火墙未开启".into()); }
    if !mounted { return Err("主规则集未挂载防护锚点".into()); }
    if !kernel_rules_complete(loaded, count) {
        return Err(format!("已加载 {count} 条规则，但必要的阻断规则缺失或顺序异常"));
    }
    let out = Command::new("/sbin/pfctl")
        .args(["-a", PF_ANCHOR_NAME, "-t", DOH_TABLE, "-T", "show"])
        .output().map_err(|e| format!("读取 DoH 地址表失败：{e}"))?;
    if !out.status.success() || !doh_table_complete(&String::from_utf8_lossy(&out.stdout)) {
        return Err("无法确认 DoH 地址表完整生效".into());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn helper_matches_bundle() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let core = exe.with_file_name("claude-shield-core");
    // The desktop FFI runs inside ClaudeShield. A CLI may run from a symlink.
    let Ok(meta) = fs::symlink_metadata(PF_HELPER_PATH) else { return false };
    if !meta.is_file() || meta.uid() != 0 || meta.mode() & 0o022 != 0 { return false; }
    let Ok(source) = fs::metadata(&core) else { return false };
    if meta.len() != source.len() || meta.len() == 0 { return false; }
    matches!((fs::read(core), fs::read(PF_HELPER_PATH)), (Ok(a), Ok(b)) if a == b)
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
            let kernel_verified = configured && rules_current
                && verify_live_rules(pf_enabled, anchor_mounted, &loaded_rules, count).is_ok();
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

    #[cfg(target_os = "macos")]
    if configured && (!launch_daemon_installed || !helper_matches_bundle()) {
        return make_status(anchor_file_exists, pf_conf_hooked, launch_daemon_installed, false, 0,
            String::new(), None, "防火墙助手缺失或与当前版本不一致，请重新激活以同步助手".into());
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
        let note = if rules_current {
            "本次开机尚未验证防火墙规则，请重新激活"
        } else {
            "防火墙规则已过期或不完整，请重新激活以更新规则"
        };
        return make_status(anchor_file_exists, pf_conf_hooked, launch_daemon_installed, false, 0, String::new(), None, note.into());
    }

    make_status(anchor_file_exists, pf_conf_hooked, launch_daemon_installed, false, 0, String::new(), None, "尚未开启系统级防泄露（建议开启，从系统底层阻断 IPv6、DNS 与 QUIC 旁路）".to_string())
}

fn load_pf_rules(reload_main: bool) -> Result<(), String> {
    let mut cmd = Command::new("/sbin/pfctl");
    if reload_main {
        cmd.args(["-f", PF_CONF_PATH]);
    } else {
        cmd.args(["-a", PF_ANCHOR_NAME, "-f", PF_ANCHOR_PATH]);
    }
    let out = cmd.output().map_err(|e| format!("调用 pfctl 失败：{e}"))?;
    if !out.status.success() {
        return Err(format!("防火墙规则加载失败：{}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

fn enable_and_verify_kernel_pf(anchor_content: &str, reload_main_conf: bool, pre_enabled: bool) -> Result<usize, (String, bool)> {
    load_pf_rules(reload_main_conf).map_err(|e| (e, false))?;

    // Use Apple's reference-counted `-E` enable model; re-acquire if pf was disabled externally.
    let acquired_new_token = acquire_pf_enable_token(pre_enabled).map_err(|e| (e, false))?;

    let Some((pf_enabled, anchor_mounted, count, loaded_rules)) = query_live_kernel_pf() else {
        return Err(("无法读取 macOS 系统防火墙实时状态（需要管理员权限）".to_string(), acquired_new_token));
    };
    verify_live_rules(pf_enabled, anchor_mounted, &loaded_rules, count)
        .map_err(|e| (format!("防火墙校验未通过，{e}"), acquired_new_token))?;
    write_kernel_receipt(anchor_content, pf_enabled, count, &loaded_rules)
        .map_err(|e| (e, acquired_new_token))?;
    invalidate_pf_cache();
    Ok(count)
}

fn restore_anchor(previous: Option<&str>) -> Result<(), String> {
    match previous {
        Some(old) => write_atomic_root_file(PF_ANCHOR_PATH, old.as_bytes(), 0o644),
        None => fs::remove_file(PF_ANCHOR_PATH).map_err(|e| e.to_string()),
    }
}

// Both interactive activation and boot recovery must unwind the same changes.
// An anchor-only update must never reload unrelated system or third-party rules.
fn apply_pf_rules(rules: &str, previous: Option<&str>) -> Result<usize, String> {
    if !anchor_is_current(rules) { return Err("防火墙规则文件校验未通过".into()); }
    if current_boot_session_uuid().is_empty() { return Err("无法读取开机标识，未修改防火墙".into()); }
    syntax_check_anchor_rules(rules, is_root())?;
    let original = fs::read_to_string(PF_CONF_PATH)
        .map_err(|e| format!("无法读取 {PF_CONF_PATH}: {e}"))?;
    let hook_missing = !has_pf_conf_anchor_block(&original);
    let (enabled, mounted) = query_pf_mount()
        .ok_or("无法读取当前防火墙状态，未修改配置")?;
    let reload_main = hook_missing || !mounted;
    let changed = previous != Some(rules);
    if changed {
        write_atomic_root_file(PF_ANCHOR_PATH, rules.as_bytes(), 0o644)?;
    }
    if hook_missing {
        let updated = insert_pf_conf_anchor_block(&original);
        if let Err(err) = write_atomic_root_file(PF_CONF_PATH, updated.as_bytes(), 0o644) {
            if changed { restore_anchor(previous)?; }
            return Err(err);
        }
    }

    match enable_and_verify_kernel_pf(rules, reload_main, enabled) {
        Ok(count) => Ok(count),
        Err((err, acquired_new_token)) => {
            let _ = fs::remove_file(PF_RECEIPT_PATH);
            invalidate_pf_cache();
            let anchor = if changed { restore_anchor(previous) } else { Ok(()) };
            let main = if hook_missing {
                write_atomic_root_file(PF_CONF_PATH, original.as_bytes(), 0o644)
            } else { Ok(()) };
            let restored = anchor.and(main).and_then(|_| load_pf_rules(reload_main || previous.is_none()));
            if acquired_new_token { release_pf_enable_token(); }
            match restored {
                Ok(()) => Err(format!("{err}，已回滚")),
                Err(reason) => Err(format!("{err}，回滚失败：{reason}")),
            }
        }
    }
}

// The administrator prompt may run under /var/root instead of the signed-in
// account. Never silently drop an existing proxy upstream during reactivation.
fn activation_rules(cfg: &ShieldConfig, previous: Option<&str>) -> String {
    if let Some(old) = previous {
        if cfg.home_dir == Path::new("/var/root") && !cfg.config_dir.join("pf_ipv6_upstreams").exists() {
            return generate_anchor_rules_with_v6(cfg, &extract_anchor_ipv6_upstreams(old));
        }
    }
    generate_anchor_rules(cfg)
}

pub fn enable_pf_guard(cfg: &ShieldConfig) -> Result<String, String> {
    let previous = match fs::read_to_string(PF_ANCHOR_PATH) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("无法备份防火墙规则：{e}")),
    };
    let rules = activation_rules(cfg, previous.as_deref());
    let count = apply_pf_rules(&rules, previous.as_deref())?;

    if let Err(daemon_err) = install_pf_launch_daemon(cfg.proxy_port) {
        return Err(format!(
            "当前已加载 {} 条规则，但开机助手未同步，请重新激活：{}",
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
    let updated;
    let rules = if anchor_is_current(&existing) && syntax_check_anchor_rules(&existing, is_root()).is_ok() {
        &existing
    } else {
        updated = generate_anchor_rules_with_v6(cfg, &extract_anchor_ipv6_upstreams(&existing));
        &updated
    };
    let count = apply_pf_rules(rules, Some(&existing))?;
    Ok(format!("开机已恢复系统级防泄露（{} 条规则生效）", count))
}

/// Complete, verified one-click reset and restoration of macOS system firewall.
pub fn disable_pf_guard() -> Result<String, String> {
    remove_pf_launch_daemon();

    let _ = fs::remove_file(PF_RECEIPT_PATH);
    invalidate_pf_cache();
    let flush = Command::new("/sbin/pfctl")
        .args(["-a", PF_ANCHOR_NAME, "-F", "all"])
        .output().map_err(|e| format!("清理防火墙规则失败：{e}"))?;
    if !flush.status.success() {
        return Err(format!("清理防火墙规则失败：{}", String::from_utf8_lossy(&flush.stderr).trim()));
    }

    if Path::new(PF_ANCHOR_PATH).exists() {
        fs::remove_file(PF_ANCHOR_PATH)
            .map_err(|e| format!("无法删除 {}（需要管理员权限）: {}", PF_ANCHOR_PATH, e))?;
    }

    let pf_conf = fs::read_to_string(PF_CONF_PATH)
        .map_err(|e| format!("无法读取 {PF_CONF_PATH}: {e}"))?;
    if pf_conf.contains(BEGIN_MARKER) || pf_conf.contains(PF_ANCHOR_NAME) {
        let cleaned = remove_pf_conf_anchor_block(&pf_conf);
        write_atomic_root_file(PF_CONF_PATH, cleaned.as_bytes(), 0o644)?;
        load_pf_rules(true)?;
    }

    release_pf_enable_token();
    let (_, mounted, remaining, _) = query_live_kernel_pf()
        .ok_or("无法确认防火墙是否已还原，请重试")?;
    if mounted || remaining != 0 {
        return Err(format!("还原后仍检测到防护锚点或残留规则（{remaining} 条），请重试"));
    }

    Ok("已彻底清除规则并无损还原 macOS 系统防火墙配置".to_string())
}

#[cfg(test)]
#[path = "pf_guard_tests.rs"]
mod tests;
