'use strict';
// ─────────────────────────────────────────────────────────────
// claudeshield.cn · interactions (vanilla, no dependencies)
// ─────────────────────────────────────────────────────────────
const RM = matchMedia('(prefers-reduced-motion: reduce)').matches;
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const DPR = Math.min(devicePixelRatio || 1, 2);
const css = (v) => getComputedStyle(document.documentElement).getPropertyValue(v).trim();
let THEME = {};
const readTheme = () => { THEME = { field: css('--field'), jade: css('--jade'), red: css('--red'), ink: css('--ink'), mute: css('--mute'), surf: css('--surf'), line: css('--line2'), light: document.documentElement.dataset.theme === 'light' }; };
readTheme();

// theme toggle (persists; default follows the system)
$('#themeBtn').addEventListener('click', () => {
  const next = document.documentElement.dataset.theme === 'light' ? 'dark' : 'light';
  document.documentElement.dataset.theme = next; localStorage.setItem('cs-theme', next); readTheme();
});
matchMedia('(prefers-color-scheme: light)').addEventListener('change', (e) => {
  if (localStorage.getItem('cs-theme')) return;
  document.documentElement.dataset.theme = e.matches ? 'light' : 'dark'; readTheme();
});

// nav
const nav = $('#nav');
const onScroll = () => nav.classList.toggle('scrolled', scrollY > 12);
addEventListener('scroll', onScroll, { passive: true }); onScroll();

// reveal with sibling stagger
const io = new IntersectionObserver((es) => es.forEach((e) => { if (e.isIntersecting) { e.target.classList.add('in'); io.unobserve(e.target); } }), { rootMargin: '0px 0px -6% 0px' });
$$('.reveal').forEach((el) => {
  const sib = [...el.parentElement.children].filter((c) => c.classList.contains('reveal'));
  el.style.setProperty('--d', `${Math.min(sib.indexOf(el), 6) * 0.06}s`);
  io.observe(el);
});

// count-up
$$('[data-count]').forEach((el) => {
  const n = +el.dataset.count; if (RM) return;
  const o = new IntersectionObserver(([e]) => {
    if (!e.isIntersecting) return; o.disconnect();
    const t0 = performance.now();
    const step = (t) => { const k = Math.min(1, (t - t0) / 1000); el.textContent = Math.round(n * (1 - Math.pow(1 - k, 3))); if (k < 1) requestAnimationFrame(step); };
    requestAnimationFrame(step);
  });
  o.observe(el);
});

function loopWhileVisible(el, fn) {
  let on = false, raf = 0;
  const tick = (t) => { fn(t); if (on) raf = requestAnimationFrame(tick); };
  new IntersectionObserver(([e]) => { on = e.isIntersecting; cancelAnimationFrame(raf); if (on) raf = requestAnimationFrame(tick); }).observe(el);
  if (RM) requestAnimationFrame(() => fn(0));
}
function sizeCanvas(cv, g) { const w = cv.clientWidth, h = cv.clientHeight; cv.width = w * DPR; cv.height = h * DPR; g.setTransform(DPR, 0, 0, DPR, 0, 0); return [w, h]; }

// hero light field: subtle ambient packets drifting toward the right-side product stage
(() => {
  const cv = $('#field'), g = cv.getContext('2d');
  let [w, h] = sizeCanvas(cv, g);
  addEventListener('resize', () => { [w, h] = sizeCanvas(cv, g); });
  const P = Array.from({ length: 30 }, () => ({ s: Math.random(), lane: Math.random() * 2 - 1, v: 0.028 + Math.random() * 0.042, bad: Math.random() < 0.1 }));
  loopWhileVisible(cv, (t) => {
    g.clearRect(0, 0, w, h);
    const wide = w > 1040, cx = wide ? w * 0.72 : w * 0.5, cy = wide ? h * 0.5 : h * 0.74, x0 = w * 1.06, F = THEME.field, tt = t / 1000;
    for (const p of P) {
      const k = (p.s + tt * p.v) % 1, e = k * k * (3 - 2 * k), u = 1 - e;
      const x = u * u * x0 + 2 * u * e * (cx + w * 0.18) + e * e * cx;
      const y = u * u * (cy + p.lane * h * 0.42) + 2 * u * e * (cy + p.lane * h * 0.18) + e * e * cy;
      const a = Math.sin(k * Math.PI) * (p.bad && k > 0.78 ? 0 : 1) * 0.44, col = p.bad ? '245,165,36' : F;
      g.fillStyle = `rgba(${col},${a})`; g.beginPath(); g.arc(x, y, 1.4, 0, 7); g.fill();
      g.fillStyle = `rgba(${col},${a * 0.14})`; g.beginPath(); g.arc(x, y, 4.8, 0, 7); g.fill();
    }
  });
})();

