use crate::{
    config, control, pipe_server,
    win::{check, folder, success, wide, LocalMemory},
};
use claude_shield_fw::protocol::FirewallRequest;
use std::{
    ffi::{c_void, OsString},
    fs::{self, File},
    os::windows::io::FromRawHandle,
    path::Path,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    NetworkManagement::IpHelper::{
        CancelMibChangeNotify2, NotifyIpInterfaceChange, MIB_IPINTERFACE_ROW,
        MIB_NOTIFICATION_TYPE,
    },
    Networking::WinSock::AF_UNSPEC,
    Storage::FileSystem::*,
    System::Services::*,
    UI::Shell::{CSIDL_PROGRAM_FILES, CSIDL_PROGRAM_FILESX86},
};

pub const NAME: &str = "ClaudeShieldFirewall";
const DISPLAY: &str = "Claude Shield Kernel Anti-Leak Service";
static STOP: AtomicBool = AtomicBool::new(false);
static TUN_DIRTY: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn on_ip_interface_change(
    _: *const c_void,
    _: *const MIB_IPINTERFACE_ROW,
    _: MIB_NOTIFICATION_TYPE,
) {
    TUN_DIRTY.store(true, Ordering::Release);
}

struct IpNotifyHandle(HANDLE);
impl Drop for IpNotifyHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = CancelMibChangeNotify2(self.0);
            }
        }
    }
}

fn configure_failure_recovery(service: SC_HANDLE) {
    let mut actions = [
        SC_ACTION { Type: SC_ACTION_RESTART, Delay: 5_000 },
        SC_ACTION { Type: SC_ACTION_RESTART, Delay: 15_000 },
        SC_ACTION { Type: SC_ACTION_RESTART, Delay: 30_000 },
    ];
    let cfg = SERVICE_FAILURE_ACTIONSW {
        dwResetPeriod: 86_400,
        lpRebootMsg: null_mut(),
        lpCommand: null_mut(),
        cActions: actions.len() as u32,
        lpsaActions: actions.as_mut_ptr(),
    };
    unsafe {
        let _ = ChangeServiceConfig2W(
            service,
            SERVICE_CONFIG_FAILURE_ACTIONS,
            (&raw const cfg).cast(),
        );
    }
}

struct Handle(SC_HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseServiceHandle(self.0);
        }
    }
}
fn manager(access: u32) -> Result<Handle, String> {
    let h = unsafe { OpenSCManagerW(null(), null(), access) };
    if h.is_null() {
        Err(std::io::Error::last_os_error().to_string())
    } else {
        Ok(Handle(h))
    }
}
fn open(access: u32) -> Result<Option<Handle>, String> {
    let scm = manager(SC_MANAGER_CONNECT)?;
    let h = unsafe { OpenServiceW(scm.0, wide(NAME).as_ptr(), access) };
    if !h.is_null() {
        return Ok(Some(Handle(h)));
    }
    let code = unsafe { GetLastError() };
    if code == ERROR_SERVICE_DOES_NOT_EXIST {
        Ok(None)
    } else {
        check(code)?;
        Err("无法打开服务".into())
    }
}
pub fn installed() -> Result<bool, String> {
    Ok(open(SERVICE_QUERY_STATUS)?.is_some())
}
pub fn process_id() -> Result<u32, String> {
    let h = open(SERVICE_QUERY_STATUS)?.ok_or("未安装防火墙服务")?;
    let mut s = SERVICE_STATUS_PROCESS::default();
    let mut len = 0;
    unsafe {
        success(QueryServiceStatusEx(
            h.0,
            SC_STATUS_PROCESS_INFO,
            (&mut s as *mut SERVICE_STATUS_PROCESS).cast(),
            size_of_val(&s) as u32,
            &mut len,
        ))?;
    }
    Ok(s.dwProcessId)
}

