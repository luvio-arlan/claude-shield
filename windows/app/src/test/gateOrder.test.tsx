import { act, renderHook, waitFor } from "@testing-library/react";
import { type ReactNode } from "react";
import { expect, it, vi } from "vitest";
import { getShieldBridge } from "@/bridge/tauri";
import { ShieldProvider } from "@/state/ShieldContext";
import { INITIAL_TELEMETRY } from "@/state/nodeHelpers";
import { useLiveTelemetry } from "@/state/useLiveTelemetry";
import { useShield } from "@/state/useShield";
import { computeTelemetryFlags, resolveShieldStatusPresentation } from "@/types/helpers";

it("keeps the last live cut across reordered gate events, stale telemetry and an inflight refresh", async () => {
  const bridge = getShieldBridge();
  const callbacks = new Map<string, (data: unknown) => void>();
  const spy = vi.spyOn(bridge, "subscribe").mockImplementation(async (name, fn) => {
    callbacks.set(name, fn);
    return () => { callbacks.delete(name); };
  });
  const wrapper = ({ children }: { children: ReactNode }) => <ShieldProvider surface="popover">{children}</ShieldProvider>;
  const { result, unmount } = renderHook(() => useShield(), { wrapper });
  try {
    await waitFor(() => expect(result.current.gateStatus?.mode).toBe("open"));
    const initial = result.current.snapshot;
    const gate = result.current.gateStatus;
    const push = callbacks.get("gate-updated");
    const probe = callbacks.get("telemetry-updated");
    if (!gate || !push || !probe) throw new Error("Missing live gate subscriptions");
    const open = { ...gate, status_revision: 3 };
    const cut = { ...open, mode: "tripped_drift", reason: "ip_drift", status_revision: 4 };
    await act(async () => {
      const refresh = result.current.refreshAll();
      push(cut);
      push(open);
      probe(initial);
      await refresh;
    });
    expect(result.current.gateStatus?.mode).toBe("tripped_drift");
    expect(result.current.snapshot.defenses.gate_mode).toBe("tripped_drift");
    expect(computeTelemetryFlags(result.current.snapshot).isSafe).toBe(false);
    act(() => push({ ...open, daemon_pid: 42, status_revision: 0 }));
    expect(result.current.snapshot.defenses.gate_mode).toBe("open");
  } finally {
    unmount();
    spy.mockRestore();
  }
});

it("publishes the live cut even when an unrelated firewall lookup fails", async () => {
  const bridge = getShieldBridge();
  const wrapper = ({ children }: { children: ReactNode }) => <ShieldProvider surface="popover">{children}</ShieldProvider>;
  const { result, unmount } = renderHook(() => useShield(), { wrapper });
  try {
    await waitFor(() => expect(result.current.gateStatus?.mode).toBe("open"));
    const gate = await bridge.get_gate_status();
    vi.spyOn(bridge, "get_gate_status").mockResolvedValueOnce({ ...gate, mode: "tripped_drift", status_revision: 10 });
    vi.spyOn(bridge, "get_firewall_status").mockRejectedValueOnce(new Error("offline"));
    await act(() => result.current.refreshAll());
    expect(result.current.snapshot.defenses.gate_mode).toBe("tripped_drift");
  } finally {
    unmount();
    vi.restoreAllMocks();
  }
});

it("preserves cached running gate mode on cold telemetry mount before live IPC arrives", () => {
  const { result } = renderHook(() => useLiveTelemetry());
  const cachedOpen = {
    ...INITIAL_TELEMETRY,
    expected_ip: "198.51.100.10",
    proxy: { ...INITIAL_TELEMETRY.proxy, reachable: true, ip: "198.51.100.10", loc: "US" },
    tun: { ...INITIAL_TELEMETRY.tun, reachable: true, ip: "198.51.100.10", loc: "US" },
    claude_edge: { ...INITIAL_TELEMETRY.claude_edge, reachable: true, ip: "198.51.100.10", loc: "US" },
    defenses: { ...INITIAL_TELEMETRY.defenses, gate_running: true, gate_mode: "open" },
  };
  act(() => result.current.setSnapshot(cachedOpen));
  expect(result.current.gateStatus).toBeNull();
  expect(result.current.snapshot.defenses.gate_running).toBe(true);
  expect(result.current.snapshot.defenses.gate_mode).toBe("open");
});

it("renders calm warn presentation when FlapGuard cooldown_remaining_secs is active", () => {
  const snap = {
    ...INITIAL_TELEMETRY,
    expected_ip: "198.51.100.10",
    proxy: { ...INITIAL_TELEMETRY.proxy, reachable: true, ip: "198.51.100.10", loc: "US" },
    tun: { ...INITIAL_TELEMETRY.tun, reachable: true, ip: "198.51.100.10", loc: "US" },
    claude_edge: { ...INITIAL_TELEMETRY.claude_edge, reachable: true, ip: "198.51.100.10", loc: "US" },
    defenses: { ...INITIAL_TELEMETRY.defenses, gate_running: true, gate_mode: "tripped_drift" },
  };
  const gate = {
    running: true,
    mode: "tripped_drift",
    reason: "backend_restart",
    gate_port: 17897,
    upstream_port: 7897,
    active_tunnels: 0,
    total_allowed: 12,
    blocked_telemetry: 0,
    blocked_fail_closed: 3,
    telemetry_block_enabled: true,
    daemon_pid: 99,
    recent_audit: [],
    cooldown_remaining_secs: 18,
  };
  const status = resolveShieldStatusPresentation(snap, undefined, "steady", gate);
  expect(status.tone).toBe("warn");
  expect(status.heroChip).toBe("冷却中");
  expect(status.heroHeading).toContain("18s");
  const cached = { ...snap, defenses: { ...snap.defenses, gate_mode: "open" } };
  const live = { ...gate, cooldown_remaining_secs: 0 };
  expect(resolveShieldStatusPresentation(cached, undefined, "steady", live).heroHeading).toBe("代理后端中断");
  expect(resolveShieldStatusPresentation(cached, undefined, "steady", null).tone).not.toBe("good");
});
