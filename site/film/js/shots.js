'use strict';
// ───────────────────────────────────────────────────────────────
// Storyboard · launch film (90 s of storyboard time, played back in 69 s via KNOTS). Each shot fills a frame description
// (camera, stage, modules, post) as a pure function of local time.
// HUD typography is drawn on a 2D layer composited after post.
// ───────────────────────────────────────────────────────────────
// Pacing: output time → storyboard time. Knots put every cut on a beat of the
// 120 BPM score (integer seconds); feature shots run 1.3–1.6× while the
// Guardian hero card (56–60 s) and the finale stay at 1×. Monotone cubic
// (Fritsch–Carlson) keeps speed ramps smooth inside a shot.
const KNOTS = [[0, 0], [3.5, 6.5], [9.5, 13], [15.5, 21], [22.5, 31], [29.5, 40], [35.5, 48], [41.5, 56], [46.5, 63], [51.5, 70], [55.5, 76.4], [59.5, 80.4], [62.5, 84], [70, 90]];
const DUR = KNOTS[KNOTS.length - 1][0];
const KM = (() => {
  const n = KNOTS.length, d = [], m = [];
  for (let i = 0; i < n - 1; i++) d[i] = (KNOTS[i + 1][1] - KNOTS[i][1]) / (KNOTS[i + 1][0] - KNOTS[i][0]);
  m[0] = d[0] * 0.55; m[n - 1] = d[n - 2]; // ease into the opening instead of starting at full speed
  for (let i = 1; i < n - 1; i++) m[i] = (d[i - 1] + d[i]) / 2;
  for (let i = 0; i < n - 1; i++) { const a = m[i] / d[i], b2 = m[i + 1] / d[i], q = a * a + b2 * b2; if (q > 9) { const k = 3 / Math.sqrt(q); m[i] = k * a * d[i]; m[i + 1] = k * b2 * d[i]; } }
  return m;
})();
function srcOf(T) {
  T = clamp(T, 0, DUR);
  let i = 0; while (i < KNOTS.length - 2 && T > KNOTS[i + 1][0]) i++;
  const [x0, y0] = KNOTS[i], [x1, y1] = KNOTS[i + 1], h = x1 - x0, u = (T - x0) / h, u2 = u * u, u3 = u2 * u;
  return (2 * u3 - 3 * u2 + 1) * y0 + (u3 - 2 * u2 + u) * h * KM[i] + (-2 * u3 + 3 * u2) * y1 + (u3 - u2) * h * KM[i + 1];
}
function outOf(src) { let lo = 0, hi = DUR; for (let k = 0; k < 40; k++) { const mid = (lo + hi) / 2; if (srcOf(mid) < src) lo = mid; else hi = mid; } return (lo + hi) / 2; }
const JADE = [0.22, 0.84, 0.6], SPARK = [0.85, 0.47, 0.34], GOLD = [0.98, 0.79, 0.42], RED = [1.0, 0.3, 0.32];
const CUTS = [ // [time, kind, width]
  [6.5, 'flash', 0.5], [13, 'dip', 0.28], [21, 'flash', 0.45], [31, 'dip', 0.2], [40, 'dip', 0.2],
  [48, 'dip', 0.2], [56, 'dip', 0.2], [63, 'dip', 0.2], [70, 'dip', 0.55], [84, 'dip', 0.5],
];

