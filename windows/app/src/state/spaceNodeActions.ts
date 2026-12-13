import type { ShieldBridge } from "@/bridge/types";
import type { PurityReport } from "@/types/core";
import type { MihomoNodeMeta } from "./nodeHelpers";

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
  } catch (err) {
    console.warn("[mihomo] optional GLOBAL group sync failed:", err);
  }
  return true;
}

/** The native job finishes verification or recovery even if its WebView disappears. */
export async function executeTransactionalSpaceSwitch(
  bridge: ShieldBridge,
  fromId: string | undefined,
  targetId: string,
): Promise<{ ok: boolean; message: string }> {
  if (!fromId) return { ok: false, message: "当前空间尚未加载，请稍后再试" };
  try {
    const out = await bridge.switch_space({ id: targetId, fromId });
    return {
      ok: out.ok && out.stage === "verified" && out.store.active_profile_id === targetId,
      message: out.message,
    };
  } catch (error) {
    // A missing reply isn't permission to roll back a later switch from another window.
    const marker = await bridge.space_action({ action: "inflight" }).catch(() => null);
    if (marker?.from_id === fromId && marker.to_id === targetId) {
      return { ok: false, message: "空间切换尚未确认，若持续未完成，请重新启动应用恢复" };
    }
    return { ok: false, message: typeof error === "string" ? error : "无法确认切换结果，正在刷新当前空间" };
  }
}

export async function evaluateAutoNodeFailover(params: {
  bridge: ShieldBridge;
  autoEnabled: boolean;
  profileId: string;
  group: string;
  currentNode: string;
  nodes: string[];
  nodeMeta: Record<string, MihomoNodeMeta>;
  purity: PurityReport;
}): Promise<{ switched: boolean; message: string | null }> {
  const { bridge, autoEnabled, profileId, group, currentNode, nodes, nodeMeta, purity } = params;
  if (!profileId || !group || !currentNode || !purity.country_code) {
    return { switched: false, message: null };
  }
  try {
    const result = await bridge.evaluate_node_switch({
      input: {
        auto_enabled: autoEnabled,
        profile_id: profileId,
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
    return {
      switched: autoEnabled && result.action === "switch",
      message: result.action === "none" ? null : result.message,
    };
  } catch (error) {
    return { switched: false, message: typeof error === "string" ? error : "无法确认节点状态，请稍后再试" };
  }
}
