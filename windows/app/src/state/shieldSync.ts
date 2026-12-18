import type { ProxyGateStatus, ShieldEvent, TelemetryJson, ThemePreference } from "@/types/core";

export const THEME_KEY = "claude-shield.theme";
export const WARDROBE_KEY = "claude-shield.wardrobe-level";
export const WEEKLY_DIGEST_KEY = "claude-shield.weekly-digest";
export const AUTO_KILL_KEY = "claude-shield.auto-kill-breach";

const SYNC_CHANNEL_NAME = "claude-shield.sync";
const SEAL_GLYPHS = ["壹", "贰", "叁", "肆", "伍", "陆", "柒", "捌", "玖"] as const;
const SEAL_THRESHOLDS = [0, 40, 100, 200, 350, 550, 800, 1200, 1800] as const;

export type ShieldSyncMessage =
  | { kind: "theme"; theme: ThemePreference }
  | { kind: "wardrobe"; level: number | null }
  | { kind: "auto-kill"; enabled: boolean }
  | { kind: "weekly-digest"; enabled: boolean }
  | { kind: "sound"; enabled: boolean }
  | { kind: "refresh-state" };

export function readStoredString(key: string): string | null {
  try {
    return typeof localStorage !== "undefined" ? localStorage.getItem(key) : null;
  } catch {
    return null;
  }
}

