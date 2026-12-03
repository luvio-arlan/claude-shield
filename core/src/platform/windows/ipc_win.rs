use crate::{
    config::ShieldConfig,
    gate_ipc::{GateControlRequest, GateControlResponse},
};
use std::{
    io,
    os::windows::io::AsRawSocket,
    path::{Path, PathBuf},
    ptr::null_mut,
    time::Duration,
};
use tokio::net::{
    windows::named_pipe::{NamedPipeServer, ServerOptions},
    TcpStream,
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Networking::WinSock::*,
    Security::{
        Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, SECURITY_ATTRIBUTES,
    },
    System::Registry::*,
};

pub fn pipe_path(dir: &Path) -> PathBuf {
    crate::platform::windows_contract::gate_pipe_path(&crate::platform::normalize_path_key(dir))
}
pub(crate) fn ipc_roundtrip(
    path: &Path,
    req: &GateControlRequest,
) -> Result<GateControlResponse, String> {
    let mut pipe = super::pipe::Pipe::connect(
        path.to_str().ok_or("管道名无效")?,
        Duration::from_millis(800),
    )
    .map_err(|e| e.to_string())?;
    pipe.require_local_owner().map_err(|e| e.to_string())?;
    pipe.json(req, 8 * 1024, 128 * 1024)
}
/// Client end of the gate `watch` push channel. Reads block in the kernel (no 5ms peek loop), so
/// an idle subscription costs zero wakeups; the daemon's heartbeat bounds how long a read can hang.
pub struct WatchPipe {
    pipe: super::pipe::Pipe,
    pending: Vec<u8>,
}

impl WatchPipe {
    pub fn open(path: &Path, req: &GateControlRequest) -> Result<Self, String> {
        use std::io::Write;
        let mut pipe = super::pipe::Pipe::connect(path.to_str().ok_or("管道名无效")?, Duration::from_millis(800))
            .map_err(|e| e.to_string())?;
        pipe.require_local_owner().map_err(|e| e.to_string())?;
        let mut bytes = serde_json::to_vec(req).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        pipe.write_all(&bytes).map_err(|e| e.to_string())?;
        Ok(Self { pipe, pending: Vec::new() })
    }

    pub fn next_line(&mut self, cap: usize) -> Result<String, String> {
        use std::io::Read;
        let mut buf = [0u8; 4096];
        loop {
            if let Some(pos) = self.pending.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.pending.drain(..=pos).collect();
                return String::from_utf8(line).map_err(|e| e.to_string());
            }
            if self.pending.len() > cap {
                return Err("断线保护推送超过大小限制".into());
            }
            match self.pipe.file.read(&mut buf) {
                Ok(0) => return Err("断线保护推送通道已关闭".into()),
                Ok(n) => self.pending.extend_from_slice(&buf[..n]),
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}

pub type ControlStream = NamedPipeServer;
pub struct ControlListener {
    path: PathBuf,
    next: tokio::sync::Mutex<ControlStream>,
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
        let next = tokio::sync::Mutex::new(Self::create(&path, true)?);
        Ok(Self { path, next })
    }
    pub async fn accept(&self) -> io::Result<(ControlStream, ())> {
        let mut next = self.next.lock().await;
        next.connect().await?;
        Ok((
            std::mem::replace(&mut *next, Self::create(&self.path, false)?),
            (),
        ))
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
