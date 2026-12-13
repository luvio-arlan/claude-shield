// ============================================================================
// Pure-Math WebAudio Procedural Acoustic Engine (0 Assets, 0 Idle CPU)
// 1:1 port of app/Sources/ShieldSoundEngine.swift + ShieldCardSounds.swift
// ============================================================================

export type UISoundKind =
  | "primaryTap"
  | "softTap"
  | "toggleOn"
  | "toggleOff"
  | "sheetOpen"
  | "sheetClose"
  | "equipChime"
  | "successChime";

const SAMPLE_RATE = 44100;
const SOUND_ENABLED_KEY = "claude-shield.ui-sound-enabled";

class NoiseRNG {
  private state: bigint;
  constructor(seed: bigint) {
    this.state = seed === 0n ? 0x9e3779b97f4a7c15n : seed;
  }
  nextFloat(): number {
    this.state ^= (this.state >> 12n) & 0xffffffffffffffffn;
    this.state ^= (this.state << 25n) & 0xffffffffffffffffn;
    this.state ^= (this.state >> 27n) & 0xffffffffffffffffn;
    const v = (this.state * 2685821657736338717n) & 0xffffffffffffffffn;
    const norm = Number(v >> 11n) / 9007199254740992;
    return norm * 2.0 - 1.0;
  }
}

class Biquad {
  private x1 = 0;
  private x2 = 0;
  private y1 = 0;
  private y2 = 0;
  constructor(
    private readonly b0: number,
    private readonly b1: number,
    private readonly b2: number,
    private readonly a1: number,
    private readonly a2: number,
  ) {}

  static bandpass(freq: number, q: number): Biquad {
    const w0 = (2 * Math.PI * freq) / SAMPLE_RATE;
    const alpha = Math.sin(w0) / (2 * Math.max(0.2, q));
    const a0 = 1 + alpha;
    return new Biquad(alpha / a0, 0, -alpha / a0, (-2 * Math.cos(w0)) / a0, (1 - alpha) / a0);
  }

  static lowpass(freq: number, q = 0.707): Biquad {
    const w0 = (2 * Math.PI * freq) / SAMPLE_RATE;
    const cosw = Math.cos(w0);
    const alpha = Math.sin(w0) / (2 * Math.max(0.2, q));
    const a0 = 1 + alpha;
    return new Biquad(
      ((1 - cosw) * 0.5) / a0,
      (1 - cosw) / a0,
      ((1 - cosw) * 0.5) / a0,
      (-2 * cosw) / a0,
      (1 - alpha) / a0,
    );
  }

  process(x: number): number {
    const y = this.b0 * x + this.b1 * this.x1 + this.b2 * this.x2 - this.a1 * this.y1 - this.a2 * this.y2;
    this.x2 = this.x1;
    this.x1 = x;
    this.y2 = this.y1;
    this.y1 = y;
    return y;
  }
}

function addTone(
  buf: Float32Array,
  start: number,
  duration: number,
  freq: number,
  amp: number,
  opts?: { endFreq?: number; attack?: number; decay?: number; vibratoHz?: number; vibratoDepth?: number },
): void {
  const startIdx = Math.max(0, Math.floor(start * SAMPLE_RATE));
  const endIdx = Math.min(buf.length, startIdx + Math.floor(duration * SAMPLE_RATE));
  if (endIdx <= startIdx) return;
  const fEnd = opts?.endFreq ?? freq;
  const attack = opts?.attack ?? 0.003;
  const decay = opts?.decay ?? 8.0;
  const vibHz = opts?.vibratoHz ?? 0;
  const vibDepth = opts?.vibratoDepth ?? 0;
  let phase = 0;
  for (let i = startIdx; i < endIdx; i += 1) {
    const t = (i - startIdx) / SAMPLE_RATE;
    const u = t / Math.max(0.001, duration);
    let f = freq + (fEnd - freq) * u;
    if (vibHz > 0) f *= 1 + vibDepth * Math.sin(2 * Math.PI * vibHz * t);
    phase += (2 * Math.PI * f) / SAMPLE_RATE;
    const envIn = attack > 0 ? Math.min(1, t / attack) : 1;
    const envOut = Math.exp(-decay * t) * (1 - Math.pow(u, 6));
    buf[i] = (buf[i] ?? 0) + Math.sin(phase) * amp * envIn * envOut;
  }
}

