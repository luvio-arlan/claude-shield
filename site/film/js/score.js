'use strict';
// ───────────────────────────────────────────────────────────────
// Score · 100% synthesized cinematic soundtrack (WebAudio).
// One event table drives both realtime playback and the
// OfflineAudioContext used for frame-exact MP4 export.
// ───────────────────────────────────────────────────────────────
const BEAT = 0.5; // 120 BPM
const mf = (m) => 440 * Math.pow(2, (m - 69) / 12);
const EVT = [];
const S = (t, f, d = 0) => EVT.push({ t, f, d });

function instruments(ctx, bus) {
  const sr = ctx.sampleRate;
  const NB = ctx.createBuffer(1, sr * 2, sr);
  { const d = NB.getChannelData(0); for (let i = 0; i < d.length; i++) d[i] = hash(i * 0.917 + 3.3) * 2 - 1; }
  const G = (dest, v = 1) => { const g = ctx.createGain(); g.gain.value = v; g.connect(dest); return g; };
  const O = (type, f, T, dur, dest) => { const o = ctx.createOscillator(); o.type = type; o.frequency.setValueAtTime(f, T); o.connect(dest); o.start(T); o.stop(T + dur + 0.1); return o; };
  const N = (T, dur, dest, rate = 1) => { const s = ctx.createBufferSource(); s.buffer = NB; s.loop = true; s.playbackRate.value = rate; s.connect(dest); s.start(T, (T * 0.731) % 1.5); s.stop(T + dur + 0.1); return s; };
  const F = (type, f, q, dest) => { const b = ctx.createBiquadFilter(); b.type = type; b.frequency.value = f; b.Q.value = q; b.connect(dest); return b; };
  const perc = (g, T, peak, dec, att = 0.003) => { g.gain.setValueAtTime(0.0001, T); g.gain.exponentialRampToValueAtTime(Math.max(peak, 0.0002), T + att); g.gain.exponentialRampToValueAtTime(0.0001, T + att + dec); };
  const env = (g, T, v, dur, att, rel) => { g.gain.setValueAtTime(0.0001, T); g.gain.exponentialRampToValueAtTime(v, T + Math.min(att, dur * 0.5)); g.gain.setValueAtTime(v, T + Math.max(dur - rel, att)); g.gain.exponentialRampToValueAtTime(0.0001, T + dur); };
  const send = (node, dest, amt) => { const g = ctx.createGain(); g.gain.value = amt; node.connect(g); g.connect(dest); };
  const pan = (dest, p) => { const s = ctx.createStereoPanner(); s.pan.value = p; s.connect(dest); return s; };

  const I = {
    duck(T, depth = 0.3, rel = 0.5) { const g = bus.music.gain; g.cancelScheduledValues(T); g.setValueAtTime(depth, T); g.linearRampToValueAtTime(1, T + rel); },
    drone(T, m, dur, v = 0.09) {
      const g = G(bus.music, 0), lp = F('lowpass', 300, 0.8, g);
      [-7, 0, 7].forEach((dt) => { const o = O('sawtooth', mf(m), T, dur, lp); o.detune.value = dt; });
      O('sine', mf(m - 12), T, dur, g);
      lp.frequency.setValueAtTime(220, T); lp.frequency.linearRampToValueAtTime(900, T + dur * 0.8);
      env(g, T, v, dur, Math.min(2.5, dur * 0.4), Math.min(2, dur * 0.3)); send(g, bus.rev, 0.5);
    },
    pad(T, notes, dur, v = 0.045, cut = 1800, att = 0.9) {
      const g = G(bus.music, 0), lp = F('lowpass', cut, 0.6, g);
      notes.forEach((m, i) => [-10, 0, 10].forEach((dt) => { const o = O(i % 2 ? 'triangle' : 'sawtooth', mf(m), T, dur, lp); o.detune.value = dt; }));
      env(g, T, v, dur, att, Math.min(1.4, dur * 0.4)); send(g, bus.rev, 0.55);
    },
    sub(T, f = 55, dur = 1.6, v = 0.7) { const g = G(bus.master, 0); const o = O('sine', f, T, dur, g); o.frequency.exponentialRampToValueAtTime(f * 0.55, T + dur); perc(g, T, v, dur, 0.006); },
    kick(T, v = 0.8) {
      const g = G(bus.master, 0); const o = O('sine', 150, T, 0.45, g); o.frequency.exponentialRampToValueAtTime(42, T + 0.11); perc(g, T, v, 0.38, 0.002);
      const c = G(bus.master, 0); N(T, 0.02, F('highpass', 2800, 0.7, c)); perc(c, T, v * 0.18, 0.012);
      I.duck(T, 0.55, 0.22);
    },
    impact(T, v = 1) {
      I.sub(T, 58, 2.6, 0.85 * v); I.kick(T, Math.min(1, v));
      const g = G(bus.master, 0), lp = F('lowpass', 6000, 0.6, g); N(T, 2.2, lp);
      lp.frequency.setValueAtTime(6000, T); lp.frequency.exponentialRampToValueAtTime(120, T + 1.8); perc(g, T, 0.42 * v, 1.9, 0.004);
      send(g, bus.rev, 0.7);
      const b = G(bus.master, 0); O('sine', 36, T, 3, b); perc(b, T, 0.5 * v, 2.8, 0.01);
      I.duck(T, 0.05, 1.4);
    },
    riser(T, dur, v = 0.16) {
      const g = G(bus.master, 0), bp = F('bandpass', 300, 1.4, g); N(T, dur, bp);
      bp.frequency.setValueAtTime(260, T); bp.frequency.exponentialRampToValueAtTime(7000, T + dur);
      g.gain.setValueAtTime(0.0001, T); g.gain.exponentialRampToValueAtTime(v, T + dur * 0.96); g.gain.linearRampToValueAtTime(0.0001, T + dur + 0.04);
      const s = G(bus.music, 0), o = O('sawtooth', 110, T, dur, F('lowpass', 2200, 1, s)); o.frequency.exponentialRampToValueAtTime(880, T + dur);
      s.gain.setValueAtTime(0.0001, T); s.gain.exponentialRampToValueAtTime(v * 0.18, T + dur * 0.95); s.gain.linearRampToValueAtTime(0.0001, T + dur + 0.04);
      send(g, bus.rev, 0.4);
    },
    whoosh(T, dur = 0.7, v = 0.2, dir = 1) {
      const p = ctx.createStereoPanner(); p.connect(bus.master);
      const g = G(p, 0), bp = F('bandpass', 400, 1.1, g); N(T, dur, bp, 0.8);
      p.pan.setValueAtTime(-0.8 * dir, T); p.pan.linearRampToValueAtTime(0.8 * dir, T + dur);
      bp.frequency.setValueAtTime(350, T); bp.frequency.exponentialRampToValueAtTime(2600, T + dur * 0.55); bp.frequency.exponentialRampToValueAtTime(500, T + dur);
      g.gain.setValueAtTime(0.0001, T); g.gain.exponentialRampToValueAtTime(v, T + dur * 0.55); g.gain.exponentialRampToValueAtTime(0.0001, T + dur);
      send(g, bus.rev, 0.25);
    },
    tick(T, v = 0.06, p = 0) { const g = G(pan(bus.music, p), 0); N(T, 0.03, F('highpass', 6500, 0.9, g)); perc(g, T, v, 0.02, 0.001); },
    hat(T, v = 0.05, open = false) { const g = G(bus.music, 0); N(T, open ? 0.3 : 0.06, F('highpass', 8200, 0.8, g)); perc(g, T, v, open ? 0.22 : 0.035); },
    snare(T, v = 0.2) { const g = G(bus.master, 0); N(T, 0.25, F('bandpass', 1900, 0.7, g)); perc(g, T, v, 0.2); send(g, bus.rev, 0.4); },
    bass(T, m, dur, v = 0.22) {
      const g = G(bus.music, 0), lp = F('lowpass', 900, 5, g);
      O('sawtooth', mf(m), T, dur, lp); O('square', mf(m - 12), T, dur, lp);
      lp.frequency.setValueAtTime(1300, T); lp.frequency.exponentialRampToValueAtTime(180, T + Math.min(dur, 0.22));
      env(g, T, v, dur, 0.006, dur * 0.3);
    },
    pluck(T, m, v = 0.1, dec = 0.6, p = 0) {
      const g = G(pan(bus.music, p), 0); O('triangle', mf(m), T, dec, g); O('sine', mf(m) * 2, T, dec * 0.5, g); perc(g, T, v, dec);
      send(g, bus.delay, 0.35); send(g, bus.rev, 0.3);
    },
    bell(T, m, v = 0.09, dec = 2.4, p = 0) {
      const g = G(pan(bus.master, p), 0);
      [[1, 1], [2.76, 0.32], [5.4, 0.12], [8.93, 0.05]].forEach(([r, a]) => { const gg = G(g, a); O('sine', mf(m) * r, T, dec, gg); });
      perc(g, T, v, dec, 0.002); send(g, bus.rev, 0.6); send(g, bus.delay, 0.25);
    },
    alarm(T, dur = 1.6, v = 0.05) {
      const g = G(bus.master, 0), trem = ctx.createOscillator(), tg = ctx.createGain();
      tg.gain.value = 0.5; trem.frequency.value = 9; trem.connect(tg); tg.connect(g.gain); trem.start(T); trem.stop(T + dur + 0.1);
      O('sine', 1046, T, dur, g); O('sine', 1108, T, dur, g);
      env(g, T, v, dur, 0.01, 0.6); send(g, bus.rev, 0.3);
    },
    crash(T, v = 0.12) { const g = G(bus.master, 0); N(T, 2.4, F('highpass', 4800, 0.5, g), 0.9); perc(g, T, v, 2.2); send(g, bus.rev, 0.5); },
  };
  return I;
}

