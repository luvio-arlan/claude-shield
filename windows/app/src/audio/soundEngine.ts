// ============================================================================
// Pure-Math WebAudio Procedural Acoustic Engine (0 Assets, 0 Idle CPU)
// 1:1 port of app/Sources/Design/ShieldSoundEngine.swift
// ============================================================================

import { SAMPLE_RATE, Biquad, addFilteredNoise, addTone, finalizeSamples } from "./audioDsp";

type UISoundKind =
  | "primaryTap"
  | "softTap"
  | "toggleOn"
  | "toggleOff"
  | "sheetOpen"
  | "sheetClose"
  | "equipChime"
  | "successChime";

const SOUND_ENABLED_KEY = "claude-shield.ui-sound-enabled";

function synthesizeUISamples(kind: UISoundKind): Float32Array {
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
      addTone(buf, 0, 0.016, 1180, 0.3, { endFreq: 760, attack: 0.001, decay: 190 });
      addFilteredNoise(buf, 0, 0.006, 102n, 0.18, 0.0005, 0.005, Biquad.bandpass(2200, 1.6));
      return finalizeSamples(buf);
    }
    case "toggleOn": {
      const buf = new Float32Array(Math.floor(0.068 * SAMPLE_RATE));
      addTone(buf, 0, 0.032, 587.3, 0.34, { endFreq: 640, attack: 0.0015, decay: 75 });
      addTone(buf, 0.014, 0.048, 880, 0.36, { endFreq: 900, attack: 0.002, decay: 58 });
      addTone(buf, 0.014, 0.038, 1760, 0.1, { attack: 0.002, decay: 85 });
      return finalizeSamples(buf);
    }
    case "toggleOff": {
      const buf = new Float32Array(Math.floor(0.056 * SAMPLE_RATE));
      addTone(buf, 0, 0.028, 659.2, 0.3, { endFreq: 520, attack: 0.0015, decay: 95 });
      addTone(buf, 0.012, 0.038, 440, 0.3, { endFreq: 380, attack: 0.002, decay: 82 });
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
      addTone(buf, 0.125, 0.28, 1318.51, 0.2, { decay: 8.5 });
      return finalizeSamples(buf);
    }
    case "successChime": {
      const buf = new Float32Array(Math.floor(0.36 * SAMPLE_RATE));
      addTone(buf, 0, 0.24, 783.99, 0.3, { decay: 10.5 });
      addTone(buf, 0.075, 0.28, 1174.66, 0.32, { decay: 8.2 });
      addTone(buf, 0.075, 0.2, 2349.32, 0.08, { attack: 0.002, decay: 14 });
      return finalizeSamples(buf);
    }
  }
}

const UI_VOLUMES: Record<UISoundKind, number> = {
  primaryTap: 0.32,
  softTap: 0.22,
  toggleOn: 0.36,
  toggleOff: 0.3,
  sheetOpen: 0.28,
  sheetClose: 0.22,
  equipChime: 0.42,
  successChime: 0.38,
};

class WebAudioSoundEngine {
  private ctx: AudioContext | null = null;
  private cache = new Map<string, AudioBuffer>();
  private activeCardSource: AudioBufferSourceNode | null = null;
  private idleSuspendTimer: number | null = null;
  private cardPlayGen = 0;
  private lastTapAt = 0;
  private enabled = true;

  constructor() {
    try {
      const saved = typeof localStorage !== "undefined" ? localStorage.getItem(SOUND_ENABLED_KEY) : null;
      this.enabled = saved === null ? true : saved === "true";
    } catch {
      this.enabled = true;
    }
    if (typeof window !== "undefined") {
      window.addEventListener("storage", (ev) => {
        if (ev.key === SOUND_ENABLED_KEY) this.syncExternalEnabled(ev.newValue !== "false");
      });
    }
    if (typeof document !== "undefined") {
      document.addEventListener("visibilitychange", () => {
        if (document.hidden) {
          this.stopCardSound();
          this.purgeCache();
          this.suspendContextNow();
        }
      });
    }
  }

  isEnabled(): boolean {
    return this.enabled;
  }

