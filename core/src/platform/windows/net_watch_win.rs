//! Event-driven Windows network adapter, TUN interface, TCP listener/client PID, and proxy config watcher.

use crate::gate_audit::SourceProcessInfo;
use crate::gate_net_watch::BackendListenerIdentity;
use std::collections::BTreeMap;
use std::ffi::{c_void, CStr};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};
use tokio::sync::Notify;
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    CancelMibChangeNotify2, GetAdaptersAddresses, GetExtendedTcpTable, NotifyIpInterfaceChange,
    GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, IF_TYPE_TUNNEL,
    IP_ADAPTER_ADDRESSES_LH, MIB_IPINTERFACE_ROW, MIB_NOTIFICATION_TYPE, MIB_TCPROW_OWNER_PID,
    MIB_TCPTABLE_OWNER_PID, TCP_TABLE_CLASS, TCP_TABLE_OWNER_PID_CONNECTIONS,
    TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_UNSPEC, SOCKADDR_IN};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

const IF_TYPE_PROP_VIRTUAL: u32 = 53;
const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
const MAX_ADAPTER_BUF: u32 = 2 * 1024 * 1024;
const MAX_TCP_TABLE_BUF: u32 = 4 * 1024 * 1024;

unsafe fn pwstr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while len < 512 && unsafe { *ptr.add(len) } != 0 {
        len += 1;
    }
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, len) })
}

fn is_tun_adapter(if_type: u32, desc_lower: &str, friendly_lower: &str) -> bool {
    if if_type == IF_TYPE_TUNNEL {
        return true;
    }
    let matches_keyword = |s: &str| {
        s.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "tun")
            || ["wintun", "wireguard", "mihomo", "clash", "sing", "clearpath", "tun adapter"]
                .iter()
                .any(|kw| s.contains(kw))
    };
    (if_type == IF_TYPE_PROP_VIRTUAL || if_type != IF_TYPE_SOFTWARE_LOOPBACK)
        && (matches_keyword(desc_lower) || matches_keyword(friendly_lower))
}

/// Single-pass Windows adapter enumeration returning `(tun_interfaces, all_topology_interfaces)`.
pub fn snapshot_interfaces_ipv4() -> (BTreeMap<String, Vec<Ipv4Addr>>, BTreeMap<String, Vec<Ipv4Addr>>) {
    let mut raw_ifaces: BTreeMap<String, (Vec<Ipv4Addr>, bool)> = BTreeMap::new();
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size: u32 = 32 * 1024;
    let mut buf: Vec<u64> = Vec::new();
    let mut rc = 111u32;
    for _ in 0..3 {
        if size == 0 || size > MAX_ADAPTER_BUF {
            return (BTreeMap::new(), BTreeMap::new());
        }
        buf.resize((size as usize).div_ceil(8), 0u64);
        rc = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_INET),
                flags,
                null_mut(),
                buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(),
                &mut size,
            )
        };
        if rc == 0 {
            break;
        }
    }
    if rc != 0 {
        return (BTreeMap::new(), BTreeMap::new());
    }

    let mut cur = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    while !cur.is_null() {
        let ad = unsafe { &*cur };
        cur = ad.Next;
        if ad.OperStatus != IfOperStatusUp || ad.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
            continue;
        }
        let name = if !ad.AdapterName.is_null() {
            unsafe { CStr::from_ptr(ad.AdapterName.cast()) }.to_string_lossy().into_owned()
        } else {
            unsafe { pwstr_to_string(ad.FriendlyName) }
        };
        if name.is_empty() {
            continue;
        }
        let desc = unsafe { pwstr_to_string(ad.Description) }.to_ascii_lowercase();
        let friendly = unsafe { pwstr_to_string(ad.FriendlyName) }.to_ascii_lowercase();
        let is_tun = is_tun_adapter(ad.IfType, &desc, &friendly);

        let mut ips = Vec::new();
        let mut uni = ad.FirstUnicastAddress;
        while !uni.is_null() {
            let ua = unsafe { &*uni };
            uni = ua.Next;
            let sa_ptr = ua.Address.lpSockaddr;
            if !sa_ptr.is_null() && ua.Address.iSockaddrLength as usize >= size_of::<SOCKADDR_IN>() {
                let sin = unsafe { &*sa_ptr.cast::<SOCKADDR_IN>() };
                if sin.sin_family == AF_INET {
                    let octets = unsafe {
                        std::ptr::read_unaligned((&raw const sin.sin_addr).cast::<[u8; 4]>())
                    };
                    let ip = Ipv4Addr::from(octets);
                    if !ip.is_loopback() && !ip.is_unspecified() && !ips.contains(&ip) {
                        ips.push(ip);
                    }
                }
            }
        }
        if !ips.is_empty() {
            ips.sort();
            raw_ifaces.insert(name, (ips, is_tun));
        }
    }
    split_tun_and_topo(raw_ifaces)
}

