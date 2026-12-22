import type { ProxyGateStatus, ShieldEvent, ShieldEventsWeeklySummary } from "@/types/core";
import { GUARDIAN_RANK_EDITIONS, getGuardianEdition, type GuardianRankEdition } from "./guardianCatalog";
import {
  buildDeepAnalytics,
  type EventsCategoryFilter,
  type EventsTimeScope,
  type GuardianDeepAnalytics,
  type GuardianPulseBucket,
  type GuardianScopedMetrics,
  type ShieldTimelineRow,
} from "./eventsDeepAnalytics";

export type {
  EventsCategoryFilter,
  EventsTimeScope,
  GuardianCauseSlice,
  GuardianDeepAnalytics,
  GuardianDeltaTone,
  GuardianHeatCell,
  GuardianHourSlot,
  GuardianPeriodDelta,
  GuardianPulseBucket,
  GuardianPurityPoint,
  GuardianRecoveryBucket,
  GuardianRecoveryStats,
  GuardianScopedDeltas,
  GuardianScopedMetrics,
  GuardianSpaceShare,
  GuardianSparklineSet,
  ShieldTimelineRow,
} from "./eventsDeepAnalytics";

export type EventsPulseGranularity = "day24h" | "days7" | "days14" | "days30";
export type LiveGateState = "unknown" | "stopped" | "open" | "paused";

export function deriveLiveGateState(status: ProxyGateStatus | null): LiveGateState {
  if (!status) return "unknown";
  if (!status.running) return "stopped";
  return status.mode === "open" ? "open" : "paused";
}

interface GuardianTier {
  level: number;
  title: string;
  power: number;
  minPower: number;
  nextPower: number | null;
  nextTitle: string | null;
  edition: GuardianRankEdition;
  progress: number;
  remaining: number | null;
}

export function resolveGuardianTier(power: number): GuardianTier {
  let idx = 0;
  for (let i = 0; i < GUARDIAN_RANK_EDITIONS.length; i += 1) {
    const candidate = GUARDIAN_RANK_EDITIONS[i];
    if (candidate && power >= candidate.minPower) idx = i;
  }
  const cur = GUARDIAN_RANK_EDITIONS[idx] ?? GUARDIAN_RANK_EDITIONS[0];
  const next = GUARDIAN_RANK_EDITIONS[idx + 1] ?? null;
  const progress =
    next && next.minPower > cur.minPower
      ? Math.max(0, Math.min(1, (power - cur.minPower) / (next.minPower - cur.minPower)))
      : 1;
  return {
    level: cur.level,
    title: cur.title,
    power,
    minPower: cur.minPower,
    nextPower: next ? next.minPower : null,
    nextTitle: next ? next.title : null,
    edition: cur,
    progress,
    remaining: next ? Math.max(0, next.minPower - power) : null,
  };
}

export interface GuardianAchievement {
  id: string;
  title: string;
  unlocked: boolean;
  statLine: string;
  story: string;
  progress: number;
  accent: "emerald" | "amber" | "terracotta" | "teal" | "indigo";
}

interface GuardianDayGroup {
  dayKey: string;
  label: string;
  rows: ShieldTimelineRow[];
  trips: number;
  leaks: number;
  avgRestoreSeconds: number | null;
  sleepPauses: number;
}

export interface GuardianBoardSnapshot {
  allRows: ShieldTimelineRow[];
  tier: GuardianTier;
  weekMetrics: GuardianScopedMetrics;
  monthMetrics: GuardianScopedMetrics;
  achievements: GuardianAchievement[];
  pulse24h: GuardianPulseBucket[];
  pulse7d: GuardianPulseBucket[];
  pulse14d: GuardianPulseBucket[];
  pulse30d: GuardianPulseBucket[];
  deep: GuardianDeepAnalytics;
  recommendedPulse: EventsPulseGranularity;
  unlockedCount: number;
  guardSinceTs: number | null;
  guardedDays: number;
  weekElapsedDays: number;
  monthElapsedDays: number;
}

