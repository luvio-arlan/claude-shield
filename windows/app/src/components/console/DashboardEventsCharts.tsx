import { memo, useId, useMemo, useRef, useState, type MouseEvent } from "react";
import { ShieldCheck } from "lucide-react";
import type {
  EventsPulseGranularity,
  GuardianCauseSlice,
  GuardianHeatCell,
  GuardianHourSlot,
  GuardianPulseBucket,
} from "@/state/eventsAnalytics";
import {
  formatSharePercent,
  niceCeiling,
  smoothedSparkline,
} from "@/state/eventsDeepAnalytics";
import { ShieldCard, ShieldSegmentedControl } from "@/components/ui/ShieldPrimitives";
import { monotoneSvgPath, svgClientXToViewBox, type SvgPoint } from "@/components/ui/chartMath";

export const MiniSparklineSvg = memo(function MiniSparklineSvg({
  values,
  colorVar,
}: {
  values: number[];
  colorVar: string;
}) {
  const gradId = useId();
  const w = 62;
  const h = 22;
  const { maxV, line, area, last } = useMemo(() => {
    const pts = smoothedSparkline(values, 7);
    const mv = Math.max(0, ...pts);
    const padX = 2;
    const padY = 3.5;
    const usableW = w - padX * 2;
    const usableH = h - padY * 2;
    const coords: SvgPoint[] = pts.map((val, idx) => ({
      x: padX + (usableW * idx) / Math.max(1, pts.length - 1),
      y: h - padY - (mv > 0 ? (val / mv) * usableH : 0),
    }));
    const ln = monotoneSvgPath(coords);
    const lt = coords[coords.length - 1];
    const ft = coords[0];
    return {
      maxV: mv,
      line: ln,
      area: lt && ft ? `${ln} L ${lt.x.toFixed(1)} ${h} L ${ft.x.toFixed(1)} ${h} Z` : "",
      last: lt,
    };
  }, [values]);

  return (
    <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} className="shrink-0 overflow-visible" aria-hidden="true">
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={colorVar} stopOpacity="0.26" />
          <stop offset="100%" stopColor={colorVar} stopOpacity="0" />
        </linearGradient>
      </defs>
      {area && <path d={area} fill={`url(#${gradId})`} />}
      <path
        d={line}
        fill="none"
        stroke={colorVar}
        strokeOpacity={maxV > 0 ? 0.95 : 0.32}
        strokeWidth="1.75"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      {maxV > 0 && last && <circle cx={last.x} cy={last.y} r="2.2" fill={colorVar} />}
    </svg>
  );
});

type TrendSeriesFocus = "total" | "leaks" | "trips" | "telemetry" | "env";

const SERIES_META: ReadonlyArray<{ key: TrendSeriesFocus; label: string; colorVar: string }> = [
  { key: "total", label: "总防护", colorVar: "var(--claude-spark)" },
  { key: "leaks", label: "拦截泄露", colorVar: "var(--safe-green)" },
  { key: "trips", label: "自动断流", colorVar: "var(--warn-amber)" },
  { key: "telemetry", label: "拦截遥测", colorVar: "var(--titanium-accent)" },
  { key: "env", label: "环境空间", colorVar: "var(--profile-violet)" },
];

function bucketMetric(b: GuardianPulseBucket, focus: TrendSeriesFocus): number {
  if (focus === "total") return b.riskCount;
  if (focus === "leaks") return b.leaks;
  if (focus === "trips") return b.trips;
  if (focus === "telemetry") return b.telemetry;
  return b.envOps;
}

function evenlySpacedIndices(n: number): number[] {
  if (n <= 0) return [];
  if (n === 1) return [0];
  const raw = [0, Math.floor((n - 1) / 4), Math.floor((n - 1) / 2), Math.floor(((n - 1) * 3) / 4), n - 1];
  const out: number[] = [];
  for (const idx of raw) {
    const last = out[out.length - 1];
    if (last !== undefined && idx - last < 2 && idx !== n - 1) continue;
    if (idx === n - 1 && last !== undefined && idx - last < 2) {
      out[out.length - 1] = idx;
    } else {
      out.push(idx);
    }
  }
  return out;
}

