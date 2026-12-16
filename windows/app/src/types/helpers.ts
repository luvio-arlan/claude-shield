import {
  BLOCKED_CLAUDE_REGIONS,
  EXTRA_UNSUPPORTED_REGIONS,
  RISK_GRADE_THRESHOLDS,
  SAFE_PURITY_THRESHOLD,
} from "./constants";
import type {
  ApiLatencyMetrics,
  LaunchGuardContext,
  NetworkPhase,
  PurityReport,
  RiskLevel,
  ShieldTone,
  TelemetryJson,
} from "./core";

const BLOCKED_SET: ReadonlySet<string> = new Set([
  ...BLOCKED_CLAUDE_REGIONS,
  ...EXTRA_UNSUPPORTED_REGIONS,
]);

export function isRegionBlocked(code: string | null | undefined): boolean {
  if (!code) return false;
  return BLOCKED_SET.has(code.trim().toUpperCase());
}

/** Requires BOTH proxy and TUN DNS probes to return geo data (mirrors core/src/purity_score.rs). */
export function isDnsVerified(report: PurityReport): boolean {
  return report.dns_proxy?.geo != null && report.dns_tun?.geo != null;
}

/** Never defaults unknown timezone to green (mirrors honesty_rules::TZ_UNKNOWN_NOT_GREEN). */
export function isTimezoneVerified(report: PurityReport | null): boolean {
  return report != null && report.ip_timezone != null && report.timezone_aligned;
}

export type DnsAuditStatus = "clean" | "unverified" | "leaked";

export function getDnsAuditStatus(report: PurityReport): DnsAuditStatus {
  if (report.dns_leak || Boolean(report.dns_ecs_leak)) return "leaked";
  return isDnsVerified(report) ? "clean" : "unverified";
}

export function getDnsDashboardLabel(status: DnsAuditStatus): string {
  switch (status) {
    case "clean":
      return "零泄露";
    case "unverified":
      return "待复测";
    case "leaked":
      return "检测到泄露";
  }
}

export function getDnsCompactLabel(status: DnsAuditStatus): string {
  switch (status) {
    case "clean":
      return "零泄露";
    case "unverified":
      return "待复测";
    case "leaked":
      return "存在泄露";
  }
}

export function getDnsTone(status: DnsAuditStatus): ShieldTone {
  switch (status) {
    case "clean":
      return "good";
    case "unverified":
      return "warn";
    case "leaked":
      return "danger";
  }
}

/** Exact mirror of core/src/risk_level.rs::level_for. */
export function riskLevelForScore(score: number | null, customHeadline?: string | null): RiskLevel {
  if (score === null || Number.isNaN(score)) {
    return {
      grade: "?",
      label: "无法评分",
      tone: "unknown",
      short: "无法评分 · 关键项目未检测",
      headline: "关键项目没测出来，现在还不能下结论，请确认代理已开启后重新检测。",
    };
  }
  if (score >= RISK_GRADE_THRESHOLDS.S) {
    return {
      grade: "S",
      label: "极低风险",
      tone: "good",
      short: "极低风险 · 环境几乎无懈可击",
      headline:
        customHeadline && customHeadline.length > 0
          ? customHeadline
          : "放心用吧：网络环境几乎挑不出毛病，从网络这一层看，被风控的可能性很低。",
    };
  }
  if (score >= RISK_GRADE_THRESHOLDS.A) {
    return {
      grade: "A",
      label: "低风险",
      tone: "good",
      short: "低风险 · 干净，可放心使用",
      headline:
        customHeadline && customHeadline.length > 0
          ? customHeadline
          : "整体很干净，可以正常使用；把提示里的小问题顺手处理掉，会更稳。",
    };
  }
  if (score >= RISK_GRADE_THRESHOLDS.B) {
    return {
      grade: "B",
      label: "中等风险",
      tone: "warn",
      short: "中等风险 · 建议先处理提示项",
      headline:
        customHeadline && customHeadline.length > 0
          ? customHeadline
          : "有几处细节露了破绽，暂时不至于出事，但建议处理完再登录 Claude。",
    };
  }
  if (score >= RISK_GRADE_THRESHOLDS.C) {
    return {
      grade: "C",
      label: "较高风险",
      tone: "danger",
      short: "较高风险 · 建议立即更换节点",
      headline:
        customHeadline && customHeadline.length > 0
          ? customHeadline
          : "风险已经偏高，现在登录容易触发风控验证，建议先换节点或按提示修复。",
    };
  }
  return {
    grade: "F",
    label: "高风险",
    tone: "danger",
    short: "高风险 · 封号红线，请勿登录",
    headline:
      customHeadline && customHeadline.length > 0
        ? customHeadline
        : "这是封号高危环境，请先不要登录 Claude，按下面的提示逐项修复。",
  };
}

