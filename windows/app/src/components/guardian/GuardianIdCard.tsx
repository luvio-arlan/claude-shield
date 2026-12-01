import { useState, type MouseEvent } from "react";
import { Lock } from "lucide-react";
import { rankCssVars, type GuardianRankEdition } from "@/state/guardianCatalog";
import { ClawdPixelMascot } from "./ClawdPixelMascot";
import { GuardianCardArtwork } from "./GuardianCardArtwork";

export function GuardianIdCard({
  edition,
  serialText,
  holderLabel,
  isLocked = false,
  holderLevel,
  width = 294,
  onClick,
}: {
  edition: GuardianRankEdition;
  serialText: string;
  holderLabel: string;
  isLocked?: boolean;
  holderLevel?: number;
  width?: number;
  onClick?: () => void;
}) {
  const [hover, setHover] = useState(false);
  const [norm, setNorm] = useState({ x: -0.25, y: -0.25 });

  const height = Math.round(width * 0.625);
  const vars = rankCssVars(edition.level);
  const primaryInk = edition.isLightFace ? "var(--card-face-ink-dark)" : "var(--card-face-ink-light)";
  const mutedInk = edition.isLightFace ? "var(--card-face-muted-dark)" : "var(--card-face-muted-light)";
  const pxScale = width >= 320 ? 4.2 : 3.6;

  const handleMove = (e: MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const x = Math.max(-1, Math.min(1, ((e.clientX - rect.left) / Math.max(1, rect.width)) * 2 - 1));
    const y = Math.max(-1, Math.min(1, ((e.clientY - rect.top) / Math.max(1, rect.height)) * 2 - 1));
    setNorm({ x, y });
  };

  const rotateX = hover ? -norm.y * 6.5 : 0;
  const rotateY = hover ? norm.x * 8.5 : 0;
  const sheenX = `${Math.round((0.5 + norm.x * 0.5) * 100)}%`;
  const sheenY = `${Math.round((0.5 + norm.y * 0.5) * 100)}%`;

  const cardInner = (
    <div
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => {
        setHover(false);
        setNorm({ x: -0.25, y: -0.25 });
      }}
      onMouseMove={handleMove}
      className="relative overflow-hidden select-none transition-transform duration-200"
      style={{
        width,
        height,
        borderRadius: width >= 320 ? 20 : 18,
        background: `linear-gradient(135deg, ${vars.bg1}, ${vars.bg2} 54%, ${vars.bg3})`,
        border: `1px solid color-mix(in srgb, ${vars.rim} ${hover ? 72 : 42}%, transparent)`,
        boxShadow: hover ? "var(--modal-shadow)" : "var(--card-shadow-elevated)",
        transform: `perspective(700px) rotateX(${rotateX}deg) rotateY(${rotateY}deg) scale(${hover ? 1.02 : 1})`,
      }}
    >
      <GuardianCardArtwork level={edition.level} />

      {/* Bespoke Interactive Light Sheen */}
      <div
        className="pointer-events-none absolute inset-0 transition-opacity duration-200"
        style={{
          opacity: hover ? 0.55 : 0.22,
          background: `radial-gradient(circle at ${sheenX} ${sheenY}, ${vars.foil1} 0%, transparent 62%)`,
          mixBlendMode: edition.isLightFace ? "soft-light" : "screen",
        }}
      />

      {/* Editorial Collector Pass Layout */}
      <div
        className="relative flex h-full flex-col justify-between"
        style={{ padding: width >= 320 ? "18px 22px" : "15px 18px" }}
      >
        <div className="flex items-center justify-between gap-2">
          <span
            className="font-mono-num text-[10.5px] font-bold tracking-[1.8px]"
            style={{ color: mutedInk }}
          >
            CLAUDE SHIELD
          </span>
          <span
            className="font-mono-num inline-flex h-5 items-center rounded-full border px-2 text-[11px] font-extrabold"
            style={{
              color: edition.isLightFace ? primaryInk : vars.foil1,
              background: edition.isLightFace ? "var(--card-face-scrim-light)" : "var(--card-face-scrim-dark)",
              borderColor: vars.rim,
            }}
          >
            LV.{holderLevel ?? edition.level}
          </span>
        </div>

        <div className="flex items-center justify-between gap-2">
          <div className="min-w-0">
            <div
              className="mb-1.5 h-[2.5px] w-6 rounded-full"
              style={{ background: `linear-gradient(90deg, ${vars.foil1}, ${vars.foil2})` }}
            />
            <div className="flex items-center gap-2">
              <span
                className="font-song font-extrabold whitespace-nowrap"
                style={{ fontSize: width >= 320 ? 24 : 21, color: primaryInk }}
              >
                {edition.title}
              </span>
              <span
                className="font-song inline-flex items-center justify-center rounded-[3px] font-bold"
                style={{
                  width: width >= 320 ? 21 : 19,
                  height: width >= 320 ? 21 : 19,
                  fontSize: width >= 320 ? 12.5 : 11.5,
                  background: "var(--seal-vermilion)",
                  color: "var(--seal-ink)",
                  transform: "rotate(-4deg)",
                }}
              >
                {edition.sealGlyph}
              </span>
            </div>
            <div className="mt-1 truncate text-[12px] font-medium" style={{ color: mutedInk }}>
              {edition.editionName} · {edition.realm.name.split(" · ")[0]}
            </div>
          </div>

          <div
            className="transition-transform duration-150"
            style={{
              transform: hover ? `translate(${(norm.x * 4.5).toFixed(1)}px, ${(norm.y * 3).toFixed(1)}px)` : undefined,
            }}
          >
            <ClawdPixelMascot level={edition.level} pixelSize={pxScale} showShadow />
          </div>
        </div>

        <div className="flex items-center justify-between gap-2">
          <span
            className="font-mono-num text-[11px] font-semibold tracking-[1.2px]"
            style={{ color: mutedInk }}
          >
            {serialText}
          </span>
          {isLocked ? (
            <span className="inline-flex items-center gap-1 text-[11px] font-semibold" style={{ color: mutedInk }}>
              <Lock className="h-3 w-3" />
              战力 {edition.minPower} 解锁
            </span>
          ) : (
            <span className="truncate text-[11px] font-medium" style={{ color: mutedInk }}>
              {holderLabel}
            </span>
          )}
        </div>
      </div>
    </div>
  );

  if (onClick) {
    return (
      <button type="button" onClick={onClick} className="cursor-pointer bg-transparent p-0 text-left">
        {cardInner}
      </button>
    );
  }
  return cardInner;
}
