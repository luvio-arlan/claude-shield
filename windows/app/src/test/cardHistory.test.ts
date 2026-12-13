import { it, expect } from "vitest";
import { acquisitionLabel, recordUnlocks } from "@/state/cardHistory";
import { synthesizeCardSamples } from "@/audio/soundEngine";

it("keeps unknown dates on migration and remembers the first observed unlock across level changes", () => {
  localStorage.removeItem("guardian.firstUnlock.v6");
  recordUnlocks(3);
  expect(acquisitionLabel(1, true, 0)).toBe("初始卡面");
  expect(acquisitionLabel(3, true, 100)).toBe("获得时间未记录");
  expect(acquisitionLabel(4, false, 200)).toBe("200 分解锁");
  recordUnlocks(6, Date.UTC(2026, 1, 1));
  const label = acquisitionLabel(4, true, 200);
  expect(label).toContain("2026");
  recordUnlocks(2);
  expect(acquisitionLabel(4, false, 200)).toBe(label);
  recordUnlocks(9, Date.UTC(2027, 1, 1));
  expect(acquisitionLabel(4, true, 200)).toBe(label);
  localStorage.removeItem("guardian.firstUnlock.v6");
});

it("renders nine distinct finite soundscapes with headroom and quiet tails", () => {
  const signatures = new Set<string>();
  for (let i = 1; i <= 9; i++) {
    const samples = synthesizeCardSamples(i, false);
    expect(samples.every(v => Number.isFinite(v) && Math.abs(v) <= 0.8)).toBe(true);
    expect(Math.abs(samples.at(-1) ?? 1)).toBeLessThan(0.001);
    signatures.add(samples.slice(10000, 10008).join(","));
  }
  expect(signatures.size).toBe(9);
});
