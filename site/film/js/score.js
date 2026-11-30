'use strict';
// ───────────────────────────────────────────────────────────────
// Score · light, upbeat, 100% synthesized (WebAudio). F major,
// 120 BPM — every cut in shots.js KNOTS lands on a beat. One event
// table drives realtime playback and the OfflineAudioContext export.
// Event times are OUTPUT seconds; outOf(src) maps storyboard moments.
// ───────────────────────────────────────────────────────────────
const BEAT = 0.5;
const mf = (m) => 440 * Math.pow(2, (m - 69) / 12);
const EVT = [];
const S = (t, f, d = 0) => EVT.push({ t, f, d });

function instruments(ctx, bus) {
  const sr = ctx.sampleRate;
  const NB = cachedBuf('noise', sr, () => {
    const b = ctx.createBuffer(1, sr * 2, sr), d = b.getChannelData(0);
    for (let i = 0; i < d.length; i++) d[i] = hash(i * 0.917 + 3.3) * 2 - 1;
    return b;
  });
  const G = (dest, v = 1) => { const g = ctx.createGain(); g.gain.value = v; g.connect(dest); return g; };
  const O = (type, f, T, dur, dest) => { const o = ctx.createOscillator(); o.type = type; o.frequency.setValueAtTime(f, T); o.connect(dest); o.start(T); o.stop(T + dur + 0.1); return o; };
  const N = (T, dur, dest, rate = 1) => { const s = ctx.createBufferSource(); s.buffer = NB; s.loop = true; s.playbackRate.value = rate; s.connect(dest); s.start(T, (T * 0.731) % 1.5); s.stop(T + dur + 0.1); return s; };
  const F = (type, f, q, dest) => { const b = ctx.createBiquadFilter(); b.type = type; b.frequency.value = f; b.Q.value = q; b.connect(dest); return b; };
  const perc = (g, T, peak, dec, att = 0.003) => { g.gain.setValueAtTime(0.0001, T); g.gain.exponentialRampToValueAtTime(Math.max(peak, 0.0002), T + att); g.gain.exponentialRampToValueAtTime(0.0001, T + att + dec); };
  const env = (g, T, v, dur, att, rel) => { g.gain.setValueAtTime(0.0001, T); g.gain.exponentialRampToValueAtTime(v, T + Math.min(att, dur * 0.5)); g.gain.setValueAtTime(v, T + Math.max(dur - rel, att)); g.gain.exponentialRampToValueAtTime(0.0001, T + dur); };
  const send = (node, dest, amt) => { const g = ctx.createGain(); g.gain.value = amt; node.connect(g); g.connect(dest); };
  const pan = (dest, p) => { const s = ctx.createStereoPanner(); s.pan.value = p; s.connect(dest); return s; };

  const I = {
    duck(T, depth = 0.72, rel = 0.2) { const g = bus.music.gain; g.cancelScheduledValues(T); g.setValueAtTime(depth, T); g.linearRampToValueAtTime(1, T + rel); },
    kick(T, v = 0.55) {
      const g = G(bus.master, 0), o = O('sine', 118, T, 0.32, g); o.frequency.exponentialRampToValueAtTime(48, T + 0.09); perc(g, T, v, 0.26, 0.002);
      const c = G(bus.master, 0); N(T, 0.015, F('highpass', 3500, 0.7, c)); perc(c, T, v * 0.08, 0.01);
      I.duck(T);
    },
    clap(T, v = 0.12) {
      const g = G(bus.master, 0), bp = F('bandpass', 1300, 0.9, g); N(T, 0.25, bp);
      g.gain.setValueAtTime(0.0001, T);
      [0, 0.01, 0.021].forEach((d) => { g.gain.setValueAtTime(v, T + d); g.gain.exponentialRampToValueAtTime(v * 0.3, T + d + 0.008); });
      g.gain.exponentialRampToValueAtTime(0.0001, T + 0.16); send(g, bus.rev, 0.4);
    },
    shaker(T, v = 0.028, p = 0) { const g = G(pan(bus.music, p), 0); N(T, 0.06, F('highpass', 6800, 0.8, g), 1.2); perc(g, T, v, 0.045, 0.006); },
    bass(T, m, dur, v = 0.2) {
      const g = G(bus.music, 0), lp = F('lowpass', 700, 0.8, g);
      O('sine', mf(m), T, dur, lp); const t2 = G(lp, 0.35); O('triangle', mf(m + 12), T, dur, t2);
      g.gain.setValueAtTime(0.0001, T); g.gain.exponentialRampToValueAtTime(v, T + 0.006); g.gain.exponentialRampToValueAtTime(v * 0.45, T + 0.12); g.gain.exponentialRampToValueAtTime(0.0001, T + dur);
    },
    pluck(T, m, v = 0.06, p = 0, dec = 0.42) { // marimba-ish
      const g = G(pan(bus.music, p), 0); O('sine', mf(m), T, dec, g); perc(g, T, v, dec, 0.002);
      const h = G(pan(bus.music, p), 0); O('sine', mf(m) * 4, T, 0.08, h); perc(h, T, v * 0.22, 0.05, 0.001);
      send(g, bus.delay, 0.22); send(g, bus.rev, 0.18);
    },
    pad(T, notes, dur, v = 0.026, cut = 2200, att = 0.6) {
      const g = G(bus.music, 0), lp = F('lowpass', cut, 0.5, g);
      notes.forEach((m) => [-6, 6].forEach((dt) => { const o = O('triangle', mf(m), T, dur, lp); o.detune.value = dt; }));
      env(g, T, v, dur, att, Math.min(1.0, dur * 0.4)); send(g, bus.rev, 0.45);
    },
    bell(T, m, v = 0.05, dec = 1.6, p = 0) {
      const g = G(pan(bus.master, p), 0);
      [[1, 1], [2.0, 0.25], [3.0, 0.12], [4.2, 0.05]].forEach(([r, a]) => { const gg = G(g, a); O('sine', mf(m) * r, T, dec, gg); });
      perc(g, T, v, dec, 0.002); send(g, bus.rev, 0.5); send(g, bus.delay, 0.2);
    },
    whoosh(T, dur = 0.5, v = 0.06, dir = 1) {
      const p = ctx.createStereoPanner(); p.connect(bus.master);
      const g = G(p, 0), bp = F('bandpass', 600, 0.9, g); N(T, dur, bp, 0.8);
      p.pan.setValueAtTime(-0.6 * dir, T); p.pan.linearRampToValueAtTime(0.6 * dir, T + dur);
      bp.frequency.setValueAtTime(500, T); bp.frequency.exponentialRampToValueAtTime(3200, T + dur);
      g.gain.setValueAtTime(0.0001, T); g.gain.exponentialRampToValueAtTime(v, T + dur * 0.9); g.gain.linearRampToValueAtTime(0.0001, T + dur);
    },
    riser(T, dur, v = 0.06) {
      const g = G(bus.master, 0), bp = F('bandpass', 400, 1.2, g); N(T, dur, bp);
      bp.frequency.setValueAtTime(400, T); bp.frequency.exponentialRampToValueAtTime(6000, T + dur);
      g.gain.setValueAtTime(0.0001, T); g.gain.exponentialRampToValueAtTime(v, T + dur * 0.95); g.gain.linearRampToValueAtTime(0.0001, T + dur);
      send(g, bus.rev, 0.3);
    },
    crash(T, v = 0.045) { const g = G(bus.master, 0); N(T, 1.8, F('highpass', 6000, 0.5, g), 0.9); perc(g, T, v, 1.6); send(g, bus.rev, 0.4); },
    hit(T, v = 1) { I.kick(T, 0.62 * v); I.crash(T, 0.05 * v); const g = G(bus.master, 0), o = O('sine', 55, T, 1.2, g); o.frequency.exponentialRampToValueAtTime(40, T + 1); perc(g, T, 0.22 * v, 1.0, 0.01); },
    bloop(T, v = 0.05) { [0, 0.16].forEach((d, i) => { const g = G(bus.master, 0), o = O('sine', mf(i ? 69 : 72), T + d, 0.2, g); o.frequency.exponentialRampToValueAtTime(mf(i ? 64 : 67), T + d + 0.14); perc(g, T + d, v, 0.16, 0.004); send(g, bus.rev, 0.3); }); },
    lowpassMusic(T, dur) { const f = bus.musicLP.frequency; f.cancelScheduledValues(T); f.setValueAtTime(18000, T); f.exponentialRampToValueAtTime(700, T + 0.25); f.setValueAtTime(700, T + dur - 0.3); f.exponentialRampToValueAtTime(18000, T + dur); },
  };
  return I;
}

