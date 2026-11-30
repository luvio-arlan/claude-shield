'use strict';
// ─────────────────────────────────────────────────────────────
// claudeshield.cn · interactions (vanilla, no dependencies)
// ─────────────────────────────────────────────────────────────
const RM = matchMedia('(prefers-reduced-motion: reduce)').matches;
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const DPR = Math.min(devicePixelRatio || 1, 2);

// nav state
const nav = $('#nav');
const onScroll = () => nav.classList.toggle('scrolled', scrollY > 12);
addEventListener('scroll', onScroll, { passive: true }); onScroll();

// reveal with sibling stagger
const io = new IntersectionObserver((es) => es.forEach((e) => { if (e.isIntersecting) { e.target.classList.add('in'); io.unobserve(e.target); } }), { rootMargin: '0px 0px -8% 0px' });
$$('.reveal').forEach((el) => {
  const sib = [...el.parentElement.children].filter((c) => c.classList.contains('reveal'));
  el.style.setProperty('--d', `${Math.min(sib.indexOf(el), 6) * 0.07}s`);
  io.observe(el);
});

// count-up stats
$$('[data-count]').forEach((el) => {
  const n = +el.dataset.count, suf = el.dataset.suffix || '';
  if (!n || RM) return;
  const o = new IntersectionObserver(([e]) => {
    if (!e.isIntersecting) return; o.disconnect();
    const t0 = performance.now();
    const step = (t) => { const k = Math.min(1, (t - t0) / 1200), v = Math.round(n * (1 - Math.pow(1 - k, 3))); el.textContent = v + suf; if (k < 1) requestAnimationFrame(step); };
    requestAnimationFrame(step);
  });
  o.observe(el);
});

// visible-only animation loop helper
function loopWhileVisible(el, fn) {
  let on = false, raf = 0;
  const tick = (t) => { fn(t); if (on) raf = requestAnimationFrame(tick); };
  new IntersectionObserver(([e]) => { on = e.isIntersecting; cancelAnimationFrame(raf); if (on) raf = requestAnimationFrame(tick); }).observe(el);
  if (RM) fn(0);
}

// ── hero light field: packets converging on a gate ──
(() => {
  const cv = $('#field'), g = cv.getContext('2d');
  let w = 0, h = 0;
  const size = () => { w = cv.clientWidth; h = cv.clientHeight; cv.width = w * DPR; cv.height = h * DPR; g.setTransform(DPR, 0, 0, DPR, 0, 0); };
  size(); addEventListener('resize', size);
  const N = 70, P = Array.from({ length: N }, (_, i) => ({ s: Math.random(), lane: (i / N) * 2 - 1, v: 0.04 + Math.random() * 0.07, side: i % 2 ? 1 : -1, bad: Math.random() < 0.12 }));
  loopWhileVisible(cv, (t) => {
    g.clearRect(0, 0, w, h);
    const cx = w / 2, cy = Math.min(h * 0.58, 520);
    g.lineWidth = 1;
    for (let i = 0; i < 18; i++) {
      const lane = (i / 17) * 2 - 1;
      for (const side of [-1, 1]) {
        g.beginPath();
        g.moveTo(cx + side * w * 0.55, cy + lane * h * 0.5);
        g.bezierCurveTo(cx + side * w * 0.3, cy + lane * h * 0.42, cx + side * w * 0.14, cy + lane * 40, cx + side * 20, cy + lane * 8);
        g.strokeStyle = `rgba(56,213,154,${0.035 + 0.03 * (1 - Math.abs(lane))})`; g.stroke();
      }
    }
    const tt = t / 1000;
    for (const p of P) {
      const k = (p.s + tt * p.v) % 1, e = k * k * (3 - 2 * k);
      const x0 = cx + p.side * w * 0.55, y0 = cy + p.lane * h * 0.5, x1 = cx + p.side * 20, y1 = cy + p.lane * 8;
      const u = 1 - e, x = u * u * u * x0 + 3 * u * u * e * (cx + p.side * w * 0.3) + 3 * u * e * e * (cx + p.side * w * 0.14) + e * e * e * x1;
      const y = u * u * u * y0 + 3 * u * u * e * (cy + p.lane * h * 0.42) + 3 * u * e * e * (cy + p.lane * 40) + e * e * e * y1;
      const a = Math.sin(k * Math.PI) * (p.bad && k > 0.82 ? 0 : 1);
      const col = p.bad ? '245,165,36' : '56,213,154';
      g.fillStyle = `rgba(${col},${0.85 * a})`; g.beginPath(); g.arc(x, y, 1.6, 0, 7); g.fill();
      g.fillStyle = `rgba(${col},${0.12 * a})`; g.beginPath(); g.arc(x, y, 6, 0, 7); g.fill();
    }
    const gr = g.createRadialGradient(cx, cy, 0, cx, cy, 160); gr.addColorStop(0, 'rgba(56,213,154,.18)'); gr.addColorStop(1, 'rgba(56,213,154,0)');
    g.fillStyle = gr; g.fillRect(cx - 160, cy - 160, 320, 320);
  });
})();

