'use strict';
// ───────────────────────────────────────────────────────────────
// Texture painters: every floating module is drawn with Canvas 2D,
// then uploaded once as a mip-mapped WebGL texture. Product shots
// come from /assets (real app UI); Guardian Pass faces are a 1:1
// port of app/Sources/ClawdGuardianCard.swift + GuardianRankCatalog.
// ───────────────────────────────────────────────────────────────
const TONE = { ok: '#38D59A', warn: '#F5A524', bad: '#FF5A5F', gold: '#F2C46D', blue: '#6BB8FF', mute: '#9AA4AE', spark: '#D97757' };
const TX = {};

function mkCanvas(w, h) { const c = document.createElement('canvas'); c.width = w; c.height = h; return c; }
function rr(g, x, y, w, h, r) { g.beginPath(); g.roundRect(x, y, w, h, r); }
function paint(key, w, h, fn) {
  const c = mkCanvas(w, h), g = c.getContext('2d');
  fn(g, w, h);
  return (TX[key] = { t: texFrom(c), crop: [0, 0, 1, 1], asp: w / h, c, g });
}
function glass(g, w, h, r = 36, tint = 'rgba(20,24,28,0.82)', edge = 'rgba(255,255,255,0.16)') {
  rr(g, 2, 2, w - 4, h - 4, r);
  const gr = g.createLinearGradient(0, 0, 0, h); gr.addColorStop(0, 'rgba(255,255,255,0.07)'); gr.addColorStop(1, 'rgba(255,255,255,0.0)');
  g.fillStyle = tint; g.fill(); g.fillStyle = gr; g.fill();
  g.lineWidth = 3; g.strokeStyle = edge; g.stroke();
}
function dot(g, x, y, r, col) {
  const gr = g.createRadialGradient(x, y, 0, x, y, r * 3.2); gr.addColorStop(0, col + 'AA'); gr.addColorStop(1, col + '00');
  g.fillStyle = gr; g.beginPath(); g.arc(x, y, r * 3.2, 0, 7); g.fill();
  g.fillStyle = col; g.beginPath(); g.arc(x, y, r, 0, 7); g.fill();
}

