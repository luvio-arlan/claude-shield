'use strict';
// ───────────────────────────────────────────────────────────────
// Guardian Pass painter · 守护者通行证（三境九品）
// 1:1 port of the app: ClawdGuardianCard.swift (layout, finish, pixel 小 C),
// ClawdGuardianArtwork(+Scenes).swift (nine painted scenes) and
// GuardianCardSheen.swift (per-card light, idle + hover). Drawn in the app's
// own 294×184 pt space and scaled, so every stroke matches the app.
// ───────────────────────────────────────────────────────────────
const F_SANS = '-apple-system, "SF Pro Display", "PingFang SC", "Helvetica Neue", sans-serif';
const F_SONG = '"Songti SC", "STSong", "Songti TC", serif';
const F_MONO = '"SF Mono", ui-monospace, Menlo, monospace';
const gHash = (n) => { const s = Math.sin(n * 127.1 + 311.7) * 43758.5453; return s - Math.floor(s); };
function gRR(g, x, y, w, h, r) { g.beginPath(); g.roundRect(x, y, w, h, r); }

const EDITIONS = [
  [1, '秉烛巡夜', '定窑月白', 0], [2, '听雨司更', '米家烟雨', 40], [3, '寒梅守岁', '孤山疏影', 100],
  [4, '天青执盾', '汝窑天青', 200], [5, '曜变观星', '建窑曜变', 350], [6, '千仞镇岳', '溪山行旅', 550],
  [7, '赤壁横江', '赤壁夜游', 800], [8, '坐镇江山', '千里青绿', 1200], [9, '海晏河清', '瑞鹤祥云', 1800],
];
const REALM = (lv) => (lv <= 3 ? '初境' : lv <= 6 ? '中境' : '上境');
const SEAL = '壹贰叁肆伍陆柒捌玖';
// [bg gradient, light face, foilPrimary, foilSecondary, rimAccent] — GuardianCardFinish
const FINISH = {
  1: [['#FBF8F0', '#F3ECDD', '#E8DDC6'], 1, '#C7733D', '#5C8F80', '#C7A87A'],
  2: [['#1A1F25', '#2A3239', '#3C454C'], 0, '#E0E8E8', '#DBBD8C', '#A3B3B8'],
  3: [['#F5ECDD', '#EBDDC6', '#DDC9AB'], 1, '#C2333D', '#52453D', '#BD9970'],
  4: [['#DCE8E4', '#C2D8D4', '#A7C4C1'], 1, '#2B6B70', '#8F8570', '#85ADAD'],
  5: [['#07080C', '#11141D', '#050608'], 0, '#66BDFF', '#B88CFA', '#709EEB'],
  6: [['#2B2319', '#3C3125', '#1E1912'], 0, '#EBD19E', '#CC9461', '#C2A87A'],
  7: [['#0B1224', '#181A31', '#2B1418'], 0, '#FAEBC2', '#E66145', '#E69970'],
  8: [['#0B2A3E', '#12485B', '#1D6A5E'], 0, '#7AE0BD', '#F7CF78', '#85D1BF'],
  9: [['#0D3A5B', '#1F6388', '#4F94AF'], 0, '#FCD97D', '#F7FAFC', '#F7D485'],
};
const CW = 294, CHt = 184;
const rgba = (r, g, b, a = 1) => `rgba(${Math.round(r * 255)},${Math.round(g * 255)},${Math.round(b * 255)},${a})`;
const hexA = (h, a) => { const n = parseInt(h.slice(1), 16); return `rgba(${(n >> 16) & 255},${(n >> 8) & 255},${n & 255},${a})`; };

// GuardianSeededRNG — same 64-bit LCG, so every scene matches the app exactly
function seeded(seed) {
  const M = (1n << 64n) - 1n;
  let s = (BigInt(seed) * 0x9E3779B97F4A7C15n + 1n) & M;
  return () => { s = (s * 6364136223846793005n + 1442695040888963407n) & M; return Number((s >> 33n) % 10000n) / 10000; };
}
const GEO = {
  ruCracks(w, h) {
    const r = seeded(4), out = [];
    for (let i = 0; i < 30; i++) {
      let pt = [w * r(), h * r()]; const pts = [pt]; let ang = r() * Math.PI * 2;
      for (let k = 0; k < 3 + (i % 3); k++) { ang += (r() - 0.5) * 1.6; const len = 9 + r() * 20; pt = [pt[0] + Math.cos(ang) * len, pt[1] + Math.sin(ang) * len]; pts.push(pt); }
      out.push({ pts, gold: i % 4 === 0 });
    }
    return out;
  },
  bowl: (w, h) => ({ c: [w * 0.76, h * 0.54], r: h * 0.62 }),
  yohenSpots(w, h) {
    const b = GEO.bowl(w, h), r = seeded(55);
    return Array.from({ length: 26 }, (_, i) => { const a = r() * Math.PI * 2, d = b.r * 0.78 * Math.sqrt(r()); return { c: [b.c[0] + Math.cos(a) * d, b.c[1] + Math.sin(a) * d], r: 3 + r() * 5.5, hue: i % 4 }; });
  },
  goldFlecks(w, h) { const r = seeded(8); return Array.from({ length: 34 }, () => [w * (0.4 + r() * 0.6), h * (0.16 + r() * 0.66)]); },
};

