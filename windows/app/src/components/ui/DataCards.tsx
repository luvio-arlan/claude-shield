import { memo, useId, useMemo, useRef, useState } from "react";
import { Activity, Clock } from "lucide-react";
import { monotoneSvgPath, svgClientXToViewBox } from "./chartMath";
import { type ApiLatencyMetrics, type ShieldTone } from "@/types/core";
import { apiLatencyTone, latencyTone, resolveApiGrade } from "@/types/helpers";
import { ShieldCard, ShieldChip } from "./ShieldPrimitives";
import { toneColorVar } from "./toneStyles";

const LATENCY_VB_W = 640;
const LATENCY_VB_H = 76;
const LATENCY_PAD_X = 12;

export const ShieldLatencyAreaCard = memo(function ShieldLatencyAreaCard({ metrics }: { metrics: ApiLatencyMetrics }) {
  const gradId = useId();
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const samples = useMemo(() => metrics.recent_rtts ?? [], [metrics.recent_rtts]);
  const grade = resolveApiGrade(metrics);
  const gradeTone: ShieldTone =
    grade === "S" || grade === "A" ? "good" : grade === "B" ? "warn" : grade === "C" ? "danger" : "neutral";
  const gradeLabel =
    grade === "S"
      ? "S · 极速"
      : grade === "A"
        ? "A · 流畅"
        : grade === "B"
          ? "B · 稳定"
          : grade === "C"
            ? "C · 偏慢"
            : "测速中";

  const accentTone: ShieldTone =
    metrics.warm_rtt_ms !== null ? apiLatencyTone(metrics.warm_rtt_ms, metrics.jitter_ms) : "neutral";
  const accentColor = toneColorVar(accentTone);

  const headline =
    hoverIdx !== null && samples[hoverIdx] !== undefined
      ? `${samples[hoverIdx]} ms`
      : metrics.warm_rtt_ms !== null
        ? `${metrics.warm_rtt_ms} ms`
        : "-- ms";

  const staleMins = metrics.sample_age_secs !== null && metrics.sample_age_secs >= 60
    ? Math.max(1, Math.floor(metrics.sample_age_secs / 60))
    : null;

  const chartGeom = useMemo(() => {
    const allVals = [...samples, ...(metrics.warm_rtt_ms !== null ? [metrics.warm_rtt_ms] : [])];
    const minV = allVals.length > 0 ? Math.max(0, Math.min(...allVals) - 25) : 0;
    const maxV = Math.max((allVals.length > 0 ? Math.max(...allVals) : 100) + 25, minV + 60);
    const span = Math.max(1, maxV - minV);
    const yOf = (v: number) => LATENCY_VB_H - 12 - ((v - minV) / span) * (LATENCY_VB_H - 24);
    const pts = samples.map((val, idx) => ({
      x: LATENCY_PAD_X + ((LATENCY_VB_W - LATENCY_PAD_X * 2) * idx) / Math.max(1, samples.length - 1),
      y: yOf(val),
    }));
    const curvePath = monotoneSvgPath(pts);
    const firstPt = pts[0];
    const lastPt = pts[pts.length - 1];
    const areaPath =
      pts.length >= 2 && firstPt && lastPt
        ? `${curvePath} L ${lastPt.x.toFixed(1)} ${LATENCY_VB_H - 4} L ${firstPt.x.toFixed(1)} ${LATENCY_VB_H - 4} Z`
        : "";
    const warmY = metrics.warm_rtt_ms !== null ? yOf(metrics.warm_rtt_ms) : null;
    return { pts, curvePath, areaPath, warmY };
  }, [metrics.warm_rtt_ms, samples]);
  const activeIdx = hoverIdx !== null && hoverIdx < chartGeom.pts.length ? hoverIdx : chartGeom.pts.length - 1;
  const activePt = chartGeom.pts[activeIdx];

  return (
    <ShieldCard padding="p-5">
      <div className="flex flex-col gap-3.5">
        <div className="flex items-start justify-between gap-3">
          <div>
            <div className="flex items-center gap-2">
              <span className="text-[13px] font-semibold" style={{ color: "var(--label-color)" }}>
                Claude API 真实响应
              </span>
              {staleMins !== null && (
                <ShieldChip
                  text={`${staleMins} 分钟前采样`}
                  icon={<Clock className="h-3 w-3" />}
                  tone={(metrics.sample_age_secs ?? 0) >= 90 ? "warn" : "neutral"}
                />
              )}
            </div>
            <div className="mt-1 flex items-baseline gap-2.5">
              <span className="font-mono-num text-[26px] font-bold leading-tight" style={{ color: accentColor }}>
                {headline}
              </span>
              {hoverIdx !== null && samples[hoverIdx] !== undefined ? (
                <span className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
                  {`第 ${hoverIdx + 1}/${samples.length} 次采样`}
                </span>
              ) : metrics.warm_rtt_ms === null ? (
                <span className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
                  等待出口核验
                </span>
              ) : null}
            </div>
          </div>
          <ShieldChip text={gradeLabel} tone={gradeTone} bold={metrics.warm_rtt_ms !== null} />
        </div>

        <div
          className="relative h-[76px] w-full overflow-hidden rounded-[11px]"
          style={{ background: "var(--recessed-tray)" }}
          onMouseLeave={() => setHoverIdx(null)}
          onMouseMove={(e) => {
            if (samples.length < 2) return;
            const svgX = svgClientXToViewBox(svgRef.current, e.currentTarget, e.clientX, e.clientY, LATENCY_VB_W);
            const frac = Math.max(0, Math.min(1, (svgX - LATENCY_PAD_X) / (LATENCY_VB_W - LATENCY_PAD_X * 2)));
            setHoverIdx(Math.round(frac * (samples.length - 1)));
          }}
        >
          {samples.length >= 2 ? (
            <svg ref={svgRef} viewBox={`0 0 ${LATENCY_VB_W} ${LATENCY_VB_H}`} preserveAspectRatio="none" className="h-full w-full">
              <defs>
                <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0%" stopColor={accentColor} stopOpacity="0.26" />
                  <stop offset="100%" stopColor={accentColor} stopOpacity="0" />
                </linearGradient>
              </defs>
              <path d={chartGeom.areaPath} fill={`url(#${gradId})`} />
              {chartGeom.warmY !== null && (
                <line
                  x1={8}
                  x2={LATENCY_VB_W - 8}
                  y1={chartGeom.warmY}
                  y2={chartGeom.warmY}
                  stroke="var(--subtle-label)"
                  strokeOpacity="0.45"
                  strokeDasharray="3 4"
                />
              )}
              <path d={chartGeom.curvePath} fill="none" stroke={accentColor} strokeWidth="2.2" strokeLinecap="round" />
              {activePt && (
                <>
                  {hoverIdx !== null && (
                    <line
                      x1={activePt.x}
                      x2={activePt.x}
                      y1={6}
                      y2={LATENCY_VB_H - 6}
                      stroke={accentColor}
                      strokeOpacity="0.38"
                      strokeDasharray="2 2"
                    />
                  )}
                  <circle cx={activePt.x} cy={activePt.y} r="4" fill={accentColor} stroke="var(--card-surface)" strokeWidth="2" />
                </>
              )}
            </svg>
          ) : (
            <div className="flex h-full items-center justify-center gap-2 text-[12px]" style={{ color: "var(--subtle-label)" }}>
              <Activity className="h-3.5 w-3.5" />
              <span>{samples.length === 0 ? "暂无采样，连接就绪后自动绘制延迟曲线" : "已采集 1 次，继续采样中…"}</span>
            </div>
          )}
        </div>

        <div className="grid grid-cols-4 gap-2.5">
          {[
            { label: "日常延迟", val: metrics.warm_rtt_ms !== null ? `${metrics.warm_rtt_ms} ms` : "—", color: accentColor },
            {
              label: "偏慢时（95%）",
              val: metrics.p95_rtt_ms !== null ? `${metrics.p95_rtt_ms} ms` : "—",
              color: metrics.p95_rtt_ms !== null ? toneColorVar(latencyTone(metrics.p95_rtt_ms)) : "var(--subtle-label)",
            },
            { label: "网络抖动", val: metrics.jitter_ms !== null ? `±${metrics.jitter_ms} ms` : "—", color: "var(--ink-primary)" },
            { label: "首次连接", val: metrics.cold_connect_ms !== null ? `${metrics.cold_connect_ms} ms` : "—", color: "var(--ink-primary)" },
          ].map((cell) => (
            <div
              key={cell.label}
              className="rounded-[10px] px-3 py-2"
              style={{ background: "var(--recessed-tray)" }}
            >
              <div className="text-[11.5px] font-medium" style={{ color: "var(--subtle-label)" }}>
                {cell.label}
              </div>
              <div className="font-mono-num mt-0.5 text-[13.5px] font-semibold" style={{ color: cell.color }}>
                {cell.val}
              </div>
            </div>
          ))}
        </div>
      </div>
    </ShieldCard>
  );
});

