import { useId } from "react";
import { profileColorVar, toneColorVar } from "./toneStyles";
import type { ShieldTone } from "@/types/core";

export const AEGIS_SLOGAN = "一盾一身份，静默护航每一次访问";

export function AegisEmblem({ size = 56 }: { size?: number }) {
  const uid = useId();
  const w = Math.round(size * 0.88);
  return (
    <svg
      width={w}
      height={size}
      viewBox="0 0 88 100"
      fill="none"
      aria-hidden="true"
      className="shrink-0"
      style={{ filter: "drop-shadow(0 4px 8px var(--aegis-shadow))" }}
    >
      <defs>
        <linearGradient id={`${uid}-bg`} x1="0" y1="0" x2="88" y2="100" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="var(--aegis-shield-top)" />
          <stop offset="55%" stopColor="var(--aegis-shield-mid)" />
          <stop offset="100%" stopColor="var(--aegis-shield-bot)" />
        </linearGradient>
        <clipPath id={`${uid}-clip`}>
          <path d="M44 0 C63 2 79 6 86 14 C88 60 69 87 44 100 C19 87 0 60 2 14 C9 6 25 2 44 0 Z" />
        </clipPath>
      </defs>
      <path
        d="M44 0 C63 2 79 6 86 14 C88 60 69 87 44 100 C19 87 0 60 2 14 C9 6 25 2 44 0 Z"
        fill={`url(#${uid}-bg)`}
      />
      <rect x="0" y="0" width="44" height="100" fill="var(--aegis-compass-ink)" opacity="0.14" clipPath={`url(#${uid}-clip)`} />
      <path
        d="M44 5 C61 7 75 10 81 17 C83 58 66 83 44 94 C22 83 5 58 7 17 C13 10 27 7 44 5 Z"
        stroke="var(--aegis-compass-ink)"
        strokeOpacity="0.26"
        strokeWidth="1.2"
      />
      <circle cx="44" cy="46" r="20" stroke="var(--aegis-compass-ink)" strokeWidth="3.2" />
      <ellipse cx="44" cy="46" rx="9.5" ry="20" stroke="var(--aegis-compass-ink)" strokeWidth="2.4" strokeOpacity="0.88" />
      <path d="M44 26 V31 M44 61 V66 M24 46 H30 M58 46 H64" stroke="var(--aegis-compass-ink)" strokeWidth="3" strokeLinecap="round" />
      <path d="M44 37 Q46.5 43.5 53 46 Q46.5 48.5 44 55 Q41.5 48.5 35 46 Q41.5 43.5 44 37 Z" fill="var(--aegis-compass-ink)" />
    </svg>
  );
}

export function ShieldStatusBadge({
  isSafe,
  tone,
  size = 42,
  pulsing = true,
}: {
  isSafe: boolean;
  tone: ShieldTone;
  size?: number;
  pulsing?: boolean;
}) {
  const accent = toneColorVar(tone);
  const shouldPulse = pulsing && !isSafe;
  return (
    <div className="relative flex shrink-0 items-center justify-center" style={{ width: size + 8, height: size + 8 }}>
      <span
        className={`pointer-events-none absolute inset-0 rounded-[14px] ${shouldPulse ? "animate-pulse-soft" : ""}`}
        style={{ background: accent, opacity: shouldPulse ? undefined : 0.14 }}
      />
      <div
        className="relative flex items-center justify-center rounded-[11px] border"
        style={{
          width: size,
          height: size,
          background: "linear-gradient(180deg, var(--badge-tile-top), var(--badge-tile-bot))",
          borderColor: isSafe ? "var(--card-border)" : accent,
          boxShadow: "var(--card-shadow)",
        }}
      >
        <svg width={size * 0.72} height={size * 0.72} viewBox="0 0 38 38" fill="none" aria-hidden="true">
          <path
            d="M19 4 C25 4.6 31 6.5 33 10.5 C33.5 22 27.5 30 19 34 C10.5 30 4.5 22 5 10.5 C7 6.5 13 4.6 19 4 Z"
            stroke={isSafe ? "var(--badge-wing-ul)" : accent}
            strokeWidth="3.2"
          />
          {isSafe ? (
            <g stroke="var(--badge-spark-safe)" strokeWidth="2.1" strokeLinecap="round">
              <line x1="19" y1="13" x2="19" y2="25" />
              <line x1="13" y1="19" x2="25" y2="19" />
              <line x1="14.8" y1="14.8" x2="23.2" y2="23.2" />
              <line x1="23.2" y1="14.8" x2="14.8" y2="23.2" />
            </g>
          ) : (
            <g fill={accent}>
              <rect x="17.6" y="13" width="2.8" height="7.4" rx="1.4" />
              <circle cx="19" cy="23.8" r="1.6" />
            </g>
          )}
        </svg>
      </div>
      <span
        className="absolute right-0.5 bottom-0.5 h-2.5 w-2.5 rounded-full border-2"
        style={{
          background: accent,
          borderColor: "var(--card-surface)",
        }}
      />
    </div>
  );
}

export function SpaceGlyph({
  colorToken,
  name,
  isPrimary = false,
  size = 42,
}: {
  colorToken: string;
  name: string;
  isPrimary?: boolean;
  size?: number;
}) {
  const accent = profileColorVar(colorToken);
  const initial = (name.trim()[0] ?? (isPrimary ? "主" : "空")).toUpperCase();
  const radius = Math.round(size * 0.28);
  return (
    <div
      className="flex shrink-0 items-center justify-center font-bold"
      style={{
        width: size,
        height: size,
        borderRadius: radius,
        background: `color-mix(in srgb, ${accent} 16%, var(--recessed-tray))`,
        border: `1px solid color-mix(in srgb, ${accent} 34%, var(--card-border))`,
        color: accent,
        fontSize: Math.round(size * 0.42),
      }}
    >
      {initial}
    </div>
  );
}
