pub mod aegis_win;
pub mod detect_win;
pub mod fs_win;
pub mod ipc_win;
pub mod mihomo_win;
pub mod net_watch_win;
pub mod proc_win;
pub mod purify_win;
pub mod setup_win;

pub(crate) fn random_bytes(b: &mut [u8; 16]) -> bool {
    use windows_sys::Win32::Security::Cryptography::{
        BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
    };
    unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            b.as_mut_ptr(),
            16,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        ) >= 0
    }
}
pub mod guard_win;
mod pipe;
mod registry;
pub mod wfp_client;

pub fn app_data(home: &std::path::Path, local: bool) -> std::path::PathBuf {
    if super::is_real_home_path(home) {
        if let Some(dir) = std::env::var_os(if local { "LOCALAPPDATA" } else { "APPDATA" })
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            return dir;
        }
    }
    home.join(if local {
        "AppData/Local"
    } else {
        "AppData/Roaming"
    })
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

/// Immutable per-boot OS GUID (`SystemBootEnvironmentInformation = 90`) that never drifts on NTP
/// wall-clock adjustments (falls back to `SystemTimeOfDayInformation = 3` only if unavailable).
pub fn current_boot_session_uuid() -> String {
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
            std::mem::size_of::<SystemBootEnvironmentInfo>() as u32,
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
            std::mem::size_of_val(&data) as u32,
            &mut returned,
        )
    };
    if rc >= 0 && returned >= 8 {
        format!("win-boot-{:016x}", data[0] as u64)
    } else {
        "win-boot-unknown".into()
    }
}
