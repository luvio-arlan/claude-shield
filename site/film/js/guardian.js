'use strict';
// ───────────────────────────────────────────────────────────────
// Guardian Pass painter · 守护者通行证（三境九品）
// 1:1 port of app/Sources/ClawdGuardianCard.swift + GuardianRankCatalog.swift.
// Pure Canvas 2D — shared by the launch film (as WebGL textures)
// and the website (as live <canvas> cards).
// ───────────────────────────────────────────────────────────────
const F_SANS = '-apple-system, "SF Pro Display", "PingFang SC", "Helvetica Neue", sans-serif';
const F_SONG = '"Songti SC", "STSong", "Songti TC", serif';
const F_MONO = '"SF Mono", ui-monospace, Menlo, monospace';
const gHash = (n) => { const s = Math.sin(n * 127.1 + 311.7) * 43758.5453; return s - Math.floor(s); };
function gRR(g, x, y, w, h, r) { g.beginPath(); g.roundRect(x, y, w, h, r); }
// ── Guardian Pass · 三境九品 ──────────────────────────────────
const EDITIONS = [
  [1, '秉烛巡夜', '定窑月白', 0], [2, '听雨司更', '米家烟雨', 40], [3, '寒梅守岁', '孤山疏影', 100],
  [4, '天青执盾', '汝窑天青', 200], [5, '曜变观星', '建窑曜变', 350], [6, '千仞镇岳', '溪山行旅', 550],
  [7, '赤壁横江', '赤壁夜游', 800], [8, '坐镇江山', '千里青绿', 1200], [9, '海晏河清', '瑞鹤祥云', 1800],
];
const REALM = (lv) => (lv <= 3 ? '初境' : lv <= 6 ? '中境' : '上境');
const SEAL = '壹贰叁肆伍陆柒捌玖';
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

// Pixel 小 C — port of ClawdPixelMascot (19×13 grid)
function mascot(g, L, s, X, Y) {
  const C = { m: '#D97757', t: '#EC9A79', sh: '#BA5E3F', eye: '#141414', jade: '#38D59A', jadeD: '#0E7A52', gold: '#FAC94F', goldL: '#FFF1B8', goldD: '#C88720',
    lan: '#D54133', can: '#FFD173', wood: '#5C3D26', straw: '#D5B070', strawD: '#9E7842', plum: '#DE374D', pink: '#FBB3BB', cel: '#A3D1CB', celD: '#548B8F',
    star: '#6BC2FF', ten: '#17120F', ink: '#1A1A1F', ivory: '#F5ECD5', ver: '#DB4530', rain: '#B3D1E0', w: '#FFFFFF' };
  const rect = (x, y, w, h, c) => { g.fillStyle = C[c] || c; g.fillRect(X + x * s, Y + y * s, w * s + 0.6, h * s + 0.6); };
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
  else if (L === 6) { rect(ox + 14, oy, 1, 5, 'ivory'); }
  else if (L === 7) shield(ox + 13, oy + 1, 'gold', 'ver', 'goldL');
  else if (L === 8) { shield(ox + 13, oy + 1, 'gold', 'jade', 'w'); px(ox + 16, oy - 3, 'goldL'); }
  else { shield(ox + 13, oy + 1, 'gold', 'jade', 'w'); px(ox + 17, oy - 4, 'goldL'); px(ox, oy - 4, 'jadeD'); }
}

