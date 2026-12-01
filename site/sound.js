'use strict';
// ─────────────────────────────────────────────────────────────
// claudeshield.cn · Song-Dynasty 9-Card Acoustic Engine + BGM Player
// 1:1 WebAudio DSP port of app/Sources/ShieldCardSounds.swift (0 audio files)
// + drop-in BGM player (prefers authorized `assets/bgm.mp3`, falls back to an
//   original royalty-free hillside breeze & pentatonic piano WebAudio loop).
// ─────────────────────────────────────────────────────────────
window.ShieldSiteAudio = (() => {
  const SR = 44100;
  const PI2 = Math.PI * 2;
  const MUTE_KEY = 'cs-bgm-muted';

  let ctx = null;
  const cardCache = new Map();
  let activeCardSource = null;

  function ensureCtx() {
    if (!ctx) {
      const AC = window.AudioContext || window.webkitAudioContext;
      if (!AC) return null;
      ctx = new AC();
    }
    if (ctx.state === 'suspended') ctx.resume().catch(() => {});
    return ctx;
  }

  // Deterministic PRNG matching ShieldSoundDSP.NoiseRNG
  function makeRNG(seed) {
    let s = (BigInt(seed) || 0x9e3779b97f4a7c15n) & 0xffffffffffffffffn;
    return () => {
      s ^= s >> 12n;
      s ^= (s << 25n) & 0xffffffffffffffffn;
      s ^= s >> 27n;
      const v = (s * 2685821657736338717n) & 0xffffffffffffffffn;
      return Number(v >> 11n) * (2.0 / 9007199254740992.0) - 1.0;
    };
  }

  function makeBiquad(kind, freq, q) {
    const w0 = (PI2 * freq) / SR;
    const cosw = Math.cos(w0);
    const alpha = Math.sin(w0) / (2 * Math.max(0.2, q));
    const a0 = 1 + alpha;
    let b0, b1, b2, a1, a2;
    if (kind === 'lp') {
      b0 = ((1 - cosw) * 0.5) / a0;
      b1 = (1 - cosw) / a0;
      b2 = ((1 - cosw) * 0.5) / a0;
    } else {
      b0 = alpha / a0;
      b1 = 0;
      b2 = -alpha / a0;
    }
    a1 = (-2 * cosw) / a0;
    a2 = (1 - alpha) / a0;
    let x1 = 0, x2 = 0, y1 = 0, y2 = 0;
    return (x) => {
      const y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
      x2 = x1; x1 = x; y2 = y1; y1 = y;
      return y;
    };
  }

  function addTone(buf, start, duration, freq, amp, opts = {}) {
    const endFreq = opts.endFreq ?? freq;
    const attack = opts.attack ?? 0.003;
    const decay = opts.decay ?? 8.0;
    const vibHz = opts.vibratoHz ?? 0;
    const vibDepth = opts.vibratoDepth ?? 0;
    const sIdx = Math.max(0, Math.floor(start * SR));
    const eIdx = Math.min(buf.length, sIdx + Math.floor(duration * SR));
    let phase = 0;
    const denom = Math.max(0.001, duration);
    for (let i = sIdx; i < eIdx; i++) {
      const t = (i - sIdx) / SR;
      const u = t / denom;
      let f = freq + (endFreq - freq) * u;
      if (vibHz > 0) f *= 1 + vibDepth * Math.sin(PI2 * vibHz * t);
      phase += (PI2 * f) / SR;
      const envIn = attack > 0 ? Math.min(1, t / attack) : 1;
      const envOut = Math.exp(-decay * t) * (1 - Math.pow(u, 6));
      buf[i] += Math.sin(phase) * amp * envIn * envOut;
    }
  }

  function addDroplet(buf, start, startFreq, endFreq, duration, amp) {
    const sIdx = Math.max(0, Math.floor(start * SR));
    const eIdx = Math.min(buf.length, sIdx + Math.floor(duration * SR));
    let phase = 0;
    const denom = Math.max(0.001, duration);
    const ratio = endFreq / Math.max(1, startFreq);
    for (let i = sIdx; i < eIdx; i++) {
      const t = (i - sIdx) / SR;
      const u = t / denom;
      const f = startFreq * Math.pow(ratio, Math.pow(u, 0.72));
      phase += (PI2 * f) / SR;
      const env = Math.min(1, t / 0.0015) * Math.exp(-t * 58);
      buf[i] += Math.sin(phase) * amp * env;
    }
  }

  function addFilteredNoise(buf, start, duration, seed, amp, attack, release, filter) {
    const sIdx = Math.max(0, Math.floor(start * SR));
    const eIdx = Math.min(buf.length, sIdx + Math.floor(duration * SR));
    const rng = makeRNG(seed);
    for (let i = sIdx; i < eIdx; i++) {
      const t = (i - sIdx) / SR;
      const rem = duration - t;
      const envIn = attack > 0 ? Math.min(1, t / attack) : 1;
      const envOut = release > 0 ? Math.min(1, Math.max(0, rem / release)) : 1;
      buf[i] += filter(rng()) * amp * (envIn * envIn) * (envOut * envOut);
    }
  }

  // Exact 1:1 recipes from app/Sources/ShieldCardSounds.swift (LV.1 .. LV.9)
  function renderCardPCM(level) {
    let buf;
    switch (level) {
      case 1: {
        buf = new Float32Array(Math.floor(0.86 * SR));
        addFilteredNoise(buf, 0, 0.72, 1101, 0.20, 0.08, 0.36, makeBiquad('bp', 560, 0.85));
        addTone(buf, 0.02, 0.78, 740.0, 0.44, { attack: 0.0025, decay: 4.5 });
        addTone(buf, 0.02, 0.50, 1496.0, 0.18, { attack: 0.002, decay: 7.5 });
        addTone(buf, 0.02, 0.30, 2260.0, 0.08, { attack: 0.0015, decay: 12.0 });
        const crack = makeBiquad('bp', 2900, 2.0);
        addFilteredNoise(buf, 0.24, 0.015, 1102, 0.26, 0.001, 0.011, crack);
        addFilteredNoise(buf, 0.44, 0.012, 1103, 0.18, 0.001, 0.009, crack);
        break;
      }
      case 2: {
        buf = new Float32Array(Math.floor(1.15 * SR));
        addFilteredNoise(buf, 0, 1.12, 2201, 0.56, 0.14, 0.44, makeBiquad('bp', 2700, 0.62));
        addFilteredNoise(buf, 0.02, 1.06, 2202, 0.34, 0.16, 0.42, makeBiquad('bp', 1180, 0.72));
        addDroplet(buf, 0.10, 740, 1580, 0.050, 0.52);
        addDroplet(buf, 0.31, 1060, 1980, 0.042, 0.44);
        addDroplet(buf, 0.55, 620, 1340, 0.054, 0.48);
        addDroplet(buf, 0.79, 880, 1740, 0.044, 0.36);
        addTone(buf, 0.12, 0.76, 587.33, 0.14, { attack: 0.018, decay: 4.2 });
        addTone(buf, 0.34, 0.68, 880.0, 0.11, { attack: 0.018, decay: 4.8 });
        break;
      }
      case 3: {
        buf = new Float32Array(Math.floor(0.96 * SR));
        addFilteredNoise(buf, 0, 0.84, 3301, 0.24, 0.14, 0.42, makeBiquad('bp', 1800, 1.4));
        addTone(buf, 0.03, 0.78, 880.0, 0.36, { attack: 0.002, decay: 4.4 });
        addTone(buf, 0.03, 0.48, 1760.0, 0.14, { attack: 0.0015, decay: 8.0 });
        addTone(buf, 0.19, 0.70, 1318.51, 0.32, { attack: 0.002, decay: 4.8 });
        addTone(buf, 0.19, 0.40, 2637.02, 0.10, { attack: 0.0015, decay: 10.0 });
        break;
      }
      case 4: {
        buf = new Float32Array(Math.floor(0.92 * SR));
        addTone(buf, 0.015, 0.032, 3240, 0.28, { endFreq: 3060, attack: 0.0005, decay: 105 });
        addTone(buf, 0.075, 0.028, 4180, 0.24, { endFreq: 3940, attack: 0.0005, decay: 120 });
        addTone(buf, 0.135, 0.024, 3680, 0.18, { endFreq: 3480, attack: 0.0005, decay: 130 });
        addTone(buf, 0.04, 0.82, 659.25, 0.38, { attack: 0.003, decay: 4.2 });
        addTone(buf, 0.04, 0.52, 1318.51, 0.15, { attack: 0.002, decay: 7.2 });
        addTone(buf, 0.14, 0.72, 987.77, 0.34, { attack: 0.003, decay: 4.5 });
        addTone(buf, 0.14, 0.42, 1975.53, 0.11, { attack: 0.002, decay: 8.5 });
        break;
      }
      case 5: {
        buf = new Float32Array(Math.floor(1.04 * SR));
        addTone(buf, 0, 0.98, 196.0, 0.34, { attack: 0.05, decay: 3.0 });
        addTone(buf, 0.02, 0.92, 293.66, 0.24, { attack: 0.05, decay: 3.4 });
        [[0.06, 1567.98, 0.20], [0.16, 1760.0, 0.22], [0.26, 2093.0, 0.20], [0.37, 2349.32, 0.18], [0.49, 2637.02, 0.15], [0.62, 3135.96, 0.11]]
          .forEach(([t, f, a]) => addTone(buf, t, 0.36, f, a, { attack: 0.004, decay: 8.5 }));
        break;
      }
      case 6: {
        buf = new Float32Array(Math.floor(1.02 * SR));
        addFilteredNoise(buf, 0, 0.96, 6601, 0.34, 0.14, 0.42, makeBiquad('bp', 820, 0.62));
        addTone(buf, 0.01, 0.56, 112, 0.54, { endFreq: 60, attack: 0.004, decay: 6.2 });
        addTone(buf, 0.04, 0.88, 220.0, 0.30, { attack: 0.008, decay: 3.8 });
        addTone(buf, 0.04, 0.76, 329.63, 0.22, { attack: 0.010, decay: 4.5 });
        break;
      }
      case 7: {
        buf = new Float32Array(Math.floor(1.10 * SR));
        addFilteredNoise(buf, 0, 1.06, 7701, 0.46, 0.22, 0.46, makeBiquad('lp', 580, 0.80));
        addTone(buf, 0.08, 0.48, 440.0, 0.30, { endFreq: 432.0, attack: 0.04, decay: 4.0, vibratoHz: 5.2, vibratoDepth: 0.008 });
        addTone(buf, 0.30, 0.72, 392.0, 0.34, { endFreq: 388.0, attack: 0.035, decay: 3.4, vibratoHz: 4.8, vibratoDepth: 0.009 });
        addTone(buf, 0.30, 0.50, 784.0, 0.11, { attack: 0.030, decay: 5.8 });
        break;
      }
      case 8: {
        buf = new Float32Array(Math.floor(1.06 * SR));
        addTone(buf, 0.01, 0.96, 261.63, 0.38, { attack: 0.003, decay: 3.4 });
        addTone(buf, 0.01, 0.66, 523.25, 0.18, { attack: 0.002, decay: 5.4 });
        addTone(buf, 0.01, 0.44, 779.6, 0.10, { attack: 0.002, decay: 8.0 });
        addTone(buf, 0.16, 0.84, 392.0, 0.36, { attack: 0.003, decay: 3.6 });
        addTone(buf, 0.16, 0.56, 784.0, 0.16, { attack: 0.002, decay: 5.8 });
        addTone(buf, 0.32, 0.68, 523.25, 0.24, { attack: 0.003, decay: 4.2 });
        break;
      }
      default: {
        buf = new Float32Array(Math.floor(1.10 * SR));
        addFilteredNoise(buf, 0, 0.84, 9901, 0.18, 0.16, 0.44, makeBiquad('bp', 2250, 1.1));
        addTone(buf, 0.01, 0.98, 587.33, 0.34, { attack: 0.003, decay: 3.4 });
        addTone(buf, 0.12, 0.90, 880.0, 0.36, { attack: 0.003, decay: 3.5 });
        addTone(buf, 0.24, 0.82, 1174.66, 0.34, { attack: 0.003, decay: 3.6 });
        addTone(buf, 0.36, 0.68, 1318.51, 0.22, { attack: 0.004, decay: 4.2 });
        addTone(buf, 0.24, 0.52, 2349.32, 0.11, { attack: 0.002, decay: 6.5 });
        break;
      }
    }
    // Gentle peak normalize + soft clip
    let peak = 0;
    for (let i = 0; i < buf.length; i++) { const a = Math.abs(buf[i]); if (a > peak) peak = a; }
    const scale = peak > 0.86 ? 0.86 / peak : 1;
    for (let i = 0; i < buf.length; i++) buf[i] = Math.tanh(buf[i] * scale * 1.05);
    return buf;
  }

  function playCard(level) {
    const ac = ensureCtx();
    if (!ac) return;
    const lv = Math.max(1, Math.min(9, Number(level) || 1));
    let audioBuf = cardCache.get(lv);
    if (!audioBuf) {
      const pcm = renderCardPCM(lv);
      audioBuf = ac.createBuffer(1, pcm.length, SR);
      audioBuf.copyToChannel(pcm, 0);
      cardCache.set(lv, audioBuf);
    }
    if (activeCardSource) {
      try { activeCardSource.stop(); } catch {}
      activeCardSource = null;
    }
    const src = ac.createBufferSource();
    src.buffer = audioBuf;
    const gain = ac.createGain();
    gain.gain.value = 0.55;
    src.connect(gain);
    gain.connect(ac.destination);
    activeCardSource = src;
    src.onended = () => { if (activeCardSource === src) activeCardSource = null; };
    src.start();
  }

  // ── BGM Player: prefers authorized `assets/bgm.mp3`, else serene royalty-free hillside ambient ──
  let bgmPlaying = false;
  let bgmDuckedByFilm = false;
  let userMuted = localStorage.getItem(MUTE_KEY) === '1';
  let fileAudio = null;
  let fileAvailable = null; // null=untested, true=mp3 ok, false=use WebAudio ambient
  let ambientTimer = null;
  let ambientMaster = null;
  let ambientStep = 0;
  let bgmBtn = null;

  function syncBtn() {
    if (!bgmBtn) return;
    bgmBtn.classList.toggle('playing', bgmPlaying && !bgmDuckedByFilm);
    bgmBtn.setAttribute('aria-pressed', String(bgmPlaying && !bgmDuckedByFilm));
    bgmBtn.title = bgmPlaying ? '暂停背景音乐' : '播放背景音乐';
  }

  // Original royalty-free G-major pentatonic hillside piano + breeze ambience
  const AMBIENT_CHORDS = [
    [196.0, 293.66, 392.0, 493.88, 587.33, 783.99],   // Gmaj9
    [164.81, 246.94, 329.63, 392.0, 493.88, 739.99],  // Em9
    [130.81, 196.0, 261.63, 329.63, 493.88, 587.33],  // Cmaj9
    [146.83, 220.0, 293.66, 369.99, 440.0, 659.25],   // Dadd9
  ];
  const ARP = [0, 2, 4, 5, 4, 3, 2, 4];

  function startAmbientLoop() {
    const ac = ensureCtx();
    if (!ac) return false;
    stopAmbientLoop();
    ambientMaster = ac.createGain();
    ambientMaster.gain.setValueAtTime(0.0001, ac.currentTime);
    ambientMaster.gain.exponentialRampToValueAtTime(0.16, ac.currentTime + 1.4);
    ambientMaster.connect(ac.destination);

    const playNote = () => {
      if (!bgmPlaying || bgmDuckedByFilm || !ambientMaster || !ctx) return;
      const now = ctx.currentTime;
      const bar = Math.floor(ambientStep / ARP.length) % AMBIENT_CHORDS.length;
      const chord = AMBIENT_CHORDS[bar];
      const idx = ARP[ambientStep % ARP.length];
      const freq = chord[idx];

      // Warm piano-like fundamental + soft 2nd harmonic
      const osc = ctx.createOscillator();
      const osc2 = ctx.createOscillator();
      const g = ctx.createGain();
      osc.type = 'triangle';
      osc2.type = 'sine';
      osc.frequency.setValueAtTime(freq, now);
      osc2.frequency.setValueAtTime(freq * 2, now);
      const g2 = ctx.createGain();
      g2.gain.value = 0.22;

      g.gain.setValueAtTime(0.0001, now);
      g.gain.linearRampToValueAtTime(idx === 0 ? 0.28 : 0.19, now + 0.025);
      g.gain.exponentialRampToValueAtTime(0.0001, now + 2.8);

      osc.connect(g);
      osc2.connect(g2);
      g2.connect(g);
      g.connect(ambientMaster);
      osc.start(now);
      osc2.start(now);
      osc.stop(now + 2.9);
      osc2.stop(now + 2.9);

      // Gentle bass pad on beat 0 of each bar
      if (ambientStep % ARP.length === 0) {
        const pad = ctx.createOscillator();
        const pg = ctx.createGain();
        pad.type = 'sine';
        pad.frequency.setValueAtTime(chord[0] * 0.5, now);
        pg.gain.setValueAtTime(0.0001, now);
        pg.gain.linearRampToValueAtTime(0.24, now + 0.9);
        pg.gain.exponentialRampToValueAtTime(0.0001, now + 4.4);
        pad.connect(pg);
        pg.connect(ambientMaster);
        pad.start(now);
        pad.stop(now + 4.5);
      }
      ambientStep++;
    };

    playNote();
    ambientTimer = setInterval(playNote, 560);
    return true;
  }

  function stopAmbientLoop() {
    if (ambientTimer) { clearInterval(ambientTimer); ambientTimer = null; }
    if (ambientMaster && ctx) {
      try {
        ambientMaster.gain.cancelScheduledValues(ctx.currentTime);
        ambientMaster.gain.setTargetAtTime(0.0001, ctx.currentTime, 0.12);
      } catch {}
      const old = ambientMaster;
      ambientMaster = null;
      setTimeout(() => { try { old.disconnect(); } catch {} }, 450);
    }
  }

  function fadeAudioVolume(audio, target, ms = 900) {
    const start = audio.volume;
    const t0 = performance.now();
    const tick = (t) => {
      const k = Math.min(1, (t - t0) / ms);
      audio.volume = Math.max(0, Math.min(1, start + (target - start) * k));
      if (k < 1 && !audio.paused) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }

  async function probeBGMFile() {
    if (fileAvailable !== null) return fileAvailable;
    try {
      const r = await fetch('assets/bgm.mp3', { method: 'HEAD', cache: 'no-store' });
      fileAvailable = r.ok;
    } catch {
      fileAvailable = false;
    }
    return fileAvailable;
  }

  async function startBGM() {
    if (bgmPlaying || bgmDuckedByFilm) return true;
    const hasFile = await probeBGMFile();
    if (hasFile) {
      if (!fileAudio) {
        fileAudio = new Audio('assets/bgm.mp3');
        fileAudio.loop = true;
        fileAudio.preload = 'auto';
        fileAudio.volume = 0.01;
      }
      try {
        await fileAudio.play();
        bgmPlaying = true;
        fadeAudioVolume(fileAudio, 0.34, 1200);
        syncBtn();
        return true;
      } catch {
        return false; // blocked by browser autoplay policy until first gesture
      }
    }
    // WebAudio fallback
    const ac = ensureCtx();
    if (!ac || ac.state === 'suspended') return false;
    bgmPlaying = true;
    startAmbientLoop();
    syncBtn();
    return true;
  }

  function stopBGM() {
    bgmPlaying = false;
    if (fileAudio) {
      try { fileAudio.pause(); } catch {}
    }
    stopAmbientLoop();
    syncBtn();
  }

  function setFilmDucking(active) {
    bgmDuckedByFilm = active;
    if (active) {
      if (fileAudio && !fileAudio.paused) fileAudio.pause();
      stopAmbientLoop();
    } else if (bgmPlaying && !userMuted) {
      if (fileAvailable && fileAudio) {
        fileAudio.play().then(() => fadeAudioVolume(fileAudio, 0.34, 600)).catch(() => {});
      } else {
        startAmbientLoop();
      }
    }
    syncBtn();
  }

  function initBGM(buttonEl) {
    bgmBtn = buttonEl;
    syncBtn();

    if (bgmBtn) {
      bgmBtn.addEventListener('click', async () => {
        if (bgmPlaying) {
          userMuted = true;
          localStorage.setItem(MUTE_KEY, '1');
          stopBGM();
        } else {
          userMuted = false;
          localStorage.setItem(MUTE_KEY, '0');
          ensureCtx();
          await startBGM();
        }
      });
    }

    if (!userMuted) {
      // Attempt immediate autoplay; if blocked by browser policy, start seamlessly on first gesture.
      startBGM().then((ok) => {
        if (ok) return;
        const unlock = async () => {
          if (userMuted || bgmPlaying || bgmDuckedByFilm) { cleanup(); return; }
          ensureCtx();
          const started = await startBGM();
          if (started) cleanup();
        };
        const cleanup = () => {
          ['pointerdown', 'keydown', 'touchstart'].forEach((ev) => removeEventListener(ev, unlock, true));
        };
        ['pointerdown', 'keydown', 'touchstart'].forEach((ev) => addEventListener(ev, unlock, { capture: true, passive: true }));
      });
    }
  }

  return { playCard, initBGM, setFilmDucking };
})();
