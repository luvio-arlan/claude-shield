import { GuardianCardArtwork } from "../guardian/GuardianCardArtwork";
import { useState } from "react";
import {
  ChevronRight,
  Flame,
  Hand,
  Lock,
  MoonStar,
  ShieldCheck,
  Sparkles,
  Users,
  Zap,
} from "lucide-react";
import { soundEngine } from "@/audio/soundEngine";
import {
  formatDuration,
  formatGuardSinceDate,
  getDisplayEditionForWardrobe,
  type EventsCategoryFilter,
  type EventsPulseGranularity,
  type EventsTimeScope,
  type GuardianAchievement,
  type GuardianBoardSnapshot,
  type GuardianPulseBucket,
  type LiveGateState,
} from "@/state/eventsAnalytics";
import { GUARDIAN_RANK_EDITIONS, rankCssVars } from "@/state/guardianCatalog";
import { ShieldCard, ShieldMeterBar, ShieldSegmentedControl } from "@/components/ui/ShieldPrimitives";
import { GuardianIdCard } from "@/components/guardian/GuardianIdCard";

export function GuardianHeroBanner({
  snapshot,
  scope,
  onScopeChange,
  activeFilter,
  onToggleFilter,
  serialText,
  holderLabel,
  equippedCardLevel,
  gateState,
  onOpenPromotion,
}: {
  snapshot: GuardianBoardSnapshot;
  scope: EventsTimeScope;
  onScopeChange: (s: EventsTimeScope) => void;
  activeFilter: EventsCategoryFilter;
  onToggleFilter: (f: EventsCategoryFilter) => void;
  serialText: string;
  holderLabel: string;
  equippedCardLevel: number | null;
  gateState: LiveGateState;
  onOpenPromotion: (level: number) => void;
}) {
  const metrics = scope === "week" ? snapshot.weekMetrics : snapshot.monthMetrics;
  const wornEdition = getDisplayEditionForWardrobe(equippedCardLevel, snapshot.tier);
  const surfaceAccent = rankCssVars(snapshot.tier.level).surfaceAccent;

  const gateStatusMeta =
    gateState === "open"
      ? {
          color: "var(--safe-green)",
          softBg: "var(--safe-green-soft)",
          border: "var(--safe-green-border)",
          text: "静默守护中",
          pulse: true,
        }
      : gateState === "paused"
        ? {
            color: "var(--warn-amber)",
            softBg: "var(--warn-amber-soft)",
            border: "var(--warn-amber-border)",
            text: "闸门拦截中",
            pulse: true,
          }
        : gateState === "stopped"
          ? {
              color: "var(--warn-amber)",
              softBg: "var(--warn-amber-soft)",
              border: "var(--warn-amber-border)",
              text: "闸门未运行",
              pulse: false,
            }
          : {
              color: "var(--subtle-label)",
              softBg: "var(--recessed-tray)",
              border: "var(--card-border)",
              text: "检测闸门中",
              pulse: false,
            };

  const hasTenure = snapshot.guardedDays > 0;
  const sinceLabel = formatGuardSinceDate(snapshot.guardSinceTs);
  const tenureTooltip = hasTenure
    ? sinceLabel
      ? `自 ${sinceLabel}起持续守护 · 已累计守护 ${snapshot.guardedDays} 天`
      : `已累计持续守护 ${snapshot.guardedDays} 天`
    : gateStatusMeta.text;

  const recoveryDisplay = metrics.avgRestoreSeconds !== null ? formatDuration(metrics.avgRestoreSeconds) : "—";

  const curLevel = snapshot.tier.level;
  const progressText =
    snapshot.tier.remaining !== null && snapshot.tier.nextTitle
      ? `${snapshot.tier.power} 分 · 再得 ${snapshot.tier.remaining} 分解锁「${snapshot.tier.nextTitle}」`
      : `${snapshot.tier.power} 分 · 已集齐`;

  return (
    <ShieldCard padding="p-6">
      <div className="space-y-5">
        {/* Top Stage */}
        <div className="flex flex-col gap-6 lg:flex-row lg:items-center">
          <div className="flex flex-col items-center gap-2.5">
            <GuardianIdCard
              edition={wornEdition}
              serialText={serialText}
              holderLabel={holderLabel}
              width={290}
              onClick={() => {
                soundEngine.play("softTap");
                onOpenPromotion(wornEdition.level);
              }}
            />
          </div>

          <div className="min-w-0 flex-1 space-y-3.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div
                title={tenureTooltip}
                className="inline-flex h-[30px] items-center rounded-full border transition-colors"
                style={{
                  background: hasTenure
                    ? `linear-gradient(90deg, ${gateStatusMeta.softBg}, var(--recessed-tray))`
                    : gateStatusMeta.softBg,
                  borderColor: gateStatusMeta.border,
                }}
              >
                <span
                  className={`inline-flex items-center gap-1.5 pl-2.5 text-[12px] font-semibold ${hasTenure ? "pr-2.5" : "pr-3"}`}
                  style={{ color: gateStatusMeta.color }}
                >
                  <span className="relative flex h-3 w-3 items-center justify-center">
                    {gateStatusMeta.pulse && (
                      <span
                        className="animate-pulse-soft absolute inset-0 rounded-full opacity-35"
                        style={{ background: gateStatusMeta.color }}
                      />
                    )}
                    <span
                      className="relative h-1.5 w-1.5 rounded-full"
                      style={{ background: gateStatusMeta.color }}
                    />
                  </span>
                  <span className="whitespace-nowrap">{gateStatusMeta.text}</span>
                </span>

                {hasTenure && (
                  <span
                    className="mr-[3px] inline-flex h-6 items-center gap-1 rounded-full border px-2.5 whitespace-nowrap"
                    style={{
                      background: "var(--active-segment-fill)",
                      borderColor: "var(--card-border)",
                      boxShadow: "var(--card-shadow)",
                    }}
                  >
                    <ShieldCheck className="h-3 w-3 shrink-0" style={{ color: surfaceAccent }} />
                    <span className="inline-flex items-baseline gap-0.5 text-[11.5px] font-medium" style={{ color: "var(--label-color)" }}>
                      <span>已守护</span>
                      <span
                        className="font-mono-num text-[13.5px] font-bold leading-none"
                        style={{ color: "var(--ink-primary)" }}
                      >
                        {snapshot.guardedDays}
                      </span>
                      <span>天</span>
                    </span>
                  </span>
                )}
              </div>
              <ShieldSegmentedControl<EventsTimeScope>
                items={[
                  { id: "week", title: "本周" },
                  { id: "month", title: "近 30 天" },
                ]}
                value={scope}
                onChange={onScopeChange}
                height={26}
              />
            </div>

            <div>
              <div className="flex items-baseline gap-2" style={{ color: "var(--ink-primary)" }}>
                <span className="font-mono-num text-[42px] font-medium leading-none">{metrics.protections}</span>
                <span className="text-[13px] font-medium">次防护</span>
              </div>
            </div>

            {/* 4-Column Stat Strip */}
            <div className="grid grid-cols-4 divide-x pt-1" style={{ borderColor: "var(--divider-color)" }}>
              {[
                {
                  val: String(metrics.gateTrips),
                  label: "自动断流",
                  selected: activeFilter === "trips",
                  onClick: () => onToggleFilter("trips"),
                },
                {
                  val: String(metrics.leaksBlocked),
                  label: "拦截泄露",
                  selected: activeFilter === "leaks",
                  onClick: () => onToggleFilter("leaks"),
                },
                {
                  val: recoveryDisplay,
                  label: "平均恢复",
                  selected: false,
                  onClick: () => onToggleFilter("trips"),
                },
                metrics.telemetryBlocked > 0
                  ? {
                      val: String(metrics.telemetryBlocked),
                      label: "拦截遥测",
                      selected: false,
                      onClick: () => onToggleFilter("leaks"),
                    }
                  : {
                      val: String(metrics.purityChanges),
                      label: "纯净变化",
                      selected: activeFilter === "env",
                      onClick: () => onToggleFilter("env"),
                    },
              ].map((s, idx) => (
                <button
                  key={s.label}
                  type="button"
                  onClick={s.onClick}
                  className={`cursor-pointer text-left ${idx > 0 ? "pl-3" : ""}`}
                  style={{ borderColor: "var(--divider-color)" }}
                >
                  <div
                    className="font-mono-num text-[19px] font-bold leading-tight"
                    style={{ color: s.selected ? "var(--claude-spark)" : "var(--ink-primary)" }}
                  >
                    {s.val}
                  </div>
                  <div
                    className="mt-0.5 text-[12px]"
                    style={{ color: s.selected ? "var(--claude-spark)" : "var(--subtle-label)" }}
                  >
                    {s.label}
                  </div>
                </button>
              ))}
            </div>
          </div>
        </div>

        <div className="h-px" style={{ background: "var(--divider-color)" }} />

        {/* 9-Rank Promotion Road Strip */}
        <div className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-baseline gap-2.5">
              <span className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                九景 · 第 {curLevel} 级
              </span>
              <span className="font-mono-num text-[12px]" style={{ color: "var(--subtle-label)" }}>
                {progressText}
              </span>
            </div>
            <button
              type="button"
              onClick={() => onOpenPromotion(curLevel)}
              className="inline-flex h-6.5 cursor-pointer items-center gap-1 rounded-full px-2.5 text-[12px] font-semibold"
              style={{ background: "var(--recessed-tray)", color: "var(--label-color)" }}
            >
              <span>打开卡册</span>
              <ChevronRight className="h-3 w-3" />
            </button>
          </div>

          <div className="grid grid-cols-9 gap-2">
            {GUARDIAN_RANK_EDITIONS.map(item => (
              <button key={item.level} type="button" onClick={() => onOpenPromotion(item.level)}
                title={item.level <= curLevel ? item.title : `${item.title} · ${item.minPower} 分解锁`}
                className="relative aspect-[1.6] cursor-pointer overflow-hidden rounded-[7px] transition-opacity hover:opacity-80"
                style={{ outline: item.level === wornEdition.level ? "2px solid var(--ink-primary)" : undefined }}>
                <GuardianCardArtwork level={item.level} />
                {item.level > curLevel && <span className="absolute inset-0 grid place-items-center bg-black/40 backdrop-grayscale">
                  <Lock className="h-3 w-3 text-white" />
                </span>}
              </button>
            ))}
          </div>
        </div>
      </div>
    </ShieldCard>
  );
}

