use std::collections::BTreeSet;
use std::fmt::{self, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Default)]
pub struct WfpRuleSpec {
    pub expected_ip: Option<Ipv4Addr>,
    pub proxy_port: u16,
    pub gate_port: u16,
    pub proxy_app_paths: BTreeSet<String>,
    pub tunnels: BTreeSet<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WfpRuleDescriptor {
    pub weight: u8,
    pub permit: bool,
    pub ipv6: bool,
    pub network: Option<(IpAddr, u8)>,
    pub transport: Option<(u8, u16)>,
    pub application: Option<String>,
    pub interface: Option<u64>,
}

impl fmt::Display for WfpRuleDescriptor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} outbound IPv{}",
            self.weight,
            if self.permit { "permit" } else { "block" },
            if self.ipv6 { 6 } else { 4 }
        )?;
        if let Some((ip, prefix)) = self.network {
            write!(f, " to {ip}/{prefix}")?;
        }
        if let Some((proto, port)) = self.transport {
            write!(
                f,
                " {} port {port}",
                if proto == 17 { "UDP" } else { "TCP" }
            )?;
        }
        if let Some(path) = &self.application {
            write!(f, " app {path:?}")?;
        }
        if let Some(luid) = self.interface {
            write!(f, " interface LUID {luid}")?;
        }
        Ok(())
    }
}

pub fn public_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_documentation()
        || a == 0
        || a >= 224
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && (c == 0 || c == 2))
        || (a == 192 && b == 88 && c == 99)
        || (a == 198 && (18..=19).contains(&b)))
}

/// Major domestic & public DoH IPv4 endpoints blocked on physical NICs (outside TUN & proxy apps).
/// `1.1.1.1` is intentionally excluded so TUN-off exit probes can still verify direct connectivity.
pub const DOH_RESOLVER_IPV4: [[u8; 4]; 16] = [
    [223, 5, 5, 5],
    [223, 6, 6, 6],
    [119, 29, 29, 29],
    [119, 28, 28, 28],
    [1, 12, 12, 12],
    [120, 53, 53, 53],
    [180, 184, 1, 1],
    [180, 184, 2, 2],
    [8, 8, 8, 8],
    [8, 8, 4, 4],
    [9, 9, 9, 9],
    [149, 112, 112, 112],
    [208, 67, 222, 222],
    [208, 67, 220, 220],
    [94, 140, 14, 14],
    [94, 140, 15, 15],
];

pub fn build_rule_plan(s: &WfpRuleSpec) -> Vec<WfpRuleDescriptor> {
    let mut plan = Vec::new();
    let mut add =
        |weight, permit, ipv6, network, transport, application: Option<&String>, interface| {
            plan.push(WfpRuleDescriptor {
                weight,
                permit,
                ipv6,
                network,
                transport,
                application: application.cloned(),
                interface,
            });
        };
    let loop4 = Some((IpAddr::from([127, 0, 0, 0]), 8));
    let loop6 = Some((Ipv6Addr::LOCALHOST.into(), 128));
    for (v6, net) in [(false, loop4), (true, loop6)] {
        add(15, true, v6, net, None, None, None);
    }
    let _ = (s.proxy_port, s.gate_port);
    for (first, prefix) in [(0xfe80, 10), (0xff02, 16)] {
        add(
            14,
            true,
            true,
            Some((Ipv6Addr::new(first, 0, 0, 0, 0, 0, 0, 0).into(), prefix)),
            None,
            None,
            None,
        );
    }
    add(13, false, true, None, None, None, None);
    let dns = [(17, 53), (17, 853), (6, 53), (6, 853)];
    for path in &s.proxy_app_paths {
        for port in [(17, 443), (17, 8443), (6, 443), (6, 8443)].into_iter().chain(dns) {
            add(12, true, false, None, Some(port), Some(path), None);
        }
    }
    if let Some(ip) = s.expected_ip.filter(|ip| public_ipv4(*ip)) {
        add(
            11,
            true,
            false,
            Some((ip.into(), 32)),
            Some((17, 443)),
            None,
            None,
        );
    }
    for port in [443, 8443, 3478, 3479, 5349, 5350].into_iter().chain(19302..=19309) {
        add(10, false, false, None, Some((17, port)), None, None);
    }
    for port in [3478, 3479, 5349, 5350] {
        add(10, false, false, None, Some((6, port)), None, None);
    }
    for (addr, prefix) in [
        ([127, 0, 0, 0], 8),
        ([10, 0, 0, 0], 8),
        ([172, 16, 0, 0], 12),
        ([192, 168, 0, 0], 16),
        ([198, 18, 0, 0], 15),
    ] {
        for port in dns {
            add(
                9,
                true,
                false,
                Some((addr.into(), prefix)),
                Some(port),
                None,
                None,
            );
        }
    }
    for &luid in &s.tunnels {
        add(8, true, false, None, None, None, Some(luid));
    }
    for port in dns {
        add(7, false, false, None, Some(port), None, None);
    }
    for ip in DOH_RESOLVER_IPV4 {
        add(7, false, false, Some((ip.into(), 32)), Some((6, 443)), None, None);
    }
    plan
}

pub fn render_rules_summary(spec: &WfpRuleSpec) -> String {
    let plan = build_rule_plan(spec);
    let mut out = format!("Claude Shield WFP — {} filters\n", plan.len());
    for rule in plan {
        let _ = writeln!(out, "{rule}");
    }
    out
}

pub fn rules_content_hash(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf29ce484222325u64, |hash, b| {
        (hash ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order_and_coverage() {
        let spec = WfpRuleSpec {
            proxy_port: 7897,
            gate_port: 17897,
            expected_ip: Some(Ipv4Addr::from([1, 1, 1, 1])),
            tunnels: BTreeSet::from([22]),
            proxy_app_paths: BTreeSet::from(["mihomo.exe".into()]),
        };
        let rules = build_rule_plan(&spec);
        assert!(rules.windows(2).all(|p| p[0].weight >= p[1].weight));
        assert_eq!(
            (7..=15)
                .map(|w| rules.iter().filter(|r| r.weight == w).count())
                .collect::<Vec<_>>(),
            [20, 1, 20, 18, 1, 8, 1, 2, 2]
        );
        let tun = rules.iter().find(|r| r.interface == Some(22)).unwrap();
        for rule in rules
            .iter()
            .filter(|r| !r.permit && (r.ipv6 || r.weight == 10))
        {
            assert!(rule.weight > tun.weight);
        }
        assert!(rules.iter().any(|r| r.permit && r.weight == 12 && r.transport == Some((6, 443)) && r.application.is_some()));
        let doh_blocks: Vec<_> = rules.iter().filter(|r| !r.permit && r.weight == 7 && r.transport == Some((6, 443))).collect();
        assert_eq!(doh_blocks.len(), DOH_RESOLVER_IPV4.len());
        assert!(doh_blocks.iter().all(|r| r.weight < tun.weight));
        assert_eq!(render_rules_summary(&spec).lines().count(), rules.len() + 1);
    }
    #[test]
    fn hash_and_exit_validation() {
        assert_eq!(rules_content_hash("hello"), "a430d84680aabd0b");
        for ip in [
            "127.0.0.1",
            "198.18.1.1",
            "100.64.1.1",
            "203.0.113.1",
            "224.0.0.1",
        ] {
            assert!(!public_ipv4(ip.parse().unwrap()));
        }
    }
}
