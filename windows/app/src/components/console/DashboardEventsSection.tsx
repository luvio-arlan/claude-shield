import { useState } from "react";
import {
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
  Sparkles,
  Users,
  Zap,
} from "lucide-react";
import { useShield } from "@/state/useShield";
import {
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
import {
  GuardianAchievementWallCard,
  GuardianHeroBanner,
  GuardianPulseChartCard,
} from "./DashboardEventsWidgets";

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
  return CheckCircle2;
}

function rowIconColor(row: ShieldTimelineRow): string {
  const { kind } = row.event;
  if (kind === "gate_trip") return "var(--warn-amber)";
  if (kind === "leak_blocked") return "var(--claude-spark)";
  if (kind === "gate_restore") return "var(--safe-green)";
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

export function DashboardEventsSection({
  onOpenPromotionRoad,
}: {
  onOpenPromotionRoad: (level: number) => void;
}) {
  const shield = useShield();
  const [scope, setScope] = useState<EventsTimeScope>("week");
  const [category, setCategory] = useState<EventsCategoryFilter>("all");
  const [pulseOverride, setPulseOverride] = useState<EventsPulseGranularity | null>(null);
  const [expandedDays, setExpandedDays] = useState<Set<string>>(() => new Set());

  const snapshot = shield.boardSnapshot;
  const gateState = deriveLiveGateState(shield.gateStatus);
  const activePulse = pulseOverride ?? snapshot.recommendedPulse;
  const pulseBuckets =
    activePulse === "day24h"
      ? snapshot.pulse24h
      : activePulse === "days14"
        ? snapshot.pulse14d
        : snapshot.pulse30d;

  const weekStartTs = shield.weeklySummary?.week_start_ts ?? mondayStartTimestamp(new Date());
  const groups = filterDayGroups(snapshot, category, scope, weekStartTs);
  const filteredCount = groups.reduce((acc, g) => acc + g.rows.length, 0);
  const profilesById = new Map((shield.profileStore?.profiles ?? []).map((p) => [p.id, p]));
  const activeProfileName =
    shield.profileStore?.profiles.find((p) => p.id === shield.profileStore?.active_profile_id)?.name ?? "主力身份";

  const newestGate = snapshot.allRows.find((r) => r.event.kind === "gate_trip" || r.event.kind === "gate_restore");
  const openPauseId = newestGate && newestGate.event.kind === "gate_trip" && newestGate.pausedSeconds === null ? newestGate.id : null;

  if (!shield.eventsLoaded) {
    return (
      <div className="space-y-4">
        <ShieldCard>
          <div className="flex gap-5">
            <ShieldSkeleton height={180} width={288} rounded={18} />
            <div className="flex-1 space-y-3">
              <ShieldSkeleton height={28} width={200} />
              <ShieldSkeleton height={14} width={280} />
              <ShieldSkeleton height={36} />
            </div>
          </div>
        </ShieldCard>
      </div>
    );
  }

  return (
    <div className="space-y-4.5">
      <GuardianHeroBanner
        snapshot={snapshot}
        scope={scope}
        onScopeChange={setScope}
        activeFilter={category}
        onToggleFilter={(target) => setCategory((cur) => (cur === target ? "all" : target))}
        serialText={shield.serialFormatted}
        holderLabel={activeProfileName}
        equippedCardLevel={shield.equippedCardLevel}
        gateState={gateState}
        onOpenPromotion={onOpenPromotionRoad}
      />

      <div className="grid grid-cols-1 gap-3.5 lg:grid-cols-2">
        <GuardianPulseChartCard
          buckets={pulseBuckets}
          granularity={activePulse}
          onGranularityChange={setPulseOverride}
        />
        <GuardianAchievementWallCard
          achievements={snapshot.achievements}
          unlockedCount={snapshot.unlockedCount}
        />
      </div>

      {/* Editorial Timeline */}
      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-baseline gap-2">
            <h3 className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              明细记录
            </h3>
            <span className="font-mono-num text-[12px]" style={{ color: "var(--subtle-label)" }}>
              {filteredCount} 条
            </span>
          </div>
          <ShieldSegmentedControl<EventsCategoryFilter>
            items={[
              { id: "all", title: "全部" },
              { id: "trips", title: "自动断流" },
              { id: "leaks", title: "拦截泄露" },
              { id: "env", title: "环境与空间" },
            ]}
            value={category}
            onChange={setCategory}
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
              detail={scope === "week" ? "本周暂无该类别记录，可切换至「近 30 天」或查看「全部」。" : "近 30 天内没有该类别记录。"}
            />
            <div className="flex justify-center gap-2 pb-2">
              {category !== "all" && (
                <ShieldSecondaryButton title="查看全部" height={32} onClick={() => setCategory("all")} />
              )}
              {scope === "week" && (
                <ShieldSecondaryButton title="切换近 30 天" height={32} onClick={() => setScope("month")} />
              )}
            </div>
          </ShieldCard>
        ) : (
          groups.map((group) => {
            const isExp = expandedDays.has(group.dayKey) || group.rows.length <= 15;
            const visibleRows = isExp ? group.rows : group.rows.slice(0, 15);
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
                      onClick={() =>
                        setExpandedDays((prev) => new Set([...prev, group.dayKey]))
                      }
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

      {/* Quiet Privacy Footer */}
      <div className="flex items-center gap-1.5 px-1 text-[12px]" style={{ color: "var(--subtle-label)" }}>
        <Lock className="h-3 w-3 shrink-0" />
        <span>防护记录仅存于本机，只统计事件类别与次数，不记录访问网址或内容。</span>
      </div>
    </div>
  );
}