export function writeStoredString(key: string, value: string | null): void {
  try {
    if (typeof localStorage === "undefined") return;
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch (err) {
    console.warn("[shield] localStorage write failed:", key, err);
  }
}

let sharedChannel: BroadcastChannel | null = null;
function getChannel(): BroadcastChannel | null {
  if (typeof BroadcastChannel === "undefined") return null;
  if (!sharedChannel) {
    try {
      sharedChannel = new BroadcastChannel(SYNC_CHANNEL_NAME);
    } catch {
      return null;
    }
  }
  return sharedChannel;
}

export function broadcastShieldSync(msg: ShieldSyncMessage): void {
  try {
    getChannel()?.postMessage(msg);
  } catch (err) {
    console.debug("[shield-sync] broadcast skipped:", err);
  }
}

export function subscribeShieldSync(handler: (msg: ShieldSyncMessage) => void): () => void {
  const disposers: Array<() => void> = [];
  if (typeof BroadcastChannel !== "undefined") {
    try {
      const ch = new BroadcastChannel(SYNC_CHANNEL_NAME);
      const onMsg = (ev: MessageEvent<ShieldSyncMessage>) => {
        if (ev.data && typeof ev.data === "object" && "kind" in ev.data) {
          handler(ev.data);
        }
      };
      ch.addEventListener("message", onMsg);
      disposers.push(() => {
        ch.removeEventListener("message", onMsg);
        ch.close();
      });
    } catch (err) {
      console.debug("[shield-sync] BroadcastChannel subscribe skipped:", err);
    }
  }
  if (typeof window !== "undefined") {
    const onStorage = (ev: StorageEvent) => {
      if (ev.key === THEME_KEY) {
        const next: ThemePreference = ev.newValue === "light" || ev.newValue === "dark" ? ev.newValue : "system";
        handler({ kind: "theme", theme: next });
      } else if (ev.key === WARDROBE_KEY) {
        const parsed = ev.newValue ? Number(ev.newValue) : NaN;
        handler({ kind: "wardrobe", level: parsed >= 1 && parsed <= 9 ? parsed : null });
      } else if (ev.key === AUTO_KILL_KEY) {
        handler({ kind: "auto-kill", enabled: ev.newValue !== "false" });
      } else if (ev.key === WEEKLY_DIGEST_KEY) {
        handler({ kind: "weekly-digest", enabled: ev.newValue !== "false" });
      }
    };
    window.addEventListener("storage", onStorage);
    disposers.push(() => window.removeEventListener("storage", onStorage));
  }
  return () => {
    for (const d of disposers) d();
  };
}

export function sameJson<T>(a: T, b: T): boolean {
  if (Object.is(a, b)) return true;
  if (a === null || b === null || typeof a !== "object" || typeof b !== "object") return false;
  try {
    return JSON.stringify(a) === JSON.stringify(b);
  } catch {
    return false;
  }
}

function normalizeAgeBucket(age: number | null): number {
  if (age === null || age < 60) return 0;
  return (age >= 90 ? 1000 : 0) + Math.floor(age / 60);
}

/**
 * Stabilizes incoming TelemetryJson references so unchanged 3-second polling ticks
 * do not trigger full-tree React re-renders or redundant `useUsageGuard` lock checks.
 */
export function stabilizeTelemetry(
  prev: TelemetryJson, next: TelemetryJson, gate?: Pick<ProxyGateStatus, "running" | "mode"> | null,
): TelemetryJson {
  if (gate && (next.defenses.gate_running !== gate.running || next.defenses.gate_mode !== gate.mode)) {
    next = { ...next, defenses: { ...next.defenses, gate_running: gate.running, gate_mode: gate.mode } };
  }
  const usageSame = sameJson(prev.defenses.usage, next.defenses.usage);
  const stabilized: TelemetryJson = usageSame
    ? { ...next, defenses: { ...next.defenses, usage: prev.defenses.usage } }
    : next;

  const prevComparable = {
    ...prev,
    api_latency: { ...prev.api_latency, sample_age_secs: normalizeAgeBucket(prev.api_latency.sample_age_secs) },
  };
  const nextComparable = {
    ...stabilized,
    checked_at: prev.checked_at,
    api_latency: { ...stabilized.api_latency, sample_age_secs: normalizeAgeBucket(stabilized.api_latency.sample_age_secs) },
  };
  return sameJson(prevComparable, nextComparable) ? prev : stabilized;
}

/** Lightweight 1-character Nine-Scenes seal resolver keeping `eventsAnalytics` out of the cold-start entry bundle. */
export function computeGallerySealGlyph(events: ReadonlyArray<ShieldEvent>): string {
  let gateTrips = 0;
  let leaks = 0;
  let telemetry = 0;
  let nodeSwitches = 0;
  let passedPatrols = 0;
  const activeDays = new Set<string>();
  let sleepUntil: number | null = null;

  for (const ev of events) {
    const d = new Date(ev.ts * 1000);
    activeDays.add(`${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`);
    if (ev.kind === "gate_trip") {
      sleepUntil = ev.detail === "wake" ? Number.MAX_SAFE_INTEGER : null;
      if (ev.detail !== "wake") gateTrips += ev.count;
    } else if (ev.kind === "gate_restore") {
      if (sleepUntil === Number.MAX_SAFE_INTEGER) sleepUntil = ev.ts + 65;
    } else if (ev.kind === "leak_blocked") {
      const isWake = ev.detail === "wake" || (ev.detail === "" && sleepUntil !== null && ev.ts <= sleepUntil);
      if (!isWake) leaks += ev.count;
    } else if (ev.kind === "telemetry_blocked") {
      telemetry += ev.count;
    } else if (ev.kind === "node_switch") {
      nodeSwitches += ev.count;
    } else if (ev.kind === "patrol_result" && ev.detail === "passed") {
      passedPatrols += ev.count;
    }
  }

  const power = gateTrips * 15 + leaks + telemetry + nodeSwitches * 20 + passedPatrols * 10 + activeDays.size * 12;
  let idx = 0;
  for (let i = 0; i < SEAL_THRESHOLDS.length; i += 1) {
    if (power >= (SEAL_THRESHOLDS[i] ?? 0)) idx = i;
  }
  return SEAL_GLYPHS[idx] ?? "壹";
}

export function formatVerifiedAgo(ts: number | undefined, verbose = false): string | null {
  if (!ts) return null;
  const mins = Math.max(0, Math.floor((Date.now() / 1000 - ts) / 60));
  if (mins < 1) return "刚刚核验";
  if (mins < 60) return verbose ? `${mins} 分钟前核验` : `${mins}分前`;
  if (mins < 1440) return verbose ? `${Math.floor(mins / 60)} 小时前核验` : `${Math.floor(mins / 60)}时前`;
  return verbose ? `${Math.floor(mins / 1440)} 天前核验` : `${Math.floor(mins / 1440)}天前`;
}
