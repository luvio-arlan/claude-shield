use crate::{
    config, control, service,
    win::{success, wide, LocalMemory},
};
use claude_shield_fw::protocol::*;
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::{
        ffi::OsStringExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::PathBuf,
    ptr::null_mut,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{
        GetTokenInformation, IsWellKnownSid, TokenElevation, TokenUser, WinLocalSystemSid,
        TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER,
    },
    Storage::FileSystem::*,
    System::{
        Pipes::*,
        Threading::{
            OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
};

const POLL: Duration = Duration::from_millis(20);
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const READ_TIMEOUT: Duration = Duration::from_millis(2500);
const DRAIN_TIMEOUT: Duration = Duration::from_millis(1200);

fn authorize_mutation(handle: HANDLE) -> Result<(), String> {
    let mut pid = 0u32;
    if unsafe { GetNamedPipeClientProcessId(handle, &mut pid) } == 0 || pid == 0 {
        return Err("无法验证防火墙调用方身份".into());
    }
    let proc = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if proc.is_null() {
        return Err("无法核验防火墙调用方权限".into());
    }
    let authorized = unsafe {
        let mut elevated = false;
        let mut token = null_mut();
        if OpenProcessToken(proc, TOKEN_QUERY, &mut token) != 0 {
            let mut elev = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut used = 0u32;
            if GetTokenInformation(
                token,
                TokenElevation,
                (&raw mut elev).cast(),
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut used,
            ) != 0
                && elev.TokenIsElevated != 0
            {
                elevated = true;
            } else {
                let mut size = 0u32;
                GetTokenInformation(token, TokenUser, null_mut(), 0, &mut size);
                let mut buf = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
                if size as usize >= size_of::<TOKEN_USER>()
                    && GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), size, &mut size)
                        != 0
                {
                    let sid = (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid;
                    elevated = IsWellKnownSid(sid, WinLocalSystemSid) != 0;
                }
            }
            CloseHandle(token);
        }
        let trusted_binary = if elevated {
            true
        } else {
            let mut img = vec![0u16; 1024];
            let mut len = img.len() as u32;
            if QueryFullProcessImageNameW(proc, 0, img.as_mut_ptr(), &mut len) != 0 && len > 0 {
                let path = PathBuf::from(OsString::from_wide(&img[..len as usize]));
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                matches!(
                    name.as_str(),
                    "claude shield.exe" | "claude-shield-core.exe" | "claude-shield-fw.exe"
                ) && config::verify_program(&path).is_ok()
            } else {
                false
            }
        };
        CloseHandle(proc);
        trusted_binary
    };
    if authorized {
        Ok(())
    } else {
        Err("仅允许管理员或已安装的 Claude Shield 程序修改防火墙规则".into())
    }
}

fn frame(
    file: &mut File,
    cap: usize,
    stop: &AtomicBool,
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let start = Instant::now();
    let mut data = Vec::new();
    let mut buf = [0; 4096];
    while start.elapsed() < timeout && !stop.load(Ordering::Acquire) {
        let mut available = 0;
        unsafe {
            success(PeekNamedPipe(
                file.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                &mut available,
                null_mut(),
            ))?;
        }
        if available == 0 {
            thread::sleep(POLL);
            continue;
        }
        let len = buf.len().min(available as usize);
        let n = file.read(&mut buf[..len]).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("管道已关闭".into());
        }
        if data.len() + n > cap {
            return Err("管道消息超过大小限制".into());
        }
        if let Some(end) = buf[..n].iter().position(|&b| b == b'\n') {
            if end + 1 != n {
                return Err("每次连接仅接受一条请求".into());
            }
            data.extend_from_slice(&buf[..end]);
            return Ok(data);
        }
        data.extend_from_slice(&buf[..n]);
    }
    Err("管道读取超时或服务已停止".into())
}
fn send(file: &mut File, value: &impl serde::Serialize, cap: usize) -> Result<(), String> {
    let mut bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    if bytes.len() > cap {
        return Err("管道消息超过大小限制".into());
    }
    let start = Instant::now();
    let mut offset = 0usize;
    while offset < bytes.len() {
        match file.write(&bytes[offset..]) {
            Ok(0) => {
                if start.elapsed() >= IO_TIMEOUT {
                    return Err("管道写入超时".into());
                }
                thread::sleep(Duration::from_millis(5));
            }
            Ok(n) => offset += n,
            Err(e) if e.raw_os_error() == Some(ERROR_NO_DATA as i32) => {
                if start.elapsed() >= IO_TIMEOUT {
                    return Err("管道写入超时".into());
                }
                thread::sleep(Duration::from_millis(5));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

pub fn client(req: &FirewallRequest) -> Result<FirewallResponse, String> {
    let start = Instant::now();
    let mut file = loop {
        match OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION)
            .open(PIPE)
        {
            Ok(file) => break file,
            Err(e)
                if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                    && start.elapsed() < IO_TIMEOUT =>
            {
                thread::sleep(POLL)
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let mut pid = 0;
    unsafe {
        success(GetNamedPipeServerProcessId(file.as_raw_handle(), &mut pid))?;
    }
    if pid == 0 || service::process_id()? != pid {
        return Err("管道并非由防火墙服务提供".into());
    }
    send(&mut file, req, INPUT_LIMIT)?;
    let data = frame(
        &mut file,
        OUTPUT_LIMIT,
        &AtomicBool::new(false),
        Duration::from_secs(30),
    )?;
    serde_json::from_slice(&data).map_err(|e| e.to_string())
}

pub fn serve(
    stop: &AtomicBool,
    ready: impl FnOnce() -> Result<(), String>,
    mut on_idle: impl FnMut(),
) -> Result<(), String> {
    let sec = LocalMemory::descriptor("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)")?;
    let handle = unsafe {
        CreateNamedPipeW(
            wide(PIPE).as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            OUTPUT_LIMIT as u32,
            INPUT_LIMIT as u32,
            1000,
            &sec.attributes(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let mut file = unsafe { File::from_raw_handle(handle) };
    ready()?;
    while !stop.load(Ordering::Acquire) {
        if unsafe { ConnectNamedPipe(handle, null_mut()) } == 0 {
            match unsafe { GetLastError() } {
                ERROR_PIPE_LISTENING => {
                    on_idle();
                    thread::sleep(POLL);
                    continue;
                }
                ERROR_PIPE_CONNECTED => (),
                ERROR_NO_DATA => {
                    unsafe {
                        DisconnectNamedPipe(handle);
                    }
                    continue;
                }
                code => return Err(std::io::Error::from_raw_os_error(code as i32).to_string()),
            }
        }
        let response = frame(&mut file, INPUT_LIMIT, stop, READ_TIMEOUT)
            .and_then(|data| FirewallRequest::decode(&data))
            .and_then(|req| {
                if req.cmd != "status" {
                    authorize_mutation(handle)?;
                }
                Ok(control::run(req))
            })
            .unwrap_or_else(control::error);
        if send(&mut file, &response, OUTPUT_LIMIT).is_ok() {
            // DisconnectNamedPipe discards unread output. Wait briefly for the peer to
            // consume its newline and close, without a blocking FlushFileBuffers.
            let start = Instant::now();
            while !stop.load(Ordering::Acquire)
                && start.elapsed() < DRAIN_TIMEOUT
                && unsafe {
                    PeekNamedPipe(handle, null_mut(), 0, null_mut(), null_mut(), null_mut())
                } != 0
            {
                thread::sleep(POLL);
            }
        }
        unsafe {
            DisconnectNamedPipe(handle);
        }
    }
    Ok(())
}
