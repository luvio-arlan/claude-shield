import type { ShieldEvent, ShieldEventsWeeklySummary } from "@/types/core";

export type EventsCategoryFilter = "all" | "trips" | "leaks" | "env";
export type EventsTimeScope = "week" | "month";
export type GuardianDeltaTone = "better" | "steady" | "worse";

export interface ShieldTimelineRow {
  id: string;
  event: ShieldEvent;
  pausedSeconds: number | null;
  blockedDuringPause: number;
}

export interface GuardianPulseBucket {
  id: number;
  title: string;
  axisLabel: string | null;
  trips: number;
  leaks: number;
  telemetry: number;
  envOps: number;
  isCurrent: boolean;
  riskCount: number;
  totalCount: number;
  hoverSummary: string;
}

export interface GuardianScopedMetrics {
  gateTrips: number;
  leaksBlocked: number;
  telemetryBlocked: number;
  purityChanges: number;
  protections: number;
  offlineTrips: number;
  wakeTrips: number;
  avgRestoreSeconds: number | null;
  fastestRestoreSeconds: number | null;
  restoredTripsCount: number;
}

export interface GuardianPeriodDelta {
  current: number;
  previous: number;
  baselineExpected: number;
  percentChange: number | null;
  badgeText: string | null;
  tone: GuardianDeltaTone;
  tooltipText: string | null;
  hasBaseline: boolean;
}

export interface GuardianScopedDeltas {
  protections: GuardianPeriodDelta;
  trips: GuardianPeriodDelta;
  leaks: GuardianPeriodDelta;
}

export interface GuardianCauseSlice {
  id: string;
  label: string;
  count: number;
  share: number;
  category: EventsCategoryFilter;
}

export interface GuardianHeatCell {
  id: number;
  dayOfMonth: number;
  shortDate: string;
  weekdayLabel: string;
  trips: number;
  leaks: number;
  total: number;
  intensity: number;
  isToday: boolean;
}

export interface GuardianHourSlot {
  id: number;
  label: string;
  riskCount: number;
  totalCount: number;
  intensity: number;
}

export interface GuardianRecoveryBucket {
  id: string;
  label: string;
  count: number;
  share: number;
}

export interface GuardianRecoveryStats {
  sampleCount: number;
  fastest: number | null;
  median: number | null;
  average: number | null;
  p90: number | null;
  buckets: GuardianRecoveryBucket[];
}

export interface GuardianPurityPoint {
  id: string;
  ts: number;
  label: string;
  score: number;
  grade: string;
}

export interface GuardianSpaceShare {
  id: string;
  count: number;
  share: number;
}

export interface GuardianSparklineSet {
  protections: number[];
  trips: number[];
  leaks: number[];
  restoreAvg: number[];
}

export interface GuardianDeepAnalytics {
  weekDeltas: GuardianScopedDeltas;
  monthDeltas: GuardianScopedDeltas;
  weekSparklines: GuardianSparklineSet;
  monthSparklines: GuardianSparklineSet;
  weekCauses: GuardianCauseSlice[];
  monthCauses: GuardianCauseSlice[];
  weekComposition: GuardianCauseSlice[];
  monthComposition: GuardianCauseSlice[];
  dailyHeat30d: GuardianHeatCell[];
  quietDays30d: number;
  hourlyRhythm24h: GuardianHourSlot[];
  peakHourSlot: GuardianHourSlot | null;
  weekRecovery: GuardianRecoveryStats;
  monthRecovery: GuardianRecoveryStats;
  purityTrend: GuardianPurityPoint[];
  weekSpaces: GuardianSpaceShare[];
  monthSpaces: GuardianSpaceShare[];
}

function resolveDeltaStatus(
  current: number,
  previous: number,
  baselineExpected: number,
  percentChange: number | null,
  hasBaseline: boolean,
): { label: string; tone: GuardianDeltaTone } | null {
  if (!hasBaseline || (current === 0 && previous === 0)) return null;
  if (current === 0) return baselineExpected >= 1 ? { label: "零异常", tone: "better" } : null;
  if (previous === 0) return current >= 2 ? { label: "波动偏多", tone: "worse" } : null;
  const diff = current - baselineExpected;
  if (Math.abs(diff) < 1.5 && Math.max(current, baselineExpected) < 4) {
    return { label: "基本持平", tone: "steady" };
  }
  const pct = percentChange ?? 0;
  if (pct <= -30) return { label: "更稳了", tone: "better" };
  if (pct <= -10) return { label: "趋于平稳", tone: "better" };
  if (pct < 10) return { label: "基本持平", tone: "steady" };
  return { label: "波动偏多", tone: "worse" };
}