// ── HUD typography ─────────────────────────────────────────────
// Text is rasterized once into cached sprites and revealed with a mask wipe
// (no per-frame canvas blur → steady realtime playback). The HUD layer is only
// cleared / re-uploaded when something was drawn (HUD_DIRTY).
let HUD_DIRTY = false, HUD_HAD = false;
const NOHUD = new URLSearchParams(location.search).has('nohud');
const SPR = new Map();
function sprite(s, o) {
  const size = o.size ?? 64, w = o.w ?? 600, font = o.font ?? F_SANS, col = o.col ?? '#FFFFFF', ls = o.ls ?? 0, glw = o.glow || '';
  const key = `${s}|${size}|${w}|${font}|${col}|${ls}|${glw}`;
  let sp = SPR.get(key);
  if (sp) return sp;
  const m = mkCanvas(4, 4).getContext('2d'); m.font = `${w} ${size}px ${font}`; m.letterSpacing = `${ls}px`;
  const pad = glw ? 40 : 6, tw = Math.ceil(m.measureText(s).width), c = mkCanvas(tw + pad * 2, Math.ceil(size * 1.5) + pad * 2), g = c.getContext('2d');
  g.font = m.font; g.letterSpacing = `${ls}px`; g.textBaseline = 'alphabetic'; g.fillStyle = col;
  if (glw) { g.shadowColor = glw; g.shadowBlur = 30; }
  g.fillText(s, pad, pad + size * 1.12);
  sp = { c, tw, pad, base: pad + size * 1.12 };
  SPR.set(key, sp);
  return sp;
}
function txt(s, x, y, o = {}) {
  const a = o.a ?? 1; if (a <= 0.003) return;
  const sp = sprite(s, o), align = o.align ?? 'left', wipe = clamp(o.wipe ?? 1);
  if (wipe <= 0.001) return;
  const left = align === 'center' ? x - sp.tw / 2 : align === 'right' ? x - sp.tw : x;
  // wipe: left-aligned grows rightwards, centered grows from the middle
  let sx = 0, sw = sp.c.width;
  if (wipe < 1) { sw = sp.pad * 2 + sp.tw * wipe; if (align === 'center') sx = (sp.c.width - sw) / 2; else if (align === 'right') sx = sp.c.width - sw; }
  hud.globalAlpha = a;
  hud.drawImage(sp.c, sx, 0, sw, sp.c.height, left - sp.pad + sx, y - sp.base, sw, sp.c.height);
  hud.globalAlpha = 1; HUD_DIRTY = true;
}
// Staggered reveal: rise + mask wipe; exits fade and drift up slightly
function reveal(lt, a, b, i = 0) {
  const k = E.o3(clamp((lt - a - i * 0.1) / 0.8)), out = 1 - seg(lt, b - 0.4, b, E.io);
  return { a: Math.min(clamp(k * 1.4), out), dy: (1 - k) * 22 - (1 - out) * 10, wipe: E.io(clamp((lt - a - i * 0.1) / 0.7)), blur: 0, ls: 0 };
}
const SCRIM = new Map();
function scrim(a, align, y) {
  if (a <= 0.01) return;
  const key = align === 'center' ? 'c' : `l${y}`;
  let c = SCRIM.get(key);
  if (!c) {
    c = mkCanvas(W, H); const g = c.getContext('2d');
    const gr = align === 'center' ? g.createLinearGradient(0, H, 0, H * 0.5) : g.createRadialGradient(380, y + 20, 40, 380, y + 20, 820);
    gr.addColorStop(0, 'rgba(0,0,0,0.66)'); gr.addColorStop(1, 'rgba(0,0,0,0)'); g.fillStyle = gr; g.fillRect(0, 0, W, H);
    SCRIM.set(key, c);
  }
  hud.globalAlpha = a; hud.drawImage(c, 0, 0); hud.globalAlpha = 1; HUD_DIRTY = true;
}
function caption(lt, a, b, { k, title, body = [], x = 140, y = 820, align = 'left', size = 68, dark = true }) {
  let i = 0;
  if (dark) scrim(win(lt, a, b, 0.6, 0.5), align, y);
  if (k) { const r = reveal(lt, a, b, i++); txt(k, x, y - size - 30 + r.dy, { size: 24, w: 600, font: F_MONO, col: '#38D59A', ls: 6, a: r.a, wipe: r.wipe, align }); }
  const r1 = reveal(lt, a, b, i++); txt(title, x, y + r1.dy, { size, w: 650, a: r1.a, wipe: r1.wipe, align });
  body.forEach((line, j) => { const r = reveal(lt, a, b, i + j); txt(line, x, y + 62 + j * 46 + r.dy, { size: 30, w: 400, col: '#AEB8BF', a: r.a * 0.95, wipe: r.wipe, align }); });
}
function chrome(t, chapter) {
  const a = 0.55 * win(t, 13.4, 83.6, 0.6, 0.6);
  txt('CLAUDE SHIELD  1.0', 140, 92, { size: 20, w: 600, font: F_MONO, ls: 5, col: '#DDE3E6', a });
  if (chapter) txt(chapter, W - 140, 92, { size: 20, w: 600, font: F_MONO, ls: 5, col: '#DDE3E6', a, align: 'right' });
}
const PILL = new Map();
function pill(s, x, y, tone, a) {
  if (a <= 0.003) return;
  let c = PILL.get(s + tone);
  if (!c) {
    const m = mkCanvas(4, 4).getContext('2d'); m.font = `600 26px ${F_SANS}`;
    const w = Math.ceil(m.measureText(s).width) + 76; c = mkCanvas(w + 4, 56); const g = c.getContext('2d');
    g.beginPath(); g.roundRect(2, 2, w, 52, 26); g.fillStyle = 'rgba(10,14,18,0.72)'; g.fill(); g.strokeStyle = tone + '99'; g.lineWidth = 2; g.stroke();
    g.fillStyle = tone; g.beginPath(); g.arc(32, 28, 6, 0, 7); g.fill(); g.font = m.font; g.fillText(s, 50, 37);
    PILL.set(s + tone, c);
  }
  hud.globalAlpha = a; hud.drawImage(c, x - c.width / 2, y - 28); hud.globalAlpha = 1; HUD_DIRTY = true;
}

// ── shared stage helpers ───────────────────────────────────────
const panel = (F, tx, x, y, z, w, o = {}) => put(F, { tex: TX[tx], pos: [x, y, z], w, h: w / TX[tx].asp, r: o.r ?? w * 0.025, refl: true, ...o });
const glow = (F, x, y, z, s, col, emis = 1, a = 1) => put(F, { mode: 1, bill: true, pos: [x, y, z], w: s, h: s, col, emis, a });
const stage = (F, glowCol = [0.06, 0.12, 0.11], pool = 7) => { F.floor.a = 1; F.floor.col = glowCol.map((c) => c * 4); F.floor.pool = [0, 0, pool]; F.bg.glow = glowCol; };

