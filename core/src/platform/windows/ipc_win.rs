use crate::{
    config::ShieldConfig,
    gate_ipc::{GateControlRequest, GateControlResponse},
};
use std::{
    ffi::{OsStr, OsString},
    io,
    os::windows::{ffi::OsStrExt, io::AsRawSocket},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::Duration,
};
use tokio::net::{
    windows::named_pipe::{NamedPipeServer, ServerOptions},
    TcpStream,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, LocalFree, ERROR_IO_PENDING, WAIT_OBJECT_0},
    Networking::WinSock::*,
    Security::{
        Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, SECURITY_ATTRIBUTES,
    },
    Storage::FileSystem::{
        ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
    },
    System::{
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        Registry::*,
        Threading::{
            CreateEventW, CreateProcessW, WaitForSingleObject, CREATE_NO_WINDOW,
            CREATE_UNICODE_ENVIRONMENT, DETACHED_PROCESS, PROCESS_INFORMATION, STARTUPINFOW,
        },
    },
};

pub fn pipe_path(dir: &Path) -> PathBuf {
    crate::platform::windows_contract::gate_pipe_path(&crate::platform::normalize_path_key(dir))
}
pub(crate) fn ipc_roundtrip(
    path: &Path,
    req: &GateControlRequest,
) -> Result<GateControlResponse, String> {
    let timeout = if matches!(req.cmd.as_str(), "open" | "resume" | "open_auto" | "open_switch" | "verify_now") {
        Duration::from_millis(6500)
    } else {
        Duration::from_millis(800)
    };
    let mut pipe = super::pipe::Pipe::connect(
        path.to_str().ok_or("管道名无效")?,
        timeout,
    )
    .map_err(|e| e.to_string())?;
    pipe.require_local_owner().map_err(|e| e.to_string())?;
    pipe.json(req, 8 * 1024, 128 * 1024)
}
/// Client end of the gate `watch` push channel using overlapped I/O so an idle subscription
/// costs zero wakeups while bounding hung/stalled daemons to 45s (parity with macOS).
pub struct WatchPipe {
    pipe: super::pipe::Pipe,
    pending: Vec<u8>,
}

const WATCH_READ_TIMEOUT_MS: u32 = 45_000;