function formatReferenceLabel(
  scope: EventsTimeScope,
  previous: number,
  baselineExpected: number,
  currentDays: number,
  previousDays: number,
): string {
  const prevStr = previous.toLocaleString();
  const expStr =
    baselineExpected >= 1
      ? `约 ${Math.round(baselineExpected).toLocaleString()} 次`
      : `不足 1 次，上期共 ${prevStr} 次`;
  if (scope === "week") {
    const fullWeek = currentDays >= 6.95 && previousDays >= 6.95;
    return fullWeek ? `上周（${prevStr} 次）` : `上周同进度（${expStr}）`;
  }
  if (previousDays >= 14.5) return `前 15 天（${prevStr} 次）`;
  return `前 ${Math.max(1, Math.round(previousDays))} 天同节奏（${expStr}）`;
}

function buildDeltaTooltip(
  status: { label: string; tone: GuardianDeltaTone },
  current: number,
  previous: number,
  baselineExpected: number,
  percentChange: number | null,
  currentDays: number,
  previousDays: number,
  scope: EventsTimeScope,
): string {
  const curStr = current.toLocaleString();
  const curLabel = scope === "week" ? "本周" : "近 15 天";
  if (previous === 0) return `${curLabel}累计 ${curStr} 次，上周期为 0 次 · 异常触发偏多`;
  const refLabel = formatReferenceLabel(scope, previous, baselineExpected, currentDays, previousDays);
  if (current === 0) return `${curLabel}暂未触发，${refLabel} · 当前网络平稳`;
  if (status.tone === "steady") {
    return `${curLabel} ${curStr} 次，与${refLabel}基本持平 · 异常越少说明网络越稳`;
  }
  if (baselineExpected < 1 && status.tone === "worse") {
    return `${curLabel} ${curStr} 次，高于${refLabel} · 异常触发偏多`;
  }
  const absPct = Math.abs(percentChange ?? 0);
  const pctText = absPct >= 1000 ? "999%+" : `${absPct}%`;
  if (status.tone === "better") {
    return `${curLabel} ${curStr} 次，较${refLabel}减少 ${pctText} · 异常越少说明网络越稳`;
  }
  return `${curLabel} ${curStr} 次，较${refLabel}增加 ${pctText} · 异常触发偏多`;
}

function makeDelta(
  current: number,
  previous: number,
  currentDays: number,
  previousDays: number,
  scope: EventsTimeScope,
  hasBaseline: boolean,
): GuardianPeriodDelta {
  const baselineExpected = hasBaseline && previousDays > 0 && currentDays > 0 ? previous * (currentDays / previousDays) : 0;
  const percentChange =
    hasBaseline && baselineExpected > 0 ? Math.round(((current - baselineExpected) / baselineExpected) * 100) : null;
  const status = resolveDeltaStatus(current, previous, baselineExpected, percentChange, hasBaseline);
  const tooltipText = status
    ? buildDeltaTooltip(status, current, previous, baselineExpected, percentChange, currentDays, previousDays, scope)
    : null;
  return {
    current,
    previous,
    baselineExpected,
    percentChange,
    badgeText: status?.label ?? null,
    tone: status?.tone ?? "steady",
    tooltipText,
    hasBaseline,
  };
}

function resolveBaselineDays(
  windowStart: number,
  windowEnd: number,
  guardSinceTs: number | null,
  hasFallbackCount: boolean,
  hasPriorEvents: boolean,
): number {
  const fullDays = Math.max(1, (windowEnd - windowStart) / 86_400);
  if (guardSinceTs !== null) {
    const avail = windowEnd - Math.max(windowStart, guardSinceTs);
    if (avail >= 86_400) return Math.min(fullDays, avail / 86_400);
    return hasFallbackCount ? fullDays : 0;
  }
  return hasFallbackCount || hasPriorEvents ? fullDays : 0;
}

function heatLevel(value: number, maxVal: number): number {
  if (value <= 0) return 0;
  const ratio = Math.sqrt(value) / Math.sqrt(Math.max(1, maxVal));
  if (ratio < 0.25) return 1;
  if (ratio < 0.52) return 2;
  if (ratio < 0.78) return 3;
  return 4;
}