export function GuardianPulseChartCard({
  buckets,
  granularity,
  onGranularityChange,
}: {
  buckets: GuardianPulseBucket[];
  granularity: EventsPulseGranularity;
  onGranularityChange: (g: EventsPulseGranularity) => void;
}) {
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const maxVal = Math.max(1, ...buckets.map((b) => b.totalCount));
  const activeSlots = buckets.filter((b) => b.totalCount > 0).length;
  const hovered = hoverIdx !== null ? buckets[hoverIdx] ?? null : null;

  return (
    <ShieldCard padding="p-4.5">
      <div className="flex h-full flex-col gap-2.5">
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
            活动趋势
          </h3>
          <ShieldSegmentedControl<EventsPulseGranularity>
            items={[
              { id: "day24h", title: "24小时" },
              { id: "days14", title: "14天" },
              { id: "days30", title: "30天" },
            ]}
            value={granularity}
            onChange={(g) => {
              setHoverIdx(null);
              onGranularityChange(g);
            }}
            height={23}
          />
        </div>

        <div className="flex items-center justify-between gap-2 text-[12px]">
          <span
            className="truncate"
            style={{ color: hovered ? "var(--ink-primary)" : "var(--subtle-label)" }}
          >
            {hovered ? hovered.hoverSummary : activeSlots === 0 ? "这段时间暂无记录" : ""}
          </span>
          {activeSlots > 0 && !hovered && (
            <span className="font-mono-num shrink-0" style={{ color: "var(--subtle-label)" }}>
              峰值 {maxVal}
            </span>
          )}
        </div>

        <div
          className="flex h-[132px] items-end gap-1 rounded-[12px] px-2.5 pt-5 pb-2.5"
          style={{ background: "var(--recessed-tray)" }}
          onMouseLeave={() => setHoverIdx(null)}
        >
          {buckets.map((b, idx) => {
            const pct = b.totalCount === 0 ? 4 : Math.max(10, Math.round((Math.sqrt(b.totalCount) / Math.sqrt(maxVal)) * 100));
            const isHov = hoverIdx === idx;
            return (
              <div
                key={b.id}
                onMouseEnter={() => setHoverIdx(idx)}
                className="flex h-full flex-1 items-end justify-center rounded-[5px]"
                style={{ background: isHov ? "var(--card-border)" : "transparent" }}
              >
                <span
                  className="block w-full max-w-[12px] rounded-full transition-all"
                  style={{
                    height: `${pct}%`,
                    background:
                      b.totalCount === 0
                        ? b.isCurrent
                          ? "var(--safe-green)"
                          : "var(--subtle-label)"
                        : b.riskCount > 0
                          ? "var(--claude-spark)"
                          : "var(--titanium-accent)",
                    opacity: b.totalCount === 0 ? (b.isCurrent ? 0.55 : 0.22) : isHov ? 1 : 0.86,
                  }}
                />
              </div>
            );
          })}
        </div>

        <div className="flex justify-between px-1 text-[11px]" style={{ color: "var(--subtle-label)" }}>
          {buckets
            .filter((b) => b.axisLabel !== null)
            .map((b) => (
              <span key={b.id} style={{ color: b.isCurrent ? "var(--ink-primary)" : undefined }}>
                {b.axisLabel}
              </span>
            ))}
        </div>
      </div>
    </ShieldCard>
  );
}

