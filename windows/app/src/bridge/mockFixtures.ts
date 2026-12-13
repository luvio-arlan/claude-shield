import { type LocalDefenseAudit, type PfGuardStatus, type PhoneCheckSession, type ProfileStoreSnapshot, type PurityReport, type ShieldEvent, type TelemetryJson } from "@/types/core";
import { riskLevelForScore } from "@/types/helpers";

export const nowSec = () => Math.floor(Date.now() / 1000);

export function defaultDefenses(): LocalDefenseAudit {
  return {
    oauth_locked: true,
    original_hidden: true,
    original_app_exposed: false,
    hide_original_enabled: true,
    sandbox_enabled: true,
    telemetry_disabled: true,
    desktop_pid: "18420",
    desktop_pids: ["18420"],
    desktop_proxy_bound: true,
    desktop_bypass_locked: true,
    desktop_quic_disabled: true,
    desktop_webrtc_locked: true,
    active_cli_pids: ["24190"],
    unprotected_cli_pids: [],
    unprotected_cli_details: [],
    cli_ready: true,
    login_item_enabled: true,
    daily_patrol_enabled: true,
    gate_running: true,
    gate_mode: "open",
    pf_guard_configured: true,
    usage: null,
  };
}

export function defaultTelemetry(ip = "45.77.128.42", port = 7897, tz = "America/Los_Angeles"): TelemetryJson {
  return {
    expected_ip: ip,
    proxy_port: port,
    target_tz: tz,
    region_short: "LA",
    region_full: "Los Angeles",
    proxy: {
      ip,
      latency_ms: 142,
      colo: "LAX",
      loc: "US",
      tls: "TLSv1.3",
      http: "http/2",
      warp: "off",
      reachable: true,
    },
    tun: {
      ip,
      latency_ms: 148,
      colo: "LAX",
      loc: "US",
      tls: "TLSv1.3",
      http: "http/2",
      warp: "off",
      reachable: true,
    },
    claude_edge: {
      ip,
      latency_ms: 144,
      colo: "LAX",
      loc: "US",
      tls: "TLSv1.3",
      http: "http/2",
      warp: "off",
      reachable: true,
    },
    api_latency: {
      warm_rtt_ms: 168,
      cold_connect_ms: 312,
      jitter_ms: 11,
      status_code: 200,
      p95_rtt_ms: 214,
      sample_age_secs: 6,
      recent_rtts: [182, 174, 169, 172, 165, 168, 176, 162, 171, 166, 170, 164, 169, 167, 173, 168],
      grade: "S",
    },
    defenses: defaultDefenses(),
    checked_at: "14:32:08",
  };
}

export function defaultPurity(ip = "45.77.128.42", tz = "America/Los_Angeles"): PurityReport {
  return {
    checked_at: "14:32:08",
    exit_ip: ip,
    expected_ip: ip,
    claude_edge_ip: ip,
    tun_ip: ip,
    dual_channel_match: true,
    claude_edge_match: true,
    country_code: "US",
    country: "United States",
    region: "California",
    city: "Los Angeles",
    isp: "AT&T Residential Fiber",
    asn: "AS7018",
    ip_type: "原生静态 ISP",
    is_residential: true,
    is_hosting: false,
    is_proxy_or_vpn: false,
    is_tor: false,
    is_broadcast: false,
    is_anycast: false,
    is_blacklisted: false,
    region_supported: true,
    ip_timezone: tz,
    target_timezone: tz,
    timezone_aligned: true,
    claude_colo: "LAX",
    claude_tls: "TLSv1.3",
    claude_warp: "off",
    scamalytics_score: 4,
    ippure_fraud_score: 8,
    proxycheck_risk: 0,
    ipquery_risk: 2,
    combined_fraud_score: 3,
    dns_proxy: { ip: "172.64.36.1", geo: "US", leaked: false },
    dns_tun: { ip: "172.64.36.2", geo: "US", leaked: false },
    dns_leak: false,
    dns_ecs_leak: false,
    ipv6_leak: false,
    ipv6_exposed_ip: null,
    purity_score: 96,
    grade: "S",
    verdict: "原生住宅级高纯净出口",
    risk_headline: "放心用吧：网络环境几乎挑不出毛病，从网络这一层看，被风控的可能性很低。",
    factors: [
      {
        severity: "good",
        title: "双通道与 Claude 边缘出口完全一致",
        detail: `代理出口、系统全局出口与 claude.ai 边缘均观测为 ${ip}（LAX）。`,
        penalty: 0,
      },
      {
        severity: "good",
        title: "双通道 DNS 零泄露",
        detail: "代理与系统全局 DNS 均由美国出口节点解析，未见国内 DNS 或 ECS 子网泄露。",
        penalty: 0,
      },
      {
        severity: "good",
        title: "IPv6 旁路已封闭",
        detail: "Windows WFP 内核防火墙已阻断物理网卡公网 IPv6 直连。",
        penalty: 0,
      },
      {
        severity: "good",
        title: "时区与出口地理位置完全对齐",
        detail: `IP 归属时区 ${tz} 与当前空间设定一致。`,
        penalty: 0,
      },
    ],
  };
}