function isSleepEv(ev: ShieldEvent): boolean {
  return ev.detail === "wake" && (ev.kind === "gate_trip" || ev.kind === "leak_blocked");
}

function isEnvEv(ev: ShieldEvent): boolean {
  return (
    ev.kind === "purity_change" ||
    ev.kind === "node_switch" ||
    ev.kind === "profile_switch" ||
    ev.kind === "space_purify" ||
    ev.kind === "patrol_result" ||
    ev.kind === "usage_alert" ||
    ev.kind === "usage_blocked"
  );
}

function gradeForScore(score: number): string {
  if (score >= 90) return "S";
  if (score >= 75) return "A";
  if (score >= 55) return "B";
  return "C";
}

function buildSparklines(
  buckets: GuardianPulseBucket[],
  rows: ShieldTimelineRow[],
  days: number,
  now: Date,
): GuardianSparklineSet {
  const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const earliestMs = todayStart - (days - 1) * 86_400_000;
  const sums = Array.from({ length: days }, () => 0);
  const counts = Array.from({ length: days }, () => 0);
  for (const r of rows) {
    if (r.event.kind !== "gate_trip" || isSleepEv(r.event) || r.pausedSeconds === null) continue;
    const d = new Date(r.event.ts * 1000);
    const dayStart = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
    const idx = Math.round((dayStart - earliestMs) / 86_400_000);
    if (idx >= 0 && idx < days) {
      sums[idx] = (sums[idx] ?? 0) + Math.max(1, r.pausedSeconds);
      counts[idx] = (counts[idx] ?? 0) + 1;
    }
  }
  const restoreAvg = sums.map((s, idx) => {
    const c = counts[idx] ?? 0;
    return c > 0 ? s / c : 0;
  });
  return {
    protections: buckets.map((b) => b.riskCount),
    trips: buckets.map((b) => b.trips),
    leaks: buckets.map((b) => b.leaks),
    restoreAvg,
  };
}

function buildCauseSlices(events: ShieldEvent[]): GuardianCauseSlice[] {
  const counts = new Map<string, number>();
  const known = new Set(["drift", "offline", "backend_restart", "direct_mode", "utun_changed"]);
  for (const ev of events) {
    if (ev.kind !== "gate_trip" || isSleepEv(ev)) continue;
    const key = known.has(ev.detail) ? ev.detail : "unknown_exit";
    counts.set(key, (counts.get(key) ?? 0) + ev.count);
  }
  let total = 0;
  for (const v of counts.values()) total += v;
  if (total === 0) return [];
  const labels: Record<string, string> = {
    drift: "出口 IP 变化",
    offline: "代理中断防裸连",
    backend_restart: "代理后端重启",
    direct_mode: "切入直连模式",
    utun_changed: "虚拟网卡变化",
    unknown_exit: "出口无法核验",
  };
  return [...counts.entries()]
    .map(([id, count]) => ({
      id,
      label: labels[id] ?? "其他异常",
      count,
      share: count / total,
      category: "trips" as const,
    }))
    .sort((a, b) => (b.count !== a.count ? b.count - a.count : a.id.localeCompare(b.id)));
}

function buildCompositionSlices(metrics: GuardianScopedMetrics, events: ShieldEvent[]): GuardianCauseSlice[] {
  const envCount = events.filter(isEnvEv).reduce((acc, e) => acc + e.count, 0);
  const candidates: ReadonlyArray<{ id: string; label: string; count: number; category: EventsCategoryFilter }> = [
    { id: "leaks", label: "拦截泄露", count: metrics.leaksBlocked, category: "leaks" },
    { id: "trips", label: "自动断流", count: metrics.gateTrips, category: "trips" },
    { id: "telemetry", label: "拦截遥测", count: metrics.telemetryBlocked, category: "leaks" },
    { id: "env", label: "环境与空间", count: envCount, category: "env" },
  ];
  const raw = candidates.filter((x) => x.count > 0);
  const total = raw.reduce((acc, x) => acc + x.count, 0);
  if (total === 0) return [];
  return raw.map((x) => ({ ...x, share: x.count / total }));
}

