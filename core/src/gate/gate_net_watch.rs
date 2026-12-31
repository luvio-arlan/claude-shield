//! OS-level socket/process inspection and kernel event pump for the 0ms gate supervisor.
//!
//! macOS uses direct libc/libproc/kqueue/PF_ROUTE calls (zero subprocess forks, zero idle CPU):
//! - `PF_ROUTE` wakes immediately on `utun*` or default-route changes;
//! - `EVFILT_PROC` (`NOTE_EXIT`) wakes immediately when a tracked proxy backend exits;
//! - `EVFILT_VNODE` wakes immediately when Clash Verge / Mihomo config or `cache.db` changes;
//! - `libproc` identifies listening backend PIDs/socket IDs and loopback client PIDs for audit logs.

#[cfg(not(windows))]
use crate::gate_audit::SourceProcessInfo;
#[cfg(not(windows))]
use std::collections::BTreeMap;
#[cfg(not(windows))]
use std::net::{Ipv4Addr, SocketAddr};
#[cfg(not(windows))]
use std::path::PathBuf;
#[cfg(not(windows))]
use std::sync::Arc;
#[cfg(not(windows))]
use tokio::sync::Notify;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendListenerIdentity {
    pub pid: u32,
    pub process: String,
    pub start_tvsec: u64,
    pub start_tvusec: u64,
    /// Kernel socket pointer (`psi.soi_so`) on macOS when available; distinguishes rebound sockets in the same PID.
    pub socket_id: u64,
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
    use std::thread::JoinHandle;

    const PROC_PIDLISTFDS: i32 = 1;
    const PROC_PIDTBSDINFO: i32 = 3;
    const PROC_PIDFDSOCKETINFO: i32 = 3;
    const PROX_FDTYPE_SOCKET: u32 = 2;
    const PROC_PIDPATHINFO_MAXSIZE: usize = 4096;

    const SOCKET_FDINFO_SIZE: usize = 792;
    const OFF_SOI_SO: usize = 160;
    const OFF_SOI_PROTOCOL: usize = 180;
    const OFF_SOI_FAMILY: usize = 184;
    const OFF_SOI_KIND: usize = 256;
    const OFF_INSI_FPORT: usize = 264;
    const OFF_INSI_LPORT: usize = 268;
    const OFF_TCPSI_STATE: usize = 344;

    const PROC_BSDINFO_SIZE: usize = 136;
    const OFF_PBI_START_TVSEC: usize = 120;
    const OFF_PBI_START_TVUSEC: usize = 128;

    const IPPROTO_TCP: i32 = 6;
    const AF_INET: i32 = 2;
    const AF_INET6: i32 = 30;
    const SOCKINFO_TCP: i32 = 2;
    const TSI_S_LISTEN: i32 = 1;

    const SOL_LOCAL: i32 = 0;
    const LOCAL_PEERPID: i32 = 2;

    const PF_ROUTE: i32 = 17;
    const SOCK_RAW: i32 = 3;
    const IFF_UP: u32 = 1;
    const IFF_RUNNING: u32 = 64;

    const EVFILT_READ: i16 = -1;
    const EVFILT_VNODE: i16 = -4;
    const EVFILT_PROC: i16 = -5;
    const EV_ADD: u16 = 1;
    const EV_DELETE: u16 = 2;
    const EV_ONESHOT: u16 = 16;
    const EV_CLEAR: u16 = 32;
    const NOTE_EXIT: u32 = 0x8000_0000;
    const NOTE_DELETE: u32 = 1;
    const NOTE_WRITE: u32 = 2;
    const NOTE_EXTEND: u32 = 4;
    const NOTE_ATTRIB: u32 = 8;
    const NOTE_RENAME: u32 = 32;
    const O_EVTONLY: i32 = 0x8000;
    const O_CLOEXEC: i32 = 0x0100_0000;
    const O_NONBLOCK: i32 = 0x0004;
    const F_SETFD: i32 = 2;
    const FD_CLOEXEC: i32 = 1;
    const F_GETFL: i32 = 3;
    const F_SETFL: i32 = 4;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct ProcFdInfo {
        proc_fd: i32,
        proc_fdtype: u32,
    }

    #[repr(C)]
    struct IfAddrs {
        ifa_next: *mut IfAddrs,
        ifa_name: *mut c_char,
        ifa_flags: u32,
        _pad: u32,
        ifa_addr: *mut SockAddrHeader,
    }

    #[repr(C)]
    struct SockAddrHeader {
        sa_len: u8,
        sa_family: u8,
        sa_data: [u8; 14],
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct KEvent {
        ident: usize,
        filter: i16,
        flags: u16,
        fflags: u32,
        data: isize,
        udata: *mut c_void,
    }

    #[repr(C)]
    struct Timespec {
        tv_sec: isize,
        tv_nsec: isize,
    }

    extern "C" {
        fn proc_listallpids(buffer: *mut c_void, buffersize: i32) -> i32;
        fn proc_pidpath(pid: i32, buffer: *mut c_void, buffersize: u32) -> i32;
        fn proc_pidinfo(pid: i32, flavor: i32, arg: u64, buffer: *mut c_void, buffersize: i32) -> i32;
        fn proc_pidfdinfo(pid: i32, fd: i32, flavor: i32, buffer: *mut c_void, buffersize: i32) -> i32;
        fn getsockopt(socket: i32, level: i32, option_name: i32, option_value: *mut c_void, option_len: *mut u32) -> i32;
        fn getifaddrs(ifap: *mut *mut IfAddrs) -> i32;
        fn freeifaddrs(ifa: *mut IfAddrs);
        fn socket(domain: i32, ty: i32, protocol: i32) -> i32;
        fn kqueue() -> i32;
        fn kevent(kq: i32, changelist: *const KEvent, nchanges: i32, eventlist: *mut KEvent, nevents: i32, timeout: *const Timespec) -> i32;
        fn pipe(fds: *mut i32) -> i32;
        fn open(path: *const c_char, oflag: i32, ...) -> i32;
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        fn read(fd: i32, buf: *mut c_void, count: usize) -> isize;
        fn write(fd: i32, buf: *const c_void, count: usize) -> isize;
        fn close(fd: i32) -> i32;
    }

    fn read_i32_ne(buf: &[u8], off: usize) -> i32 {
        i32::from_ne_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
    }

    fn read_u64_ne(buf: &[u8], off: usize) -> u64 {
        u64::from_ne_bytes([
            buf[off], buf[off + 1], buf[off + 2], buf[off + 3],
            buf[off + 4], buf[off + 5], buf[off + 6], buf[off + 7],
        ])
    }

    fn net_port(raw: i32) -> u16 {
        u16::from_be((raw & 0xffff) as u16)
    }

    fn process_basename(pid: i32) -> String {
        let mut buf = [0u8; PROC_PIDPATHINFO_MAXSIZE];
        let len = unsafe { proc_pidpath(pid, buf.as_mut_ptr().cast(), PROC_PIDPATHINFO_MAXSIZE as u32) };
        if len <= 0 {
            return format!("pid:{}", pid);
        }
        let path = String::from_utf8_lossy(&buf[..(len as usize).min(PROC_PIDPATHINFO_MAXSIZE)]);
        path.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or("unknown").to_string()
    }

    pub(crate) fn process_basename_for_pid(pid: i32) -> String {
        process_basename(pid)
    }

    pub fn pid_identity(pid: u32) -> Option<(u64, u64, String)> {
        let mut buf = [0u8; PROC_BSDINFO_SIZE];
        let rc = unsafe {
            proc_pidinfo(
                pid as i32,
                PROC_PIDTBSDINFO,
                0,
                buf.as_mut_ptr().cast(),
                PROC_BSDINFO_SIZE as i32,
            )
        };
        if rc < PROC_BSDINFO_SIZE as i32 {
            return None;
        }
        let sec = read_u64_ne(&buf, OFF_PBI_START_TVSEC);
        let usec = read_u64_ne(&buf, OFF_PBI_START_TVUSEC);
        Some((sec, usec, process_basename(pid as i32)))
    }

    pub fn unix_peer_pid(fd: i32) -> Option<u32> {
        let mut pid: i32 = 0;
        let mut len: u32 = std::mem::size_of::<i32>() as u32;
        let rc = unsafe { getsockopt(fd, SOL_LOCAL, LOCAL_PEERPID, (&mut pid as *mut i32).cast(), &mut len) };
        (rc == 0 && pid > 0).then_some(pid as u32)
    }

    fn list_all_pids() -> Vec<i32> {
        let est = unsafe { proc_listallpids(ptr::null_mut(), 0) };
        if est <= 0 {
            return Vec::new();
        }
        let cap = (est as usize).saturating_add(64);
        let mut pids = vec![0i32; cap];
        let bytes = (cap.saturating_mul(std::mem::size_of::<i32>())).min(i32::MAX as usize) as i32;
        let actual = unsafe { proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
        if actual <= 0 {
            return Vec::new();
        }
        pids.truncate((actual as usize).min(pids.len()));
        pids
    }

    fn scan_pid_tcp_sockets<F, T>(pid: i32, fds: &mut Vec<ProcFdInfo>, sock_buf: &mut [u8; SOCKET_FDINFO_SIZE], predicate: &mut F) -> Option<T>
    where
        F: FnMut(i32, u16, u16, i32, u64) -> Option<T>,
    {
        if pid <= 0 {
            return None;
        }
        let needed = unsafe { proc_pidinfo(pid, PROC_PIDLISTFDS, 0, ptr::null_mut(), 0) };
        if needed <= 0 {
            return None;
        }
        let count = (needed as usize / std::mem::size_of::<ProcFdInfo>()).saturating_add(16).min(8192);
        fds.resize(count, ProcFdInfo { proc_fd: 0, proc_fdtype: 0 });
        let bytes = (fds.len() * std::mem::size_of::<ProcFdInfo>()) as i32;
        let actual = unsafe { proc_pidinfo(pid, PROC_PIDLISTFDS, 0, fds.as_mut_ptr().cast(), bytes) };
        if actual <= 0 {
            return None;
        }
        let n = (actual as usize / std::mem::size_of::<ProcFdInfo>()).min(fds.len());
        for entry in &fds[..n] {
            if entry.proc_fdtype != PROX_FDTYPE_SOCKET {
                continue;
            }
            let rc = unsafe {
                proc_pidfdinfo(
                    pid,
                    entry.proc_fd,
                    PROC_PIDFDSOCKETINFO,
                    sock_buf.as_mut_ptr().cast(),
                    SOCKET_FDINFO_SIZE as i32,
                )
            };
            if rc < SOCKET_FDINFO_SIZE as i32 {
                continue;
            }
            let family = read_i32_ne(sock_buf, OFF_SOI_FAMILY);
            let proto = read_i32_ne(sock_buf, OFF_SOI_PROTOCOL);
            let kind = read_i32_ne(sock_buf, OFF_SOI_KIND);
            if (family != AF_INET && family != AF_INET6) || proto != IPPROTO_TCP || kind != SOCKINFO_TCP {
                continue;
            }
            let lport = net_port(read_i32_ne(sock_buf, OFF_INSI_LPORT));
            let fport = net_port(read_i32_ne(sock_buf, OFF_INSI_FPORT));
            let state = read_i32_ne(sock_buf, OFF_TCPSI_STATE);
            let socket_id = read_u64_ne(sock_buf, OFF_SOI_SO);
            if let Some(found) = predicate(pid, lport, fport, state, socket_id) {
                return Some(found);
            }
        }
        None
    }

    fn scan_tcp_sockets<F, T>(mut predicate: F) -> Option<T>
    where
        F: FnMut(i32, u16, u16, i32, u64) -> Option<T>,
    {
        let mut fds: Vec<ProcFdInfo> = Vec::with_capacity(256);
        let mut sock_buf = [0u8; SOCKET_FDINFO_SIZE];
        for pid in list_all_pids() {
            if let Some(found) = scan_pid_tcp_sockets(pid, &mut fds, &mut sock_buf, &mut predicate) {
                return Some(found);
            }
        }
        None
    }

    pub fn find_tcp_listener_process(port: u16) -> Option<BackendListenerIdentity> {
        use std::sync::atomic::AtomicU64;
        static LAST_LISTENER: AtomicU64 = AtomicU64::new(0);
        if port == 0 {
            return None;
        }
        if let Some(hit) = crate::pcb_watch::find_tcp_listener_via_pcblist_n(port) {
            LAST_LISTENER.store(((port as u64) << 32) | (hit.pid as u64), Ordering::Relaxed);
            return Some(hit);
        }
        let mut matcher = |pid: i32, lport: u16, _fport: u16, state: i32, socket_id: u64| {
            if lport == port && state == TSI_S_LISTEN {
                let (sec, usec, process) = pid_identity(pid as u32)
                    .unwrap_or_else(|| (0, 0, process_basename(pid)));
                Some(BackendListenerIdentity {
                    pid: pid as u32,
                    process,
                    start_tvsec: sec,
                    start_tvusec: usec,
                    socket_id,
                })
            } else {
                None
            }
        };
        let packed = LAST_LISTENER.load(Ordering::Relaxed);
        let cached_port = (packed >> 32) as u16;
        let cached_pid = (packed & 0xffff_ffff) as i32;
        if cached_port == port && cached_pid > 0 {
            let mut fds = Vec::with_capacity(128);
            let mut sock_buf = [0u8; SOCKET_FDINFO_SIZE];
            if let Some(hit) = scan_pid_tcp_sockets(cached_pid, &mut fds, &mut sock_buf, &mut matcher) {
                return Some(hit);
            }
        }
        let found = scan_tcp_sockets(matcher);
        if let Some(ref hit) = found {
            LAST_LISTENER.store(((port as u64) << 32) | (hit.pid as u64), Ordering::Relaxed);
        }
        found
    }

    pub(crate) fn owns_tcp_pair(pid: i32, local: u16, remote: u16) -> bool {
        let mut fds = Vec::with_capacity(128);
        let mut buf = [0u8; SOCKET_FDINFO_SIZE];
        scan_pid_tcp_sockets(pid, &mut fds, &mut buf, &mut |_, lp, rp, _, _| {
            (lp == local && rp == remote).then_some(())
        }).is_some()
    }

    pub fn lookup_tcp_client_process(
        client_port: u16,
        server_port: u16,
        peer_addr: Option<SocketAddr>,
    ) -> Option<SourceProcessInfo> {
        if client_port == 0 || server_port == 0 {
            return None;
        }
        // During reconnect bursts the same client often retries. A PID is only a
        // hint: confirm both live socket ports before reusing it for attribution.
        static LAST_CLIENT: AtomicI32 = AtomicI32::new(0);
        let cached = LAST_CLIENT.load(Ordering::Relaxed);
        let resolved = if cached > 1 && owns_tcp_pair(cached, client_port, server_port) {
            Some(cached as u32)
        } else {
            crate::pcb_watch::lookup_tcp_client_via_pcblist_n(client_port, server_port)
        };
        if let Some(pid) = resolved {
            LAST_CLIENT.store(pid as i32, Ordering::Relaxed);
            return Some(SourceProcessInfo {
                pid,
                process: process_basename(pid as i32),
                peer_addr: peer_addr.map(|a| a.to_string()),
            });
        }
        scan_tcp_sockets(|pid, lport, fport, _state, _socket_id| {
            if lport == client_port && fport == server_port {
                LAST_CLIENT.store(pid, Ordering::Relaxed);
                Some(SourceProcessInfo {
                    pid: pid as u32,
                    process: process_basename(pid),
                    peer_addr: peer_addr.map(|a| a.to_string()),
                })
            } else {
                None
            }
        })
    }

    /// Enumerate all `UP + RUNNING` interfaces with an IPv4 address (zero subprocess fork).
    pub(crate) fn active_ipv4_interfaces() -> Vec<(String, Ipv4Addr)> {
        let mut out = Vec::new();
        let mut head: *mut IfAddrs = ptr::null_mut();
        if unsafe { getifaddrs(&mut head) } != 0 || head.is_null() {
            return out;
        }
        let mut cur = head;
        while !cur.is_null() {
            let ifa = unsafe { &*cur };
            cur = ifa.ifa_next;
            let active = (ifa.ifa_flags & (IFF_UP | IFF_RUNNING)) == (IFF_UP | IFF_RUNNING);
            if !active || ifa.ifa_name.is_null() || ifa.ifa_addr.is_null() {
                continue;
            }
            let Ok(name) = unsafe { CStr::from_ptr(ifa.ifa_name) }.to_str() else {
                continue;
            };
            let sa = unsafe { &*ifa.ifa_addr };
            if i32::from(sa.sa_family) == AF_INET {
                let ip = Ipv4Addr::new(sa.sa_data[2], sa.sa_data[3], sa.sa_data[4], sa.sa_data[5]);
                out.push((name.to_string(), ip));
            }
        }
        unsafe { freeifaddrs(head) };
        out
    }

    /// Snapshot all `UP + RUNNING` `utun*` interfaces that carry at least one IPv4 address.
    pub fn snapshot_utun_ipv4() -> BTreeMap<String, Vec<Ipv4Addr>> {
        let mut out: BTreeMap<String, Vec<Ipv4Addr>> = BTreeMap::new();
        for (name, ip) in active_ipv4_interfaces() {
            if !name.starts_with("utun") {
                continue;
            }
            let entry = out.entry(name).or_default();
            if !entry.contains(&ip) {
                entry.push(ip);
            }
        }
        for ips in out.values_mut() {
            ips.sort();
        }
        out
    }

    pub(super) fn route_change(message: &[u8]) -> bool {
        // PF_ROUTE also reports read-only lookups and misses. They can arrive
        // faster than a TLS verification finishes, even on a stable route.
        let [lo, hi, version, kind, ..] = message else { return true };
        usize::from(u16::from_ne_bytes([*lo, *hi])) != message.len()
            || i32::from(*version) != libc::RTM_VERSION
            || !matches!(i32::from(*kind), libc::RTM_GET | libc::RTM_GET2 | libc::RTM_MISS)
    }

    fn set_nonblocking(fd: i32) {
        let flags = unsafe { fcntl(fd, F_GETFL) };
        if flags >= 0 {
            let _ = unsafe { fcntl(fd, F_SETFL, flags | O_NONBLOCK) };
        }
    }

    fn set_cloexec(fd: i32) {
        let _ = unsafe { fcntl(fd, F_SETFD, FD_CLOEXEC) };
    }

    pub struct KernelEventPump {
        ctrl_write_fd: i32,
        target_pid: Arc<AtomicI32>,
        stopped: Arc<AtomicBool>,
        handle: Option<JoinHandle<()>>,
    }

    impl KernelEventPump {
        pub fn start(wake: Arc<Notify>, vnode_paths: Vec<PathBuf>) -> Option<Self> {
            let kq = unsafe { kqueue() };
            if kq < 0 {
                return None;
            }
            set_cloexec(kq);
            let mut pipe_fds = [-1i32; 2];
            if unsafe { pipe(pipe_fds.as_mut_ptr()) } != 0 {
                unsafe { close(kq) };
                return None;
            }
            let (ctrl_read, ctrl_write) = (pipe_fds[0], pipe_fds[1]);
            set_cloexec(ctrl_read);
            set_cloexec(ctrl_write);
            set_nonblocking(ctrl_read);
            set_nonblocking(ctrl_write);

            let route_fd = unsafe { socket(PF_ROUTE, SOCK_RAW, 0) };
            if route_fd >= 0 {
                set_cloexec(route_fd);
                set_nonblocking(route_fd);
            }

            let target_pid = Arc::new(AtomicI32::new(0));
            let stopped = Arc::new(AtomicBool::new(false));
            let tp_clone = Arc::clone(&target_pid);
            let st_clone = Arc::clone(&stopped);

            let handle = std::thread::Builder::new()
                .name("shield-gate-kqueue".to_string())
                .spawn(move || {
                    let mut vnode_fds: Vec<(PathBuf, i32)> = Vec::new();
                    let mut pending_reopen: Vec<(PathBuf, u8)> = Vec::new();
                    let mut initial = vec![KEvent {
                        ident: ctrl_read as usize,
                        filter: EVFILT_READ,
                        flags: EV_ADD | EV_CLEAR,
                        ..Default::default()
                    }];
                    if route_fd >= 0 {
                        initial.push(KEvent {
                            ident: route_fd as usize,
                            filter: EVFILT_READ,
                            flags: EV_ADD | EV_CLEAR,
                            ..Default::default()
                        });
                    }
                    let vnode_mask = NOTE_WRITE | NOTE_DELETE | NOTE_RENAME | NOTE_EXTEND | NOTE_ATTRIB;
                    for path in vnode_paths {
                        if let Ok(cstr) = CString::new(path.as_os_str().as_bytes()) {
                            let fd = unsafe { open(cstr.as_ptr(), O_EVTONLY | O_CLOEXEC) };
                            if fd >= 0 {
                                vnode_fds.push((path, fd));
                                initial.push(KEvent {
                                    ident: fd as usize,
                                    filter: EVFILT_VNODE,
                                    flags: EV_ADD | EV_CLEAR,
                                    fflags: vnode_mask,
                                    ..Default::default()
                                });
                            }
                        }
                    }
                    let _ = unsafe {
                        kevent(kq, initial.as_ptr(), initial.len() as i32, ptr::null_mut(), 0, ptr::null())
                    };

                    let mut watched_pid: i32 = 0;
                    let mut events = [KEvent::default(); 16];
                    let mut drain = [0u8; 4096];
                    let retry_ts = Timespec { tv_sec: 0, tv_nsec: 150_000_000 };

                    while !st_clone.load(Ordering::Acquire) {
                        let ts_ptr = if pending_reopen.is_empty() { ptr::null() } else { &retry_ts };
                        let n = unsafe {
                            kevent(kq, ptr::null(), 0, events.as_mut_ptr(), events.len() as i32, ts_ptr)
                        };
                        if n < 0 {
                            let err = std::io::Error::last_os_error();
                            if err.kind() == std::io::ErrorKind::Interrupted {
                                continue;
                            }
                            break;
                        }
                        let mut should_wake = false;
                        if !pending_reopen.is_empty() {
                            let mut still_pending = Vec::new();
                            for (path, attempts) in pending_reopen.drain(..) {
                                let opened = CString::new(path.as_os_str().as_bytes())
                                    .ok()
                                    .map(|c| unsafe { open(c.as_ptr(), O_EVTONLY | O_CLOEXEC) })
                                    .unwrap_or(-1);
                                if opened >= 0 {
                                    let add = KEvent {
                                        ident: opened as usize,
                                        filter: EVFILT_VNODE,
                                        flags: EV_ADD | EV_CLEAR,
                                        fflags: vnode_mask,
                                        ..Default::default()
                                    };
                                    if unsafe { kevent(kq, &add, 1, ptr::null_mut(), 0, ptr::null()) } == 0 {
                                        vnode_fds.push((path, opened));
                                        should_wake = true;
                                    } else {
                                        unsafe { close(opened) };
                                    }
                                } else if attempts < 20 {
                                    still_pending.push((path, attempts + 1));
                                }
                            }
                            pending_reopen = still_pending;
                        }
                        for ev in &events[..(n as usize).min(events.len())] {
                            if ev.filter == EVFILT_READ && ev.ident == ctrl_read as usize {
                                while unsafe { read(ctrl_read, drain.as_mut_ptr().cast(), drain.len()) } > 0 {}
                                let next_pid = tp_clone.load(Ordering::Acquire);
                                if next_pid != watched_pid {
                                    if watched_pid > 0 {
                                        let del = KEvent {
                                            ident: watched_pid as usize,
                                            filter: EVFILT_PROC,
                                            flags: EV_DELETE,
                                            ..Default::default()
                                        };
                                        let _ = unsafe { kevent(kq, &del, 1, ptr::null_mut(), 0, ptr::null()) };
                                    }
                                    watched_pid = 0;
                                    if next_pid > 0 {
                                        let add = KEvent {
                                            ident: next_pid as usize,
                                            filter: EVFILT_PROC,
                                            flags: EV_ADD | EV_ONESHOT,
                                            fflags: NOTE_EXIT,
                                            ..Default::default()
                                        };
                                        if unsafe { kevent(kq, &add, 1, ptr::null_mut(), 0, ptr::null()) } == 0 {
                                            watched_pid = next_pid;
                                        } else {
                                            should_wake = true;
                                        }
                                    }
                                }
                            } else if ev.filter == EVFILT_READ && route_fd >= 0 && ev.ident == route_fd as usize {
                                loop {
                                    let len = unsafe { read(route_fd, drain.as_mut_ptr().cast(), drain.len()) };
                                    if len <= 0 { break; }
                                    should_wake |= route_change(&drain[..len as usize]);
                                }
                            } else if ev.filter == EVFILT_PROC {
                                watched_pid = 0;
                                should_wake = true;
                            } else if ev.filter == EVFILT_VNODE {
                                should_wake = true;
                                if (ev.fflags & (NOTE_DELETE | NOTE_RENAME)) != 0 {
                                    if let Some(pos) = vnode_fds.iter().position(|(_, fd)| *fd as usize == ev.ident) {
                                        let (path, old_fd) = vnode_fds.swap_remove(pos);
                                        unsafe { close(old_fd) };
                                        let new_fd = CString::new(path.as_os_str().as_bytes())
                                            .ok()
                                            .map(|c| unsafe { open(c.as_ptr(), O_EVTONLY | O_CLOEXEC) })
                                            .unwrap_or(-1);
                                        if new_fd >= 0 {
                                            let add = KEvent {
                                                ident: new_fd as usize,
                                                filter: EVFILT_VNODE,
                                                flags: EV_ADD | EV_CLEAR,
                                                fflags: vnode_mask,
                                                ..Default::default()
                                            };
                                            if unsafe { kevent(kq, &add, 1, ptr::null_mut(), 0, ptr::null()) } == 0 {
                                                vnode_fds.push((path, new_fd));
                                            } else {
                                                unsafe { close(new_fd) };
                                                pending_reopen.push((path, 0));
                                            }
                                        } else {
                                            pending_reopen.push((path, 0));
                                        }
                                    }
                                }
                            }
                        }
                        if should_wake {
                            wake.notify_one();
                        }
                    }

                    for (_, fd) in vnode_fds {
                        unsafe { close(fd) };
                    }
                    if route_fd >= 0 {
                        unsafe { close(route_fd) };
                    }
                    unsafe {
                        close(ctrl_read);
                        close(kq);
                    }
                });
            let handle = match handle {
                Ok(h) => h,
                Err(_) => {
                    if route_fd >= 0 {
                        unsafe { close(route_fd) };
                    }
                    unsafe {
                        close(ctrl_read);
                        close(ctrl_write);
                        close(kq);
                    }
                    return None;
                }
            };

            Some(Self { ctrl_write_fd: ctrl_write, target_pid, stopped, handle: Some(handle) })
        }

        pub fn watch_pid(&self, pid: Option<u32>) {
            let next = pid.and_then(|p| i32::try_from(p).ok()).unwrap_or(0);
            if self.target_pid.swap(next, Ordering::AcqRel) != next {
                let b = [1u8];
                let _ = unsafe { write(self.ctrl_write_fd, b.as_ptr().cast(), 1) };
            }
        }
    }

    impl Drop for KernelEventPump {
        fn drop(&mut self) {
            self.stopped.store(true, Ordering::Release);
            let b = [0u8];
            let _ = unsafe { write(self.ctrl_write_fd, b.as_ptr().cast(), 1) };
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
            unsafe { close(self.ctrl_write_fd) };
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) use macos::{active_ipv4_interfaces, owns_tcp_pair, process_basename_for_pid};
#[cfg(target_os = "macos")]
pub use macos::{
    find_tcp_listener_process, lookup_tcp_client_process, pid_identity, snapshot_utun_ipv4,
    unix_peer_pid, KernelEventPump,
};

#[cfg(windows)]
pub use crate::platform::windows::net_watch_win::{
    find_tcp_listener_process, lookup_tcp_client_process, pid_identity, snapshot_utun_ipv4,
    KernelEventPump,
};

#[cfg(not(any(target_os = "macos", windows)))]
pub fn find_tcp_listener_process(_port: u16) -> Option<BackendListenerIdentity> { None }

#[cfg(not(any(target_os = "macos", windows)))]
pub fn lookup_tcp_client_process(_client_port: u16, _server_port: u16, peer_addr: Option<SocketAddr>) -> Option<SourceProcessInfo> {
    peer_addr.map(|a| SourceProcessInfo { pid: 0, process: "unknown".into(), peer_addr: Some(a.to_string()) })
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn pid_identity(_pid: u32) -> Option<(u64, u64, String)> { None }

#[cfg(all(unix, not(target_os = "macos")))]
pub fn unix_peer_pid(_fd: i32) -> Option<u32> { None }

#[cfg(not(any(target_os = "macos", windows)))]
pub fn snapshot_utun_ipv4() -> BTreeMap<String, Vec<Ipv4Addr>> { BTreeMap::new() }

#[cfg(not(any(target_os = "macos", windows)))]
pub struct KernelEventPump;

#[cfg(not(any(target_os = "macos", windows)))]
impl KernelEventPump {
    pub fn start(_wake: Arc<Notify>, _vnode_paths: Vec<PathBuf>) -> Option<Self> { Some(Self) }
    pub fn watch_pid(&self, _pid: Option<u32>) {}
}

#[cfg(test)]
#[cfg(target_os = "macos")]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};

    #[test]
    fn route_queries_cannot_starve_exit_checks() {
        let message = |kind: i32| [4, 0, libc::RTM_VERSION as u8, kind as u8];
        for kind in [libc::RTM_GET, libc::RTM_GET2, libc::RTM_MISS] {
            assert!(!macos::route_change(&message(kind)));
        }
        for kind in [libc::RTM_ADD, libc::RTM_DELETE, libc::RTM_CHANGE, libc::RTM_IFINFO,
                     libc::RTM_NEWADDR, libc::RTM_DELADDR, 255] {
            assert!(macos::route_change(&message(kind)));
        }
        assert!(macos::route_change(&[1]));
        assert!(macos::route_change(&[4, 0, 0, 4]));
    }

    #[test]
    fn libproc_resolves_local_listener_and_client_process_on_loopback() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let found = find_tcp_listener_process(port).expect("listener pid");
        assert_eq!(found.pid, std::process::id());
        assert_ne!(found.socket_id, 0);

        let cli = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let (srv, peer) = listener.accept().expect("accept");
        let src = lookup_tcp_client_process(peer.port(), port, Some(peer)).expect("client pid");
        assert_eq!(src.pid, std::process::id());
        assert!(!src.process.is_empty());
        assert_eq!(lookup_tcp_client_process(peer.port(), port, Some(peer)), Some(src));
        assert!(!owns_tcp_pair(std::process::id() as i32, peer.port(), peer.port()));
        drop(srv);
        drop(cli);
    }

    #[tokio::test]
    async fn kqueue_proc_exit_wakes_immediately_when_child_dies() {
        let wake = Arc::new(Notify::new());
        let pump = KernelEventPump::start(Arc::clone(&wake), Vec::new()).expect("pump");
        let mut child = std::process::Command::new("/bin/sleep").arg("10").spawn().expect("spawn");
        pump.watch_pid(Some(child.id()));
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        let _ = child.kill();
        let _ = child.wait();
        let woken = tokio::time::timeout(std::time::Duration::from_secs(1), wake.notified()).await;
        assert!(woken.is_ok(), "EVFILT_PROC NOTE_EXIT must wake within 1s");
    }
}
