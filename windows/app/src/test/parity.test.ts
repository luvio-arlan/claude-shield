import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { createMockBridge } from "@/bridge/mockAdapter";
import { useAppUpdater } from "@/state/useAppUpdater";
import { useUsageGuard } from "@/state/useUsageGuard";
import { parseFirewallRules } from "@/state/firewallFormatter";
import { INITIAL_TELEMETRY } from "@/state/nodeHelpers";
import { type AppUpdateInfo, type PfGuardStatus, type UsageReport } from "@/types/core";
import { resolveShieldStatusPresentation } from "@/types/helpers";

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

it("parses real Windows WFP [weight] rules accurately and stays calm on retrying network phase", () => {
  const fw: PfGuardStatus = {
    anchor_name: "com.local.claude.shield.wfp",
    anchor_file_exists: true,
    pf_conf_hooked: true,
    launch_daemon_installed: true,
    kernel_verified: true,
    active_rules_count: 5,
    active: true,
    loaded_rules: [
      "Claude Shield WFP (5 filters)",
      "[13] block v6 tcp any -> any",
      "[10] block v4 udp 443 -> any",
      "[10] block v4 tcp 443 doh 1.1.1.1",
      "[12] permit v4 loopback 127.0.0.1:7897",
      "[8] permit v4 luid 0x10000001 tun",
    ].join("\n"),
    verified_at: "2026-12-10T10:00:00Z",
    note: "ok",
  };
  const parsed = parseFirewallRules(fw);
  expect(parsed.blockCount).toBe(3);
  expect(parsed.allowCount).toBe(2);
  expect(parsed.totalCount).toBe(5);
  expect(parsed.groups.some((g) => g.id === "ipv6_block")).toBe(true);
  expect(parsed.groups.some((g) => g.id === "quic_webrtc_block")).toBe(true);
  expect(parsed.groups.some((g) => g.id === "doh_block")).toBe(true);

  const retrying = resolveShieldStatusPresentation(
    { ...INITIAL_TELEMETRY, expected_ip: "203.0.113.10" },
    undefined,
    "retrying",
  );
  expect(retrying.tone).toBe("warn");
  expect(retrying.heroChip).toBe("复测中");
});

it("opens the release page when a refreshed release only offers a portable archive", async () => {
  const bridge = createMockBridge();
  const release = { tag_name: "v5.3.0", version: "5.3.0", notes_summary: "",
    html_url: "https://github.com/luvio-arlan/claude-shield/releases/tag/v5.3.0", download_url: null };
  vi.spyOn(bridge, "check_app_update").mockResolvedValue(release);
  const install = vi.spyOn(bridge, "install_app_update");
  const open = vi.spyOn(window, "open").mockReturnValue(null);
  try {
    const { result } = renderHook(() => useAppUpdater(bridge, vi.fn()));
    await act(() => result.current.installUpdate({ ...release, download_url: "old-setup.exe" }));
    expect(install).not.toHaveBeenCalled();
    expect(open).toHaveBeenCalledWith(release.html_url, "_blank", "noopener,noreferrer");
    expect(result.current.updatePhase.kind).toBe("available");
  } finally {
    open.mockRestore();
  }
});
