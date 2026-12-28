//! macOS `posix_spawn` with TCC responsibility disclaim (`responsibility_spawnattrs_setdisclaim`).
//!
//! Direct `Command::spawn` on `~/.local/apps/Claude.app/Contents/MacOS/Claude` attributes all of
//! Claude Desktop's TCC requests (Microphone, Screen Recording, Camera, Audio Capture) to
//! `com.local.claude.shield` instead of `com.anthropic.claudefordesktop`, silently denying audio
//! capture even when the user granted Claude Desktop microphone permission in System Settings.
//! Disclaiming responsibility lets `Claude.app` remain its own TCC subject while keeping every
//! hardened CLI flag, proxy binding, environment pin, and hidden-vault safeguard intact.

use std::collections::BTreeMap;
use std::ffi::{c_char, c_int, c_void, CString, OsStr, OsString};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::process::Command;
use std::ptr;

type PidT = i32;
type ModeT = u16;
type PosixSpawnAttr = *mut c_void;
type PosixSpawnFileActions = *mut c_void;

const O_RDONLY: c_int = 0;
const O_WRONLY: c_int = 1;
const WNOHANG: c_int = 1;
const EINTR: c_int = 4;
const POSIX_SPAWN_SETPGROUP: i16 = 0x0002;
const POSIX_SPAWN_SETSIGDEF: i16 = 0x0004;
const POSIX_SPAWN_SETSIGMASK: i16 = 0x0008;
const POSIX_SPAWN_CLOEXEC_DEFAULT: i16 = 0x4000;

extern "C" {
    fn posix_spawnattr_init(attr: *mut PosixSpawnAttr) -> c_int;
    fn posix_spawnattr_destroy(attr: *mut PosixSpawnAttr) -> c_int;
    fn posix_spawnattr_setflags(attr: *mut PosixSpawnAttr, flags: i16) -> c_int;
    fn posix_spawnattr_setpgroup(attr: *mut PosixSpawnAttr, pgroup: PidT) -> c_int;
    fn posix_spawnattr_setsigdefault(attr: *mut PosixSpawnAttr, sigdefault: *const libc::sigset_t) -> c_int;
    fn posix_spawnattr_setsigmask(attr: *mut PosixSpawnAttr, sigmask: *const libc::sigset_t) -> c_int;
    fn posix_spawn_file_actions_init(actions: *mut PosixSpawnFileActions) -> c_int;
    fn posix_spawn_file_actions_destroy(actions: *mut PosixSpawnFileActions) -> c_int;
    fn posix_spawn_file_actions_addopen(
        actions: *mut PosixSpawnFileActions,
        fd: c_int,
        path: *const c_char,
        oflag: c_int,
        mode: ModeT,
    ) -> c_int;
    fn posix_spawn_file_actions_addchdir_np(
        actions: *mut PosixSpawnFileActions,
        path: *const c_char,
    ) -> c_int;
    fn posix_spawn(
        pid: *mut PidT,
        path: *const c_char,
        file_actions: *const PosixSpawnFileActions,
        attrp: *const PosixSpawnAttr,
        argv: *const *const c_char,
        envp: *const *const c_char,
    ) -> c_int;
    fn waitpid(pid: PidT, stat_loc: *mut c_int, options: c_int) -> PidT;
}

type DisclaimFn = unsafe extern "C" fn(*mut PosixSpawnAttr, c_int) -> c_int;

fn try_set_disclaim(attr: *mut PosixSpawnAttr) -> io::Result<()> {
    let sym = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"responsibility_spawnattrs_setdisclaim".as_ptr()) };
    if sym.is_null() {
        return Ok(());
    }
    let func: DisclaimFn = unsafe { std::mem::transmute(sym) };
    let rc = unsafe { func(attr, 1) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(rc))
    }
}

struct SpawnAttrGuard(PosixSpawnAttr);
impl Drop for SpawnAttrGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = posix_spawnattr_destroy(&mut self.0);
        }
    }
}

