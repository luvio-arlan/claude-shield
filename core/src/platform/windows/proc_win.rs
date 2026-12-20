use crate::proc_audit::ClaudeProcessInspection;
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::SYNCHRONIZE,
    System::{Diagnostics::ToolHelp::*, Threading::*},
    UI::Shell::CommandLineToArgvW,
};

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn process(pid: u32, rights: u32) -> Option<Handle> {
    let h = unsafe { OpenProcess(rights | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    (!h.is_null()).then(|| Handle(h))
}
/// Returns `Ok(Handle)` if opened, `Err(true)` when the process already exited (`ERROR_INVALID_PARAMETER`),
/// or `Err(false)` when access was denied (live privileged/other-user process -> fail-closed).
fn open_process_checked(pid: u32, rights: u32) -> Result<Handle, bool> {
    let h = unsafe { OpenProcess(rights | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if !h.is_null() {
        Ok(Handle(h))
    } else {
        Err(unsafe { GetLastError() == ERROR_INVALID_PARAMETER })
    }
}
fn process_is_still_active(h: &Handle) -> bool {
    let mut code = 0u32;
    if unsafe { GetExitCodeProcess(h.0, &mut code) } == 0 {
        return true;
    }
    code == STILL_ACTIVE as u32
}
fn image(h: &Handle) -> Option<PathBuf> {
    let mut buf = vec![0; 32768];
    let mut len = buf.len() as u32;
    if unsafe { QueryFullProcessImageNameW(h.0, 0, buf.as_mut_ptr(), &mut len) } == 0 {
        return None;
    }
    Some(OsString::from_wide(&buf[..len as usize]).into())
}
fn processes(mut visit: impl FnMut(&PROCESSENTRY32W)) -> bool {
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if raw == INVALID_HANDLE_VALUE {
        return false;
    }
    let h = Handle(raw);
    let mut e = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut ok = unsafe { Process32FirstW(h.0, &mut e) };
    while ok != 0 {
        visit(&e);
        ok = unsafe { Process32NextW(h.0, &mut e) };
    }
    unsafe { GetLastError() == ERROR_NO_MORE_FILES }
}
pub fn parent_pid() -> Option<u32> {
    parent_pid_of(std::process::id())
}
pub fn parent_pid_of(pid: u32) -> Option<u32> {
    let mut parent = None;
    processes(|e| {
        if e.th32ProcessID == pid {
            parent = Some(e.th32ParentProcessID)
        }
    });
    parent
}
pub fn process_parent_map() -> std::collections::HashMap<u32, u32> {
    let mut map = std::collections::HashMap::with_capacity(256);
    processes(|e| {
        map.insert(e.th32ProcessID, e.th32ParentProcessID);
    });
    map
}
pub fn exec_path_of(pid: u32) -> Option<String> {
    Some(image(&process(pid, 0)?)?.to_string_lossy().into_owned())
}
pub fn argv_of(pid: u32) -> Option<Vec<String>> {
    arguments(&process(pid, 0)?)
}
pub fn env_lookup_first(pid: u32, keys: &[&str]) -> Option<Option<(usize, String)>> {
    let envp = environment(pid)?;
    for (idx, key) in keys.iter().enumerate() {
        if let Some(val) = crate::usage_guard::env_value(&envp, key)
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            return Some(Some((idx, val.to_owned())));
        }
    }
    Some(None)
}
fn named(p: &Path, name: &str) -> bool {
    p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))
}
pub fn is_aegis(pid: u32) -> bool {
    process(pid, 0)
        .and_then(|p| image(&p))
        .is_some_and(|p| named(&p, "aegis.exe"))
}
pub fn stop_aegis(pid: u32) -> bool {
    process(pid, PROCESS_TERMINATE | SYNCHRONIZE).is_some_and(|p| {
        image(&p).is_some_and(|path| named(&path, "aegis.exe"))
            && unsafe { TerminateProcess(p.0, 1) } != 0
            && unsafe { WaitForSingleObject(p.0, 2000) == WAIT_OBJECT_0 }
    })
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQueryInformationProcess(
        h: HANDLE,
        class: u32,
        buf: *mut std::ffi::c_void,
        len: u32,
        used: *mut u32,
    ) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn ReadProcessMemory(
        h: HANDLE,
        base: *const std::ffi::c_void,
        buf: *mut std::ffi::c_void,
        size: usize,
        read: *mut usize,
    ) -> i32;
}
#[repr(C)]
struct ProcessBasicInfo {
    exit_status: i32,
    peb_base_address: usize,
    affinity_mask: usize,
    base_priority: i32,
    unique_process_id: usize,
    inherited_from_unique_process_id: usize,
}
fn read_remote_usize(h: &Handle, addr: usize) -> Option<usize> {
    if addr == 0 {
        return None;
    }
    let mut val = 0usize;
    let mut read = 0usize;
    let ok = unsafe {
        ReadProcessMemory(
            h.0,
            addr as *const std::ffi::c_void,
            (&mut val as *mut usize).cast(),
            size_of::<usize>(),
            &mut read,
        )
    };
    (ok != 0 && read == size_of::<usize>()).then_some(val)
}
/// Read a same-user 64-bit process's PEB -> RTL_USER_PROCESS_PARAMETERS -> Environment block.
#[cfg(target_pointer_width = "64")]
fn environment(pid: u32) -> Option<Vec<String>> {
    const PEB_PROCESS_PARAMETERS_OFFSET: usize = 0x20;
    const PARAMS_ENVIRONMENT_OFFSET: usize = 0x80;
    const PARAMS_ENVIRONMENT_SIZE_OFFSET: usize = 0x3F0;
    const MAX_ENV_BYTES: usize = 256 * 1024;
    let h = process(pid, PROCESS_VM_READ)?;
    let mut pbi = ProcessBasicInfo {
        exit_status: 0,
        peb_base_address: 0,
        affinity_mask: 0,
        base_priority: 0,
        unique_process_id: 0,
        inherited_from_unique_process_id: 0,
    };
    let mut used = 0u32;
    let status = unsafe {
        NtQueryInformationProcess(
            h.0,
            0,
            (&mut pbi as *mut ProcessBasicInfo).cast(),
            size_of::<ProcessBasicInfo>() as u32,
            &mut used,
        )
    };
    if status < 0 || pbi.peb_base_address == 0 {
        return None;
    }
    let params = read_remote_usize(&h, pbi.peb_base_address.checked_add(PEB_PROCESS_PARAMETERS_OFFSET)?)?;
    let env_ptr = read_remote_usize(&h, params.checked_add(PARAMS_ENVIRONMENT_OFFSET)?)?;
    if env_ptr == 0 {
        return None;
    }
    let env_bytes = read_remote_usize(&h, params.checked_add(PARAMS_ENVIRONMENT_SIZE_OFFSET)?)
        .filter(|&sz| (2..=MAX_ENV_BYTES).contains(&sz))
        .unwrap_or(64 * 1024);
    let mut wide = vec![0u16; env_bytes / 2];
    let mut read = 0usize;
    let ok = unsafe {
        ReadProcessMemory(
            h.0,
            env_ptr as *const std::ffi::c_void,
            wide.as_mut_ptr().cast(),
            wide.len() * 2,
            &mut read,
        )
    };
    if ok != 0 && read >= 2 {
        wide.truncate(read / 2);
        return wide.windows(2).any(|w| w == [0, 0]).then(|| crate::proc_audit::parse_win_env_block(&wide));
    }
    // Fallback chunked read clamped to 4 KiB page boundaries so unaligned env_ptr never fails on adjacent unmapped pages.
    let mut chunked: Vec<u16> = Vec::new();
    let mut addr = env_ptr;
    for _ in 0..32usize {
        let mut buf = [0u16; 2048];
        let mut n = 0usize;
        let to_read = (4096 - (addr & 0xfff)).min(4096);
        let res = unsafe {
            ReadProcessMemory(h.0, addr as *const std::ffi::c_void, buf.as_mut_ptr().cast(), to_read, &mut n)
        };
        if res == 0 || n < 2 {
            break;
        }
        let words = n / 2;
        chunked.extend_from_slice(&buf[..words]);
        if chunked.windows(2).any(|w| w == [0, 0]) {
            return Some(crate::proc_audit::parse_win_env_block(&chunked));
        }
        addr = addr.checked_add(words * 2)?;
    }
    None
}
#[cfg(not(target_pointer_width = "64"))]
fn environment(_pid: u32) -> Option<Vec<String>> {
    None
}
fn arguments(h: &Handle) -> Option<Vec<String>> {
    let mut used = 0;
    unsafe { NtQueryInformationProcess(h.0, 60, null_mut(), 0, &mut used) };
    if !(16..=131072).contains(&used) {
        return None;
    }
    let mut data = vec![0usize; (used as usize).div_ceil(size_of::<usize>())];
    if unsafe { NtQueryInformationProcess(h.0, 60, data.as_mut_ptr().cast(), used, &mut used) } < 0
    {
        return None;
    }
    let s = unsafe { &*data.as_ptr().cast::<UNICODE_STRING>() };
    let start = (s.Buffer as usize).checked_sub(data.as_ptr() as usize)?;
    if !start.is_multiple_of(2)
        || !s.Length.is_multiple_of(2)
        || start + usize::from(s.Length) > std::mem::size_of_val(data.as_slice())
    {
        return None;
    }
    let mut line =
        unsafe { std::slice::from_raw_parts(s.Buffer, usize::from(s.Length) / 2) }.to_vec();
    line.push(0);
    let mut count = 0;
    let argv = unsafe { CommandLineToArgvW(line.as_ptr(), &mut count) };
    if argv.is_null() {
        return None;
    }
    let args = unsafe { std::slice::from_raw_parts(argv, count as usize) }
        .iter()
        .map(|&p| {
            let mut len = 0;
            unsafe {
                while *p.add(len) != 0 {
                    len += 1;
                }
                String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
            }
        })
        .collect();
    unsafe {
        LocalFree(argv.cast());
    }
    Some(args)
}
fn has_electron_desktop_siblings(path: &Path) -> bool {
    path.parent().is_some_and(|dir| {
        dir.join("resources/app.asar").is_file() || dir.join("icudtl.dat").is_file()
    })
}
fn desktop(path: Option<&Path>, args: &[String]) -> bool {
    if let Some(p) = path {
        if !named(p, "claude.exe") {
            return false;
        }
        return crate::platform::windows_contract::is_windows_desktop_process_path(
            &p.to_string_lossy(),
        ) || has_electron_desktop_siblings(p)
            || crate::platform::windows_contract::is_electron_desktop_args(args);
    }
    crate::platform::windows_contract::is_electron_desktop_args(args)
}
fn cli(path: &Path, args: &[String]) -> bool {
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let args: Vec<_> = args.iter().map(|s| s.replace('\\', "/")).collect();
    let name = if name == "shield-original-claude" {
        "claude"
    } else {
        &name
    };
    crate::guard::is_candidate_cli_comm(name)
        && crate::guard::is_genuine_claude_cli_args(name, &args)
}
pub fn inspect_claude_processes_ports(ports: &[u16]) -> ClaudeProcessInspection {
    let mut r = ClaudeProcessInspection::default();
    let complete = processes(|e| {
        let name = String::from_utf16_lossy(
            &e.szExeFile[..e
                .szExeFile
                .iter()
                .position(|&x| x == 0)
                .unwrap_or(e.szExeFile.len())],
        )
        .to_ascii_lowercase();
        if !matches!(
            name.as_str(),
            "claude.exe" | "shield-original-claude.exe" | "bun.exe" | "node.exe"
        ) {
            return;
        }
        let pid = e.th32ProcessID.to_string();
        let h = match open_process_checked(e.th32ProcessID, 0) {
            Ok(h) => {
                if !process_is_still_active(&h) {
                    return;
                }
                Some(h)
            }
            Err(true) => return,
            Err(false) => None,
        };
        let path = h.as_ref().and_then(image);
        let args = h.as_ref().and_then(arguments).unwrap_or_default();
        if desktop(path.as_deref(), &args) {
            r.desktop_pids.push(pid.clone());
            if args.iter().any(|a| a.starts_with("--type=")) {
                return;
            }
            r.desktop_pid = Some(pid);
            let envp = environment(e.th32ProcessID);
            let env_proxy_ok = envp
                .as_ref()
                .map(|e| !e.is_empty() && crate::proc_audit::audit_proxy_env_entries_ports(e, ports).is_ok())
                .unwrap_or(false);
            let no_proxy_safe = envp
                .as_ref()
                .map(|e| !e.is_empty() && !crate::proc_audit::has_dangerous_no_proxy_env(e))
                .unwrap_or(false);
            r.desktop_proxy_bound &= ports
                .iter()
                .any(|p| args.contains(&format!("--proxy-server=http://127.0.0.1:{p}")))
                && env_proxy_ok;
            r.desktop_bypass_locked &= args
                .iter()
                .any(|a| a == "--proxy-bypass-list=localhost;127.0.0.1;[::1]")
                && no_proxy_safe;
            r.desktop_quic_disabled &= args.iter().any(|a| a == "--disable-quic");
            r.desktop_webrtc_locked &= args
                .iter()
                .any(|a| a == "--force-webrtc-ip-handling-policy=disable_non_proxied_udp");
        } else if matches!(name.as_str(), "claude.exe" | "shield-original-claude.exe")
            || path.as_deref().is_some_and(|p| cli(p, &args))
        {
            match environment(e.th32ProcessID) {
                Some(envp) => {
                    if crate::proc_audit::is_custom_gateway_cli_env(&envp) {
                        return;
                    }
                    r.active_cli_pids.push(pid.clone());
                    if crate::usage_guard::is_subscription_headless(&args, &envp) {
                        r.headless_cli_pids.push(pid.clone());
                    }
                    if let Err(reason) = crate::proc_audit::audit_proxy_env_entries_ports(&envp, ports) {
                        r.unprotected_cli_pids.push(pid.clone());
                        r.unprotected_cli_details
                            .push(format!("进程 {pid}：{reason}"));
                    }
                }
                None => {
                    if h.as_ref().is_some_and(|handle| !process_is_still_active(handle)) {
                        return;
                    }
                    r.active_cli_pids.push(pid.clone());
                    r.unprotected_cli_pids.push(pid.clone());
                    r.unprotected_cli_details
                        .push(format!("进程 {pid}：无法独立核实代理环境"));
                }
            }
        }
    });
    if !complete || (!r.desktop_pids.is_empty() && r.desktop_pid.is_none()) {
        r.desktop_proxy_bound = false;
        r.desktop_bypass_locked = false;
        r.desktop_quic_disabled = false;
        r.desktop_webrtc_locked = false;
    }
    r
}
pub fn inspect_claude_processes(port: u16) -> ClaudeProcessInspection {
    inspect_claude_processes_ports(&[port])
}
pub fn find_all_claude_desktop_bundle_pids() -> Vec<String> {
    inspect_claude_processes_ports(&[]).desktop_pids
}
pub fn kill_pids(pids: &[String]) -> usize {
    let handles: Vec<Handle> = pids
        .iter()
        .filter_map(|s| s.parse::<u32>().ok())
        .filter(|&pid| pid > 4 && pid != std::process::id())
        .filter_map(|pid| {
            let h = process(pid, PROCESS_TERMINATE | SYNCHRONIZE)?;
            let args = arguments(&h).unwrap_or_default();
            let p = image(&h)?;
            if (desktop(Some(&p), &args) || cli(&p, &args))
                && unsafe { TerminateProcess(h.0, 1) } != 0
            {
                Some(h)
            } else {
                None
            }
        })
        .collect();
    for h in &handles {
        unsafe {
            WaitForSingleObject(h.0, 2000);
        }
    }
    handles.len()
}