fn split_tun_and_topo(
    raw: BTreeMap<String, (Vec<Ipv4Addr>, bool)>,
) -> (BTreeMap<String, Vec<Ipv4Addr>>, BTreeMap<String, Vec<Ipv4Addr>>) {
    raw.into_iter().fold(
        (BTreeMap::new(), BTreeMap::new()),
        |(mut tun, mut topo), (name, (ips, is_tun))| {
            if is_tun {
                tun.insert(name.to_owned(), ips.to_vec());
            }
            topo.insert(name, ips);
            (tun, topo)
        },
    )
}

pub fn snapshot_utun_ipv4() -> BTreeMap<String, Vec<Ipv4Addr>> {
    snapshot_interfaces_ipv4().0
}

fn read_tcp_rows(class: TCP_TABLE_CLASS) -> Vec<MIB_TCPROW_OWNER_PID> {
    let mut size: u32 = 16 * 1024;
    let mut buf: Vec<u32> = Vec::new();
    for _ in 0..3 {
        if size == 0 || size > MAX_TCP_TABLE_BUF {
            return Vec::new();
        }
        buf.resize((size as usize).div_ceil(4), 0u32);
        let rc = unsafe {
            GetExtendedTcpTable(
                buf.as_mut_ptr().cast(),
                &mut size,
                0,
                u32::from(AF_INET),
                class,
                0,
            )
        };
        if rc == 0 {
            let table = unsafe { &*buf.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>() };
            let count = table.dwNumEntries as usize;
            let max_rows = (buf.len() * 4).saturating_sub(4) / size_of::<MIB_TCPROW_OWNER_PID>();
            let actual = count.min(max_rows);
            let slice = unsafe { std::slice::from_raw_parts(table.table.as_ptr(), actual) };
            return slice.to_vec();
        }
    }
    Vec::new()
}

pub fn pid_identity(pid: u32) -> Option<(u64, u64, String)> {
    if pid == 0 {
        return None;
    }
    let path = super::proc_win::exec_path_of(pid).unwrap_or_else(|| format!("pid:{pid}"));
    let process = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
    let mut create = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return Some((0, 0, process));
    }
    let ok = unsafe { GetProcessTimes(h, &mut create, &mut exit, &mut kernel, &mut user) };
    unsafe { CloseHandle(h) };
    if ok == 0 {
        return Some((0, 0, process));
    }
    let ticks = (u64::from(create.dwHighDateTime) << 32) | u64::from(create.dwLowDateTime);
    Some((ticks / 10_000_000, (ticks % 10_000_000) / 10, process))
}

pub fn find_tcp_listener_process(port: u16) -> Option<BackendListenerIdentity> {
    if port == 0 {
        return None;
    }
    for row in read_tcp_rows(TCP_TABLE_OWNER_PID_LISTENER) {
        let lport = u16::from_be((row.dwLocalPort & 0xffff) as u16);
        if lport == port && row.dwOwningPid > 0 {
            let (sec, usec, process) =
                pid_identity(row.dwOwningPid).unwrap_or_else(|| (0, 0, format!("pid:{}", row.dwOwningPid)));
            return Some(BackendListenerIdentity {
                pid: row.dwOwningPid,
                process,
                start_tvsec: sec,
                start_tvusec: usec,
                socket_id: 0,
            });
        }
    }
    None
}

