use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, LocalFree, ERROR_BROKEN_PIPE, ERROR_PIPE_BUSY},
    Security::{
        Authorization::{ConvertSidToStringSidW, GetSecurityInfo, SE_KERNEL_OBJECT},
        EqualSid, GetTokenInformation, IsWellKnownSid, TokenOwner, TokenUser,
        WinBuiltinAdministratorsSid, WinLocalSystemSid, OWNER_SECURITY_INFORMATION, TOKEN_OWNER,
        TOKEN_QUERY, TOKEN_USER,
    },
    Storage::FileSystem::{SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT},
    System::Pipes::PeekNamedPipe,
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

pub(super) fn current_user_sid_string() -> Option<String> {
    use std::ptr::null_mut;
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut size = 0;
        GetTokenInformation(token, TokenUser, null_mut(), 0, &mut size);
        let mut data = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
        let mut out = None;
        if size as usize >= size_of::<TOKEN_USER>()
            && GetTokenInformation(
                token,
                TokenUser,
                data.as_mut_ptr().cast(),
                size,
                &mut size,
            ) != 0
        {
            let sid = (*data.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let mut wide_sid = null_mut();
            if ConvertSidToStringSidW(sid, &mut wide_sid) != 0 && !wide_sid.is_null() {
                let mut len = 0usize;
                while *wide_sid.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(wide_sid, len);
                out = String::from_utf16(slice).ok();
                LocalFree(wide_sid.cast());
            }
        }
        CloseHandle(token);
        out
    }
}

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
                && (IsWellKnownSid(owner, WinLocalSystemSid) != 0
                    || IsWellKnownSid(owner, WinBuiltinAdministratorsSid) != 0
                    || {
                        let mut token = null_mut();
                        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                            false
                        } else {
                            let mut size = 0;
                            GetTokenInformation(token, TokenUser, null_mut(), 0, &mut size);
                            let mut data = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
                            let user_ok = size as usize >= size_of::<TOKEN_USER>()
                                && GetTokenInformation(
                                    token,
                                    TokenUser,
                                    data.as_mut_ptr().cast(),
                                    size,
                                    &mut size,
                                ) != 0
                                && EqualSid(owner, (*data.as_ptr().cast::<TOKEN_USER>()).User.Sid)
                                    != 0;
                            let mut osize = 0;
                            GetTokenInformation(token, TokenOwner, null_mut(), 0, &mut osize);
                            let mut odata =
                                vec![0usize; (osize as usize).div_ceil(size_of::<usize>())];
                            let owner_ok = !user_ok
                                && osize as usize >= size_of::<TOKEN_OWNER>()
                                && GetTokenInformation(
                                    token,
                                    TokenOwner,
                                    odata.as_mut_ptr().cast(),
                                    osize,
                                    &mut osize,
                                ) != 0
                                && EqualSid(owner, (*odata.as_ptr().cast::<TOKEN_OWNER>()).Owner)
                                    != 0;
                            CloseHandle(token);
                            user_ok || owner_ok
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
    pub fn from_file(file: File, timeout: Duration) -> Self {
        Self { file, deadline: Instant::now() + timeout }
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
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            let mut available = 0u32;
            let ok = unsafe {
                PeekNamedPipe(
                    self.file.as_raw_handle(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut available,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                let code = unsafe { GetLastError() };
                if code == ERROR_BROKEN_PIPE {
                    return Ok(0);
                }
                return Err(io::Error::from_raw_os_error(code as i32));
            }
            if available == 0 {
                wait(self.deadline)?;
                continue;
            }
            let len = buf.len().min(available as usize);
            return self.file.read(&mut buf[..len]);
        }
    }
}
impl Write for Pipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