export function purityTone(score: number): ShieldTone {
  if (score >= SAFE_PURITY_THRESHOLD) return "good";
  if (score >= RISK_GRADE_THRESHOLDS.B) return "warn";
  return "danger";
}

export function latencyTone(ms: number): ShieldTone {
  if (ms < 350) return "good";
  if (ms < 700) return "warn";
  return "danger";
}

export function apiLatencyTone(ms: number, jitter: number | null): ShieldTone {
  const j = jitter ?? 0;
  if (ms >= 800 || j >= 150) return "danger";
  if (ms >= 450 || j >= 80) return "warn";
  return "good";
}

export function resolveApiGrade(metrics: ApiLatencyMetrics): string {
  if (metrics.grade && metrics.grade.length > 0) return metrics.grade;
  if (metrics.warm_rtt_ms === null) return "—";
  const ms = metrics.warm_rtt_ms;
  const p95 = metrics.p95_rtt_ms ?? ms;
  const jit = metrics.jitter_ms ?? 0;
  if (ms <= 200 && p95 <= 280 && jit <= 20) return "S";
  if (ms <= 320 && p95 <= 480 && jit <= 45) return "A";
  if (ms <= 520 && p95 <= 800) return "B";
  return "C";
}

export function cityFromTimezone(tz: string): string {
  const parts = tz.split("/");
  const last = parts[parts.length - 1];
  return last ? last.replace(/_/g, " ") : tz;
}

export function computeTelemetryFlags(snap: TelemetryJson) {
  const hasExpected =
    snap.expected_ip.length > 0 && snap.expected_ip !== "未配置" && snap.expected_ip !== "检测中...";
  const proxyOK = hasExpected && snap.proxy.reachable && snap.proxy.ip === snap.expected_ip;
  const tunOK = hasExpected && snap.tun.reachable && snap.tun.ip === snap.expected_ip;

  let bannedRegionCode: string | null = null;
  for (const raw of [snap.claude_edge.loc, snap.tun.loc]) {
    if (raw) {
      const code = raw.trim().toUpperCase();
      if (isRegionBlocked(code)) {
        bannedRegionCode = code;
        break;
      }
    }
  }
  const regionBanned = bannedRegionCode !== null;
  const desktopPids =
    snap.defenses.desktop_pids ?? (snap.defenses.desktop_pid ? [snap.defenses.desktop_pid] : []);
  const desktopRunning = desktopPids.length > 0;
  const isBypassLocked = snap.defenses.desktop_bypass_locked ?? true;
  const desktopUnprotected =
    desktopRunning &&
    (!snap.defenses.desktop_proxy_bound ||
      !isBypassLocked ||
      !snap.defenses.desktop_quic_disabled ||
      !snap.defenses.desktop_webrtc_locked);
  const activeCliPids = snap.defenses.active_cli_pids ?? [];
  const hasActiveCLI = activeCliPids.length > 0;
  const hasUnprotectedCLI = snap.defenses.unprotected_cli_pids.length > 0;
  const anyClaudeRunning = desktopRunning || hasActiveCLI;
  const isConfirmedIPDrift =
    hasExpected &&
    ((snap.proxy.reachable && snap.proxy.ip !== snap.expected_ip) ||
      (snap.tun.reachable && snap.tun.ip !== snap.expected_ip));
  const isSafe = proxyOK && tunOK && !regionBanned && !desktopUnprotected && !hasUnprotectedCLI;

  let defenseScore = 0;
  if (proxyOK && !regionBanned) defenseScore += 1;
  if (tunOK && !regionBanned) defenseScore += 1;
  if (snap.defenses.oauth_locked) defenseScore += 1;
  if (hasExpected && (snap.defenses.original_hidden || !snap.defenses.original_app_exposed)) {
    defenseScore += 1;
  }
  if (snap.defenses.sandbox_enabled && snap.defenses.telemetry_disabled) defenseScore += 1;
  if (!desktopUnprotected && !hasUnprotectedCLI && (snap.defenses.cli_ready || desktopRunning)) {
    defenseScore += 1;
  }
  if (snap.defenses.login_item_enabled) defenseScore += 1;
  if (snap.defenses.daily_patrol_enabled) defenseScore += 1;

  return {
    proxyOK,
    tunOK,
    bannedRegionCode,
    regionBanned,
    desktopRunning,
    desktopUnprotected,
    hasActiveCLI,
    hasUnprotectedCLI,
    anyClaudeRunning,
    isConfirmedIPDrift,
    isSafe,
    defenseScore,
    isGateRunning: snap.defenses.gate_running ?? false,
    gateModeValue: snap.defenses.gate_mode ?? "stopped",
  };
}

