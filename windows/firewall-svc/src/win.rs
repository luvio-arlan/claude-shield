use std::{
    collections::BTreeSet,
    ffi::{OsStr, OsString},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::*,
    NetworkManagement::IpHelper::*,
    Security::{
        Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, SECURITY_ATTRIBUTES,
    },
    UI::Shell::SHGetFolderPathW,
};

pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}
pub fn check(code: u32) -> Result<(), String> {
    if code == 0 {
        Ok(())
    } else {
        Err(format!(
            "{} (0x{code:08x})",
            std::io::Error::from_raw_os_error(code as i32)
        ))
    }
}
pub fn success(ok: i32) -> Result<(), String> {
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().to_string())
    }
}
pub fn folder(id: u32) -> Result<PathBuf, String> {
    let mut buf = [0; 260];
    unsafe {
        check(SHGetFolderPathW(null_mut(), id as i32, null_mut(), 0, buf.as_mut_ptr()) as u32)?;
    }
    Ok(OsString::from_wide(text(&buf)).into())
}
fn text(buf: &[u16]) -> &[u16] {
    &buf[..buf.iter().position(|x| *x == 0).unwrap_or(buf.len())]
}

pub struct LocalMemory(pub *mut std::ffi::c_void);
impl Drop for LocalMemory {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0);
        }
    }
}
impl LocalMemory {
    pub fn descriptor(s: &str) -> Result<Self, String> {
        let mut mem = Self(null_mut());
        unsafe {
            success(ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(s).as_ptr(),
                1,
                &mut mem.0,
                null_mut(),
            ))?;
        }
        Ok(mem)
    }
    pub fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }
}

pub fn tunnels() -> Result<BTreeSet<u64>, String> {
    unsafe {
        let mut table = null_mut();
        check(GetIfTable2(&mut table))?;
        let mut result = BTreeSet::new();
        for row in std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize)
        {
            // HardwareInterface bit: never treat a physical NIC as a tunnel based on its name.
            if row.InterfaceAndOperStatusFlags._bitfield & 1 != 0 {
                continue;
            }
            let desc = String::from_utf16_lossy(text(&row.Description)).to_ascii_lowercase();
            let tunnel = row.Type == IF_TYPE_TUNNEL
                || desc
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|word| word == "tun")
                || ["wintun", "wireguard", "mihomo", "clash", "tun adapter"]
                    .iter()
                    .any(|name| desc.contains(name));
            if tunnel {
                result.insert(row.InterfaceLuid.Value);
            }
        }
        FreeMibTable(table.cast());
        Ok(result)
    }
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(
        class: u32,
        buffer: *mut std::ffi::c_void,
        len: u32,
        returned: *mut u32,
    ) -> i32;
}
#[repr(C)]
struct SystemBootEnvironmentInfo {
    boot_identifier: [u8; 16],
    firmware_type: u32,
    boot_flags: u64,
}

pub fn boot_session_uuid() -> String {
    let mut env = SystemBootEnvironmentInfo {
        boot_identifier: [0u8; 16],
        firmware_type: 0,
        boot_flags: 0,
    };
    let mut returned = 0u32;
    let rc = unsafe {
        NtQuerySystemInformation(
            90,
            (&raw mut env).cast(),
            size_of::<SystemBootEnvironmentInfo>() as u32,
            &mut returned,
        )
    };
    if rc >= 0 && returned >= 16 && env.boot_identifier.iter().any(|&b| b != 0) {
        let mut hex = String::with_capacity(41);
        hex.push_str("win-boot-");
        for b in env.boot_identifier {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{b:02x}");
        }
        return hex;
    }
    let mut data = [0i64; 6];
    let mut returned = 0;
    let rc = unsafe {
        NtQuerySystemInformation(
            3,
            data.as_mut_ptr().cast(),
            size_of_val(&data) as u32,
            &mut returned,
        )
    };
    if rc >= 0 && returned >= 8 {
        format!("win-boot-{:016x}", data[0] as u64)
    } else {
        "win-boot-unknown".into()
    }
}
