import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { createMockBridge } from "@/bridge/mockAdapter";
import { useAppUpdater } from "@/state/useAppUpdater";
import { useUsageGuard } from "@/state/useUsageGuard";
import { parseFirewallRules } from "@/state/firewallFormatter";
import { buildGuardianBoardSnapshot } from "@/state/eventsAnalytics";
import { INITIAL_TELEMETRY } from "@/state/nodeHelpers";
import { type AppUpdateInfo, type PfGuardStatus, type ShieldEvent, type ShieldEventsWeeklySummary, type UsageReport } from "@/types/core";
import { resolveShieldStatusPresentation } from "@/types/helpers";

afterEach(() => {
  vi.useRealTimers();
  localStorage.removeItem("claude-shield.last-update-check-at");
});

it("cancels queued update checks when the console stops auto-checking", async () => {
  vi.useFakeTimers();
  const bridge = createMockBridge();
  bridge.isTauriRuntime = () => true;
  const check = vi.spyOn(bridge, "check_app_update");
  const toast = vi.fn();
  const { rerender } = renderHook((enabled) => useAppUpdater(bridge, toast, enabled), { initialProps: true });
  rerender(false);
  await act(() => vi.advanceTimersByTimeAsync(5000));
  expect(check).not.toHaveBeenCalled();
  rerender(true);
  await act(() => vi.advanceTimersByTimeAsync(3000));
  expect(check).toHaveBeenCalledTimes(1);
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

it("computes fair prorated status badges and tooltips for both 本周 and 近 30 天", () => {
  // Local Wednesday / Monday fixture: Monday 2026-12-14 16:48 (16.8h = 0.70 day into the week)
  const mondayStart = new Date(2026, 11, 14, 0, 0, 0);
  const weekStartTs = Math.floor(mondayStart.getTime() / 1000);
  const now = new Date((weekStartTs + Math.round(0.7 * 86_400)) * 1000);
  const guardSince19d = weekStartTs - 18 * 86_400; // 19 days guarded (4 days in earlier 15d window)

  const makeEv = (ts: number, kind: string, count: number): ShieldEvent => ({
    ts,
    kind,
    detail: kind === "gate_trip" ? "drift" : "",
    count,
    profile_id: "primary",
  });

  // 1) Same daily pace on Monday (70 in 0.7d vs 700 in 7d) must read 基本持平, NOT -90%
  const steadyEvents: ShieldEvent[] = [
    makeEv(weekStartTs + 3600, "leak_blocked", 70),
    makeEv(weekStartTs - 3 * 86_400, "leak_blocked", 700),
  ];
  const steadySummary: ShieldEventsWeeklySummary = {
    week_start_ts: weekStartTs,
    gate_trips: 0,
    leaks_blocked: 70,
    telemetry_blocked: 0,
    purity_changes: 0,
    protections: 70,
    last_week_protections: 700,
    last_node_switch_ts: null,
    last_node_switch_to: null,
    guard_since_ts: guardSince19d,
    guarded_days: 19,
  };
  const steadySnap = buildGuardianBoardSnapshot(steadyEvents, steadySummary, now);
  expect(steadySnap.weekElapsedDays).toBe(1);
  expect(steadySnap.monthElapsedDays).toBe(19);
  expect(steadySnap.deep.weekDeltas.protections.badgeText).toBe("基本持平");
  expect(steadySnap.deep.weekDeltas.protections.tone).toBe("steady");
  expect(steadySnap.deep.weekDeltas.protections.tooltipText).toContain("上周同进度");

  // 2) Real drop (225 vs prorated 380 -> -41%) reads 更稳了, zero trips reads 零异常, partial 19d month normalizes 4d baseline
  const betterEvents: ShieldEvent[] = [
    makeEv(weekStartTs + 3600, "leak_blocked", 225),
    makeEv(weekStartTs - 3 * 86_400, "leak_blocked", 3800),
    makeEv(weekStartTs - 3 * 86_400, "gate_trip", 30),
    // Earlier half of 30d window (days -18..-15, ~3.7 days available): 400 leaks => ~108/day => ~1,620 expected over 15d
    // Recent 15d has 225 + 3800 = 4,025 leaks => > baseline => 波动偏多
    makeEv(weekStartTs - 17 * 86_400, "leak_blocked", 400),
  ];
  const betterSummary: ShieldEventsWeeklySummary = {
    ...steadySummary,
    leaks_blocked: 225,
    protections: 225,
    last_week_protections: 3830,
  };
  const betterSnap = buildGuardianBoardSnapshot(betterEvents, betterSummary, now);
  expect(betterSnap.deep.weekDeltas.protections.badgeText).toBe("更稳了");
  expect(betterSnap.deep.weekDeltas.protections.tone).toBe("better");
  expect(betterSnap.deep.weekDeltas.protections.tooltipText).toContain("异常越少说明网络越稳");
  expect(betterSnap.deep.weekDeltas.trips.badgeText).toBe("零异常");
  expect(betterSnap.deep.weekDeltas.trips.tone).toBe("better");
  expect(betterSnap.deep.monthDeltas.leaks.badgeText).toBe("波动偏多");
  expect(betterSnap.deep.monthDeltas.leaks.tooltipText).toContain("同节奏");

  // 3) Flat 19-day month (400 in ~3.7d earlier vs 1,620 in 15d recent) reads 基本持平 instead of +300%
  const flatMonthNow = new Date((weekStartTs + 4 * 86_400) * 1000);
  const flatMonthSince = Math.floor(flatMonthNow.getTime() / 1000) - 19 * 86_400; // exactly 4.0 days in earlier window
  const flatMonthEvents: ShieldEvent[] = [
    makeEv(Math.floor(flatMonthNow.getTime() / 1000) - 2 * 86_400, "leak_blocked", 1500),
    makeEv(Math.floor(flatMonthNow.getTime() / 1000) - 17 * 86_400, "leak_blocked", 400),
  ];
  const flatMonthSnap = buildGuardianBoardSnapshot(
    flatMonthEvents,
    { ...steadySummary, guard_since_ts: flatMonthSince, guarded_days: 19, last_week_protections: 0 },
    flatMonthNow,
  );
  expect(flatMonthSnap.deep.monthDeltas.leaks.badgeText).toBe("基本持平");
  expect(flatMonthSnap.deep.monthDeltas.leaks.tone).toBe("steady");

  // 4) Brand-new user (installed today, no baseline) never gets misleading warning badges
  const newSnap = buildGuardianBoardSnapshot(
    [makeEv(weekStartTs + 3600, "leak_blocked", 12)],
    { ...steadySummary, leaks_blocked: 12, protections: 12, last_week_protections: 0, guard_since_ts: weekStartTs + 60, guarded_days: 1 },
    now,
  );
  expect(newSnap.deep.weekDeltas.protections.badgeText).toBeNull();
  expect(newSnap.deep.monthDeltas.protections.badgeText).toBeNull();
});