// Painterly per-tier scenery (simplified from GuardianCardArtworkLayer)
function cardArt(g, L, w, h, fin) {
  let k = L * 101; const r = () => gHash(k++);
  const ridge = (base, amp, col, f1, f2, ph) => {
    g.beginPath(); g.moveTo(0, h);
    for (let x = 0; x <= w; x += 8) g.lineTo(x, base - amp * (0.55 * Math.sin(x * f1 + ph) + 0.45 * Math.sin(x * f2 + ph * 2.3)) - amp * 0.4);
    g.lineTo(w, h); g.closePath(); g.fillStyle = col; g.fill();
  };
  const light = fin[1] === 1;
  if (L === 5) { for (let i = 0; i < 140; i++) { g.fillStyle = `rgba(${r() > 0.5 ? '120,190,255' : '190,150,255'},${0.2 + r() * 0.6})`; g.beginPath(); g.arc(r() * w, r() * h, r() * 3 + 0.6, 0, 7); g.fill(); }
    const gr = g.createRadialGradient(w * 0.72, h * 0.55, 10, w * 0.72, h * 0.55, 320); gr.addColorStop(0, 'rgba(110,190,255,0.35)'); gr.addColorStop(0.5, 'rgba(160,120,250,0.14)'); gr.addColorStop(1, 'rgba(0,0,0,0)'); g.fillStyle = gr; g.fillRect(0, 0, w, h); return; }
  if (L === 7 || L === 2 || L === 6) { g.fillStyle = L === 7 ? 'rgba(250,235,194,0.9)' : 'rgba(255,255,255,0.10)'; g.beginPath(); g.arc(w * 0.78, h * 0.26, L === 7 ? 62 : 90, 0, 7); g.fill(); }
  if (L === 1) { const gr = g.createRadialGradient(w * 0.8, h * 0.62, 10, w * 0.8, h * 0.62, 360); gr.addColorStop(0, 'rgba(255,190,110,0.45)'); gr.addColorStop(1, 'rgba(255,190,110,0)'); g.fillStyle = gr; g.fillRect(0, 0, w, h); }
  const hillA = light ? 'rgba(90,80,60,0.10)' : 'rgba(255,255,255,0.06)', hillB = light ? 'rgba(90,80,60,0.16)' : 'rgba(0,0,0,0.25)';
  if (L === 8) { ridge(h * 0.72, 110, 'rgba(90,200,170,0.22)', 0.007, 0.019, 1); ridge(h * 0.86, 90, 'rgba(40,140,150,0.35)', 0.011, 0.023, 2); }
  else if (L === 6) { ridge(h * 0.6, 220, hillA, 0.005, 0.013, 0.4); ridge(h * 0.88, 90, hillB, 0.012, 0.031, 1.7); g.fillStyle = 'rgba(255,255,255,0.25)'; g.fillRect(w * 0.6, h * 0.3, 4, h * 0.45); }
  else if (L === 7) { ridge(h * 0.86, 60, 'rgba(160,50,40,0.45)', 0.01, 0.027, 0.3); g.fillStyle = 'rgba(250,235,194,0.10)'; g.fillRect(0, h * 0.8, w, 3); }
  else { ridge(h * 0.74, 90, hillA, 0.008, 0.021, L); ridge(h * 0.9, 60, hillB, 0.013, 0.029, L * 2); }
  if (L === 2) { g.strokeStyle = 'rgba(200,220,235,0.22)'; g.lineWidth = 2; for (let i = 0; i < 70; i++) { const x = r() * w * 1.2, y = r() * h; g.beginPath(); g.moveTo(x, y); g.lineTo(x - 26, y + 70); g.stroke(); } }
  if (L === 3) { g.strokeStyle = 'rgba(82,69,61,0.55)'; g.lineWidth = 6; g.beginPath(); g.moveTo(w, h * 0.08); g.quadraticCurveTo(w * 0.78, h * 0.12, w * 0.62, h * 0.32); g.stroke();
    for (let i = 0; i < 9; i++) { g.fillStyle = i % 3 ? 'rgba(194,51,61,0.75)' : 'rgba(251,179,187,0.8)'; g.beginPath(); g.arc(w * (0.64 + r() * 0.34), h * (0.06 + r() * 0.26), 9 + r() * 6, 0, 7); g.fill(); } }
  if (L === 4) { g.strokeStyle = 'rgba(43,107,112,0.16)'; g.lineWidth = 2; for (let i = 0; i < 26; i++) { let x = r() * w, y = r() * h; g.beginPath(); g.moveTo(x, y); for (let j = 0; j < 4; j++) { x += (r() - 0.5) * 160; y += (r() - 0.5) * 120; g.lineTo(x, y); } g.stroke(); } }
  if (L === 9) { for (let i = 0; i < 7; i++) { const cx = r() * w, cy = h * (0.1 + r() * 0.5); g.strokeStyle = 'rgba(252,217,125,0.6)'; g.lineWidth = 4; g.beginPath(); g.moveTo(cx - 26, cy - 8); g.quadraticCurveTo(cx - 10, cy - 14, cx, cy); g.quadraticCurveTo(cx + 10, cy - 14, cx + 26, cy - 8); g.stroke(); }
    for (let i = 0; i < 5; i++) { g.fillStyle = 'rgba(255,255,255,0.10)'; g.beginPath(); g.ellipse(r() * w, h * (0.55 + r() * 0.35), 160, 34, 0, 0, 7); g.fill(); } }
}