export interface ShieldStatusPresentation {
  tone: ShieldTone;
  heroHeading: string;
  heroChip: string;
  headerChip: string | null;
  popoverTitle: string;
  popoverBadge: string;
  trayTitle: string;
}

/** Single source of truth mirroring macOS `ShieldStatusPresentation` (`ThemeAndComponents.swift`). */
export function resolveShieldStatusPresentation(
  snap: TelemetryJson,
  computed?: ReturnType<typeof computeTelemetryFlags>,
  networkPhase: NetworkPhase = "steady",
): ShieldStatusPresentation {
  const flags = computed ?? computeTelemetryFlags(snap);
  if (snap.expected_ip === "检测中...") {
    return {
      tone: "info",
      heroHeading: "正在检测出口",
      heroChip: "检测中",
      headerChip: null,
      popoverTitle: "正在检测出口",
      popoverBadge: "检测中",
      trayTitle: "检测中",
    };
  }
  if (flags.isSafe) {
    return {
      tone: "good",
      heroHeading: "防护正常运行",
      heroChip: "一切正常",
      headerChip: null,
      popoverTitle: "防护正常运行",
      popoverBadge: "正常",
      trayTitle: "守护正常",
    };
  }
  if (flags.regionBanned) {
    const suffix = flags.bannedRegionCode ? `（${flags.bannedRegionCode}）` : "";
    return {
      tone: "danger",
      heroHeading: `出口地区受限${suffix}`,
      heroChip: "已自动拦截",
      headerChip: "地区受限",
      popoverTitle: `出口地区受限${suffix}`,
      popoverBadge: "地区受限",
      trayTitle: `地区受限${suffix}`,
    };
  }
  if (!flags.isConfirmedIPDrift && (flags.desktopUnprotected || flags.hasUnprotectedCLI)) {
    return {
      tone: "danger",
      heroHeading: "发现未保护进程",
      heroChip: "需处理",
      headerChip: "未保护进程",
      popoverTitle: "发现未保护进程",
      popoverBadge: "需处理",
      trayTitle: "进程异常",
    };
  }
  if (!flags.isConfirmedIPDrift && networkPhase === "retrying") {
    return {
      tone: "warn",
      heroHeading: "网络短暂抖动，正在复测",
      heroChip: "复测中",
      headerChip: "复测中",
      popoverTitle: "正在复测出口",
      popoverBadge: "复测中",
      trayTitle: "复测中",
    };
  }
  if (!flags.isConfirmedIPDrift && networkPhase === "settling") {
    return {
      tone: "warn",
      heroHeading: "网络切换中，已暂缓放行",
      heroChip: "网络切换中",
      headerChip: "切换中",
      popoverTitle: "网络切换中",
      popoverBadge: "切换中",
      trayTitle: "网络切换中",
    };
  }
  if (!flags.isConfirmedIPDrift && networkPhase === "offline") {
    return {
      tone: "warn",
      heroHeading: "等待网络连接",
      heroChip: "离线保护中",
      headerChip: "等待网络",
      popoverTitle: "等待网络连接",
      popoverBadge: "等待网络",
      trayTitle: "等待网络",
    };
  }
  if (!flags.anyClaudeRunning && flags.isGateRunning && flags.gateModeValue !== "open") {
    return {
      tone: "warn",
      heroHeading: "已静默暂停 Claude 访问",
      heroChip: "等待绑定节点",
      headerChip: "已暂停",
      popoverTitle: "已静默暂停访问",
      popoverBadge: "等待节点",
      trayTitle: "已暂停保护",
    };
  }
  const isCritical =
    flags.desktopUnprotected ||
    flags.hasUnprotectedCLI ||
    (flags.isConfirmedIPDrift && flags.anyClaudeRunning);
  return {
    tone: isCritical ? "danger" : "warn",
    heroHeading: "检测到出口异常",
    heroChip: "已自动拦截",
    headerChip: "出口异常",
    popoverTitle: "检测到出口异常",
    popoverBadge: "已拦截",
    trayTitle: "出口异常",
  };
}

export function resolveToastTone(message: string | null): ShieldTone {
  return message &&
    ["失败", "异常", "取消", "仍为", "暂未", "未检测到", "未能", "无法", "尚未", "请先"].some((k) =>
      message.includes(k),
    )
    ? "warn"
    : "good";
}