struct FileActionsGuard(PosixSpawnFileActions);
impl Drop for FileActionsGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = posix_spawn_file_actions_destroy(&mut self.0);
        }
    }
}

pub struct DisclaimedChild {
    pid: PidT,
    reaped: bool,
    exit_code: Option<i32>,
}

impl DisclaimedChild {
    pub fn id(&self) -> u32 {
        self.pid as u32
    }

    pub fn try_wait(&mut self) -> io::Result<Option<Option<i32>>> {
        if self.reaped {
            return Ok(Some(self.exit_code));
        }
        let mut status: c_int = 0;
        let rc = loop {
            let rc = unsafe { waitpid(self.pid, &mut status, WNOHANG) };
            if rc >= 0 || io::Error::last_os_error().raw_os_error() != Some(EINTR) {
                break rc;
            }
        };
        if rc == 0 {
            Ok(None)
        } else if rc == self.pid {
            self.reaped = true;
            self.exit_code = decode_exit_code(status);
            Ok(Some(self.exit_code))
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub fn wait(&mut self) -> io::Result<Option<i32>> {
        if self.reaped {
            return Ok(self.exit_code);
        }
        let mut status: c_int = 0;
        loop {
            let rc = unsafe { waitpid(self.pid, &mut status, 0) };
            if rc == self.pid {
                self.reaped = true;
                self.exit_code = decode_exit_code(status);
                return Ok(self.exit_code);
            }
            let err = io::Error::last_os_error();
            if err.raw_os_error() == Some(EINTR) {
                continue;
            }
            return Err(err);
        }
    }
}

fn decode_exit_code(status: c_int) -> Option<i32> {
    if (status & 0x7f) == 0 {
        Some((status >> 8) & 0xff)
    } else {
        None
    }
}

fn os_to_cstring(s: &OsStr) -> io::Result<CString> {
    CString::new(s.as_bytes()).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "process argument or env contains interior NUL byte",
        )
    })
}

fn build_envp(cmd: &Command) -> io::Result<Vec<CString>> {
    let mut env: BTreeMap<OsString, OsString> = std::env::vars_os().collect();
    for (k, v) in cmd.get_envs() {
        match v {
            Some(val) => {
                env.insert(k.to_os_string(), val.to_os_string());
            }
            None => {
                env.remove(k);
            }
        }
    }
    let mut out = Vec::with_capacity(env.len());
    for (k, v) in env {
        let mut buf = Vec::with_capacity(k.as_bytes().len() + 1 + v.as_bytes().len());
        buf.extend_from_slice(k.as_bytes());
        buf.push(b'=');
        buf.extend_from_slice(v.as_bytes());
        out.push(CString::new(buf).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "env entry contains interior NUL byte")
        })?);
    }
    Ok(out)
}

