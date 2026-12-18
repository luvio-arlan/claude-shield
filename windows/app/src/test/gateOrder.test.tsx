import { act, renderHook, waitFor } from "@testing-library/react";
import { type ReactNode } from "react";
import { expect, it, vi } from "vitest";
import { getShieldBridge } from "@/bridge/tauri";
import { ShieldProvider } from "@/state/ShieldContext";
import { useShield } from "@/state/useShield";
import { computeTelemetryFlags } from "@/types/helpers";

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
