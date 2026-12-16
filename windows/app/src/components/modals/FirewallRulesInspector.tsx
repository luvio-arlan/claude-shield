import { useEffect, useMemo, useRef, useState } from "react";
import { Check, ChevronRight, Copy } from "lucide-react";
import {
  formatFirewallCopyText,
  parseFirewallRules,
  type FirewallViewMode,
} from "@/state/firewallFormatter";
import type { PfGuardStatus } from "@/types/core";
import { ShieldSegmentedControl } from "@/components/ui/ShieldPrimitives";

export function FirewallRulesInspector({
  status,
  onCopied,
}: {
  status: PfGuardStatus;
  onCopied: (toast: string) => void;
}) {
  const [mode, setMode] = useState<FirewallViewMode>("summary");
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const [justCopied, setJustCopied] = useState(false);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
    };
  }, []);

  const snap = useMemo(() => parseFirewallRules(status), [status]);
  const allExpanded = snap.groups.length > 0 && snap.groups.every((g) => expanded.has(g.id));

  const toggleGroup = (id: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleCopy = async () => {
    const text = formatFirewallCopyText(snap, mode);
    try {
      await navigator.clipboard.writeText(text);
    } catch (err) {
      console.warn("[firewall] clipboard write unavailable:", err);
      onCopied("复制失败，请检查系统剪贴板权限");
      return;
    }
    setJustCopied(true);
    onCopied(mode === "raw" ? "已复制原始防火墙规则" : "已复制防火墙规则摘要");
    if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
    copyTimerRef.current = window.setTimeout(() => {
      copyTimerRef.current = null;
      setJustCopied(false);
    }, 1600);
  };

  return (
    <div
      className="overflow-hidden rounded-[12px] border"
      style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
    >
      <div className="flex flex-wrap items-center gap-2 px-3.5 py-2.5">
        <span className="font-mono-num text-[12px] font-medium" style={{ color: "var(--ink-primary)" }}>
          {status.anchor_name}
        </span>
        <span className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
          · 放行 {snap.allowCount} · 阻断 {snap.blockCount}
        </span>

        <div className="ml-auto flex items-center gap-2">
          {mode === "summary" && snap.groups.length > 1 && (
            <button
              type="button"
              onClick={() =>
                setExpanded(allExpanded ? new Set() : new Set(snap.groups.map((g) => g.id)))
              }
              className="cursor-pointer px-2 text-[12px] font-medium"
              style={{ color: "var(--label-color)" }}
            >
              {allExpanded ? "全部收起" : "展开全部"}
            </button>
          )}

          <ShieldSegmentedControl<FirewallViewMode>
            items={[
              { id: "summary", title: "摘要" },
              { id: "raw", title: "原始" },
            ]}
            value={mode}
            onChange={setMode}
            height={24}
          />

          <button
            type="button"
            onClick={() => void handleCopy()}
            className="inline-flex h-6.5 cursor-pointer items-center gap-1 rounded-[6px] px-2 text-[12px] font-medium"
            style={{ color: justCopied ? "var(--safe-green)" : "var(--label-color)" }}
          >
            {justCopied ? <Check className="h-3 w-3" /> : <Copy className="h-3 w-3" />}
            <span>{justCopied ? "已复制" : "复制"}</span>
          </button>
        </div>
      </div>

      <div className="h-px" style={{ background: "var(--divider-color)" }} />

      {mode === "summary" ? (
        <div className="divide-y" style={{ borderColor: "var(--divider-color)" }}>
          {snap.groups.map((group) => {
            const isBlock = group.action === "block";
            const isOpen = expanded.has(group.id);
            return (
              <div key={group.id}>
                <button
                  type="button"
                  onClick={() => toggleGroup(group.id)}
                  className="flex w-full cursor-pointer items-start gap-3 px-3.5 py-2.5 text-left"
                >
                  <span
                    className="mt-0.5 inline-flex h-[22px] items-center gap-1.5 rounded-[6px] border px-2 text-[11.5px] font-semibold"
                    style={{
                      background: isBlock ? "var(--warn-amber-soft)" : "transparent",
                      borderColor: isBlock ? "transparent" : "var(--card-border)",
                      color: isBlock ? "var(--ink-primary)" : "var(--label-color)",
                    }}
                  >
                    <span
                      className="h-1.5 w-1.5 rounded-full"
                      style={{ background: isBlock ? "var(--warn-amber)" : "var(--safe-green)" }}
                    />
                    {isBlock ? "阻断" : "放行"}
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="text-[13px] font-medium" style={{ color: "var(--ink-primary)" }}>
                      {group.title}
                    </div>
                    <div className="font-mono-num mt-0.5 text-[11.5px]" style={{ color: "var(--label-color)" }}>
                      {group.detail}
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5 pt-0.5 text-[12px]" style={{ color: "var(--subtle-label)" }}>
                    <span className="font-mono-num">{group.rawLines.length} 条</span>
                    <ChevronRight
                      className="h-3.5 w-3.5 transition-transform"
                      style={{ transform: isOpen ? "rotate(90deg)" : undefined }}
                    />
                  </div>
                </button>
                {isOpen && (
                  <pre
                    className="font-mono-num selectable mx-3.5 mb-3 ml-16 overflow-x-auto border-l-2 pl-3 text-[11.5px] leading-relaxed"
                    style={{ borderColor: "var(--divider-color)", color: "var(--label-color)" }}
                  >
                    {group.rawLines.join("\n")}
                  </pre>
                )}
              </div>
            );
          })}
        </div>
      ) : (
        <div className="max-h-[240px] overflow-auto px-3.5 py-3">
          {snap.rawLines.map((line, idx) => (
            <div key={idx} className="font-mono-num flex gap-3 text-[12px] leading-6">
              <span className="w-6 shrink-0 text-right select-none" style={{ color: "var(--subtle-label)" }}>
                {String(idx + 1).padStart(2, " ")}
              </span>
              <span className="selectable whitespace-pre" style={{ color: "var(--ink-primary)" }}>
                {line}
              </span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