// ── hero 3D stage: pointer parallax + scroll flatten ──
(() => {
  if (RM) return;
  const st = $('#stage3d'), layers = $$('.layer', st);
  let mx = 0, my = 0, cx = 0, cy = 0;
  addEventListener('pointermove', (e) => { mx = e.clientX / innerWidth - 0.5; my = e.clientY / innerHeight - 0.5; }, { passive: true });
  const tick = () => {
    cx += (mx - cx) * 0.06; cy += (my - cy) * 0.06;
    const k = Math.max(0, Math.min(1, scrollY / 600));
    st.style.transform = `rotateX(${14 - 12 * k - cy * 6}deg) rotateY(${cx * 8}deg)`;
    for (const l of layers) { const d = +l.dataset.depth; l.style.transform = `translate3d(${cx * -22 * d}px, ${cy * -16 * d - k * 30 * d}px, ${d * 40}px)`; }
    requestAnimationFrame(tick);
  };
  tick();
})();

// bento spotlight
$$('.cell').forEach((c) => c.addEventListener('pointermove', (e) => { const r = c.getBoundingClientRect(); c.style.setProperty('--mx', `${e.clientX - r.left}px`); c.style.setProperty('--my', `${e.clientY - r.top}px`); }));

// ── 0ms gate demo (6.5 s cycle: flow → drift trip → re-verify) ──
(() => {
  const cv = $('#gateViz'), g = cv.getContext('2d'), stat = $('#gateStatus'), txt = $('span', stat);
  let w = 0, h = 0, last = '';
  const size = () => { w = cv.clientWidth; h = cv.clientHeight; cv.width = w * DPR; cv.height = h * DPR; g.setTransform(DPR, 0, 0, DPR, 0, 0); };
  size(); addEventListener('resize', size);
  const box = (x, y, bw, label, sub, col) => {
    g.beginPath(); g.roundRect(x - bw / 2, y - 34, bw, 68, 14); g.fillStyle = 'rgba(14,18,22,.92)'; g.fill(); g.strokeStyle = col + '66'; g.lineWidth = 1; g.stroke();
    g.fillStyle = '#F3F5F4'; g.font = '600 14px -apple-system, "PingFang SC", sans-serif'; g.textAlign = 'center'; g.fillText(label, x, y - 4);
    g.fillStyle = '#7B868E'; g.font = '500 11px "SF Mono", Menlo, monospace'; g.fillText(sub, x, y + 16);
  };
  loopWhileVisible(cv, (t) => {
    const c = ((t / 1000) % 6.5), trip = c > 3.4 && c < 5.2, y = h / 2, gx = w / 2;
    const state = trip ? 'trip' : 'ok';
    if (state !== last) { last = state; stat.classList.toggle('trip', trip); txt.textContent = trip ? '检测到出口漂移 · 已断流 · TCP RST' : (c >= 5.2 ? '重新核验通过 · 已恢复放行' : '出口 203.0.113.42 · 三点核验通过'); }
    g.clearRect(0, 0, w, h);
    const col = trip ? '#FF5A5F' : '#38D59A';
    const lg = g.createLinearGradient(80, 0, w - 80, 0); lg.addColorStop(0, 'rgba(56,213,154,.05)'); lg.addColorStop(0.5, col + '55'); lg.addColorStop(1, 'rgba(56,213,154,.05)');
    g.fillStyle = lg; g.fillRect(80, y - 1, w - 160, 2);
    for (let i = 0; i < 26; i++) {
      const lane = ((i % 3) - 1) * 14, ph = ((t / 1000) * 0.32 + i / 26) % 1;
      let x = 110 + ph * (w - 220), a = 1, pc = '56,213,154';
      if (trip) { if (x < gx) { x = Math.min(x, gx - 14); pc = '255,90,95'; a = Math.max(0, 1 - (c - 3.4) * 1.2); } else a = Math.max(0, 1 - (c - 3.4) * 4); }
      g.fillStyle = `rgba(${pc},${a})`; g.beginPath(); g.arc(x, y + lane, 2.4, 0, 7); g.fill();
      g.fillStyle = `rgba(${pc},${a * 0.15})`; g.beginPath(); g.arc(x, y + lane, 8, 0, 7); g.fill();
    }
    const gl = g.createLinearGradient(gx, y - 70, gx, y + 70); gl.addColorStop(0, col + '00'); gl.addColorStop(0.5, col); gl.addColorStop(1, col + '00');
    g.fillStyle = gl; g.fillRect(gx - (trip ? 3 : 1.5), y - 70, trip ? 6 : 3, 140);
    const rg = g.createRadialGradient(gx, y, 0, gx, y, trip ? 120 : 70); rg.addColorStop(0, col + (trip ? '55' : '33')); rg.addColorStop(1, col + '00');
    g.fillStyle = rg; g.fillRect(gx - 130, y - 130, 260, 260);
    box(90, y, 150, 'Claude 进程', 'Desktop · Code', '#38D59A');
    box(w - 90, y, 150, '已核验出口', '203.0.113.42', trip ? '#5E6870' : '#38D59A');
    g.fillStyle = col; g.font = '600 11px "SF Mono", Menlo, monospace'; g.textAlign = 'center';
    g.fillText(trip ? '0 ms · CLOSED' : '0 ms GATE · OPEN', gx, y - 84);
  });
})();

