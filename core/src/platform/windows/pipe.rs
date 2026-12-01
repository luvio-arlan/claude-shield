use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{CloseHandle, LocalFree, ERROR_NO_DATA, ERROR_PIPE_BUSY},
    Security::{
        Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT},
        EqualSid, GetTokenInformation, IsWellKnownSid, TokenUser, WinLocalSystemSid,
        OWNER_SECURITY_INFORMATION, TOKEN_QUERY, TOKEN_USER,
    },
    Storage::FileSystem::{SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT},
    System::Pipes::{SetNamedPipeHandleState, PIPE_NOWAIT},
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

pub(super) struct Pipe {
    pub file: File,
    deadline: Instant,
}

impl Pipe {
    /// Authenticate the connected instance before sending gate commands or controller secrets.
    pub fn require_local_owner(&self) -> io::Result<()> {
        use std::ptr::null_mut;
        unsafe {
            let mut owner = null_mut();
            let mut descriptor = null_mut();
            let rc = GetSecurityInfo(
                self.file.as_raw_handle(),
                SE_KERNEL_OBJECT,
                OWNER_SECURITY_INFORMATION,
                &mut owner,
                null_mut(),
                null_mut(),
                null_mut(),
                &mut descriptor,
            );
            if rc != 0 {
                return Err(io::Error::from_raw_os_error(rc as i32));
            }
            let trusted = !owner.is_null()
                && (IsWellKnownSid(owner, WinLocalSystemSid) != 0 || {
                    let mut token = null_mut();
                    if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                        false
                    } else {
                        let mut size = 0;
                        GetTokenInformation(token, TokenUser, null_mut(), 0, &mut size);
                        let mut data = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
                        let ok = size as usize >= size_of::<TOKEN_USER>()
                            && GetTokenInformation(
                                token,
                                TokenUser,
                                data.as_mut_ptr().cast(),
                                size,
                                &mut size,
                            ) != 0
                            && EqualSid(owner, (*data.as_ptr().cast::<TOKEN_USER>()).User.Sid) != 0;
                        CloseHandle(token);
                        ok
                    }
                });
            LocalFree(descriptor);
            if trusted {
                Ok(())
            } else {
                Err(io::Error::other("无法验证管道所有者"))
            }
        }
    }
    pub fn connect(name: &str, timeout: Duration) -> io::Result<Self> {
        let deadline = Instant::now() + timeout;
        loop {
            match OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION)
                .open(name)
            {
                Ok(file) => {
                    if unsafe {
                        SetNamedPipeHandleState(
                            file.as_raw_handle(),
                            &PIPE_NOWAIT,
                            std::ptr::null(),
                            std::ptr::null(),
                        )
                    } == 0
                    {
                        return Err(io::Error::last_os_error());
                    }
                    return Ok(Self { file, deadline });
                }
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => wait(deadline)?,
                Err(e) => return Err(e),
            }
        }
    }

    pub fn json<Q: serde::Serialize, R: serde::de::DeserializeOwned>(
        &mut self,
        req: &Q,
        input_cap: usize,
        output_cap: usize,
    ) -> Result<R, String> {
        let mut bytes = serde_json::to_vec(req).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        if bytes.len() > input_cap {
            return Err("管道请求超过大小限制".into());
        }
        self.write_all(&bytes).map_err(|e| e.to_string())?;
        bytes.clear();
        let mut buf = [0; 4096];
        while bytes.len() < output_cap {
            let n = self.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 || bytes.len() + n > output_cap {
                break;
            }
            bytes.extend_from_slice(&buf[..n]);
            if bytes.last() == Some(&b'\n') {
                return serde_json::from_slice(&bytes).map_err(|e| e.to_string());
            }
        }
        Err("管道响应不完整或超过大小限制".into())
    }
}

fn wait(deadline: Instant) -> io::Result<()> {
    if Instant::now() >= deadline {
        return Err(io::ErrorKind::TimedOut.into());
    }
    std::thread::sleep(Duration::from_millis(5));
    Ok(())
}
impl Read for Pipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.file.read(buf) {
                Err(e) if e.raw_os_error() == Some(ERROR_NO_DATA as i32) => wait(self.deadline)?,
                result => return result,
            }
        }
    }
}
impl Write for Pipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        loop {
            match self.file.write(buf) {
                Ok(0) if !buf.is_empty() => wait(self.deadline)?,
                result => return result,
            }
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
