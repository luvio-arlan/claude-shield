//! On macOS, upstream 0 explicitly selects a system VPN. Never fall back to an unbound socket.
pub const UNAVAILABLE: &str =
    "系统 VPN 无法连通 Claude。请只保留一个已连接的 IPv4 VPN，再重新检测。";

pub fn valid_upstream(port: u16, gate: u16) -> bool {
    port != gate && (port != 0 || cfg!(target_os = "macos"))
}

#[cfg(target_os = "macos")]
fn select_interface(mut names: impl Iterator<Item = String>) -> Result<String, &'static str> {
    match (names.next(), names.next()) {
        (Some(name), None)
            if name
                .strip_prefix("utun")
                .is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())) =>
        {
            Ok(name)
        }
        _ => Err(UNAVAILABLE),
    }
}

pub fn interface() -> Result<String, &'static str> {
    #[cfg(target_os = "macos")]
    {
        select_interface(crate::gate_net_watch::snapshot_utun_ipv4().into_keys())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err(UNAVAILABLE)
    }
}

#[cfg(target_os = "macos")]
fn public_v4(addr: &std::net::SocketAddr) -> bool {
    addr.is_ipv4() && crate::fs_atomic::is_public_global_ip(addr.ip())
}

// Probe URLs are fixed public endpoints. Do not follow redirects to literal IPs,
// which bypass reqwest's resolver; filter DNS answers before dialing as well.
#[cfg(target_os = "macos")]
struct PublicV4(String);

// Resolve over HTTPS inside the selected tunnel. A fixed bootstrap address
// avoids recursively falling back to the host resolver. No redirects or retries
// through another interface when the tunnel is unavailable.
#[cfg(target_os = "macos")]
fn dns_answers(body: &[u8], host: &str, port: u16) -> Option<Vec<std::net::SocketAddr>> {
    let json: serde_json::Value = serde_json::from_slice(body).ok()?;
    if json["Status"] != 0 || json["TC"] != false || json["Question"][0]["type"] != 1
        || !json["Question"][0]["name"].as_str()?.trim_end_matches('.').eq_ignore_ascii_case(host.trim_end_matches('.')) {
        return None;
    }
    let addresses: Vec<_> = json["Answer"].as_array()?.iter()
        .filter(|rr| rr["type"] == 1)
        .filter_map(|rr| rr["data"].as_str()?.parse::<std::net::Ipv4Addr>().ok())
        .map(|ip| std::net::SocketAddr::from((ip, port)))
        .filter(public_v4).collect();
    (!addresses.is_empty()).then_some(addresses)
}

#[cfg(target_os = "macos")]
async fn tunnel_answers(iface: &str, host: &str, port: u16) -> Option<Vec<std::net::SocketAddr>> {
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        let addr = std::net::SocketAddr::new(ip, port);
        return public_v4(&addr).then_some(vec![addr]);
    }
    if !host.contains('.') || host.ends_with(".local") || host.len() > 254
        || !host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')) { return None; }
    let client = reqwest::Client::builder().no_proxy().interface(iface)
        .resolve("cloudflare-dns.com", std::net::SocketAddr::from(([1, 1, 1, 1], 443)))
        .redirect(reqwest::redirect::Policy::none()).timeout(std::time::Duration::from_secs(3))
        .build().ok()?;
    let response = client.get("https://cloudflare-dns.com/dns-query")
        .query(&[("name", host), ("type", "A")]).header("Accept", "application/dns-json")
        .send().await.ok()?.error_for_status().ok()?;
    let bytes = crate::probe::read_bounded_bytes(response, 65536).await?;
    dns_answers(&bytes, host, port)
}