function buildScore() {
  EVT.length = 0;
  const CH = [[53, 57, 60, 64], [48, 55, 60, 64], [50, 57, 60, 65], [46, 53, 57, 62]]; // Fmaj7 C Dm7 Bbmaj7
  const ROOT = [41, 36, 38, 34];
  const ARP = [0, 1, 2, 3, 2, 1, 2, 3];
  const C = KNOTS.map((k) => k[0]); // output cut times (all on the 0.5 s beat grid)
  const EMB = C[1], FULL = C[2], GUARD = C[9], HERO = C[10], MER = C[11], FIN = C[12], END = C[13];
  const trip = outOf(35.6), back = outOf(38.2), cards = outOf(72.6), merits = outOf(80.8);
  const inTrip = (t) => t >= trip - 0.01 && t < back - 0.01;
  const CUTS_OUT = C.slice(2, 10);

  // intro: warm pad, sparse marimba, gentle lift into the emblem
  S(0, (I, T, b, r) => I.pad(T, [53, 60, 64, 67], r, 0.022, 1800, 1.2), EMB + 0.2);
  [0.4, 0.85, 1.3, 1.75, 2.2, 2.65, 2.9, 3.1, 3.3].forEach((t, i) => S(t, (I, T) => I.pluck(T, [72, 76, 79, 84, 79, 76, 81, 84, 88][i], 0.05, (i % 2 ? 0.3 : -0.3))));
  S(1.4, (I, T) => I.bell(T, 84, 0.035, 2.2, 0.3));
  S(EMB - 1.5, (I, T) => I.riser(T, 1.5, 0.05));

  // groove: half-time until FULL, then full; chords change every bar (2 s)
  for (let bar = 0; ; bar++) {
    const t0 = EMB + bar * 2, k = bar % 4, ch = CH[k];
    if (t0 >= GUARD) break;
    S(t0, (I, T, b, r) => I.pad(T, ch.map((m) => m + 12), r, 0.02, 2600, 0.3), Math.min(2.05, GUARD - t0 + 0.05));
    for (let i = 0; i < 8; i++) {
      const t = t0 + i * BEAT / 2;
      if (t >= GUARD || inTrip(t)) continue;
      const full = t >= FULL;
      if (i % 2 === 0 && (full || i % 4 === 0)) S(t, (I, T) => I.kick(T, full ? 0.55 : 0.48));
      if (full && i % 4 === 2) S(t, (I, T) => I.clap(T, 0.11));
      S(t + BEAT / 4, (I, T) => I.bass(T, ROOT[k], 0.22, 0.17));
      if (full || i % 2 === 1) S(t, (I, T) => I.pluck(T, ch[ARP[i]] + 24, i % 2 ? 0.038 : 0.05, (i % 2 ? 0.35 : -0.35)));
      S(t, (I, T) => I.shaker(T, i % 2 ? 0.02 : 0.03, 0.2));
      if (full) S(t + BEAT / 4, (I, T) => I.shaker(T, 0.016, -0.2));
    }
  }
  S(EMB, (I, T) => { I.hit(T, 0.9); [77, 81, 84].forEach((m, i) => I.bell(T + i * 0.08, m, 0.04, 2, (i - 1) * 0.4)); });
  CUTS_OUT.forEach((t, i) => { S(t - 0.45, (I, T) => I.whoosh(T, 0.45, 0.05, i % 2 ? -1 : 1)); S(t, (I, T) => I.crash(T, 0.035)); });
  S(FULL - 1, (I, T) => I.riser(T, 1, 0.045));
  [0, 1, 2].forEach((d, i) => S(FULL + 8 + d, (I, T) => I.bell(T, [81, 84, 88][i], 0.03, 1.2)));
  // gate trip: soft drop-out, "bloop", then a resolving chime as the exit re-verifies
  S(trip, (I, T) => { I.bloop(T, 0.055); I.lowpassMusic(T, back - trip); });
  S(back, (I, T) => { [72, 76, 79, 84].forEach((m, i) => I.bell(T + i * 0.07, m, 0.04, 1.6, (i - 1.5) * 0.3)); I.kick(T, 0.5); });
  S(outOf(49.4), (I, T) => { for (let i = 0; i < 8; i++) I.pluck(T + i * 0.12, [72, 74, 76, 77, 79, 81, 84, 86][i], 0.035, (i % 2 ? 0.4 : -0.4), 0.3); });
  S(GUARD - 1.5, (I, T) => I.riser(T, 1.5, 0.05));

  // Guardian Pass: breakdown → hero (slow) → merits build
  S(GUARD, (I, T, b, r) => I.pad(T, [46, 53, 57, 62, 69], r, 0.03, 2000, 0.8), HERO - GUARD + 0.1);
  S(GUARD, (I, T) => I.bell(T, 77, 0.045, 2.4));
  const PENTA = [65, 67, 69, 72, 74, 77, 79, 81, 84];
  for (let i = 0; i < 9; i++) S(cards + i * 0.07, (I, T) => I.bell(T, PENTA[i] + 12, 0.032, 1.4, (i - 4) / 5));
  for (let t = GUARD; t < HERO; t += 0.5) S(t, (I, T) => I.shaker(T, 0.014, ((t * 2) % 2 ? 0.3 : -0.3)));
  S(HERO - 0.5, (I, T) => I.riser(T, 0.5, 0.04));
  S(HERO, (I, T) => I.hit(T, 0.6));
  S(HERO, (I, T, b, r) => I.pad(T, [53, 57, 60, 64, 69, 72], r, 0.034, 2800, 0.5), MER - HERO + 0.1);
  [[0.5, 84], [1.5, 81], [2.25, 79], [2.75, 81], [3.5, 77]].forEach(([d, m]) => S(HERO + d, (I, T) => I.bell(T, m, 0.045, 2.2, 0.2)));
  for (let i = 0; i < 8; i++) S(HERO + i * 0.5, (I, T) => I.pluck(T, [65, 69, 72, 76][i % 4] + 12, 0.03, (i % 2 ? 0.3 : -0.3), 0.6));
  S(MER, (I, T, b, r) => I.pad(T, [46, 53, 58, 62, 65], r, 0.03, 2600, 0.3), FIN - MER + 0.05);
  for (let i = 0; i < (FIN - MER) * 4; i++) {
    const t = MER + i * BEAT / 2;
    if (i % 2 === 0) S(t, (I, T) => I.kick(T, 0.45 + i * 0.012));
    S(t, (I, T) => I.shaker(T, 0.018 + i * 0.002));
    S(t + BEAT / 4, (I, T) => I.bass(T, 34, 0.2, 0.15));
  }
  for (let i = 0; i < 6; i++) S(merits + i * 0.1, (I, T) => I.pluck(T, [77, 79, 81, 84, 86, 89][i], 0.045, (i - 2.5) / 4, 0.5));
  for (let i = 0; i < 8; i++) S(FIN - 1 + i * 0.125, (I, T) => I.clap(T, 0.03 + i * 0.01));
  S(FIN - 1.4, (I, T) => I.riser(T, 1.4, 0.05));

  // finale: warm resolve on F, unhurried bell motif, long gentle fade
  S(FIN, (I, T) => { I.hit(T, 0.55); });
  S(FIN, (I, T, b, r) => I.pad(T, [41, 53, 60, 64, 67, 69, 72], r, 0.032, 2200, 0.6), END - FIN);
  S(FIN, (I, T) => I.bass(T, 41, 3.4, 0.18));
  [[1.4, 77], [1.85, 81], [2.3, 84], [3.2, 89]].forEach(([d, m], i) => S(FIN + d, (I, T) => I.bell(T, m, 0.042, 2.8, (i - 1.5) * 0.35)));
  for (let i = 0; i < 10; i++) S(FIN + 1.5 + i * 0.5, (I, T) => I.pluck(T, [72, 76, 79, 84][i % 4], 0.03 * (1 - i / 12), (i % 2 ? 0.35 : -0.35), 0.6));
  S(END - 1.7, (I, T, b) => { b.master.gain.setValueAtTime(b.master.gain.value, T); b.master.gain.linearRampToValueAtTime(0.0001, T + 1.6); });
  EVT.sort((a, b) => a.t - b.t);
}