// ── generic modules ────────────────────────────────────────────
function chipTex(key, text, tone = 'ok', sub = '') {
  const m = mkCanvas(10, 10).getContext('2d');
  m.font = `600 54px ${F_SANS}`; const tw = m.measureText(text).width;
  m.font = `500 40px ${F_SANS}`; const sw = sub ? m.measureText(sub).width + 40 : 0;
  const w = Math.ceil(tw + sw + 170), h = 128;
  return paint(key, w, h, (g) => {
    glass(g, w, h, 64, 'rgba(16,20,24,0.86)', TONE[tone] + '55');
    dot(g, 66, h / 2, 11, TONE[tone]);
    g.fillStyle = '#F4F6F5'; g.font = `600 54px ${F_SANS}`; g.textBaseline = 'middle'; g.fillText(text, 104, h / 2 + 2);
    if (sub) { g.fillStyle = TONE[tone]; g.font = `500 40px ${F_SANS}`; g.fillText(sub, 104 + tw + 36, h / 2 + 2); }
  });
}
function wordTex(key, text, px = 260, col = '#FFFFFF', weight = 700, font = F_SANS, ls = 0) {
  const m = mkCanvas(10, 10).getContext('2d'); m.font = `${weight} ${px}px ${font}`; m.letterSpacing = `${ls}px`;
  const w = Math.ceil(m.measureText(text).width + px * 0.3), h = Math.ceil(px * 1.3);
  return paint(key, w, h, (g) => { g.font = `${weight} ${px}px ${font}`; g.letterSpacing = `${ls}px`; g.fillStyle = col; g.textBaseline = 'middle'; g.textAlign = 'center'; g.fillText(text, w / 2, h / 2); });
}
function nodeTex(key, title, sub, tone = 'ok') {
  return paint(key, 960, 330, (g, w, h) => {
    glass(g, w, h, 48, 'rgba(14,18,22,0.9)', TONE[tone] + '66');
    dot(g, 74, 92, 13, TONE[tone]);
    g.fillStyle = '#F4F6F5'; g.font = `600 70px ${F_SANS}`; g.textBaseline = 'middle'; g.fillText(title, 116, 96);
    g.fillStyle = '#8F9AA3'; g.font = `500 44px ${F_MONO}`; g.fillText(sub, 60, 222);
  });
}
function plateTex(key, idx, title, sub, status, tone) {
  return paint(key, 1800, 440, (g, w, h) => {
    glass(g, w, h, 56, 'rgba(12,16,20,0.80)', TONE[tone] + '70');
    const gr = g.createLinearGradient(0, 0, w, 0); gr.addColorStop(0, TONE[tone] + '30'); gr.addColorStop(0.5, TONE[tone] + '00');
    rr(g, 2, 2, w - 4, h - 4, 56); g.fillStyle = gr; g.fill();
    g.fillStyle = TONE[tone]; g.font = `700 50px ${F_MONO}`; g.textBaseline = 'middle'; g.fillText(idx, 80, 150);
    g.fillStyle = '#F4F6F5'; g.font = `650 84px ${F_SANS}`; g.fillText(title, 220, 150);
    g.fillStyle = '#93A0A8'; g.font = `500 46px ${F_SANS}`; g.fillText(sub, 220, 290);
    g.font = `600 46px ${F_SANS}`; const sw = g.measureText(status).width + 110;
    rr(g, w - sw - 70, 112, sw, 84, 42); g.fillStyle = TONE[tone] + '26'; g.fill(); g.strokeStyle = TONE[tone] + '88'; g.lineWidth = 3; g.stroke();
    dot(g, w - sw - 30, 154, 9, TONE[tone]); g.fillStyle = TONE[tone]; g.fillText(status, w - sw - 4, 156);
  });
}
function riskTex(key, grade, label, tone) {
  return paint(key, 560, 300, (g, w, h) => {
    glass(g, w, h, 44, 'rgba(14,18,22,0.88)', TONE[tone] + '66');
    rr(g, 44, 60, 180, 180, 36); g.fillStyle = TONE[tone]; g.fill();
    g.fillStyle = '#0B0F12'; g.font = `800 128px ${F_SANS}`; g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillText(grade, 134, 156);
    g.textAlign = 'left'; g.fillStyle = '#F4F6F5'; g.font = `600 58px ${F_SANS}`; g.fillText(label, 262, 150);
  });
}
function spaceTex(key, idx, name, city, ip, tone) {
  return paint(key, 900, 1160, (g, w, h) => {
    glass(g, w, h, 64, 'rgba(14,18,22,0.88)', TONE[tone] + '66');
    const gr = g.createRadialGradient(w * 0.2, 0, 0, w * 0.2, 0, 900); gr.addColorStop(0, TONE[tone] + '40'); gr.addColorStop(1, TONE[tone] + '00');
    rr(g, 2, 2, w - 4, h - 4, 64); g.fillStyle = gr; g.fill();
    g.textBaseline = 'middle';
    g.fillStyle = TONE[tone]; g.font = `700 40px ${F_MONO}`; g.letterSpacing = '6px'; g.fillText(`SPACE 0${idx}`, 70, 110); g.letterSpacing = '0px';
    g.fillStyle = '#F4F6F5'; g.font = `700 92px ${F_SANS}`; g.fillText(name, 70, 230);
    g.fillStyle = '#A9B4BB'; g.font = `500 50px ${F_SANS}`; g.fillText(city, 70, 324);
    g.fillStyle = '#F4F6F5'; g.font = `600 64px ${F_MONO}`; g.fillText(ip, 70, 430);
    const rows = [['出口核验', '三点一致'], ['Aegis 容器', '独立'], ['桌面版数据', '独立'], ['CLI 配置目录', '独立'], ['时区 · 语言', '随出口锁定']];
    rows.forEach(([k, v], i) => {
      const y = 560 + i * 116;
      g.fillStyle = 'rgba(255,255,255,0.08)'; g.fillRect(70, y - 58, w - 140, 2);
      g.fillStyle = '#8F9AA3'; g.font = `500 46px ${F_SANS}`; g.fillText(k, 70, y);
      g.fillStyle = TONE[tone]; g.textAlign = 'right'; g.font = `600 46px ${F_SANS}`; g.fillText('✓ ' + v, w - 70, y); g.textAlign = 'left';
    });
  });
}
// Dynamic purity ring (redrawn while it counts up)
let ringState = -1;
function ringTex() {
  if (!TX.ring) paint('ring', 720, 720, () => {});
  return TX.ring;
}
function drawRing(v) {
  v = Math.round(v); const R = ringTex();
  if (v === ringState) return R; ringState = v;
  const g = R.g, w = 720, cx = 360, cy = 360;
  g.clearRect(0, 0, w, w);
  const bg = g.createRadialGradient(cx, cy, 120, cx, cy, 360); bg.addColorStop(0, 'rgba(56,213,154,0.10)'); bg.addColorStop(1, 'rgba(56,213,154,0)');
  g.fillStyle = bg; g.beginPath(); g.arc(cx, cy, 360, 0, 7); g.fill();
  g.lineCap = 'round'; g.lineWidth = 40;
  g.strokeStyle = 'rgba(255,255,255,0.08)'; g.beginPath(); g.arc(cx, cy, 290, 0, 7); g.stroke();
  const tone = v >= 90 ? TONE.ok : v >= 60 ? TONE.warn : TONE.bad;
  g.strokeStyle = tone; g.shadowColor = tone; g.shadowBlur = 40;
  g.beginPath(); g.arc(cx, cy, 290, -Math.PI / 2, -Math.PI / 2 + (Math.PI * 2 * Math.max(v, 0.5)) / 100); g.stroke(); g.shadowBlur = 0;
  g.fillStyle = '#FFFFFF'; g.font = `700 230px ${F_SANS}`; g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillText(String(v), cx, cy - 26);
  g.fillStyle = tone; g.font = `600 58px ${F_SANS}`;
  g.fillText(v >= 90 ? 'S 级 · 极低风险' : v >= 78 ? 'A 级 · 低风险' : v >= 60 ? 'B 级 · 中等风险' : '体检中…', cx, cy + 140);
  updateTex(R.t, R.c);
  return R;
}