// ── painting primitives (ClawdGuardianArtwork.swift) ──
const silk = (g, w, h, p0, c1, c2, p1, col, lw) => { g.beginPath(); g.moveTo(w * p0[0], h * p0[1]); g.bezierCurveTo(w * c1[0], h * c1[1], w * c2[0], h * c2[1], w * p1[0], h * p1[1]); g.strokeStyle = col; g.lineWidth = lw; g.lineCap = 'round'; g.stroke(); };
const ell = (g, x, y, rx, ry, fill) => { g.beginPath(); g.ellipse(x, y, Math.abs(rx), Math.abs(ry), 0, 0, Math.PI * 2); g.fillStyle = fill; g.fill(); };
const radial = (g, cx, cy, r0, r1, stops) => { const gr = g.createRadialGradient(cx, cy, r0, cx, cy, r1); stops.forEach(([o, c]) => gr.addColorStop(o, c)); return gr; };
function bumps(g, w, h, baseY, list, col) {
  for (const [cx, bw, bh] of list) {
    g.beginPath(); g.moveTo(w * (cx - bw), h * baseY);
    g.bezierCurveTo(w * (cx - bw * 0.7), h * (baseY - bh * 1.33), w * (cx + bw * 0.7), h * (baseY - bh * 1.33), w * (cx + bw), h * baseY);
    g.lineTo(w * (cx + bw), h + 4); g.lineTo(w * (cx - bw), h + 4); g.closePath(); g.fillStyle = col; g.fill();
  }
}
function wave(g, w, h, yl, c1, c2, yr, col) { g.beginPath(); g.moveTo(-4, h * yl); g.bezierCurveTo(w * c1[0], h * c1[1], w * c2[0], h * c2[1], w + 4, h * yr); g.lineTo(w + 4, h + 4); g.lineTo(-4, h + 4); g.closePath(); g.fillStyle = col; g.fill(); }
function ribbon(g, w, h, y0, c1, c2, y1, th, cols) {
  g.beginPath(); g.moveTo(-6, h * y0); g.bezierCurveTo(w * c1[0], h * c1[1], w * c2[0], h * c2[1], w + 6, h * y1);
  g.lineTo(w + 6, h * (y1 + th)); g.bezierCurveTo(w * c2[0], h * (c2[1] + th), w * c1[0], h * (c1[1] + th), -6, h * (y0 + th)); g.closePath();
  const gr = g.createLinearGradient(w / 2, 0, w / 2, h); gr.addColorStop(0, cols[0]); gr.addColorStop(1, cols[1]); g.fillStyle = gr; g.fill();
}
function blossom(g, cx, cy, r, fill, outline) {
  for (let k = 0; k < 5; k++) {
    const a = (k * 2 * Math.PI) / 5 - Math.PI / 2, px = cx + Math.cos(a) * r * 0.62, py = cy + Math.sin(a) * r * 0.62;
    g.beginPath(); g.arc(px, py, r * 0.52, 0, Math.PI * 2); g.fillStyle = fill; g.fill();
    if (outline) { g.strokeStyle = outline; g.lineWidth = 0.5; g.stroke(); }
  }
  ell(g, cx, cy, r * 0.24, r * 0.24, rgba(0.96, 0.78, 0.3));
}
const stars = (g, w, h, pts, col) => pts.forEach(([x, y], i) => ell(g, w * x, h * y, i % 3 === 0 ? 1.5 : 1, i % 3 === 0 ? 1.5 : 1, col));
const crackPath = (g, c) => { g.beginPath(); g.moveTo(...c.pts[0]); c.pts.slice(1).forEach((p) => g.lineTo(...p)); };