// smooth scroll-linked motion: hero window tilts subtly with pointer and settles flat as you scroll
(() => {
  if (RM) return;
  const tilt = $('#hvTilt'), scaleEls = $$('[data-sl="scale"]'), zoomEls = $$('[data-sl="zoom"]');
  const clamp01 = (x) => Math.max(0, Math.min(1, x)), E3 = (t) => 1 - Math.pow(1 - t, 3);
  const prog = (el, from = 1, to = 0.35) => { const r = el.getBoundingClientRect(), vh = innerHeight; return clamp01((vh * from - r.top) / (vh * (from - to))); };
  let mx = 0, my = 0, cx = 0, cy = 0, sy = scrollY;
  addEventListener('pointermove', (e) => { mx = e.clientX / innerWidth - 0.5; my = e.clientY / innerHeight - 0.5; }, { passive: true });
  const tick = () => {
    cx += (mx - cx) * 0.06; cy += (my - cy) * 0.06; sy += (scrollY - sy) * 0.14;
    const k = clamp01(sy / 520), wide = innerWidth > 1040;
    if (tilt) {
      const ry = wide ? -6 * (1 - k) + cx * 3.5 : cx * 2.5;
      const rx = 3 * (1 - k) - cy * 2.6;
      tilt.style.transform = `rotateY(${ry.toFixed(2)}deg) rotateX(${rx.toFixed(2)}deg) translate3d(0, ${(-k * 20).toFixed(1)}px, 0)`;
    }
    for (const el of scaleEls) { const p = E3(prog(el)); el.style.transform = `translate3d(0, ${(1 - p) * 48}px, 0) scale(${0.92 + 0.08 * p})`; }
    for (const el of zoomEls) { const p = E3(prog(el.parentElement, 1, 0.2)); el.style.transform = `scale(${1.12 - 0.12 * p})`; }
    requestAnimationFrame(tick);
  };
  tick();
})();

$$('.cell, .dl-stage').forEach((c) => c.addEventListener('pointermove', (e) => { const r = c.getBoundingClientRect(); c.style.setProperty('--mx', `${e.clientX - r.left}px`); c.style.setProperty('--my', `${e.clientY - r.top}px`); }));