function buildHeat30d(
  pulse30d: GuardianPulseBucket[],
  now: Date,
): { cells: GuardianHeatCell[]; quietDays: number } {
  const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const maxRisk = Math.max(1, ...pulse30d.map((b) => b.riskCount));
  const weekdays = ["日", "一", "二", "三", "四", "五", "六"];
  let quietDays = 0;
  const cells = pulse30d.map((b, idx) => {
    const offset = idx - (pulse30d.length - 1);
    const d = new Date(todayStart + offset * 86_400_000);
    if (b.riskCount === 0) quietDays += 1;
    return {
      id: idx,
      dayOfMonth: d.getDate(),
      shortDate: b.title,
      weekdayLabel: `周${weekdays[d.getDay()] ?? ""}`,
      trips: b.trips,
      leaks: b.leaks,
      total: b.totalCount,
      intensity: heatLevel(b.riskCount, maxRisk),
      isToday: b.isCurrent,
    };
  });
  return { cells, quietDays };
}

function buildHourlyRhythm(events: ShieldEvent[]): { slots: GuardianHourSlot[]; peak: GuardianHourSlot | null } {
  const risks = Array.from({ length: 24 }, () => 0);
  const totals = Array.from({ length: 24 }, () => 0);
  for (const ev of events) {
    if (isSleepEv(ev)) continue;
    const h = new Date(ev.ts * 1000).getHours();
    if (ev.kind === "gate_trip" || ev.kind === "leak_blocked") {
      risks[h] = (risks[h] ?? 0) + ev.count;
      totals[h] = (totals[h] ?? 0) + ev.count;
    } else if (ev.kind === "telemetry_blocked" || isEnvEv(ev)) {
      totals[h] = (totals[h] ?? 0) + ev.count;
    }
  }
  const maxRisk = Math.max(1, ...risks);
  const slots: GuardianHourSlot[] = risks.map((r, h) => ({
    id: h,
    label: `${String(h).padStart(2, "0")}:00`,
    riskCount: r,
    totalCount: totals[h] ?? 0,
    intensity: heatLevel(r, maxRisk),
  }));
  let peak: GuardianHourSlot | null = null;
  for (const s of slots) {
    if (s.riskCount > 0 && (!peak || s.riskCount > peak.riskCount)) peak = s;
  }
  return { slots, peak };
}

function buildRecoveryStats(rows: ShieldTimelineRow[]): GuardianRecoveryStats {
  const sorted = rows
    .filter((r) => r.event.kind === "gate_trip" && !isSleepEv(r.event) && r.pausedSeconds !== null)
    .map((r) => Math.max(1, r.pausedSeconds ?? 1))
    .sort((a, b) => a - b);
  const n = sorted.length;
  if (n === 0) {
    return { sampleCount: 0, fastest: null, median: null, average: null, p90: null, buckets: [] };
  }
  const fastest = sorted[0] ?? null;
  const median = sorted[Math.floor(n / 2)] ?? null;
  const p90 = sorted[Math.min(n - 1, Math.floor((n - 1) * 0.9))] ?? null;
  const average = Math.round(sorted.reduce((a, b) => a + b, 0) / n);
  const b1 = sorted.filter((s) => s < 15).length;
  const b2 = sorted.filter((s) => s >= 15 && s < 60).length;
  const b3 = sorted.filter((s) => s >= 60 && s < 300).length;
  const b4 = sorted.filter((s) => s >= 300).length;
  return {
    sampleCount: n,
    fastest,
    median,
    average,
    p90,
    buckets: [
      { id: "fast", label: "15 秒内", count: b1, share: b1 / n },
      { id: "quick", label: "15–60 秒", count: b2, share: b2 / n },
      { id: "normal", label: "1–5 分钟", count: b3, share: b3 / n },
      { id: "slow", label: "5 分钟以上", count: b4, share: b4 / n },
    ],
  };
}

function buildPurityTrend(events: ShieldEvent[]): GuardianPurityPoint[] {
  const pts: Array<{ ts: number; score: number; grade: string }> = [];
  for (const ev of events) {
    if (ev.kind !== "purity_change") continue;
    const parts = ev.detail.split(":").map(Number);
    const to = parts[1];
    if (parts.length === 2 && to !== undefined && !Number.isNaN(to) && to >= 1 && to <= 100) {
      pts.push({ ts: ev.ts, score: to, grade: gradeForScore(to) });
    }
  }
  pts.sort((a, b) => a.ts - b.ts);
  return pts.slice(-20).map((pt, idx) => {
    const d = new Date(pt.ts * 1000);
    return {
      id: `${pt.ts}-${idx}`,
      ts: pt.ts,
      label: `${d.getMonth() + 1}/${d.getDate()}`,
      score: pt.score,
      grade: pt.grade,
    };
  });
}