const MIN_VALID_GUARD_TS = 1_577_836_800;

export function formatGuardSinceDate(ts: number | null): string | null {
  if (ts === null || ts < MIN_VALID_GUARD_TS) return null;
  const d = new Date(ts * 1000);
  return `${d.getFullYear()} 年 ${d.getMonth() + 1} 月 ${d.getDate()} 日`;
}

const PAUSE_SAMPLE_GRACE_SEC = 65;

export function isSleepRelated(ev: ShieldEvent): boolean {
  return ev.detail === "wake" && (ev.kind === "gate_trip" || ev.kind === "leak_blocked");
}

function tagSleepEpisodes(raw: ShieldEvent[]): ShieldEvent[] {
  let sleepUntil: number | null = null;
  return raw.map((ev) => {
    if (ev.kind === "gate_trip") {
      sleepUntil = ev.detail === "wake" ? Number.MAX_SAFE_INTEGER : null;
      return ev;
    }
    if (ev.kind === "gate_restore") {
      if (sleepUntil === Number.MAX_SAFE_INTEGER) sleepUntil = ev.ts + PAUSE_SAMPLE_GRACE_SEC;
      return ev;
    }
    if (ev.kind === "leak_blocked" && ev.detail === "" && sleepUntil !== null && ev.ts <= sleepUntil) {
      return { ...ev, detail: "wake" };
    }
    return ev;
  });
}

function buildTimelineRows(events: ShieldEvent[]): ShieldTimelineRow[] {
  const rows: ShieldTimelineRow[] = [];
  let openPause: number | null = null;
  let closedPause: { row: number; graceUntil: number } | null = null;

  events.forEach((ev, idx) => {
    const id = `${ev.ts}-${ev.kind}-${idx}`;
    if (ev.kind === "gate_trip") {
      rows.push({ id, event: ev, pausedSeconds: null, blockedDuringPause: 0 });
      openPause = rows.length - 1;
      closedPause = null;
      return;
    }
    if (ev.kind === "leak_blocked") {
      const targetIdx =
        openPause ?? (closedPause && ev.ts <= closedPause.graceUntil ? closedPause.row : null);
      let targetRow = targetIdx !== null ? rows[targetIdx] : undefined;
      if (ev.detail) {
        targetRow = undefined;
        for (let i = rows.length - 1; i >= 0; i--) {
          const row = rows[i];
          if (row && row.event.kind === "gate_trip" && row.event.profile_id === ev.profile_id &&
              row.event.detail === ev.detail &&
              (row.pausedSeconds === null || ev.ts <= row.event.ts + row.pausedSeconds + PAUSE_SAMPLE_GRACE_SEC)) {
            targetRow = row;
            break;
          }
        }
      }
      if (targetRow) {
        targetRow.blockedDuringPause += ev.count;
        return;
      }
      const last = rows[rows.length - 1];
      if (last && last.event.kind === "leak_blocked" && last.event.detail === ev.detail && ev.ts - last.event.ts <= 300) {
        rows[rows.length - 1] = {
          ...last,
          event: { ...ev, count: last.event.count + ev.count },
        };
        return;
      }
      rows.push({ id, event: ev, pausedSeconds: null, blockedDuringPause: 0 });
      return;
    }
    if (ev.kind === "gate_restore") {
      const openTrip = openPause !== null ? rows[openPause] : undefined;
      if (openPause !== null && openTrip) {
        rows[openPause] = {
          ...openTrip,
          pausedSeconds: Math.max(1, ev.ts - openTrip.event.ts),
        };
        closedPause = { row: openPause, graceUntil: ev.ts + PAUSE_SAMPLE_GRACE_SEC };
        openPause = null;
        return;
      }
      rows.push({ id, event: ev, pausedSeconds: null, blockedDuringPause: 0 });
      return;
    }
    rows.push({ id, event: ev, pausedSeconds: null, blockedDuringPause: 0 });
  });

  return rows.reverse();
}