// 0ms gate demo: flow → drift trip → re-verify (6.5 s loop)
(() => {
  const cv = $('#gateViz'), g = cv.getContext('2d'), stat = $('#gateStatus'), txt = $('span', stat);
  let [w, h] = sizeCanvas(cv, g), last = '';
  addEventListener('resize', () => { [w, h] = sizeCanvas(cv, g); });
  const box = (x, y, label) => {
    g.beginPath(); g.roundRect(x - 64, y - 22, 128, 44, 12); g.fillStyle = THEME.surf; g.fill(); g.strokeStyle = THEME.line; g.lineWidth = 1; g.stroke();
    g.fillStyle = THEME.ink; g.font = '600 13px -apple-system, "PingFang SC", sans-serif'; g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillText(label, x, y + 1);
  };
  loopWhileVisible(cv, (t) => {
    const c = (t / 1000) % 6.5, trip = c > 3.4 && c < 5.2, y = h / 2, gx = w / 2;
    const state = trip ? 'trip' : c >= 5.2 ? 'back' : 'ok';
    if (state !== last) { last = state; stat.classList.toggle('trip', trip); txt.textContent = trip ? '出口漂移 · 已断流' : state === 'back' ? '重新核验 · 放行' : '已核验 · 放行'; }
    g.clearRect(0, 0, w, h);
    const col = trip ? THEME.red : THEME.jade, rgb = trip ? '216,66,74' : THEME.field;
    g.fillStyle = `rgba(${rgb},0.25)`; g.fillRect(80, y - 0.5, w - 160, 1);
    for (let i = 0; i < 24; i++) {
      const lane = ((i % 3) - 1) * 12, ph = ((t / 1000) * 0.32 + i / 24) % 1;
      let x = 110 + ph * (w - 220), a = 1, pc = THEME.field;
      if (trip) { if (x < gx) { x = Math.min(x, gx - 14); pc = '216,66,74'; a = Math.max(0, 1 - (c - 3.4) * 1.2); } else a = Math.max(0, 1 - (c - 3.4) * 4); }
      g.fillStyle = `rgba(${pc},${a})`; g.beginPath(); g.arc(x, y + lane, 2.3, 0, 7); g.fill();
      g.fillStyle = `rgba(${pc},${a * 0.14})`; g.beginPath(); g.arc(x, y + lane, 8, 0, 7); g.fill();
    }
    const gl = g.createLinearGradient(gx, y - 70, gx, y + 70); gl.addColorStop(0, `rgba(${rgb},0)`); gl.addColorStop(0.5, col); gl.addColorStop(1, `rgba(${rgb},0)`);
    g.fillStyle = gl; g.fillRect(gx - (trip ? 3 : 1.5), y - 70, trip ? 6 : 3, 140);
    const rg = g.createRadialGradient(gx, y, 0, gx, y, trip ? 110 : 64); rg.addColorStop(0, `rgba(${rgb},${trip ? 0.3 : 0.18})`); rg.addColorStop(1, `rgba(${rgb},0)`);
    g.fillStyle = rg; g.fillRect(gx - 120, y - 120, 240, 240);
    box(90, y, 'Claude'); box(w - 90, y, '已核验出口');
    g.fillStyle = col; g.font = '600 11px "SF Mono", Menlo, monospace'; g.textAlign = 'center'; g.fillText(trip ? 'CLOSED · 0 ms' : 'OPEN', gx, y - 84);
  });
})();

// product tabs
(() => {
  const img = $('#shotImg'), tabs = $$('.tabs button'), we = $('#winEvents');
  const TIERS = [[1, '秉烛巡夜'], [2, '听雨司更'], [3, '寒梅守岁'], [4, '天青执盾'], [5, '曜变观星'], [6, '千仞镇岳'], [7, '赤壁横江'], [8, '坐镇江山'], [9, '海晏河清']];
  $('#weRoad').innerHTML = TIERS.map(([L, t]) => `<li class="${L < 4 ? 'ok' : L === 4 ? 'cur' : ''}"><i>${L < 4 ? '✓' : L === 4 ? '●' : L}</i>LV.${L}<small>${t}</small></li>`).join('');
  let drawn = false;
  const drawCard = () => { if (drawn) return; drawn = true; const cv = $('#weCard'); cv.width = 292 * DPR * 1.5; cv.height = 183 * DPR * 1.5; paintGuardianCard(cv.getContext('2d'), cv.width, cv.height, 4, 'NO.0001', '主力身份'); };
  tabs.forEach((b) => b.addEventListener('click', () => {
    tabs.forEach((x) => x.setAttribute('aria-selected', String(x === b)));
    if (b.dataset.shot === 'win-events') {
      drawCard(); img.hidden = true; we.hidden = false; we.classList.add('swap');
      requestAnimationFrame(() => requestAnimationFrame(() => we.classList.remove('swap')));
      return;
    }
    we.hidden = true; img.hidden = false;
    img.classList.add('swap');
    const next = new Image(); next.src = `assets/${b.dataset.shot}.jpg`;
    next.decode().catch(() => {}).then(() => { img.src = next.src; img.alt = b.textContent; requestAnimationFrame(() => img.classList.remove('swap')); });
  }));
})();