impl WatchPipe {
    pub fn open(path: &Path, req: &GateControlRequest) -> Result<Self, String> {
        use std::fs::OpenOptions;
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        let name = path.to_str().ok_or("管道名无效")?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION | FILE_FLAG_OVERLAPPED)
            .open(name)
            .map_err(|e| e.to_string())?;
        let pipe = super::pipe::Pipe::from_file(file, Duration::from_millis(800));
        pipe.require_local_owner().map_err(|e| e.to_string())?;
        let mut bytes = serde_json::to_vec(req).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        Self::write_overlapped_timeout(pipe.file.as_raw_handle(), &bytes, 2_000)?;
        Ok(Self { pipe, pending: Vec::new() })
    }

    fn write_overlapped_timeout(
        handle: windows_sys::Win32::Foundation::HANDLE,
        data: &[u8],
        timeout_ms: u32,
    ) -> Result<(), String> {
        let mut offset = 0usize;
        while offset < data.len() {
            let chunk = &data[offset..];
            let event = unsafe { CreateEventW(null(), 1, 0, null()) };
            if event.is_null() {
                return Err(io::Error::last_os_error().to_string());
            }
            let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
            ov.hEvent = event;
            let mut written = 0u32;
            let ok = unsafe {
                WriteFile(
                    handle,
                    chunk.as_ptr(),
                    chunk.len() as u32,
                    &mut written,
                    &mut ov,
                )
            };
            let step = if ok != 0 {
                Ok(written as usize)
            } else {
                let err = unsafe { GetLastError() };
                if err == ERROR_IO_PENDING {
                    let waited = unsafe { WaitForSingleObject(event, timeout_ms) };
                    if waited == WAIT_OBJECT_0 {
                        let mut transferred = 0u32;
                        if unsafe { GetOverlappedResult(handle, &ov, &mut transferred, 0) } != 0 {
                            Ok(transferred as usize)
                        } else {
                            Err(io::Error::last_os_error().to_string())
                        }
                    } else {
                        unsafe {
                            CancelIoEx(handle, &ov);
                            let mut ignored = 0u32;
                            let _ = GetOverlappedResult(handle, &ov, &mut ignored, 1);
                        }
                        Err("断线保护推送订阅写入超时".into())
                    }
                } else {
                    Err(io::Error::from_raw_os_error(err as i32).to_string())
                }
            };
            unsafe { CloseHandle(event) };
            let n = step?;
            if n == 0 {
                return Err("断线保护推送订阅写入中断".into());
            }
            offset += n;
        }
        Ok(())
    }

    fn read_overlapped_timeout(&self, buf: &mut [u8]) -> Result<usize, String> {
        use std::os::windows::io::AsRawHandle;
        let handle = self.pipe.file.as_raw_handle();
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() {
            return Err(io::Error::last_os_error().to_string());
        }
        let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
        ov.hEvent = event;
        let mut n = 0u32;
        let ok = unsafe {
            ReadFile(
                handle,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut n,
                &mut ov,
            )
        };
        let res = if ok != 0 {
            Ok(n as usize)
        } else {
            let err = unsafe { GetLastError() };
            if err == ERROR_IO_PENDING {
                let waited = unsafe { WaitForSingleObject(event, WATCH_READ_TIMEOUT_MS) };
                if waited == WAIT_OBJECT_0 {
                    let mut transferred = 0u32;
                    if unsafe { GetOverlappedResult(handle, &ov, &mut transferred, 0) } != 0 {
                        Ok(transferred as usize)
                    } else {
                        Err(io::Error::last_os_error().to_string())
                    }
                } else {
                    unsafe {
                        CancelIoEx(handle, &ov);
                        let mut ignored = 0u32;
                        let _ = GetOverlappedResult(handle, &ov, &mut ignored, 1);
                    }
                    Err("断线保护推送通道超时".into())
                }
            } else {
                Err(io::Error::from_raw_os_error(err as i32).to_string())
            }
        };
        unsafe { CloseHandle(event) };
        res
    }

    pub fn next_line(&mut self, cap: usize) -> Result<String, String> {
        let mut buf = [0u8; 4096];
        loop {
            if let Some(pos) = self.pending.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.pending.drain(..=pos).collect();
                return String::from_utf8(line).map_err(|e| e.to_string());
            }
            if self.pending.len() > cap {
                return Err("断线保护推送超过大小限制".into());
            }
            match self.read_overlapped_timeout(&mut buf) {
                Ok(0) => return Err("断线保护推送通道已关闭".into()),
                Ok(n) => self.pending.extend_from_slice(&buf[..n]),
                Err(e) => return Err(e),
            }
        }
    }
}

