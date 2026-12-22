import { useMemo, useState } from "react";
import {
  AlertTriangle,
  ArrowLeftRight,
  Check,
  CheckCircle2,
  ChevronDown,
  Clock,
  EyeOff,
  Filter,
  Hand,
  Lock,
  MoonStar,
  SearchCheck,
  ShieldCheck,
  Sparkles,
  Users,
  X,
  Zap,
} from "lucide-react";
import { useShield } from "@/state/useShield";
import {
  buildGuardianBoardSnapshot,
  deriveLiveGateState,
  filterDayGroups,
  formatDuration,
  formatEventTitle,
  isSleepRelated,
  mondayStartTimestamp,
  parsePurityDelta,
  type EventsCategoryFilter,
  type EventsPulseGranularity,
  type EventsTimeScope,
  type ShieldTimelineRow,
} from "@/state/eventsAnalytics";
import {
  ShieldCard,
  ShieldChip,
  ShieldEmptyState,
  ShieldSecondaryButton,
  ShieldSegmentedControl,
  ShieldSkeleton,
} from "@/components/ui/ShieldPrimitives";
import { GuardianHeroBanner, GuardianRecoveryPurityCard } from "./DashboardEventsWidgets";
import {
  GuardianCauseDonutCard,
  GuardianRhythmHeatmapCard,
  GuardianTrendAreaChartCard,
} from "./DashboardEventsCharts";

function rowIcon(row: ShieldTimelineRow) {
  const { kind, detail } = row.event;
  if (kind === "gate_trip") return detail === "wake" ? MoonStar : Zap;
  if (kind === "gate_restore") return CheckCircle2;
  if (kind === "leak_blocked") return Hand;
  if (kind === "telemetry_blocked") return EyeOff;
  if (kind === "purity_change") return SearchCheck;
  if (kind === "node_switch") return ArrowLeftRight;
  if (kind === "profile_switch") return Users;
  if (kind === "space_purify") return Sparkles;
  if (kind === "usage_alert") return AlertTriangle;
  if (kind === "usage_blocked") return ShieldCheck;
  return CheckCircle2;
}

function rowIconColor(row: ShieldTimelineRow): string {
  const { kind } = row.event;
  if (kind === "gate_trip" || kind === "usage_alert") return "var(--warn-amber)";
  if (kind === "leak_blocked") return "var(--claude-spark)";
  if (kind === "gate_restore" || kind === "usage_blocked") return "var(--safe-green)";
  if (kind === "purity_change") {
    const p = parsePurityDelta(row.event);
    return p && p.to >= p.from ? "var(--safe-green)" : "var(--warn-amber)";
  }
  return "var(--subtle-label)";
}