function buildScore() {
  EVT.length = 0;
  const Dm = [50, 57, 62, 65], Bb = [46, 53, 58, 62], Fm = [53, 57, 60, 65], C = [48, 55, 60, 64], Gm = [55, 58, 62, 67];
  // 0 – 6.5 · overture: drone, shimmer, riser into the emblem
  S(0, (I, T, b, r) => I.drone(T, 38, r, 0.11), 7.2);
  S(0.6, (I, T, b, r) => I.pad(T, [62, 69, 74], r, 0.018, 2600, 2.4), 6.2);
  [1.6, 2.8, 3.9, 4.8].forEach((t, i) => S(t, (I, T) => I.bell(T, [81, 86, 88, 93][i], 0.035, 2.4, (i % 2 ? 0.4 : -0.4))));
  S(3.6, (I, T) => I.riser(T, 2.9, 0.18));
  // 6.5 · emblem
  S(6.5, (I, T) => I.impact(T, 1.0));
  S(6.5, (I, T, b, r) => I.pad(T, Dm, r, 0.06, 2000, 0.3), 6.4);
  S(6.5, (I, T, b, r) => I.drone(T, 38, r, 0.12), 6.6);
  S(9.9, (I, T) => { I.bell(T, 74, 0.09, 3.2); I.bell(T + 0.02, 81, 0.05, 3.2, 0.3); });
  S(11.6, (I, T) => I.whoosh(T, 1.4, 0.16));
  // 13 – 21 · the problem: tense pulse, ticks, whooshes past each leak
  S(13, (I, T) => I.sub(T, 46, 1.8, 0.5));
  S(13, (I, T, b, r) => I.pad(T, [50, 51, 57, 63], r, 0.045, 1200, 0.4), 8.0);
  for (let i = 0; i < 32; i++) {
    const t = 13 + i * 0.25;
    S(t, (I, T) => I.bass(T, i % 8 === 6 ? 39 : 38, 0.2, 0.2));
    S(t + 0.125, (I, T) => I.tick(T, 0.05, (i % 2 ? 0.5 : -0.5)));
    if (i % 4 === 0) S(t, (I, T) => I.kick(T, 0.55));
  }
  [13.8, 15.0, 16.1, 17.1, 18.0, 18.8].forEach((t, i) => S(t, (I, T) => I.whoosh(T, 0.6, 0.13, i % 2 ? -1 : 1)));
  S(19.4, (I, T) => I.snare(T, 0.25)); S(19.4, (I, T) => I.crash(T, 0.1));
  S(18.6, (I, T) => I.riser(T, 2.4, 0.2));
  // 21 – 70 · features: driving 120 BPM bed, chords every 2 bars
  S(21, (I, T) => { I.impact(T, 1.0); I.crash(T, 0.14); });
  const prog = [Dm, Bb, Fm, C, Dm, Bb, Gm, C, Dm, Bb, Fm, C];
  for (let k = 0; k < 12; k++) {
    const t0 = 21 + k * 4, ch = prog[k];
    if (t0 >= 70) break;
    const len = Math.min(4, 70 - t0);
    S(t0, (I, T, b, r) => I.pad(T, ch.map((m) => m + 12), r, 0.038, 2400, 0.5), len);
    for (let i = 0; i < len / BEAT * 2; i++) {
      const t = t0 + i * BEAT / 2;
      if (t >= 35.55 && t < 38.2) continue; // the gate trip: everything stops
      if (i % 2 === 0) S(t, (I, T) => I.kick(T, 0.72));
      S(t + BEAT / 4, (I, T) => I.bass(T, ch[0] - 12, 0.2, 0.2));
      S(t + BEAT / 4, (I, T) => I.hat(T, 0.04, i % 4 === 3));
      if (i % 4 === 2) S(t, (I, T) => I.snare(T, 0.14));
      if (k > 0 && (i % 2 === 1)) S(t, (I, T) => I.pluck(T, ch[(i >> 1) % 4] + 24, 0.045, 0.4, (i % 4 === 1 ? -0.35 : 0.35)));
    }
  }
  [31, 40, 48, 56, 63].forEach((t) => { S(t - 0.55, (I, T) => I.whoosh(T, 0.75, 0.2)); S(t, (I, T) => { I.crash(T, 0.08); I.sub(T, 50, 0.9, 0.35); }); });
  S(26.6, (I, T) => I.whoosh(T, 1.0, 0.18, -1));
  S(34.4, (I, T) => I.whoosh(T, 1.1, 0.2));
  S(35.6, (I, T) => { I.impact(T, 0.9); I.alarm(T + 0.05, 1.8, 0.045); });
  S(38.2, (I, T) => { I.bell(T, 74, 0.08, 2.4); I.bell(T + 0.12, 78, 0.06, 2.4, 0.3); I.bell(T + 0.24, 81, 0.06, 2.6, -0.3); });
  S(49, (I, T) => { for (let i = 0; i < 12; i++) I.tick(T + i * 0.18, 0.035 + i * 0.004, (i % 2 ? 0.3 : -0.3)); });
  S(51.2, (I, T) => I.bell(T, 86, 0.07, 2.8));
  S(66.4, (I, T) => { [62, 65, 69, 74, 77].forEach((m, i) => I.pluck(T + i * 0.36, m + 12, 0.07, 0.6)); });
  S(68.0, (I, T) => I.riser(T, 2.0, 0.14));
  // 70 – 84 · Guardian Pass: drums drop away, Song-dynasty pentatonic bells
  S(70, (I, T) => I.sub(T, 44, 2.6, 0.45));
  S(70, (I, T, b, r) => I.pad(T, [46, 53, 58, 62, 69], r, 0.05, 1600, 1.4), 6.6);
  S(70.6, (I, T) => I.bell(T, 74, 0.07, 3.4));
  const penta = [62, 65, 67, 69, 72, 74, 77, 79, 81];
  for (let i = 0; i < 9; i++) S(72.6 + i * 0.09, (I, T) => I.bell(T, penta[i] + 12, 0.05, 1.8, (i - 4) / 5));
  S(72.4, (I, T) => I.whoosh(T, 1.2, 0.18));
  S(76.4, (I, T) => I.impact(T, 0.55));
  S(76.4, (I, T, b, r) => I.pad(T, [53, 57, 60, 64, 69, 72], r, 0.06, 2600, 1.2), 4.2);
  S(78.0, (I, T) => { I.bell(T, 77, 0.06, 3.4); I.bell(T + 0.5, 84, 0.04, 3.4, 0.4); });
  S(80.4, (I, T, b, r) => I.pad(T, [55, 58, 62, 65, 70], r, 0.05, 2400, 0.6), 3.6);
  for (let i = 0; i < 6; i++) S(80.8 + i * 0.12, (I, T) => I.pluck(T, [74, 77, 79, 81, 84, 86][i], 0.07, 0.8, (i - 2.5) / 4));
  for (let i = 0; i < 12; i++) { const t = 80.6 + i * BEAT / 2; S(t, (I, T) => I.hat(T, 0.03 + i * 0.002)); if (i % 2 === 0) S(t, (I, T) => I.kick(T, 0.5 + i * 0.03)); }
  S(81.4, (I, T) => I.riser(T, 2.6, 0.22));
  for (let i = 0; i < 8; i++) S(83 + i * 0.125, (I, T) => I.snare(T, 0.06 + i * 0.022));
  // 84 – 90 · finale
  S(84, (I, T) => { I.impact(T, 1.15); I.crash(T, 0.16); });
  S(84, (I, T, b, r) => I.pad(T, [38, 50, 57, 62, 65, 69, 76], r, 0.07, 2400, 0.2), 6.0);
  S(84, (I, T, b, r) => I.drone(T, 38, r, 0.1), 6.0);
  [74, 81, 86].forEach((m, i) => S(85.0 + i * 0.4, (I, T) => I.bell(T, m, 0.06, 3.6, (i - 1) * 0.4)));
  S(88.2, (I, T, b) => { b.master.gain.setValueAtTime(b.master.gain.value, T); b.master.gain.linearRampToValueAtTime(0.0001, T + 1.8); });
  EVT.sort((a, b) => a.t - b.t);
}