const SHOTS_LIST = [
  // 1 · Overture — a single line of light opens the dark
  { a: 0, b: 6.5, run(F, l) {
    F.cam = { eye: [0, 1.7, 9 - l * 0.32], tgt: [0, 1.7, 0], fov: 30 };
    stage(F, [0.02, 0.05, 0.045], 4); F.floor.a = 0.9; F.bg.fog = 0.3; F.dust.a = 0.5;
    // ignition: a single point of warm light, then it stretches into layered lines (jade core, ember halo, hairline echoes)
    const ign = seg(l, 0.0, 1.1, E.o3), grow = seg(l, 0.7, 4.6, E.cine), open = seg(l, 5.3, 6.5, E.i3);
    put(F, { mode: 3, pos: [0, 1.7, 0], w: lerp(0.3, 15, grow), h: lerp(0.09, 1.4, open), col: [0.6, 1, 0.88], emis: 2.6 * ign + open * 6 });
    [[0.34, 0.55, 0.9], [-0.3, 0.45, 1.3], [0.7, 0.28, 1.7], [-0.62, 0.22, 2.1]].forEach(([dy, e, d]) => {
      const k = seg(l, d, d + 2.2, E.cine);
      put(F, { mode: 3, pos: [0, 1.7 + dy * (1 - open * 0.6), -0.05], w: lerp(0.2, 11, k), h: 0.035, col: [0.55, 0.95, 0.85], emis: e * seg(l, d, d + 0.8) * (1 - open) });
    });
    glow(F, 0, 1.7, 0.05, lerp(0.8, 4, grow) + open * 5, JADE, 0.9 * ign + open * 1.6);
    glow(F, 0, 1.7, -0.6, lerp(1.5, 7, grow), SPARK, 0.32 * seg(l, 0.9, 3.2) * (1 - open));
    put(F, { mode: 5, pos: [0, 1.7, -0.2], w: lerp(0.6, 6, open), h: lerp(0.6, 6, open), col: [0.85, 0.65, 0.5], emis: 0.6, a: open * (1 - seg(l, 6.1, 6.5)) * 0.7 });
    F.post.streak = 0.9; F.post.flash = Math.pow(open, 3) * 0.7; F.post.ca = 0.9; F.post.vig = 1.0;
    const r = reveal(l, 1.6, 5.6);
    txt('每一次连接，都值得被认真对待。', W / 2, 640 + r.dy, { size: 52, w: 300, ls: 10, align: 'center', a: r.a, wipe: r.wipe, col: '#E9EEEC' });
  } },
  // 2 · Emblem — top-down crane into a front hero
  { a: 6.5, b: 13, run(F, l) {
    const tg = [0, 1.85, 0], k = seg(l, 0, 4.4, E.cine);
    F.cam = { eye: orbit(tg, lerp(12, 8.2, k) - seg(l, 4.4, 6.5, E.lin) * 0.7, lerp(-35, 0, k), lerp(86, 4, k)), tgt: tg, fov: 30 };
    stage(F, [0.09, 0.08, 0.06], 5); F.bg.beam = 0.9 * seg(l, 1.5, 4); F.bg.beamX = 0.5; F.bg.glowP = [0.5, 0.62];
    glow(F, 0, 2.4, -1.6, 8, [0.85, 0.55, 0.38], 0.55 * seg(l, 0.6, 3));
    put(F, { mode: 5, pos: [0, 2.4, -0.3], w: lerp(2.0, 3.1, seg(l, 1.6, 6.5, E.o3)), h: lerp(2.0, 3.1, seg(l, 1.6, 6.5, E.o3)), col: [1, 0.75, 0.55], emis: 1.4, a: win(l, 1.6, 6.5, 0.6, 1) });
    panel(F, 'icon', 0, 2.4, 0, 1.8, { r: 0.4, rim: 0.4, rimC: [0.8, 0.74, 0.68], col: [0.84, 0.84, 0.84], sweep: lerp(-0.5, 1.8, seg(l, 2.2, 4.4, E.io)), sweepW: 0.24, sweepC: [0.42, 0.38, 0.34] });
    F.post.flash = 0.85 * Math.pow(1 - seg(l, 0, 0.55, E.o3), 2); F.post.streakC = [1, 0.7, 0.5];
    caption(l, 3.4, 6.5, { title: 'Claude Shield', body: [], x: W / 2, y: 880, align: 'center', size: 112 });
    const r = reveal(l, 3.8, 6.5); txt('1.0  ·  正式发布', W / 2, 940 + r.dy, { size: 28, w: 600, font: F_MONO, ls: 12, col: '#38D59A', align: 'center', a: r.a, wipe: r.wipe });
    const r2 = reveal(l, 4.1, 6.5); txt('macOS 原生 Claude 网络安全套件', W / 2, 990 + r2.dy, { size: 26, w: 400, ls: 4, col: '#AEB8BF', align: 'center', a: r2.a, wipe: r2.wipe });
  } },
  // 3 · Problem — lateral truck past the leaks nobody sees
  { a: 13, b: 21, run(F, l) {
    const x = lerp(-7, 15, E.io3(l / 8) * 0.8 + (l / 8) * 0.2);
    F.cam = { eye: [x, 2.0, 6.6], tgt: [x + 2.6, 2.1, 0], fov: 34, roll: Math.sin(l * 0.7) * 0.012 };
    stage(F, [0.16, 0.025, 0.03], 9); F.bg.a = [0.03, 0.008, 0.01]; F.bg.glowP = [0.55, 0.45]; F.bg.fog = 0.9; F.floor.pool = [x + 3, 0, 9];
    F.dust.col = [1, 0.6, 0.6];
    const P = [[-4, 3.2, -2.4], [-0.6, 2.3, 1.2], [2.6, 3.6, -1.4], [5.8, 2.5, 0.6], [9, 3.4, -2.6], [12, 2.2, 1.4], [15.2, 3.1, -1.0]];
    const cut = seg(l, 6.4, 7.2, E.i3);
    P.forEach((p, i) => {
      const flick = 0.85 + 0.15 * Math.sin(l * 9 + i * 2.1);
      const k = `p${i + 1}`, h = 0.46;
      put(F, { tex: TX[k], pos: [p[0], p[1] + Math.sin(l * 0.9 + i) * 0.06, p[2]], rot: [0, -0.35, 0], w: h * TX[k].asp, h, r: h / 2, refl: true, a: (1 - cut) * flick, rim: 0.6, rimC: [1.4, 0.3, 0.3] });
      glow(F, p[0] - h * TX[k].asp * 0.42, p[1], p[2] + 0.05, 0.6, RED, 0.6 * (1 - cut));
    });
    put(F, { mode: 3, pos: [x + 2.6, 1.8, 0], rot: [0, 0, Math.PI / 2], w: 7 * cut, h: 0.5, col: [0.6, 1, 0.85], emis: 4 * win(l, 6.4, 8, 0.3, 0.6) });
    F.post.flash = 0.3 * win(l, 6.6, 7.6, 0.2, 0.8);
    chrome(13 + l);
    caption(l, 0.6, 7.7, { k: 'THE PROBLEM', title: '风险，往往藏在细节里。', body: [], y: 850 });
    const r = reveal(l, 1.5, 7.7); txt('看不见的地方，Shield 替你守着。', 140, 940 + r.dy, { size: 52, w: 600, col: '#7FE6B9', a: r.a, wipe: r.wipe });
  } },
  // 4 · Product reveal — low orbit, push into the menu bar radar
  { a: 21, b: 31, run(F, l) {
    const k1 = seg(l, 0, 5.6, E.cine), k2 = seg(l, 5.6, 7.1, E.xio);
    const tg = V.mix([-1.3, 2.0, 0], [2.0, 2.45, 1.8], k2);
    F.cam = { eye: orbit(tg, lerp(lerp(11, 9.8, k1), 7.4, k2), lerp(-40, 6, k1) + lerp(0, -16, k2) - seg(l, 7.1, 10, E.lin) * 6, lerp(1.5, 9, k1) - 4 * k2), tgt: tg, fov: 32 };
    stage(F, [0.05, 0.11, 0.1], 8); F.bg.beam = 0.45; F.bg.beamX = 0.42;
    F.post.focus = Math.hypot(...V.sub(F.cam.eye, tg)); F.post.dof = 0.16;
    F.post.flash = 0.6 * Math.pow(1 - seg(l, 0, 0.6), 2);
    glow(F, 0, 3, -3, 14, [0.1, 0.3, 0.26], 0.5);
    panel(F, 'events', -4.7, 2.1, -2.6, 4.4, { rot: [0, 0.48, 0], a: seg(l, 1.2, 2.4), col: [0.9, 0.9, 0.9] });
    panel(F, 'radar', 0.2, 2.75, 0, 5.4, { rot: [0, -0.1, 0], r: 0.14, rim: 0.25, rimC: [1, 1.2, 1.1], col: [0.93, 0.93, 0.93], sweep: lerp(-0.4, 1.8, seg(l, 1.0, 2.8)), sweepW: 0.1 });
    panel(F, 'menubar', 3.3, 2.45 + Math.sin(l * 0.8) * 0.05, 1.8, 2.15, { rot: [0, -0.32, 0], r: 0.11, rim: 0.4, rimC: [1, 1.2, 1.1], a: seg(l, 0.6, 1.8), col: [0.95, 0.95, 0.95], sweep: lerp(-0.4, 1.8, seg(l, 6.4, 7.8)), zb: -1 });
    chrome(21 + l, '01 / 07');
    caption(l, 0.9, 5.4, { k: '01 · STUDIO CONSOLE', title: '原生控制台，实时雷达', body: ['单进程 Rust 内核  ·  常驻内存 < 20MB  ·  菜单栏 < 5ms 瞬开'] });
    caption(l, 6.2, 9.8, { k: '01 · MENU BAR RADAR', title: '每一条防线，一眼看清', body: ['双通道出口监控  ·  Claude API 真实延迟  ·  8 项防线矩阵'] });
  } },
  // 5 · 0 ms fail-closed gate — top-down, swing to side at the trip
  { a: 31, b: 40, run(F, l) {
    const sw = seg(l, 3.4, 4.5, E.xio), tg = [lerp(-0.6, -1.0, sw), lerp(0.4, 1.15, sw), lerp(-0.9, 0, sw)];
    F.cam = { eye: orbit(tg, lerp(11.5, 9.4, sw), lerp(0 + l * 2.5, -30, sw) + seg(l, 4.5, 9, E.lin) * 14, lerp(84, 21, sw)), tgt: tg, fov: 34 };
    stage(F, [0.05, 0.12, 0.11], 7);
    const trip = l >= 4.6 && l < 7.2, tripK = win(l, 4.6, 7.2, 0.05, 0.4), col = trip ? RED : JADE;
    const flat = [-Math.PI / 2, 0, 0];
    put(F, { mode: 3, pos: [0, 0.02, 0], rot: flat, w: 12, h: 0.5, col: trip ? [0.9, 0.2, 0.2] : [0.3, 0.9, 0.7], emis: 0.8 });
    put(F, { tex: TX.nClaude, pos: [-5.2, 0.03, 0], rot: flat, w: 3.3, h: 3.3 / TX.nClaude.asp, r: 0.17 });
    put(F, { tex: TX.nExit, pos: [5.2, 0.03, 0], rot: flat, w: 3.3, h: 3.3 / TX.nExit.asp, r: 0.17, a: 1 - tripK * 0.6 });
    put(F, { tex: trip ? TX.nGateX : TX.nGate, pos: [0, 0.03, -2.0], rot: flat, w: 3.3, h: 3.3 / TX.nGate.asp, r: 0.17 });
    put(F, { mode: 2, pos: [0, 0.9, 0], rot: [0, Math.PI / 2, 0], w: 2.6, h: 1.8, r: 0.06, col, emis: 0.5 + tripK * 1.6, a: 0.32 + tripK * 0.4, rim: 2, rimC: col.map((c) => c * 2.2), refl: true });
    glow(F, 0, 0.9, 0, 2.2 + tripK * 1.6, col, 0.45 + tripK * 0.7);
    for (let i = 0; i < 34; i++) {
      const lane = ((i % 3) - 1) * 0.36, ph = (l * 2.4 + i * 0.2) % 7.2;
      let x = -3.5 + ph, a = 1, c = JADE;
      if (l >= 4.6 && l < 7.6) {
        const at = -3.5 + ((4.6 * 2.4 + i * 0.2) % 7.2);
        if (at < 0) { x = Math.min(at + (l - 4.6) * 2.4, -0.18); c = RED; a = 1 - seg(l, 4.9 + (i % 5) * 0.08, 5.6 + (i % 5) * 0.1); }
        else { x = at + (l - 4.6) * 2.4; a = 1 - seg(l, 4.6, 4.9); }
      }
      glow(F, x, 0.3 + Math.sin(i) * 0.05, lane, 0.34, c, 1.8, a * sstep01(x, -3.5, -3.0) * (1 - sstep01(x, 3.0, 3.5)));
    }
    put(F, { tex: TX.w0ms, pos: [-1.5, 2.2, -2.6], w: 3.6 * E.back(seg(l, 4.65, 5.1)), h: 3.6 * E.back(seg(l, 4.65, 5.1)) / TX.w0ms.asp, a: tripK, emis: 1.25, refl: true });
    put(F, { tex: TX.wRST, pos: [-1.5, 1.4, -2.6], w: 2.0, h: 2.4 / TX.wRST.asp, a: win(l, 5.0, 7.2, 0.2, 0.4), emis: 1.5, refl: true });
    F.post.flash = 0.35 * Math.pow(1 - seg(l, 4.6, 5.1), 2) * (l >= 4.6 ? 1 : 0);
    chrome(31 + l, '02 / 07');
    caption(l, 0.6, 8.7, { k: '02 · FAIL-CLOSED', title: '0ms 断线保护', body: ['出口一旦漂移，闸门在本地立即关闭，所有连接同时收到 TCP RST。'] });
    const r = reveal(l, 5.4, 8.7); txt('未核验的出口，永不放行。', 140, 958 + r.dy, { size: 30, w: 600, col: '#FFFFFF', a: r.a, wipe: r.wipe });
    const st = l < 4.6 ? ['出口 203.0.113.42 · 三点核验通过', '#38D59A'] : l < 7.2 ? ['检测到出口漂移 · 已断流', '#FF5A5F'] : ['重新核验通过 · 已恢复放行', '#38D59A'];
    pill(st[0], W / 2, 150, st[1], win(l, 0.4, 8.7));
  } },
  // 6 · Kernel pf — exploded layer stack, orbit flow
  { a: 40, b: 48, run(F, l) {
    const tg = [-1.7, 2.0, 0], ex = seg(l, 0.2, 3.6, E.cine), gap = lerp(0.5, 1.05, ex);
    F.cam = { eye: orbit(tg, lerp(11.5, 10, ex), lerp(-48, 42, seg(l, 0, 8, E.io)), lerp(36, 24, seg(l, 0, 8, E.io))), tgt: tg, fov: 33 };
    stage(F, [0.06, 0.1, 0.12], 8);
    const ys = [0.45, 0.45 + gap, 0.45 + gap * 2, 0.45 + gap * 3], keys = ['L4', 'L3', 'L2', 'L1'];
    keys.forEach((k, i) => put(F, { tex: TX[k], pos: [0, ys[i], 0], rot: [-Math.PI / 2, 0, 0], w: 6.2, h: 6.2 / TX[k].asp, r: 0.2, rim: i === 1 ? 0.8 : 0.25, rimC: i === 1 ? [1.6, 1.0, 0.3] : [0.4, 1.1, 0.9], a: seg(l, i * 0.15, 0.6 + i * 0.15) }));
    for (let i = 0; i < 14; i++) {
      const ph = ((l * 0.55 + i / 14) % 1), y = lerp(ys[3] + 0.6, ys[0] - 0.1, ph), x = (hash(i * 3.1) - 0.5) * 3.6, z = (hash(i * 7.7) - 0.5) * 0.9;
      glow(F, x, y, z, 0.28, JADE, 1.6, sstep01(ph, 0, 0.08) * (1 - sstep01(ph, 0.92, 1)));
    }
    for (let i = 0; i < 9; i++) {
      const ph = ((l * 0.5 + i / 9 + 0.05) % 1), y = lerp(ys[3] + 0.5, ys[1] + 0.05, Math.min(ph / 0.7, 1)), x = (hash(i * 5.3 + 2) - 0.5) * 4.4, z = (hash(i * 9.1) - 0.5) * 1;
      const hit = sstep01(ph, 0.68, 0.72), gone = sstep01(ph, 0.72, 0.95);
      glow(F, x, y, z, 0.24 + hit * 0.6 * (1 - gone), RED, 1.5 + hit * 1.2, sstep01(ph, 0, 0.08) * (1 - gone));
    }
    chrome(40 + l, '03 / 07');
    caption(l, 0.8, 7.7, { k: '03 · KERNEL PF', title: '内核级 pf 防泄露', body: ['IPv6 · QUIC · WebRTC 在 utun 放行之前即被阻断', 'root 独立 helper  ·  开机自动恢复  ·  一键完整还原'] });
  } },
  // 7 · Purity & one risk scale — lateral dolly across floating modules
  { a: 48, b: 56, run(F, l) {
    const k = seg(l, 0, 8, E.io), tg = [lerp(3.4, -0.2, k), 2.2, 0.4];
    F.cam = { eye: V.add(tg, [lerp(2.2, -1.4, k), 0.5, 8.8]), tgt: tg, fov: 33 };
    stage(F, [0.05, 0.12, 0.09], 8); F.post.focus = 8.6; F.post.dof = 0.12;
    panel(F, 'purity', -1.5, 2.45, -0.8, 4.3, { rot: [0, 0.22, 0], r: 0.16, rim: 0.3, sweep: lerp(-0.4, 1.8, seg(l, 0.6, 2.4)) });
    const v = 100 * E.o3(seg(l, 0.9, 3.2, E.lin));
    put(F, { tex: drawRing(v), pos: [2.6, 3.2, 1.3], w: 1.8, h: 1.8, refl: true, a: seg(l, 0.4, 1.2), emis: 1.15 });
    glow(F, 2.6, 3.2, 1.2, 3.0, JADE, 0.35 * seg(l, 2.6, 3.4));
    panel(F, 'phone', 6.6, 2.4, -2.4, 3.0, { rot: [0, -0.5, 0], r: 0.1, a: seg(l, 3.8, 4.8), col: [0.92, 0.92, 0.92] });
    ['rS', 'rA', 'rB', 'rC', 'rF'].forEach((key, i) => {
      const s = seg(l, 3.0 + i * 0.12, 3.6 + i * 0.12, E.back);
      put(F, { tex: TX[key], pos: [0.3 + i * 1.18, 1.3 + (1 - s) * -0.4, 2.3], rot: [0, -0.12, 0], w: 1.05, h: 1.05 / TX[key].asp, r: 0.12, a: clamp(s) * (i === 0 ? 1 : 0.6), rim: i === 0 ? 1 : 0, rimC: [0.4, 1.6, 1.1], refl: true });
    });
    chrome(48 + l, '04 / 07');
    caption(l, 0.8, 7.7, { k: '04 · PURITY & RISK', title: '多源纯净度，一把风险标尺', body: ['4 源风控加权融合  ·  双通道 DNS 零泄露  ·  电脑与手机共用 S–F 等级', '测不出来的项目，绝不算通过。'] });
  } },
  // 8 · Aegis — low angle, feature carousel orbiting the engine
  { a: 56, b: 63, run(F, l) {
    const tg = [0, 2.2, 0];
    F.cam = { eye: orbit(tg, lerp(9.8, 8.6, seg(l, 0, 7, E.o3)), lerp(24, -18, seg(l, 0, 7, E.io)), lerp(-5, 6, seg(l, 0, 7, E.io))), tgt: [0, 2.4, 0], fov: 34 };
    stage(F, [0.05, 0.09, 0.14], 6); F.bg.beam = 0.6; F.bg.glowP = [0.5, 0.6];
    glow(F, 0, 2.3, -1.4, 8, [0.3, 0.55, 0.95], 0.5);
    put(F, { mode: 5, pos: [0, 2.2, -0.2], w: 3.6, h: 3.6, col: [0.6, 0.8, 1], emis: 1, a: 0.8 });
    panel(F, 'aegis', 0, 2.2, 0, 2.3, { r: 0.5, rim: 0.5, rimC: [0.9, 1.1, 1.4], sweep: lerp(-0.4, 1.8, seg(l, 1.0, 2.6)) });
    for (let i = 0; i < 6; i++) {
      const ang = (i / 6) * Math.PI * 2 + l * 0.32, x = Math.sin(ang) * 3.3, z = Math.cos(ang) * 3.3, k = `a${i + 1}`, h = 0.32;
      const front = sstep01(z, -3, 2);
      put(F, { tex: TX[k], bill: true, pos: [x, 2.2 + (i % 2 ? 0.95 : -0.75) + Math.sin(l + i) * 0.08, z], w: h * TX[k].asp, h, r: h / 2, a: (0.25 + 0.75 * front) * seg(l, 0.6 + i * 0.1, 1.4 + i * 0.1), rim: 0.4, rimC: [0.3, 1.2, 0.9] });
    }
    chrome(56 + l, '05 / 07');
    caption(l, 0.8, 6.7, { k: '05 · AEGIS BROWSER', title: 'Aegis 专属浏览器', body: ['原生 WebKit  ·  每个身份一个独立容器  ·  绝不回落直连'] });
  } },
  // 9 · Identity spaces — horizontal truck + atomic switch beam
  { a: 63, b: 70, run(F, l) {
    const k = seg(l, 0, 7, E.io), tg = [lerp(-2.8, 2.2, k), 2.15, 0];
    F.cam = { eye: V.add(tg, [lerp(1.6, -1.6, k), 0.55, 7.8]), tgt: tg, fov: 34 };
    stage(F, [0.05, 0.1, 0.1], 9);
    const sw = seg(l, 3.4, 5.2, E.io3);
    ['sp1', 'sp2', 'sp3', 'sp4'].forEach((key, i) => {
      const x = -4.2 + i * 2.8, active = i === 0 ? 1 - sw : i === 1 ? sw : 0;
      panel(F, key, x, 2.55 + Math.sin(l * 0.7 + i) * 0.04, 0, 1.9, { rot: [0, -x * 0.035, 0], r: 0.16, a: seg(l, i * 0.15, 0.7 + i * 0.15) * (0.55 + 0.45 * active), rim: 0.15 + active * 1.2, rimC: [0.4, 1.5, 1.1] });
    });
    const bx = lerp(-4.2, -1.4, sw);
    glow(F, bx, 2.55, 0.4, 0.9, JADE, 1.5 * win(l, 3.4, 5.4, 0.2, 0.3));
    put(F, { mode: 3, pos: [(bx - 4.2) / 2, 2.55, 0.35], w: Math.abs(bx + 4.2) + 0.01, h: 0.5, col: JADE, emis: 2 * win(l, 3.4, 5.6, 0.2, 0.4) });
    chrome(63 + l, '06 / 07');
    caption(l, 0.6, 6.7, { k: '06 · IDENTITY SPACES', title: '多账号身份空间', body: ['独立出口  ·  独立数据目录  ·  原子切换，失败自动回滚'] });
    const steps = ['暂停闸门', '关闭旧空间', '切换节点', '三点核验', '放行'];
    hud.save(); hud.font = `600 26px ${F_SANS}`;
    let x = W / 2 - 430;
    steps.forEach((s, i) => {
      const on = seg(l, 3.4 + i * 0.36, 3.6 + i * 0.36), a = win(l, 3.2, 6.7, 0.3, 0.4);
      txt(s, x, 150, { size: 26, w: 600, col: on > 0.5 ? '#38D59A' : '#7B868E', a, glow: on > 0.5 ? 'rgba(56,213,154,0.6)' : null });
      x += hud.measureText(s).width + 26;
      if (i < steps.length - 1) { txt('→', x, 150, { size: 26, col: '#55606A', a }); x += 52; }
    });
    hud.restore();
  } },
  // 10 · Guardian Pass — 三境九品: emergence, carousel, slow hero, merits
  { a: 70, b: 84, run(F, l) {
    stage(F, [0.08, 0.07, 0.05], 8); F.dust.col = [1, 0.9, 0.7]; F.dust.a = 0.8; F.post.streakC = [1, 0.8, 0.5];
    const tg = [0, 2.2, 0], ringK = seg(l, 2.4, 3.6, E.o3), heroK = seg(l, 6.4, 7.8, E.io3), back = seg(l, 10.4, 11.6, E.io3);
    // camera: still close → rising orbit over the ring → slow close-up → pull back
    const eA = [0, 2.2, 6.4 - l * 0.12];
    const eB = orbit(tg, 16.5, 10 + l * 6, lerp(10, 44, seg(l, 2.4, 6.4, E.io)));
    const eC = [1.5 + Math.sin(l * 0.3) * 0.1, 2.35, lerp(9.2, 8.5, seg(l, 7, 10.4, E.lin))];
    const eD = [0, 2.5, lerp(8.5, 9.8, back)];
    let eye = V.mix(eA, eB, seg(l, 2.2, 3.4, E.io3)); eye = V.mix(eye, eC, heroK); if (l > 10.4) eye = V.mix(eC, eD, back);
    const tgt = V.mix(V.mix([0, 2.2, 0], tg, ringK), [1.5, 2.35, 2.4], heroK);
    F.cam = { eye, tgt: l > 10.4 ? V.mix(tgt, [0, 2.35, 2.4], back) : tgt, fov: 31 };
    F.bg.beam = 0.5; F.bg.glow = [0.1, 0.08, 0.05];
    for (let L = 1; L <= 9; L++) {
      const i = L - 1, ang = (i / 9) * Math.PI * 2 + l * 0.1;
      const rad = 4.6 * E.back(clamp((l - 2.6 - i * 0.09) / 0.8));
      let pos = [Math.sin(ang) * rad, 2.2 + Math.sin(l * 0.8 + i) * 0.05, Math.cos(ang) * rad - (L === 9 ? 0 : heroK * 7)], rot = [0, ang, 0], a = seg(l, 2.6 + i * 0.09, 2.9 + i * 0.09), w = 2.6;
      if (L === 1 && l < 3.2) { pos = [0, 2.2, lerp(-12, 0, seg(l, 0, 2.4, E.cine))]; rot = [0.08, lerp(-1.1, -0.2, seg(l, 0, 2.6, E.o3)), 0]; a = seg(l, 0, 0.8); }
      if (L === 9) {
        const hk = heroK;
        pos = V.mix(pos, [0, 2.35, 2.4], hk); rot = [lerp(0, 0.05 * Math.sin(l * 0.6), hk), lerp(ang, -0.32 + 0.64 * seg(l, 7, 13.8, E.io), hk), 0]; w = lerp(2.6, 2.7, hk);
      } else a *= 1 - heroK;
      const sweep = L === 9 ? lerp(-0.5, 1.9, seg(l, 8.0, 9.6, E.io)) + (l > 9.8 ? lerp(-0.5, 1.9, seg(l, 11.6, 13, E.io)) + 0.5 : 0) : L === 1 && l < 3 ? lerp(-0.5, 1.9, seg(l, 0.8, 2.4)) : -9;
      put(F, { tex: TX['card' + L], pos, rot, w, h: w * 0.625, r: w * 0.057, refl: true, a, back: true, rim: L === 9 ? 0.5 * heroK : 0.12, rimC: [1.5, 1.2, 0.6], sweep, sweepW: 0.1, sweepC: L === 5 ? [0.9, 1.2, 1.8] : FINISH[L][1] ? [0.9, 0.8, 0.55] : [1.8, 1.5, 0.9] });
    }
    glow(F, 0, 2.35, 1.9, 6, GOLD, 0.35 * heroK);
    for (let i = 0; i < 6; i++) {
      const s = E.back(seg(l, 10.8 + i * 0.12, 11.5 + i * 0.12)), k = `m${i + 1}`, h = 0.3, side = i < 3 ? -1 : 1, cw = h * TX[k].asp;
      put(F, { tex: TX[k], bill: true, pos: [side * (1.55 + cw / 2), 3.05 - (i % 3) * 0.62, 2.6], w: h * TX[k].asp * clamp(s, 0, 1.2), h: h * clamp(s, 0, 1.2), r: h / 2, a: clamp(s) * (1 - seg(l, 13.4, 14)), rim: 0.4, rimC: [1.5, 1.2, 0.5] });
    }
    chrome(70 + l, '07 / 07');
    const rA = reveal(l, 0.5, 2.6);
    txt('07 · GUARDIAN PASS', W / 2, 870 + rA.dy, { size: 24, w: 600, font: F_MONO, col: '#F2C46D', ls: 8, a: rA.a, wipe: rA.wipe, align: 'center' });
    txt('守护者通行证', W / 2, 950 + rA.dy, { size: 72, w: 650, font: F_SONG, ls: 10, a: rA.a, wipe: rA.wipe, align: 'center' });
    caption(l, 3.0, 6.4, { title: '三境九品，宋韵卡册', body: [], x: W / 2, y: 900, align: 'center', size: 64 });
    ['初境 · 守一隅', '中境 · 御八方', '上境 · 镇山河'].forEach((s, i) => {
      const r = reveal(l, 3.3 + i * 0.5, 6.4); txt(s, W / 2 + (i - 1) * 300, 970 + r.dy, { size: 28, w: 500, font: F_SONG, col: ['#E8D9B8', '#A8D4CE', '#F2C46D'][i], a: r.a, wipe: r.wipe, align: 'center' });
    });
    caption(l, 7.6, 10.4, { k: 'LV.9 · 瑞鹤祥云', title: '每张通行证，', body: [], x: 1080, y: 470, size: 60, dark: false });
    const r9 = reveal(l, 7.8, 10.4); txt('都有独一无二的编号。', 1080, 545 + r9.dy, { size: 60, w: 650, a: r9.a, wipe: r9.wipe });
    const rB = reveal(l, 8.0, 10.4); txt('序号按下载顺序铸造，领取后永久不变。', 1080, 615 + rB.dy, { size: 30, w: 400, col: '#AEB8BF', a: rB.a, wipe: rB.wipe });
    const rN = reveal(l, 8.3, 10.4); txt('NO.0001', 1080, 760 + rN.dy, { size: 88, w: 600, font: F_MONO, ls: 14, col: '#F2C46D', a: rN.a, wipe: rN.wipe, glow: 'rgba(242,196,109,0.55)' });
    caption(l, 11.0, 13.8, { k: 'MERITS · 守护功业', title: '守护越久，晋升越高', body: ['每一次自动保护都会化为战力  ·  6 项守护功业  ·  记录只存本机'], x: W / 2, y: 900, align: 'center', size: 60 });
  } },
  // 11 · Finale — quiet, premium end card: icon rises into soft light, wordmark wipes in
  { a: 84, b: 90, run(F, l) {
    const k = seg(l, 0, 6, E.cine), rise = seg(l, 0.1, 1.9, E.cine);
    F.cam = { eye: [Math.sin(l * 0.18) * 0.22, lerp(2.85, 2.4, k), lerp(9.6, 8.0, k)], tgt: [0, 1.95, 0], fov: 28 };
    stage(F, [0.06, 0.05, 0.04], 4.5);
    F.bg.a = [0.012, 0.012, 0.014]; F.bg.b = [0, 0, 0]; F.bg.beam = 0.32 * seg(l, 0.4, 2.6); F.bg.glowP = [0.5, 0.72]; F.bg.fog = 0.2;
    F.dust.a = 0.3; F.dust.col = [1, 0.92, 0.8];
    glow(F, 0, 2.5, -1.4, 5.5, [0.9, 0.62, 0.42], 0.3 * rise);
    panel(F, 'icon', 0, lerp(2.28, 2.5, rise), 0, 1.3, { r: 0.29, a: rise, rim: 0.25, rimC: [1.1, 1.0, 0.9], sweep: lerp(-0.4, 1.8, seg(l, 1.8, 3.2, E.io)), sweepW: 0.08, sweepC: [1.0, 0.95, 0.9] });
    F.post.bloom = 0.7; F.post.streak = 0.2; F.post.streakC = [1, 0.8, 0.6]; F.post.fade = 1 - seg(l, 5.25, 6.0, E.io);
    const o1 = { size: 92, w: 600 }, o2 = { size: 92, w: 300, col: '#38D59A' };
    const tw = sprite('Claude Shield', o1).tw, vw = sprite('1.0', o2).tw, left = W / 2 - (tw + 26 + vw) / 2;
    const r1 = reveal(l, 1.5, 6.4), r1b = reveal(l, 1.85, 6.4);
    txt('Claude Shield', left, 790 + r1.dy, { ...o1, a: r1.a, wipe: r1.wipe });
    txt('1.0', left + tw + 26, 790 + r1b.dy, { ...o2, a: r1b.a, wipe: r1b.wipe });
    const r2 = reveal(l, 2.2, 6.4); txt('安稳守护，减少封号风险。', W / 2, 862 + r2.dy, { size: 32, w: 400, ls: 6, col: '#C9D1D6', align: 'center', a: r2.a, wipe: r2.wipe });
    const r3 = reveal(l, 2.7, 6.4); txt('claudeshield.cn', W / 2, 948 + r3.dy, { size: 30, w: 600, font: F_MONO, ls: 8, col: '#FFFFFF', align: 'center', a: r3.a, wipe: r3.wipe });
    const r4 = reveal(l, 3.0, 6.4); txt('免费开源  ·  macOS 13+  ·  Apple Silicon', W / 2, 994 + r4.dy, { size: 18, w: 500, font: F_MONO, ls: 3, col: '#7E8A92', align: 'center', a: r4.a, wipe: r4.wipe });
    txt('Claude Shield 为独立开源项目，与 Anthropic 无官方关联。', W / 2, 1050, { size: 15, w: 400, col: '#5B656D', align: 'center', a: 0.9 * win(l, 3.2, 6.2, 0.8, 0.5) });
  } },
];
function sstep01(x, a, b) { const t = clamp((x - a) / (b - a)); return t * t * (3 - 2 * t); }