function formatHHMM(ts: number): string {
  const d = new Date(ts * 1000);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

function causeLabel(detail: string): string {
  switch (detail) {
    case "drift": return "出口 IP 变化";
    case "offline": return "代理中断";
    case "route_changed": return "代理路由变化";
    case "upstream_wave_drop": return "上游连接中断";
    case "backend_restart": return "后端中断";
    case "direct_mode": return "直连模式";
    case "utun_changed": return "虚拟网卡变化";
    default: return "出口无法核验";
  }
}

export function DashboardEventsSection({
  onOpenGallery,
}: {
  onOpenGallery: () => void;
}) {
  const shield = useShield();
  const [scope, setScope] = useState<EventsTimeScope>("month");
  const [category, setCategory] = useState<EventsCategoryFilter>("all");
  const [causeFilter, setCauseFilter] = useState<string | null>(null);
  const [spaceFilter, setSpaceFilter] = useState<string | null>(null);
  const [pulseOverride, setPulseOverride] = useState<EventsPulseGranularity | null>(null);
  const [expandedDays, setExpandedDays] = useState<Set<string>>(() => new Set());

  const snapshot = useMemo(
    () => buildGuardianBoardSnapshot(shield.events, shield.weeklySummary),
    [shield.events, shield.weeklySummary],
  );
  const gateState = deriveLiveGateState(shield.gateStatus);
  const activePulse = pulseOverride ?? snapshot.recommendedPulse;
  const pulseBuckets =
    activePulse === "day24h"
      ? snapshot.pulse24h
      : activePulse === "days7"
        ? snapshot.pulse7d
        : activePulse === "days14"
          ? snapshot.pulse14d
          : snapshot.pulse30d;

  const weekStartTs = shield.weeklySummary?.week_start_ts ?? mondayStartTimestamp(new Date());
  const groups = filterDayGroups(snapshot, category, scope, weekStartTs, new Date(), causeFilter, spaceFilter);
  const filteredCount = groups.reduce((acc, g) => acc + g.rows.length, 0);
  const profiles = shield.profileStore?.profiles ?? [];
  const profilesById = new Map(profiles.map((p) => [p.id, p]));

  const newestGate = snapshot.allRows.find((r) => r.event.kind === "gate_trip" || r.event.kind === "gate_restore");
  const openPauseId = newestGate && newestGate.event.kind === "gate_trip" && newestGate.pausedSeconds === null ? newestGate.id : null;

  if (!shield.eventsLoaded) {
    return (
      <div className="space-y-4">
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
          {[0, 1, 2, 3].map((i) => (
            <ShieldCard key={i}>
              <div className="space-y-2.5">
                <ShieldSkeleton height={12} width={72} />
                <ShieldSkeleton height={28} width={96} />
                <ShieldSkeleton height={16} />
              </div>
            </ShieldCard>
          ))}
        </div>
        <ShieldCard>
          <ShieldSkeleton height={180} rounded={12} />
        </ShieldCard>
      </div>
    );
  }

  return (
    <div className="space-y-4">
      <GuardianHeroBanner
        snapshot={snapshot}
        scope={scope}
        onScopeChange={setScope}
        activeFilter={category}
        onToggleFilter={(target) => {
          setCauseFilter(null);
          setCategory((cur) => (target === "all" || cur === target ? "all" : target));
        }}
        equippedCardLevel={shield.equippedCardLevel}
        gateState={gateState}
        onOpenGallery={onOpenGallery}
      />

      <GuardianTrendAreaChartCard
        buckets={pulseBuckets}
        granularity={activePulse}
        onGranularityChange={setPulseOverride}
      />

      <div className="grid grid-cols-1 gap-3.5 lg:grid-cols-2">
        <GuardianCauseDonutCard
          causes={scope === "week" ? snapshot.deep.weekCauses : snapshot.deep.monthCauses}
          composition={scope === "week" ? snapshot.deep.weekComposition : snapshot.deep.monthComposition}
          selectedCause={causeFilter}
          onSelectSlice={(slice, isCauseMode) => {
            if (isCauseMode) {
              if (causeFilter === slice.id) {
                setCauseFilter(null);
              } else {
                setCauseFilter(slice.id);
                setCategory("trips");
              }
            } else {
              setCauseFilter(null);
              setCategory((cur) => (cur === slice.category ? "all" : slice.category));
            }
          }}
        />
        <GuardianRhythmHeatmapCard
          dailyHeat={snapshot.deep.dailyHeat30d}
          quietDays={snapshot.deep.quietDays30d}
          hourlySlots={snapshot.deep.hourlyRhythm24h}
          peakHour={snapshot.deep.peakHourSlot}
        />
      </div>

      <GuardianRecoveryPurityCard
        recovery={scope === "week" ? snapshot.deep.weekRecovery : snapshot.deep.monthRecovery}
        purityTrend={snapshot.deep.purityTrend}
        spaces={scope === "week" ? snapshot.deep.weekSpaces : snapshot.deep.monthSpaces}
        profiles={profiles}
        selectedSpaceId={spaceFilter}
        onSelectSpace={(id) => setSpaceFilter((cur) => (cur === id ? null : id))}
      />

      {/* Event Audit Log */}
      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              事件明细
            </h3>
            <span className="font-mono-num text-[12px]" style={{ color: "var(--subtle-label)" }}>
              {filteredCount} 条
            </span>
            {causeFilter && (
              <button
                type="button"
                onClick={() => setCauseFilter(null)}
                className="inline-flex h-[22px] cursor-pointer items-center gap-1 rounded-full px-2 text-[11px] font-semibold"
                style={{ background: "var(--claude-spark-soft)", color: "var(--claude-spark)" }}
              >
                <span>{causeLabel(causeFilter)}</span>
                <X className="h-3 w-3" />
              </button>
            )}
            {spaceFilter && (
              <button
                type="button"
                onClick={() => setSpaceFilter(null)}
                className="inline-flex h-[22px] cursor-pointer items-center gap-1 rounded-full px-2 text-[11px] font-semibold"
                style={{ background: "var(--claude-spark-soft)", color: "var(--claude-spark)" }}
              >
                <span>空间 · {profilesById.get(spaceFilter)?.name ?? "已移除空间"}</span>
                <X className="h-3 w-3" />
              </button>
            )}
          </div>
          <ShieldSegmentedControl<EventsCategoryFilter>
            items={[
              { id: "all", title: "全部" },
              { id: "trips", title: "自动断流" },
              { id: "leaks", title: "拦截泄露" },
              { id: "env", title: "环境与空间" },
            ]}
            value={category}
            onChange={(next) => {
              setCauseFilter(null);
              setCategory(next);
            }}
            height={26}
          />
        </div>

        {shield.events.length === 0 ? (
          <ShieldCard padding="p-6">
            <ShieldEmptyState
              icon={<Clock className="h-5 w-5" />}
              title="最近 30 天还没有防护事件"
              detail="电脑睡眠、出口变化或断网时自动暂停访问后，会在这里留下记录。"
            />
          </ShieldCard>
        ) : groups.length === 0 ? (
          <ShieldCard padding="p-5">
            <ShieldEmptyState
              icon={<Filter className="h-5 w-5" />}
              title="当前筛选条件下没有记录"
              detail={scope === "week" ? "本周暂无该类别记录，可切换至「近 30 天」或清除筛选条件。" : "近 30 天内没有该类别记录。"}
            />
            <div className="flex justify-center gap-2 pb-2">
              {(category !== "all" || causeFilter !== null || spaceFilter !== null) && (
                <ShieldSecondaryButton
                  title="查看全部"
                  height={32}
                  onClick={() => {
                    setCategory("all");
                    setCauseFilter(null);
                    setSpaceFilter(null);
                  }}
                />
              )}
              {scope === "week" && (
                <ShieldSecondaryButton title="切换近 30 天" height={32} onClick={() => setScope("month")} />
              )}
            </div>
          </ShieldCard>
        ) : (
          groups.map((group) => {
            const isExp = expandedDays.has(group.dayKey) || group.rows.length <= 12;
            const visibleRows = isExp ? group.rows : group.rows.slice(0, 12);
            const hiddenCount = group.rows.length - visibleRows.length;
            const statsParts: string[] = [];
            if (group.trips > 0) statsParts.push(`断流 ${group.trips}`);
            if (group.leaks > 0) statsParts.push(`拦停 ${group.leaks} 次`);
            if (group.avgRestoreSeconds !== null) statsParts.push(`均 ${formatDuration(group.avgRestoreSeconds)}复原`);
            if (group.sleepPauses > 0) statsParts.push(`睡眠暂停 ${group.sleepPauses} 次`);

            return (
              <ShieldCard key={group.dayKey} padding="p-0">
                <div className="flex items-baseline justify-between px-5 pt-3.5 pb-2.5">
                  <span className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                    {group.label}
                  </span>
                  {statsParts.length > 0 && (
                    <span className="font-mono-num text-[12px]" style={{ color: "var(--subtle-label)" }}>
                      {statsParts.join(" · ")}
                    </span>
                  )}
                </div>

                <div className="h-px" style={{ background: "var(--divider-color)" }} />

                <div className="divide-y py-1" style={{ borderColor: "var(--divider-color)" }}>
                  {visibleRows.map((row) => {
                    const Icon = rowIcon(row);
                    const prof = profilesById.get(row.event.profile_id);
                    const sleep = isSleepRelated(row.event);
                    const delta = parsePurityDelta(row.event);
                    const isOpen = row.id === openPauseId && gateState === "paused";
                    return (
                      <div key={row.id} className="flex h-[42px] items-center gap-3 px-5">
                        <Icon className="h-3.5 w-3.5 shrink-0" style={{ color: rowIconColor(row) }} />
                        <div className="flex min-w-0 flex-1 items-center gap-1.5 truncate">
                          <span className="truncate text-[13px] font-medium" style={{ color: "var(--ink-primary)" }}>
                            {formatEventTitle(row.event)}
                          </span>
                          {row.event.kind === "profile_switch" && prof && (
                            <span className="truncate text-[12px]" style={{ color: "var(--subtle-label)" }}>
                              · {prof.name}
                            </span>
                          )}
                          {row.blockedDuringPause > 0 && (
                            <span className="truncate text-[12px]" style={{ color: "var(--subtle-label)" }}>
                              {sleep
                                ? `· 睡眠期间拦下 ${row.blockedDuringPause} 次后台连接`
                                : `· 期间拦截 ${row.blockedDuringPause} 次连接`}
                            </span>
                          )}
                        </div>

                        <div className="flex shrink-0 items-center gap-3">
                          {isOpen ? (
                            <ShieldChip text="暂停中" tone="warn" />
                          ) : row.pausedSeconds !== null ? (
                            <span
                              className="inline-flex items-center gap-1 text-[12px] font-medium"
                              style={{ color: "var(--safe-green)" }}
                            >
                              <Check className="h-3 w-3" />
                              {sleep ? "唤醒后已恢复" : `已恢复 · ${formatDuration(row.pausedSeconds)}`}
                            </span>
                          ) : row.event.kind === "leak_blocked" ? (
                            <span className="font-mono-num text-[12px]" style={{ color: "var(--claude-spark)" }}>
                              ×{row.event.count}
                            </span>
                          ) : delta ? (
                            <span
                              className="font-mono-num text-[12px]"
                              style={{ color: delta.to >= delta.from ? "var(--safe-green)" : "var(--warn-amber)" }}
                            >
                              {delta.to - delta.from >= 0 ? `+${delta.to - delta.from}` : delta.to - delta.from}
                            </span>
                          ) : row.event.kind === "telemetry_blocked" ? (
                            <span className="font-mono-num text-[12px]" style={{ color: "var(--subtle-label)" }}>
                              ×{row.event.count}
                            </span>
                          ) : row.event.kind === "patrol_result" ? (
                            <span
                              className="text-[12px] font-medium"
                              style={{
                                color:
                                  row.event.detail === "passed"
                                    ? "var(--safe-green)"
                                    : row.event.detail === "offline"
                                      ? "var(--subtle-label)"
                                      : "var(--warn-amber)",
                              }}
                            >
                              {row.event.detail === "passed" ? "通过" : row.event.detail === "offline" ? "未检测" : "需关注"}
                            </span>
                          ) : null}

                          <span className="font-mono-num w-11 text-right text-[12px]" style={{ color: "var(--subtle-label)" }}>
                            {formatHHMM(row.event.ts)}
                          </span>
                        </div>
                      </div>
                    );
                  })}
                </div>

                {hiddenCount > 0 && (
                  <>
                    <div className="h-px" style={{ background: "var(--divider-color)" }} />
                    <button
                      type="button"
                      onClick={() => setExpandedDays((prev) => new Set([...prev, group.dayKey]))}
                      className="flex h-9 w-full cursor-pointer items-center justify-center gap-1 text-[12px] font-semibold"
                      style={{ color: "var(--label-color)" }}
                    >
                      <ChevronDown className="h-3.5 w-3.5" />
                      展开其余 {hiddenCount} 条
                    </button>
                  </>
                )}
              </ShieldCard>
            );
          })
        )}
      </div>

      <div className="flex items-center gap-1.5 px-1 text-[12px]" style={{ color: "var(--subtle-label)" }}>
        <Lock className="h-3 w-3 shrink-0" />
        <span>记录仅存本机，不记录访问网址或内容。</span>
      </div>
    </div>
  );
}