const SCENES = {
  1(g, w, h) { // 定窑月白
    const gx = w * 0.78, gy = h * 0.54;
    ell(g, gx, gy, h * 0.52, h * 0.52, radial(g, gx, gy, 2, h * 0.52, [[0, rgba(1, 0.78, 0.48, 0.3)], [0.5, rgba(0.98, 0.86, 0.66, 0.1)], [1, 'rgba(0,0,0,0)']]));
    const bx = w * 0.8, by = h * 1.08, inc = rgba(0.62, 0.52, 0.38, 0.17);
    for (let i = 0; i < 9; i++) {
      const a = ((-150 + i * 15) * Math.PI) / 180, len = h * (0.78 + 0.1 * (i % 2)), s = 0.2;
      g.beginPath(); g.moveTo(bx, by);
      g.quadraticCurveTo(bx + Math.cos(a - s) * len * 0.7, by + Math.sin(a - s) * len * 0.7, bx + Math.cos(a) * len, by + Math.sin(a) * len);
      g.quadraticCurveTo(bx + Math.cos(a + s) * len * 0.7, by + Math.sin(a + s) * len * 0.7, bx, by);
      g.strokeStyle = inc; g.lineWidth = 0.9; g.stroke();
    }
    silk(g, w, h, [-0.02, 0.8], [0.16, 0.72], [0.3, 0.9], [0.48, 0.8], inc, 0.9);
    silk(g, w, h, [-0.02, 0.88], [0.18, 0.8], [0.32, 0.98], [0.52, 0.88], rgba(0.62, 0.52, 0.38, 0.136), 0.8);
    gRR(g, 4.5, 4.5, w - 9, h - 9, 14); g.strokeStyle = rgba(0.72, 0.54, 0.3, 0.42); g.lineWidth = 1.2; g.stroke();
    gRR(g, 7.5, 7.5, w - 15, h - 15, 12); g.strokeStyle = rgba(0.72, 0.54, 0.3, 0.14); g.lineWidth = 0.6; g.stroke();
  },
  2(g, w, h) { // 米家烟雨
    bumps(g, w, h, 0.7, [[0.08, 0.3, 0.3], [0.34, 0.34, 0.4], [0.62, 0.3, 0.46], [0.88, 0.34, 0.36]], rgba(0.55, 0.62, 0.66, 0.16));
    const lg = g.createLinearGradient(0, h * 0.52, 0, h * 0.72); lg.addColorStop(0, 'rgba(255,255,255,0)'); lg.addColorStop(0.5, 'rgba(255,255,255,0.07)'); lg.addColorStop(1, 'rgba(255,255,255,0)');
    g.fillStyle = lg; g.fillRect(0, h * 0.52, w, h * 0.2);
    const near = [[0.2, 0.4, 0.24], [0.52, 0.32, 0.32], [0.8, 0.4, 0.4], [1.04, 0.3, 0.28]];
    bumps(g, w, h, 1.02, near, rgba(0.05, 0.06, 0.08, 0.55));
    const r = seeded(2);
    for (const [cx, bw, bh] of near) for (let i = 0; i < 26; i++) {
      const t = r() * 2 - 1, x = w * (cx + t * bw * 0.42), ridge = h * (1.02 - bh * Math.sqrt(Math.max(0, 1 - t * t))), y = ridge + h * r() * 0.14;
      ell(g, x, y, 2.2, 0.9, `rgba(0,0,0,${0.22 + 0.25 * r()})`);
    }
    for (let i = 0; i < 46; i++) { const x = w * (r() * 1.2 - 0.1), y = h * r(); g.beginPath(); g.moveTo(x, y); g.lineTo(x - 3.5, y + 11); g.strokeStyle = `rgba(255,255,255,${0.05 + 0.07 * r()})`; g.lineWidth = 0.6; g.stroke(); }
  },
  3(g, w, h) { // 孤山疏影
    for (let y = 2; y < h; y += 3) { g.fillStyle = rgba(0.5, 0.38, 0.24, 0.035); g.fillRect(0, y, w, 0.5); }
    ell(g, w * 0.66, h * 0.2, h * 0.12, h * 0.12, 'rgba(255,255,255,0.55)');
    const ink = (a) => rgba(0.2, 0.16, 0.14, a);
    silk(g, w, h, [1.03, 0.3], [0.88, 0.22], [0.74, 0.4], [0.56, 0.34], ink(0.72), 3.2);
    silk(g, w, h, [0.76, 0.32], [0.73, 0.24], [0.7, 0.2], [0.68, 0.14], ink(0.62), 1.6);
    silk(g, w, h, [0.92, 0.25], [0.94, 0.36], [0.97, 0.44], [1.0, 0.5], ink(0.58), 1.4);
    silk(g, w, h, [0.6, 0.35], [0.56, 0.4], [0.53, 0.42], [0.5, 0.46], ink(0.5), 1.0);
    [[0.66, 0.33], [0.68, 0.15], [0.84, 0.27], [0.95, 0.38], [0.51, 0.45], [0.99, 0.48]].forEach(([x, y], i) => blossom(g, w * x, h * y, i % 2 === 0 ? 3 : 2.4, rgba(0.8, 0.18, 0.24, 0.86)));
    [[0.73, 0.36], [0.71, 0.22], [0.92, 0.29]].forEach(([x, y]) => blossom(g, w * x, h * y, 2.6, 'rgba(255,255,255,0.9)', ink(0.45)));
    silk(g, w, h, [0.4, 0.78], [0.58, 0.76], [0.78, 0.8], [1.02, 0.77], ink(0.1), 0.8);
    silk(g, w, h, [0.52, 0.83], [0.66, 0.82], [0.84, 0.85], [1.02, 0.83], ink(0.07), 0.7);
  },
  4(g, w, h) { // 汝窑天青
    const lx = w * 0.84, ly = h * 0.06;
    ell(g, lx, ly, h * 0.72, h * 0.72, radial(g, lx, ly, 2, h * 0.72, [[0, 'rgba(255,255,255,0.6)'], [0.5, 'rgba(255,255,255,0.16)'], [1, 'rgba(255,255,255,0)']]));
    ribbon(g, w, h, 0.2, [0.28, 0.1], [0.56, 0.3], 0.16, 0.06, ['rgba(255,255,255,0.2)', 'rgba(255,255,255,0.04)']);
    for (const c of GEO.ruCracks(w, h)) { crackPath(g, c); g.strokeStyle = c.gold ? rgba(0.62, 0.54, 0.36, 0.22) : rgba(0.24, 0.4, 0.42, 0.13); g.lineWidth = c.gold ? 0.8 : 0.55; g.stroke(); }
    const lg = g.createLinearGradient(0, h * 0.62, 0, h); lg.addColorStop(0, 'rgba(0,0,0,0)'); lg.addColorStop(1, rgba(0.2, 0.38, 0.4, 0.1)); g.fillStyle = lg; g.fillRect(0, h * 0.62, w, h * 0.38);
  },
  5(g, w, h) { // 建窑曜变
    const { c, r } = GEO.bowl(w, h);
    ell(g, c[0], c[1], r, r, radial(g, c[0], c[1], 0, r, [[0, rgba(0.06, 0.08, 0.14)], [1, rgba(0.03, 0.03, 0.05)]]));
    g.beginPath(); g.arc(c[0], c[1], r, 0, Math.PI * 2); g.strokeStyle = rgba(0.52, 0.34, 0.18, 0.45); g.lineWidth = 2.2; g.stroke();
    const rn = seeded(5);
    for (let i = 0; i < 70; i++) { const a = rn() * Math.PI * 2, r0 = r * (0.55 + rn() * 0.25); g.beginPath(); g.moveTo(c[0] + Math.cos(a) * r0, c[1] + Math.sin(a) * r0); g.lineTo(c[0] + Math.cos(a) * (r - 2), c[1] + Math.sin(a) * (r - 2)); g.strokeStyle = rgba(0.66, 0.46, 0.26, 0.1); g.lineWidth = 0.6; g.stroke(); }
    const halos = [[0.3, 0.7, 1], [0.62, 0.46, 0.98], [0.26, 0.88, 0.86], [0.44, 0.58, 1]];
    for (const s of GEO.yohenSpots(w, h)) {
      const a = halos[s.hue % 4], b = halos[(s.hue + 1) % 4];
      ell(g, s.c[0], s.c[1], s.r, s.r, radial(g, s.c[0], s.c[1], s.r * 0.3, s.r, [[0, rgba(...a, 0.55)], [0.5, rgba(...b, 0.18)], [1, rgba(...b, 0)]]));
      ell(g, s.c[0], s.c[1], s.r * 0.38, s.r * 0.3, 'rgba(0,0,0,0.75)');
    }
    stars(g, w, h, [[0.1, 0.2], [0.22, 0.12], [0.34, 0.24], [0.46, 0.1]], rgba(0.6, 0.8, 1, 0.5));
  },
  6(g, w, h) { // 溪山行旅
    const peak = new Path2D();
    peak.moveTo(w * 0.36, h + 4); peak.bezierCurveTo(w * 0.46, h * 0.72, w * 0.5, h * 0.28, w * 0.6, h * 0.26);
    peak.bezierCurveTo(w * 0.7, h * 0.19, w * 0.83, h * 0.2, w * 0.92, h * 0.3); peak.bezierCurveTo(w * 0.98, h * 0.26, w * 0.98, h * 0.44, w + 4, h * 0.6);
    peak.lineTo(w + 4, h + 4); peak.closePath();
    const lg = g.createLinearGradient(0, h * 0.1, 0, h); lg.addColorStop(0, rgba(0.13, 0.1, 0.07, 0.92)); lg.addColorStop(1, rgba(0.2, 0.15, 0.1, 0.7)); g.fillStyle = lg; g.fill(peak);
    const r = seeded(6); let placed = 0, tries = 0;
    while (placed < 240 && tries < 1200) {
      tries++; const x = w * (0.38 + r() * 0.62), y = h * (0.22 + r() * 0.76);
      if (!g.isPointInPath(peak, x * g.getTransform().a + g.getTransform().e, y * g.getTransform().d + g.getTransform().f)) continue;
      const rr = 0.5 + r() * 0.6; ell(g, x, y, rr, rr * 1.3, rgba(0.62, 0.5, 0.34, 0.18 + 0.16 * r())); placed++;
    }
    for (let i = 0; i < 22; i++) { const t = i / 21, x = w * (0.56 + t * 0.36), y = h * (0.27 - 0.05 * Math.sin(t * Math.PI)) + r() * 3; ell(g, x, y - 0.6, 1.6, 1.8, 'rgba(0,0,0,0.55)'); }
    silk(g, w, h, [0.86, 0.38], [0.865, 0.4], [0.858, 0.52], [0.862, 0.64], 'rgba(255,255,255,0.42)', 1.3);
    const mg = g.createLinearGradient(0, h * 0.62, 0, h * 0.78); mg.addColorStop(0, 'rgba(0,0,0,0)'); mg.addColorStop(0.5, rgba(0.95, 0.88, 0.72, 0.13)); mg.addColorStop(1, 'rgba(0,0,0,0)'); g.fillStyle = mg; g.fillRect(0, h * 0.62, w, h * 0.16);
    wave(g, w, h, 0.86, [0.24, 0.78], [0.5, 0.94], 0.9, 'rgba(0,0,0,0.32)');
  },
  7(g, w, h) { // 赤壁夜游
    const mx = w * 0.74, my = h * 0.21, mr = h * 0.095;
    ell(g, mx, my, h * 0.36, h * 0.36, radial(g, mx, my, mr, h * 0.36, [[0, rgba(1, 0.92, 0.74, 0.24)], [1, rgba(1, 0.92, 0.74, 0)]]));
    ell(g, mx, my, mr, mr, rgba(0.99, 0.95, 0.83, 0.94));
    g.beginPath(); g.moveTo(w * 0.86, h + 4); [[0.87, 0.62], [0.9, 0.5], [0.93, 0.54], [0.95, 0.36], [0.98, 0.4], [1.02, 0.26]].forEach(([x, y]) => g.lineTo(w * x, h * y)); g.lineTo(w + 4, h + 4); g.closePath();
    const cg = g.createLinearGradient(0, h * 0.3, 0, h); cg.addColorStop(0, rgba(0.62, 0.18, 0.13)); cg.addColorStop(1, rgba(0.28, 0.07, 0.07)); g.fillStyle = cg; g.fill();
    g.strokeStyle = rgba(0.95, 0.45, 0.3, 0.35); g.lineWidth = 0.8; g.stroke();
    const r = seeded(7);
    for (let i = 0; i < 9; i++) { const y = h * (0.64 + i * 0.035), half = (8 - i * 0.5) * (0.6 + r() * 0.6); g.fillStyle = rgba(1, 0.88, 0.6, 0.32); g.fillRect(mx - half, y, half * 2, 0.9); }
    for (let row = 0; row < 5; row++) {
      const y0 = h * (0.66 + row * 0.075); g.beginPath(); g.moveTo(-4, y0); let x = -4; const sg = 16 + row * 2;
      while (x < w * 0.88) { g.quadraticCurveTo(x + sg * 0.5, y0 - 4.5, x + sg, y0); x += sg; }
      g.strokeStyle = rgba(0.8, 0.86, 0.96, 0.1 + row * 0.03); g.lineWidth = 0.7; g.stroke();
    }
    const bx = w * 0.56, by = h * 0.7;
    g.beginPath(); g.moveTo(bx - 11, by); g.quadraticCurveTo(bx, by + 5, bx + 11, by - 1); g.closePath(); g.fillStyle = 'rgba(0,0,0,0.72)'; g.fill();
    g.fillStyle = 'rgba(0,0,0,0.66)'; g.fillRect(bx - 4, by - 5, 7, 4);
    ell(g, bx + 5.1, by - 3.9, 1.1, 1.1, rgba(1, 0.78, 0.4, 0.9));
  },
  8(g, w, h) { // 千里青绿
    const far = [[0.1, 0.62, 0.12], [0.3, 0.56, 0.1], [0.48, 0.6, 0.12]], near = [[0.56, 0.4, 0.14], [0.72, 0.18, 0.16], [0.86, 0.3, 0.12], [1.0, 0.22, 0.12]];
    for (const [layer, op] of [[far, 0.45], [near, 0.92]]) for (const [cx, top, bw] of layer) {
      const p = new Path2D(); p.moveTo(w * (cx - bw * 1.6), h * 0.86);
      p.bezierCurveTo(w * (cx - bw * 0.9), h * 0.7, w * (cx - bw * 0.4), h * top, w * cx, h * top);
      p.bezierCurveTo(w * (cx + bw * 0.4), h * top, w * (cx + bw * 0.9), h * 0.7, w * (cx + bw * 1.6), h * 0.86); p.closePath();
      const mg = g.createLinearGradient(0, h * top, 0, h * 0.86); mg.addColorStop(0, rgba(0.34, 0.78, 0.62)); mg.addColorStop(0.5, rgba(0.14, 0.44, 0.62)); mg.addColorStop(1, rgba(0.58, 0.38, 0.2));
      g.fillStyle = mg; g.fill(p); g.fillStyle = rgba(0.04, 0.16, 0.24, 1 - op); g.fill(p);
      g.strokeStyle = rgba(0.7, 0.96, 0.84, 0.18 * op); g.lineWidth = 0.6; g.stroke(p);
    }
    g.fillStyle = rgba(0.1, 0.32, 0.4, 0.85); g.fillRect(0, h * 0.84, w, h * 0.16);
    for (let i = 0; i < 5; i++) { const y = 0.87 + i * 0.028; silk(g, w, h, [-0.02, y], [0.3, y - 0.01], [0.66, y + 0.01], [1.02, y], rgba(0.62, 0.9, 0.86, 0.14), 0.6); }
    GEO.goldFlecks(w, h).slice(0, 16).forEach(([x, y]) => ell(g, x, y, 0.9, 0.9, rgba(0.98, 0.84, 0.48, 0.55)));
  },
  9(g, w, h) { // 瑞鹤祥云
    for (const [cx, cy, s] of [[0.1, 0.92, 1], [0.32, 0.98, 0.8], [0.94, 0.7, 0.9]]) {
      const x = w * cx, y = h * cy;
      for (const [dx, dy, r] of [[-14, 2, 9], [0, -4, 12], [15, 1, 9]]) ell(g, x + dx * s, y + dy * s, r * s, r * s, 'rgba(255,255,255,0.16)');
      g.beginPath(); g.arc(x, y - 4 * s, 5 * s, (200 * Math.PI) / 180, (520 * Math.PI) / 180); g.strokeStyle = 'rgba(255,255,255,0.3)'; g.lineWidth = 0.8; g.stroke();
    }
    g.beginPath(); g.moveTo(w * 0.5, h + 4); g.lineTo(w * 0.5, h * 0.98); g.quadraticCurveTo(w * 0.57, h * 0.97, w * 0.6, h * 0.95); g.lineTo(w * 0.92, h * 0.95);
    g.quadraticCurveTo(w * 0.95, h * 0.97, w * 1.02, h * 0.98); g.lineTo(w + 4, h + 4); g.closePath(); g.fillStyle = rgba(0.04, 0.12, 0.17, 0.86); g.fill();
    const gold = (a) => rgba(0.98, 0.84, 0.48, a);
    g.fillStyle = gold(0.75); g.fillRect(w * 0.6, h * 0.945, w * 0.32, 1.4);
    for (const x of [0.6, 0.92]) { const L = x < 0.7; g.beginPath(); g.moveTo(w * x, h * 0.95); g.quadraticCurveTo(w * x + (L ? -2 : 2), h * 0.925, w * x + (L ? 3 : -3), h * 0.905); g.strokeStyle = gold(0.75); g.lineWidth = 1.4; g.stroke(); }
    [[0.56, 0.26, 1], [0.66, 0.2, 0.8], [0.76, 0.27, 1.1], [0.88, 0.22, 0.8], [0.6, 0.4, 0.7], [0.7, 0.5, 0.65], [0.97, 0.32, 0.7]].forEach(([cx, cy, s], i) => crane(g, w * cx, h * cy, s, i % 3 === 1));
    gRR(g, 4.5, 4.5, w - 9, h - 9, 14); g.strokeStyle = gold(0.5); g.lineWidth = 1; g.stroke();
  },
};
function crane(g, x, y, s, flip) {
  const d = flip ? -1 : 1;
  g.beginPath(); g.moveTo(x - 9 * s, y - 4 * s); g.quadraticCurveTo(x - 4 * s, y - 5 * s, x, y); g.quadraticCurveTo(x + 4 * s, y - 6 * s, x + 9 * s, y - 5 * s);
  g.strokeStyle = 'rgba(255,255,255,0.92)'; g.lineWidth = 1.6 * s; g.lineCap = 'round'; g.stroke();
  [[x - 9 * s, y - 4 * s], [x + 9 * s, y - 5 * s]].forEach(([tx, ty]) => ell(g, tx, ty, 1.1 * s, 1.1 * s, 'rgba(0,0,0,0.75)'));
  g.beginPath(); g.moveTo(x, y); g.lineTo(x + 6 * s * d, y + s); g.moveTo(x, y); g.lineTo(x - 5 * s * d, y + 2 * s); g.strokeStyle = 'rgba(255,255,255,0.85)'; g.lineWidth = 0.9 * s; g.stroke();
  ell(g, x + 6 * s * d, y + s, 1.1 * s, 1.1 * s, rgba(0.86, 0.18, 0.16));
}

