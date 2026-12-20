import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ShieldBridge } from "@/bridge/types";
import {
  SAFE_PURITY_THRESHOLD,
  type ProfileStoreSnapshot,
  type PurityReport,
  type WindowSurface,
} from "@/types/core";
import type { MihomoNodeMeta } from "./nodeHelpers";
import { evaluateAutoNodeFailover } from "./spaceNodeActions";

const AUTO_SWITCH_KEY = "claude-shield.node-auto-switch";
const PREFERRED_GROUP_KEY = "claude-shield.node-preferred-group";
const IGNORED_PROXY_NODES = new Set(["DIRECT", "REJECT", "PASS", "COMPATIBLE"]);

function filterSelectableNodes(all: string[]): string[] {
  const out: string[] = [];
  for (const node of all) {
    if (!IGNORED_PROXY_NODES.has(node.toUpperCase())) {
      out.push(node);
    }
  }
  return out;
}

function readKey(key: string): string | null {
  try {
    return typeof localStorage !== "undefined" ? localStorage.getItem(key) : null;
  } catch (err) {
    console.warn("[mihomo] localStorage read failed:", key, err);
    return null;
  }
}

function writeKey(key: string, value: string | null): void {
  try {
    if (typeof localStorage === "undefined") return;
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch (err) {
    console.warn("[mihomo] localStorage write failed:", key, err);
  }
}

export function useMihomoNodes(params: {
  bridge: ShieldBridge;
  surface: WindowSurface;
  profileStore: ProfileStoreSnapshot | null;
  purity: PurityReport | null;
  showToast: (msg: string) => void;
  onSwitched: () => void;
}) {
  const { bridge, surface, profileStore, purity, showToast, onSwitched } = params;
  const [autoNodeSwitch, setAutoNodeSwitch] = useState(() => readKey(AUTO_SWITCH_KEY) === "true");
  const [preferredGroup, setPreferredGroupState] = useState<string | null>(() => readKey(PREFERRED_GROUP_KEY));
  const [selectorGroups, setSelectorGroups] = useState<string[]>([]);
  const [groupNodes, setGroupNodes] = useState<Record<string, string[]>>({});
  const [groupCurrentNode, setGroupCurrentNode] = useState<Record<string, string>>({});
  const [nodeMeta, setNodeMeta] = useState<Record<string, MihomoNodeMeta>>({});
  const [mihomoListenPort, setMihomoListenPort] = useState<number | null>(null);
  const [isLoadingGroups, setIsLoadingGroups] = useState(false);
  const lastAutoFailoverAtRef = useRef<number>(0);

  const refreshSelectorGroups = useCallback(async () => {
    setIsLoadingGroups(true);
    try {
      const [resp, cfgResp] = await Promise.all([
        bridge.mihomo_request({ method: "GET", path: "/proxies" }),
        bridge.mihomo_request({ method: "GET", path: "/configs" }).catch((err) => {
          console.debug("[mihomo] /configs fetch skipped:", err);
          return null;
        }),
      ]);
      if (cfgResp?.ok && cfgResp.body) {
        try {
          const cfgObj = JSON.parse(cfgResp.body) as Record<string, unknown>;
          for (const key of ["mixed-port", "port", "socks-port"]) {
            const val = cfgObj[key];
            if (typeof val === "number" && Number.isInteger(val) && val >= 1 && val <= 65535) {
              setMihomoListenPort(val);
              break;
            }
          }
        } catch (err) {
          console.debug("[mihomo] /configs parse skipped:", err);
        }
      }
      if (!resp.ok || !resp.body) return;
      const parsed = JSON.parse(resp.body) as {
        proxies?: Record<
          string,
          { type?: string; now?: string; all?: string[]; history?: Array<{ delay?: number }> }
        >;
      };
      const proxies = parsed.proxies ?? {};
      const groups: string[] = [];
      const nodesByGroup: Record<string, string[]> = {};
      const curByGroup: Record<string, string> = {};
      const meta: Record<string, MihomoNodeMeta> = {};

      for (const [name, entry] of Object.entries(proxies)) {
        const t = entry.type ?? "";
        if (t === "Selector" && Array.isArray(entry.all)) {
          const cleanNodes = filterSelectableNodes(entry.all);
          if (cleanNodes.length > 0) {
            groups.push(name);
            nodesByGroup[name] = cleanNodes;
            if (entry.now) curByGroup[name] = entry.now;
          }
        } else {
          const hist = entry.history ?? [];
          const lastDelay = hist.length > 0 ? (hist[hist.length - 1]?.delay ?? null) : null;
          meta[name] = { protocol: t || null, lastDelayMs: lastDelay };
        }
      }
      setSelectorGroups(groups);
      setGroupNodes(nodesByGroup);
      setGroupCurrentNode(curByGroup);
      setNodeMeta(meta);
    } catch (err) {
      console.warn("[mihomo] selector refresh failed:", err);
    } finally {
      setIsLoadingGroups(false);
    }
  }, [bridge]);

  const boundGroup = profileStore?.profiles.find((p) => p.id === profileStore.active_profile_id)?.mihomo_group;
  useEffect(() => {
    if (surface === "console" && (autoNodeSwitch || boundGroup?.trim())) void refreshSelectorGroups();
  }, [surface, autoNodeSwitch, boundGroup, refreshSelectorGroups]);

  useEffect(() => {
    if (surface !== "console" || !purity || purity.purity_score >= SAFE_PURITY_THRESHOLD) return;
    const now = Date.now();
    if (now - lastAutoFailoverAtRef.current < 120_000) return;
    const active = profileStore?.profiles.find((p) => p.id === profileStore.active_profile_id);
    if (!active || purity.exit_ip !== active.expected_ip) return;
    const group = preferredGroup ?? active.mihomo_group ?? selectorGroups[0];
    if (!group) return;
    const currentNode = groupCurrentNode[group];
    const nodes = groupNodes[group] ?? [];
    if (!currentNode || !nodes.includes(currentNode)) return;
    lastAutoFailoverAtRef.current = now;
    void evaluateAutoNodeFailover({
      bridge,
      autoEnabled: autoNodeSwitch,
      profileId: active.id,
      group,
      currentNode,
      nodes,
      nodeMeta,
      purity,
    }).then((res) => {
      if (res.message) showToast(res.message);
      if (res.switched) {
        onSwitched();
        void refreshSelectorGroups();
      }
    }).catch((err) => {
      console.warn("[mihomo] auto failover evaluation failed:", err);
    });
  }, [
    autoNodeSwitch,
    bridge,
    groupCurrentNode,
    groupNodes,
    nodeMeta,
    onSwitched,
    preferredGroup,
    profileStore,
    purity,
    refreshSelectorGroups,
    selectorGroups,
    showToast,
    surface,
  ]);

  const toggleAutoNodeSwitch = useCallback(() => {
    const next = !autoNodeSwitch;
    writeKey(AUTO_SWITCH_KEY, String(next));
    if (readKey(AUTO_SWITCH_KEY) !== String(next)) {
      showToast("无法保存自动切换设置，请稍后再试");
      return;
    }
    lastAutoFailoverAtRef.current = 0;
    setAutoNodeSwitch(next);
    showToast(next ? "已开启同地区自动换节点" : "已关闭自动换节点，节点变差时仅提醒");
  }, [autoNodeSwitch, showToast]);

  const setPreferredGroup = useCallback((g: string | null) => {
    setPreferredGroupState(g);
    writeKey(PREFERRED_GROUP_KEY, g);
  }, []);

  return useMemo(
    () => ({
      autoNodeSwitch,
      toggleAutoNodeSwitch,
      preferredGroup,
      setPreferredGroup,
      selectorGroups,
      groupNodes,
      groupCurrentNode,
      nodeMeta,
      mihomoListenPort,
      isLoadingGroups,
      refreshSelectorGroups,
    }),
    [
      autoNodeSwitch,
      toggleAutoNodeSwitch,
      preferredGroup,
      setPreferredGroup,
      selectorGroups,
      groupNodes,
      groupCurrentNode,
      nodeMeta,
      mihomoListenPort,
      isLoadingGroups,
      refreshSelectorGroups,
    ],
  );
}