pub fn lookup_tcp_client_process(
    client_port: u16,
    server_port: u16,
    peer_addr: Option<SocketAddr>,
) -> Option<SourceProcessInfo> {
    if client_port == 0 || server_port == 0 {
        return None;
    }
    for row in read_tcp_rows(TCP_TABLE_OWNER_PID_CONNECTIONS) {
        let lport = u16::from_be((row.dwLocalPort & 0xffff) as u16);
        let fport = u16::from_be((row.dwRemotePort & 0xffff) as u16);
        if lport == client_port && fport == server_port && row.dwOwningPid > 0 {
            let process = pid_identity(row.dwOwningPid)
                .map(|(_, _, p)| p)
                .unwrap_or_else(|| format!("pid:{}", row.dwOwningPid));
            return Some(SourceProcessInfo {
                pid: row.dwOwningPid,
                process,
                peer_addr: peer_addr.map(|a| a.to_string()),
            });
        }
    }
    peer_addr.map(|a| SourceProcessInfo { pid: 0, process: "unknown".into(), peer_addr: Some(a.to_string()) })
}

struct NotifyCtx {
    wake: Arc<Notify>,
}

unsafe extern "system" fn on_ip_change(
    ctx: *const c_void,
    _: *const MIB_IPINTERFACE_ROW,
    _: MIB_NOTIFICATION_TYPE,
) {
    if !ctx.is_null() {
        let c = unsafe { &*ctx.cast::<NotifyCtx>() };
        c.wake.notify_one();
    }
}

pub struct KernelEventPump {
    mib_handle: usize,
    ctx_ptr: usize,
    target_pid: Arc<AtomicU32>,
    stopped: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl KernelEventPump {
    pub fn start(wake: Arc<Notify>, vnode_paths: Vec<PathBuf>) -> Option<Self> {
        let ctx = Box::new(NotifyCtx { wake: Arc::clone(&wake) });
        let ctx_raw = Box::into_raw(ctx);
        let mut mib_handle: HANDLE = null_mut();
        let rc = unsafe {
            NotifyIpInterfaceChange(
                AF_UNSPEC,
                Some(on_ip_change),
                ctx_raw.cast(),
                false,
                &mut mib_handle,
            )
        };
        let (mib_usize, ctx_usize) = if rc == 0 && !mib_handle.is_null() {
            (mib_handle as usize, ctx_raw as usize)
        } else {
            unsafe { drop(Box::from_raw(ctx_raw)) };
            (0, 0)
        };

        let target_pid = Arc::new(AtomicU32::new(0));
        let stopped = Arc::new(AtomicBool::new(false));
        let tp = Arc::clone(&target_pid);
        let st = Arc::clone(&stopped);
        let handle = thread::Builder::new()
            .name("shield-gate-winwatch".into())
            .spawn(move || {
                let stamp = |p: &std::path::Path| -> Option<SystemTime> {
                    std::fs::metadata(p).ok().and_then(|m| m.modified().ok())
                };
                let mut stamps: Vec<(PathBuf, Option<SystemTime>)> =
                    vnode_paths.into_iter().map(|p| { let s = stamp(&p); (p, s) }).collect();
                let mut last_pid = 0u32;
                while !st.load(Ordering::Acquire) {
                    thread::sleep(Duration::from_millis(350));
                    if st.load(Ordering::Acquire) {
                        break;
                    }
                    let mut changed = false;
                    for (path, prev) in &mut stamps {
                        let cur = stamp(path);
                        if cur != *prev {
                            *prev = cur;
                            changed = true;
                        }
                    }
                    let pid = tp.load(Ordering::Acquire);
                    if pid != 0 && pid == last_pid && super::proc_win::exec_path_of(pid).is_none() {
                        last_pid = 0;
                        changed = true;
                    } else {
                        last_pid = pid;
                    }
                    if changed {
                        wake.notify_one();
                    }
                }
            })
            .ok();

        Some(Self {
            mib_handle: mib_usize,
            ctx_ptr: ctx_usize,
            target_pid,
            stopped,
            handle,
        })
    }

    pub fn watch_pid(&self, pid: Option<u32>) {
        self.target_pid.store(pid.unwrap_or(0), Ordering::Release);
    }
}

impl Drop for KernelEventPump {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        if self.mib_handle != 0 {
            unsafe {
                let _ = CancelMibChangeNotify2(self.mib_handle as HANDLE);
            }
        }
        if self.ctx_ptr != 0 {
            unsafe {
                drop(Box::from_raw(self.ctx_ptr as *mut NotifyCtx));
            }
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