function buildSpaceShares(events: ShieldEvent[]): GuardianSpaceShare[] {
  const counts = new Map<string, number>();
  for (const ev of events) {
    if (isSleepEv(ev) || !ev.profile_id) continue;
    if (ev.kind === "gate_trip" || ev.kind === "leak_blocked" || ev.kind === "telemetry_blocked") {
      counts.set(ev.profile_id, (counts.get(ev.profile_id) ?? 0) + ev.count);
    }
  }
  let total = 0;
  for (const v of counts.values()) total += v;
  if (total === 0) return [];
  return [...counts.entries()]
    .map(([id, count]) => ({ id, count, share: count / total }))
    .sort((a, b) => (b.count !== a.count ? b.count - a.count : a.id.localeCompare(b.id)));
}

interface ResolvedSpaceRow {
  id: string;
  name: string;
  color: string;
  count: number;
  share: number;
  selectable: boolean;
}

export function formatSharePercent(share: number, count: number): string {
  const pct = Math.round(share * 100);
  return pct === 0 && count > 0 ? "<1%" : `${pct}%`;
}

export function resolveSpaceDisplayRows(
  spaces: ReadonlyArray<GuardianSpaceShare>,
  profiles: ReadonlyArray<{ id: string; name: string; color: string }>,
): ResolvedSpaceRow[] {
  const profilesById = new Map(profiles.map((p) => [p.id, p]));
  const active: Array<{ id: string; name: string; color: string; count: number }> = [];
  let removedCount = 0;
  for (const sp of spaces) {
    if (sp.count <= 0) continue;
    const prof = profilesById.get(sp.id);
    if (prof) {
      active.push({ id: sp.id, name: prof.name, color: prof.color, count: sp.count });
    } else {
      removedCount += sp.count;
    }
  }
  const rawTotal = active.reduce((a, r) => a + r.count, 0) + removedCount;
  if (rawTotal <= 0) return [];
  const rows: ResolvedSpaceRow[] = active.slice(0, 4).map((item) => ({
    ...item,
    share: item.count / rawTotal,
    selectable: true,
  }));
  const extraActive = active.slice(4).reduce((a, r) => a + r.count, 0);
  if (extraActive > 0) {
    rows.push({
      id: "__other_spaces__",
      name: "其他空间",
      color: "slate",
      count: extraActive,
      share: extraActive / rawTotal,
      selectable: false,
    });
  }
  const removedShare = removedCount / rawTotal;
  if (removedCount > 0 && removedShare >= 0.01) {
    rows.push({
      id: "__removed_spaces__",
      name: "已移除空间",
      color: "slate",
      count: removedCount,
      share: removedShare,
      selectable: false,
    });
  }
  const sumShare = rows.reduce((a, r) => a + r.share, 0);
  if (sumShare <= 0) return [];
  return rows.map((r) => ({ ...r, share: r.share / sumShare }));
}

export interface SvgPoint {
  x: number;
  y: number;
}

export function niceCeiling(rawMax: number): number {
  const v = Math.max(4, rawMax);
  if (v <= 4) return 4;
  if (v <= 6) return 6;
  if (v <= 8) return 8;
  if (v <= 10) return 10;
  const mag = Math.pow(10, Math.floor(Math.log10(v)));
  const norm = v / mag;
  let step = 10;
  if (norm <= 1) step = 1;
  else if (norm <= 1.2) step = 1.2;
  else if (norm <= 1.6) step = 1.6;
  else if (norm <= 2) step = 2;
  else if (norm <= 2.4) step = 2.4;
  else if (norm <= 3) step = 3;
  else if (norm <= 4) step = 4;
  else if (norm <= 5) step = 5;
  else if (norm <= 6) step = 6;
  else if (norm <= 8) step = 8;
  return Math.max(4, step * mag);
}

