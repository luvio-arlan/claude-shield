import { expect, it, vi } from "vitest";
import inflight from "./space-switch-inflight.json";
import { createMockBridge } from "@/bridge/mockAdapter";
import { evaluateAutoNodeFailover, executeTransactionalSpaceSwitch } from "@/state/spaceNodeActions";

it("respects native refusal, no-op success and rollback without a second mutation", async () => {
  const bridge = createMockBridge();
  const store = await bridge.get_profiles();
  const from = store.active_profile_id;
  const outcome = { store, from_name: from, to_name: "other", expected_ip: null, observed_ip: null };
  const begin = vi.spyOn(bridge, "switch_space")
    .mockResolvedValueOnce({ ...outcome, ok: false, stage: "failed", message: "busy" })
    .mockResolvedValueOnce({ ...outcome, ok: true, stage: "verified", message: "active" })
    .mockResolvedValueOnce({ ...outcome, ok: true, stage: "returned", message: "returned" })
    .mockResolvedValueOnce({ ...outcome, ok: true, stage: "verified", message: "stale" });
  const action = vi.spyOn(bridge, "space_action");
  const select = vi.spyOn(bridge, "mihomo_request");
  const run = (target: string) => executeTransactionalSpaceSwitch(bridge, from, target);
  expect(await run("other")).toEqual({ ok: false, message: "busy" });
  expect((await run(from)).ok).toBe(true);
  expect((await run("other")).ok).toBe(false);
  expect((await run("other")).ok).toBe(false);
  expect(begin).toHaveBeenCalledTimes(4);
  expect(action).not.toHaveBeenCalled();
  expect(select).not.toHaveBeenCalled();
});

it("only reconciles the matching marker when a native reply is lost", async () => {
  const bridge = createMockBridge();
  vi.spyOn(bridge, "switch_space").mockRejectedValue("timeout");
  const action = vi.spyOn(bridge, "space_action").mockResolvedValue(inflight);
  expect((await executeTransactionalSpaceSwitch(bridge, "old", "new")).message).toContain("尚未确认");
  expect((await executeTransactionalSpaceSwitch(bridge, "old", "different")).message).toBe("timeout");
  expect(action.mock.calls).toEqual([[{ action: "inflight" }], [{ action: "inflight" }]]);
});

it("passes the user setting to the native planner and surfaces notifications and errors", async () => {
  const bridge = createMockBridge();
  const purity = await bridge.run_purity_audit();
  const plan = { target: "b", target_delay_ms: 25, trigger: "purity_low", probe_names: [] };
  const evaluate = vi.spyOn(bridge, "evaluate_node_switch")
    .mockResolvedValueOnce({ ...plan, action: "notify", message: "notice" })
    .mockResolvedValueOnce({ ...plan, action: "switch", message: "done" })
    .mockResolvedValueOnce({ ...plan, action: "none", message: "idle" })
    .mockRejectedValueOnce("unavailable");
  const run = (autoEnabled: boolean) => evaluateAutoNodeFailover({
    bridge, autoEnabled, profileId: "primary", group: "g", currentNode: "a", nodes: ["a", "b"],
    nodeMeta: {}, purity: { ...purity, country_code: "US", purity_score: 30 },
  });
  expect(await run(false)).toEqual({ switched: false, message: "notice" });
  expect(await run(true)).toEqual({ switched: true, message: "done" });
  expect(await run(false)).toEqual({ switched: false, message: null });
  expect(await run(true)).toEqual({ switched: false, message: "unavailable" });
  expect(evaluate.mock.calls.map(([p]) => p.input.auto_enabled)).toEqual([false, true, false, true]);
});