pub type ControlStream = NamedPipeServer;
pub struct ControlListener {
    path: PathBuf,
    next: tokio::sync::Mutex<Option<ControlStream>>,
}
impl ControlListener {
    fn create(path: &Path, first: bool) -> io::Result<ControlStream> {
        let sddl_str = match super::pipe::current_user_sid_string() {
            Some(sid) => format!("D:P(A;;GA;;;{sid})(A;;GA;;;BA)(A;;GA;;;SY)\0"),
            None => "D:P(A;;GA;;;OW)(A;;GA;;;BA)(A;;GA;;;SY)\0".to_string(),
        };
        let sddl: Vec<_> = sddl_str.encode_utf16().collect();
        unsafe {
            let mut sd = null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                1,
                &mut sd,
                null_mut(),
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let mut sa = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let server = ServerOptions::new()
                .reject_remote_clients(true)
                .first_pipe_instance(first)
                .create_with_security_attributes_raw(path, (&raw mut sa).cast());
            LocalFree(sd);
            server
        }
    }
    pub fn bind(path: &Path) -> io::Result<Self> {
        let path = if path.to_string_lossy().starts_with(r"\\.\pipe\") {
            path.to_owned()
        } else {
            pipe_path(path)
        };
        let next = tokio::sync::Mutex::new(Some(Self::create(&path, true)?));
        Ok(Self { path, next })
    }
    pub async fn accept(&self) -> io::Result<(ControlStream, ())> {
        let mut guard = self.next.lock().await;
        if guard.is_none() {
            *guard = Some(Self::create(&self.path, false)?);
        }
        if let Some(server) = guard.as_ref() {
            if let Err(err) = server.connect().await {
                // Drop disconnected/poisoned pipe instance (e.g. ERROR_NO_DATA) and replace it
                // so the next accept() does not spin on a permanently wedged handle.
                let _ = guard.take();
                *guard = Self::create(&self.path, false).ok();
                return Err(err);
            }
        }
        let connected = guard
            .take()
            .ok_or_else(|| io::Error::other("pipe instance missing"))?;
        *guard = Self::create(&self.path, false).ok();
        Ok((connected, ()))
    }
}
pub fn abort_tcp_stream(stream: TcpStream) {
    let linger = LINGER {
        l_onoff: 1,
        l_linger: 0,
    };
    unsafe {
        setsockopt(
            stream.as_raw_socket() as usize,
            SOL_SOCKET,
            SO_LINGER,
            (&raw const linger).cast(),
            size_of_val(&linger) as i32,
        );
    }
}
pub fn enable_tcp_keepalive(stream: &TcpStream) {
    let settings = tcp_keepalive {
        onoff: 1,
        keepalivetime: 60_000,
        keepaliveinterval: 10_000,
    };
    let mut returned = 0;
    unsafe {
        let on = 1i32;
        setsockopt(
            stream.as_raw_socket() as usize,
            SOL_SOCKET,
            SO_KEEPALIVE,
            (&raw const on).cast(),
            size_of_val(&on) as i32,
        );
        WSAIoctl(
            stream.as_raw_socket() as usize,
            SIO_KEEPALIVE_VALS,
            (&raw const settings).cast(),
            size_of_val(&settings) as u32,
            null_mut(),
            0,
            &mut returned,
            null_mut(),
            None,
        );
    }
}
fn build_unicode_env_block(
    base: impl IntoIterator<Item = (OsString, OsString)>,
    home_dir: &OsStr,
) -> Vec<u16> {
    let mut entries: Vec<(OsString, OsString)> = base
        .into_iter()
        .filter(|(k, v)| {
            let ks = k.to_string_lossy();
            !ks.eq_ignore_ascii_case("HOME")
                && !ks.eq_ignore_ascii_case("USERPROFILE")
                && !k.encode_wide().any(|u| u == 0)
                && !v.encode_wide().any(|u| u == 0)
        })
        .collect();
    entries.push((OsString::from("HOME"), home_dir.to_os_string()));
    entries.push((OsString::from("USERPROFILE"), home_dir.to_os_string()));
    entries.sort_by(|a, b| {
        a.0.to_string_lossy()
            .to_ascii_uppercase()
            .cmp(&b.0.to_string_lossy().to_ascii_uppercase())
    });
    let mut block = Vec::new();
    for (k, v) in entries {
        block.extend(k.encode_wide());
        block.push(b'=' as u16);
        block.extend(v.encode_wide());
        block.push(0);
    }
    block.push(0);
    block
}

