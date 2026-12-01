use crate::commands::{err, Reply};
use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::Path};
use windows_sys::Win32::{
    Foundation::{CloseHandle, WAIT_OBJECT_0},
    System::Threading::{GetExitCodeProcess, WaitForSingleObject},
    UI::Shell::*,
};

pub fn elevated(path: &Path, parameters: &str, wait: bool) -> Reply<()> {
    let wide = |s: &OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<_>>();
    let verb = wide(OsStr::new("runas"));
    let exe = wide(path.as_os_str());
    let args = wide(OsStr::new(parameters));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: verb.as_ptr(),
        lpFile: exe.as_ptr(),
        lpParameters: args.as_ptr(),
        nShow: 1,
        ..Default::default()
    };
    // The UTF-16 buffers remain live through ShellExecuteExW. Close our process handle even on timeout.
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            return Err(err(std::io::Error::last_os_error()));
        }
        if info.hProcess.is_null() {
            return Err("未获得启动进程句柄".into());
        }
        let mut code = 0;
        let ok = !wait
            || (WaitForSingleObject(info.hProcess, 30000) == WAIT_OBJECT_0
                && GetExitCodeProcess(info.hProcess, &mut code) != 0
                && code == 0);
        CloseHandle(info.hProcess);
        if ok {
            Ok(())
        } else {
            Err("防火墙服务启动失败或超时".into())
        }
    }
}
pub fn start_firewall_service() -> Reply<()> {
    let mut folder = [0u16; 260];
    if unsafe {
        SHGetFolderPathW(
            std::ptr::null_mut(),
            CSIDL_PROGRAM_FILES as i32,
            std::ptr::null_mut(),
            0,
            folder.as_mut_ptr(),
        )
    } != 0
    {
        return Err("无法定位系统安装目录".into());
    }
    let end = folder
        .iter()
        .position(|c| *c == 0)
        .ok_or("系统安装目录无效")?;
    let path = std::path::PathBuf::from(String::from_utf16(&folder[..end]).map_err(err)?)
        .join("Claude Shield")
        .join("claude-shield-fw.exe");
    if !path.is_file() {
        return Err("未在系统安装目录找到防火墙服务，请使用安装版（Setup.exe）安装后再开启 WFP 内核防泄露。".into());
    }
    elevated(&path, "--install-service", true)
}