function impulseBuf(ctx, sec = 3.4, decay = 2.6) {
  const r = ctx.sampleRate, len = Math.floor(r * sec), b = ctx.createBuffer(2, len, r);
  for (let ch = 0; ch < 2; ch++) { const d = b.getChannelData(ch); for (let i = 0; i < len; i++) d[i] = (hash(i * 1.37 + ch * 91.3) * 2 - 1) * Math.pow(1 - i / len, decay); }
  return b;
}
// One playback session. Film time t ↔ context time T0 + t. Sustained events
// that started before the seek point are resumed with their remaining length.
function audioSession(ctx, out, offset = 0, lead = 0.12) {
  const T0 = ctx.currentTime + lead - offset;
  const outG = ctx.createGain(); outG.connect(out);
  const comp = ctx.createDynamicsCompressor();
  comp.threshold.value = -14; comp.knee.value = 10; comp.ratio.value = 4; comp.attack.value = 0.004; comp.release.value = 0.25;
  comp.connect(outG);
  const master = ctx.createGain(); master.gain.value = 0.9; master.connect(comp);
  const music = ctx.createGain(); music.connect(master);
  const rev = ctx.createConvolver(); rev.buffer = impulseBuf(ctx);
  const revOut = ctx.createGain(); revOut.gain.value = 0.36; rev.connect(revOut); revOut.connect(master);
  const delay = ctx.createDelay(1.5); delay.delayTime.value = BEAT * 0.75;
  const fb = ctx.createGain(); fb.gain.value = 0.3; delay.connect(fb); fb.connect(delay);
  const dOut = ctx.createGain(); dOut.gain.value = 0.3; delay.connect(dOut); dOut.connect(master);
  const bus = { master, music, rev, delay };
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