export const GuardianTrendAreaChartCard = memo(function GuardianTrendAreaChartCard({
  buckets,
  granularity,
  onGranularityChange,
}: {
  buckets: GuardianPulseBucket[];
  granularity: EventsPulseGranularity;
  onGranularityChange: (g: EventsPulseGranularity) => void;
}) {
  const uid = useId();
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [focus, setFocus] = useState<TrendSeriesFocus>("total");
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);

  const activeMeta = SERIES_META.find((m) => m.key === focus) ?? SERIES_META[0];
  const activeColor = activeMeta?.colorVar ?? "var(--claude-spark)";

  const vbW = 760;
  const vbH = 192;
  const leftPad = 44;
  const rightPad = 16;
  const topPad = 14;
  const bottomPad = 24;
  const plotW = vbW - leftPad - rightPad;
  const plotH = vbH - topPad - bottomPad;
  const count = Math.max(1, buckets.length);
  const stepX = count > 1 ? plotW / (count - 1) : plotW;

  const { rawPeak, totalSum, yCeiling, ticks, pts, line, area } = useMemo(() => {
    const vals = buckets.map((b) => bucketMetric(b, focus));
    const peak = Math.max(0, ...vals);
    const sum = vals.reduce((a, b) => a + b, 0);
    const ceil = peak > 0 ? niceCeiling(peak) : 4;
    const tks = evenlySpacedIndices(buckets.length);
    const coords: SvgPoint[] = vals.map((v, idx) => ({
      x: leftPad + stepX * idx,
      y: topPad + plotH * (1 - (peak > 0 ? Math.min(1, v / ceil) : 0)),
    }));
    const ln = monotoneSvgPath(coords);
    const firstPt = coords[0];
    const lastPt = coords[coords.length - 1];
    const ar =
      firstPt && lastPt
        ? `${ln} L ${lastPt.x.toFixed(1)} ${(topPad + plotH).toFixed(1)} L ${firstPt.x.toFixed(1)} ${(topPad + plotH).toFixed(1)} Z`
        : "";
    return { rawPeak: peak, totalSum: sum, yCeiling: ceil, ticks: tks, pts: coords, line: ln, area: ar };
  }, [buckets, focus, plotH, stepX]);

  const hovered = hoverIdx !== null ? buckets[hoverIdx] ?? null : null;

  const formatTick = (v: number): string => {
    const n = Math.round(v);
    if (n >= 1000) {
      const k = n / 1000;
      return Number.isInteger(k) ? `${k}k` : `${k.toFixed(1)}k`;
    }
    return String(n);
  };

  const handleMove = (e: MouseEvent<HTMLDivElement>) => {
    const relX = svgClientXToViewBox(svgRef.current, e.currentTarget, e.clientX, e.clientY, vbW);
    const frac = (relX - leftPad) / Math.max(1, plotW);
    const idx = Math.max(0, Math.min(count - 1, Math.round(frac * Math.max(1, count - 1))));
    setHoverIdx((prev) => (prev === idx ? prev : idx));
  };

  const hoverPt = hoverIdx !== null ? pts[hoverIdx] ?? null : null;

  return (
    <ShieldCard padding="p-5">
      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
            防护趋势分析
          </h3>

          <ShieldSegmentedControl<EventsPulseGranularity>
            items={[
              { id: "day24h", title: "24小时" },
              { id: "days7", title: "7天" },
              { id: "days14", title: "14天" },
              { id: "days30", title: "30天" },
            ]}
            value={granularity}
            onChange={(g) => {
              setHoverIdx(null);
              onGranularityChange(g);
            }}
            height={25}
          />
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            {SERIES_META.map((item) => {
              const active = focus === item.key;
              return (
                <button
                  key={item.key}
                  type="button"
                  onClick={() => setFocus(item.key)}
                  className="inline-flex h-[24px] cursor-pointer items-center gap-1.5 rounded-full border px-2.5 text-[11px] font-semibold transition-colors"
                  style={{
                    background: active ? "var(--active-segment-fill)" : "var(--recessed-tray)",
                    borderColor: active ? item.colorVar : "transparent",
                    color: active ? "var(--ink-primary)" : "var(--label-color)",
                    boxShadow: active ? "var(--card-shadow)" : "none",
                  }}
                >
                  <span className="h-1.5 w-1.5 rounded-full" style={{ background: item.colorVar }} />
                  <span>{item.label}</span>
                </button>
              );
            })}
          </div>

          <div
            className="font-mono-num inline-flex h-[24px] items-center gap-1.5 rounded-full px-2.5 text-[11px]"
            style={{
              background: hovered ? "var(--recessed-hover)" : "var(--recessed-tray)",
              color: "var(--subtle-label)",
            }}
          >
            {hovered ? (
              <>
                <span className="font-semibold" style={{ color: "var(--ink-primary)" }}>
                  {hovered.title}
                </span>
                <span>·</span>
                <span className="font-bold" style={{ color: activeColor }}>
                  {bucketMetric(hovered, focus).toLocaleString()} 次
                </span>
                {focus === "total" && hovered.trips > 0 && (
                  <span>(断流 {hovered.trips})</span>
                )}
              </>
            ) : rawPeak > 0 ? (
              <>
                <span className="font-semibold" style={{ color: "var(--label-color)" }}>
                  合计 {totalSum.toLocaleString()}
                </span>
                <span>· 峰值 {rawPeak.toLocaleString()}</span>
              </>
            ) : (
              <span>所选时段无触发</span>
            )}
          </div>
        </div>

        <div
          className="relative w-full"
          onMouseMove={handleMove}
          onMouseLeave={() => setHoverIdx(null)}
        >
          <svg ref={svgRef} viewBox={`0 0 ${vbW} ${vbH}`} className="block h-[192px] w-full overflow-visible">
            <defs>
              <linearGradient id={uid} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor={activeColor} stopOpacity="0.28" />
                <stop offset="75%" stopColor={activeColor} stopOpacity="0.04" />
                <stop offset="100%" stopColor={activeColor} stopOpacity="0" />
              </linearGradient>
            </defs>

            {[0, 0.5, 1].map((frac) => {
              const y = topPad + plotH * (1 - frac);
              return (
                <g key={frac}>
                  <line
                    x1={leftPad}
                    y1={y}
                    x2={vbW - rightPad}
                    y2={y}
                    stroke="var(--divider-color)"
                    strokeWidth={frac === 0 ? 1 : 0.8}
                    strokeDasharray={frac === 0 ? undefined : "3 4"}
                  />
                  <text
                    x={leftPad - 8}
                    y={y + 3.5}
                    textAnchor="end"
                    fontSize="10.5"
                    fill="var(--subtle-label)"
                    className="font-mono-num"
                  >
                    {frac === 0 ? "0" : formatTick(yCeiling * frac)}
                  </text>
                </g>
              );
            })}

            {area && <path d={area} fill={`url(#${uid})`} />}
            {line && (
              <path
                d={line}
                fill="none"
                stroke={activeColor}
                strokeOpacity={rawPeak > 0 ? 0.96 : 0.32}
                strokeWidth="2.2"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            )}

            {hoverPt && (
              <g>
                <line
                  x1={hoverPt.x}
                  y1={topPad}
                  x2={hoverPt.x}
                  y2={topPad + plotH}
                  stroke={activeColor}
                  strokeOpacity="0.36"
                  strokeWidth="1"
                  strokeDasharray="3 3"
                />
                <circle cx={hoverPt.x} cy={hoverPt.y} r="6" fill={activeColor} fillOpacity="0.24" />
                <circle cx={hoverPt.x} cy={hoverPt.y} r="3.5" fill={activeColor} stroke="var(--card-surface)" strokeWidth="1.6" />
              </g>
            )}

            {ticks.map((idx, pos) => {
              const b = buckets[idx];
              if (!b) return null;
              const isFirst = pos === 0;
              const isLast = pos === ticks.length - 1;
              const cx = leftPad + stepX * idx;
              const label =
                idx === count - 1
                  ? granularity === "day24h"
                    ? "现在"
                    : "今天"
                  : (b.title.split("–")[0] ?? b.title);
              return (
                <text
                  key={b.id}
                  x={isFirst ? Math.max(leftPad + 16, cx) : isLast ? Math.min(vbW - rightPad - 14, cx) : cx}
                  y={vbH - 5}
                  textAnchor="middle"
                  fontSize="10.5"
                  fontWeight={b.isCurrent ? 600 : 500}
                  fill={b.isCurrent ? "var(--ink-primary)" : "var(--subtle-label)"}
                >
                  {label}
                </text>
              );
            })}
          </svg>
        </div>
      </div>
    </ShieldCard>
  );
});