function addDroplet(
  buf: Float32Array,
  start: number,
  startFreq: number,
  endFreq: number,
  duration = 0.042,
  amp = 0.24,
): void {
  const startIdx = Math.max(0, Math.floor(start * SAMPLE_RATE));
  const endIdx = Math.min(buf.length, startIdx + Math.floor(duration * SAMPLE_RATE));
  if (endIdx <= startIdx) return;
  let phase = 0;
  for (let i = startIdx; i < endIdx; i += 1) {
    const t = (i - startIdx) / SAMPLE_RATE;
    const u = t / Math.max(0.001, duration);
    const f = startFreq * Math.pow(endFreq / Math.max(1, startFreq), Math.pow(u, 0.72));
    phase += (2 * Math.PI * f) / SAMPLE_RATE;
    const env = Math.min(1, t / 0.0015) * Math.exp(-t * 58);
    buf[i] = (buf[i] ?? 0) + Math.sin(phase) * amp * env;
  }
}

function addFilteredNoise(
  buf: Float32Array,
  start: number,
  duration: number,
  seed: bigint,
  amp: number,
  attack: number,
  release: number,
  filter: Biquad,
): void {
  const startIdx = Math.max(0, Math.floor(start * SAMPLE_RATE));
  const endIdx = Math.min(buf.length, startIdx + Math.floor(duration * SAMPLE_RATE));
  if (endIdx <= startIdx) return;
  const rng = new NoiseRNG(seed);
  for (let i = startIdx; i < endIdx; i += 1) {
    const t = (i - startIdx) / SAMPLE_RATE;
    const rem = duration - t;
    const envIn = attack > 0 ? Math.min(1, t / attack) : 1;
    const envOut = release > 0 ? Math.min(1, Math.max(0, rem / release)) : 1;
    const s = filter.process(rng.nextFloat());
    buf[i] = (buf[i] ?? 0) + s * amp * envIn * envIn * envOut * envOut;
  }
}

function finalizeSamples(buf: Float32Array, applySoftLowpass = false, targetPeak = 0.85): Float32Array {
  if (applySoftLowpass) {
    const lp = Biquad.lowpass(1850, 0.707);
    for (let i = 0; i < buf.length; i += 1) {
      buf[i] = lp.process(buf[i] ?? 0);
    }
  }
  let maxAmp = 0;
  for (let i = 0; i < buf.length; i += 1) {
    const a = Math.abs(buf[i] ?? 0);
    if (a > maxAmp) maxAmp = a;
  }
  if (maxAmp > 1e-5) {
    const gain = targetPeak / maxAmp;
    for (let i = 0; i < buf.length; i += 1) {
      buf[i] = Math.tanh((buf[i] ?? 0) * gain * 1.15);
    }
  }
  const ramp = Math.min(Math.floor(buf.length / 4), Math.floor(0.003 * SAMPLE_RATE));
  for (let i = 0; i < ramp; i += 1) {
    const g = i / ramp;
    buf[i] = (buf[i] ?? 0) * g;
    const tail = buf.length - 1 - i;
    buf[tail] = (buf[tail] ?? 0) * g;
  }
  return buf;
}

