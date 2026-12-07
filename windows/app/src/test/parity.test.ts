import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { createMockBridge } from "@/bridge/mockAdapter";
import { useAppUpdater } from "@/state/useAppUpdater";
import { useUsageGuard } from "@/state/useUsageGuard";
import type { AppUpdateInfo, UsageReport } from "@/types/core";

afterEach(() => {
  vi.useRealTimers();
  localStorage.removeItem("claude-shield.last-update-check-at");
});

it("keeps a manual result when a slower launch check finishes, and clears it after 10 seconds", async () => {
  vi.useFakeTimers();
  const bridge = createMockBridge();
  bridge.isTauriRuntime = () => true;
  let finishSilent!: (info: AppUpdateInfo) => void;
  const check = vi.spyOn(bridge, "check_app_update").mockImplementationOnce(() => new Promise((resolve) => { finishSilent = resolve; }));
  const toast = vi.fn();
  const { result } = renderHook(() => useAppUpdater(bridge, toast));
  await act(() => vi.advanceTimersByTimeAsync(3000));
  expect(check).toHaveBeenCalledTimes(1);
  expect(result.current.updatePhase.kind).toBe("idle");
  await act(() => result.current.checkForUpdates(true));
  await act(async () => finishSilent({ version: "old", tag_name: "old", notes_summary: "", html_url: "", download_url: null }));
  expect(result.current.updatePhase.kind).toBe("upToDate");
  expect(toast).toHaveBeenCalledTimes(1);
  expect(Number(localStorage.getItem("claude-shield.last-update-check-at"))).toBe(Date.now());
  await act(() => vi.advanceTimersByTimeAsync(10_000));
  expect(result.current.updatePhase.kind).toBe("idle");
});

it("throttles repeated usage alerts by driver and strict block attempts by finding", async () => {
  vi.useFakeTimers();
  const bridge = createMockBridge();
  const action = vi.spyOn(bridge, "usage_guard_action");
  const refresh = vi.fn(async () => {});
  const toast = vi.fn();
  const usage: UsageReport = { strict: false, concurrent_sessions: 1, hourly_output_tokens: null,
    findings: [{ kind: "orchestrated", pids: ["72"], driver: "runner", title: "后台调用", detail: "" }] };
  const { rerender } = renderHook((report) => useUsageGuard(bridge, report, refresh, toast), { initialProps: usage });
  await act(async () => rerender({ ...usage }));
  expect(action.mock.calls).toEqual([[{ action: "alert", arg: "orchestrated" }]]);
  await act(async () => rerender({ ...usage, strict: true }));
  await act(async () => rerender({ ...usage, strict: true }));
  expect(action).toHaveBeenCalledTimes(2);
  vi.advanceTimersByTime(30_000);
  await act(async () => rerender({ ...usage, strict: true }));
  expect(action).toHaveBeenCalledTimes(3);
  expect(action).toHaveBeenLastCalledWith({ action: "block", arg: "72" });
});
