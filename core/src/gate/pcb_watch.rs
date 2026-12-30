//! Proxy-agnostic kernel TCP listener & network topology fingerprinting.
//!
//! Uses unprivileged macOS `sysctl("net.inet.tcp.pcblist_n")` so root-owned proxy
//! daemons (Clearpath, Clash Verge Service, Surge, sing-box, etc.) expose their exact
//! PID and monotonic kernel `so_gencnt` in a single ~0.2ms syscall with zero forks.

use crate::gate_net_watch::BackendListenerIdentity;
use std::collections::BTreeMap;
use std::net::Ipv4Addr;

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use std::ffi::{c_char, c_void};
    use std::ptr;

    const XSO_SOCKET: u32 = 0x001;
    const XSO_INPCB: u32 = 0x010;
    const XSO_TCPCB: u32 = 0x020;
    const TCPS_LISTEN: i32 = 1;

    const OFF_XSO_SO: usize = 8;
    const OFF_SO_LAST_PID: usize = 68;
    const OFF_SO_GENCNT: usize = 76;
    const MIN_XSOCKET_N_LEN: usize = 84;

    const OFF_INP_FPORT: usize = 16;
    const OFF_INP_LPORT: usize = 18;
    const MIN_XINPCB_N_LEN: usize = 20;

    const OFF_TCP_T_STATE: usize = 36;
    const MIN_XTCPCB_N_LEN: usize = 40;

    const MAX_PCBLIST_BYTES: usize = 32 * 1024 * 1024;

    extern "C" {
        fn sysctlbyname(
            name: *const c_char,
            oldp: *mut c_void,
            oldlenp: *mut usize,
            newp: *mut c_void,
            newlen: usize,
        ) -> i32;
    }

    fn read_u16_be(buf: &[u8], off: usize) -> Option<u16> {
        let s = buf.get(off..off + 2)?;
        Some(u16::from_be_bytes([s[0], s[1]]))
    }

    fn read_u32_ne(buf: &[u8], off: usize) -> Option<u32> {
        let s = buf.get(off..off + 4)?;
        Some(u32::from_ne_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_i32_ne(buf: &[u8], off: usize) -> Option<i32> {
        let s = buf.get(off..off + 4)?;
        Some(i32::from_ne_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_u64_ne(buf: &[u8], off: usize) -> Option<u64> {
        let s = buf.get(off..off + 8)?;
        Some(u64::from_ne_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
    }

    /// Parse raw `net.inet.tcp.pcblist_n` buffer for a `TCPS_LISTEN` socket on `port`.
    /// Returns `(pid, socket_generation)` where `socket_generation` changes on any socket rebind.
    pub(crate) fn parse_listener_from_pcblist_n(data: &[u8], port: u16) -> Option<(u32, u64)> {
        if port == 0 || data.len() < 24 {
            return None;
        }
        let xig_len = read_u32_ne(data, 0)? as usize;
        if xig_len < 16 || xig_len >= data.len() {
            return None;
        }
        let mut off = xig_len;
        let mut cur_so: Option<(u32, u64)> = None;
        let mut cur_inp: Option<(u16, u16)> = None;
        let mut best: Option<(u32, u64)> = None;

        while off + 8 <= data.len() {
            let rlen = read_u32_ne(data, off)? as usize;
            let rkind = read_u32_ne(data, off + 4)?;
            if rlen < 8 || off.checked_add(rlen).is_none_or(|end| end > data.len()) {
                break;
            }
            if rlen == xig_len && off + rlen == data.len() {
                break;
            }
            let rec = &data[off..off + rlen];
            match rkind {
                XSO_SOCKET if rec.len() >= MIN_XSOCKET_N_LEN => {
                    let pid = read_i32_ne(rec, OFF_SO_LAST_PID).unwrap_or(0);
                    let gencnt = read_u64_ne(rec, OFF_SO_GENCNT).unwrap_or(0);
                    let so_ptr = read_u64_ne(rec, OFF_XSO_SO).unwrap_or(0);
                    let sock_id = if gencnt != 0 { gencnt } else { so_ptr };
                    cur_so = (pid > 0).then_some((pid as u32, sock_id));
                }
                XSO_INPCB if rec.len() >= MIN_XINPCB_N_LEN => {
                    let fport = read_u16_be(rec, OFF_INP_FPORT).unwrap_or(u16::MAX);
                    let lport = read_u16_be(rec, OFF_INP_LPORT).unwrap_or(0);
                    cur_inp = Some((fport, lport));
                }
                XSO_TCPCB => {
                    if rec.len() >= MIN_XTCPCB_N_LEN && read_i32_ne(rec, OFF_TCP_T_STATE).unwrap_or(-1) == TCPS_LISTEN {
                        if let (Some(cand), Some((0, lport))) = (cur_so, cur_inp) {
                            if lport == port && best.is_none_or(|b| cand < b) {
                                best = Some(cand);
                            }
                        }
                    }
                    cur_so = None;
                    cur_inp = None;
                }
                _ => {}
            }
            let aligned = (rlen.checked_add(7)?) & !7;
            off = off.checked_add(aligned)?;
        }
        best
    }

    pub(super) fn parse_client_from_pcblist_n(data: &[u8], client_port: u16, server_port: u16) -> Option<u32> {
        if client_port == 0 || server_port == 0 || data.len() < 24 {
            return None;
        }
        let xig_len = read_u32_ne(data, 0)? as usize;
        if xig_len < 16 || xig_len >= data.len() {
            return None;
        }
        let mut off = xig_len;
        let mut cur_pid: Option<u32> = None;
        let mut ports_match = false;
        while off + 8 <= data.len() {
            let rlen = read_u32_ne(data, off)? as usize;
            let rkind = read_u32_ne(data, off + 4)?;
            if rlen < 8 || off.checked_add(rlen).is_none_or(|end| end > data.len()) {
                break;
            }
            if rlen == xig_len && off + rlen == data.len() {
                break;
            }
            let rec = &data[off..off + rlen];
            match rkind {
                XSO_SOCKET if rec.len() >= MIN_XSOCKET_N_LEN => {
                    let pid = read_i32_ne(rec, OFF_SO_LAST_PID).unwrap_or(0);
                    cur_pid = (pid > 0).then_some(pid as u32);
                }
                XSO_INPCB if rec.len() >= MIN_XINPCB_N_LEN => {
                    let fport = read_u16_be(rec, OFF_INP_FPORT).unwrap_or(0);
                    let lport = read_u16_be(rec, OFF_INP_LPORT).unwrap_or(0);
                    ports_match = lport == client_port && fport == server_port;
                }
                // Darwin can emit INPCB before SOCKET. Pair only within a complete TCP record.
                XSO_TCPCB => {
                    if ports_match && rec.len() >= MIN_XTCPCB_N_LEN {
                        if let Some(pid) = cur_pid { return Some(pid); }
                    }
                    cur_pid = None;
                    ports_match = false;
                }
                _ => {}
            }
            let aligned = (rlen.checked_add(7)?) & !7;
            off = off.checked_add(aligned)?;
        }
        None
    }

    fn with_pcblist_n_buffer<R>(f: impl FnOnce(&[u8]) -> Option<R>) -> Option<R> {
        static SCRATCH: std::sync::OnceLock<std::sync::Mutex<Vec<u8>>> = std::sync::OnceLock::new();
        let mut needed: usize = 0;
        let rc = unsafe {
            sysctlbyname(c"net.inet.tcp.pcblist_n".as_ptr(), ptr::null_mut(), &mut needed, ptr::null_mut(), 0)
        };
        if rc != 0 || needed == 0 || needed > MAX_PCBLIST_BYTES {
            return None;
        }
        let cap = needed.saturating_add(64 * 1024).min(MAX_PCBLIST_BYTES);
        let mut buf = SCRATCH.get_or_init(|| std::sync::Mutex::new(Vec::new())).lock().ok()?;
        if buf.len() < cap {
            buf.resize(cap, 0);
        }
        let mut actual = buf.len();
        let rc2 = unsafe {
            sysctlbyname(c"net.inet.tcp.pcblist_n".as_ptr(), buf.as_mut_ptr().cast(), &mut actual, ptr::null_mut(), 0)
        };
        if rc2 != 0 || actual == 0 {
            return None;
        }
        let len = actual.min(buf.len());
        let res = f(&buf[..len]);
        if buf.capacity() > 4 * 1024 * 1024 && len < 1024 * 1024 {
            buf.truncate(len);
            buf.shrink_to(1024 * 1024);
        }
        res
    }

    pub fn lookup_tcp_client_via_pcblist_n(client_port: u16, server_port: u16) -> Option<u32> {
        with_pcblist_n_buffer(|buf| parse_client_from_pcblist_n(buf, client_port, server_port))
    }

    pub fn find_tcp_listener_via_pcblist_n(port: u16) -> Option<BackendListenerIdentity> {
        if port == 0 {
            return None;
        }
        let (pid, socket_id) = with_pcblist_n_buffer(|buf| parse_listener_from_pcblist_n(buf, port))?;
        let (sec, usec, process) = crate::gate_net_watch::pid_identity(pid)
            .unwrap_or_else(|| (0, 0, crate::gate_net_watch::process_basename_for_pid(pid as i32)));
        Some(BackendListenerIdentity {
            pid,
            process,
            start_tvsec: sec,
            start_tvusec: usec,
            socket_id,
        })
    }

    fn extract_utun_interfaces(
        topo: &BTreeMap<String, Vec<Ipv4Addr>>,
    ) -> BTreeMap<String, Vec<Ipv4Addr>> {
        topo.iter()
            .filter(|(name, _)| name.starts_with("utun"))
            .map(|(name, ips)| (name.to_owned(), ips.to_vec()))
            .collect()
    }

    pub fn snapshot_interfaces_ipv4() -> (BTreeMap<String, Vec<Ipv4Addr>>, BTreeMap<String, Vec<Ipv4Addr>>) {
        let mut topo: BTreeMap<String, Vec<Ipv4Addr>> = BTreeMap::new();
        for (name, ip) in crate::gate_net_watch::active_ipv4_interfaces() {
            if name.starts_with("lo") || ip.is_loopback() {
                continue;
            }
            let te = topo.entry(name).or_default();
            if !te.contains(&ip) {
                te.push(ip);
            }
        }
        for ips in topo.values_mut() {
            ips.sort();
        }
        let utun = extract_utun_interfaces(&topo);
        (utun, topo)
    }

    pub fn snapshot_network_topology_ipv4() -> BTreeMap<String, Vec<Ipv4Addr>> {
        snapshot_interfaces_ipv4().1
    }
}

#[cfg(target_os = "macos")]
pub use macos::{
    find_tcp_listener_via_pcblist_n, lookup_tcp_client_via_pcblist_n, snapshot_interfaces_ipv4,
    snapshot_network_topology_ipv4,
};

#[cfg(windows)]
pub fn find_tcp_listener_via_pcblist_n(port: u16) -> Option<BackendListenerIdentity> {
    crate::platform::windows::net_watch_win::find_tcp_listener_process(port)
}

#[cfg(windows)]
pub fn snapshot_interfaces_ipv4() -> (BTreeMap<String, Vec<Ipv4Addr>>, BTreeMap<String, Vec<Ipv4Addr>>) {
    crate::platform::windows::net_watch_win::snapshot_interfaces_ipv4()
}

#[cfg(windows)]
pub fn snapshot_network_topology_ipv4() -> BTreeMap<String, Vec<Ipv4Addr>> {
    snapshot_interfaces_ipv4().1
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn find_tcp_listener_via_pcblist_n(_port: u16) -> Option<BackendListenerIdentity> {
    None
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn snapshot_interfaces_ipv4() -> (BTreeMap<String, Vec<Ipv4Addr>>, BTreeMap<String, Vec<Ipv4Addr>>) {
    let u = crate::gate_net_watch::snapshot_utun_ipv4();
    (u.clone(), u)
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn snapshot_network_topology_ipv4() -> BTreeMap<String, Vec<Ipv4Addr>> {
    crate::gate_net_watch::snapshot_utun_ipv4()
}

#[cfg(test)]
#[cfg(target_os = "macos")]
mod tests {
    use super::macos::parse_listener_from_pcblist_n;
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn pcblist_n_finds_live_listener_and_detects_rebind_generation() {
        let l1 = TcpListener::bind("127.0.0.1:0").expect("bind 1");
        let port1 = l1.local_addr().expect("addr 1").port();
        let id1 = find_tcp_listener_via_pcblist_n(port1).expect("pcblist_n listener 1");
        assert_eq!(id1.pid, std::process::id());
        assert_ne!(id1.socket_id, 0);
        assert!(!id1.process.is_empty());

        let l2 = TcpListener::bind("127.0.0.1:0").expect("bind 2");
        let port2 = l2.local_addr().expect("addr 2").port();
        let id2 = find_tcp_listener_via_pcblist_n(port2).expect("pcblist_n listener 2");
        assert_eq!(id2.pid, std::process::id());
        assert_ne!(id2.socket_id, id1.socket_id, "distinct listeners must yield distinct kernel generations");
        drop(l1);
        drop(l2);
    }

    #[test]
    fn client_pid_pairs_ports_and_owner_in_both_darwin_orders() {
        let record = |kind: u32| {
            let mut bytes = vec![0; 104];
            bytes[..4].copy_from_slice(&104u32.to_ne_bytes());
            bytes[4..8].copy_from_slice(&kind.to_ne_bytes());
            bytes
        };
        let mut socket = record(1);
        socket[68..72].copy_from_slice(&987i32.to_ne_bytes());
        let mut ports = record(16);
        ports[16..18].copy_from_slice(&17897u16.to_be_bytes());
        ports[18..20].copy_from_slice(&48201u16.to_be_bytes());
        let tcp = record(32);
        for pair in [[&ports, &socket], [&socket, &ports]] {
            let mut data = vec![0; 24];
            data[..4].copy_from_slice(&24u32.to_ne_bytes());
            for item in pair { data.extend_from_slice(item); }
            assert_eq!(macos::parse_client_from_pcblist_n(&data, 48201, 17897), None);
            data.extend_from_slice(&tcp);
            assert_eq!(macos::parse_client_from_pcblist_n(&data, 48201, 17897), Some(987));
            assert_eq!(macos::parse_client_from_pcblist_n(&data, 17897, 48201), None);
        }
    }

    #[test]
    fn pcblist_n_parser_rejects_malformed_or_truncated_buffers() {
        assert!(parse_listener_from_pcblist_n(&[], 7897).is_none());
        assert!(parse_listener_from_pcblist_n(&[0u8; 32], 7897).is_none());
        let mut bad = vec![0u8; 64];
        bad[0..4].copy_from_slice(&24u32.to_ne_bytes());
        bad[24..28].copy_from_slice(&4u32.to_ne_bytes()); // rlen < 8
        assert!(parse_listener_from_pcblist_n(&bad, 7897).is_none());
    }

    #[test]
    fn topology_snapshot_excludes_loopback() {
        let topo = snapshot_network_topology_ipv4();
        assert!(!topo.contains_key("lo0"));
        for ips in topo.values() {
            assert!(ips.iter().all(|ip| !ip.is_loopback()));
        }
    }
}
