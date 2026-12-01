use crate::proc_audit::ClaudeProcessInspection;
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::*,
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
    let mut parent = None;
    processes(|e| {
        if e.th32ProcessID == std::process::id() {
            parent = Some(e.th32ParentProcessID)
        }
    });
    parent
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
    process(pid, PROCESS_TERMINATE).is_some_and(|p| {
        image(&p).is_some_and(|path| named(&path, "aegis.exe"))
            && unsafe { TerminateProcess(p.0, 1) } != 0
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
fn desktop(path: &Path) -> bool {
    let s = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    named(path, "claude.exe")
        && (s.contains("/anthropicclaude/") || s.contains("/windowsapps/claude_"))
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
        let h = process(e.th32ProcessID, 0);
        let path = h.as_ref().and_then(image);
        let args = h.as_ref().and_then(arguments).unwrap_or_default();
        if path.as_deref().is_some_and(desktop) {
            r.desktop_pids.push(pid.clone());
            if args.iter().any(|a| a.starts_with("--type=")) {
                return;
            }
            r.desktop_pid = Some(pid);
            r.desktop_proxy_bound &= ports
                .iter()
                .any(|p| args.contains(&format!("--proxy-server=http://127.0.0.1:{p}")));
            r.desktop_bypass_locked &= args
                .iter()
                .any(|a| a == "--proxy-bypass-list=localhost;127.0.0.1;[::1]");
            r.desktop_quic_disabled &= args.iter().any(|a| a == "--disable-quic");
            r.desktop_webrtc_locked &= args
                .iter()
                .any(|a| a == "--force-webrtc-ip-handling-policy=disable_non_proxied_udp");
        } else if name == "claude.exe" || path.as_deref().is_some_and(|p| cli(p, &args)) {
            r.active_cli_pids.push(pid.clone());
            r.unprotected_cli_pids.push(pid.clone());
            r.unprotected_cli_details
                .push(format!("进程 {pid}：无法独立核实代理环境"));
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
    pids.iter()
        .filter_map(|s| s.parse::<u32>().ok())
        .filter(|&pid| pid > 4 && pid != std::process::id())
        .filter(|&pid| {
            process(pid, PROCESS_TERMINATE).is_some_and(|h| {
                image(&h)
                    .is_some_and(|p| desktop(&p) || cli(&p, &arguments(&h).unwrap_or_default()))
                    && unsafe { TerminateProcess(h.0, 1) } != 0
            })
        })
        .count()
}
