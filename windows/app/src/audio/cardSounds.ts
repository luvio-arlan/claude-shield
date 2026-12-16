import { SAMPLE_RATE, Biquad, addFilteredNoise, addTone, finalizeSamples } from "./audioDsp";

type NoiseSpec = readonly [number, number, bigint, number, number, number, "bp" | "lp", number, number];
type DropSpec = readonly [number, number, number, number, number];
type ToneSpec = readonly [number, number, number, number, { endFreq?: number; attack?: number; decay?: number; vibratoHz?: number; vibratoDepth?: number }?];
type SceneSpec = readonly [number, ReadonlyArray<NoiseSpec>, ReadonlyArray<DropSpec>, ReadonlyArray<ToneSpec>, ReadonlyArray<number>];

function addDroplet(buf: Float32Array, start: number, f0: number, f1: number, dur: number, amp: number): void {
  const s = Math.max(0, Math.floor(start * SAMPLE_RATE));
  const e = Math.min(buf.length, s + Math.floor(dur * SAMPLE_RATE));
  let phase = 0;
  for (let i = s; i < e; i += 1) {
    const t = (i - s) / SAMPLE_RATE;
    const u = t / Math.max(0.001, dur);
    phase += (2 * Math.PI * f0 * Math.pow(f1 / Math.max(1, f0), Math.pow(u, 0.72))) / SAMPLE_RATE;
    buf[i] = (buf[i] ?? 0) + Math.sin(phase) * amp * Math.min(1, t / 0.0015) * Math.exp(-t * 58);
  }
}

const SCENES: ReadonlyArray<SceneSpec> = [
  [0.86, [[0, 0.72, 1101n, 0.2, 0.08, 0.36, "bp", 560, 0.85]], [], [[0.02, 0.78, 740, 0.44, { attack: 0.0025, decay: 4.5 }], [0.02, 0.5, 1496, 0.18, { attack: 0.002, decay: 7.5 }], [0.02, 0.3, 2260, 0.08, { attack: 0.0015, decay: 12 }]], [369.99, 554.37, 739.99]],
  [1.15, [[0, 1.12, 2201n, 0.56, 0.14, 0.44, "bp", 2700, 0.62], [0.02, 1.06, 2202n, 0.34, 0.16, 0.42, "bp", 1180, 0.72]], [[0.1, 740, 1580, 0.05, 0.52], [0.31, 1060, 1980, 0.042, 0.44], [0.55, 620, 1340, 0.054, 0.48], [0.79, 880, 1740, 0.044, 0.36]], [[0.12, 0.76, 587.33, 0.14, { attack: 0.018, decay: 4.2 }]], [293.66, 440, 329.63]],
  [0.96, [[0, 0.84, 3301n, 0.24, 0.14, 0.42, "bp", 1800, 1.4]], [], [[0.03, 0.78, 880, 0.36, { attack: 0.002, decay: 4.4 }], [0.19, 0.7, 1318.51, 0.32, { attack: 0.002, decay: 4.8 }]], [440, 659.25, 493.88]],
  [0.92, [[0, 0.82, 4401n, 0.22, 0.15, 0.36, "bp", 1450, 0.82]], [], [[0.04, 0.82, 659.25, 0.38, { decay: 4.2 }], [0.14, 0.72, 987.77, 0.34, { decay: 4.5 }]], [329.63, 493.88, 659.25]],
  [1.04, [], [], [[0, 0.98, 196, 0.34, { attack: 0.05, decay: 3 }], [0.02, 0.92, 293.66, 0.24, { attack: 0.05, decay: 3.4 }], [0.06, 0.36, 1567.98, 0.2, { attack: 0.004, decay: 8.5 }], [0.16, 0.36, 1760, 0.22, { attack: 0.004, decay: 8.5 }], [0.26, 0.36, 2093, 0.2, { attack: 0.004, decay: 8.5 }], [0.37, 0.36, 2349.32, 0.18, { attack: 0.004, decay: 8.5 }], [0.49, 0.36, 2637.02, 0.15, { attack: 0.004, decay: 8.5 }], [0.62, 0.36, 3135.96, 0.11, { attack: 0.004, decay: 8.5 }]], [196, 293.66, 392, 587.33]],
  [1.02, [[0, 0.96, 6601n, 0.34, 0.14, 0.42, "bp", 820, 0.62]], [], [[0.01, 0.56, 112, 0.54, { endFreq: 60, attack: 0.004, decay: 6.2 }], [0.04, 0.88, 220, 0.3, { attack: 0.008, decay: 3.8 }], [0.04, 0.76, 329.63, 0.22, { attack: 0.01, decay: 4.5 }]], [110, 164.81, 220]],
  [1.1, [[0, 1.06, 7701n, 0.46, 0.22, 0.46, "lp", 580, 0.8]], [], [[0.08, 0.48, 440, 0.3, { endFreq: 432, attack: 0.04, decay: 4, vibratoHz: 5.2, vibratoDepth: 0.008 }], [0.3, 0.72, 392, 0.34, { endFreq: 388, attack: 0.035, decay: 3.4, vibratoHz: 4.8, vibratoDepth: 0.009 }]], [196, 146.83, 98]],
  [1.06, [], [], [[0.01, 0.96, 261.63, 0.38, { decay: 3.4 }], [0.01, 0.66, 523.25, 0.18, { attack: 0.002, decay: 5.4 }], [0.16, 0.84, 392, 0.36, { decay: 3.6 }], [0.32, 0.68, 523.25, 0.24, { decay: 4.2 }]], [261.63, 392, 523.25, 783.99]],
  [1.1, [[0, 0.84, 9901n, 0.18, 0.16, 0.44, "bp", 2250, 1.1]], [], [[0.01, 0.98, 587.33, 0.34, { decay: 3.4 }], [0.12, 0.9, 880, 0.36, { decay: 3.5 }], [0.24, 0.82, 1174.66, 0.34, { decay: 3.6 }], [0.36, 0.68, 1318.51, 0.22, { attack: 0.004, decay: 4.2 }]], [146.83, 220, 293.66, 440, 587.33]],
];