fn wait(h: &Handle, target: u32) -> Result<(), String> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(30) {
        let mut s = SERVICE_STATUS::default();
        unsafe {
            success(QueryServiceStatus(h.0, &mut s))?;
        }
        if s.dwCurrentState == target {
            return Ok(());
        }
        if target == SERVICE_RUNNING && s.dwCurrentState == SERVICE_STOPPED {
            return Err(format!("防火墙服务启动失败（{}）", s.dwWin32ExitCode));
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err("等待防火墙服务超时".into())
}

fn install_copy(source: &Path, destination: &Path) -> Result<(), String> {
    let directory = destination.parent().ok_or("无效的安装目录")?;
    let sec =
        LocalMemory::descriptor("O:BAG:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FRFX;;;BU)")?;
    if unsafe { CreateDirectoryW(wide(directory).as_ptr(), &sec.attributes()) } == 0 {
        let err = std::io::Error::last_os_error();
        if err.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(err.to_string());
        }
    }
    config::verify_program(directory)?;
    if destination.try_exists().map_err(|e| e.to_string())? {
        config::verify_program(destination)?;
        if fs::read(source).map_err(|e| e.to_string())?
            == fs::read(destination).map_err(|e| e.to_string())?
        {
            return Ok(());
        }
    }
    let tmp = destination.with_extension(format!("{}.new", std::process::id()));
    let sec = LocalMemory::descriptor("O:BAG:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FRFX;;;BU)")?;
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
    let mut output = unsafe { File::from_raw_handle(handle) };
    let result = File::open(source)
        .and_then(|mut f| std::io::copy(&mut f, &mut output))
        .and_then(|_| output.sync_all())
        .map_err(|e| e.to_string());
    drop(output);
    let result = result.and_then(|_| {
        success(unsafe {
            MoveFileExW(
                wide(&tmp).as_ptr(),
                wide(destination).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        })
    });
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub fn install() -> Result<(), String> {
    // SCM must never launch a LocalSystem service from a user-writable download
    // or development directory. Use the installed copy when invoked elsewhere.
    let program_files = folder(CSIDL_PROGRAM_FILES)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let path = if config::strip_prefix_ci(&exe, &program_files).is_some()
        || config::strip_prefix_ci(&exe, &folder(CSIDL_PROGRAM_FILESX86)?).is_some()
    {
        exe
    } else {
            let destination = program_files
                .join("Claude Shield")
                .join("claude-shield-fw.exe");
            install_copy(&exe, &destination)?;
            destination
        };
    config::verify_program(&path)?;
    let mut cmd = OsString::from("\"");
    cmd.push(&path);
    cmd.push("\" --service");
    let cmd = wide(cmd);
    let scm = manager(SC_MANAGER_CREATE_SERVICE | SC_MANAGER_CONNECT)?;
    let name = wide(NAME);
    let display = wide(DISPLAY);
    let account = wide("LocalSystem");
    let deps = wide("BFE\0");
    unsafe {
        let raw = CreateServiceW(
            scm.0,
            name.as_ptr(),
            display.as_ptr(),
            SERVICE_ALL_ACCESS,
            SERVICE_WIN32_OWN_PROCESS,
            SERVICE_AUTO_START,
            SERVICE_ERROR_NORMAL,
            cmd.as_ptr(),
            null(),
            null_mut(),
            deps.as_ptr(),
            account.as_ptr(),
            null(),
        );
        let h = if raw.is_null() {
            let code = GetLastError();
            if code != ERROR_SERVICE_EXISTS {
                check(code)?;
            }
            let h = open(SERVICE_ALL_ACCESS)?.ok_or("服务已被删除")?;
            success(ChangeServiceConfigW(
                h.0,
                SERVICE_WIN32_OWN_PROCESS,
                SERVICE_AUTO_START,
                SERVICE_ERROR_NORMAL,
                cmd.as_ptr(),
                null(),
                null_mut(),
                deps.as_ptr(),
                account.as_ptr(),
                null(),
                display.as_ptr(),
            ))?;
            h
        } else {
            Handle(raw)
        };
        configure_failure_recovery(h.0);
        if StartServiceW(h.0, 0, null()) == 0 {
            let code = GetLastError();
            if code != ERROR_SERVICE_ALREADY_RUNNING {
                check(code)?;
            }
        }
        wait(&h, SERVICE_RUNNING)
    }
}

fn teardown() -> Result<(), String> {
    let r = control::run(FirewallRequest {
        cmd: "disable".into(),
        ..Default::default()
    });
    if r.ok {
        Ok(())
    } else {
        Err(r.status.note)
    }
}
pub fn uninstall() -> Result<(), String> {
    teardown()?;
    if let Some(h) = open(SERVICE_ALL_ACCESS)? {
        let mut status = SERVICE_STATUS::default();
        unsafe {
            if ControlService(h.0, SERVICE_CONTROL_STOP, &mut status) == 0 {
                let code = GetLastError();
                if code != ERROR_SERVICE_NOT_ACTIVE {
                    check(code)?;
                }
            }
        }
        wait(&h, SERVICE_STOPPED)?;
        // A request may have been accepted between the first teardown and STOP.
        teardown()?;
        unsafe {
            success(DeleteService(h.0))?;
        }
    }
    Ok(())
}

unsafe extern "system" fn handler(code: u32, _: u32, _: *mut c_void, _: *mut c_void) -> u32 {
    match code {
        SERVICE_CONTROL_STOP => {
            STOP.store(true, Ordering::Release);
            0
        }
        SERVICE_CONTROL_INTERROGATE => 0,
        _ => ERROR_CALL_NOT_IMPLEMENTED,
    }
}
fn report(handle: SERVICE_STATUS_HANDLE, state: u32, code: u32) -> Result<(), String> {
    let pending = state == SERVICE_START_PENDING || state == SERVICE_STOP_PENDING;
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: if state == SERVICE_RUNNING {
            SERVICE_ACCEPT_STOP
        } else {
            0
        },
        dwWin32ExitCode: code,
        dwCheckPoint: u32::from(pending),
        dwWaitHint: if pending { 30000 } else { 0 },
        ..Default::default()
    };
    unsafe { success(SetServiceStatus(handle, &status)) }
}
unsafe extern "system" fn service_main(_: u32, _: *mut *mut u16) {
    let handle = RegisterServiceCtrlHandlerExW(wide(NAME).as_ptr(), Some(handler), null());
    if handle.is_null() {
        return;
    }
    let result = report(handle, SERVICE_START_PENDING, 0).and_then(|_| {
        // Even if recovery fails, keep the control endpoint available for repair.
        if let Err(e) = control::restore() {
            eprintln!("{e}");
        }
        let mut notify_raw = null_mut();
        let _notify = if NotifyIpInterfaceChange(
            AF_UNSPEC,
            Some(on_ip_interface_change),
            null(),
            false,
            &mut notify_raw,
        ) == 0
        {
            Some(IpNotifyHandle(notify_raw))
        } else {
            None
        };
        let mut pending_since: Option<Instant> = None;
        pipe_server::serve(
            &STOP,
            || report(handle, SERVICE_RUNNING, 0),
            || {
                if TUN_DIRTY.swap(false, Ordering::AcqRel) {
                    pending_since = Some(Instant::now());
                }
                if pending_since.is_some_and(|t| t.elapsed() >= Duration::from_secs(1)) {
                    pending_since = None;
                    if let Err(e) = control::reconcile_tunnels() {
                        eprintln!("{e}");
                    }
                }
            },
        )
    });
    let _ = report(handle, SERVICE_STOP_PENDING, 0);
    let code = if result.is_ok() { 0 } else { ERROR_GEN_FAILURE };
    let _ = report(handle, SERVICE_STOPPED, code);
}
pub fn dispatch() -> Result<(), String> {
    let mut name = wide(NAME);
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: name.as_mut_ptr(),
            lpServiceProc: Some(service_main),
        },
        SERVICE_TABLE_ENTRYW::default(),
    ];
    unsafe { success(StartServiceCtrlDispatcherW(table.as_ptr())) }
}