// Guardian Pass — app's card painter shared with the film
(() => {
  const INFO = { 1: ['烛影摇红', '一灯如豆，长夜可守'], 2: ['雨丝流光', '小楼一夜听春雨'], 3: ['暗香浮动', '疏影横斜水清浅'], 4: ['云破天光', '雨过天青云破处'], 5: ['曜变虹彩', '人间有味是清欢'],
    6: ['山岚出岫', '千仞壁立，风雨不移'], 7: ['月涌大江', '惟江上之清风，与山间之明月'], 8: ['泥金闪烁', '江山如画，一时多少豪杰'], 9: ['瑞鹤流金', '仙禽告瑞忽来仪'] };
  const REALMS = [['初境 · 守一隅', [1, 2, 3]], ['中境 · 御八方', [4, 5, 6]], ['上境 · 镇山河', [7, 8, 9]]];
  const SERIAL = 'NO.0001', HOLDER = '主力身份';
  const draw = (cv, L, opts) => { const g = cv.getContext('2d'); g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, cv.width, cv.height); paintGuardianCard(g, cv.width, cv.height, L, SERIAL, HOLDER, opts); };
  const hero = $('#heroCard'), wrap = $('#realms');
  hero.width = 588 * DPR; hero.height = 368 * DPR;
  let cur = 9;
  REALMS.forEach(([name, lvs]) => {
    const r = document.createElement('div'); r.className = 'realm';
    r.innerHTML = `<h5>${name}</h5><div class="thumbs"></div>`;
    lvs.forEach((L) => {
      const b = document.createElement('button'); b.className = 'thumb'; b.dataset.lv = L; b.setAttribute('aria-pressed', String(L === cur)); b.setAttribute('aria-label', `LV.${L} ${EDITIONS[L - 1][1]}`);
      const c = document.createElement('canvas'); c.width = 147 * DPR * 1.2; c.height = 92 * DPR * 1.2; b.appendChild(c); draw(c, L);
      b.addEventListener('click', () => select(L, true));
      $('.thumbs', r).appendChild(b);
    });
    wrap.appendChild(r);
  });
  function select(L, withSound = false) {
    cur = L; draw(hero, L);
    $$('.thumb').forEach((b) => b.setAttribute('aria-pressed', String(+b.dataset.lv === L)));
    const [, title, edition] = EDITIONS[L - 1], [light, quote] = INFO[L];
    $('#ciLv').textContent = `LV.${L} · ${REALMS[Math.floor((L - 1) / 3)][0].split(' · ')[0]}`;
    $('#ciTitle').textContent = title; $('#ciEd').textContent = `${edition} · ${light}`; $('#ciQuote').textContent = quote;
    if (withSound && window.ShieldSiteAudio) window.ShieldSiteAudio.playCard(L);
    if (!RM) $('#card3d').animate([{ opacity: 0.4, transform: 'translateY(8px)' }, { opacity: 1, transform: 'none' }], { duration: 450, easing: 'cubic-bezier(.2,.7,.1,1)' });
  }
  select(9, false);
  const card = $('#card3d');
  card.addEventListener('click', () => { if (window.ShieldSiteAudio) window.ShieldSiteAudio.playCard(cur); });
  $('#cardSoundBtn')?.addEventListener('click', () => { if (window.ShieldSiteAudio) window.ShieldSiteAudio.playCard(cur); });
  let hover = false, nx = 0, ny = 0, raf = 0;
  const frame = (t) => { draw(hero, cur, { hover, nx, ny, t: t / 1000 }); if (hover) raf = requestAnimationFrame(frame); };
  card.addEventListener('pointerenter', () => { if (RM) return; hover = true; cancelAnimationFrame(raf); raf = requestAnimationFrame(frame); });
  card.addEventListener('pointermove', (e) => {
    if (RM) return;
    const r = card.getBoundingClientRect(); nx = Math.max(-1, Math.min(1, ((e.clientX - r.left) / r.width) * 2 - 1)); ny = Math.max(-1, Math.min(1, ((e.clientY - r.top) / r.height) * 2 - 1));
    card.style.transform = `scale(1.022) rotateX(${-ny * 6.5}deg) rotateY(${nx * 8.5}deg)`;
    card.style.boxShadow = `${nx * -6}px 13px 24px ${FINISH[cur][2]}47`;
  });
  card.addEventListener('pointerleave', () => { hover = false; cancelAnimationFrame(raf); card.style.transform = ''; card.style.boxShadow = ''; draw(hero, cur); });
})();

