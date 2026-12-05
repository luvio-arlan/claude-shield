//! Process ancestry for 用法守则: who launched a Claude process (one `proc_pidinfo` per hop, no fork).

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::c_void;

    const PROC_PIDTBSDINFO: i32 = 3;
    const PROC_BSDINFO_SIZE: usize = 136;
    const PBI_PPID_OFFSET: usize = 16;
    const PROC_PIDPATHINFO_MAXSIZE: usize = 4096;

    extern "C" {
        fn proc_pidinfo(pid: i32, flavor: i32, arg: u64, buffer: *mut c_void, buffersize: i32) -> i32;
        fn proc_pidpath(pid: i32, buffer: *mut c_void, buffersize: u32) -> i32;
    }

    pub(crate) fn parent_pid(pid: i32) -> Option<i32> {
        let mut buf = [0u8; PROC_BSDINFO_SIZE];
        let n = unsafe {
            proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, buf.as_mut_ptr().cast::<c_void>(), PROC_BSDINFO_SIZE as i32)
        };
        if n < (PBI_PPID_OFFSET + 4) as i32 {
            return None;
        }
        let mut raw = [0u8; 4];
        raw.copy_from_slice(&buf[PBI_PPID_OFFSET..PBI_PPID_OFFSET + 4]);
        Some(u32::from_ne_bytes(raw) as i32)
    }

    pub(crate) fn exec_path_of(pid: i32) -> Option<String> {
        let mut buf = [0u8; PROC_PIDPATHINFO_MAXSIZE];
        let len = unsafe { proc_pidpath(pid, buf.as_mut_ptr().cast::<c_void>(), PROC_PIDPATHINFO_MAXSIZE as u32) };
        if len <= 0 {
            return None;
        }
        std::str::from_utf8(&buf[..(len as usize).min(PROC_PIDPATHINFO_MAXSIZE)]).ok().map(str::to_string)
    }

    pub(crate) fn argv_of(pid: i32) -> Option<Vec<String>> {
        let mut buf = Vec::new();
        let len = crate::proc_audit::read_raw_procargs2(pid, &mut buf)?;
        crate::proc_audit::parse_procargs2(&buf[..len]).map(|(args, _)| args)
    }

    /// `None` = the process environment could not be read; `Some(None)` = readable, key absent.
    pub(crate) fn env_lookup(pid: i32, key: &str) -> Option<Option<String>> {
        let mut buf = Vec::new();
        let len = crate::proc_audit::read_raw_procargs2(pid, &mut buf)?;
        let (_, envp) = crate::proc_audit::parse_procargs2(&buf[..len])?;
        Some(envp.iter().find_map(|e| e.strip_prefix(key).and_then(|rest| rest.strip_prefix('='))).map(str::to_string))
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn reads_own_parent_and_path() {
            let me = std::process::id() as i32;
            assert_eq!(super::parent_pid(me), Some(std::os::unix::process::parent_id() as i32));
            assert!(super::exec_path_of(me).is_some());
            assert!(super::argv_of(me).map(|a| !a.is_empty()).unwrap_or(false));
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) use macos::{argv_of, env_lookup, exec_path_of, parent_pid};