const CAUSE_PALETTE = [
  "var(--claude-spark)",
  "var(--warn-amber)",
  "var(--titanium-accent)",
  "var(--safe-green)",
];

function colorForSlice(showingCauses: boolean, slice: GuardianCauseSlice, idx: number): string {
  if (!showingCauses) {
    if (slice.id === "leaks") return "var(--claude-spark)";
    if (slice.id === "trips") return "var(--warn-amber)";
    if (slice.id === "telemetry") return "var(--titanium-accent)";
    return "var(--safe-green)";
  }
  return CAUSE_PALETTE[idx % CAUSE_PALETTE.length] ?? "var(--claude-spark)";
}

export const GuardianCauseDonutCard = memo(function GuardianCauseDonutCard({
  causes,
  composition,
  selectedCause,
  onSelectSlice,
}: {
  causes: GuardianCauseSlice[];
  composition: GuardianCauseSlice[];
  selectedCause: string | null;
  onSelectSlice: (slice: GuardianCauseSlice, isCauseMode: boolean) => void;
}) {
  const [mode, setMode] = useState<"causes" | "composition">("causes");
  const [hoverId, setHoverId] = useState<string | null>(null);

  const showingCauses = causes.length > 0 && mode === "causes";
  const rawSlices = showingCauses ? causes : composition;
  const slices: GuardianCauseSlice[] =
    rawSlices.length > 4
      ? [
          ...rawSlices.slice(0, 3),
          {
            id: "__other__",
            label: "其他原因",
            count: rawSlices.slice(3).reduce((a, s) => a + s.count, 0),
            share: rawSlices.slice(3).reduce((a, s) => a + s.share, 0),
            category: "trips",
          },
        ]
      : rawSlices;

  const focused =
    slices.find((s) => s.id === hoverId) ??
    (showingCauses && selectedCause ? slices.find((s) => s.id === selectedCause) : undefined) ??
    slices[0] ??
    null;

  const radius = 44;
  const circ = 2 * Math.PI * radius;
  const gap = slices.length > 1 ? 3.2 : 0;
  const avail = Math.max(10, circ - gap * slices.length);
  const minArc = slices.length > 1 ? 5.5 : avail;
  const rawArcs = slices.map((s) => Math.max(minArc, s.share * avail));
  const sumArcs = rawArcs.reduce((a, b) => a + b, 0);
  const normScale = sumArcs > 0 ? avail / sumArcs : 1;

  const segments = slices.reduce<Array<{ slice: GuardianCauseSlice; idx: number; offset: number; len: number }>>(
    (acc, slice, idx) => {
      const prev = acc[acc.length - 1];
      const start = prev ? prev.offset + prev.len + gap : 0;
      const len = (rawArcs[idx] ?? minArc) * normScale;
      acc.push({ slice, idx, offset: start, len });
      return acc;
    },
    [],
  );

  return (
    <ShieldCard padding="p-4.5">
      <div className="flex h-full flex-col gap-3.5">
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
            {showingCauses ? "断流成因分布" : "防护类型构成"}
          </h3>
          {causes.length > 0 && composition.length > 0 && (
            <ShieldSegmentedControl<"causes" | "composition">
              items={[
                { id: "causes", title: "断流成因" },
                { id: "composition", title: "防护构成" },
              ]}
              value={mode}
              onChange={setMode}
              height={24}
            />
          )}
        </div>

        {slices.length === 0 ? (
          <div className="flex min-h-[152px] flex-1 flex-col items-center justify-center gap-1.5 text-center">
            <ShieldCheck className="h-5 w-5" style={{ color: "var(--safe-green)" }} />
            <div className="text-[13px] font-medium" style={{ color: "var(--ink-primary)" }}>
              当前时段无异常触发
            </div>
            <div className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
              网络与出口持续稳定，无需介入断流。
            </div>
          </div>
        ) : (
          <div className="flex min-h-[152px] flex-1 items-center gap-5">
            <div className="relative h-[126px] w-[126px] shrink-0">
              <svg viewBox="0 0 120 120" className="h-full w-full -rotate-90">
                {segments.map(({ slice, idx, offset, len }) => {
                  const active = hoverId === slice.id || (showingCauses && selectedCause === slice.id);
                  return (
                    <circle
                      key={slice.id}
                      cx="60"
                      cy="60"
                      r={radius}
                      fill="none"
                      stroke={colorForSlice(showingCauses, slice, idx)}
                      strokeWidth={active ? 15 : 13}
                      strokeLinecap="butt"
                      strokeDasharray={slices.length === 1 ? `${circ} 0` : `${len} ${Math.max(1, circ - len)}`}
                      strokeDashoffset={-offset}
                      strokeOpacity={hoverId === null || active ? 1 : 0.34}
                    />
                  );
                })}
              </svg>
              {focused && (
                <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center text-center">
                  <span className="font-mono-num text-[18px] font-bold leading-tight" style={{ color: "var(--ink-primary)" }}>
                    {formatSharePercent(focused.share, focused.count)}
                  </span>
                  <span className="max-w-[76px] truncate text-[10.5px]" style={{ color: "var(--subtle-label)" }}>
                    {focused.label}
                  </span>
                </div>
              )}
            </div>

            <div className="min-w-0 flex-1 space-y-2.5">
              {slices.map((slice, idx) => {
                const canFilter = slice.id !== "__other__";
                const col = colorForSlice(showingCauses, slice, idx);
                const isSelected = canFilter && showingCauses && selectedCause === slice.id;
                const isHovered = hoverId === slice.id;
                return (
                  <button
                    key={slice.id}
                    type="button"
                    onMouseEnter={() => setHoverId(slice.id)}
                    onMouseLeave={() => setHoverId(null)}
                    onClick={() => {
                      if (canFilter) onSelectSlice(slice, showingCauses);
                    }}
                    className={`flex w-full flex-col gap-1 rounded-[7px] px-1.5 py-1 text-left transition-colors ${canFilter ? "cursor-pointer" : "cursor-default"}`}
                    style={{ background: (isSelected || isHovered) && canFilter ? "var(--recessed-tray)" : "transparent" }}
                  >
                    <div className="flex items-center gap-1.5 text-[12px]">
                      <span className="h-1.5 w-1.5 shrink-0 rounded-full" style={{ background: col }} />
                      <span
                        className="truncate font-medium"
                        style={{ color: isSelected ? col : "var(--ink-primary)" }}
                      >
                        {slice.label}
                      </span>
                      <span className="font-mono-num ml-auto shrink-0 text-[11.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                        {slice.count.toLocaleString()}
                      </span>
                      <span className="font-mono-num w-8 text-right text-[10.5px]" style={{ color: "var(--subtle-label)" }}>
                        {formatSharePercent(slice.share, slice.count)}
                      </span>
                    </div>
                    <div className="h-1 w-full overflow-hidden rounded-full" style={{ background: "var(--recessed-tray)" }}>
                      <div
                        className="h-full rounded-full"
                        style={{ width: `${Math.max(4, Math.round(slice.share * 100))}%`, background: col }}
                      />
                    </div>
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

function heatBgVar(intensity: number): string {
  if (intensity <= 0) return "var(--heat-lv0)";
  if (intensity === 1) return "var(--heat-lv1)";
  if (intensity === 2) return "var(--heat-lv2)";
  if (intensity === 3) return "var(--heat-lv3)";
  return "var(--heat-lv4)";
}

function heatInkVar(intensity: number): string {
  if (intensity >= 3) return "var(--solid-fill-fg)";
  if (intensity >= 1) return "var(--ink-primary)";
  return "var(--subtle-label)";
}

export const GuardianRhythmHeatmapCard = memo(function GuardianRhythmHeatmapCard({
  dailyHeat,
  quietDays,
  hourlySlots,
  peakHour,
}: {
  dailyHeat: GuardianHeatCell[];
  quietDays: number;
  hourlySlots: GuardianHourSlot[];
  peakHour: GuardianHourSlot | null;
}) {
  const [mode, setMode] = useState<"days30" | "hours24">("days30");
  const [hoverDayIdx, setHoverDayIdx] = useState<number | null>(null);
  const [hoverHourIdx, setHoverHourIdx] = useState<number | null>(null);

  const totalDays = Math.max(1, dailyHeat.length);
  const quietPct = Math.round((quietDays / totalDays) * 100);
  const maxHourRisk = Math.max(1, ...hourlySlots.map((s) => s.riskCount));

  let subtitle = peakHour
    ? `静默零风险 ${quietDays}/${totalDays} 天（${quietPct}%）· 高发时段 ${peakHour.label}`
    : "近 30 天持续静默零风险守护";
  if (mode === "days30" && hoverDayIdx !== null) {
    const c = dailyHeat[hoverDayIdx];
    if (c) {
      subtitle =
        c.trips + c.leaks === 0
          ? `${c.shortDate}（${c.weekdayLabel}）· 零风险静默守护`
          : `${c.shortDate}（${c.weekdayLabel}）· 断流 ${c.trips.toLocaleString()} · 拦截 ${c.leaks.toLocaleString()}`;
    }
  } else if (mode === "hours24" && hoverHourIdx !== null) {
    const s = hourlySlots[hoverHourIdx];
    if (s) {
      subtitle = s.riskCount > 0 ? `${s.label} 时段 · 累计风险防护 ${s.riskCount.toLocaleString()} 次` : `${s.label} 时段 · 平稳零风险`;
    }
  }

  return (
    <ShieldCard padding="p-4.5">
      <div className="flex h-full flex-col gap-3">
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
            守护节律热力
          </h3>
          <ShieldSegmentedControl<"days30" | "hours24">
            items={[
              { id: "days30", title: "30天" },
              { id: "hours24", title: "24h时段" },
            ]}
            value={mode}
            onChange={(m) => {
              setHoverDayIdx(null);
              setHoverHourIdx(null);
              setMode(m);
            }}
            height={24}
          />
        </div>

        <div
          className="font-mono-num h-4 truncate text-[12px]"
          style={{ color: hoverDayIdx !== null || hoverHourIdx !== null ? "var(--ink-primary)" : "var(--subtle-label)" }}
        >
          {subtitle}
        </div>

        {mode === "days30" ? (
          <div className="grid grid-cols-10 gap-1.5" onMouseLeave={() => setHoverDayIdx(null)}>
            {dailyHeat.map((cell, idx) => {
              const hov = hoverDayIdx === idx;
              return (
                <div
                  key={cell.id}
                  onMouseEnter={() => setHoverDayIdx(idx)}
                  className="font-mono-num flex h-[29px] items-center justify-center rounded-[7px] border text-[10.5px] font-medium transition-colors"
                  style={{
                    background: heatBgVar(cell.intensity),
                    borderColor: hov
                      ? "var(--ink-primary)"
                      : cell.isToday
                        ? "var(--safe-green)"
                        : "var(--card-border)",
                    color: heatInkVar(cell.intensity),
                    fontWeight: cell.isToday || cell.intensity >= 3 ? 700 : 500,
                  }}
                >
                  {cell.isToday ? "今" : cell.dayOfMonth}
                </div>
              );
            })}
          </div>
        ) : (
          <div className="flex flex-col gap-1.5" onMouseLeave={() => setHoverHourIdx(null)}>
            <div className="flex h-[90px] items-end gap-1">
              {hourlySlots.map((slot, idx) => {
                const ratio = slot.riskCount > 0 ? Math.sqrt(slot.riskCount) / Math.sqrt(maxHourRisk) : 0;
                const pct = slot.riskCount > 0 ? Math.max(14, Math.round(ratio * 100)) : 6;
                const hov = hoverHourIdx === idx;
                return (
                  <div
                    key={slot.id}
                    onMouseEnter={() => setHoverHourIdx(idx)}
                    className="flex h-full flex-1 items-end"
                  >
                    <span
                      className="block w-full rounded-full border"
                      style={{
                        height: `${pct}%`,
                        background: heatBgVar(slot.intensity),
                        borderColor: hov ? "var(--ink-primary)" : "transparent",
                      }}
                    />
                  </div>
                );
              })}
            </div>
            <div className="font-mono-num flex justify-between text-[10.5px]" style={{ color: "var(--subtle-label)" }}>
              <span>00:00</span>
              <span>06:00</span>
              <span>12:00</span>
              <span>18:00</span>
              <span>23:00</span>
            </div>
          </div>
        )}

        <div className="mt-auto flex items-center justify-between text-[10.5px]" style={{ color: "var(--subtle-label)" }}>
          <div className="flex items-center gap-1.5">
            <span>静默</span>
            {[0, 1, 2, 3, 4].map((lv) => (
              <span
                key={lv}
                className="h-2.5 w-2.5 rounded-[3px] border"
                style={{ background: heatBgVar(lv), borderColor: "var(--card-border)" }}
              />
            ))}
            <span>高发</span>
          </div>
          {mode === "days30" && (
            <span className="inline-flex items-center gap-1">
              <span className="h-1.5 w-1.5 rounded-full" style={{ background: "var(--safe-green)" }} />
              绿框为今日
            </span>
          )}
        </div>
      </div>
    </ShieldCard>
  );
});
