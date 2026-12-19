use crate::win::{self, check, folder, wide, LocalMemory};
use claude_shield_fw::{
    protocol::{FirewallRequest, INPUT_LIMIT},
    wfp_rules::WfpRuleSpec,
};
use std::{
    fs,
    io::{ErrorKind, Read, Write},
    os::windows::{fs::MetadataExt, io::FromRawHandle},
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
    UI::Shell::{CSIDL_COMMON_APPDATA, CSIDL_PROGRAM_FILES, CSIDL_PROGRAM_FILESX86},
};

fn dir() -> Result<PathBuf, String> {
    Ok(folder(CSIDL_COMMON_APPDATA)?.join("ClaudeShield"))
}
pub(crate) fn verify_private(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err("配置路径不得为重解析点".into());
    }
    unsafe {
        let mut owner = null_mut();
        let mut acl = null_mut();
        let mut sd = LocalMemory(null_mut());
        check(GetNamedSecurityInfoW(
            wide(path).as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut sd.0,
        ))?;
        let mut installer = LocalMemory(null_mut());
        win::success(ConvertStringSidToSidW(
            wide("S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464").as_ptr(),
            &mut installer.0,
        ))?;
        let trusted = |sid| {
            IsWellKnownSid(sid, WinLocalSystemSid) != 0
                || IsWellKnownSid(sid, WinBuiltinAdministratorsSid) != 0
                || EqualSid(sid, installer.0) != 0
        };
        if owner.is_null() || !trusted(owner) || acl.is_null() {
            return Err("配置必须由系统或管理员拥有".into());
        }
        for i in 0..(*acl).AceCount {
            let mut ace = null_mut();
            win::success(GetAce(acl, i.into(), &mut ace))?;
            let header = &*ace.cast::<ACE_HEADER>();
            if header.AceType == 1 || u32::from(header.AceFlags) & INHERIT_ONLY_ACE != 0 {
                continue;
            } // Deny ACEs cannot grant access.
            if header.AceType != 0 {
                return Err("无法确认配置访问权限".into());
            }
            let allow = &*ace.cast::<ACCESS_ALLOWED_ACE>();
            if !trusted((&raw const allow.SidStart).cast_mut().cast())
                && allow.Mask
                    & (GENERIC_ALL
                        | GENERIC_WRITE
                        | WRITE_DAC
                        | WRITE_OWNER
                        | DELETE
                        | FILE_DELETE_CHILD
                        | FILE_WRITE_DATA
                        | FILE_APPEND_DATA
                        | FILE_WRITE_EA
                        | FILE_WRITE_ATTRIBUTES)
                    != 0
            {
                return Err("配置可被非管理员修改".into());
            }
        }
    }
    Ok(())
}

