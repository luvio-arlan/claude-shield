import { memo, useId, useMemo, useRef, useState, type MouseEvent } from "react";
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
import type { IdentityProfile } from "@/types/core";
import { purityTone } from "@/types/helpers";
import { profileColorVar, toneColorVar } from "@/components/ui/toneStyles";
import {
  formatDuration,
  formatGuardSinceDate,
  getDisplayEditionForWardrobe,
  type EventsCategoryFilter,
  type EventsTimeScope,
  type GuardianAchievement,
  type GuardianBoardSnapshot,
  type GuardianPeriodDelta,
  type GuardianPurityPoint,
  type GuardianRecoveryStats,
  type GuardianSpaceShare,
  type LiveGateState,
} from "@/state/eventsAnalytics";
import { rankCssVars } from "@/state/guardianCatalog";
import { ShieldCard, ShieldMeterBar, ShieldSegmentedControl } from "@/components/ui/ShieldPrimitives";
import { GuardianCardArtwork } from "../guardian/GuardianCardArtwork";
import { MiniSparklineSvg } from "./DashboardEventsCharts";
import { formatSharePercent, resolveSpaceDisplayRows } from "@/state/eventsDeepAnalytics";
import { monotoneSvgPath, svgClientXToViewBox } from "@/components/ui/chartMath";

function deltaToneVar(delta: GuardianPeriodDelta): string {
  if (delta.tone === "better") return "var(--safe-green)";
  if (delta.tone === "worse") return "var(--warn-amber)";
  return "var(--subtle-label)";
}

function deltaBgVar(delta: GuardianPeriodDelta): string {
  if (delta.tone === "better") return "var(--safe-green-soft)";
  if (delta.tone === "worse") return "var(--warn-amber-soft)";
  return "var(--recessed-tray)";
}

