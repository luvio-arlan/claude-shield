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

it("rechecks stale cached updates and upgrades installUpdate target to true latest", async () => {
  vi.useFakeTimers();
  const bridge = createMockBridge();
  bridge.isTauriRuntime = () => true;
  const v14: AppUpdateInfo = {
    version: "5.1.14",
    tag_name: "v5.1.14",
    notes_summary: "old",
    html_url: "https://github.com/luvio-arlan/claude-shield/releases/tag/v5.1.14",
    download_url: "https://github.com/luvio-arlan/claude-shield/releases/download/v5.1.14/setup.exe",
  };
  const v19: AppUpdateInfo = {
    version: "5.1.19",
    tag_name: "v5.1.19",
    notes_summary: "latest",
    html_url: "https://github.com/luvio-arlan/claude-shield/releases/tag/v5.1.19",
    download_url: "https://github.com/luvio-arlan/claude-shield/releases/download/v5.1.19/setup.exe",
  };
  const check = vi
    .spyOn(bridge, "check_app_update")
    .mockResolvedValueOnce(v14)
    .mockResolvedValueOnce(v19)
    .mockResolvedValueOnce(v19);
  const install = vi.spyOn(bridge, "install_app_update").mockResolvedValue({ ok: true, message: "ok" });
  const toast = vi.fn();
  const { result } = renderHook(() => useAppUpdater(bridge, toast));

  // Initial launch check caches v5.1.14
  await act(() => vi.advanceTimersByTimeAsync(3000));
  expect(result.current.availableUpdate?.tag_name).toBe("v5.1.14");

  // 6h later, automatic stale check must NOT bail out even though v5.1.14 is cached -> advances to v5.1.19
  await act(() => vi.advanceTimersByTimeAsync(6 * 3600 * 1000));
  expect(check).toHaveBeenCalledTimes(2);
  expect(result.current.availableUpdate?.tag_name).toBe("v5.1.19");

  // Even if caller passes stale v5.1.14 into installUpdate, it refreshes and installs v5.1.19
  await act(() => result.current.installUpdate(v14));
  expect(install).toHaveBeenCalledWith({ info: v19 });
});
