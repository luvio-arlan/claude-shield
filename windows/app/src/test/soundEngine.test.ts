import { it, expect } from "vitest";
import { synthesizeCardSamples } from "@/audio/soundEngine";

it("renders nine distinct finite soundscapes with headroom and quiet tails", () => {
  const signatures = new Set<string>();
  for (let i = 1; i <= 9; i++) {
    const samples = synthesizeCardSamples(i, false);
    expect(samples.every((v) => Number.isFinite(v) && Math.abs(v) <= 0.8)).toBe(true);
    expect(Math.abs(samples.at(-1) ?? 1)).toBeLessThan(0.001);
    signatures.add(samples.slice(10000, 10008).join(","));
  }
  expect(signatures.size).toBe(9);
});