// ── per-card light (GuardianCardSheen.swift) — idle when !hover, follows nx/ny when hovering ──
function sheen(g, L, w, h, nx, ny, hover, t) {
  const k = hover ? 1 : 0.32, anim = hover, cx = w * (0.5 + nx * 0.5), cy = h * (0.5 + ny * 0.5);
  const glow = (x, y, r, [R, G, B], op) => { if (op <= 0.001) return; ell(g, x, y, r, r, radial(g, x, y, 0, r, [[0, rgba(R, G, B, op)], [0.5, rgba(R, G, B, op * 0.35)], [1, rgba(R, G, B, 0)]])); };
  const eglow = (x, y, rx, ry, col, op) => { g.save(); g.translate(x, y); g.scale(1, ry / Math.max(1, rx)); glow(0, 0, rx, col, op); g.restore(); };
  const lighter = (fn) => { g.save(); g.globalCompositeOperation = 'lighter'; fn(); g.restore(); };
  if (L === 1) {
    const fl = anim ? 0.86 + 0.14 * Math.sin(t * 7.3) * Math.sin(t * 3.1 + 1.2) : 1;
    glow(cx, cy, h * 0.95 * (0.96 + 0.04 * fl), [1, 0.7, 0.36], 0.34 * k * fl); glow(cx, cy, h * 0.22, [1, 0.92, 0.7], 0.3 * k * fl);
    eglow(w * (0.5 - nx * 0.32), h * (0.2 - ny * 0.08), w * 0.42, h * 0.12, [1, 1, 1], 0.55 * k);
  } else if (L === 2) {
    lighter(() => {
      glow(cx, cy, h * 0.85, [0.72, 0.84, 0.96], 0.16 * k);
      if (!hover) return;
      const r = seeded(22), sig = h * 0.42;
      for (let i = 0; i < 44; i++) {
        const x0 = w * (r() * 1.2 - 0.05), sp = 0.55 + r() * 0.5, y0 = r(), ph = (y0 + t * sp * 0.9) % 1, y = ph * (h + 24) - 12, x = x0 - (y / h) * 18;
        const lit = 0.06 + 0.55 * Math.exp(-((x - cx) ** 2 + (y - cy) ** 2) / (2 * sig * sig));
        g.beginPath(); g.moveTo(x, y); g.lineTo(x - 4, y + 13); g.strokeStyle = rgba(0.86, 0.93, 1, lit); g.lineWidth = 0.8; g.stroke();
      }
    });
  } else if (L === 3) {
    glow(cx, cy, h * 0.75, [1, 0.97, 0.9], 0.5 * k); glow(cx, cy, h * 0.4, [0.98, 0.72, 0.74], 0.14 * k);
    if (hover) {
      const r = seeded(33);
      for (let i = 0; i < 8; i++) {
        const x0 = 0.4 + r() * 0.6, sp = 0.05 + r() * 0.05, ph = (r() + t * sp) % 1, y = ph * h * 1.1 - h * 0.05, x = w * x0 - ph * w * 0.18 + Math.sin(t * 1.3 + i) * 6;
        g.save(); g.translate(x, y); g.rotate(t * 1.6 + i); ell(g, 0, 0, 2.6, 1.5, i % 3 === 0 ? `rgba(255,255,255,${0.85 * Math.sin(ph * Math.PI)})` : rgba(0.86, 0.26, 0.32, 0.85 * Math.sin(ph * Math.PI))); g.restore();
      }
    }
  } else if (L === 4) {
    g.save(); g.translate(w * (0.5 + nx * 0.42), h * 0.5); g.rotate((-24 * Math.PI) / 180);
    const bg = g.createLinearGradient(-w * 0.16, 0, w * 0.16, 0); bg.addColorStop(0, 'rgba(255,255,255,0)'); bg.addColorStop(0.5, `rgba(255,255,255,${0.42 * k})`); bg.addColorStop(1, 'rgba(255,255,255,0)');
    g.fillStyle = bg; g.fillRect(-w * 0.16, -h * 1.2, w * 0.32, h * 2.4); g.restore();
    const sh = radial(g, cx, cy, 0, h * 0.55, [[0, `rgba(255,255,255,${0.95 * k})`], [0.5, `rgba(255,255,255,${0.25 * k})`], [1, 'rgba(255,255,255,0)']]);
    for (const c of GEO.ruCracks(w, h)) { crackPath(g, c); g.strokeStyle = sh; g.lineWidth = c.gold ? 1 : 0.8; g.stroke(); }
  } else if (L === 5) {
    const { c, r } = GEO.bowl(w, h);
    g.save(); g.beginPath(); g.arc(c[0], c[1], r, 0, Math.PI * 2); g.clip(); g.globalCompositeOperation = 'lighter'; g.globalAlpha = 0.2 * k;
    const cg = g.createConicGradient(nx * 2.4 + (anim ? t * 0.35 : 0), c[0], c[1]);
    [[0, [0.2, 0.55, 1]], [0.25, [0.58, 0.36, 1]], [0.5, [0.16, 0.86, 0.84]], [0.75, [0.96, 0.8, 0.4]], [1, [0.2, 0.55, 1]]].forEach(([o, col]) => cg.addColorStop(o, rgba(...col)));
    g.fillStyle = cg; g.fillRect(0, 0, w, h); g.restore();
    lighter(() => {
      glow(cx, cy, r * 0.9, [0.4, 0.7, 1], 0.12 * k);
      const sig = h * 0.3;
      GEO.yohenSpots(w, h).forEach((s, i) => { const tw = anim ? 0.7 + 0.3 * Math.sin(t * 2.6 + i * 1.9) : 1; glow(s.c[0], s.c[1], s.r * 1.5, [0.55, 0.85, 1], 0.75 * k * tw * Math.exp(-((s.c[0] - cx) ** 2 + (s.c[1] - cy) ** 2) / (2 * sig * sig))); });
    });
  } else if (L === 6) {
    glow(cx, cy, h * 0.8, [1, 0.88, 0.66], 0.16 * k);
    const drift = anim ? (t % 40) / 40 : 0;
    for (const [y, rate, al] of [[0.5, 0.1, 0.13], [0.7, 0.18, 0.18]]) eglow(w * (0.5 + nx * rate) + (drift - 0.5) * w * rate * 2, h * y, w * 0.55, h * 0.07, [0.98, 0.94, 0.84], 0.04 + al * k);
    if (hover) { const f = (t * 0.45) % 1; lighter(() => glow(w * 0.861, h * (0.38 + 0.26 * f), 5, [1, 1, 1], 0.9 * Math.sin(f * Math.PI))); }
  } else if (L === 7) {
    lighter(() => {
      glow(w * 0.74, h * 0.21, h * 0.4, [1, 0.9, 0.7], 0.22 * k);
      const col = w * (0.74 + nx * 0.09), r = seeded(77);
      for (let i = 0; i < 26; i++) {
        const y = h * (0.62 + r() * 0.36), sp = (y / h - 0.6) * w * 0.1, x = col + (r() - 0.5) * sp * 2, shim = anim ? Math.abs(Math.sin(t * 3.2 + i * 1.7)) : 0.6, len = 3 + r() * 6;
        g.fillStyle = rgba(1, 0.9, 0.62, 0.75 * k * shim); g.fillRect(x - len / 2, y, len, 0.9);
      }
      glow(cx, cy, h * 0.5, [0.7, 0.78, 1], 0.08 * k);
    });
  } else if (L === 8) {
    lighter(() => {
      g.save(); g.translate(w * (0.5 + nx * 0.45), h * 0.5); g.rotate((28 * Math.PI) / 180);
      const bg = g.createLinearGradient(-w * 0.1, 0, w * 0.1, 0); bg.addColorStop(0, rgba(1, 0.84, 0.48, 0)); bg.addColorStop(0.5, rgba(1, 0.84, 0.48, 0.16 * k)); bg.addColorStop(1, rgba(1, 0.84, 0.48, 0));
      g.fillStyle = bg; g.fillRect(-w * 0.1, -h * 1.2, w * 0.2, h * 2.4); g.restore();
      const sig = h * 0.3;
      GEO.goldFlecks(w, h).forEach(([x, y], i) => {
        const tw = anim ? 0.55 + 0.45 * Math.sin(t * 4 + i * 2.3) : 0.8, a = k * tw * Math.exp(-((x - cx) ** 2 + (y - cy) ** 2) / (2 * sig * sig));
        if (a <= 0.04) return; const r = 1.6 + 2.2 * a;
        g.beginPath(); g.moveTo(x, y - r * 2); g.quadraticCurveTo(x, y, x + r * 2, y); g.quadraticCurveTo(x, y, x, y + r * 2); g.quadraticCurveTo(x, y, x - r * 2, y); g.quadraticCurveTo(x, y, x, y - r * 2);
        g.fillStyle = rgba(1, 0.88, 0.56, a); g.fill();
      });
    });
  } else {
    lighter(() => {
      glow(cx, cy, h * 0.9, [1, 0.86, 0.56], 0.16 * k);
      const ang = Math.atan2(ny, nx === 0 && ny === 0 ? 1 : nx) + (anim ? t * 0.25 : 0);
      const cg = g.createConicGradient(ang, w / 2, h / 2), gold = (a) => rgba(1, 0.88, 0.56, a);
      [[0, gold(0)], [0.09, gold(k)], [0.22, gold(0)], [0.5, gold(0)], [0.59, gold(0.65 * k)], [0.72, gold(0)], [1, gold(0)]].forEach(([o, c]) => cg.addColorStop(o, c));
      gRR(g, 4.5, 4.5, w - 9, h - 9, 14); g.strokeStyle = cg; g.lineWidth = 2.6; g.stroke();
    });
  }
}

