import { useId, useState, type MouseEvent } from "react";
import { ShieldCheck } from "lucide-react";
import type {
  EventsPulseGranularity,
  GuardianCauseSlice,
  GuardianHeatCell,
  GuardianHourSlot,
  GuardianPulseBucket,
} from "@/state/eventsAnalytics";
import { monotoneSvgPath, type SvgPoint } from "@/state/eventsDeepAnalytics";
import { ShieldCard, ShieldSegmentedControl } from "@/components/ui/ShieldPrimitives";

export function MiniSparklineSvg({
  values,
  colorVar,
}: {
  values: number[];
  colorVar: string;
}) {
  const gradId = useId();
  const pts = values.length >= 2 ? values : [0, 0];
  const maxV = Math.max(0, ...pts);
  const w = 68;
  const h = 24;
  const padY = 3;
  const usableH = h - padY * 2;
  const coords: SvgPoint[] = pts.map((val, idx) => ({
    x: (w * idx) / Math.max(1, pts.length - 1),
    y: h - padY - (maxV > 0 ? (val / maxV) * usableH : 0),
  }));
  const line = monotoneSvgPath(coords);
  const last = coords[coords.length - 1];
  const first = coords[0];
  const area = last && first ? `${line} L ${last.x.toFixed(1)} ${h} L ${first.x.toFixed(1)} ${h} Z` : "";

  return (
    <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} className="shrink-0 overflow-visible" aria-hidden="true">
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={colorVar} stopOpacity="0.28" />
          <stop offset="100%" stopColor={colorVar} stopOpacity="0.01" />
        </linearGradient>
      </defs>
      {area && <path d={area} fill={`url(#${gradId})`} />}
      <path
        d={line}
        fill="none"
        stroke={colorVar}
        strokeOpacity={maxV > 0 ? 0.95 : 0.35}
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      {maxV > 0 && last && <circle cx={last.x} cy={last.y} r="2.3" fill={colorVar} />}
    </svg>
  );
}

type TrendSeriesFocus = "all" | "leaks" | "trips" | "telemetry" | "env";

const SERIES_META: ReadonlyArray<{ key: TrendSeriesFocus; label: string; colorVar: string }> = [
  { key: "all", label: "全部", colorVar: "var(--ink-primary)" },
  { key: "leaks", label: "拦截泄露", colorVar: "var(--claude-spark)" },
  { key: "trips", label: "自动断流", colorVar: "var(--warn-amber)" },
  { key: "telemetry", label: "遥测", colorVar: "var(--titanium-accent)" },
  { key: "env", label: "环境", colorVar: "var(--safe-green)" },
];