// terminal
(() => {
  const pre = $('#term');
  const L = [['claude-shield detect', '探测代理与出口'], ['claude-shield purify', '空间净尘体检'], ['claude-shield purity', '纯净度体检'], ['claude-shield patrol', '安全巡检'], ['claude-shield profile list', '身份空间'], ['claude-shield uninstall', '一键还原']];
  const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;');
  const line = ([c, m]) => `<span class="p">$</span> ${esc(c)}  <span class="c"># ${esc(m)}</span>\n`;
  if (RM) { pre.innerHTML = L.map(line).join(''); return; }
  let started = false;
  new IntersectionObserver(([e]) => {
    if (!e.isIntersecting || started) return; started = true;
    let li = 0, ci = 0, out = '';
    const step = () => {
      if (li >= L.length) { pre.innerHTML = out + '<span class="p">$</span> <span class="cur"></span>'; return; }
      const [c] = L[li];
      if (ci < c.length) { ci++; pre.innerHTML = out + `<span class="p">$</span> ${esc(c.slice(0, ci))}<span class="cur"></span>`; setTimeout(step, 22 + Math.random() * 30); }
      else { out += line(L[li]); li++; ci = 0; setTimeout(step, 420); }
    };
    step();
  }, { threshold: 0.4 }).observe(pre);
})();

// copy
$$('.copy').forEach((b) => b.addEventListener('click', async () => {
  const prev = b.dataset.label || (b.dataset.label = b.textContent);
  try { await navigator.clipboard.writeText(b.dataset.copy); b.textContent = '已复制'; b.classList.add('done'); } catch { b.textContent = '请手动复制'; }
  setTimeout(() => { b.textContent = prev; b.classList.remove('done'); }, 1600);
}));