export function smoothedSparkline(values: ReadonlyArray<number>, targetPoints = 7): number[] {
  if (values.length === 0) return [0, 0];
  let binned: number[];
  if (values.length <= targetPoints) {
    binned = [...values];
  } else {
    const k = Math.max(2, targetPoints);
    binned = Array.from({ length: k }, (_, i) => {
      const start = Math.floor((i * values.length) / k);
      const end = Math.max(start + 1, Math.floor(((i + 1) * values.length) / k));
      let sum = 0;
      let cnt = 0;
      for (let j = start; j < Math.min(values.length, end); j += 1) {
        sum += values[j] ?? 0;
        cnt += 1;
      }
      return cnt > 0 ? sum / cnt : 0;
    });
  }
  if (binned.length < 4) return binned.length >= 2 ? binned : [0, 0];
  const out = [...binned];
  for (let i = 1; i < binned.length - 1; i += 1) {
    out[i] = (binned[i - 1] ?? 0) * 0.22 + (binned[i] ?? 0) * 0.56 + (binned[i + 1] ?? 0) * 0.22;
  }
  return out;
}

export function monotoneSvgPath(points: ReadonlyArray<SvgPoint>): string {
  const first = points[0];
  if (!first) return "";
  const n = points.length;
  if (n === 1) return `M ${first.x.toFixed(1)} ${first.y.toFixed(1)}`;
  const second = points[1];
  if (n === 2 && second) {
    return `M ${first.x.toFixed(1)} ${first.y.toFixed(1)} L ${second.x.toFixed(1)} ${second.y.toFixed(1)}`;
  }

  const dx: number[] = [];
  const slope: number[] = [];
  for (let i = 0; i < n - 1; i += 1) {
    const p0 = points[i];
    const p1 = points[i + 1];
    if (!p0 || !p1) continue;
    const d = Math.max(0.001, p1.x - p0.x);
    dx.push(d);
    slope.push((p1.y - p0.y) / d);
  }
  const m = Array.from({ length: n }, () => 0);
  m[0] = slope[0] ?? 0;
  m[n - 1] = slope[n - 2] ?? 0;
  for (let i = 1; i < n - 1; i += 1) {
    const sPrev = slope[i - 1] ?? 0;
    const sCur = slope[i] ?? 0;
    m[i] = sPrev * sCur <= 0 ? 0 : (sPrev + sCur) * 0.5;
  }
  for (let i = 0; i < n - 1; i += 1) {
    const s = slope[i] ?? 0;
    if (Math.abs(s) < 0.0001) {
      m[i] = 0;
      m[i + 1] = 0;
    } else {
      const a = (m[i] ?? 0) / s;
      const b = (m[i + 1] ?? 0) / s;
      const h = Math.hypot(a, b);
      if (h > 2.2) {
        const t = 2.2 / h;
        m[i] = t * a * s;
        m[i + 1] = t * b * s;
      }
    }
  }

  let d = `M ${first.x.toFixed(1)} ${first.y.toFixed(1)}`;
  for (let i = 0; i < n - 1; i += 1) {
    const p0 = points[i];
    const p1 = points[i + 1];
    if (!p0 || !p1) continue;
    const step = (dx[i] ?? 1) / 3;
    const c1x = p0.x + step;
    const c1y = p0.y + (m[i] ?? 0) * step;
    const c2x = p1.x - step;
    const c2y = p1.y - (m[i + 1] ?? 0) * step;
    d += ` C ${c1x.toFixed(1)} ${c1y.toFixed(1)}, ${c2x.toFixed(1)} ${c2y.toFixed(1)}, ${p1.x.toFixed(1)} ${p1.y.toFixed(1)}`;
  }
  return d;
}