  syncExternalEnabled(next: boolean): void {
    this.enabled = next;
    if (!next) {
      this.stopCardSound();
      this.purgeCache();
      this.closeContext();
    }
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
      this.closeContext();
    } else {
      this.play("successChime");
    }
  }

  stopCardSound(): void {
    this.cardPlayGen += 1;
    const src = this.activeCardSource;
    this.activeCardSource = null;
    if (!src) return;
    try {
      src.onended = null;
      src.stop();
      src.disconnect();
    } catch (err) {
      console.debug("[sound] stopCardSound skipped:", err);
    }
  }

  purgeCache(): void {
    this.cache.clear();
  }

  private clearIdleTimer(): void {
    if (this.idleSuspendTimer !== null && typeof window !== "undefined") {
      window.clearTimeout(this.idleSuspendTimer);
      this.idleSuspendTimer = null;
    }
  }

  private suspendContextNow(): void {
    this.clearIdleTimer();
    if (this.ctx && this.ctx.state === "running") {
      void this.ctx.suspend().catch(() => undefined);
    }
  }

  private scheduleIdleSuspend(delayMs = 2500): void {
    this.clearIdleTimer();
    if (typeof window === "undefined") return;
    this.idleSuspendTimer = window.setTimeout(() => {
      this.idleSuspendTimer = null;
      if (!this.activeCardSource && this.ctx && this.ctx.state === "running") {
        void this.ctx.suspend().catch(() => undefined);
      }
    }, delayMs);
  }

  private closeContext(): void {
    this.clearIdleTimer();
    const c = this.ctx;
    this.ctx = null;
    if (c && c.state !== "closed") void c.close().catch(() => undefined);
  }

  private ensureContext(): AudioContext | null {
    if (typeof window === "undefined") return null;
    const Ctor = window.AudioContext;
    if (!Ctor) return null;
    if (!this.ctx || this.ctx.state === "closed") this.ctx = new Ctor();
    this.clearIdleTimer();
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

  private playBuffer(ctx: AudioContext, buffer: AudioBuffer, volume: number, isCard: boolean): void {
    const src = ctx.createBufferSource();
    const gain = ctx.createGain();
    gain.gain.value = volume;
    src.buffer = buffer;
    src.connect(gain);
    gain.connect(ctx.destination);
    if (isCard) this.activeCardSource = src;
    src.onended = () => {
      if (isCard && this.activeCardSource === src) this.activeCardSource = null;
      try {
        src.disconnect();
        gain.disconnect();
      } catch (err) {
        console.debug("[sound] node disconnect skipped:", err);
      }
      this.scheduleIdleSuspend();
    };
    src.start();
    this.scheduleIdleSuspend(Math.max(isCard ? 3000 : 2500, Math.ceil(buffer.duration * 1000) + 1500));
  }

  play(kind: UISoundKind): void {
    if (!this.enabled) return;
    if (kind === "primaryTap" || kind === "softTap") {
      const now = performance.now();
      if (now - this.lastTapAt < 24) return;
      this.lastTapAt = now;
    }
    const ctx = this.ensureContext();
    if (!ctx) return;
    const buffer = this.getOrBuildBuffer(ctx, `ui.${kind}`, () => synthesizeUISamples(kind));
    this.playBuffer(ctx, buffer, UI_VOLUMES[kind], false);
  }

  playCardSignature(level: number, unlocked: boolean): void {
    if (!this.enabled) return;
    const clamped = Math.max(1, Math.min(9, level));
    this.stopCardSound();
    const gen = this.cardPlayGen;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const key = `card.${clamped}.${unlocked ? "u" : "l"}`;
    const cached = this.cache.get(key);
    if (cached) {
      this.playBuffer(ctx, cached, unlocked ? 0.45 : 0.3, true);
      return;
    }
    void import("./cardSounds")
      .then(({ synthesizeCardSamples }) => {
        if (!this.enabled || this.cardPlayGen !== gen) return;
        const activeCtx = this.ensureContext();
        if (!activeCtx) return;
        const buffer = this.getOrBuildBuffer(activeCtx, key, () => synthesizeCardSamples(clamped, !unlocked));
        this.playBuffer(activeCtx, buffer, unlocked ? 0.45 : 0.3, true);
      })
      .catch((err) => console.debug("[sound] lazy card sound load skipped:", err));
  }
}

export const soundEngine = new WebAudioSoundEngine();