export function GuardianTrendAreaChartCard({
  buckets,
  granularity,
  onGranularityChange,
}: {
  buckets: GuardianPulseBucket[];
  granularity: EventsPulseGranularity;
  onGranularityChange: (g: EventsPulseGranularity) => void;
}) {
  const uid = useId();
  const [focus, setFocus] = useState<TrendSeriesFocus>("all");
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);

  const allSeries = [
    { key: "leaks" as const, label: "拦截泄露", color: "var(--claude-spark)", values: buckets.map((b) => b.leaks) },
    { key: "trips" as const, label: "自动断流", color: "var(--warn-amber)", values: buckets.map((b) => b.trips) },
    { key: "telemetry" as const, label: "拦截遥测", color: "var(--titanium-accent)", values: buckets.map((b) => b.telemetry) },
    { key: "env" as const, label: "环境与空间", color: "var(--safe-green)", values: buckets.map((b) => b.envOps) },
  ];
  const activeSeries = focus === "all" ? allSeries : allSeries.filter((s) => s.key === focus);
  const peakVal = Math.max(1, ...activeSeries.flatMap((s) => s.values));
  const hasAnyData = activeSeries.some((s) => s.values.some((v) => v > 0));
  const hovered = hoverIdx !== null ? buckets[hoverIdx] ?? null : null;

  const vbW = 760;
  const vbH = 190;
  const leftPad = 36;
  const rightPad = 14;
  const topPad = 14;
  const bottomPad = 24;
  const plotW = vbW - leftPad - rightPad;
  const plotH = vbH - topPad - bottomPad;
  const count = Math.max(1, buckets.length);
  const stepX = count > 1 ? plotW / (count - 1) : plotW;

  const formatTick = (v: number): string => {
    const n = Math.round(v);
    return n >= 1000 ? `${(n / 1000).toFixed(1)}k` : String(n);
  };

  const handleMove = (e: MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const relX = ((e.clientX - rect.left) / Math.max(1, rect.width)) * vbW;
    const frac = (relX - leftPad) / Math.max(1, plotW);
    const idx = Math.max(0, Math.min(count - 1, Math.round(frac * Math.max(1, count - 1))));
    setHoverIdx(idx);
  };

  const hoverX = hoverIdx !== null ? leftPad + stepX * hoverIdx : null;
  const tipLeftPct = hoverX !== null ? (hoverX / vbW) * 100 : 50;

  return (
    <ShieldCard padding="p-5">
      <div className="space-y-3.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex min-w-0 items-baseline gap-2.5">
            <h3 className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              防护趋势分析
            </h3>
            <span
              className="font-mono-num truncate text-[12px]"
              style={{ color: hovered ? "var(--label-color)" : "var(--subtle-label)" }}
            >
              {hovered
                ? hovered.hoverSummary
                : hasAnyData
                  ? `峰值 ${peakVal} · 悬停查看时段明细`
                  : "所选时段暂无风险事件"}
            </span>
          </div>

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

        <div className="flex flex-wrap items-center gap-1.5">
          {SERIES_META.map((item) => {
            const active = focus === item.key;
            return (
              <button
                key={item.key}
                type="button"
                onClick={() => setFocus(item.key)}
                className="inline-flex h-[22px] cursor-pointer items-center gap-1.5 rounded-full border px-2.5 text-[11px] font-semibold transition-colors"
                style={{
                  background: active ? "var(--active-segment-fill)" : "var(--recessed-tray)",
                  borderColor: active ? "var(--border-hover)" : "transparent",
                  color: active ? "var(--ink-primary)" : "var(--label-color)",
                  boxShadow: active ? "var(--card-shadow)" : "none",
                }}
              >
                {item.key !== "all" && (
                  <span className="h-1.5 w-1.5 rounded-full" style={{ background: item.colorVar }} />
                )}
                <span>{item.label}</span>
              </button>
            );
          })}
        </div>

        <div
          className="relative w-full"
          onMouseMove={handleMove}
          onMouseLeave={() => setHoverIdx(null)}
        >
          <svg viewBox={`0 0 ${vbW} ${vbH}`} className="block h-[194px] w-full overflow-visible">
            <defs>
              {activeSeries.map((spec) => (
                <linearGradient key={spec.key} id={`${uid}-${spec.key}`} x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0%" stopColor={spec.color} stopOpacity={focus === "all" ? "0.24" : "0.34"} />
                  <stop offset="100%" stopColor={spec.color} stopOpacity="0.01" />
                </linearGradient>
              ))}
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
                    x={leftPad - 7}
                    y={y + 3.5}
                    textAnchor="end"
                    fontSize="10.5"
                    fill="var(--subtle-label)"
                    className="font-mono-num"
                  >
                    {frac === 0 ? "0" : formatTick(peakVal * frac)}
                  </text>
                </g>
              );
            })}

            {[...activeSeries].reverse().map((spec) => {
              const pts: SvgPoint[] = spec.values.map((v, idx) => ({
                x: leftPad + stepX * idx,
                y: topPad + plotH * (1 - (hasAnyData ? Math.min(1, v / peakVal) : 0)),
              }));
              const line = monotoneSvgPath(pts);
              const first = pts[0];
              const last = pts[pts.length - 1];
              const area =
                first && last
                  ? `${line} L ${last.x.toFixed(1)} ${(topPad + plotH).toFixed(1)} L ${first.x.toFixed(1)} ${(topPad + plotH).toFixed(1)} Z`
                  : "";
              const nonZero = spec.values.some((v) => v > 0);
              return (
                <g key={spec.key}>
                  {area && <path d={area} fill={`url(#${uid}-${spec.key})`} />}
                  <path
                    d={line}
                    fill="none"
                    stroke={spec.color}
                    strokeOpacity={nonZero ? 0.94 : 0.24}
                    strokeWidth={focus === "all" ? 1.9 : 2.3}
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                </g>
              );
            })}

            {hoverIdx !== null && hoverX !== null && (
              <g>
                <line
                  x1={hoverX}
                  y1={topPad}
                  x2={hoverX}
                  y2={topPad + plotH}
                  stroke="var(--ink-primary)"
                  strokeOpacity="0.28"
                  strokeWidth="1"
                  strokeDasharray="3 3"
                />
                {activeSeries.map((spec) => {
                  const v = spec.values[hoverIdx] ?? 0;
                  const hy = topPad + plotH * (1 - (hasAnyData ? Math.min(1, v / peakVal) : 0));
                  return (
                    <g key={spec.key}>
                      <circle cx={hoverX} cy={hy} r="5.5" fill={spec.color} fillOpacity="0.22" />
                      <circle cx={hoverX} cy={hy} r="3" fill={spec.color} stroke="var(--card-surface)" strokeWidth="1.4" />
                    </g>
                  );
                })}
              </g>
            )}

            {buckets.map((b, idx) => {
              if (!b.axisLabel) return null;
              const cx = Math.min(vbW - rightPad - 14, Math.max(leftPad + 14, leftPad + stepX * idx));
              return (
                <text
                  key={b.id}
                  x={cx}
                  y={vbH - 5}
                  textAnchor="middle"
                  fontSize="10.5"
                  fontWeight={b.isCurrent ? 600 : 500}
                  fill={b.isCurrent ? "var(--ink-primary)" : "var(--subtle-label)"}
                >
                  {b.axisLabel}
                </text>
              );
            })}
          </svg>

          {hovered && (
            <div
              className="pointer-events-none absolute top-3 w-[156px] rounded-[10px] border px-2.5 py-2"
              style={{
                left: tipLeftPct > 62 ? `calc(${tipLeftPct}% - 168px)` : `calc(${tipLeftPct}% + 12px)`,
                background: "var(--popover-card-surface)",
                borderColor: "var(--border-hover)",
                boxShadow: "var(--card-shadow-elevated)",
              }}
            >
              <div className="mb-1 text-[11px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                {hovered.title}
              </div>
              {[
                { label: "拦截泄露", val: hovered.leaks, color: "var(--claude-spark)" },
                { label: "自动断流", val: hovered.trips, color: "var(--warn-amber)" },
                ...(hovered.telemetry > 0 ? [{ label: "拦截遥测", val: hovered.telemetry, color: "var(--titanium-accent)" }] : []),
                ...(hovered.envOps > 0 ? [{ label: "环境空间", val: hovered.envOps, color: "var(--safe-green)" }] : []),
              ].map((r) => (
                <div key={r.label} className="flex items-center justify-between text-[11px]">
                  <span className="inline-flex items-center gap-1.5" style={{ color: "var(--label-color)" }}>
                    <span className="h-1.5 w-1.5 rounded-full" style={{ background: r.color }} />
                    {r.label}
                  </span>
                  <span className="font-mono-num font-bold" style={{ color: "var(--ink-primary)" }}>
                    {r.val}
                  </span>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    </ShieldCard>
  );
}

const CAUSE_PALETTE = [
  "var(--claude-spark)",
  "var(--warn-amber)",
  "var(--titanium-accent)",
  "var(--safe-green)",
  "var(--profile-violet)",
  "var(--subtle-label)",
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

export function GuardianCauseDonutCard({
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
  const slices = showingCauses ? causes : composition;
  const focused =
    slices.find((s) => s.id === hoverId) ??
    (showingCauses && selectedCause ? slices.find((s) => s.id === selectedCause) : undefined) ??
    slices[0] ??
    null;

  const radius = 44;
  const circ = 2 * Math.PI * radius;
  const segments = slices.reduce<Array<{ slice: GuardianCauseSlice; idx: number; offset: number; len: number }>>(
    (acc, slice, idx) => {
      const prev = acc[acc.length - 1];
      const start = prev ? prev.offset + prev.len + (slices.length > 1 ? 5 : 0) : 0;
      const gap = slices.length > 1 ? 5 : 0;
      const len = Math.max(4, slice.share * circ - gap);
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
          <div className="flex min-h-[154px] flex-1 flex-col items-center justify-center gap-1.5 text-center">
            <ShieldCheck className="h-5 w-5" style={{ color: "var(--safe-green)" }} />
            <div className="text-[13px] font-medium" style={{ color: "var(--ink-primary)" }}>
              当前时段无异常触发
            </div>
            <div className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
              网络与出口持续稳定，无需介入断流。
            </div>
          </div>
        ) : (
          <div className="flex min-h-[154px] flex-1 items-center gap-5">
            <div className="relative h-[120px] w-[120px] shrink-0">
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
                      strokeLinecap="round"
                      strokeDasharray={`${len} ${Math.max(1, circ - len)}`}
                      strokeDashoffset={-offset}
                      strokeOpacity={hoverId === null || active ? 1 : 0.34}
                    />
                  );
                })}
              </svg>
              {focused && (
                <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center text-center">
                  <span className="font-mono-num text-[18px] font-bold leading-tight" style={{ color: "var(--ink-primary)" }}>
                    {Math.round(focused.share * 100)}%
                  </span>
                  <span className="max-w-[74px] truncate text-[10.5px]" style={{ color: "var(--subtle-label)" }}>
                    {focused.label}
                  </span>
                </div>
              )}
            </div>

            <div className="min-w-0 flex-1 space-y-2">
              {slices.slice(0, 5).map((slice, idx) => {
                const col = colorForSlice(showingCauses, slice, idx);
                const isSelected = showingCauses && selectedCause === slice.id;
                const isHovered = hoverId === slice.id;
                return (
                  <button
                    key={slice.id}
                    type="button"
                    onMouseEnter={() => setHoverId(slice.id)}
                    onMouseLeave={() => setHoverId(null)}
                    onClick={() => onSelectSlice(slice, showingCauses)}
                    className="flex w-full cursor-pointer flex-col gap-1 rounded-[7px] px-1.5 py-1 text-left transition-colors"
                    style={{ background: isSelected || isHovered ? "var(--recessed-tray)" : "transparent" }}
                  >
                    <div className="flex items-center gap-1.5 text-[12px]">
                      <span className="h-1.5 w-1.5 shrink-0 rounded-full" style={{ background: col }} />
                      <span
                        className="truncate font-medium"
                        style={{ color: isSelected ? col : "var(--ink-primary)" }}
                      >
                        {slice.label}
                      </span>
                      <span className="font-mono-num ml-auto text-[11.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                        {slice.count}
                      </span>
                      <span className="font-mono-num w-8 text-right text-[10.5px]" style={{ color: "var(--subtle-label)" }}>
                        {Math.round(slice.share * 100)}%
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
}

function heatBgVar(intensity: number): string {
  if (intensity <= 0) return "var(--heat-lv0)";
  if (intensity === 1) return "var(--heat-lv1)";
  if (intensity === 2) return "var(--heat-lv2)";
  if (intensity === 3) return "var(--heat-lv3)";
  return "var(--heat-lv4)";
}

export function GuardianRhythmHeatmapCard({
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
          : `${c.shortDate}（${c.weekdayLabel}）· 断流 ${c.trips} · 拦截 ${c.leaks}`;
    }
  } else if (mode === "hours24" && hoverHourIdx !== null) {
    const s = hourlySlots[hoverHourIdx];
    if (s) {
      subtitle = s.riskCount > 0 ? `${s.label} 时段 · 累计风险防护 ${s.riskCount} 次` : `${s.label} 时段 · 平稳零风险`;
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
          className="font-mono-num truncate text-[12px]"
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
                  className="font-mono-num flex h-7 items-center justify-center rounded-[6px] border text-[10.5px] font-medium transition-colors"
                  style={{
                    background: heatBgVar(cell.intensity),
                    borderColor: hov
                      ? "var(--ink-primary)"
                      : cell.isToday
                        ? "var(--safe-green)"
                        : "var(--card-border)",
                    color: cell.intensity >= 3 ? "var(--solid-fill-fg)" : "var(--subtle-label)",
                  }}
                >
                  {cell.isToday ? "今" : cell.dayOfMonth}
                </div>
              );
            })}
          </div>
        ) : (
          <div className="flex flex-col gap-1.5" onMouseLeave={() => setHoverHourIdx(null)}>
            <div className="flex h-[90px] items-end gap-0.5">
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
                      className="block w-full rounded-[3px] border"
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
}