/// Spawn detached `gate-daemon` with `bInheritHandles = FALSE` so it NEVER inherits caller
/// stdout/stderr pipes (Rust `Command::spawn` with `Stdio::null()` passes `bInheritHandles = TRUE`,
/// causing `Aegis.exe` and PowerShell pipe readers to deadlock waiting for EOF).
pub fn spawn_gate_daemon_detached(core_bin: &Path, home_dir: &Path) -> io::Result<()> {
    let app: Vec<u16> = core_bin
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut cmd_os = OsString::from("\"");
    cmd_os.push(core_bin.as_os_str());
    cmd_os.push("\" gate-daemon");
    let mut cmdline: Vec<u16> = cmd_os.encode_wide().chain(std::iter::once(0)).collect();
    let env_block = build_unicode_env_block(std::env::vars_os(), home_dir.as_os_str());

    let mut si: STARTUPINFOW = unsafe { std::mem::zeroed() };
    si.cb = size_of::<STARTUPINFOW>() as u32;
    let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        CreateProcessW(
            app.as_ptr(),
            cmdline.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_NO_WINDOW | DETACHED_PROCESS | CREATE_UNICODE_ENVIRONMENT,
            env_block.as_ptr().cast(),
            null(),
            &si,
            &mut pi,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    unsafe {
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    }
    Ok(())
}

pub fn resolve_core_binary_for_daemon(cfg: &ShieldConfig) -> Option<PathBuf> {
    let exe = "claude-shield-core.exe";
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(exe)))
        .filter(|p| p.is_file())
        .or_else(|| {
            crate::aegis_install::is_real_home(cfg)
                .then(|| std::env::var_os("ProgramFiles").map(PathBuf::from))
                .flatten()
                .map(|p| p.join("Claude Shield").join(exe))
                .filter(|p| p.is_file())
        })
        .or_else(|| Some(cfg.home_dir.join(".local/bin").join(exe)).filter(|p| p.is_file()))
}
pub(super) const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub(super) const RUN_APP: &str = "ClaudeShield";
pub(super) const RUN_GATE: &str = "ClaudeShieldGate";
pub fn is_gate_launch_agent_installed(cfg: &ShieldConfig) -> bool {
    crate::aegis_install::is_real_home(cfg)
        && super::registry::read(RUN, RUN_GATE).ok().flatten().is_some()
}
pub fn install_gate_launch_agent(cfg: &ShieldConfig, _keep_alive: bool) -> bool {
    if !crate::aegis_install::is_real_home(cfg) {
        return false;
    }
    let Some(exe) = resolve_core_binary_for_daemon(cfg) else {
        return false;
    };
    super::registry::update(
        cfg,
        RUN,
        RUN_GATE,
        super::registry::Value {
            kind: REG_SZ,
            text: format!("\"{}\" gate-daemon", exe.display()),
        },
    )
    .is_ok()
}
pub fn remove_gate_launch_agent(cfg: &ShieldConfig) -> bool {
    let _ = crate::gate_ipc::send_gate_control(cfg, "shutdown", Some("uninstall"));
    if !crate::aegis_install::is_real_home(cfg) {
        return false;
    }
    let gate_ok = super::registry::restore(cfg, RUN, RUN_GATE).is_ok();
    let app_ok = super::registry::restore(cfg, RUN, RUN_APP).is_ok();
    gate_ok && app_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_env_block_overrides_home_and_is_double_nul_terminated() {
        let block = build_unicode_env_block(
            [
                (OsString::from("home"), OsString::from(r"C:\old")),
                (OsString::from("USERPROFILE"), OsString::from(r"C:\old")),
                (OsString::from("Path"), OsString::from(r"C:\Windows")),
            ],
            OsStr::new(r"C:\Users\new"),
        );
        assert!(block.ends_with(&[0, 0]));
        let entries: Vec<String> = block[..block.len() - 1]
            .split(|&u| u == 0)
            .filter(|s| !s.is_empty())
            .map(String::from_utf16_lossy)
            .collect();
        assert_eq!(
            entries,
            vec![
                r"HOME=C:\Users\new",
                r"Path=C:\Windows",
                r"USERPROFILE=C:\Users\new",
            ]
        );
    }

    #[tokio::test]
    async fn control_listener_survives_select_cancellation_and_watch_overlapped_write() {
        let pipe = PathBuf::from(format!(
            r"\\.\pipe\claude-shield-test-cancel-{}",
            std::process::id()
        ));
        let listener = ControlListener::bind(&pipe).expect("bind test pipe");
        tokio::select! {
            _ = listener.accept() => panic!("unexpected accept without client"),
            _ = tokio::time::sleep(Duration::from_millis(20)) => {}
        }
        let server_task = tokio::spawn(async move {
            use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
            let (stream, _) = listener.accept().await.expect("accept after cancel");
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            reader.read_line(&mut line).await.expect("read request");
            let mut stream = reader.into_inner();
            stream.write_all(b"{\"ok\":true}\n").await.expect("write push");
            line
        });
        let p = pipe.clone();
        let req = GateControlRequest {
            cmd: "watch".into(),
            reason: None,
            upstream_port: None,
            telemetry_block_enabled: None,
            observed_exit_ip: None,
        };
        let received = tokio::task::spawn_blocking(move || {
            let mut w = WatchPipe::open(&p, &req).expect("overlapped watch open");
            w.next_line(4096).expect("read watch push")
        })
        .await
        .expect("join watch client");
        let saw_req = server_task.await.expect("join server");
        assert!(saw_req.contains("\"watch\""));
        assert_eq!(received.trim(), "{\"ok\":true}");
    }
}
