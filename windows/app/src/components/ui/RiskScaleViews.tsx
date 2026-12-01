import { Check } from "lucide-react";
import { ShieldChip } from "./ShieldPrimitives";
import { TIMEZONE_PRESETS, riskToneToShieldTone, toneColorVar } from "./toneStyles";
import type { RiskLevel } from "@/types/core";

export function ShieldScoreRing({
  score,
  level,
  size = 96,
}: {
  score: number | null;
  level: RiskLevel;
  size?: number;
}) {
  const tone = riskToneToShieldTone(level.tone);
  const color = toneColorVar(tone);
  const stroke = Math.max(5, Math.round(size * 0.075));
  const r = (size - stroke) / 2;
  const circ = 2 * Math.PI * r;
  const clamped = Math.max(0, Math.min(100, score ?? 0));
  const dashOffset = circ * (1 - clamped / 100);

  return (
    <div className="relative flex shrink-0 items-center justify-center" style={{ width: size, height: size }}>
      <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`} className="-rotate-90">
        <circle
          cx={size / 2}
          cy={size / 2}
          r={r}
          fill="none"
          stroke={color}
          strokeOpacity="0.16"
          strokeWidth={stroke}
        />
        <circle
          cx={size / 2}
          cy={size / 2}
          r={r}
          fill="none"
          stroke={color}
          strokeWidth={stroke}
          strokeLinecap="round"
          strokeDasharray={circ}
          strokeDashoffset={dashOffset}
          style={{ transition: "stroke-dashoffset 450ms var(--ease-decel)" }}
        />
      </svg>
      <div className="absolute inset-0 flex flex-col items-center justify-center leading-tight">
        <span
          className="font-mono-num font-bold"
          style={{ fontSize: Math.round(size * 0.3), color }}
        >
          {score !== null ? score : "—"}
        </span>
        <span
          className="font-semibold"
          style={{ fontSize: Math.max(11, Math.round(size * 0.12)), color: "var(--label-color)" }}
        >
          {level.grade === "?" ? "无法评分" : `${level.grade} 级`}
        </span>
      </div>
    </div>
  );
}

export function ShieldRiskBadge({ level }: { level: RiskLevel }) {
  const tone = riskToneToShieldTone(level.tone);
  const text = level.grade === "?" ? level.label : `${level.grade} · ${level.label}`;
  return <ShieldChip text={text} tone={tone} />;
}

export function ShieldTimezonePicker({
  selectedTZ,
  onSelect,
}: {
  selectedTZ: string;
  onSelect: (tz: string) => void;
}) {
  return (
    <div className="flex flex-wrap gap-1.5">
      {TIMEZONE_PRESETS.map((preset) => {
        const active = selectedTZ === preset.tz;
        return (
          <button
            key={preset.tz}
            type="button"
            onClick={() => onSelect(preset.tz)}
            className="h-7 cursor-pointer rounded-full border px-3 text-[12px] font-semibold transition-colors"
            style={{
              background: active
                ? "linear-gradient(180deg, var(--primary-cta-top), var(--primary-cta-bottom))"
                : "var(--recessed-tray)",
              color: active ? "var(--primary-cta-fg)" : "var(--label-color)",
              borderColor: active ? "transparent" : "var(--card-border)",
            }}
          >
            {preset.label}
          </button>
        );
      })}
    </div>
  );
}

export function ShieldStepIndicator({
  steps,
  currentIndex,
  onSelectStep,
}: {
  steps: readonly string[];
  currentIndex: number;
  onSelectStep?: (idx: number) => void;
}) {
  return (
    <div className="flex w-full items-center">
      {steps.map((label, idx) => {
        const done = idx < currentIndex;
        const active = idx === currentIndex;
        const canJump = done && Boolean(onSelectStep);
        return (
          <div key={label} className="flex flex-1 items-center last:flex-none">
            <button
              type="button"
              disabled={!canJump}
              onClick={() => canJump && onSelectStep?.(idx)}
              className={`inline-flex items-center gap-2 ${canJump ? "cursor-pointer" : "cursor-default"}`}
            >
              <span
                className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-[12px] font-bold"
                style={{
                  background: done
                    ? "var(--safe-green)"
                    : active
                      ? "var(--ink-primary)"
                      : "var(--recessed-tray)",
                  color: done
                    ? "var(--solid-fill-fg)"
                    : active
                      ? "var(--primary-cta-fg)"
                      : "var(--subtle-label)",
                }}
              >
                {done ? <Check className="h-3.5 w-3.5" /> : idx + 1}
              </span>
              <span
                className="text-[12.5px] whitespace-nowrap"
                style={{
                  fontWeight: active ? 600 : 500,
                  color: active
                    ? "var(--ink-primary)"
                    : done
                      ? "var(--safe-green)"
                      : "var(--subtle-label)",
                }}
              >
                {label}
              </span>
            </button>
            {idx < steps.length - 1 && (
              <div
                className="mx-2.5 h-[1.5px] flex-1"
                style={{ background: done ? "var(--safe-green-border)" : "var(--divider-color)" }}
              />
            )}
          </div>
        );
      })}
    </div>
  );
}
