export interface SvgPoint {
  x: number;
  y: number;
}

export function svgClientXToViewBox(
  svg: SVGSVGElement | null,
  fallbackEl: Element,
  clientX: number,
  clientY: number,
  vbW: number,
): number {
  const ctm = svg?.getScreenCTM();
  if (svg && ctm && typeof svg.createSVGPoint === "function") {
    const pt = svg.createSVGPoint();
    pt.x = clientX;
    pt.y = clientY;
    return pt.matrixTransform(ctm.inverse()).x;
  }
  const rect = (svg ?? fallbackEl).getBoundingClientRect();
  return ((clientX - rect.left) / Math.max(1, rect.width)) * vbW;
}

export function monotoneSvgPath(points: ReadonlyArray<SvgPoint>): string {
  const first = points[0];
  if (!first) return "";
  const n = points.length;
  if (n === 1) return `M ${first.x.toFixed(1)} ${first.y.toFixed(1)}`;
  const second = points[1];
  if (n === 2 && second) {
    return `M ${first.x.toFixed(1)} ${first.y.toFixed(1)} L ${second.x.toFixed(1)} ${second.y.toFixed(1)}`;
  }
  const dx: number[] = [];
  const slope: number[] = [];
  for (let i = 0; i < n - 1; i += 1) {
    const p0 = points[i];
    const p1 = points[i + 1];
    if (!p0 || !p1) continue;
    const d = Math.max(0.001, p1.x - p0.x);
    dx.push(d);
    slope.push((p1.y - p0.y) / d);
  }
  const m = Array.from({ length: n }, () => 0);
  m[0] = slope[0] ?? 0;
  m[n - 1] = slope[n - 2] ?? 0;
  for (let i = 1; i < n - 1; i += 1) {
    const sPrev = slope[i - 1] ?? 0;
    const sCur = slope[i] ?? 0;
    m[i] = sPrev * sCur <= 0 ? 0 : (sPrev + sCur) * 0.5;
  }
  for (let i = 0; i < n - 1; i += 1) {
    const s = slope[i] ?? 0;
    if (Math.abs(s) < 0.0001) {
      m[i] = 0;
      m[i + 1] = 0;
    } else {
      const a = (m[i] ?? 0) / s;
      const b = (m[i + 1] ?? 0) / s;
      const h = Math.hypot(a, b);
      if (h > 2.2) {
        const t = 2.2 / h;
        m[i] = t * a * s;
        m[i + 1] = t * b * s;
      }
    }
  }
  let d = `M ${first.x.toFixed(1)} ${first.y.toFixed(1)}`;
  for (let i = 0; i < n - 1; i += 1) {
    const p0 = points[i];
    const p1 = points[i + 1];
    if (!p0 || !p1) continue;
    const step = (dx[i] ?? 1) / 3;
    d += ` C ${(p0.x + step).toFixed(1)} ${(p0.y + (m[i] ?? 0) * step).toFixed(1)}, ${(p1.x - step).toFixed(1)} ${(p1.y - (m[i + 1] ?? 0) * step).toFixed(1)}, ${p1.x.toFixed(1)} ${p1.y.toFixed(1)}`;
  }
  return d;
}
