import { useEffect, useRef, useState, type CSSProperties, type MouseEvent, type PointerEvent } from "react";
import { Lock } from "lucide-react";
import { soundEngine } from "@/audio/soundEngine";
import { rankCssVars, type GuardianRankEdition } from "@/state/guardianCatalog";
import { GuardianCardArtwork } from "./GuardianCardArtwork";

interface FaceProps {
  edition: GuardianRankEdition;
  serialText: string;
  holderLabel: string;
  isLocked: boolean;
  width: number;
  height: number;
  hover: boolean;
}

function GuardianCardFrontFace({
  edition,
  serialText,
  holderLabel,
  isLocked,
  width,
  height,
  hover,
}: FaceProps) {
  const vars = rankCssVars(edition.level);
  const titleShade =
    edition.level === 9
      ? "linear-gradient(90deg, var(--art-shade) 27%, transparent 62%)"
      : "linear-gradient(90deg, var(--art-shade), transparent 85%)";
  const radius = width >= 320 ? 18 : 16;

  return (
    <div
      className="relative h-full w-full overflow-hidden select-none"
      style={{
        width,
        height,
        borderRadius: radius,
        background: `linear-gradient(135deg, ${vars.bg1}, ${vars.bg2} 54%, ${vars.bg3})`,
        border: `1.2px solid color-mix(in srgb, ${vars.rim} ${hover ? 82 : 48}%, var(--card-rim-highlight))`,
      }}
    >
      {/* Layer 0: Artwork with subtle counter-parallax driven by CSS custom properties */}
      <div
        className="pointer-events-none absolute inset-0 transition-transform duration-150 motion-reduce:transform-none!"
        style={{
          transform: "scale(1.05) translate3d(var(--card-art-x, 0px), var(--card-art-y, 0px), 0)",
        }}
      >
        <GuardianCardArtwork level={edition.level} />
      </div>

      {/* Layer 1: Interactive radial sheen + diagonal holographic specular glare */}
      <div
        className="pointer-events-none absolute inset-0 transition-opacity duration-200"
        style={{
          opacity: hover ? 0.36 : 0.08,
          background: `radial-gradient(circle at var(--card-sheen-x, 40%) var(--card-sheen-y, 40%), ${vars.foil1} 0%, transparent 62%)`,
          mixBlendMode: "screen",
        }}
      />
      <div
        className="pointer-events-none absolute inset-0 transition-opacity duration-200"
        style={{
          opacity: hover ? 0.55 : 0.06,
          background: `linear-gradient(118deg, transparent var(--card-glare-a, 25%), var(--card-glare-white) var(--card-glare-b, 45%), color-mix(in srgb, ${vars.foil1} 42%, transparent) var(--card-glare-c, 49%), transparent var(--card-glare-d, 67%))`,
          mixBlendMode: "screen",
        }}
      />

      <div
        className="pointer-events-none absolute inset-0"
        style={{ background: `${titleShade}, linear-gradient(transparent 68%, var(--art-base))` }}
      />
      {hover && edition.level === 7 && (
        <div
          className="pointer-events-none absolute inset-0"
          style={{
            background: "repeating-linear-gradient(0deg, transparent 0 2px, var(--art-silver) 2px 3px)",
            maskImage: "radial-gradient(at var(--card-sheen-x, 40%) var(--card-sheen-y, 40%), black, transparent 60%)",
          }}
        />
      )}

      {/* Inner beveled specular chamfer */}
      <div
        className="pointer-events-none absolute inset-[2px]"
        style={{
          borderRadius: radius - 2,
          border: `1px solid color-mix(in srgb, var(--card-inner-rim) ${hover ? 90 : 40}%, transparent)`,
        }}
      />

      {/* Layer 2: Embossed foreground typography with forward parallax */}
      <div
        className="relative flex h-full flex-col justify-between transition-transform duration-150 motion-reduce:transform-none!"
        style={{
          padding: width >= 320 ? "18px 22px" : "15px 18px",
          transform: "translate3d(var(--card-fg-x, 0px), var(--card-fg-y, 0px), 0)",
        }}
      >
        <div className="flex items-center gap-2">
          <span
            className="font-song inline-flex items-center justify-center rounded-[3px] font-bold"
            style={{
              width: width >= 320 ? 21 : 19,
              height: width >= 320 ? 21 : 19,
              fontSize: width >= 320 ? 12.5 : 11.5,
              background: "var(--seal-vermilion)",
              color: "var(--seal-ink)",
            }}
          >
            {edition.sealGlyph}
          </span>
          <span
            className="font-mono-num text-[10.5px] font-bold tracking-[1.8px]"
            style={{ color: "var(--card-face-ink-light)" }}
          >
            CLAUDE SHIELD
          </span>
        </div>

        <div className="min-w-0">
          <div
            className="font-song font-extrabold whitespace-nowrap"
            style={{ fontSize: width * 0.084, letterSpacing: 2, color: "var(--card-face-ink-light)" }}
          >
            {edition.title}
          </div>
          <div className="mt-1 truncate text-[12px] font-medium" style={{ color: "var(--card-face-ink-light)" }}>
            {edition.realm.name} / {edition.editionName}
          </div>
        </div>

        <div className="flex items-center justify-between gap-2" style={{ color: "var(--card-face-ink-light)" }}>
          <span className="font-mono-num text-[11.5px] font-semibold tracking-[1.2px]">{serialText}</span>
          {isLocked ? (
            <span className="inline-flex items-center gap-1 text-[11.5px] font-semibold">
              <Lock className="h-3 w-3" />
              未解锁
            </span>
          ) : (
            <span className="truncate text-[11.5px] font-medium">{holderLabel}</span>
          )}
        </div>
      </div>
    </div>
  );
}