export function formatDuration(seconds: number): string {
  const s = Math.max(1, Math.round(seconds));
  if (s < 60) return `${s} 秒`;
  if (s < 3600) return `${Math.floor(s / 60)} 分钟`;
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return m === 0 ? `${h} 小时` : `${h} 小时 ${m} 分钟`;
}

export function formatEventTitle(ev: ShieldEvent): string {
  switch (ev.kind) {
    case "gate_trip":
      if (ev.detail === "wake") return "电脑进入睡眠，已暂停访问";
      if (ev.detail === "drift") return "出口 IP 变化，已自动断开 Claude 流量";
      if (ev.detail === "direct_mode") return "代理切入直连模式，已立即断开 Claude 流量";
      if (ev.detail === "route_changed") return "代理路由变化，已暂停访问";
      if (ev.detail === "upstream_wave_drop") return "上游连接中断，已暂停访问";
      if (ev.detail === "backend_restart") return "代理后端连接中断，已暂停访问";
      if (ev.detail === "utun_changed") return "虚拟网卡状态变化，已立即暂停访问";
      if (ev.detail === "offline") return "代理中断，已自动暂停访问防止裸连";
      return "出口无法核验，已自动暂停访问";
    case "gate_restore":
      return "出口核验通过，已恢复访问";
    case "leak_blocked":
      return ev.detail === "wake"
        ? `睡眠期间拦下 ${ev.count} 次后台连接`
        : `暂停期间拦截了 ${ev.count} 次连接尝试`;
    case "telemetry_blocked":
      return `拦截了 ${ev.count} 次遥测上报`;
    case "purity_change": {
      const parts = ev.detail.split(":");
      if (parts.length === 2) return `出口纯净度 ${parts[0]} → ${parts[1]}`;
      return "出口纯净度发生变化";
    }
    case "node_switch":
      return "已自动切换到同地区的更好节点";
    case "profile_switch":
      return "已切换身份空间";
    case "space_purify":
      return ev.detail === "clean" ? "已完成空间净尘（复检零残留）" : "已执行空间净尘（部分项需手动处理）";
    case "patrol_result": {
      if (ev.detail === "passed") return "自动巡检通过";
      if (ev.detail === "offline") return "自动巡检时连不上网络，这次没有检测";
      const n = ev.detail.split(":").pop();
      return n ? `自动巡检发现 ${n} 项需要注意` : "自动巡检发现需要注意的问题";
    }
    case "usage_alert":
      return ev.detail === "burst" ? "最近一小时用量偏高提醒" : "检测到自动化调用 Claude";
    case "usage_blocked":
      return "已按严格模式停止异常后台调用";
    default:
      return "防护事件";
  }
}

export function parsePurityDelta(ev: ShieldEvent): { from: number; to: number } | null {
  if (ev.kind !== "purity_change") return null;
  const parts = ev.detail.split(":").map((s) => Number(s));
  const from = parts[0];
  const to = parts[1];
  if (parts.length !== 2 || from === undefined || to === undefined || Number.isNaN(from) || Number.isNaN(to)) {
    return null;
  }
  return { from, to };
}

