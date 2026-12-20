pub use crate::platform::PfGuardStatus;
use crate::{config::ShieldConfig, platform::firewall_response::FirewallResponse};
use std::{
    io,
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
    ptr::null,
    time::Duration,
};
use windows_sys::Win32::System::{Pipes::GetNamedPipeServerProcessId, Services::*};

pub(crate) fn current_boot_session_uuid() -> String {
    let boot = super::current_boot_session_uuid();
    if boot == "win-boot-unknown" {
        String::new()
    } else {
        boot
    }
}
const PIPE: &str = r"\\.\pipe\claude-shield-fw";
const ANCHOR: &str = "com.local.claude.shield.wfp";
const STATUS_CACHE_TTL: Duration = Duration::from_secs(5);

fn status_cache() -> &'static std::sync::Mutex<Option<(std::time::Instant, PfGuardStatus)>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<(std::time::Instant, PfGuardStatus)>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

fn invalidate_status_cache() {
    if let Ok(mut guard) = status_cache().lock() {
        *guard = None;
    }
}

struct Service(SC_HANDLE);
impl Drop for Service {
    fn drop(&mut self) {
        unsafe {
            CloseServiceHandle(self.0);
        }
    }
}
impl Service {
    fn new(handle: SC_HANDLE) -> io::Result<Self> {
        if handle.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(handle))
        }
    }
}
fn service_pid() -> io::Result<u32> {
    let name: Vec<_> = "ClaudeShieldFirewall\0".encode_utf16().collect();
    unsafe {
        let manager = Service::new(OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT))?;
        let service = Service::new(OpenServiceW(manager.0, name.as_ptr(), SERVICE_QUERY_STATUS))?;
        let mut status = SERVICE_STATUS_PROCESS::default();
        let mut used = 0;
        if QueryServiceStatusEx(
            service.0,
            SC_STATUS_PROCESS_INFO,
            (&raw mut status).cast(),
            size_of_val(&status) as u32,
            &mut used,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(status.dwProcessId)
    }
}

fn service_installed() -> bool {
    const ERROR_SERVICE_DOES_NOT_EXIST: i32 = 1060;
    let name: Vec<_> = "ClaudeShieldFirewall\0".encode_utf16().collect();
    unsafe {
        let Ok(manager) = Service::new(OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT)) else {
            return true;
        };
        match Service::new(OpenServiceW(manager.0, name.as_ptr(), SERVICE_QUERY_STATUS)) {
            Ok(_) => true,
            Err(e) => e.raw_os_error() != Some(ERROR_SERVICE_DOES_NOT_EXIST),
        }
    }
}

