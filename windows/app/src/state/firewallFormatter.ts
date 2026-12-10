import type { PfGuardStatus } from "@/types/core";

export type FirewallViewMode = "summary" | "raw";

export interface FirewallRuleGroup {
  id: string;
  action: "allow" | "block";
  title: string;
  detail: string;
  rawLines: string[];
}

export interface FirewallParsedSnapshot {
  status: PfGuardStatus;
  rawLines: string[];
  groups: FirewallRuleGroup[];
  allowCount: number;
  blockCount: number;
  totalCount: number;
}

function formatUdpPortToken(spec: string): string {
  const display = spec.replace(/:/g, "–");
  if (spec === "443" || spec === "https") return "443 (QUIC)";
  if (spec === "3478" || spec === "stun") return "3478 (STUN)";
  if (spec === "5349" || spec === "stuns") return "5349 (TURNS)";
  if (spec === "19302:19309") return "19302–19309";
  return display;
}

function extractPortSpec(lower: string): string | null {
  const m = lower.match(/\b(?:port\s*=?\s*|udp\s+|tcp\s+)([0-9]+(?:[:-][0-9]+)?|[a-z]+)/i);
  return m?.[1] ?? null;
}

function stripWfpWeight(line: string): string {
  return line.replace(/^\[\d+\]\s+/, "");
}

export function parseFirewallRules(status: PfGuardStatus): FirewallParsedSnapshot {
  const lines = status.loaded_rules
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l.length > 0 && !l.startsWith("#") && !l.toLowerCase().startsWith("claude shield wfp"));

  const loopbackLines: string[] = [];
  const loopbackPorts: string[] = [];
  const tunLines: string[] = [];
  const ipv6Lines: string[] = [];
  const ipv6Protos: string[] = [];
  let keepsLinkLocal = false;
  const udpBypassLines: string[] = [];
  const udpPorts: string[] = [];
  const dohBlockLines: string[] = [];
  const otherAllowLines: string[] = [];
  const otherBlockLines: string[] = [];

  for (const line of lines) {
    const normalized = stripWfpWeight(line).toLowerCase();
    const isBlock = normalized.startsWith("block") || normalized.startsWith("drop");
    if (!isBlock && (normalized.includes("utun") || normalized.includes("wintun") || normalized.includes("tun") || normalized.includes("luid"))) {
      tunLines.push(line);
      continue;
    }
    if (!isBlock && (normalized.includes("lo0") || normalized.includes("127.0.0.1") || normalized.includes("loopback"))) {
      loopbackLines.push(line);
      const port = extractPortSpec(normalized);
      if (port && !loopbackPorts.includes(port)) loopbackPorts.push(port);
      continue;
    }
    if (isBlock && (normalized.includes("inet6") || normalized.includes("ipv6") || /\bv6\b/.test(normalized))) {
      ipv6Lines.push(line);
      if (normalized.includes("tcp") && !ipv6Protos.includes("TCP")) ipv6Protos.push("TCP");
      if (normalized.includes("udp") && !ipv6Protos.includes("UDP")) ipv6Protos.push("UDP");
      if (normalized.includes("fe80::/10")) keepsLinkLocal = true;
      continue;
    }
    if (isBlock && normalized.includes("udp")) {
      udpBypassLines.push(line);
      const port = extractPortSpec(normalized);
      if (port && !udpPorts.includes(port)) udpPorts.push(port);
      continue;
    }
    if (isBlock && (normalized.includes("doh") || (normalized.includes("tcp") && normalized.includes("443")))) {
      dohBlockLines.push(line);
      continue;
    }
    if (isBlock) otherBlockLines.push(line);
    else otherAllowLines.push(line);
  }

  const groups: FirewallRuleGroup[] = [];
  if (loopbackLines.length > 0) {
    groups.push({
      id: "loopback_proxy",
      action: "allow",
      title: "本地回环与代理",
      detail: loopbackPorts.length > 0 ? `Loopback · TCP 127.0.0.1:${loopbackPorts.join(", ")}` : "本机回环与本地代理通道",
      rawLines: loopbackLines,
    });
  }
  if (tunLines.length > 0) {
    groups.push({
      id: "vpn_tun",
      action: "allow",
      title: "VPN / TUN 虚拟网卡",
      detail: "允许经由系统代理虚拟网卡出站",
      rawLines: tunLines,
    });
  }
  if (ipv6Lines.length > 0) {
    const protoText = ipv6Protos.length > 0 ? ipv6Protos.join("/") : "IPv6";
    groups.push({
      id: "ipv6_block",
      action: "block",
      title: "原生 IPv6 旁路",
      detail: keepsLinkLocal ? `物理网卡公网 ${protoText} · 保留 fe80::/10` : `物理网卡公网 ${protoText} 出站`,
      rawLines: ipv6Lines,
    });
  }
  if (udpBypassLines.length > 0) {
    groups.push({
      id: "quic_webrtc_block",
      action: "block",
      title: "QUIC 与 WebRTC",
      detail: udpPorts.length > 0 ? `UDP ${udpPorts.map(formatUdpPortToken).join(" · ")}` : "UDP 旁路端口",
      rawLines: udpBypassLines,
    });
  }
  if (dohBlockLines.length > 0) {
    groups.push({
      id: "doh_block",
      action: "block",
      title: "物理网卡直连 DoH",
      detail: `阻断 ${dohBlockLines.length} 条物理网卡直连公共 DoH 解析器`,
      rawLines: dohBlockLines,
    });
  }
  if (otherAllowLines.length > 0) {
    groups.push({
      id: "other_allow",
      action: "allow",
      title: "其他放行规则",
      detail: "WFP 子层放行策略",
      rawLines: otherAllowLines,
    });
  }
  if (otherBlockLines.length > 0) {
    groups.push({
      id: "other_block",
      action: "block",
      title: "其他阻断规则",
      detail: "WFP 子层阻断策略",
      rawLines: otherBlockLines,
    });
  }

  const allowCount = groups.filter((g) => g.action === "allow").reduce((acc, g) => acc + g.rawLines.length, 0);
  const blockCount = groups.filter((g) => g.action === "block").reduce((acc, g) => acc + g.rawLines.length, 0);

  return {
    status,
    rawLines: lines,
    groups,
    allowCount,
    blockCount,
    totalCount: lines.length || status.active_rules_count,
  };
}

export function formatFirewallCopyText(snap: FirewallParsedSnapshot, mode: FirewallViewMode): string {
  if (mode === "raw") return snap.rawLines.join("\n");
  const out = [
    `# ${snap.status.anchor_name}（共 ${snap.totalCount} 条：放行 ${snap.allowCount} · 阻断 ${snap.blockCount}）`,
    ...snap.groups.map(
      (g) => `[${g.action === "allow" ? "放行" : "阻断"} · ${g.rawLines.length} 条] ${g.title} — ${g.detail}`,
    ),
  ];
  if (snap.rawLines.length > 0) {
    out.push("", ...snap.rawLines);
  }
  return out.join("\n");
}