// Pixel 小 C — port of ClawdPixelMascot (19×13 grid)
function mascot(g, L, s, X, Y) {
  const C = { m: '#D97757', t: '#EC9A79', sh: '#BA5E3F', eye: '#141414', jade: '#38D59A', jadeD: '#0E7A52', gold: '#FAC94F', goldL: '#FFF1B8', goldD: '#C88720',
    lan: '#D54133', can: '#FFD173', wood: '#5C3D26', straw: '#D5B070', strawD: '#9E7842', plum: '#DE374D', pink: '#FBB3BB', cel: '#A3D1CB', celD: '#548B8F',
    star: '#6BC2FF', ten: '#17120F', ink: '#1A1A1F', ivory: '#F5ECD5', ver: '#DB4530', rain: '#B3D1E0', w: '#FFFFFF' };
  const rect = (x, y, w, h, c) => { g.fillStyle = C[c] || c; g.fillRect(X + x * s, Y + y * s, w * s + 0.25, h * s + 0.25); };
  const px = (x, y, c) => rect(x, y, 1, 1, c);
  const ox = 1, oy = 4;
  rect(ox + 2, oy + 8, 10, 1, 'rgba(0,0,0,0.22)');
  rect(ox + 2, oy, 10, 1, 't'); rect(ox + 2, oy + 1, 9, 4, 'm'); rect(ox + 11, oy + 1, 1, 4, 'sh'); rect(ox + 2, oy + 5, 10, 1, 'sh');
  if (L >= 7) { rect(ox, oy + 1, 2, 1, 'm'); px(ox, oy, 't'); px(ox + 1, oy + 2, 'sh'); rect(ox + 12, oy + 1, 2, 1, 'm'); px(ox + 13, oy, 't'); px(ox + 12, oy + 2, 'sh'); }
  else if (L === 2) { rect(ox, oy + 3, 2, 2, 'm'); rect(ox + 12, oy + 1, 2, 1, 'm'); px(ox + 13, oy, 't'); px(ox + 12, oy + 2, 'sh'); }
  else if (L === 1 || L === 5) { rect(ox, oy + 3, 2, 2, 'm'); rect(ox + 12, oy + 3, 2, 1, 'm'); }
  else { rect(ox, oy + 3, 2, 2, 'm'); rect(ox + 12, oy + 3, 2, 2, 'sh'); }
  for (const lx of [2, 4, 9, 11]) rect(ox + lx, oy + 6, 1, 2, lx >= 9 ? 'sh' : 'm');
  if (L === 3 || L === 9) { for (const bx of [4, 9]) { px(ox + bx, oy + 2, 'eye'); px(ox + bx - 1, oy + 3, 'eye'); px(ox + bx + 1, oy + 3, 'eye'); } }
  else if (L === 5) { rect(ox + 4, oy + 2, 1, 2, 'star'); rect(ox + 9, oy + 2, 1, 2, 'star'); px(ox + 4, oy + 2, 'w'); px(ox + 9, oy + 2, 'w'); }
  else if (L === 7) { rect(ox + 3, oy + 1, 2, 1, 'sh'); rect(ox + 9, oy + 1, 2, 1, 'sh'); rect(ox + 4, oy + 2, 1, 2, 'eye'); rect(ox + 9, oy + 2, 1, 2, 'eye'); }
  else if (L === 8) { rect(ox + 4, oy + 2, 1, 2, 'jade'); rect(ox + 9, oy + 2, 1, 2, 'jade'); px(ox + 3, oy + 2, 'w'); px(ox + 10, oy + 2, 'w'); }
  else { rect(ox + 4, oy + 2, 1, 2, 'eye'); rect(ox + 9, oy + 2, 1, 2, 'eye'); if (L === 4) { px(ox + 4, oy + 2, 'w'); px(ox + 9, oy + 2, 'w'); } }
  if (L === 2) { rect(ox + 6, oy - 4, 2, 1, 'straw'); rect(ox + 4, oy - 3, 6, 1, 'straw'); rect(ox + 2, oy - 2, 10, 1, 'straw'); rect(ox, oy - 1, 14, 1, 'strawD'); }
  else if (L === 3) { px(ox + 3, oy - 1, 'goldL'); px(ox + 2, oy - 1, 'plum'); px(ox + 4, oy - 1, 'plum'); px(ox + 3, oy - 2, 'plum'); px(ox + 3, oy, 'plum'); px(ox + 5, oy - 2, 'pink'); }
  else if (L >= 6) {
    const cap = L === 9 ? 'gold' : 'ink', wing = L === 9 ? 'goldD' : 'ink';
    rect(ox + 4, oy - 3, 6, 3, cap); rect(ox + 5, oy - 4, 4, 1, cap); rect(ox - 1, oy - 2, 5, 1, wing); rect(ox + 10, oy - 2, 5, 1, wing);
    if (L >= 8) { rect(ox + 4, oy - 1, 6, 1, 'gold'); px(ox - 1, oy - 2, 'goldL'); px(ox + 14, oy - 2, 'goldL'); }
    if (L === 9) { px(ox + 7, oy - 2, 'jade'); px(ox + 6, oy - 4, 'goldL'); } else px(ox + 5, oy - 4, 'rgba(255,255,255,0.35)');
  }
  const shield = (x0, y0, rim, core, gl2) => ['.RRR.', 'RGGGR', 'RGWGR', 'RGGGR', '.RGR.', '..R..'].forEach((row, ry) => [...row].forEach((ch, rx) => {
    if (ch === 'R') px(x0 + rx, y0 + ry, rim); else if (ch === 'G') px(x0 + rx, y0 + ry, core); else if (ch === 'W') px(x0 + rx, y0 + ry, gl2);
  }));
  if (L === 1) { rect(ox + 14, oy + 3, 2, 1, 'wood'); px(ox + 15, oy + 4, 'wood'); rect(ox + 14, oy + 5, 3, 1, 'goldD'); rect(ox + 14, oy + 6, 3, 2, 'lan'); px(ox + 15, oy + 6, 'can'); px(ox + 15, oy + 8, 'goldD'); }
  else if (L === 2) { px(ox + 16, oy, 'rain'); px(ox + 15, oy + 2, 'rain'); px(ox + 17, oy + 3, 'rain'); px(ox + 16, oy + 5, 'rain'); }
  else if (L === 3) { px(ox + 14, oy + 5, 'wood'); px(ox + 15, oy + 4, 'wood'); px(ox + 16, oy + 3, 'wood'); px(ox + 17, oy + 2, 'wood'); px(ox + 15, oy + 3, 'plum'); px(ox + 17, oy + 1, 'plum'); px(ox + 16, oy + 4, 'pink'); }
  else if (L === 4) shield(ox + 13, oy + 1, 'celD', 'cel', 'w');
  else if (L === 5) { rect(ox + 14, oy + 2, 4, 1, '#80521D'); rect(ox + 14, oy + 3, 4, 1, 'ten'); px(ox + 15, oy + 3, 'star'); rect(ox + 15, oy + 4, 2, 1, 'ten'); px(ox + 16, oy, 'star'); px(ox + 15, oy - 1, 'w'); }
  else if (L === 6) { rect(ox + 14, oy, 1, 5, 'ivory'); px(ox + 14, oy + 4, 'rgba(245,236,213,0.7)'); }
  else if (L === 7) shield(ox + 13, oy + 1, 'gold', 'ver', 'goldL');
  else if (L === 8) { shield(ox + 13, oy + 1, 'gold', 'jade', 'w'); px(ox + 16, oy - 3, 'goldL'); }
  else { shield(ox + 13, oy + 1, 'gold', 'jade', 'w'); px(ox + 17, oy - 4, 'goldL'); px(ox, oy - 4, 'jadeD'); }
}