export function isLaunchGuardCritical(ctx: LaunchGuardContext): boolean {
  if (!ctx.gateOK) return true;
  if (ctx.purity) {
    const p = ctx.purity;
    if (
      !p.region_supported ||
      p.dns_leak ||
      Boolean(p.dns_ecs_leak) ||
      p.ipv6_leak ||
      p.is_tor ||
      Boolean(p.is_blacklisted) ||
      p.purity_score < RISK_GRADE_THRESHOLDS.B
    ) {
      return true;
    }
  }
  if (!ctx.currentIP || ctx.currentIP === "无法连通") return true;
  return false;
}

export function launchGuardMeta(ctx: LaunchGuardContext): {
  isCritical: boolean;
  badgeText: string;
  headline: string;
  subtitle: string;
} {
  const isCritical = isLaunchGuardCritical(ctx);
  let badgeText = "纯净度低于安全线";
  if (!ctx.gateOK && ctx.purityBelowThreshold) badgeText = "多重高危拦截";
  else if (!ctx.gateOK) badgeText = "出口通道异常";
  else if (ctx.ipChangedFromLast && ctx.purityBelowThreshold) badgeText = "IP 变更 · 低纯净度";
  else if (ctx.ipChangedFromLast) badgeText = "出口 IP 变更";

  const headline = isCritical ? "高危风险 · 启动已拦截" : "安全预警 · 启动已暂停";

  let subtitle = `当前出口 IP 纯净度未达到 ${ctx.threshold} 分（A 级）安全阈值，建议更换节点后再启动。`;
  if (!ctx.gateOK) {
    subtitle = ctx.gateError ?? "出口 IP 与白名单或双通道不一致，直接启动可能触发风控。";
  } else if (ctx.ipChangedFromLast && ctx.purityBelowThreshold) {
    subtitle = `检测到出口 IP 与上次启动不一致，且当前纯净度低于 ${ctx.threshold} 分安全线。`;
  } else if (ctx.ipChangedFromLast) {
    subtitle = "当前出口 IP 与上次启动记录不同，频繁切换 IP 可能增加账号风控概率。";
  }

  return { isCritical, badgeText, headline, subtitle };
}

export function formatBytes(bytes: number): string {
  if (bytes <= 0) return "0 KB";
  const kb = bytes / 1024;
  if (kb < 1024) return `${Math.max(1, Math.round(kb))} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(1)} MB`;
  return `${(mb / 1024).toFixed(2)} GB`;
}

export function needsPurityRecoveryRefresh(report: PurityReport, snap: TelemetryJson): boolean {
  const flags = computeTelemetryFlags(snap);
  if (!flags.isSafe) return false;
  if (report.exit_ip !== snap.expected_ip) return true;
  if (!report.dual_channel_match || !report.claude_edge_match) return true;
  if (report.combined_fraud_score === null) return true;
  return false;
}

export function formatProxyModeName(mode: string | null): string {
  const norm = mode?.trim().toLowerCase() ?? "";
  if (norm === "global") return "全局模式";
  if (norm === "rule") return "规则模式";
  if (norm === "direct") return "直连模式";
  if (norm === "script") return "脚本模式";
  return norm ? `${norm} 模式` : "未知模式";
}

export function flagAndPlace(p: PurityReport): string {
  const cc = p.country_code.trim().toUpperCase();
  const flag =
    /^[A-Z]{2}$/.test(cc)
      ? String.fromCodePoint(...[...cc].map((ch) => 127397 + ch.charCodeAt(0)))
      : "";
  const city = p.city && p.city !== "Unknown" ? ` · ${p.city}` : "";
  return `${flag} ${cc}${city}`.trim();
}

const IPV4_RE = /^(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)$/;
const HEX_GROUP_RE = /^[0-9a-fA-F]{1,4}$/;

export function isValidIpAddress(raw: string): boolean {
  const ip = raw.trim();
  if (!ip) return false;
  if (IPV4_RE.test(ip)) return true;
  if (!ip.includes(":") || ip.includes(":::") || /[^0-9a-fA-F:.]/.test(ip)) return false;
  const halves = ip.split("::");
  if (halves.length > 2) return false;
  const left = halves[0] ? halves[0].split(":") : [];
  const right = halves[1] ? halves[1].split(":") : [];
  const tailWeight = (g: string[]) => {
    const last = g[g.length - 1];
    if (last?.includes(".")) return IPV4_RE.test(last) && g.slice(0, -1).every((x) => HEX_GROUP_RE.test(x)) ? 1 : -1;
    return g.every((x) => HEX_GROUP_RE.test(x)) ? 0 : -1;
  };
  if (halves.length === 1) {
    const w = tailWeight(left);
    return w >= 0 && left.length + w === 8;
  }
  if (!left.every((x) => HEX_GROUP_RE.test(x))) return false;
  const w = tailWeight(right);
  return w >= 0 && left.length + right.length + w < 8;
}
