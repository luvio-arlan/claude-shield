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

    const PBI_START_TVSEC_OFFSET: usize = 120;
    const PBI_START_TVUSEC_OFFSET: usize = 128;

    pub(crate) fn process_start_time(pid: i32) -> Option<(u64, u64)> {
        let mut buf = [0u8; PROC_BSDINFO_SIZE];
        let n = unsafe {
            proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, buf.as_mut_ptr().cast::<c_void>(), PROC_BSDINFO_SIZE as i32)
        };
        if n < PROC_BSDINFO_SIZE as i32 {
            return None;
        }
        let sec = u64::from_ne_bytes(buf[PBI_START_TVSEC_OFFSET..PBI_START_TVSEC_OFFSET + 8].try_into().ok()?);
        let usec = u64::from_ne_bytes(buf[PBI_START_TVUSEC_OFFSET..PBI_START_TVUSEC_OFFSET + 8].try_into().ok()?);
        Some((sec, usec))
    }

    /// Single `KERN_PROCARGS2` read returning the last-wins non-empty key in `keys`.
    /// `None` = process environment unreadable; `Some(None)` = readable, none of `keys` present.
    pub(crate) fn env_lookup_first(pid: i32, keys: &[&str]) -> Option<Option<(usize, String)>> {
        let mut buf = Vec::new();
        let len = crate::proc_audit::read_raw_procargs2(pid, &mut buf)?;
        let (_, envp) = crate::proc_audit::parse_procargs2(&buf[..len])?;
        for (idx, key) in keys.iter().enumerate() {
            if let Some(val) = envp
                .iter()
                .rev()
                .find_map(|e| e.strip_prefix(key).and_then(|rest| rest.strip_prefix('=')))
                .filter(|v| !v.trim().is_empty())
            {
                return Some(Some((idx, val.trim().to_string())));
            }
        }
        Some(None)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn reads_own_parent_and_path() {
            let me = std::process::id() as i32;
            assert_eq!(super::parent_pid(me), Some(std::os::unix::process::parent_id() as i32));
            assert!(super::exec_path_of(me).is_some());
            assert!(super::argv_of(me).map(|a| !a.is_empty()).unwrap_or(false));
            assert!(super::process_start_time(me).is_some());
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) use macos::{argv_of, env_lookup_first, exec_path_of, parent_pid, process_start_time};