function renderAt(T) {
  const t = srcOf(T);
  const F = newFrame();
  if (HUD_HAD) hud.clearRect(0, 0, W, H);
  HUD_DIRTY = false;
  const s = SHOTS_LIST.find((sh) => t >= sh.a && t < sh.b) || SHOTS_LIST[SHOTS_LIST.length - 1];
  s.run(F, t - s.a);
  for (const [c, kind, w] of CUTS) {
    const d = t - c;
    // dips breathe: wider, smootherstep dip with a soft bloom lift so cuts glide instead of blink
    if (kind === 'dip') { const x = clamp(Math.abs(d) / Math.max(w * 1.6, 0.4)); const s = x * x * x * (x * (x * 6 - 15) + 10); F.post.fade *= 0.06 + 0.94 * s; F.post.bloom += 0.25 * (1 - s); }
    else if (d < 0 && d > -0.3) { const u = 1 + d / 0.3; F.post.flash = Math.max(F.post.flash, 0.7 * u * u); }
  }
  if (t < 1.2) { const x = t / 1.2; F.post.fade *= x * x * (3 - 2 * x); }
  F.dust.c = F.cam.tgt;
  F.hudDirty = HUD_DIRTY || HUD_HAD; HUD_HAD = HUD_DIRTY;
  if (NOHUD) F.post.hudA = 0;
  renderFrame(F, t);
}