export function synthesizeUISamples(kind: UISoundKind): Float32Array {
  switch (kind) {
    case "primaryTap": {
      const buf = new Float32Array(Math.floor(0.032 * SAMPLE_RATE));
      addTone(buf, 0, 0.024, 940, 0.42, { endFreq: 520, attack: 0.001, decay: 135 });
      addTone(buf, 0, 0.018, 2180, 0.16, { endFreq: 1640, attack: 0.0005, decay: 210 });
      addFilteredNoise(buf, 0, 0.009, 101n, 0.28, 0.0005, 0.007, Biquad.bandpass(1850, 1.4));
      return finalizeSamples(buf);
    }
    case "softTap": {
      const buf = new Float32Array(Math.floor(0.022 * SAMPLE_RATE));
      addTone(buf, 0, 0.016, 1180, 0.30, { endFreq: 760, attack: 0.001, decay: 190 });
      addFilteredNoise(buf, 0, 0.006, 102n, 0.18, 0.0005, 0.005, Biquad.bandpass(2200, 1.6));
      return finalizeSamples(buf);
    }
    case "toggleOn": {
      const buf = new Float32Array(Math.floor(0.068 * SAMPLE_RATE));
      addTone(buf, 0, 0.032, 587.3, 0.34, { endFreq: 640, attack: 0.0015, decay: 75 });
      addTone(buf, 0.014, 0.048, 880, 0.36, { endFreq: 900, attack: 0.002, decay: 58 });
      addTone(buf, 0.014, 0.038, 1760, 0.10, { attack: 0.002, decay: 85 });
      return finalizeSamples(buf);
    }
    case "toggleOff": {
      const buf = new Float32Array(Math.floor(0.056 * SAMPLE_RATE));
      addTone(buf, 0, 0.028, 659.2, 0.30, { endFreq: 520, attack: 0.0015, decay: 95 });
      addTone(buf, 0.012, 0.038, 440, 0.30, { endFreq: 380, attack: 0.002, decay: 82 });
      return finalizeSamples(buf);
    }
    case "sheetOpen": {
      const buf = new Float32Array(Math.floor(0.18 * SAMPLE_RATE));
      addFilteredNoise(buf, 0, 0.13, 203n, 0.16, 0.035, 0.085, Biquad.bandpass(920, 0.9));
      addTone(buf, 0.015, 0.15, 440, 0.16, { endFreq: 528, attack: 0.025, decay: 18 });
      addTone(buf, 0.03, 0.14, 1056, 0.08, { attack: 0.02, decay: 22 });
      return finalizeSamples(buf);
    }
    case "sheetClose": {
      const buf = new Float32Array(Math.floor(0.11 * SAMPLE_RATE));
      addFilteredNoise(buf, 0, 0.09, 204n, 0.14, 0.012, 0.072, Biquad.bandpass(680, 1.0));
      addTone(buf, 0, 0.095, 480, 0.15, { endFreq: 350, attack: 0.008, decay: 26 });
      return finalizeSamples(buf);
    }
    case "equipChime": {
      const buf = new Float32Array(Math.floor(0.42 * SAMPLE_RATE));
      addTone(buf, 0, 0.34, 587.33, 0.34, { decay: 7.5 });
      addTone(buf, 0, 0.24, 1174.66, 0.12, { attack: 0.002, decay: 12 });
      addTone(buf, 0.065, 0.34, 880, 0.36, { decay: 6.8 });
      addTone(buf, 0.125, 0.28, 1318.51, 0.20, { decay: 8.5 });
      return finalizeSamples(buf);
    }
    case "successChime": {
      const buf = new Float32Array(Math.floor(0.36 * SAMPLE_RATE));
      addTone(buf, 0, 0.24, 783.99, 0.30, { decay: 10.5 });
      addTone(buf, 0.075, 0.28, 1174.66, 0.32, { decay: 8.2 });
      addTone(buf, 0.075, 0.20, 2349.32, 0.08, { attack: 0.002, decay: 14 });
      return finalizeSamples(buf);
    }
  }
}

const motifs = [
        [369.99, 554.37, 739.99], [293.66, 440, 329.63], [440, 659.25, 493.88],
        [329.63, 493.88, 659.25], [196, 293.66, 392, 587.33], [110, 164.81, 220],
        [196, 146.83, 98], [261.63, 392, 523.25, 783.99], [146.83, 220, 293.66, 440, 587.33]
    ] as const;

