import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ShieldBridge } from "@/bridge/types";
import type { UsageFinding, UsageReport } from "@/types/core";

export function usageFindingId(finding: UsageFinding) {
  return finding.kind === "burst" ? "burst" : `${finding.kind}:${finding.pids.join("+")}`;
}

// Console and tray have separate React trees but receive the same telemetry event.
async function claimUsageAction(key: string, interval: number, recent: Map<string, number>) {
  const claim = () => {
    const now = Date.now();
    let last = recent.get(key) ?? -Infinity;
    try {
      const stored = localStorage.getItem(key);
      if (stored !== null) last = Math.max(last, Number(stored));
      if (now >= last && now - last < interval) return false;
      localStorage.setItem(key, String(now));
    } catch {
      if (now >= last && now - last < interval) return false;
    }
    recent.set(key, now);
    return true;
  };
  return navigator.locks ? navigator.locks.request(key, claim) : claim();
}

export function useUsageGuard(bridge: ShieldBridge, usageReport: UsageReport | null,
  refreshUsage: () => Promise<void>, showToast: (message: string) => void) {
  const [usageStrictPending, setPending] = useState<boolean | null>(null);
  const saving = useRef(false);
  const blocking = useRef(new Set<string>());
  const [usageBlockingIds, setBlockingIds] = useState(new Set<string>());
  const [dismissed, setDismissed] = useState(new Set<string>());
  const notified = useRef(new Map<string, number>());
  const attempted = useRef(new Map<string, number>());

  const dismissUsageFinding = useCallback((finding: UsageFinding) => {
    setDismissed((ids) => new Set(ids).add(usageFindingId(finding)));
  }, []);

  const blockAIDrivenClaude = useCallback(async (finding: UsageFinding, automatic = false) => {
    const id = usageFindingId(finding);
    if (finding.kind !== "orchestrated" || blocking.current.has(id) || !finding.pids.length) return;
    if (automatic && !(await claimUsageAction(`claude-shield.usage.block.${id}`, 30_000, attempted.current))) return;
    if (blocking.current.has(id)) return;
    blocking.current.add(id);
    setBlockingIds(new Set(blocking.current));
    try {
      const { killed } = await bridge.usage_guard_action({ action: "block", arg: finding.pids.join(",") });
      if (killed) showToast(`${automatic ? "严格模式" : ""}已结束 ${killed} 个后台调用`);
      else if (!automatic) showToast("未能结束这个调用，正在重新检测");
      await refreshUsage();
    } catch {
      if (!automatic) showToast("未能确认调用状态，请重新检测");
    } finally {
      blocking.current.delete(id);
      setBlockingIds(new Set(blocking.current));
    }
  }, [bridge, refreshUsage, showToast]);

  useEffect(() => {
    if (!usageReport) return;
    const current = new Set(usageReport.findings.map(usageFindingId));
    setDismissed((ids) => [...ids].every((id) => current.has(id)) ? ids : new Set([...ids].filter((id) => current.has(id))));
    for (const [key, time] of attempted.current) {
      if (Date.now() - time >= 30_000) {
        attempted.current.delete(key);
        try {
          if (localStorage.getItem(key) === String(time)) localStorage.removeItem(key);
        } catch (err) {
          console.warn("[usage] localStorage cleanup failed:", key, err);
        }
      }
    }
    for (const finding of usageReport.findings) {
      const orchestrated = finding.kind === "orchestrated";
      if (orchestrated && usageReport.strict) {
        void blockAIDrivenClaude(finding, true);
        continue;
      }
      const key = orchestrated ? `ai:${finding.driver}` : "burst";
      const interval = orchestrated ? 600_000 : 7_200_000;
      void claimUsageAction(`claude-shield.usage.alert.${key}`, interval, notified.current)
        .then((claimed) => {
          if (claimed) return bridge.usage_guard_action({ action: "alert", arg: finding.kind });
        })
        .catch((err) => {
          console.warn("[usage] alert notification failed:", err);
        });
    }
  }, [bridge, usageReport, blockAIDrivenClaude]);

  const setUsageStrict = useCallback(async (on: boolean) => {
    if (saving.current) return;
    saving.current = true;
    setPending(on);
    try {
      const { ok } = await bridge.usage_guard_action({ action: "set_strict", arg: on ? "1" : "0" });
      if (ok) await refreshUsage();
      else showToast("设置没有保存成功，请重试");
    } catch {
      showToast("未能确认严格模式设置，请重新检测");
    } finally {
      saving.current = false;
      setPending(null);
    }
  }, [bridge, refreshUsage, showToast]);

  const visibleUsageFindings = useMemo(
    () => (usageReport?.findings ?? []).filter((finding) => !dismissed.has(usageFindingId(finding))),
    [usageReport, dismissed],
  );
  const isUsageStrict = usageStrictPending ?? usageReport?.strict ?? false;

  return useMemo(
    () => ({
      usageReport,
      usageStrictPending,
      usageBlockingIds,
      setUsageStrict,
      blockAIDrivenClaude,
      dismissUsageFinding,
      isUsageStrict,
      visibleUsageFindings,
    }),
    [
      usageReport,
      usageStrictPending,
      usageBlockingIds,
      setUsageStrict,
      blockAIDrivenClaude,
      dismissUsageFinding,
      isUsageStrict,
      visibleUsageFindings,
    ],
  );
}