function GuardianCardBackFace({
  edition,
  serialText,
  holderLabel,
  unlocked,
  width,
  height,
  hover,
  isFlipped,
}: {
  edition: GuardianRankEdition;
  serialText: string;
  holderLabel: string;
  unlocked: boolean;
  width: number;
  height: number;
  hover: boolean;
  isFlipped: boolean;
}) {
  const vars = rankCssVars(edition.level);
  const radius = width >= 320 ? 18 : 16;

  return (
    <div
      className="relative h-full w-full overflow-hidden select-none"
      style={{
        width,
        height,
        borderRadius: radius,
        color: "var(--card-face-ink-light)",
        border: `1.2px solid color-mix(in srgb, ${vars.rim} ${hover ? 82 : 48}%, var(--card-rim-highlight))`,
      }}
    >
      <div className={`pointer-events-none absolute inset-0 ${isFlipped ? "scale-125 blur-[14px]" : "scale-110"}`}>
        <GuardianCardArtwork level={edition.level} />
      </div>
      <div className="pointer-events-none absolute inset-0" style={{ background: "var(--card-back-scrim)" }} />
      <div className="pointer-events-none absolute inset-0" style={{ background: "var(--card-back-grain)" }} />
      <div
        className="pointer-events-none absolute inset-0 transition-opacity duration-200"
        style={{
          opacity: hover ? 0.34 : 0.14,
          background: `radial-gradient(circle at var(--card-sheen-x, 40%) var(--card-sheen-y, 40%), ${vars.foil1} 0%, transparent 66%)`,
          mixBlendMode: "screen",
        }}
      />

      {/* Double engraved metallic plaque frames */}
      <div
        className="pointer-events-none absolute inset-[8px]"
        style={{
          borderRadius: radius - 5,
          border: `1px solid color-mix(in srgb, ${vars.rim} 68%, transparent)`,
        }}
      />
      <div
        className="pointer-events-none absolute inset-[12px]"
        style={{
          borderRadius: radius - 8,
          border: "1px solid var(--card-inner-rim)",
        }}
      />

      <div
        className="relative flex h-full flex-col justify-between transition-transform duration-150 motion-reduce:transform-none!"
        style={{
          padding: "18px 22px",
          transform: "translate3d(var(--card-back-x, 0px), var(--card-back-y, 0px), 0)",
        }}
      >
        <div className="flex items-center justify-between gap-2">
          <span className="font-mono-num text-[11.5px] font-semibold tracking-[1.6px]">{serialText}</span>
          <span className="text-[11px] font-medium tracking-[0.8px]" style={{ color: vars.rim }}>
            {edition.lightName} · {edition.soundName}
          </span>
        </div>

        <div className="flex items-center gap-4">
          <span
            className="font-song relative grid h-[60px] w-[60px] shrink-0 place-items-center rounded-full border-4 border-double text-[28px] font-bold"
            style={{
              borderColor: vars.rim,
              background: `radial-gradient(circle, color-mix(in srgb, ${vars.foil1} 26%, transparent), transparent 72%)`,
            }}
          >
            {edition.sealGlyph}
          </span>
          <div className="min-w-0">
            <div className="flex items-baseline gap-2">
              <span className="font-song text-[20px] font-bold tracking-[3px]">{edition.title}</span>
              <span className="text-[11px]" style={{ color: vars.rim }}>
                {edition.realm.name}
              </span>
            </div>
            <div
              className="font-song mt-1 text-[13px] leading-snug tracking-[2px]"
              style={{ color: "var(--obsidian-ink)" }}
            >
              {edition.inscription.split("，").map((line) => (
                <div key={line}>{line}</div>
              ))}
            </div>
          </div>
        </div>

        <div className="space-y-2">
          <div className="h-px" style={{ background: "var(--obsidian-divider)" }} />
          <div className="flex items-center justify-between gap-2">
            <span
              className="font-mono-num shrink-0 text-[10.5px] font-semibold tracking-[1.6px]"
              style={{ color: "var(--obsidian-muted)" }}
            >
              CLAUDE SHIELD
            </span>
            {unlocked ? (
              <span className="truncate text-[11px] font-medium" style={{ color: "var(--obsidian-ink)" }}>
                {holderLabel}
              </span>
            ) : (
              <span
                className="inline-flex shrink-0 items-center gap-1 text-[11px] font-medium"
                style={{ color: "var(--obsidian-muted)" }}
              >
                <Lock className="h-2.5 w-2.5" />
                未解锁
              </span>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

function prefersReducedMotion(): boolean {
  return typeof window !== "undefined" && typeof window.matchMedia === "function"
    ? window.matchMedia("(prefers-reduced-motion: reduce)").matches
    : false;
}

export function GuardianFlipCard3D({
  edition,
  serialText,
  holderLabel,
  unlocked,
  isFlipped,
  onToggleFlip,
  width = 384,
}: {
  edition: GuardianRankEdition;
  serialText: string;
  holderLabel: string;
  unlocked: boolean;
  isFlipped: boolean;
  onToggleFlip: () => void;
  width?: number;
}) {
  const [hover, setHover] = useState(false);
  const [dragging, setDragging] = useState(false);
  const stageRef = useRef<HTMLDivElement | null>(null);
  const rectRef = useRef<DOMRect | null>(null);
  const rafRef = useRef<number | null>(null);
  const pendingRef = useRef<{ tiltX: number; tiltY: number; nx: number; ny: number; active: boolean } | null>(null);
  const pointerOrigin = useRef<{ x: number; y: number; moved: boolean } | null>(null);

  const height = Math.round(width * 0.625);
  const vars = rankCssVars(edition.level);

  const writePose = (tiltX: number, tiltY: number, nx: number, ny: number, active: boolean) => {
    const el = stageRef.current;
    if (!el) return;
    const reduced = prefersReducedMotion();
    const rx = reduced ? 0 : tiltX;
    const ry = reduced ? 0 : tiltY;
    const px = active && !reduced ? nx : 0;
    const py = active && !reduced ? ny : 0;
    el.style.setProperty("--card-rx", `${rx.toFixed(2)}deg`);
    el.style.setProperty("--card-ry", `${ry.toFixed(2)}deg`);
    el.style.setProperty("--card-art-x", `${(-px * 4.2).toFixed(1)}px`);
    el.style.setProperty("--card-art-y", `${(-py * 3).toFixed(1)}px`);
    el.style.setProperty("--card-fg-x", `${(px * 3.2).toFixed(1)}px`);
    el.style.setProperty("--card-fg-y", `${(py * 2.2).toFixed(1)}px`);
    el.style.setProperty("--card-back-x", `${(px * 2.4).toFixed(1)}px`);
    el.style.setProperty("--card-back-y", `${(py * 1.8).toFixed(1)}px`);
    el.style.setProperty("--card-sheen-x", `${Math.round((0.5 + nx * 0.5) * 100)}%`);
    el.style.setProperty("--card-sheen-y", `${Math.round((0.5 + ny * 0.5) * 100)}%`);
    el.style.setProperty("--card-glare-a", `${Math.round(28 + nx * 16)}%`);
    el.style.setProperty("--card-glare-b", `${Math.round(48 + nx * 16)}%`);
    el.style.setProperty("--card-glare-c", `${Math.round(52 + nx * 16)}%`);
    el.style.setProperty("--card-glare-d", `${Math.round(70 + nx * 16)}%`);
  };

  const schedulePose = (tiltX: number, tiltY: number, nx: number, ny: number, active: boolean) => {
    pendingRef.current = { tiltX, tiltY, nx, ny, active };
    if (rafRef.current !== null) return;
    rafRef.current = window.requestAnimationFrame(() => {
      rafRef.current = null;
      const p = pendingRef.current;
      if (p) writePose(p.tiltX, p.tiltY, p.nx, p.ny, p.active);
    });
  };

  useEffect(() => {
    return () => {
      if (rafRef.current !== null) window.cancelAnimationFrame(rafRef.current);
    };
  }, []);

  const handleMouseMove = (e: MouseEvent<HTMLDivElement>) => {
    if (pointerOrigin.current?.moved) return;
    const rect = rectRef.current ?? e.currentTarget.getBoundingClientRect();
    rectRef.current = rect;
    const nx = Math.max(-1, Math.min(1, ((e.clientX - rect.left) / Math.max(1, rect.width)) * 2 - 1));
    const ny = Math.max(-1, Math.min(1, ((e.clientY - rect.top) / Math.max(1, rect.height)) * 2 - 1));
    schedulePose(-ny * 10, nx * 11, nx, ny, true);
  };

  const handlePointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    rectRef.current = e.currentTarget.getBoundingClientRect();
    pointerOrigin.current = { x: e.clientX, y: e.clientY, moved: false };
    if (typeof e.currentTarget.setPointerCapture === "function") {
      try {
        e.currentTarget.setPointerCapture(e.pointerId);
      } catch (err) {
        console.debug("[card] pointer capture skipped:", err);
      }
    }
  };

  const handlePointerMove = (e: PointerEvent<HTMLDivElement>) => {
    const start = pointerOrigin.current;
    if (!start) return;
    const dx = e.clientX - start.x;
    const dy = e.clientY - start.y;
    if (!start.moved && Math.hypot(dx, dy) > 6) {
      start.moved = true;
      setDragging(true);
    }
    if (start.moved) {
      const tx = Math.max(-24, Math.min(24, dx * 0.2));
      const ty = Math.max(-18, Math.min(18, dy * 0.18));
      schedulePose(-ty, tx, Math.max(-1, Math.min(1, tx / 22)), Math.max(-1, Math.min(1, ty / 18)), true);
    }
  };

  const handlePointerUp = () => {
    const start = pointerOrigin.current;
    pointerOrigin.current = null;
    if (!start) return;
    if (start.moved) {
      setDragging(false);
      schedulePose(0, 0, -0.2, -0.2, false);
    } else {
      soundEngine.play("softTap");
      onToggleFlip();
    }
  };

  const flipY = isFlipped ? 180 : 0;
  const scale = dragging ? 1.03 : hover ? 1.02 : 1;
  const stageStyle = {
    width,
    height,
    "--card-rx": "0deg",
    "--card-ry": "0deg",
  } as CSSProperties;

  return (
    <div
      ref={stageRef}
      role="button"
      tabIndex={0}
      aria-label={isFlipped ? `${edition.title} 卡背，点击查看正面` : `${edition.title} 正面，点击翻面`}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          soundEngine.play("softTap");
          onToggleFlip();
        }
      }}
      onMouseEnter={(e) => {
        rectRef.current = e.currentTarget.getBoundingClientRect();
        setHover(true);
      }}
      onMouseLeave={() => {
        rectRef.current = null;
        setHover(false);
        schedulePose(0, 0, -0.2, -0.2, false);
      }}
      onMouseMove={handleMouseMove}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={() => {
        pointerOrigin.current = null;
        setDragging(false);
        schedulePose(0, 0, -0.2, -0.2, false);
      }}
      className="card-3d-stage relative cursor-grab active:cursor-grabbing"
      style={stageStyle}
    >
      <div
        className="card-3d-rotator relative h-full w-full"
        style={{
          transform: `rotateX(var(--card-rx, 0deg)) rotateY(calc(var(--card-ry, 0deg) + ${flipY}deg)) scale(${scale})`,
          transitionDuration: dragging ? "80ms" : hover ? "180ms" : "560ms",
          borderRadius: width >= 320 ? 18 : 16,
          boxShadow: hover
            ? `0 24px 48px color-mix(in srgb, ${vars.foil1} 28%, transparent), var(--obsidian-card-shadow)`
            : "var(--obsidian-card-shadow)",
        }}
      >
        <div className="card-3d-face">
          <GuardianCardFrontFace
            edition={edition}
            serialText={serialText}
            holderLabel={holderLabel}
            isLocked={!unlocked}
            width={width}
            height={height}
            hover={hover || dragging}
          />
        </div>
        <div className="card-3d-face card-3d-face-back">
          <GuardianCardBackFace
            edition={edition}
            serialText={serialText}
            holderLabel={holderLabel}
            unlocked={unlocked}
            width={width}
            height={height}
            hover={hover || dragging}
            isFlipped={isFlipped}
          />
        </div>
      </div>
    </div>
  );
}