function paintGuardianCard(g, w, h, L, serial, holder) {
  const [, title, edition, minPower] = EDITIONS[L - 1], fin = FINISH[L];
  const light = fin[1] === 1, ink = light ? '#1F1C1A' : '#FFFFFF', muted = light ? '#70665C' : 'rgba(255,255,255,0.68)';
  {
    const R = 64;
    gRR(g, 0, 0, w, h, R); g.save(); g.clip();
    const gr = g.createLinearGradient(0, 0, w, h); fin[0].forEach((c, i) => gr.addColorStop(i / 2, c)); g.fillStyle = gr; g.fillRect(0, 0, w, h);
    cardArt(g, L, w, h, fin);
    g.restore();
    g.textBaseline = 'middle';
    g.fillStyle = muted; g.font = `700 34px ${F_MONO}`; g.letterSpacing = '6px'; g.fillText('CLAUDE SHIELD', 74, 92); g.letterSpacing = '0px';
    g.font = `800 36px ${F_MONO}`; const lv = `LV.${L}`, lw = g.measureText(lv).width + 56;
    gRR(g, w - 74 - lw, 64, lw, 60, 30); g.fillStyle = light ? 'rgba(0,0,0,0.055)' : 'rgba(0,0,0,0.28)'; g.fill(); g.strokeStyle = fin[4] + '7A'; g.lineWidth = 2.5; g.stroke();
    g.fillStyle = light ? ink : fin[2]; g.fillText(lv, w - 74 - lw + 28, 95);
    const fg = g.createLinearGradient(74, 0, 150, 0); fg.addColorStop(0, fin[2]); fg.addColorStop(1, fin[3]);
    gRR(g, 74, 250, 76, 9, 5); g.fillStyle = fg; g.fill();
    g.fillStyle = ink; g.font = `900 92px ${F_SONG}`; g.fillText(title, 70, 340);
    const tw = g.measureText(title).width;
    g.save(); g.translate(70 + tw + 62, 336); g.rotate(-0.07);
    gRR(g, -36, -36, 72, 72, 10); g.fillStyle = 'rgba(190,48,37,0.92)'; g.fill(); gRR(g, -30, -30, 60, 60, 7); g.strokeStyle = 'rgba(255,255,255,0.45)'; g.lineWidth = 2; g.stroke();
    g.fillStyle = '#FCF2E6'; g.font = `700 44px ${F_SONG}`; g.textAlign = 'center'; g.fillText(SEAL[L - 1], 0, 2); g.restore(); g.textAlign = 'left';
    g.fillStyle = muted; g.font = `500 42px ${F_SANS}`; g.fillText(`${edition} · ${REALM(L)}`, 74, 432);
    const mx = w - 74 - 19 * 15, my = 160;
    const halo = g.createRadialGradient(mx + 140, my + 110, 6, mx + 140, my + 110, 190); halo.addColorStop(0, fin[2] + (light ? '33' : '44')); halo.addColorStop(1, fin[2] + '00');
    g.fillStyle = halo; g.fillRect(mx - 80, my - 80, 440, 400);
    mascot(g, L, 15, mx, my);
    g.fillStyle = muted; g.font = `600 36px ${F_MONO}`; g.letterSpacing = '4px'; g.fillText(serial, 74, h - 84); g.letterSpacing = '0px';
    g.textAlign = 'right'; g.font = `500 36px ${F_SANS}`; g.fillText(holder || `战力 ${minPower}+`, w - 74, h - 84); g.textAlign = 'left';
    gRR(g, 2, 2, w - 4, h - 4, R - 2);
    const bg2 = g.createLinearGradient(0, 0, w, h); bg2.addColorStop(0, light ? 'rgba(255,255,255,0.9)' : 'rgba(255,255,255,0.3)'); bg2.addColorStop(0.5, fin[4] + '70'); bg2.addColorStop(1, 'rgba(255,255,255,0.1)');
    g.strokeStyle = bg2; g.lineWidth = 4; g.stroke();
  }
}