// ── product tabs ──
(() => {
  const img = $('#shotImg'), cap = $('#shotCap'), tabs = $$('.tabs button');
  tabs.forEach((b) => b.addEventListener('click', () => {
    tabs.forEach((x) => x.setAttribute('aria-selected', String(x === b)));
    img.classList.add('swap');
    const next = new Image(); next.src = `assets/${b.dataset.shot}.jpg`;
    next.decode().catch(() => {}).then(() => { img.src = next.src; img.alt = b.textContent; cap.textContent = b.dataset.cap; requestAnimationFrame(() => img.classList.remove('swap')); });
  }));
})();

// ── Guardian Pass: real card faces from the shared painter ──
(() => {
  const INFO = {
    1: ['定窑月白', '烛影摇红', '提灯小 C · 一盏暖烛 · 牙白瓷面刻花与金扣芒口', '一灯如豆，长夜可守', '卡面自题'],
    2: ['米家烟雨', '雨丝流光', '斗笠小 C · 招手报更 · 米点云山与斜风细雨', '小楼一夜听春雨', '陆游《临安春雨初霁》'],
    3: ['孤山疏影', '暗香浮动', '簪花小 C · 鬓边一朵红梅 · 绢本梅枝横斜', '疏影横斜水清浅', '林逋《山园小梅》'],
    4: ['汝窑天青', '云破天光', '天青瓷盾小 C · 冰裂开片 · 雨霁云破天光', '雨过天青云破处', '古人咏天青釉色'],
    5: ['建窑曜变', '曜变虹彩', '星瞳小 C · 手捧建盏 · 黑釉盏心星斑流转', '人间有味是清欢', '苏轼《浣溪沙》'],
    6: ['溪山行旅', '山岚出岫', '展脚幞头小 C · 手持笏板 · 雨点皴巨嶂飞瀑', '千仞壁立，风雨不移', '卡面自题 · 致范宽'],
    7: ['赤壁夜游', '月涌大江', '幞头小 C · 振臂朱盾 · 朱崖明月与一叶孤舟', '惟江上之清风，与山间之明月', '苏轼《前赤壁赋》'],
    8: ['千里青绿', '泥金闪烁', '金边幞头小 C · 青绿玉盾 · 石青石绿千里江山', '江山如画，一时多少豪杰', '苏轼《赤壁怀古》'],
    9: ['瑞鹤祥云', '瑞鹤流金', '金翅幞头小 C · 仙鹤相随 · 天青瑞鹤泥金描边', '仙禽告瑞忽来仪', '宋徽宗《瑞鹤图》题诗'],
  };
  const REALMS = [['初境 · 守一隅', '一灯一雨，守此方寸', [1, 2, 3]], ['中境 · 御八方', '瓷盏为器，山岳为骨', [4, 5, 6]], ['上境 · 镇山河', '江山万里，海晏河清', [7, 8, 9]]];
  const SERIAL = 'NO.0001';
  const draw = (cv, L) => { const g = cv.getContext('2d'); g.setTransform(cv.width / 1120, 0, 0, cv.height / 700, 0, 0); g.clearRect(0, 0, 1120, 700); paintGuardianCard(g, 1120, 700, L, SERIAL); };
  const hero = $('#heroCard'), wrap = $('#realms');
  REALMS.forEach(([name, motto, lvs]) => {
    const r = document.createElement('div'); r.className = 'realm';
    r.innerHTML = `<h5>${name}<span>${motto}</span></h5><div class="thumbs"></div>`;
    lvs.forEach((L) => {
      const b = document.createElement('button'); b.className = 'thumb'; b.setAttribute('aria-pressed', String(L === 9)); b.setAttribute('aria-label', `LV.${L} ${EDITIONS[L - 1][1]}`); b.dataset.lv = L;
      const c = document.createElement('canvas'); c.width = 280 * DPR; c.height = 175 * DPR; b.appendChild(c); draw(c, L);
      b.addEventListener('click', () => select(L));
      $('.thumbs', r).appendChild(b);
    });
    wrap.appendChild(r);
  });
  function select(L) {
    draw(hero, L);
    $$('.thumb').forEach((b) => b.setAttribute('aria-pressed', String(+b.dataset.lv === L)));
    const [ed, light, gear, quote, src] = INFO[L], [, title, , power] = EDITIONS[L - 1];
    $('#ciLv').textContent = `LV.${L} · ${REALMS[Math.floor((L - 1) / 3)][0].replace(' · ', ' · ')}`;
    $('#ciTitle').textContent = title; $('#ciEd').textContent = `${ed} · 光效「${light}」`; $('#ciGear').textContent = gear;
    $('#ciQuote').innerHTML = `${quote}<cite>${src}</cite>`; $('#ciPower').textContent = power; $('#ciSerial').textContent = SERIAL;
    const c3 = $('#card3d'); c3.animate([{ transform: 'rotateY(-14deg) scale(.97)', opacity: 0.6 }, { transform: 'none', opacity: 1 }], { duration: 600, easing: 'cubic-bezier(.2,.7,.1,1)' });
  }
  select(9);
  const stage = $('#cardStage'), card = $('#card3d'), sheen = $('#sheen');
  if (!RM) {
    stage.addEventListener('pointermove', (e) => {
      const r = stage.getBoundingClientRect(), x = (e.clientX - r.left) / r.width - 0.5, y = (e.clientY - r.top) / r.height - 0.5;
      card.style.transform = `rotateY(${x * 18}deg) rotateX(${-y * 14}deg) translateZ(20px)`;
      sheen.style.setProperty('--sx', `${(x + 0.5) * 100}%`); sheen.style.setProperty('--sy', `${(y + 0.5) * 100}%`); sheen.style.setProperty('--bp', `${(0.5 - x) * 100 + 50}%`);
    });
    stage.addEventListener('pointerleave', () => { card.style.transform = ''; sheen.style.setProperty('--bp', '100%'); });
  }
})();