export function buildDeepAnalytics(params: {
  events: ShieldEvent[];
  rows: ShieldTimelineRow[];
  weekEvents: ShieldEvent[];
  weekRows: ShieldTimelineRow[];
  weekMetrics: GuardianScopedMetrics;
  monthMetrics: GuardianScopedMetrics;
  summary: ShieldEventsWeeklySummary | null;
  pulse7d: GuardianPulseBucket[];
  pulse14d: GuardianPulseBucket[];
  pulse30d: GuardianPulseBucket[];
  weekStartTs: number;
  guardSinceTs: number | null;
  now: Date;
}): GuardianDeepAnalytics {
  const {
    events,
    rows,
    weekEvents,
    weekRows,
    weekMetrics,
    monthMetrics,
    summary,
    pulse7d,
    pulse14d,
    pulse30d,
    weekStartTs,
    guardSinceTs,
    now,
  } = params;

  const nowTs = Math.floor(now.getTime() / 1000);
  const elapsedWeekSec = Math.max(0, Math.min(7 * 86_400, nowTs - weekStartTs));
  const curWeekDays = Math.max(0.25, elapsedWeekSec / 86_400);
  const prevWeekStart = weekStartTs - 7 * 86_400;
  const prevWeekEvents = events.filter((e) => e.ts >= prevWeekStart && e.ts < weekStartTs && !isSleepEv(e));
  const prevTrips = prevWeekEvents.filter((e) => e.kind === "gate_trip").reduce((a, e) => a + e.count, 0);
  const prevLeaks = prevWeekEvents.filter((e) => e.kind === "leak_blocked").reduce((a, e) => a + e.count, 0);
  const prevProt = summary?.last_week_protections ?? prevTrips + prevLeaks;
  const prevWeekDays = resolveBaselineDays(
    prevWeekStart,
    weekStartTs,
    guardSinceTs,
    prevProt > 0 || prevTrips > 0 || prevLeaks > 0,
    events.some((e) => e.ts < weekStartTs),
  );
  const hasWeekBase = prevWeekDays > 0 && elapsedWeekSec >= 3_600;
  const hasEventHistory = events.length > 0 || prevTrips + prevLeaks > 0;
  const weekDeltas: GuardianScopedDeltas = {
    protections: makeDelta(weekMetrics.protections, prevProt, curWeekDays, prevWeekDays, "week", hasWeekBase),
    trips: makeDelta(weekMetrics.gateTrips, prevTrips, curWeekDays, prevWeekDays, "week", hasWeekBase && hasEventHistory),
    leaks: makeDelta(weekMetrics.leaksBlocked, prevLeaks, curWeekDays, prevWeekDays, "week", hasWeekBase && hasEventHistory),
  };

  const midMonthTs = nowTs - 15 * 86_400;
  const monthStartTs = nowTs - 30 * 86_400;
  const recentHalf = events.filter((e) => e.ts >= midMonthTs && !isSleepEv(e));
  const earlierHalf = events.filter((e) => e.ts >= monthStartTs && e.ts < midMonthTs && !isSleepEv(e));
  const rTrips = recentHalf.filter((e) => e.kind === "gate_trip").reduce((a, e) => a + e.count, 0);
  const eTrips = earlierHalf.filter((e) => e.kind === "gate_trip").reduce((a, e) => a + e.count, 0);
  const rLeaks = recentHalf.filter((e) => e.kind === "leak_blocked").reduce((a, e) => a + e.count, 0);
  const eLeaks = earlierHalf.filter((e) => e.kind === "leak_blocked").reduce((a, e) => a + e.count, 0);
  const prevMonthDays = resolveBaselineDays(
    monthStartTs,
    midMonthTs,
    guardSinceTs,
    eTrips + eLeaks > 0,
    events.some((e) => e.ts >= monthStartTs && e.ts < midMonthTs),
  );
  const hasMonthBase = prevMonthDays > 0;
  const monthDeltas: GuardianScopedDeltas = {
    protections: makeDelta(rTrips + rLeaks, eTrips + eLeaks, 15, prevMonthDays, "month", hasMonthBase),
    trips: makeDelta(rTrips, eTrips, 15, prevMonthDays, "month", hasMonthBase),
    leaks: makeDelta(rLeaks, eLeaks, 15, prevMonthDays, "month", hasMonthBase),
  };

  const { cells: dailyHeat30d, quietDays: quietDays30d } = buildHeat30d(pulse30d, now);
  const { slots: hourlyRhythm24h, peak: peakHourSlot } = buildHourlyRhythm(events);

  return {
    weekDeltas,
    monthDeltas,
    weekSparklines: buildSparklines(pulse7d, rows, 7, now),
    monthSparklines: buildSparklines(pulse14d, rows, 14, now),
    weekCauses: buildCauseSlices(weekEvents),
    monthCauses: buildCauseSlices(events),
    weekComposition: buildCompositionSlices(weekMetrics, weekEvents),
    monthComposition: buildCompositionSlices(monthMetrics, events),
    dailyHeat30d,
    quietDays30d,
    hourlyRhythm24h,
    peakHourSlot,
    weekRecovery: buildRecoveryStats(weekRows),
    monthRecovery: buildRecoveryStats(rows),
    purityTrend: buildPurityTrend(events),
    weekSpaces: buildSpaceShares(weekEvents),
    monthSpaces: buildSpaceShares(events),
  };
}