pub fn discover_proxy_app_paths(home: &Path) -> Vec<String> {
    if !crate::platform::is_real_home_path(home) {
        return Vec::new();
    }
    let mut paths = Vec::new();
    let roots: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect();
    for root in &roots {
        for rel in [
            r"Clearpath\clearpath.exe",
            r"Clearpath\clearpath-helper.exe",
            r"Clearpath\resources\mihomo.exe",
            r"Clash Verge\verge-mihomo.exe",
            r"Clash Verge\verge-mihomo-alpha.exe",
            r"Clash Verge\resources\verge-mihomo.exe",
            r"Clash Verge\resources\verge-mihomo-alpha.exe",
            r"Clash Verge\clash-verge.exe",
            r"Clash Nyanpasu\clash-nyanpasu.exe",
            r"Clash Nyanpasu\mihomo.exe",
            r"Mihomo Party\mihomo-party.exe",
            r"Mihomo Party\resources\mihomo.exe",
            r"Mihomo Party\resources\sidecar\mihomo.exe",
            r"FlClash\FlClashCore.exe",
            r"FlClash\FlClash.exe",
            r"Hiddify\Hiddify.exe",
            r"Hiddify\hiddify.exe",
            r"v2rayN\v2rayN.exe",
            r"v2rayN\bin\sing_box\sing-box.exe",
            r"v2rayN\bin\xray\xray.exe",
        ] {
            let p = root.join(rel);
            if p.is_file() {
                let path = p.to_string_lossy().into_owned();
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
    }
    paths
}
fn request(cmd: &str, cfg: Option<&ShieldConfig>) -> Result<PfGuardStatus, String> {
    if cfg.is_some_and(|c| !crate::aegis_install::is_real_home(c)) {
        return Err("临时配置不能修改系统防火墙".into());
    }
    let mut pipe = super::pipe::Pipe::connect(PIPE, Duration::from_secs(5))
        .map_err(|e| format!("无法连接系统防火墙服务：{e}"))?;
    let mut pid = 0;
    if unsafe { GetNamedPipeServerProcessId(pipe.file.as_raw_handle(), &mut pid) } == 0
        || pid == 0
        || pid != service_pid().map_err(|e| format!("无法确认防火墙服务：{e}"))?
    {
        return Err("管道并非由防火墙服务提供".into());
    }
    let req = serde_json::json!({"cmd":cmd, "expected_ip":cfg.map(|c| &c.expected_ip), "proxy_port":cfg.map(|c| c.proxy_port), "gate_port":cfg.map(|c| c.gate_port), "proxy_app_paths":cfg.map(|c|discover_proxy_app_paths(&c.home_dir)).unwrap_or_default()});
    let reply: FirewallResponse = pipe.json(&req, 16 * 1024, 256 * 1024)?;
    reply.validate(&current_boot_session_uuid())
}
pub fn pf_guard_status() -> PfGuardStatus {
    if let Ok(guard) = status_cache().lock() {
        if let Some((at, ref st)) = *guard {
            if at.elapsed() < STATUS_CACHE_TTL {
                return st.clone();
            }
        }
    }
    let st = request("status", None).unwrap_or_else(|note| PfGuardStatus {
        anchor_name: ANCHOR.into(),
        launch_daemon_installed: service_installed(),
        note,
        ..Default::default()
    });
    if let Ok(mut guard) = status_cache().lock() {
        *guard = Some((std::time::Instant::now(), st.clone()));
    }
    st
}
pub fn is_pf_kernel_verified() -> bool {
    pf_guard_status().kernel_verified
}
pub fn generate_anchor_rules(_: &ShieldConfig) -> String {
    pf_guard_status().loaded_rules
}
fn enable(cmd: &str, cfg: &ShieldConfig) -> Result<String, String> {
    invalidate_status_cache();
    let status = request(cmd, Some(cfg))?;
    if let Ok(mut guard) = status_cache().lock() {
        *guard = Some((std::time::Instant::now(), status.clone()));
    }
    if status.active {
        Ok(status.note)
    } else {
        Err(status.note)
    }
}
pub fn enable_pf_guard(cfg: &ShieldConfig) -> Result<String, String> {
    enable("enable", cfg)
}
pub fn boot_reload_pf_guard(cfg: &ShieldConfig) -> Result<String, String> {
    enable("reload", cfg)
}
pub fn disable_pf_guard() -> Result<String, String> {
    invalidate_status_cache();
    let status = request("disable", None)?;
    if let Ok(mut guard) = status_cache().lock() {
        *guard = Some((std::time::Instant::now(), status.clone()));
    }
    if status.active
        || status.active_rules_count != 0
        || status.pf_conf_hooked
        || status.anchor_file_exists
    {
        return Err("防火墙规则未完全还原".into());
    }
    Ok(status.note)
}

pub(super) fn disable_installed_service() -> Result<(), String> {
    match service_pid() {
        Err(e)
            if e.raw_os_error()
                == Some(windows_sys::Win32::Foundation::ERROR_SERVICE_DOES_NOT_EXIST as i32) =>
        {
            Ok(())
        }
        Err(e) => Err(format!("无法确认防火墙服务状态：{e}")),
        Ok(0) => Ok(()),
        Ok(_) => disable_pf_guard().map(|_| ()),
    }
}
