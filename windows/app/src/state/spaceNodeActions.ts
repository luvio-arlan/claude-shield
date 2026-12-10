import type { ShieldBridge } from "@/bridge/types";
import type { IdentityProfile, PurityReport, SpaceSwitchOutcome } from "@/types/core";
import type { MihomoNodeMeta } from "./nodeHelpers";

function isSpaceSwitchOutcome(v: unknown): v is SpaceSwitchOutcome {
  return typeof v === "object" && v !== null && "ok" in v && "message" in v;
}

/** Switch a Mihomo selector group (and `GLOBAL` when Mihomo is in global mode). */
export async function switchMihomoSelection(
  bridge: ShieldBridge,
  group: string,
  node: string,
): Promise<boolean> {
  const encodedGroup = encodeURIComponent(group);
  const res = await bridge.mihomo_request({
    method: "PUT",
    path: `/proxies/${encodedGroup}`,
    body: JSON.stringify({ name: node }),
  });
  if (!res.ok) return false;
  try {
    const cfgResp = await bridge.mihomo_request({ method: "GET", path: "/configs" });
    if (cfgResp.ok && cfgResp.body) {
      const parsed = JSON.parse(cfgResp.body) as { mode?: string };
      if (parsed.mode?.toLowerCase() === "global" && group.toUpperCase() !== "GLOBAL") {
        await bridge.mihomo_request({
          method: "PUT",
          path: "/proxies/GLOBAL",
          body: JSON.stringify({ name: node }),
        });
      }
    }
  } catch {
    // Non-fatal: group switch already succeeded.
  }
  return true;
}

/** Recover any space switch interrupted by a crash/reboot on startup. */
export async function recoverInflightSpaceSwitch(
  bridge: ShieldBridge,
): Promise<string | null> {
  try {
    const inflight = await bridge.space_action({ action: "inflight" });
    if (!inflight || typeof inflight !== "object" || !("target_id" in inflight)) {
      return null;
    }
    const rolled = await bridge.space_action({ action: "rollback" });
    if (isSpaceSwitchOutcome(rolled)) {
      return rolled.message;
    }
  } catch {
    // Ignore when core has no inflight marker.
  }
  return null;
}

/** Transactional space switch (begin -> Mihomo node -> verify -> rollback on failure). */
export async function executeTransactionalSpaceSwitch(
  bridge: ShieldBridge,
  target: IdentityProfile | undefined,
  targetId: string,
): Promise<{ ok: boolean; message: string }> {
  if (!bridge.isTauriRuntime()) {
    const out = await bridge.switch_profile({ id: targetId });
    return { ok: out.ok, message: out.message };
  }
  const begin = await bridge.space_action({ action: "begin", a: targetId });
  if (!isSpaceSwitchOutcome(begin) || !begin.ok) {
    const out = await bridge.switch_profile({ id: targetId });
    return { ok: out.ok, message: out.message };
  }
  if (target?.mihomo_group && target?.mihomo_node) {
    await switchMihomoSelection(bridge, target.mihomo_group, target.mihomo_node);
  }
  const verified = await bridge.space_action({ action: "verify", a: targetId });
  if (isSpaceSwitchOutcome(verified) && verified.ok) {
    return { ok: true, message: verified.message };
  }
  const rolled = await bridge.space_action({ action: "rollback" });
  const failMsg = isSpaceSwitchOutcome(verified) ? verified.message : "目标空间出口核验未通过，已回滚";
  const suffix = isSpaceSwitchOutcome(rolled) && rolled.ok ? "（已自动回滚）" : "";
  return { ok: false, message: `${failMsg}${suffix}` };
}

/** Evaluate same-country auto node failover when current exit purity degrades. */
export async function evaluateAutoNodeFailover(params: {
  bridge: ShieldBridge;
  group: string;
  currentNode: string;
  nodes: string[];
  nodeMeta: Record<string, MihomoNodeMeta>;
  purity: PurityReport;
}): Promise<{ switched: boolean; message: string | null }> {
  const { bridge, group, currentNode, nodes, nodeMeta, purity } = params;
  if (!group || !currentNode || nodes.length < 2 || !purity.country_code) {
    return { switched: false, message: null };
  }
  const plan = await bridge.plan_node_switch({
    input: {
      group,
      current_node: currentNode,
      current_country: purity.country_code,
      purity_score: purity.purity_score,
      candidates: nodes.map((name) => ({
        name,
        delay_ms: nodeMeta[name]?.lastDelayMs ?? null,
      })),
    },
  });
  if (plan.action !== "switch" || !plan.target || plan.target === currentNode) {
    return { switched: false, message: null };
  }
  const began = await bridge.begin_node_switch({
    group,
    from: currentNode,
    to: plan.target,
    country: purity.country_code,
  });
  if (!began.ok) return { switched: false, message: null };
  const applied = await switchMihomoSelection(bridge, group, plan.target);
  if (!applied) {
    await switchMihomoSelection(bridge, group, currentNode);
    return { switched: false, message: "自动换节点失败，已保持原节点" };
  }
  const done = await bridge.complete_node_switch();
  if (!done.ok) {
    await switchMihomoSelection(bridge, group, currentNode);
    return { switched: false, message: done.message || "候选节点校验未通过，已恢复原节点" };
  }
  return { switched: true, message: done.message || `已自动切换至同地区节点「${plan.target}」` };
}