export function synthesizeCardSamples(level: number, muted: boolean): Float32Array {
  const lv = Math.max(1, Math.min(9, level));
  let buf: Float32Array;
  switch (lv) {
    case 1:
      buf = new Float32Array(Math.floor(0.86 * SAMPLE_RATE));
      addFilteredNoise(buf, 0, 0.72, 1101n, 0.20, 0.08, 0.36, Biquad.bandpass(560, 0.85));
      addTone(buf, 0.02, 0.78, 740, 0.44, { attack: 0.0025, decay: 4.5 });
      addTone(buf, 0.02, 0.50, 1496, 0.18, { attack: 0.002, decay: 7.5 });
      addTone(buf, 0.02, 0.30, 2260, 0.08, { attack: 0.0015, decay: 12 });
      break;
    case 2:
      buf = new Float32Array(Math.floor(1.15 * SAMPLE_RATE));
      addFilteredNoise(buf, 0, 1.12, 2201n, 0.56, 0.14, 0.44, Biquad.bandpass(2700, 0.62));
      addFilteredNoise(buf, 0.02, 1.06, 2202n, 0.34, 0.16, 0.42, Biquad.bandpass(1180, 0.72));
      addDroplet(buf, 0.10, 740, 1580, 0.050, 0.52);
      addDroplet(buf, 0.31, 1060, 1980, 0.042, 0.44);
      addDroplet(buf, 0.55, 620, 1340, 0.054, 0.48);
      addDroplet(buf, 0.79, 880, 1740, 0.044, 0.36);
      addTone(buf, 0.12, 0.76, 587.33, 0.14, { attack: 0.018, decay: 4.2 });
      break;
    case 3:
      buf = new Float32Array(Math.floor(0.96 * SAMPLE_RATE));
      addFilteredNoise(buf, 0, 0.84, 3301n, 0.24, 0.14, 0.42, Biquad.bandpass(1800, 1.4));
      addTone(buf, 0.03, 0.78, 880, 0.36, { attack: 0.002, decay: 4.4 });
      addTone(buf, 0.19, 0.70, 1318.51, 0.32, { attack: 0.002, decay: 4.8 });
      break;
    case 4:
      buf = new Float32Array(Math.floor(0.92 * SAMPLE_RATE));
      addFilteredNoise(buf, 0, 0.82, 4401n, 0.22, 0.15, 0.36, Biquad.bandpass(1450, 0.82));
      addTone(buf, 0.04, 0.82, 659.25, 0.38, { decay: 4.2 });
      addTone(buf, 0.14, 0.72, 987.77, 0.34, { decay: 4.5 });
      break;
    case 5: {
      buf = new Float32Array(Math.floor(1.04 * SAMPLE_RATE));
      addTone(buf, 0, 0.98, 196, 0.34, { attack: 0.05, decay: 3.0 });
      addTone(buf, 0.02, 0.92, 293.66, 0.24, { attack: 0.05, decay: 3.4 });
      const stars: ReadonlyArray<[number, number, number]> = [
        [0.06, 1567.98, 0.20],
        [0.16, 1760.0, 0.22],
        [0.26, 2093.0, 0.20],
        [0.37, 2349.32, 0.18],
        [0.49, 2637.02, 0.15],
        [0.62, 3135.96, 0.11],
      ];
      for (const [t, f, a] of stars) addTone(buf, t, 0.36, f, a, { attack: 0.004, decay: 8.5 });
      break;
    }
    case 6:
      buf = new Float32Array(Math.floor(1.02 * SAMPLE_RATE));
      addFilteredNoise(buf, 0, 0.96, 6601n, 0.34, 0.14, 0.42, Biquad.bandpass(820, 0.62));
      addTone(buf, 0.01, 0.56, 112, 0.54, { endFreq: 60, attack: 0.004, decay: 6.2 });
      addTone(buf, 0.04, 0.88, 220, 0.30, { attack: 0.008, decay: 3.8 });
      addTone(buf, 0.04, 0.76, 329.63, 0.22, { attack: 0.01, decay: 4.5 });
      break;
    case 7:
      buf = new Float32Array(Math.floor(1.10 * SAMPLE_RATE));
      addFilteredNoise(buf, 0, 1.06, 7701n, 0.46, 0.22, 0.46, Biquad.lowpass(580, 0.8));
      addTone(buf, 0.08, 0.48, 440, 0.30, { endFreq: 432, attack: 0.04, decay: 4.0, vibratoHz: 5.2, vibratoDepth: 0.008 });
      addTone(buf, 0.30, 0.72, 392, 0.34, { endFreq: 388, attack: 0.035, decay: 3.4, vibratoHz: 4.8, vibratoDepth: 0.009 });
      break;
    case 8:
      buf = new Float32Array(Math.floor(1.06 * SAMPLE_RATE));
      addTone(buf, 0.01, 0.96, 261.63, 0.38, { decay: 3.4 });
      addTone(buf, 0.01, 0.66, 523.25, 0.18, { attack: 0.002, decay: 5.4 });
      addTone(buf, 0.16, 0.84, 392, 0.36, { decay: 3.6 });
      addTone(buf, 0.32, 0.68, 523.25, 0.24, { decay: 4.2 });
      break;
    default:
      buf = new Float32Array(Math.floor(1.10 * SAMPLE_RATE));
      addFilteredNoise(buf, 0, 0.84, 9901n, 0.18, 0.16, 0.44, Biquad.bandpass(2250, 1.1));
      addTone(buf, 0.01, 0.98, 587.33, 0.34, { decay: 3.4 });
      addTone(buf, 0.12, 0.90, 880, 0.36, { decay: 3.5 });
      addTone(buf, 0.24, 0.82, 1174.66, 0.34, { decay: 3.6 });
      addTone(buf, 0.36, 0.68, 1318.51, 0.22, { attack: 0.004, decay: 4.2 });
      break;
  }
  const mix = new Float32Array(buf.length + Math.floor(SAMPLE_RATE * 0.64));
  for (let i = 0; i < buf.length; i++) mix[i] = (buf[i] ?? 0) * 0.55;
  (motifs[lv - 1] ?? motifs[0]).forEach((hz, i) => {
    const start = 0.04 + i * (lv === 7 ? 0.24 : 0.155);
    addTone(mix, start, 0.98, hz, 0.28, { attack: lv >= 7 ? 0.055 : 0.009, decay: 3.8 });
    addTone(mix, start + 0.02, 0.65, hz * 2.004, 0.07, { attack: 0.012, decay: 6 });
  });
  const delay = Math.floor(SAMPLE_RATE * 0.129);
  for (let i = delay; i < mix.length; i++) mix[i] = (mix[i] ?? 0) + (mix[i - delay] ?? 0) * 0.18;
  return finalizeSamples(mix, muted, 0.76);
}