function matchesCategory(ev: ShieldEvent, filter: EventsCategoryFilter): boolean {
  if (filter === "all") return true;
  if (filter === "trips") return ev.kind === "gate_trip" || ev.kind === "gate_restore";
  if (filter === "leaks") return ev.kind === "leak_blocked" || ev.kind === "telemetry_blocked";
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

export function mondayStartTimestamp(now: Date): number {
  const weekday = now.getDay();
  const daysFromMonday = (weekday + 6) % 7;
  const mon = new Date(now.getFullYear(), now.getMonth(), now.getDate() - daysFromMonday);
  return Math.floor(mon.getTime() / 1000);
}

function dayKeyOf(date: Date): string {
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
}

function computeMetrics(
  events: ShieldEvent[],
  rows: ShieldTimelineRow[],
  summaryOverride: ShieldEventsWeeklySummary | null,
): GuardianScopedMetrics {
  let trips = 0;
  let leaks = 0;
  let telemetry = 0;
  let purityChanges = 0;
  let offline = 0;
  let wake = 0;

  for (const ev of events) {
    if (ev.kind === "gate_trip") {
      if (isSleepRelated(ev)) {
        wake += ev.count;
        continue;
      }
      trips += ev.count;
      if (ev.detail === "offline") offline += ev.count;
    } else if (ev.kind === "leak_blocked") {
      if (!isSleepRelated(ev)) leaks += ev.count;
    } else if (ev.kind === "telemetry_blocked") {
      telemetry += ev.count;
    } else if (ev.kind === "purity_change") {
      purityChanges += ev.count;
    }
  }

  const durations: number[] = [];
  for (const r of rows) {
    if (r.event.kind === "gate_trip" && !isSleepRelated(r.event) && r.pausedSeconds !== null) {
      durations.push(Math.max(1, r.pausedSeconds));
    }
  }

  const avgRestoreSeconds =
    durations.length > 0 ? Math.round(durations.reduce((a, b) => a + b, 0) / durations.length) : null;
  const fastestRestoreSeconds = durations.length > 0 ? Math.min(...durations) : null;

  const gateTrips = summaryOverride?.gate_trips ?? trips;
  const leaksBlocked = summaryOverride?.leaks_blocked ?? leaks;
  const telemetryBlocked = summaryOverride?.telemetry_blocked ?? telemetry;
  const finalPurity = summaryOverride?.purity_changes ?? purityChanges;
  const protections = summaryOverride?.protections ?? gateTrips + leaksBlocked;

  return {
    gateTrips,
    leaksBlocked,
    telemetryBlocked,
    purityChanges: finalPurity,
    protections,
    offlineTrips: offline,
    wakeTrips: wake,
    avgRestoreSeconds,
    fastestRestoreSeconds,
    restoredTripsCount: durations.length,
  };
}

function makeBucket(
  id: number,
  title: string,
  axisLabel: string | null,
  trips: number,
  leaks: number,
  telemetry: number,
  envOps: number,
  isCurrent: boolean,
): GuardianPulseBucket {
  const riskCount = trips + leaks;
  const totalCount = trips + leaks + telemetry + envOps;
  let hoverSummary = `${title} · 平稳守护，无异常触发`;
  if (totalCount > 0) {
    const parts: string[] = [];
    if (trips > 0) parts.push(`断流 ${trips}`);
    if (leaks > 0) parts.push(`拦停 ${leaks} 次`);
    if (telemetry > 0) parts.push(`遥测 ${telemetry}`);
    if (envOps > 0) parts.push(`环境 ${envOps}`);
    hoverSummary = `${title} · ${parts.join(" · ")}`;
  }
  return { id, title, axisLabel, trips, leaks, telemetry, envOps, isCurrent, riskCount, totalCount, hoverSummary };
}

function build24hBuckets(events: ShieldEvent[], now: Date): GuardianPulseBucket[] {
  const curHour = new Date(now.getFullYear(), now.getMonth(), now.getDate(), now.getHours());
  const slots = Array.from({ length: 24 }, (_, idx) => {
    const start = new Date(curHour.getTime() - (23 - idx) * 3600_000);
    return { start, trips: 0, leaks: 0, tel: 0, env: 0 };
  });
  const earliestMs = slots[0]?.start.getTime() ?? curHour.getTime();

  for (const ev of events) {
    if (isSleepRelated(ev)) continue;
    const ms = ev.ts * 1000;
    if (ms < earliestMs) continue;
    const idx = Math.floor((ms - earliestMs) / 3600_000);
    const slot = slots[idx];
    if (!slot) continue;
    if (ev.kind === "gate_trip") slot.trips += ev.count;
    else if (ev.kind === "leak_blocked") slot.leaks += ev.count;
    else if (ev.kind === "telemetry_blocked") slot.tel += ev.count;
    else if (
      ev.kind === "purity_change" ||
      ev.kind === "node_switch" ||
      ev.kind === "profile_switch" ||
      ev.kind === "space_purify" ||
      ev.kind === "patrol_result" ||
      ev.kind === "usage_alert" ||
      ev.kind === "usage_blocked"
    ) {
      slot.env += ev.count;
    }
  }

  return slots.map((s, idx) => {
    const h = s.start.getHours();
    const nh = (h + 1) % 24;
    const title = `${String(h).padStart(2, "0")}:00–${String(nh).padStart(2, "0")}:00`;
    const axis =
      idx === 0 || idx === 6 || idx === 12 || idx === 18 || idx === 23
        ? idx === 23
          ? "现在"
          : `${String(h).padStart(2, "0")}:00`
        : null;
    return makeBucket(idx, title, axis, s.trips, s.leaks, s.tel, s.env, idx === 23);
  });
}

function buildDailyBuckets(days: number, events: ShieldEvent[], now: Date): GuardianPulseBucket[] {
  const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const slots = Array.from({ length: days }, (_, idx) => {
    const start = new Date(todayStart.getTime() - (days - 1 - idx) * 86400_000);
    return { start, trips: 0, leaks: 0, tel: 0, env: 0 };
  });
  const earliestMs = slots[0]?.start.getTime() ?? todayStart.getTime();

  for (const ev of events) {
    if (isSleepRelated(ev)) continue;
    const d = new Date(ev.ts * 1000);
    const dayStart = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
    const idx = Math.round((dayStart - earliestMs) / 86400_000);
    const slot = slots[idx];
    if (!slot) continue;
    if (ev.kind === "gate_trip") slot.trips += ev.count;
    else if (ev.kind === "leak_blocked") slot.leaks += ev.count;
    else if (ev.kind === "telemetry_blocked") slot.tel += ev.count;
    else if (
      ev.kind === "purity_change" ||
      ev.kind === "node_switch" ||
      ev.kind === "profile_switch" ||
      ev.kind === "space_purify" ||
      ev.kind === "patrol_result" ||
      ev.kind === "usage_alert" ||
      ev.kind === "usage_blocked"
    ) {
      slot.env += ev.count;
    }
  }

  const step = days <= 7 ? 2 : days <= 14 ? 3 : 7;
  const minTailGap = days <= 7 ? 1 : Math.max(2, Math.ceil(step / 2));

  return slots.map((s, idx) => {
    const isLast = idx === slots.length - 1;
    const shortMd = `${s.start.getMonth() + 1}/${s.start.getDate()}`;
    const title = isLast ? "今天" : shortMd;
    const isEdge = idx === 0 || isLast || (idx % step === 0 && slots.length - 1 - idx >= minTailGap);
    const axis = isEdge ? (isLast ? "今天" : shortMd) : null;
    return makeBucket(idx, title, axis, s.trips, s.leaks, s.tel, s.env, isLast);
  });
}

function computeAchievements(
  events: ShieldEvent[],
  monthMetrics: GuardianScopedMetrics,
  nodeSwitches30d: number,
  totalPatrols30d: number,
  profileSwitches30d: number,
): GuardianAchievement[] {
  const fastUnlocked = monthMetrics.restoredTripsCount > 0;
  const fastest = monthMetrics.fastestRestoreSeconds;
  const leaks = monthMetrics.leaksBlocked;
  const wallSteps = [10, 50, 100, 500, 1000] as const;
  let wallLv = 0;
  let nextGoal = 10;
  for (let i = 0; i < wallSteps.length; i += 1) {
    const step = wallSteps[i] ?? 1000;
    if (leaks >= step) wallLv = i + 1;
    else {
      nextGoal = step;
      break;
    }
  }
  const peakLeak = events
    .filter((e) => e.kind === "leak_blocked" && !isSleepRelated(e))
    .reduce((max, e) => Math.max(max, e.count), 0);
  const nightCount = monthMetrics.wakeTrips + monthMetrics.offlineTrips;

  let bestSurgeDelta = 0;
  let bestSurge: { from: number; to: number } | null = null;
  for (const e of events) {
    const p = parsePurityDelta(e);
    if (p && p.to - p.from > bestSurgeDelta) {
      bestSurgeDelta = p.to - p.from;
      bestSurge = p;
    }
  }
  const surgeQualified =
    (bestSurge !== null && (bestSurgeDelta >= 15 || bestSurge.to >= 90)) || nodeSwitches30d > 0;

  const sentinelTotal = profileSwitches30d + totalPatrols30d;

  return [
    {
      id: "fast_cut",
      title: "极速复原",
      unlocked: fastUnlocked,
      statLine: fastest !== null ? `最快 ${formatDuration(fastest)}` : "待触发",
      story: fastUnlocked
        ? `近 30 天自动断流复原 ${monthMetrics.restoredTripsCount} 次，最快 ${formatDuration(fastest ?? 1)}恢复。`
        : "首次触发自动断流并核验复原后解锁。",
      progress: fastUnlocked ? 1 : 0,
      accent: "amber",
    },
    {
      id: "iron_wall",
      title: "累计拦截",
      unlocked: wallLv > 0,
      statLine: leaks > 0 ? `累计 ${leaks.toLocaleString()} 次` : "0 / 10",
      story:
        wallLv > 0
          ? `近 30 天累计拦下 ${leaks.toLocaleString()} 次异常连接${leaks >= 1000 ? "，已达最高阶。" : `，再拦 ${(nextGoal - leaks).toLocaleString()} 次进阶。`}`
          : "暂停保护期间累计拦下 10 次异常连接后解锁。",
      progress: leaks >= 1000 ? 1 : Math.min(1, leaks / nextGoal),
      accent: "terracotta",
    },
    {
      id: "wave_breaker",
      title: "单次连挡",
      unlocked: peakLeak >= 15,
      statLine: peakLeak > 0 ? `最高 ${peakLeak.toLocaleString()} 次` : "0 / 15",
      story:
        peakLeak >= 15
          ? `单次断流期间连续拦下 ${peakLeak.toLocaleString()} 次重连。`
          : `单次断流期间连续拦下 15 次后解锁（当前最高 ${peakLeak.toLocaleString()} 次）。`,
      progress: Math.min(1, peakLeak / 15),
      accent: "amber",
    },
    {
      id: "night_watch",
      title: "离线护航",
      unlocked: nightCount > 0,
      statLine: nightCount > 0 ? `护航 ${nightCount.toLocaleString()} 次` : "待触发",
      story:
        nightCount > 0
          ? `休眠暂停 ${monthMetrics.wakeTrips} 次、代理中断断流 ${monthMetrics.offlineTrips} 次，全程防裸连。`
          : "电脑休眠或代理中断自动锁闸后解锁。",
      progress: nightCount > 0 ? 1 : 0,
      accent: "indigo",
    },
    {
      id: "purity_surge",
      title: "纯净跃升",
      unlocked: surgeQualified,
      statLine: bestSurge ? `${bestSurge.from} → ${bestSurge.to}` : nodeSwitches30d > 0 ? `换节点 ${nodeSwitches30d} 次` : "待达成",
      story: surgeQualified
        ? bestSurge
          ? `出口纯净度从 ${bestSurge.from} 升至 ${bestSurge.to}（+${bestSurgeDelta}）。`
          : `近 30 天自动切至同地区更优节点 ${nodeSwitches30d} 次。`
        : "纯净度单次提升 15 分、达 90 分或自动换节点后解锁。",
      progress: surgeQualified ? 1 : Math.min(0.85, Math.max(0, bestSurgeDelta) / 15),
      accent: "emerald",
    },
    {
      id: "space_sentinel",
      title: "空间巡检",
      unlocked: sentinelTotal > 0,
      statLine:
        profileSwitches30d > 0 && totalPatrols30d > 0
          ? `空间 ${profileSwitches30d} · 巡检 ${totalPatrols30d}`
          : profileSwitches30d > 0
            ? `切换 ${profileSwitches30d} 次`
            : totalPatrols30d > 0
              ? `巡检 ${totalPatrols30d} 次`
              : "待触发",
      story:
        sentinelTotal > 0
          ? `近 30 天完成 ${profileSwitches30d} 次空间切换、${totalPatrols30d} 次自动巡检。`
          : "切换身份空间或完成一次自动巡检后解锁。",
      progress: sentinelTotal > 0 ? 1 : 0,
      accent: "teal",
    },
  ];
}

export function buildGuardianBoardSnapshot(
  rawEvents: ShieldEvent[],
  summary: ShieldEventsWeeklySummary | null,
  now = new Date(),
): GuardianBoardSnapshot {
  const events = tagSleepEpisodes(rawEvents);
  const allRows = buildTimelineRows(events);
  const weekStartTs = summary?.week_start_ts ?? mondayStartTimestamp(now);

  const weekEvents = events.filter((e) => e.ts >= weekStartTs);
  const weekRows = allRows.filter((r) => r.event.ts >= weekStartTs);
  const weekMetrics = computeMetrics(weekEvents, weekRows, summary);
  const monthMetrics = computeMetrics(events, allRows, null);

  const activeDayKeys = new Set(events.map((e) => dayKeyOf(new Date(e.ts * 1000))));
  const nodeSwitches30d = events.filter((e) => e.kind === "node_switch").reduce((acc, e) => acc + e.count, 0);
  const passedPatrols30d = events
    .filter((e) => e.kind === "patrol_result" && e.detail === "passed")
    .reduce((acc, e) => acc + e.count, 0);
  const totalPatrols30d = events
    .filter((e) => e.kind === "patrol_result" && e.detail !== "offline")
    .reduce((acc, e) => acc + e.count, 0);
  const profileSwitches30d = events.filter((e) => e.kind === "profile_switch").reduce((acc, e) => acc + e.count, 0);

  const power =
    monthMetrics.gateTrips * 15 +
    monthMetrics.leaksBlocked +
    monthMetrics.telemetryBlocked +
    nodeSwitches30d * 20 +
    passedPatrols30d * 10 +
    activeDayKeys.size * 12;

  const tier = resolveGuardianTier(power);
  const achievements = computeAchievements(events, monthMetrics, nodeSwitches30d, totalPatrols30d, profileSwitches30d);
  const todayKey = dayKeyOf(now);
  const hasOlderThanToday = [...activeDayKeys].some((k) => k < todayKey);

  const summarySince =
    summary?.guard_since_ts != null && summary.guard_since_ts >= MIN_VALID_GUARD_TS
      ? summary.guard_since_ts
      : null;
  let earliestEventTs: number | null = null;
  for (const ev of events) {
    if (ev.ts >= MIN_VALID_GUARD_TS && (earliestEventTs === null || ev.ts < earliestEventTs)) {
      earliestEventTs = ev.ts;
    }
  }
  const guardSinceTs =
    summarySince !== null && earliestEventTs !== null
      ? Math.min(summarySince, earliestEventTs)
      : summarySince ?? earliestEventTs;

  const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const fromSummary = Math.max(0, summary?.guarded_days ?? 0);
  let guardedDays = fromSummary;
  if (guardSinceTs !== null) {
    const startDate = new Date(guardSinceTs * 1000);
    const startDay = new Date(startDate.getFullYear(), startDate.getMonth(), startDate.getDate()).getTime();
    const computed = Math.max(0, Math.round((todayStart - startDay) / 86_400_000)) + 1;
    guardedDays = Math.max(computed, fromSummary);
  }
  const weekStartDate = new Date(weekStartTs * 1000);
  const weekStartDay = new Date(weekStartDate.getFullYear(), weekStartDate.getMonth(), weekStartDate.getDate()).getTime();
  const rawWeekDays = Math.max(1, Math.min(7, Math.round((todayStart - weekStartDay) / 86_400_000) + 1));
  const weekElapsedDays = guardedDays > 0 ? Math.min(rawWeekDays, guardedDays) : rawWeekDays;
  const monthElapsedDays = guardedDays > 0 ? Math.min(30, guardedDays) : 30;

  const pulse24h = build24hBuckets(events, now);
  const pulse7d = buildDailyBuckets(7, events, now);
  const pulse14d = buildDailyBuckets(14, events, now);
  const pulse30d = buildDailyBuckets(30, events, now);
  const deep = buildDeepAnalytics({
    events,
    rows: allRows,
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
  });

  return {
    allRows,
    tier,
    weekMetrics,
    monthMetrics,
    achievements,
    pulse24h,
    pulse7d,
    pulse14d,
    pulse30d,
    deep,
    recommendedPulse: hasOlderThanToday ? "days14" : "day24h",
    unlockedCount: achievements.filter((a) => a.unlocked).length,
    guardSinceTs,
    guardedDays,
    weekElapsedDays,
    monthElapsedDays,
  };
}

export function filterDayGroups(
  snapshot: GuardianBoardSnapshot,
  filter: EventsCategoryFilter,
  scope: EventsTimeScope,
  weekStartTs: number,
  now = new Date(),
  causeDetail: string | null = null,
  spaceId: string | null = null,
): GuardianDayGroup[] {
  const knownCauses = new Set(["drift", "offline", "route_changed", "upstream_wave_drop", "backend_restart", "direct_mode", "utun_changed"]);
  const scoped = snapshot.allRows.filter((r) => {
    if (scope === "week" && r.event.ts < weekStartTs) return false;
    if (spaceId && r.event.profile_id !== spaceId) return false;
    if (causeDetail) {
      if (r.event.kind !== "gate_trip" || isSleepRelated(r.event)) return false;
      const norm = knownCauses.has(r.event.detail) ? r.event.detail : "unknown_exit";
      return norm === causeDetail;
    }
    return matchesCategory(r.event, filter) || (filter === "leaks" && r.blockedDuringPause > 0 && !isSleepRelated(r.event));
  });

  const grouped = new Map<string, ShieldTimelineRow[]>();
  for (const row of scoped) {
    const key = dayKeyOf(new Date(row.event.ts * 1000));
    const list = grouped.get(key) ?? [];
    list.push(row);
    grouped.set(key, list);
  }

  const todayKey = dayKeyOf(now);
  const yesterdayKey = dayKeyOf(new Date(now.getTime() - 86400_000));

  return [...grouped.entries()]
    .sort((a, b) => b[0].localeCompare(a[0]))
    .map(([dayKey, rows]) => {
      const firstRow = rows[0];
      const sampleDate = firstRow ? new Date(firstRow.event.ts * 1000) : now;
      let label = `${sampleDate.getMonth() + 1}月${sampleDate.getDate()}日`;
      if (dayKey === todayKey) label = "今天";
      else if (dayKey === yesterdayKey) label = "昨天";

      let trips = 0;
      let leaks = 0;
      let restoreSum = 0;
      let restoreCount = 0;
      let sleepPauses = 0;

      for (const r of rows) {
        if (isSleepRelated(r.event) && r.event.kind === "leak_blocked") continue;
        if (r.event.kind === "gate_trip" && isSleepRelated(r.event)) {
          sleepPauses += r.event.count;
        } else if (r.event.kind === "gate_trip") {
          trips += r.event.count;
          leaks += r.blockedDuringPause;
          if (r.pausedSeconds !== null) {
            restoreSum += Math.max(1, r.pausedSeconds);
            restoreCount += 1;
          }
        } else if (r.event.kind === "leak_blocked") {
          leaks += r.event.count;
        }
      }

      return {
        dayKey,
        label,
        rows,
        trips,
        leaks,
        avgRestoreSeconds: restoreCount > 0 ? Math.round(restoreSum / restoreCount) : null,
        sleepPauses,
      };
    });
}

export function getDisplayEditionForWardrobe(equippedLevel: number | null, tier: GuardianTier): GuardianRankEdition {
  if (equippedLevel !== null && equippedLevel <= tier.level) {
    return getGuardianEdition(equippedLevel);
  }
  return tier.edition;
}
