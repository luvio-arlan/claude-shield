// ============================================================================
// Pixel 小 C (Clawd) Mascot — Exact 19x13 Sprite Grid (Zero Hardcoded Hex)
// Every color is resolved through semantic CSS tokens defined in tokens.css
// ============================================================================

interface PixelRect {
  x: number;
  y: number;
  w: number;
  h: number;
  fill: string;
}

const SHIELD_PATTERN = [".RRR.", "RGGGR", "RGWGR", "RGGGR", ".RGR.", "..R.."] as const;

function buildMascotPixels(level: number, showShadow: boolean): PixelRect[] {
  const rects: PixelRect[] = [];
  const px = (x: number, y: number, fill: string) => rects.push({ x, y, w: 1, h: 1, fill });
  const rect = (x: number, y: number, w: number, h: number, fill: string) => rects.push({ x, y, w, h, fill });

  const bodyMain = "var(--mascot-body-main)";
  const bodyTop = "var(--mascot-body-top)";
  const bodyShade = "var(--mascot-body-shade)";
  const eyeDark = "var(--mascot-eye-dark)";
  const jadeCore = "var(--mascot-jade-core)";
  const jadeDeep = "var(--mascot-jade-deep)";
  const goldMain = "var(--mascot-gold-main)";
  const goldLight = "var(--mascot-gold-light)";
  const goldDark = "var(--mascot-gold-dark)";
  const lanternRed = "var(--mascot-lantern-red)";
  const candle = "var(--mascot-candle)";
  const wood = "var(--mascot-wood)";
  const straw = "var(--mascot-straw)";
  const strawDark = "var(--mascot-straw-dark)";
  const plumRed = "var(--mascot-plum-red)";
  const plumPink = "var(--mascot-plum-pink)";
  const celadon = "var(--mascot-celadon)";
  const celadonDeep = "var(--mascot-celadon-deep)";
  const starBlue = "var(--mascot-star-blue)";
  const tenmoku = "var(--mascot-tenmoku)";
  const futouInk = "var(--mascot-futou-ink)";
  const ivory = "var(--mascot-ivory)";
  const vermilion = "var(--mascot-vermilion)";
  const rainDrop = "var(--mascot-rain-drop)";
  const white = "var(--card-face-ink-light)";

  const ox = 1;
  const oy = 4;

  if (showShadow) rect(ox + 2, oy + 8, 10, 1, "var(--mascot-shadow)");

  rect(ox + 2, oy, 10, 1, bodyTop);
  rect(ox + 2, oy + 1, 9, 4, bodyMain);
  rect(ox + 11, oy + 1, 1, 4, bodyShade);
  rect(ox + 2, oy + 5, 10, 1, bodyShade);

  if (level >= 7) {
    rect(ox, oy + 1, 2, 1, bodyMain);
    px(ox, oy, bodyTop);
    px(ox + 1, oy + 2, bodyShade);
    rect(ox + 12, oy + 1, 2, 1, bodyMain);
    px(ox + 13, oy, bodyTop);
    px(ox + 12, oy + 2, bodyShade);
  } else if (level === 2) {
    rect(ox, oy + 3, 2, 2, bodyMain);
    rect(ox + 12, oy + 1, 2, 1, bodyMain);
    px(ox + 13, oy, bodyTop);
    px(ox + 12, oy + 2, bodyShade);
  } else if (level === 1 || level === 5) {
    rect(ox, oy + 3, 2, 2, bodyMain);
    rect(ox + 12, oy + 3, 2, 1, bodyMain);
  } else {
    rect(ox, oy + 3, 2, 2, bodyMain);
    rect(ox + 12, oy + 3, 2, 2, bodyShade);
  }

  for (const lx of [2, 4, 9, 11]) {
    rect(ox + lx, oy + 6, 1, 2, lx >= 9 ? bodyShade : bodyMain);
  }

  if (level === 3 || level === 9) {
    px(ox + 4, oy + 2, eyeDark);
    px(ox + 3, oy + 3, eyeDark);
    px(ox + 5, oy + 3, eyeDark);
    px(ox + 9, oy + 2, eyeDark);
    px(ox + 8, oy + 3, eyeDark);
    px(ox + 10, oy + 3, eyeDark);
  } else if (level === 5) {
    rect(ox + 4, oy + 2, 1, 2, starBlue);
    rect(ox + 9, oy + 2, 1, 2, starBlue);
    px(ox + 4, oy + 2, white);
    px(ox + 9, oy + 2, white);
  } else if (level === 7) {
    rect(ox + 3, oy + 1, 2, 1, bodyShade);
    rect(ox + 9, oy + 1, 2, 1, bodyShade);
    rect(ox + 4, oy + 2, 1, 2, eyeDark);
    rect(ox + 9, oy + 2, 1, 2, eyeDark);
  } else if (level === 8) {
    rect(ox + 4, oy + 2, 1, 2, jadeCore);
    rect(ox + 9, oy + 2, 1, 2, jadeCore);
    px(ox + 3, oy + 2, white);
    px(ox + 10, oy + 2, white);
  } else {
    rect(ox + 4, oy + 2, 1, 2, eyeDark);
    rect(ox + 9, oy + 2, 1, 2, eyeDark);
    if (level === 4) {
      px(ox + 4, oy + 2, white);
      px(ox + 9, oy + 2, white);
    }
  }

  if (level === 2) {
    rect(ox + 6, oy - 4, 2, 1, straw);
    rect(ox + 4, oy - 3, 6, 1, straw);
    rect(ox + 2, oy - 2, 10, 1, straw);
    rect(ox, oy - 1, 14, 1, strawDark);
  } else if (level === 3) {
    px(ox + 3, oy - 1, goldLight);
    px(ox + 2, oy - 1, plumRed);
    px(ox + 4, oy - 1, plumRed);
    px(ox + 3, oy - 2, plumRed);
    px(ox + 3, oy, plumRed);
    px(ox + 5, oy - 2, plumPink);
  } else if (level >= 6) {
    const cap = level === 9 ? goldMain : futouInk;
    const wing = level === 9 ? goldDark : futouInk;
    rect(ox + 4, oy - 3, 6, 3, cap);
    rect(ox + 5, oy - 4, 4, 1, cap);
    rect(ox - 1, oy - 2, 5, 1, wing);
    rect(ox + 10, oy - 2, 5, 1, wing);
    if (level >= 8) {
      rect(ox + 4, oy - 1, 6, 1, goldMain);
      px(ox - 1, oy - 2, goldLight);
      px(ox + 14, oy - 2, goldLight);
    }
    if (level === 9) {
      px(ox + 7, oy - 2, jadeCore);
      px(ox + 6, oy - 4, goldLight);
    }
  }

  const drawShield = (sx: number, sy: number, rim: string, core: string, glint: string) => {
    SHIELD_PATTERN.forEach((row, ry) => {
      [...row].forEach((ch, rx) => {
        if (ch === "R") px(sx + rx, sy + ry, rim);
        else if (ch === "G") px(sx + rx, sy + ry, core);
        else if (ch === "W") px(sx + rx, sy + ry, glint);
      });
    });
  };

  switch (level) {
    case 1:
      rect(ox + 14, oy + 3, 2, 1, wood);
      px(ox + 15, oy + 4, wood);
      rect(ox + 14, oy + 5, 3, 1, goldDark);
      rect(ox + 14, oy + 6, 3, 2, lanternRed);
      px(ox + 15, oy + 6, candle);
      px(ox + 15, oy + 8, goldDark);
      break;
    case 2:
      px(ox + 16, oy, rainDrop);
      px(ox + 15, oy + 2, rainDrop);
      px(ox + 17, oy + 3, rainDrop);
      px(ox + 16, oy + 5, rainDrop);
      break;
    case 3:
      px(ox + 14, oy + 5, wood);
      px(ox + 15, oy + 4, wood);
      px(ox + 16, oy + 3, wood);
      px(ox + 17, oy + 2, wood);
      px(ox + 15, oy + 3, plumRed);
      px(ox + 17, oy + 1, plumRed);
      px(ox + 16, oy + 4, plumPink);
      break;
    case 4:
      drawShield(ox + 13, oy + 1, celadonDeep, celadon, white);
      break;
    case 5:
      rect(ox + 14, oy + 2, 4, 1, wood);
      rect(ox + 14, oy + 3, 4, 1, tenmoku);
      px(ox + 15, oy + 3, starBlue);
      rect(ox + 15, oy + 4, 2, 1, tenmoku);
      px(ox + 16, oy, starBlue);
      px(ox + 15, oy - 1, white);
      break;
    case 6:
      rect(ox + 14, oy, 1, 5, ivory);
      break;
    case 7:
      drawShield(ox + 13, oy + 1, goldMain, vermilion, goldLight);
      break;
    case 8:
      drawShield(ox + 13, oy + 1, goldMain, jadeCore, white);
      px(ox + 16, oy - 3, goldLight);
      break;
    default:
      drawShield(ox + 13, oy + 1, goldMain, jadeCore, white);
      px(ox + 17, oy - 4, goldLight);
      px(ox, oy - 4, jadeDeep);
      break;
  }

  return rects;
}

const MASCOT_PIXEL_CACHE = new Map<string, PixelRect[]>();

function getCachedMascotPixels(level: number, showShadow: boolean): PixelRect[] {
  const key = `${level}:${showShadow ? 1 : 0}`;
  const hit = MASCOT_PIXEL_CACHE.get(key);
  if (hit) return hit;
  const built = buildMascotPixels(level, showShadow);
  MASCOT_PIXEL_CACHE.set(key, built);
  return built;
}

export function ClawdPixelMascot({
  level,
  pixelSize = 3.8,
  showShadow = true,
}: {
  level: number;
  pixelSize?: number;
  showShadow?: boolean;
}) {
  const rects = getCachedMascotPixels(level, showShadow);
  return (
    <svg
      width={19 * pixelSize}
      height={13 * pixelSize}
      viewBox="0 0 19 13"
      shapeRendering="crispEdges"
      aria-hidden="true"
      className="shrink-0"
    >
      {rects.map((r, idx) => (
        <rect key={idx} x={r.x} y={r.y} width={r.w + 0.04} height={r.h + 0.04} fill={r.fill} />
      ))}
    </svg>
  );
}