export function synthesizeCardSamples(level: number, muted: boolean): Float32Array {
  const lv = Math.max(1, Math.min(9, level));
  const scene = SCENES[lv - 1] ?? SCENES[0];
  if (!scene) return new Float32Array(0);
  const [dur, noises, drops, tones, motif] = scene;
  const buf = new Float32Array(Math.floor(dur * SAMPLE_RATE));
  for (const [s, d, seed, amp, att, rel, kind, freq, q] of noises) {
    addFilteredNoise(buf, s, d, seed, amp, att, rel, kind === "lp" ? Biquad.lowpass(freq, q) : Biquad.bandpass(freq, q));
  }
  for (const [s, f0, f1, d, amp] of drops) addDroplet(buf, s, f0, f1, d, amp);
  for (const [s, d, f, amp, opts] of tones) addTone(buf, s, d, f, amp, opts);
  const mix = new Float32Array(buf.length + Math.floor(SAMPLE_RATE * 0.64));
  for (let i = 0; i < buf.length; i++) mix[i] = (buf[i] ?? 0) * 0.55;
  motif.forEach((hz, i) => {
    const start = 0.04 + i * (lv === 7 ? 0.24 : 0.155);
    addTone(mix, start, 0.98, hz, 0.28, { attack: lv >= 7 ? 0.055 : 0.009, decay: 3.8 });
    addTone(mix, start + 0.02, 0.65, hz * 2.004, 0.07, { attack: 0.012, decay: 6 });
  });
  const delay = Math.floor(SAMPLE_RATE * 0.129);
  for (let i = delay; i < mix.length; i++) mix[i] = (mix[i] ?? 0) + (mix[i - delay] ?? 0) * 0.18;
  return finalizeSamples(mix, muted, 0.76);
}