export function GuardianHeroBanner({
  snapshot,
  scope,
  onScopeChange,
  activeFilter,
  onToggleFilter,
  equippedCardLevel,
  gateState,
  onOpenGallery,
}: {
  snapshot: GuardianBoardSnapshot;
  scope: EventsTimeScope;
  onScopeChange: (s: EventsTimeScope) => void;
  activeFilter: EventsCategoryFilter;
  onToggleFilter: (f: EventsCategoryFilter) => void;
  equippedCardLevel: number | null;
  gateState: LiveGateState;
  onOpenGallery: () => void;
}) {
  const metrics = scope === "week" ? snapshot.weekMetrics : snapshot.monthMetrics;
  const deltas = scope === "week" ? snapshot.deep.weekDeltas : snapshot.deep.monthDeltas;
  const sparks = scope === "week" ? snapshot.deep.weekSparklines : snapshot.deep.monthSparklines;
  const recovery = scope === "week" ? snapshot.deep.weekRecovery : snapshot.deep.monthRecovery;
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

  const elapsedDays = scope === "week" ? snapshot.weekElapsedDays : snapshot.monthElapsedDays;
  const dailyAvg = Math.floor(metrics.protections / Math.max(1, elapsedDays));
  const leakShareText =
    metrics.protections > 0
      ? `占总防护 ${Math.round((metrics.leaksBlocked / metrics.protections) * 100)}%`
      : "暂无拦截";
  const tripSubText =
    metrics.telemetryBlocked > 0
      ? `同步拦遥测 ${metrics.telemetryBlocked.toLocaleString()}`
      : metrics.wakeTrips > 0
        ? `另有睡眠暂停 ${metrics.wakeTrips.toLocaleString()}`
        : "零误断守护";
  const recoveryDisplay = metrics.avgRestoreSeconds !== null ? formatDuration(metrics.avgRestoreSeconds) : "—";
  const recoverySubText =
    recovery.fastest !== null ? `最快 ${formatDuration(recovery.fastest)}复原` : "暂无复原样本";

  const cards = [
    {
      title: "累计防护",
      value: metrics.protections.toLocaleString(),
      unit: "次",
      subtitle: metrics.protections > 0 ? `日均约 ${Math.max(1, dailyAvg).toLocaleString()} 次` : "持续平稳守护",
      delta: deltas.protections,
      sparkline: sparks.protections,
      tint: "var(--claude-spark)",
      selected: false,
      onClick: () => onToggleFilter("all"),
    },
    {
      title: "自动断流",
      value: metrics.gateTrips.toLocaleString(),
      unit: "次",
      subtitle: tripSubText,
      delta: deltas.trips,
      sparkline: sparks.trips,
      tint: "var(--warn-amber)",
      selected: activeFilter === "trips",
      onClick: () => onToggleFilter("trips"),
    },
    {
      title: "拦截泄露",
      value: metrics.leaksBlocked.toLocaleString(),
      unit: "次",
      subtitle: leakShareText,
      delta: deltas.leaks,
      sparkline: sparks.leaks,
      tint: "var(--safe-green)",
      selected: activeFilter === "leaks",
      onClick: () => onToggleFilter("leaks"),
    },
    {
      title: "平均恢复",
      value: recoveryDisplay,
      unit: null,
      subtitle: recoverySubText,
      delta: null,
      sparkline: sparks.restoreAvg,
      tint: "var(--titanium-accent)",
      selected: false,
      onClick: () => onToggleFilter("trips"),
    },
  ];

  return (
    <div className="space-y-3.5">
      {/* Command Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2.5">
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
                  className="absolute inset-0 rounded-full opacity-25"
                  style={{ background: gateStatusMeta.color }}
                />
              )}
              <span className="relative h-1.5 w-1.5 rounded-full" style={{ background: gateStatusMeta.color }} />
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
                <span className="font-mono-num text-[13.5px] font-bold leading-none" style={{ color: "var(--ink-primary)" }}>
                  {snapshot.guardedDays}
                </span>
                <span>天</span>
              </span>
            </span>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => {
              soundEngine.play("softTap");
              onOpenGallery();
            }}
            title="前往「九景藏馆」查看 3D 身份卡与守护里程碑"
            className="inline-flex h-[30px] cursor-pointer items-center gap-2 rounded-full border pr-2.5 pl-1.5 transition-colors"
            style={{
              background: "var(--card-surface)",
              borderColor: "var(--card-border)",
              boxShadow: "var(--card-shadow)",
            }}
          >
            <span className="relative h-[18px] w-[28px] overflow-hidden rounded-[4px]">
              <GuardianCardArtwork level={wornEdition.level} loading="lazy" />
            </span>
            <span className="text-[12px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              {wornEdition.title}
            </span>
            <span className="font-mono-num text-[11px]" style={{ color: "var(--subtle-label)" }}>
              · 第{snapshot.tier.level}级
            </span>
            <ChevronRight className="h-3 w-3" style={{ color: "var(--subtle-label)" }} />
          </button>

          <ShieldSegmentedControl<EventsTimeScope>
            items={[
              { id: "week", title: "本周" },
              { id: "month", title: "近 30 天" },
            ]}
            value={scope}
            onChange={onScopeChange}
            height={28}
          />
        </div>
      </div>

      {/* 4-Card Sparkline KPI Grid */}
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        {cards.map((c) => (
          <button
            key={c.title}
            type="button"
            onClick={c.onClick}
            title={c.delta?.tooltipText ?? undefined}
            className="flex cursor-pointer flex-col gap-2.5 rounded-[18px] border px-4 py-3.5 text-left transition-all"
            style={{
              background: c.selected ? "var(--claude-spark-soft)" : "var(--card-surface)",
              borderColor: c.selected ? c.tint : "var(--card-border)",
              boxShadow: "var(--card-shadow)",
            }}
          >
            <div className="flex items-center justify-between gap-1.5">
              <span className="inline-flex items-center gap-1.5 truncate text-[12px] font-medium" style={{ color: c.selected ? c.tint : "var(--label-color)" }}>
                <span className="h-1.5 w-1.5 shrink-0 rounded-full" style={{ background: c.tint }} />
                {c.title}
              </span>
              {c.delta?.badgeText && (
                <span
                  title={c.delta.tooltipText ?? undefined}
                  className="shrink-0 rounded-full px-2 py-0.5 text-[10.5px] font-semibold leading-none"
                  style={{
                    color: deltaToneVar(c.delta),
                    background: deltaBgVar(c.delta),
                  }}
                >
                  {c.delta.badgeText}
                </span>
              )}
            </div>

            <div className="flex items-baseline gap-1">
              <span className="font-mono-num text-[26px] font-bold leading-none" style={{ color: "var(--ink-primary)" }}>
                {c.value}
              </span>
              {c.unit && (
                <span className="text-[12px] font-medium" style={{ color: "var(--subtle-label)" }}>
                  {c.unit}
                </span>
              )}
            </div>

            <div className="flex items-end justify-between gap-2">
              <span className="truncate text-[11px] font-medium" style={{ color: "var(--subtle-label)" }}>
                {c.subtitle}
              </span>
              <MiniSparklineSvg values={c.sparkline} colorVar={c.tint} />
            </div>
          </button>
        ))}
      </div>
    </div>
  );
}