// Big deterministic buffers are generated once (at load, off the playback path) and reused by every
// session — building them synchronously inside play() froze the first frames of the film.
const BUF_CACHE = new Map();
function cachedBuf(key, sr, make) {
  const k = `${key}@${sr}`;
  if (!BUF_CACHE.has(k)) BUF_CACHE.set(k, make());
  return BUF_CACHE.get(k);
}
function impulseBuf(ctx, sec = 2.4, decay = 3.0) {
  return cachedBuf(`ir${sec}/${decay}`, ctx.sampleRate, () => {
    const r = ctx.sampleRate, len = Math.floor(r * sec), b = ctx.createBuffer(2, len, r);
    for (let ch = 0; ch < 2; ch++) { const d = b.getChannelData(ch); for (let i = 0; i < len; i++) d[i] = (hash(i * 1.37 + ch * 91.3) * 2 - 1) * Math.pow(1 - i / len, decay); }
    return b;
  });
}
function warmAudioBuffers(sr = 48000) {
  const c = new OfflineAudioContext(2, sr, sr);
  cachedBuf('noise', sr, () => { const b = c.createBuffer(1, sr * 2, sr), d = b.getChannelData(0); for (let i = 0; i < d.length; i++) d[i] = hash(i * 0.917 + 3.3) * 2 - 1; return b; });
  impulseBuf(c);
}
// One playback session. Film time t ↔ context time T0 + t. Sustained events
// that started before the seek point are resumed with their remaining length.
function audioSession(ctx, out, offset = 0, lead = 0.12) {
  const T0 = ctx.currentTime + lead - offset;
  const outG = ctx.createGain(); outG.connect(out);
  const comp = ctx.createDynamicsCompressor();
  comp.threshold.value = -16; comp.knee.value = 12; comp.ratio.value = 3; comp.attack.value = 0.005; comp.release.value = 0.2;
  comp.connect(outG);
  const master = ctx.createGain(); master.gain.value = 0.95; master.connect(comp);
  const musicLP = ctx.createBiquadFilter(); musicLP.type = 'lowpass'; musicLP.frequency.value = 18000; musicLP.Q.value = 0.7; musicLP.connect(master);
  const music = ctx.createGain(); music.connect(musicLP);
  const rev = ctx.createConvolver(); rev.buffer = impulseBuf(ctx);
  const revOut = ctx.createGain(); revOut.gain.value = 0.3; rev.connect(revOut); revOut.connect(master);
  const delay = ctx.createDelay(1.5); delay.delayTime.value = BEAT * 0.75;
  const fb = ctx.createGain(); fb.gain.value = 0.28; delay.connect(fb); fb.connect(delay);
  const dOut = ctx.createGain(); dOut.gain.value = 0.26; delay.connect(dOut); dOut.connect(master);
  const bus = { master, music, musicLP, rev, delay };
  const I = instruments(ctx, bus);
  let idx = 0;
  const now = T0 + offset;
  while (idx < EVT.length && EVT[idx].t < offset - 0.001) {
    const e = EVT[idx++];
    if (e.d && e.t + e.d > offset + 0.3) e.f(I, now, bus, e.t + e.d - offset);
  }
  return {
    T0,
    pump(tFilm, ahead = 0.4) {
      while (idx < EVT.length && EVT[idx].t < tFilm + ahead) {
        const e = EVT[idx++], T = T0 + e.t;
        if (T >= ctx.currentTime - 0.005) e.f(I, T, bus, e.d);
      }
    },
    stop() { outG.gain.setTargetAtTime(0, ctx.currentTime, 0.03); setTimeout(() => outG.disconnect(), 400); },
  };
}