function achievementIcon(id: string) {
  switch (id) {
    case "fast_cut":
      return Zap;
    case "iron_wall":
      return Hand;
    case "wave_breaker":
      return Flame;
    case "night_watch":
      return MoonStar;
    case "purity_surge":
      return Sparkles;
    default:
      return Users;
  }
}

export function GuardianAchievementWallCard({
  achievements,
  unlockedCount,
}: {
  achievements: GuardianAchievement[];
  unlockedCount: number;
}) {
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const active =
    achievements.find((a) => a.id === selectedId) ??
    achievements.find((a) => a.unlocked) ??
    achievements[0] ??
    null;

  return (
    <ShieldCard padding="p-4.5">
      <div className="flex h-full flex-col gap-3">
        <div className="flex items-baseline justify-between">
          <h3 className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
            守护里程碑
          </h3>
          <span className="font-mono-num text-[12px]" style={{ color: "var(--subtle-label)" }}>
            {unlockedCount} / {achievements.length}
          </span>
        </div>

        <div className="grid grid-cols-3 gap-2">
          {achievements.map((badge) => {
            const Icon = achievementIcon(badge.id);
            const selected = active?.id === badge.id;
            const tint = badge.accent === "emerald" || badge.accent === "teal" ? "var(--safe-green)" : "var(--claude-spark)";
            return (
              <button
                key={badge.id}
                type="button"
                onClick={() => setSelectedId(badge.id)}
                className="flex cursor-pointer flex-col gap-1 rounded-[12px] border px-2.5 py-2.5 text-left transition-colors"
                style={{
                  background: selected ? "var(--recessed-hover)" : "var(--recessed-tray)",
                  borderColor: selected ? (badge.unlocked ? tint : "var(--border-hover)") : "transparent",
                }}
              >
                <Icon className="h-4 w-4" style={{ color: badge.unlocked ? tint : "var(--subtle-label)" }} />
                <div
                  className="truncate text-[12px] font-semibold"
                  style={{ color: badge.unlocked ? "var(--ink-primary)" : "var(--label-color)" }}
                >
                  {badge.title}
                </div>
                {badge.unlocked ? (
                  <div className="font-mono-num truncate text-[11px]" style={{ color: "var(--subtle-label)" }}>
                    {badge.statLine}
                  </div>
                ) : (
                  <div className="pt-1">
                    <ShieldMeterBar value={badge.progress} color="var(--subtle-label)" height={3.5} />
                  </div>
                )}
              </button>
            );
          })}
        </div>

        {active && (
          <div
            className="mt-auto flex items-start gap-2 rounded-[10px] px-3 py-2 text-[12px]"
            style={{ background: "var(--recessed-tray)", color: "var(--label-color)" }}
          >
            {active.unlocked ? (
              <Sparkles className="mt-0.5 h-3.5 w-3.5 shrink-0" style={{ color: "var(--claude-spark)" }} />
            ) : (
              <Lock className="mt-0.5 h-3.5 w-3.5 shrink-0" style={{ color: "var(--subtle-label)" }} />
            )}
            <span className="leading-relaxed">{active.story}</span>
          </div>
        )}
      </div>
    </ShieldCard>
  );
}