const PURITY_VB_W = 360;
const PURITY_VB_H = 118;
const PURITY_LEFT_P = 32;
const PURITY_RIGHT_P = 14;
const PURITY_TOP_P = 12;
const PURITY_BOT_P = 22;
const PURITY_PLOT_W = PURITY_VB_W - PURITY_LEFT_P - PURITY_RIGHT_P;
const PURITY_PLOT_H = PURITY_VB_H - PURITY_TOP_P - PURITY_BOT_P;

export const GuardianRecoveryPurityCard = memo(function GuardianRecoveryPurityCard({
  recovery,
  purityTrend,
  spaces,
  profiles,
  selectedSpaceId,
  onSelectSpace,
}: {
  recovery: GuardianRecoveryStats;
  purityTrend: GuardianPurityPoint[];
  spaces: GuardianSpaceShare[];
  profiles: IdentityProfile[];
  selectedSpaceId: string | null;
  onSelectSpace: (id: string) => void;
}) {
  const gradId = useId();
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const resolvedSpaces = useMemo(() => resolveSpaceDisplayRows(spaces, profiles), [spaces, profiles]);
  const showSpaces = resolvedSpaces.length >= 2;
  const focusPt = (hoverIdx !== null ? purityTrend[hoverIdx] : undefined) ?? purityTrend[purityTrend.length - 1] ?? null;

  const bucketColors = ["var(--safe-green)", "var(--titanium-accent)", "var(--warn-amber)", "var(--claude-spark)"];

  const purityGeom = useMemo(() => {
    if (purityTrend.length < 2) return null;
    const rawMin = Math.min(...purityTrend.map((p) => p.score));
    const minS = Math.max(0, Math.min(70, Math.floor(rawMin / 10) * 10 - 10));
    const span = Math.max(20, 100 - minS);
    const yFor = (s: number) => PURITY_TOP_P + PURITY_PLOT_H * (1 - Math.max(0, Math.min(1, (s - minS) / span)));
    const pts = purityTrend.map((pt, idx) => ({
      x: PURITY_LEFT_P + (PURITY_PLOT_W * idx) / Math.max(1, purityTrend.length - 1),
      y: yFor(pt.score),
    }));
    const line = monotoneSvgPath(pts);
    const first = pts[0];
    const last = pts[pts.length - 1];
    const area = first && last ? `${line} L ${last.x} ${PURITY_TOP_P + PURITY_PLOT_H} L ${first.x} ${PURITY_TOP_P + PURITY_PLOT_H} Z` : "";
    const y90 = yFor(90);
    const lineCol = toneColorVar(purityTone(purityTrend[purityTrend.length - 1]?.score ?? 90));
    const yTicks =
      y90 - PURITY_TOP_P >= 14
        ? [
            { val: 100, y: PURITY_TOP_P + 3 },
            { val: 90, y: y90 + 3 },
            { val: minS, y: PURITY_TOP_P + PURITY_PLOT_H + 3 },
          ]
        : [
            { val: 90, y: y90 + 3 },
            { val: minS, y: PURITY_TOP_P + PURITY_PLOT_H + 3 },
          ];
    return { pts, line, area, y90, lineCol, yTicks };
  }, [purityTrend]);

  const handlePurityMove = (e: MouseEvent<HTMLDivElement>) => {
    if (purityTrend.length < 2) return;
    const svgX = svgClientXToViewBox(svgRef.current, e.currentTarget, e.clientX, e.clientY, PURITY_VB_W);
    const frac = Math.max(0, Math.min(1, (svgX - PURITY_LEFT_P) / PURITY_PLOT_W));
    setHoverIdx(Math.round(frac * (purityTrend.length - 1)));
  };

  return (
    <ShieldCard padding="p-4.5">
      <div className="space-y-4">
        <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
          {/* Recovery Efficiency */}
          <div className="space-y-3">
            <div className="flex items-baseline justify-between gap-2">
              <h3 className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                自动复原效能
              </h3>
              <span className="font-mono-num text-[11px]" style={{ color: "var(--subtle-label)" }}>
                {recovery.sampleCount > 0 ? `${recovery.sampleCount} 次复原样本` : "暂无复原样本"}
              </span>
            </div>

            {recovery.sampleCount === 0 ? (
              <div className="flex min-h-[112px] items-center justify-center text-center text-[12px]" style={{ color: "var(--subtle-label)" }}>
                当网络波动触发断流并自动核验复原后，这里会展示真实耗时分布。
              </div>
            ) : (
              <>
                <div className="grid grid-cols-3 gap-2.5">
                  {[
                    { label: "最快", val: recovery.fastest !== null ? formatDuration(recovery.fastest) : "—", color: "var(--safe-green)" },
                    { label: "中位", val: recovery.median !== null ? formatDuration(recovery.median) : "—", color: "var(--titanium-accent)" },
                    { label: "平均", val: recovery.average !== null ? formatDuration(recovery.average) : "—", color: "var(--ink-primary)" },
                  ].map((s) => (
                    <div key={s.label} className="rounded-[10px] px-2.5 py-2" style={{ background: "var(--recessed-tray)" }}>
                      <div className="text-[10.5px]" style={{ color: "var(--subtle-label)" }}>{s.label}</div>
                      <div className="font-mono-num mt-0.5 text-[14px] font-bold" style={{ color: s.color }}>{s.val}</div>
                    </div>
                  ))}
                </div>
                <div className="space-y-2">
                  {recovery.buckets.map((b, idx) => (
                    <div key={b.id} className="flex items-center gap-2 text-[11px]">
                      <span className="w-[62px] shrink-0" style={{ color: "var(--label-color)" }}>{b.label}</span>
                      <div className="h-1.5 flex-1 overflow-hidden rounded-full" style={{ background: "var(--recessed-tray)" }}>
                        {b.count > 0 && (
                          <div
                            className="h-full rounded-full"
                            style={{ width: `${Math.max(4, Math.round(b.share * 100))}%`, background: bucketColors[idx % bucketColors.length] }}
                          />
                        )}
                      </div>
                      <span className="font-mono-num w-10 text-right font-semibold" style={{ color: b.count > 0 ? "var(--ink-primary)" : "var(--subtle-label)" }}>
                        {b.count} 次
                      </span>
                    </div>
                  ))}
                </div>
              </>
            )}
          </div>

          {/* Purity History Trend */}
          <div className="space-y-2.5 lg:border-l lg:pl-5" style={{ borderColor: "var(--divider-color)" }}>
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5">
                <h3 className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                  出口纯净度走势
                </h3>
                {purityTrend.length >= 2 && (
                  <span
                    className="font-mono-num rounded-full px-1.5 py-0.5 text-[10px] font-semibold leading-none"
                    style={{ background: "var(--safe-green-soft)", color: "var(--safe-green)" }}
                  >
                    S 级 ≥90
                  </span>
                )}
              </div>
              {focusPt ? (
                <span className="font-mono-num text-[12px] font-semibold" style={{ color: toneColorVar(purityTone(focusPt.score)) }}>
                  {focusPt.score} 分 · {focusPt.grade} 级（{focusPt.label}）
                </span>
              ) : (
                <span className="text-[11px]" style={{ color: "var(--subtle-label)" }}>待巡检积累</span>
              )}
            </div>

            {!purityGeom ? (
              <div className="flex min-h-[112px] flex-col items-center justify-center gap-1 text-center">
                {focusPt ? (
                  <>
                    <div className="font-mono-num text-[20px] font-bold" style={{ color: toneColorVar(purityTone(focusPt.score)) }}>
                      {focusPt.score} 分（{focusPt.grade} 级）
                    </div>
                    <div className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
                      已记录 1 次有效巡检，累积 2 次后自动绘制纯净度走势曲线。
                    </div>
                  </>
                ) : (
                  <div className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
                    暂无已完成的纯净度变化记录，开启日常巡检或手动体检后将如实记录。
                  </div>
                )}
              </div>
            ) : (
              <div onMouseMove={handlePurityMove} onMouseLeave={() => setHoverIdx(null)}>
                <svg ref={svgRef} viewBox={`0 0 ${PURITY_VB_W} ${PURITY_VB_H}`} className="block h-[116px] w-full overflow-visible">
                  <defs>
                    <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
                      <stop offset="0%" stopColor={purityGeom.lineCol} stopOpacity="0.24" />
                      <stop offset="100%" stopColor={purityGeom.lineCol} stopOpacity="0" />
                    </linearGradient>
                  </defs>
                  <rect x={PURITY_LEFT_P} y={PURITY_TOP_P} width={PURITY_PLOT_W} height={Math.max(0, purityGeom.y90 - PURITY_TOP_P)} fill="var(--safe-green-soft)" />
                  <line x1={PURITY_LEFT_P} y1={purityGeom.y90} x2={PURITY_VB_W - PURITY_RIGHT_P} y2={purityGeom.y90} stroke="var(--safe-green)" strokeOpacity="0.36" strokeDasharray="3 4" />
                  <line x1={PURITY_LEFT_P} y1={PURITY_TOP_P + PURITY_PLOT_H} x2={PURITY_VB_W - PURITY_RIGHT_P} y2={PURITY_TOP_P + PURITY_PLOT_H} stroke="var(--divider-color)" strokeWidth="0.9" />
                  {purityGeom.area && <path d={purityGeom.area} fill={`url(#${gradId})`} />}
                  <path d={purityGeom.line} fill="none" stroke={purityGeom.lineCol} strokeWidth="2" strokeLinecap="round" />
                  {purityGeom.pts.map((pt, idx) => {
                    if (idx !== hoverIdx && idx !== purityGeom.pts.length - 1) return null;
                    const col = toneColorVar(purityTone(purityTrend[idx]?.score ?? 90));
                    return (
                      <g key={purityTrend[idx]?.id ?? idx}>
                        <circle cx={pt.x} cy={pt.y} r="4.5" fill={col} fillOpacity="0.24" />
                        <circle cx={pt.x} cy={pt.y} r="2.7" fill={col} />
                      </g>
                    );
                  })}
                  {purityGeom.yTicks.map((t) => (
                    <text
                      key={t.val}
                      x={PURITY_LEFT_P - 6}
                      y={t.y}
                      textAnchor="end"
                      fontSize="10"
                      fill={t.val === 90 ? "var(--safe-green)" : "var(--subtle-label)"}
                      className="font-mono-num"
                    >
                      {t.val}
                    </text>
                  ))}
                  <text x={PURITY_LEFT_P} y={PURITY_VB_H - 3} fontSize="10" fill="var(--subtle-label)" className="font-mono-num">
                    {purityTrend[0]?.label}
                  </text>
                  {(() => {
                    const firstLbl = purityTrend[0]?.label;
                    const lastLbl = purityTrend[purityTrend.length - 1]?.label;
                    const midLbl = purityTrend[Math.floor(purityTrend.length / 2)]?.label;
                    const sameDay = firstLbl === lastLbl;
                    return (
                      <>
                        {!sameDay && purityTrend.length >= 5 && midLbl !== firstLbl && midLbl !== lastLbl && (
                          <text x={PURITY_LEFT_P + PURITY_PLOT_W / 2} y={PURITY_VB_H - 3} textAnchor="middle" fontSize="10" fill="var(--subtle-label)" className="font-mono-num">
                            {midLbl}
                          </text>
                        )}
                        <text x={PURITY_VB_W - PURITY_RIGHT_P} y={PURITY_VB_H - 3} textAnchor="end" fontSize="10" fill="var(--subtle-label)" className="font-mono-num">
                          {sameDay ? `共 ${purityTrend.length} 次巡检` : lastLbl}
                        </text>
                      </>
                    );
                  })()}
                </svg>
              </div>
            )}
          </div>
        </div>

        {showSpaces && (
          <div className="space-y-2 border-t pt-3.5" style={{ borderColor: "var(--divider-color)" }}>
            <div className="flex items-center justify-between text-[12px]">
              <span className="font-semibold" style={{ color: "var(--ink-primary)" }}>多身份空间防护分布</span>
              <span className="text-[11px]" style={{ color: "var(--subtle-label)" }}>点击空间标签筛选明细</span>
            </div>
            <div className="flex h-2 gap-1 overflow-hidden rounded-full">
              {resolvedSpaces.map((row) => {
                const col = profileColorVar(row.color);
                const active = selectedSpaceId === null || selectedSpaceId === row.id;
                return (
                  <div
                    key={row.id}
                    className="h-full rounded-full"
                    style={{
                      flexGrow: Math.max(0.06, row.share),
                      background: col,
                      opacity: active ? (row.selectable ? 0.88 : 0.45) : 0.25,
                    }}
                  />
                );
              })}
            </div>
            <div className="flex flex-wrap gap-2">
              {resolvedSpaces.map((row) => {
                const col = profileColorVar(row.color);
                const active = row.selectable && selectedSpaceId === row.id;
                const pctText = formatSharePercent(row.share, row.count);
                if (!row.selectable) {
                  return (
                    <span
                      key={row.id}
                      className="inline-flex h-[22px] items-center gap-1.5 rounded-full px-2.5 text-[11px] font-semibold"
                      style={{ background: "var(--recessed-tray)", color: "var(--subtle-label)" }}
                    >
                      <span className="h-1.5 w-1.5 rounded-full opacity-65" style={{ background: col }} />
                      <span>{row.name}</span>
                      <span className="font-mono-num text-[10.5px]">{pctText}</span>
                    </span>
                  );
                }
                return (
                  <button
                    key={row.id}
                    type="button"
                    onClick={() => onSelectSpace(row.id)}
                    className="inline-flex h-[22px] cursor-pointer items-center gap-1.5 rounded-full px-2.5 text-[11px] font-semibold"
                    style={{
                      background: active ? "var(--recessed-hover)" : "var(--recessed-tray)",
                      color: active ? col : "var(--label-color)",
                    }}
                  >
                    <span className="h-1.5 w-1.5 rounded-full" style={{ background: col }} />
                    <span>{row.name}</span>
                    <span className="font-mono-num text-[10.5px]" style={{ color: "var(--subtle-label)" }}>
                      {pctText}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        )}
      </div>
    </ShieldCard>
  );
});

function achievementIcon(id: string) {
  switch (id) {
    case "fast_cut": return Zap;
    case "iron_wall": return Hand;
    case "wave_breaker": return Flame;
    case "night_watch": return MoonStar;
    case "purity_surge": return Sparkles;
    default: return Users;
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
    <ShieldCard padding="p-5">
      <div className="flex h-full flex-col gap-3.5">
        <div className="flex items-center justify-between gap-2">
          <div>
            <h3 className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              守护里程碑
            </h3>
            <p className="text-[11px]" style={{ color: "var(--subtle-label)" }}>
              近 30 天真实防护达成
            </p>
          </div>
          <span
            className="font-mono-num rounded-full px-2.5 py-0.5 text-[12px]"
            style={{ background: "var(--recessed-tray)", color: "var(--label-color)" }}
          >
            {unlockedCount} / {achievements.length}
          </span>
        </div>

        <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
          {achievements.map((badge) => {
            const Icon = achievementIcon(badge.id);
            const selected = active?.id === badge.id;
            const tint = badge.accent === "emerald" || badge.accent === "teal" ? "var(--safe-green)" : "var(--claude-spark)";
            const softBg = badge.accent === "emerald" || badge.accent === "teal" ? "var(--safe-green-soft)" : "var(--claude-spark-soft)";
            return (
              <button
                key={badge.id}
                type="button"
                onClick={() => setSelectedId(badge.id)}
                className="flex cursor-pointer flex-col gap-1.5 rounded-[13px] border px-3 py-2.5 text-left transition-colors"
                style={{
                  background: selected ? "var(--recessed-hover)" : "var(--recessed-tray)",
                  borderColor: selected ? (badge.unlocked ? tint : "var(--border-hover)") : "transparent",
                }}
              >
                <div className="flex items-center justify-between">
                  <span
                    className="inline-flex h-6.5 w-6.5 items-center justify-center rounded-[8px]"
                    style={{ background: badge.unlocked ? softBg : "var(--card-surface)" }}
                  >
                    <Icon className="h-3.5 w-3.5" style={{ color: badge.unlocked ? tint : "var(--subtle-label)" }} />
                  </span>
                  {badge.unlocked && <span className="h-1.5 w-1.5 rounded-full" style={{ background: tint }} />}
                </div>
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
            className="flex items-start gap-2.5 rounded-[11px] px-3 py-2.5 text-[12px]"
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