function cardTex(L, serial, holder) {
  return paint('card' + L, 1120, 700, (g, w, h) => paintGuardianCard(g, w, h, L, serial, holder));
}

// ── assets ─────────────────────────────────────────────────────
const SHOTS = {
  radar: ['screenshot-console-radar.jpg', [0.0325, 0.0419, 0.9675, 0.9587], 1.3155],
  purity: ['screenshot-console-purity.jpg', [0.0328, 0.0316, 0.9677, 0.9684], 0.962],
  menubar: ['screenshot-menubar-radar.jpg', [0.0625, 0.0429, 0.9375, 0.9571], 0.657],
  phone: ['screenshot-phone-check.jpg', [0.134, 0.0359, 0.866, 0.9641], 1.011],
  events: ['screenshot-console-events.jpg', [0.012, 0.012, 0.988, 0.988], 1.3026],
  icon: ['icon.png', [0.09, 0.08, 0.91, 0.9], 1.0],
  aegis: ['aegis-icon.png', [0.09, 0.08, 0.91, 0.9], 1.0],
};
const loadImg = (src) => new Promise((res, rej) => { const i = new Image(); i.onload = () => res(i); i.onerror = () => rej(new Error('missing ' + src)); i.src = src; });

async function buildTextures() {
  await Promise.all(Object.entries(SHOTS).map(async ([k, [file, crop, asp]]) => {
    const img = await loadImg('../assets/' + file);
    TX[k] = { t: texFrom(img), crop, asp };
  }));
  [['p1', '休眠唤醒', '瞬间裸连'], ['p2', '时区与语言', '前后不一'], ['p3', 'DNS · IPv6', '旁路泄露'], ['p4', 'QUIC · WebRTC', '绕过代理'],
    ['p5', '多账号', 'Cookie 串号'], ['p6', '原版图标', '误触直连'], ['p7', '节点劣化', '毫无察觉']].forEach(([k, a, b]) => chipTex(k, a, 'bad', b));
  [['a1', '独立身份容器'], ['a2', '时区 · 语言 引擎级锁定'], ['a3', 'WebRTC 彻底关闭'], ['a4', '0ms 拦截本地端口扫描'], ['a5', '地址栏 100% 本地补全'], ['a6', '绝不回落直连']]
    .forEach(([k, s]) => chipTex(k, s, 'ok'));
  [['m1', '电掣断流', '瞬时断流'], ['m2', '固若金汤', '拦截尝试'], ['m3', '中流砥柱', '连续拦截'], ['m4', '夜阑守望', '唤醒护航'], ['m5', '拨云见日', '纯净跃升'], ['m6', '泾渭分明', '空间分明']]
    .forEach(([k, a, b]) => chipTex(k, a, 'gold', b));
  nodeTex('nClaude', 'Claude 进程', 'Desktop · Code · Aegis', 'ok');
  nodeTex('nGate', '本地 0ms 闸门', 'CAS · fail-closed', 'ok');
  nodeTex('nExit', '已核验出口', '203.0.113.42 · LAX', 'ok');
  nodeTex('nGateX', '闸门已关闭', 'TCP RST → 全部连接', 'bad');
  wordTex('w0ms', '0 ms', 300, '#FFFFFF', 700);
  wordTex('wRST', 'TCP RST', 120, '#FF5A5F', 700, F_MONO, 8);
  plateTex('L1', 'L4', 'Claude 桌面版 · Claude Code · Aegis', '每个进程绑定出口、时区与语言', '受保护', 'ok');
  plateTex('L2', 'L3', '0ms 本地闸门', '三点出口核验 · 未核验即不放行', '放行 · 已核验', 'ok');
  plateTex('L3', 'L2', '内核 pf 防火墙', 'root 独立 helper · 开机自动恢复 · 一键还原', '阻断 IPv6 · QUIC · WebRTC', 'warn');
  plateTex('L4', 'L1', 'utun 隧道', '规则位于 utun 放行之前', '仅通往已核验出口', 'blue');
  [['S', '极低风险', 'ok'], ['A', '低风险', 'ok'], ['B', '中等风险', 'warn'], ['C', '较高风险', 'bad'], ['F', '高风险', 'bad']].forEach(([gr, l, tn]) => riskTex('r' + gr, gr, l, tn));
  spaceTex('sp1', 1, '主力身份', 'Los Angeles · US', '203.0.113.42', 'ok');
  spaceTex('sp2', 2, '工作身份', 'Tokyo · JP', '198.51.100.23', 'blue');
  spaceTex('sp3', 3, '研究身份', 'Seattle · US', '203.0.113.88', 'gold');
  spaceTex('sp4', 4, '备用身份', 'Singapore · SG', '198.51.100.61', 'spark');
  const serials = ['NO.0001', 'NO.0042', 'NO.0108', 'NO.0256', 'NO.0314', 'NO.0520', 'NO.0777', 'NO.0886', 'NO.0001'];
  for (let L = 1; L <= 9; L++) cardTex(L, serials[L - 1]);
  drawRing(0);
}
