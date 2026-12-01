use crate::{
    control, service,
    win::{success, wide, LocalMemory},
};
use claude_shield_fw::protocol::*;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    ptr::null_mut,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::*, Storage::FileSystem::*, System::Pipes::*};

const POLL: Duration = Duration::from_millis(20);
const IO_TIMEOUT: Duration = Duration::from_secs(5);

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

pub fn serve(stop: &AtomicBool, ready: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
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
        let response = frame(&mut file, INPUT_LIMIT, stop, IO_TIMEOUT)
            .and_then(|data| FirewallRequest::decode(&data))
            .map(control::run)
            .unwrap_or_else(control::error);
        if send(&mut file, &response, OUTPUT_LIMIT).is_ok() {
            // DisconnectNamedPipe discards unread output. Wait for the peer to
            // consume its newline and close, without a blocking FlushFileBuffers.
            let start = Instant::now();
            while !stop.load(Ordering::Acquire)
                && start.elapsed() < IO_TIMEOUT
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