export function defaultProfiles(): ProfileStoreSnapshot {
  return {
    active_profile_id: "primary",
    profiles: [
      {
        id: "primary",
        name: "主力身份 · 洛杉矶",
        color: "jade",
        expected_ip: "45.77.128.42",
        proxy_port: 7897,
        target_tz: "America/Los_Angeles",
        store_uuid: "a84e3c91-7b2f-4d18-9e2a-61b4c09f2104",
        cli_config_dir: null,
        is_primary: true,
        mihomo_group: "Proxy",
        mihomo_node: "🇺🇸 美国 · 洛杉矶静态住宅 01",
      },
      {
        id: "work-jp",
        name: "工作空间 · 东京",
        color: "indigo",
        expected_ip: "103.152.220.18",
        proxy_port: 7897,
        target_tz: "Asia/Tokyo",
        store_uuid: "c31f92a0-41e0-4c99-82fa-104d7a8e55b2",
        cli_config_dir: "C:\\Users\\User\\.config\\claude-guard\\profiles\\work-jp\\cli",
        is_primary: false,
        mihomo_group: "Proxy",
        mihomo_node: "🇯🇵 日本 · 东京原生 ISP 02",
      },
    ],
  };
}

export function defaultEvents(): ShieldEvent[] {
  const now = nowSec();
  return [
    { ts: now - 86400 * 2 - 4200, kind: "gate_trip", profile_id: "primary", detail: "drift", count: 1 },
    { ts: now - 86400 * 2 - 4185, kind: "leak_blocked", profile_id: "primary", detail: "", count: 16 },
    { ts: now - 86400 * 2 - 4172, kind: "gate_restore", profile_id: "primary", detail: "", count: 1 },
    { ts: now - 86400 - 3600, kind: "purity_change", profile_id: "primary", detail: "74:96", count: 1 },
    { ts: now - 86400 - 1800, kind: "node_switch", profile_id: "primary", detail: "🇺🇸 美国 · 洛杉矶静态住宅 01", count: 1 },
    { ts: now - 14400, kind: "patrol_result", profile_id: "primary", detail: "passed", count: 1 },
    { ts: now - 7200, kind: "telemetry_blocked", profile_id: "primary", detail: "", count: 42 },
    { ts: now - 1800, kind: "gate_trip", profile_id: "primary", detail: "offline", count: 1 },
    { ts: now - 1790, kind: "leak_blocked", profile_id: "primary", detail: "", count: 8 },
    { ts: now - 1784, kind: "gate_restore", profile_id: "primary", detail: "", count: 1 },
  ];
}

export function defaultFirewallStatus(active = true): PfGuardStatus {
  const rules = [
    "pass out quick on lo0 all",
    "pass out quick proto tcp from any to 127.0.0.1 port = 7897",
    "pass out quick on utun0 all",
    "block drop out quick inet6 proto tcp from any to !fe80::/10",
    "block drop out quick inet6 proto udp from any to !fe80::/10",
    "block drop out quick proto udp from any to any port = 443",
    "block drop out quick proto udp from any to any port = 3478",
    "block drop out quick proto udp from any to any port = 5349",
    "block drop out quick proto udp from any to any port = 19302:19309",
  ].join("\n");
  return {
    anchor_name: "ClaudeShield.WFP.Sublayer",
    anchor_file_exists: active,
    pf_conf_hooked: active,
    launch_daemon_installed: active,
    kernel_verified: active,
    active_rules_count: active ? 9 : 0,
    active,
    loaded_rules: active ? rules : "",
    verified_at: active ? "2026-12-01 14:30:12" : null,
    note: active ? "Windows WFP 内核过滤层已校验生效" : "未启用 WFP 内核防泄露规则",
  };
}

export function createSamplePhoneResult(): PhoneCheckSession {
  return {
    phase: "done",
    url: null,
    expires_at: 0,
    remaining_secs: 0,
    error: null,
    result: {
      score: 92,
      level: riskLevelForScore(92),
      phone_ip: "45.77.128.42",
      phone_country: "US",
      mac_ip: "45.77.128.42",
      mac_country: "US",
      fraud_score: 4,
      checked_at: nowSec(),
      items: [
        { key: "exit_match", group: "network", title: "出口一致性", status: "pass", detail: "手机与电脑处于同一美国出口", penalty: 0 },
        { key: "dns_leak", group: "network", title: "DNS 解析", status: "pass", detail: "未检测到国内 DNS 泄露", penalty: 0 },
        { key: "webrtc", group: "browser", title: "WebRTC 隔离", status: "pass", detail: "未暴露局域网或公网真实 IP", penalty: 0 },
      ],
    },
  };
}