/// Spawn `cmd` with stdin/stdout/stderr attached to `/dev/null`, FDs closed, signals reset, and TCC disclaimed.
pub fn spawn_disclaimed(cmd: &Command) -> io::Result<DisclaimedChild> {
    let program = os_to_cstring(cmd.get_program())?;
    let mut arg_cstrings = Vec::new();
    arg_cstrings.push(program.clone());
    for arg in cmd.get_args() {
        arg_cstrings.push(os_to_cstring(arg)?);
    }
    let mut argv: Vec<*const c_char> = arg_cstrings.iter().map(|s| s.as_ptr()).collect();
    argv.push(ptr::null());

    let env_cstrings = build_envp(cmd)?;
    let mut envp: Vec<*const c_char> = env_cstrings.iter().map(|s| s.as_ptr()).collect();
    envp.push(ptr::null());

    let mut raw_attr: PosixSpawnAttr = ptr::null_mut();
    let rc = unsafe { posix_spawnattr_init(&mut raw_attr) };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc));
    }
    let mut attr = SpawnAttrGuard(raw_attr);

    let flags = POSIX_SPAWN_SETPGROUP
        | POSIX_SPAWN_SETSIGDEF
        | POSIX_SPAWN_SETSIGMASK
        | POSIX_SPAWN_CLOEXEC_DEFAULT;
    let rc = unsafe { posix_spawnattr_setflags(&mut attr.0, flags) };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc));
    }
    let rc = unsafe { posix_spawnattr_setpgroup(&mut attr.0, 0) };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc));
    }

    let mut empty_mask: libc::sigset_t = 0;
    let mut full_def: libc::sigset_t = 0;
    unsafe {
        libc::sigemptyset(&mut empty_mask);
        libc::sigfillset(&mut full_def);
        let _ = posix_spawnattr_setsigmask(&mut attr.0, &empty_mask);
        let _ = posix_spawnattr_setsigdefault(&mut attr.0, &full_def);
    }

    try_set_disclaim(&mut attr.0)?;

    let mut raw_actions: PosixSpawnFileActions = ptr::null_mut();
    let rc = unsafe { posix_spawn_file_actions_init(&mut raw_actions) };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc));
    }
    let mut actions = FileActionsGuard(raw_actions);

    let dev_null = c"/dev/null";
    for (fd, flag) in [(0, O_RDONLY), (1, O_WRONLY), (2, O_WRONLY)] {
        let rc = unsafe { posix_spawn_file_actions_addopen(&mut actions.0, fd, dev_null.as_ptr(), flag, 0) };
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc));
        }
    }
    if let Some(cwd) = cmd.get_current_dir() {
        let cwd_c = os_to_cstring(cwd.as_os_str())?;
        let rc = unsafe { posix_spawn_file_actions_addchdir_np(&mut actions.0, cwd_c.as_ptr()) };
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc));
        }
    }

    let mut pid: PidT = 0;
    let rc = unsafe {
        posix_spawn(
            &mut pid,
            program.as_ptr(),
            &actions.0,
            &attr.0,
            argv.as_ptr(),
            envp.as_ptr(),
        )
    };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc));
    }
    Ok(DisclaimedChild { pid, reaped: false, exit_code: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "C" {
        fn responsibility_get_pid_responsible_for_pid(pid: PidT) -> PidT;
        fn getpgid(pid: PidT) -> PidT;
        fn kill(pid: PidT, sig: c_int) -> c_int;
    }

    #[test]
    fn spawn_disclaimed_makes_child_its_own_tcc_responsible_process() {
        let mut cmd = Command::new("/bin/sleep");
        cmd.arg("5");
        let mut child = spawn_disclaimed(&cmd).expect("spawn /bin/sleep");
        let child_pid = child.id() as PidT;
        let responsible = unsafe { responsibility_get_pid_responsible_for_pid(child_pid) };
        let pgid = unsafe { getpgid(child_pid) };
        unsafe {
            let _ = kill(child_pid, 9);
        }
        let _ = child.wait();
        assert_eq!(
            responsible, child_pid,
            "disclaimed child must be its own TCC responsible process (not inherited from parent)"
        );
        assert_eq!(pgid, child_pid, "disclaimed child must lead its own process group");
    }

    #[test]
    fn spawn_disclaimed_propagates_args_env_overrides_and_removals() {
        let out_path = std::env::temp_dir().join(format!(
            "claude-shield-disclaim-test-{}.txt",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&out_path);

        let mut cmd = Command::new("/bin/sh");
        cmd.args([
            "-c",
            "printf '%s|%s|%s' \"$1\" \"$CS_TEST_SET\" \"${CS_TEST_REMOVED:-UNSET}\" > \"$2\"",
            "--",
            "hello",
            out_path.to_str().unwrap(),
        ]);
        cmd.env("CS_TEST_SET", "ok").env_remove("CS_TEST_REMOVED");

        let mut child = spawn_disclaimed(&cmd).expect("spawn /bin/sh");
        let code = child.wait().expect("wait child");
        assert_eq!(code, Some(0));

        let text = std::fs::read_to_string(&out_path).expect("read output");
        let _ = std::fs::remove_file(&out_path);
        assert_eq!(text, "hello|ok|UNSET");
    }
}