// GuardianIdCardView (cardWidth 294) — painted in pt space, scaled to the canvas.
// opts: { nx, ny, hover, t } — idle by default (exactly the app's resting card).
function paintGuardianCard(g, w, h, L, serial, holder = '主力身份', opts = {}) {
  const [, title, edition] = EDITIONS[L - 1], fin = FINISH[L], light = fin[1] === 1;
  const hover = !!opts.hover, nx = hover ? opts.nx ?? 0 : -0.25, ny = hover ? opts.ny ?? 0 : -0.25, t = opts.t || 0;
  const ink = light ? '#1F1C1A' : '#FFFFFF', muted = light ? rgba(0.44, 0.4, 0.36) : 'rgba(255,255,255,0.66)';
  const R = 18, PX = 19, PY = 16;
  g.save(); g.scale(w / CW, h / CHt);
  gRR(g, 0, 0, CW, CHt, R); g.save(); g.clip();
  const bg = g.createLinearGradient(0, 0, CW, CHt); fin[0].forEach((c, i) => bg.addColorStop(i / 2, c)); g.fillStyle = bg; g.fillRect(0, 0, CW, CHt);
  SCENES[L](g, CW, CHt);
  sheen(g, L, CW, CHt, nx, ny, hover, t);
  g.restore();
  g.textBaseline = 'middle';
  // top row
  g.fillStyle = muted; g.font = `700 10.5px ${F_MONO}`; g.letterSpacing = '1.8px'; g.fillText('CLAUDE SHIELD', PX, PY + 10); g.letterSpacing = '0px';
  g.font = `800 11px ${F_MONO}`; const lv = `LV.${L}`, cw = g.measureText(lv).width + 17;
  gRR(g, CW - PX - cw, PY, cw, 20, 10); g.fillStyle = light ? 'rgba(0,0,0,0.055)' : 'rgba(0,0,0,0.28)'; g.fill();
  gRR(g, CW - PX - cw + 0.375, PY + 0.375, cw - 0.75, 19.25, 9.6); g.strokeStyle = hexA(fin[4], 0.48); g.lineWidth = 0.75; g.stroke();
  g.fillStyle = light ? ink : fin[2]; g.fillText(lv, CW - PX - cw + 8.5, PY + 10.5);
  // centre block
  const top = 69, mid = top + 26.6;
  const fg = g.createLinearGradient(PX, 0, PX + 22, 0); fg.addColorStop(0, fin[2]); fg.addColorStop(1, fin[3]);
  gRR(g, PX, top, 22, 2.5, 1.25); g.fillStyle = fg; g.fill();
  g.font = `900 22px ${F_SONG}`; g.fillStyle = ink; g.fillText(title, PX, top + 9.5 + 13.5);
  const tw = g.measureText(title).width;
  g.save(); g.translate(PX + tw + 7 + 9.5, top + 9.5 + 13); g.rotate((-4 * Math.PI) / 180);
  gRR(g, -9.5, -9.5, 19, 19, 3); g.fillStyle = 'rgba(190,48,37,0.92)'; g.fill();
  gRR(g, -8, -8, 16, 16, 2); g.strokeStyle = 'rgba(255,255,255,0.45)'; g.lineWidth = 0.6; g.stroke();
  g.fillStyle = rgba(0.99, 0.95, 0.9); g.font = `700 12px ${F_SONG}`; g.textAlign = 'center'; g.fillText(SEAL[L - 1], 0, 0.5); g.restore(); g.textAlign = 'left';
  g.fillStyle = muted; g.font = `500 12px ${F_SANS}`; g.fillText(`${edition} · ${REALM(L)}`, PX, top + 9.5 + 26.4 + 3 + 7.2);
  // pixel 小 C with halo (parallax only while hovering)
  const ps = 3.8, mw = 19 * ps, mh = 13 * ps, mx = CW - PX - mw, my = mid - mh / 2, hcx = mx + mw / 2, hcy = my + mh / 2;
  ell(g, hcx, hcy, 44, 44, radial(g, hcx, hcy, 2, 46, [[0, hexA(fin[2], light ? 0.2 : 0.26)], [1, hexA(fin[2], 0)]]));
  mascot(g, L, ps, mx + (hover ? nx * 4.5 : 0), my + (hover ? ny * 3 : 0));
  // bottom row
  g.fillStyle = muted; g.font = `600 11px ${F_MONO}`; g.letterSpacing = '1.3px'; g.fillText(serial, PX, CHt - PY - 6.5); g.letterSpacing = '0px';
  g.font = `500 11px ${F_SANS}`; g.textAlign = 'right'; g.fillText(holder, CW - PX, CHt - PY - 6.5); g.textAlign = 'left';
  // rim
  const lw = hover ? 1.3 : 0.95, bd = g.createLinearGradient(CW * (0.5 + nx * 0.5), 0, CW * (0.5 - nx * 0.5), CHt);
  bd.addColorStop(0, `rgba(255,255,255,${light ? 0.88 : hover ? 0.52 : 0.24})`); bd.addColorStop(0.5, hexA(fin[4], hover ? 0.65 : 0.34)); bd.addColorStop(1, `rgba(255,255,255,${light ? 0.3 : 0.08})`);
  gRR(g, lw / 2, lw / 2, CW - lw, CHt - lw, R - lw / 2); g.strokeStyle = bd; g.lineWidth = lw; g.stroke();
  g.restore();
}