fn config_path(create: bool) -> Result<Option<PathBuf>, String> {
    let dir = dir()?;
    if create {
        let sec = LocalMemory::descriptor("O:BAG:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)")?;
        if unsafe { CreateDirectoryW(wide(&dir).as_ptr(), &sec.attributes()) } == 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() != ErrorKind::AlreadyExists {
                return Err(err.to_string());
            }
        }
    }
    if !dir.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    verify_private(&dir)?;
    Ok(Some(dir.join("wfp-config.json")))
}
pub fn load() -> Result<Option<FirewallRequest>, String> {
    let Some(path) = config_path(false)? else {
        return Ok(None);
    };
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    verify_private(&path)?;
    let mut data = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(INPUT_LIMIT as u64 + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() > INPUT_LIMIT {
        return Err("配置超过大小限制".into());
    }
    let req = FirewallRequest::decode(&data)?;
    if req.cmd != "enable" {
        return Err("无效的启动配置".into());
    }
    Ok(Some(req))
}

pub fn save(req: Option<&FirewallRequest>) -> Result<(), String> {
    let Some(path) = config_path(req.is_some())? else {
        return Ok(());
    };
    let Some(req) = req else {
        return match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    };
    let bytes = serde_json::to_vec(req).map_err(|e| e.to_string())?;
    if bytes.len() > INPUT_LIMIT {
        return Err("配置超过大小限制".into());
    }
    let tmp = path.with_extension("new");
    // Mutations run under a BFE write transaction. Replace stale staging files
    // rather than opening one in place (including pre-existing hard links).
    match fs::remove_file(&tmp) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.to_string()),
        _ => (),
    }
    let sec = LocalMemory::descriptor("O:BAG:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)")?;
    let handle = unsafe {
        CreateFileW(
            wide(&tmp).as_ptr(),
            GENERIC_WRITE,
            0,
            &sec.attributes(),
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let mut file = unsafe { fs::File::from_raw_handle(handle) };
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())?;
    drop(file);
    win::success(unsafe {
        MoveFileExW(
            wide(tmp).as_ptr(),
            wide(path).as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    })
}

fn app_path(path: &str) -> Result<String, String> {
    // Reject UNC/device/ADS paths before doing any filesystem I/O as LocalSystem.
    let bytes = path.as_bytes();
    if bytes.len() < 4
        || !bytes[0].is_ascii_alphabetic()
        || &bytes[1..3] != b":\\"
        || path[2..].contains(':')
    {
        return Err("代理程序必须是本机绝对路径".into());
    }
    let path = Path::new(path);
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(
        name.as_str(),
        "clearpath.exe"
            | "clearpath-helper.exe"
            | "clash.exe"
            | "clash-verge.exe"
            | "verge-mihomo.exe"
            | "verge-mihomo-alpha.exe"
            | "mihomo.exe"
            | "mihomo-party.exe"
            | "clash-nyanpasu.exe"
            | "flclash.exe"
            | "flclashcore.exe"
            | "v2rayn.exe"
            | "xray.exe"
            | "hiddify.exe"
            | "sing-box.exe"
    ) {
        return Err("不支持的代理核心程序".into());
    }
    verify_program(path)?;
    if !path.is_file() {
        return Err("代理程序不存在".into());
    }
    Ok(path.to_string_lossy().into_owned())
}

// App IDs identify paths, not signatures. A user-writable binary or parent
// would let unrelated programs inherit the proxy's firewall exceptions.
/// Case-insensitive Windows path-prefix match that returns the remaining relative components.
pub(crate) fn strip_prefix_ci(path: &Path, root: &Path) -> Option<Vec<std::ffi::OsString>> {
    let mut p_it = path.components();
    for r_comp in root.components() {
        let p_comp = p_it.next()?;
        if !p_comp
            .as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&r_comp.as_os_str().to_string_lossy())
        {
            return None;
        }
    }
    Some(p_it.map(|c| c.as_os_str().to_os_string()).collect())
}

pub fn verify_program(path: &Path) -> Result<(), String> {
    if path
        .components()
        .any(|c| c == std::path::Component::ParentDir)
    {
        return Err("程序路径不得包含上级目录".into());
    }
    let roots = [
        folder(CSIDL_PROGRAM_FILES)?,
        folder(CSIDL_PROGRAM_FILESX86)?,
    ];
    let (root, tail) = roots
        .iter()
        .find_map(|root| strip_prefix_ci(path, root).map(|t| (root, t)))
        .ok_or("程序必须安装在受保护的 Program Files 目录中")?;
    let mut current = root.to_path_buf();
    for component in tail {
        current.push(component);
        verify_private(&current)?;
    }
    Ok(())
}

pub fn spec(req: &FirewallRequest) -> Result<WfpRuleSpec, String> {
    req.validate()?;
    Ok(WfpRuleSpec {
        expected_ip: req
            .expected_ip
            .as_deref()
            .and_then(|s| s.trim().parse().ok()),
        proxy_port: req.proxy_port.unwrap_or(7897),
        gate_port: req.gate_port.unwrap_or(17897),
        proxy_app_paths: req
            .proxy_app_paths
            .iter()
            .map(|p| app_path(p))
            .collect::<Result<_, _>>()?,
        tunnels: win::tunnels()?,
    })
}