interface FraudBarEntry {
  id: string;
  name: string;
  weightLabel: string;
  score: number | null;
}

export function ShieldBarListCard({
  title,
  subtitle,
  entries,
}: {
  title: string;
  subtitle: string;
  entries: FraudBarEntry[];
}) {
  return (
    <ShieldCard padding="p-5">
      <div className="flex flex-col gap-3.5">
        <div className="flex items-baseline justify-between gap-3">
          <h3 className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
            {title}
          </h3>
          <span className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
            {subtitle}
          </span>
        </div>
        <div className="flex flex-col gap-2">
          {entries.map((entry) => {
            const tone: ShieldTone =
              entry.score === null ? "neutral" : entry.score <= 20 ? "good" : entry.score <= 55 ? "warn" : "danger";
            const tint = toneColorVar(tone);
            const pct = entry.score !== null ? Math.max(4, Math.min(100, entry.score)) : 0;
            return (
              <div
                key={entry.id}
                className="relative flex h-9 items-center overflow-hidden rounded-[8px] px-3"
                style={{ background: "var(--recessed-tray)" }}
              >
                {entry.score !== null && (
                  <div
                    className="pointer-events-none absolute inset-y-0 left-0 rounded-[8px] transition-all duration-300"
                    style={{
                      width: `${pct}%`,
                      background: tint,
                      opacity: 0.16,
                    }}
                  />
                )}
                <div className="relative flex w-full items-center justify-between gap-3">
                  <div className="flex items-center gap-2.5">
                    <span className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                      {entry.name}
                    </span>
                    <span className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
                      {entry.weightLabel}
                    </span>
                  </div>
                  {entry.score !== null ? (
                    <span className="font-mono-num text-[12px] font-semibold" style={{ color: tint }}>
                      {entry.score} / 100
                    </span>
                  ) : (
                    <span className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
                      暂未返回
                    </span>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </ShieldCard>
  );
}
