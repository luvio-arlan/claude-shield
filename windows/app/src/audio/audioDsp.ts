export const SAMPLE_RATE = 44100;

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
    return (Number(v >> 11n) / 9007199254740992) * 2.0 - 1.0;
  }
}

export class Biquad {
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

export function addTone(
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

export function addFilteredNoise(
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

export function finalizeSamples(buf: Float32Array, applySoftLowpass = false, targetPeak = 0.85): Float32Array {
  if (applySoftLowpass) {
    const lp = Biquad.lowpass(1850, 0.707);
    for (let i = 0; i < buf.length; i += 1) buf[i] = lp.process(buf[i] ?? 0);
  }
  let maxAmp = 0;
  for (let i = 0; i < buf.length; i += 1) {
    const a = Math.abs(buf[i] ?? 0);
    if (a > maxAmp) maxAmp = a;
  }
  if (maxAmp > 1e-5) {
    const gain = targetPeak / maxAmp;
    for (let i = 0; i < buf.length; i += 1) buf[i] = Math.tanh((buf[i] ?? 0) * gain * 1.15);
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