#[cfg(target_os = "macos")]
impl reqwest::dns::Resolve for PublicV4 {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let iface = self.0.clone();
        Box::pin(async move {
            let addrs = tunnel_answers(&iface, name.as_str(), 0).await
                .ok_or_else(|| std::io::Error::other(UNAVAILABLE))?;
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

pub fn client(port: u16) -> Result<reqwest::ClientBuilder, String> {
    if port == 0 {
        #[cfg(target_os = "macos")]
        {
            let iface = interface()?;
            return Ok(reqwest::Client::builder().no_proxy().interface(&iface)
                .dns_resolver(std::sync::Arc::new(PublicV4(iface)))
                .redirect(reqwest::redirect::Policy::none()));
        }
        #[cfg(not(target_os = "macos"))]
        return Err(UNAVAILABLE.into());
    }
    let proxy =
        reqwest::Proxy::all(format!("http://127.0.0.1:{port}")).map_err(|e| e.to_string())?;
    Ok(reqwest::Client::builder().proxy(proxy))
}

pub type Route = std::collections::BTreeMap<String, Vec<std::net::Ipv4Addr>>;

/// In proxy mode, do not force a successful web trace over a tunnel the system
/// would not have selected. UDP connect asks the kernel for its preferred local
/// address without sending data. Pin the checked A record for the actual TLS dial.
#[cfg(target_os = "macos")]
fn route_source(addr: std::net::SocketAddr) -> Option<std::net::Ipv4Addr> {
    let socket = std::net::UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(addr).ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(source) => Some(source),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn selected_tunnel(route: &Route, source: Option<std::net::Ipv4Addr>) -> Option<String> {
    let ip = source?;
    select_interface(route.iter().filter(|(_, ips)| ips.contains(&ip)).map(|(name, _)| name.clone())).ok()
}

#[cfg(target_os = "macos")]
fn service_tunnel(route: &Route, source: Option<std::net::Ipv4Addr>, addr: std::net::SocketAddr) -> Option<String> {
    let source = source?;
    let iface = selected_tunnel(route, Some(source))?;
    let std::net::IpAddr::V4(target) = addr.ip() else { return None };
    // Fake-IP is a synthetic destination, never an exit. Only the two fixed HTTPS
    // probes may use it, on a matching utun. General VPN dials stay public-only.
    let synthetic = |ip: std::net::Ipv4Addr| matches!(ip.octets(), [198, 18 | 19, _, _]);
    let local = route.values().any(|ips| ips.contains(&target));
    (addr.port() == 443 && !local && (public_v4(&addr) || (synthetic(target) && synthetic(source))))
        .then_some(iface)
}

#[cfg(target_os = "macos")]
pub(crate) async fn confirm_default_service(route: &Route, url: &str, timeout: std::time::Duration) -> Option<crate::probe::ChannelProbe> {
    if !matches!(url, crate::service_route::WEB_TRACE | crate::service_route::API_TRACE) { return None; }
    let url = reqwest::Url::parse(url).ok()?;
    let host = url.host_str()?;
    let resolver = selected_tunnel(route, route_source(std::net::SocketAddr::from(([1, 1, 1, 1], 443))))?;
    let answers = tunnel_answers(&resolver, host, 443).await?;
    let mut checked = None;
    for addr in answers {
        let iface = service_tunnel(route, route_source(addr), addr)?;
        if iface != resolver { return None; }
        if checked.get_or_insert((addr, iface.clone())).1 != iface { return None; }
    }
    let (addr, iface) = checked?;
    if *route != crate::gate_net_watch::snapshot_utun_ipv4() { return None; }
    let client = reqwest::Client::builder().no_proxy().interface(&iface).resolve(host, addr)
        .redirect(reqwest::redirect::Policy::none()).timeout(timeout).build().ok()?;
    let web = crate::service_route::read_service_trace(&client, url.as_str()).await;
    (service_tunnel(route, route_source(addr), addr)? == iface).then_some(web)
}

pub async fn dial(
    host: &str,
    port: u16,
    timeout: std::time::Duration,
    route: Route,
) -> Result<(tokio::net::TcpStream, Vec<u8>), String> {
    #[cfg(target_os = "macos")]
    {
        let stream = tokio::time::timeout(timeout, connect(host, port, &route))
            .await
            .map_err(|_| "系统 VPN 连接超时")??;
        Ok((stream, Vec::new()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (host, port, timeout, route);
        Err(UNAVAILABLE.into())
    }
}

#[cfg(target_os = "macos")]
async fn connect(host: &str, port: u16, route: &Route) -> Result<tokio::net::TcpStream, String> {
    use std::{ffi::CString, num::NonZeroU32};
    if port == 0 {
        return Err(UNAVAILABLE.into());
    }
    let selected = select_interface(route.keys().cloned())?;
    if *route != crate::gate_net_watch::snapshot_utun_ipv4() { return Err(UNAVAILABLE.into()); }
    let addresses = tunnel_answers(&selected, host, port).await.ok_or(UNAVAILABLE)?;
    let name = CString::new(selected.as_str()).map_err(|_| UNAVAILABLE)?;
    for addr in addresses.into_iter().filter(public_v4) {
        if *route != crate::gate_net_watch::snapshot_utun_ipv4() {
            return Err(UNAVAILABLE.into());
        }
        // SAFETY: name is NUL-terminated and remains live throughout the call.
        let index =
            NonZeroU32::new(unsafe { libc::if_nametoindex(name.as_ptr()) }).ok_or(UNAVAILABLE)?;
        let socket = tokio::net::TcpSocket::new_v4().map_err(|e| e.to_string())?;
        socket2::SockRef::from(&socket)
            .bind_device_by_index_v4(Some(index))
            .map_err(|_| UNAVAILABLE)?;
        if let Ok(stream) = socket.connect(addr).await {
            if *route != crate::gate_net_watch::snapshot_utun_ipv4() {
                crate::gate_policy::abort_tcp_stream(stream);
                return Err(UNAVAILABLE.into());
            }
            let _ = stream.set_nodelay(true);
            return Ok(stream);
        }
    }
    Err(UNAVAILABLE.into())
}

#[cfg(test)]
#[cfg(target_os = "macos")]
mod tests {
    use super::*;

    #[test]
    fn vpn_requires_one_numbered_utun() {
        assert_eq!(
            select_interface(["utun10".into()].into_iter()).unwrap(),
            "utun10"
        );
        for names in [
            vec![],
            vec!["en0"],
            vec!["utun"],
            vec!["utun0x"],
            vec!["utun0", "utun1"],
        ] {
            assert!(select_interface(names.into_iter().map(String::from)).is_err());
        }
    }

    #[test]
    fn system_confirmation_requires_the_default_route_to_select_the_tunnel() {
        let source = std::net::Ipv4Addr::new(10, 0, 0, 1);
        let mut route = Route::from([("utun4".into(), vec![source])]);
        assert_eq!(selected_tunnel(&route, Some(source)).as_deref(), Some("utun4"));
        assert!(selected_tunnel(&route, None).is_none());
        let second = std::net::Ipv4Addr::new(192, 168, 1, 3);
        assert!(selected_tunnel(&route, Some(second)).is_none());
        route.insert("utun5".into(), vec![second]);
        assert_eq!(selected_tunnel(&route, Some(second)).as_deref(), Some("utun5"));
        route.insert("utun5".into(), vec![source]);
        assert!(selected_tunnel(&route, Some(source)).is_none());
    }

    #[test]
    fn fake_ip_service_traces_require_the_matching_tunnel() {
        let fake = "198.18.0.1".parse().unwrap();
        let other = "10.93.0.2".parse().unwrap();
        let route = Route::from([("utun5".into(), vec![fake]), ("utun6".into(), vec![other])]);
        for target in ["198.18.0.59:443", "198.18.0.55:443", "198.19.0.2:443"] {
            let dest = target.parse().unwrap();
            assert_eq!(service_tunnel(&route, Some(fake), dest).as_deref(), Some("utun5"));
            assert!(service_tunnel(&route, Some(other), dest).is_none());
            assert!(service_tunnel(&route, None, dest).is_none());
            assert!(!public_v4(&dest));
        }
        for target in ["198.18.0.1:443", "198.18.0.59:80", "127.0.0.1:443", "192.168.0.1:443", "169.254.169.254:443"] {
            assert!(service_tunnel(&route, Some(fake), target.parse().unwrap()).is_none());
        }
        assert_eq!(service_tunnel(&route, Some(other), "30.100.0.77:443".parse().unwrap()).as_deref(), Some("utun6"));
    }

    #[test]
    fn tunnel_answers_require_matching_complete_public_records() {
        let body = br#"{"Status":0,"TC":false,"Question":[{"type":1,"name":"example.org."}],"Answer":[{"type":1,"data":"127.0.0.1"},{"type":1,"data":"1.1.1.1"}]}"#;
        assert_eq!(dns_answers(body, "example.org", 443).unwrap(), vec![std::net::SocketAddr::from(([1,1,1,1],443))]);
        assert!(dns_answers(body, "other.org", 443).is_none());
        assert!(dns_answers(b"{}", "example.org", 443).is_none());
    }

    #[test]
    fn vpn_filters_each_resolved_target() {
        let answers = [
            "127.0.0.1:80",
            "10.0.0.1:443",
            "169.254.169.254:80",
            "100.64.0.1:443",
            "198.18.0.1:443",
            "[::ffff:127.0.0.1]:443",
            "[2606:4700:4700::1111]:443",
            "1.1.1.1:443",
        ];
        let allowed: Vec<_> = answers
            .iter()
            .map(|a| a.parse().unwrap())
            .filter(public_v4)
            .collect();
        assert_eq!(
            allowed,
            ["1.1.1.1:443".parse::<std::net::SocketAddr>().unwrap()]
        );
    }
}