// ── terminal ──
(() => {
  const pre = $('#term');
  const L = [
    ['$', 'claude-shield detect', '# 并发探测本地代理端口、出口 IP 与归属时区'],
    ['$', 'claude-shield purity', '# 4 源风控融合 + 双通道 DNS / IPv6 纯净度深度体检'],
    ['$', 'claude-shield pf-guard status', '# 内核级 pf 防泄露实时校验状态与规则'],
    ['$', 'claude-shield profile list', '# 查看或管理多账号身份空间'],
    ['$', 'claude-shield aegis open --url https://claude.ai/', '# 在 Aegis 浏览器中打开'],
    ['$', 'claude-shield patrol', '# 全链路安全巡检与本地防线自愈'],
    ['$', 'claude-shield uninstall --remove-app', '# 一键卸载并完整还原系统环境'],
  ];
  const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;');
  const full = () => L.map(([p, c, m]) => `<span class="c">${esc(m)}</span>\n<span class="p">${p}</span> ${esc(c)}\n`).join('\n');
  if (RM) { pre.innerHTML = full(); return; }
  let started = false;
  new IntersectionObserver(([e]) => {
    if (!e.isIntersecting || started) return; started = true;
    let li = 0, ci = 0, out = '';
    const step = () => {
      if (li >= L.length) { pre.innerHTML = out + '<span class="p">$</span> <span class="cur"></span>'; return; }
      const [p, c, m] = L[li];
      if (ci === 0) out += `<span class="c">${esc(m)}</span>\n<span class="p">${p}</span> `;
      if (ci < c.length) { out += esc(c[ci++]); pre.innerHTML = out + '<span class="cur"></span>'; setTimeout(step, 18 + Math.random() * 30); }
      else { out += '\n\n'; li++; ci = 0; setTimeout(step, 380); }
    };
    step();
  }, { threshold: 0.4 }).observe(pre);
})();

// ── copy buttons ──
$$('.copy').forEach((b) => b.addEventListener('click', async () => {
  try { await navigator.clipboard.writeText(b.dataset.copy); b.textContent = '已复制'; b.classList.add('done'); }
  catch { b.textContent = '请手动复制'; }
  setTimeout(() => { b.textContent = '复制'; b.classList.remove('done'); }, 1600);
}));

// ── film modal (iframe mounted on demand so audio stops on close) ──
(() => {
  const m = $('#filmModal'), fr = $('#filmFrame');
  const open = () => { fr.innerHTML = '<iframe src="film/index.html" title="Claude Shield 4.4 发布影片" allow="autoplay; fullscreen" allowfullscreen></iframe>'; m.hidden = false; document.body.style.overflow = 'hidden'; $('#filmClose').focus(); };
  const close = () => { m.hidden = true; fr.innerHTML = ''; document.body.style.overflow = ''; };
  $$('[data-film]').forEach((b) => b.addEventListener('click', open));
  $('#filmClose').addEventListener('click', close);
  m.addEventListener('click', (e) => { if (e.target === m) close(); });
  addEventListener('keydown', (e) => { if (e.key === 'Escape' && !m.hidden) close(); });
})();