const UI_VOLUMES: Record<UISoundKind, number> = {
  primaryTap: 0.32,
  softTap: 0.22,
  toggleOn: 0.36,
  toggleOff: 0.30,
  sheetOpen: 0.28,
  sheetClose: 0.22,
  equipChime: 0.42,
  successChime: 0.38,
};

class WebAudioSoundEngine {
  private ctx: AudioContext | null = null;
  private cache = new Map<string, AudioBuffer>();
  private activeCardSource: AudioBufferSourceNode | null = null;
  private lastTapAt = 0;
  private enabled = true;

  constructor() {
    try {
      const saved = typeof localStorage !== "undefined" ? localStorage.getItem(SOUND_ENABLED_KEY) : null;
      this.enabled = saved === null ? true : saved === "true";
    } catch {
      this.enabled = true;
    }
  }

  isEnabled(): boolean {
    return this.enabled;
  }

  setEnabled(next: boolean): void {
    this.enabled = next;
    try {
      localStorage.setItem(SOUND_ENABLED_KEY, String(next));
    } catch (err) {
      console.warn("[sound] localStorage write failed:", err);
    }
    if (!next) {
      this.stopCardSound();
      this.purgeCache();
    } else {
      this.play("successChime");
    }
  }

  stopCardSound(): void {
    try {
      this.activeCardSource?.stop();
    } catch (err) {
      console.debug("[sound] stopCardSound skipped:", err);
    }
    this.activeCardSource = null;
  }

  purgeCache(): void {
    this.cache.clear();
  }

  private ensureContext(): AudioContext | null {
    if (typeof window === "undefined") return null;
    const Ctor = window.AudioContext;
    if (!Ctor) return null;
    if (!this.ctx) {
      this.ctx = new Ctor();
    }
    if (this.ctx.state === "suspended") {
      void this.ctx.resume().catch((err) => console.debug("[sound] AudioContext resume deferred:", err));
    }
    return this.ctx;
  }

  private getOrBuildBuffer(ctx: AudioContext, key: string, builder: () => Float32Array): AudioBuffer {
    const hit = this.cache.get(key);
    if (hit) return hit;
    if (this.cache.size >= 16) {
      const oldest = this.cache.keys().next().value;
      if (oldest) this.cache.delete(oldest);
    }
    const samples = builder();
    const audioBuf = ctx.createBuffer(1, samples.length, SAMPLE_RATE);
    audioBuf.copyToChannel(new Float32Array(samples), 0);
    this.cache.set(key, audioBuf);
    return audioBuf;
  }

  play(kind: UISoundKind): void {
    if (!this.enabled) return;
    const now = performance.now();
    if ((kind === "primaryTap" || kind === "softTap") && now - this.lastTapAt < 24) return;
    this.lastTapAt = now;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const buffer = this.getOrBuildBuffer(ctx, `ui.${kind}`, () => synthesizeUISamples(kind));
    const src = ctx.createBufferSource();
    const gain = ctx.createGain();
    gain.gain.value = UI_VOLUMES[kind];
    src.buffer = buffer;
    src.connect(gain);
    gain.connect(ctx.destination);
    src.start();
  }

  playCardSignature(level: number, unlocked: boolean): void {
    if (!this.enabled) return;
    const clamped = Math.max(1, Math.min(9, level));
    this.stopCardSound();
    const ctx = this.ensureContext();
    if (!ctx) return;
    const buffer = this.getOrBuildBuffer(ctx, `card.${clamped}.${unlocked ? "u" : "l"}`, () =>
      synthesizeCardSamples(clamped, !unlocked),
    );
    const src = ctx.createBufferSource();
    const gain = ctx.createGain();
    gain.gain.value = unlocked ? 0.45 : 0.30;
    src.buffer = buffer;
    src.connect(gain);
    gain.connect(ctx.destination);
    this.activeCardSource = src;
    src.onended = () => {
      if (this.activeCardSource === src) this.activeCardSource = null;
    };
    src.start();
  }
}

export const soundEngine = new WebAudioSoundEngine();