// 4-OS detection: single smart Hero primary CTA + unified switchable Download stage + SHA drawer
(() => {
  const ua = String(navigator.userAgent || '').toLowerCase();
  const plat = String((navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || ua).toLowerCase();
  const isAndroid = ua.includes('android');
  const isIos = /iphone|ipad|ipod/.test(ua) || (plat.includes('mac') && navigator.maxTouchPoints > 1);
  const detectedOs = isAndroid ? 'android' : isIos ? 'ios' : plat.includes('win') ? 'win' : 'mac';

  const HERO_OS = {
    mac: {
      label: '下载 macOS 版',
      href: 'https://github.com/luvio-arlan/claude-shield/releases/download/v5.0.9/Claude-Shield-v5.0.9-macOS-arm64.dmg',
      icon: '<svg viewBox="0 0 24 24" width="17" height="17"><path fill="currentColor" d="M16.37 12.6c-.02-2.3 1.88-3.4 1.96-3.45-1.07-1.56-2.73-1.78-3.32-1.8-1.41-.14-2.76.83-3.48.83-.72 0-1.82-.81-3-.79-1.54.02-2.97.9-3.76 2.28-1.6 2.78-.41 6.9 1.15 9.15.76 1.1 1.67 2.34 2.86 2.3 1.15-.05 1.58-.74 2.97-.74s1.78.74 3 .72c1.24-.02 2.02-1.12 2.78-2.23.87-1.28 1.23-2.52 1.25-2.58-.03-.01-2.39-.92-2.41-3.69zM14.1 5.86c.63-.77 1.06-1.83.94-2.9-.91.04-2.02.61-2.67 1.37-.58.67-1.1 1.76-.96 2.8 1.02.08 2.06-.52 2.69-1.27z"/></svg>',
    },
    win: {
      label: '下载 Windows 版',
      href: 'https://github.com/luvio-arlan/claude-shield/releases/download/v5.0.9/Claude-Shield-v5.0.9-Windows-x64-Setup.exe',
      icon: '<svg viewBox="0 0 24 24" width="15" height="15"><path fill="currentColor" d="M3 5.55 10.95 4.4v7.15H3V5.55zm8.9-1.28L21 3v8.55h-9.1V4.27zM3 12.45h7.95v7.15L3 18.45v-6zm8.9 0H21V21l-9.1-1.27v-7.28z"/></svg>',
    },
    android: {
      label: '下载 Android (.apk)',
      href: 'https://github.com/luvio-arlan/claude-shield/releases/download/v5.0.9/Claude-Shield-v5.0.9-Android.apk',
      icon: '<svg viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="M17.6 9.48 19.44 6.3a.45.45 0 0 0-.78-.45l-1.87 3.24a11.3 11.3 0 0 0-9.58 0L5.34 5.85a.45.45 0 1 0-.78.45L6.4 9.48A10.6 10.6 0 0 0 1 18.5h22a10.6 10.6 0 0 0-5.4-9.02zM7 15.25a1.25 1.25 0 1 1 0-2.5 1.25 1.25 0 0 1 0 2.5zm10 0a1.25 1.25 0 1 1 0-2.5 1.25 1.25 0 0 1 0 2.5z"/></svg>',
    },
    ios: {
      label: '下载 iOS (.ipa)',
      href: 'https://github.com/luvio-arlan/claude-shield/releases/download/v5.0.9/Claude-Shield-v5.0.9-iOS-unsigned.ipa',
      icon: '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="7" y="2.5" width="10" height="19" rx="2.4"/><path d="M10.5 18.2h3"/></svg>',
    },
  };

  const heroBtn = $('#heroPrimaryBtn'), heroLabel = $('#heroPrimaryLabel'), heroIcon = $('#heroPrimaryIcon');
  const spec = HERO_OS[detectedOs];
  if (heroBtn && spec) {
    heroBtn.href = spec.href;
    if (heroLabel) heroLabel.textContent = spec.label;
    if (heroIcon) heroIcon.innerHTML = spec.icon;
  }

  $$('.hero-platforms [data-jump-os]').forEach((a) => {
    a.classList.toggle('is-current', a.dataset.jumpOs === detectedOs);
  });
  $$('[data-dl-badge]').forEach((b) => { b.hidden = b.dataset.dlBadge !== detectedOs; });

  const sw = $('#dlSwitch');
  const tabs = $$('.dl-switch button');
  const panels = $$('.dl-panel');
  const setOs = (os) => {
    if (sw) sw.dataset.active = os;
    tabs.forEach((t) => t.setAttribute('aria-selected', String(t.dataset.os === os)));
    panels.forEach((p) => {
      const on = p.dataset.osPanel === os;
      p.classList.toggle('is-active', on);
      p.setAttribute('aria-hidden', String(!on));
      p.inert = !on;
    });
  };
  tabs.forEach((t) => t.addEventListener('click', () => setOs(t.dataset.os)));
  $$('[data-jump-os]').forEach((el) => el.addEventListener('click', (e) => {
    if (el.getAttribute('href') === '#download') {
      e.preventDefault();
      setOs(el.dataset.jumpOs || detectedOs);
      $('#download')?.scrollIntoView({ behavior: RM ? 'auto' : 'smooth' });
    }
  }));
  setOs(detectedOs);

  const shaToggle = $('#shaToggle'), shaDrawer = $('#shaDrawer');
  if (shaToggle && shaDrawer) {
    shaToggle.addEventListener('click', () => {
      const open = shaDrawer.hidden;
      shaDrawer.hidden = !open;
      shaToggle.setAttribute('aria-expanded', String(open));
    });
  }
})();

// live deduplicated guardian odometer (same-origin /api/guardian/count; hides cleanly if unreachable)
(() => {
  const heroLive = $('#heroLive'), heroNext = $('#heroNextSerial'), heroOdo = $('[data-odo="hero"]');
  const passStat = $('#passSerialStat'), passLabel = $('#passSerialLabel'), passNextBadge = $('#passNextBadge');
  if (!heroLive || !heroOdo) return;

  const DIGITS = '<span>0</span><span>1</span><span>2</span><span>3</span><span>4</span><span>5</span><span>6</span><span>7</span><span>8</span><span>9</span>';
  const fmtSerial = (n) => `NO.${String(n).padStart(4, '0')}`;

  function renderOdometer(el, value, animateFromZero) {
    const text = Number(value).toLocaleString('en-US');
    const prevText = el.dataset.val || '';
    if (prevText === text) return;
    el.dataset.val = text;
    el.setAttribute('aria-label', `${value} 位守护者`);

    const needsRebuild = el.children.length !== text.length
      || [...text].some((ch, i) => (ch >= '0' && ch <= '9') !== el.children[i].classList.contains('odo-col'));

    if (needsRebuild) {
      el.innerHTML = [...text].map((ch, i) => (ch >= '0' && ch <= '9'
        ? `<span class="odo-col"><span class="odo-strip" style="--od:${Math.min(i, 6) * 40}ms;transform:translateY(${animateFromZero && !RM ? 0 : -Number(ch) * 1.15}em)">${DIGITS}</span></span>`
        : `<span class="odo-sep">${ch}</span>`
      )).join('');
      if (animateFromZero && !RM) {
        requestAnimationFrame(() => requestAnimationFrame(() => {
          [...text].forEach((ch, i) => {
            if (ch >= '0' && ch <= '9') {
              const strip = el.children[i]?.firstElementChild;
              if (strip) strip.style.transform = `translateY(${-Number(ch) * 1.15}em)`;
            }
          });
        }));
      }
      return;
    }

    [...text].forEach((ch, i) => {
      if (ch >= '0' && ch <= '9') {
        const strip = el.children[i]?.firstElementChild;
        if (strip) strip.style.transform = `translateY(${-Number(ch) * 1.15}em)`;
      }
    });
  }

  let passOdo = null, currentTotal = null;
  function applyCount(total, nextSerial) {
    const first = currentTotal === null;
    currentTotal = total;
    heroLive.hidden = false;
    renderOdometer(heroOdo, total, first);
    if (heroNext && nextSerial) heroNext.textContent = `· ${fmtSerial(nextSerial)}`;
    if (passStat) {
      if (!passOdo) {
        passStat.innerHTML = '<span class="odo" data-odo="pass"></span><em class="pf-unit">位</em>';
        passOdo = passStat.firstElementChild;
      }
      renderOdometer(passOdo, total, first);
      if (passLabel) passLabel.textContent = '已领唯一硬件编号';
      if (passNextBadge && nextSerial) passNextBadge.textContent = `下一枚 ${fmtSerial(nextSerial)}`;
    }
  }

  async function refreshCount() {
    if (document.visibilityState === 'hidden') return;
    try {
      const res = await fetch('/api/guardian/count', { cache: 'no-store' });
      if (!res.ok) return;
      const d = await res.json();
      if (typeof d.total === 'number' && d.total >= 1) {
        applyCount(d.total, typeof d.next_serial === 'number' ? d.next_serial : d.total + 1);
      }
    } catch {}
  }

  refreshCount();
  setInterval(refreshCount, 30000);
  document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'visible') refreshCount(); });
})();

// background music
if (window.ShieldSiteAudio) {
  window.ShieldSiteAudio.initBGM($('#bgmBtn'));
}

// film modal (iframe mounted on demand so audio stops on close; ducks BGM while open)
(() => {
  const m = $('#filmModal'), fr = $('#filmFrame');
  const open = () => {
    if (window.ShieldSiteAudio) window.ShieldSiteAudio.setFilmDucking(true);
    fr.innerHTML = '<iframe src="film/index.html" title="Claude Shield 5.0 发布影片" allow="autoplay; fullscreen" allowfullscreen></iframe>';
    m.hidden = false; document.body.style.overflow = 'hidden'; $('#filmClose').focus();
  };
  const close = () => {
    m.hidden = true; fr.innerHTML = ''; document.body.style.overflow = '';
    if (window.ShieldSiteAudio) window.ShieldSiteAudio.setFilmDucking(false);
  };
  $$('[data-film]').forEach((b) => b.addEventListener('click', open));
  $('#filmClose').addEventListener('click', close);
  m.addEventListener('click', (e) => { if (e.target === m) close(); });
  addEventListener('keydown', (e) => { if (e.key === 'Escape' && !m.hidden) close(); });
})();
