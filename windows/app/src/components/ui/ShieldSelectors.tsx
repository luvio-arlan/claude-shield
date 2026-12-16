import { useState, useRef, useEffect, useMemo, useCallback, type RefObject } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown, ChevronRight, ChevronsUpDown, GitBranch, Layers, Plus, RefreshCw, Search, Wand2 } from "lucide-react";
import { soundEngine } from "@/audio/soundEngine";
import { detectNodeRegion, stripLeadingFlag, type MihomoNodeMeta } from "@/state/nodeHelpers";
import { formatVerifiedAgo } from "@/state/shieldSync";
import { type IdentityProfile } from "@/types/core";
import { cityFromTimezone, latencyTone } from "@/types/helpers";
import { SpaceGlyph } from "./AegisEmblem";
import { profileColorVar, toneColorVar } from "./toneStyles";

function useOutsideClose(open: boolean, onClose: () => void, extraRef?: RefObject<HTMLElement | null>) {
  const ref = useRef<HTMLDivElement | null>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (ev: MouseEvent) => {
      const target = ev.target as Node;
      if (ref.current?.contains(target) || extraRef?.current?.contains(target)) return;
      onCloseRef.current();
    };
    const onKeyDown = (ev: KeyboardEvent) => {
      if (ev.key === "Escape") {
        ev.stopPropagation();
        onCloseRef.current();
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open, extraRef]);
  return ref;
}

export function ShieldSpaceSwitcher({
  active,
  profiles,
  verifiedAt,
  isSwitching,
  styleVariant = "sidebar",
  onSwitch,
  onCreateSpace,
  onManageSpaces,
}: {
  active: IdentityProfile;
  profiles: IdentityProfile[];
  verifiedAt: Record<string, number>;
  isSwitching: boolean;
  styleVariant?: "sidebar" | "heroPill";
  onSwitch: (prof: IdentityProfile) => void;
  onCreateSpace: () => void;
  onManageSpaces: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const containerRef = useOutsideClose(open, () => setOpen(false));
  const accent = profileColorVar(active.color);

  const filtered = useMemo(() => {
    if (!open) return [];
    const q = query.trim().toLowerCase();
    if (!q) return profiles;
    return profiles.filter(
      (p) =>
        p.name.toLowerCase().includes(q) ||
        p.expected_ip.toLowerCase().includes(q) ||
        cityFromTimezone(p.target_tz).toLowerCase().includes(q) ||
        (p.mihomo_node?.toLowerCase().includes(q) ?? false),
    );
  }, [open, profiles, query]);

  return (
    <div ref={containerRef} className="relative">
      {styleVariant === "sidebar" ? (
        <button
          type="button"
          onClick={() => {
            soundEngine.play("softTap");
            setOpen((v) => !v);
          }}
          className="flex w-full cursor-pointer items-center gap-2.5 rounded-[11px] border px-2.5 py-2 text-left transition-colors"
          style={{
            background: open ? "var(--card-surface-hover)" : "var(--card-surface)",
            borderColor: open ? accent : "var(--card-border)",
            boxShadow: "var(--card-shadow)",
          }}
        >
          <SpaceGlyph colorToken={active.color} name={active.name} isPrimary={active.is_primary} size={30} />
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-1.5">
              <span className="truncate text-[12px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                {active.name}
              </span>
            </div>
            <div className="font-mono-num truncate text-[12px]" style={{ color: "var(--subtle-label)" }}>
              {active.expected_ip}
            </div>
          </div>
          <ChevronsUpDown className="h-3.5 w-3.5 shrink-0" style={{ color: open ? accent : "var(--subtle-label)" }} />
        </button>
      ) : (
        <button
          type="button"
          onClick={() => {
            soundEngine.play("softTap");
            setOpen((v) => !v);
          }}
          className="inline-flex h-[25px] cursor-pointer items-center gap-1.5 rounded-full border px-2.5 text-[12px] font-semibold transition-colors"
          style={{
            background: open ? "var(--recessed-hover)" : "var(--recessed-tray)",
            borderColor: open ? accent : "var(--card-border)",
            color: "var(--ink-primary)",
          }}
        >
          <span className="h-2 w-2 rounded-full" style={{ background: accent }} />
          <span className="max-w-[140px] truncate">{active.name}</span>
          <ChevronDown className="h-3 w-3" style={{ color: "var(--subtle-label)" }} />
        </button>
      )}

      {open && (
        <div
          className={`animate-condense-in absolute w-[304px] rounded-[14px] border p-2 ${
            styleVariant === "sidebar" ? "bottom-0 left-full ml-2" : "top-full left-0 mt-1.5"
          }`}
          style={{
            zIndex: "var(--z-dropdown)",
            background: "var(--card-surface)",
            borderColor: "var(--card-border)",
            boxShadow: "var(--modal-shadow)",
          }}
        >
          <div className="flex items-center justify-between px-2 py-1.5">
            <div className="flex items-center gap-1.5">
              <span className="text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
                身份空间
              </span>
              <span
                className="font-mono-num rounded-full px-1.5 text-[10.5px] font-semibold"
                style={{ background: "var(--recessed-tray)", color: "var(--subtle-label)" }}
              >
                {profiles.length}
              </span>
            </div>
            <button
              type="button"
              onClick={() => {
                setOpen(false);
                onCreateSpace();
              }}
              className="inline-flex h-6 cursor-pointer items-center gap-1 rounded-[7px] border px-2 text-[11px] font-semibold"
              style={{
                background: "var(--card-surface)",
                borderColor: "var(--card-border)",
                color: "var(--ink-primary)",
              }}
            >
              <Plus className="h-3 w-3" />
              新建空间
            </button>
          </div>

          {profiles.length >= 5 && (
            <div className="relative mx-1 mb-2">
              <Search className="pointer-events-none absolute top-2 left-2.5 h-3.5 w-3.5" style={{ color: "var(--subtle-label)" }} />
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="搜索空间名称或 IP…"
                className="h-8 w-full rounded-[8px] border border-[var(--card-border)] pr-2.5 pl-8 text-[12px] transition-colors focus:border-[var(--titanium-accent)]"
                style={{ background: "var(--input-surface)", color: "var(--ink-primary)" }}
              />
            </div>
          )}

          <div className="max-h-[260px] space-y-1 overflow-y-auto px-0.5 py-1">
            {filtered.length === 0 ? (
              <div className="py-5 text-center text-[12px]" style={{ color: "var(--subtle-label)" }}>
                未找到匹配的身份空间
              </div>
            ) : (
              filtered.map((prof) => {
                const isActive = prof.id === active.id;
                const vText = formatVerifiedAgo(verifiedAt[prof.id], false);
                return (
                  <button
                    key={prof.id}
                    type="button"
                    disabled={isActive || isSwitching}
                    onClick={() => {
                      setOpen(false);
                      onSwitch(prof);
                    }}
                    className="flex w-full cursor-pointer items-center gap-2.5 rounded-[10px] border px-2.5 py-2 text-left transition-colors disabled:cursor-default"
                    style={{
                      background: isActive ? "var(--recessed-tray)" : "transparent",
                      borderColor: isActive ? "var(--card-border)" : "transparent",
                    }}
                  >
                    <SpaceGlyph colorToken={prof.color} name={prof.name} isPrimary={prof.is_primary} size={30} />
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        <span className="truncate text-[13px] font-medium" style={{ color: "var(--ink-primary)" }}>
                          {prof.name}
                        </span>
                        {!isActive && vText && (
                          <span className="text-[10.5px]" style={{ color: "var(--subtle-label)" }}>
                            {vText}
                          </span>
                        )}
                      </div>
                      <div className="font-mono-num truncate text-[11px]" style={{ color: "var(--label-color)" }}>
                        {prof.expected_ip} · {cityFromTimezone(prof.target_tz)}
                      </div>
                    </div>
                    {isActive && <Check className="h-3.5 w-3.5 shrink-0" style={{ color: "var(--safe-green)" }} />}
                  </button>
                );
              })
            )}
          </div>

          <div className="my-1 h-px" style={{ background: "var(--divider-color)" }} />

          <button
            type="button"
            onClick={() => {
              setOpen(false);
              onManageSpaces();
            }}
            className="flex w-full cursor-pointer items-center justify-between rounded-[8px] px-2.5 py-2 text-[12px] font-medium transition-colors"
            style={{ color: "var(--label-color)" }}
          >
            <span className="inline-flex items-center gap-2">
              <Layers className="h-3.5 w-3.5" />
              管理空间与净尘
            </span>
            <ChevronRight className="h-3.5 w-3.5" />
          </button>
        </div>
      )}
    </div>
  );
}

export function ShieldProxyNodePicker({
  selectedGroup,
  selectedNode,
  selectorGroups,
  nodes,
  currentProxyNode,
  nodeMeta,
  occupiedNodes,
  allowOccupiedSelection = false,
  avoidNode,
  placeholder = "选择代理出口节点…",
  allowUnbound = true,
  isLoading = false,
  onSelectGroup,
  onSelectNode,
  onRefreshNodes,
}: {
  selectedGroup: string | null;
  selectedNode: string | null;
  selectorGroups: string[];
  nodes: string[];
  currentProxyNode: string | null;
  nodeMeta: Record<string, MihomoNodeMeta>;
  occupiedNodes: Record<string, string>;
  allowOccupiedSelection?: boolean;
  avoidNode?: string | null;
  placeholder?: string;
  allowUnbound?: boolean;
  isLoading?: boolean;
  onSelectGroup?: (group: string) => void;
  onSelectNode: (node: string | null) => void;
  onRefreshNodes: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [regionFilter, setRegionFilter] = useState<string | null>(null);
  const [menuPos, setMenuPos] = useState<{ top: number; left: number; width: number } | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  const closeMenu = useCallback(() => setOpen(false), []);
  const ref = useOutsideClose(open, closeMenu, menuRef);

  useEffect(() => {
    if (!open) return;
    const syncPosition = () => {
      const rect = ref.current?.getBoundingClientRect();
      if (!rect) return;
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const width = Math.min(410, Math.floor(vw * 0.92));
      const left = Math.max(12, Math.min(rect.left, vw - width - 12));
      const estHeight = 380;
      const belowTop = rect.bottom + 6;
      const top = belowTop + estHeight > vh - 12 && rect.top - estHeight - 6 >= 12 ? rect.top - estHeight - 6 : Math.min(belowTop, Math.max(12, vh - 260));
      setMenuPos({ top, left, width });
    };
    syncPosition();
    window.addEventListener("resize", syncPosition);
    window.addEventListener("scroll", syncPosition, true);
    return () => {
      window.removeEventListener("resize", syncPosition);
      window.removeEventListener("scroll", syncPosition, true);
    };
  }, [open, ref]);

  const selectedTag = selectedNode ? detectNodeRegion(selectedNode) : null;
  const availableRegions = useMemo(() => {
    if (!open) return [];
    const regionMap = new Map<string, { code: string; flag: string; label: string; count: number }>();
    for (const n of nodes) {
      const tag = detectNodeRegion(n);
      if (tag) {
        const prev = regionMap.get(tag.code);
        regionMap.set(tag.code, { ...tag, count: (prev?.count ?? 0) + 1 });
      }
    }
    return [...regionMap.values()].sort((a, b) => b.count - a.count);
  }, [open, nodes]);

  const filtered = useMemo(() => {
    if (!open) return [];
    const q = search.trim().toLowerCase();
    return nodes.filter((name) => {
      if (regionFilter && detectNodeRegion(name)?.code !== regionFilter) return false;
      if (!q) return true;
      const tag = detectNodeRegion(name);
      const proto = nodeMeta[name]?.protocol?.toLowerCase() ?? "";
      return name.toLowerCase().includes(q) || proto.includes(q) || (tag?.label.toLowerCase().includes(q) ?? false);
    });
  }, [open, nodes, regionFilter, search, nodeMeta]);

  return (
    <div ref={ref} className="relative min-w-0 flex-1">
      <button
        type="button"
        onClick={() => {
          soundEngine.play("softTap");
          if (!open) onRefreshNodes();
          setOpen((v) => !v);
        }}
        className="flex h-10 w-full cursor-pointer items-center gap-2.5 rounded-[10px] border px-2.5 text-left transition-colors"
        style={{
          background: "var(--input-surface)",
          borderColor: open ? "var(--titanium-accent)" : "var(--card-border)",
        }}
      >
        <span
          className="flex h-6 w-6 shrink-0 items-center justify-center rounded-[7px] text-[13px]"
          style={{ background: selectedNode ? "var(--titanium-accent-soft)" : "var(--recessed-tray)" }}
        >
          {selectedTag?.flag ?? <GitBranch className="h-3.5 w-3.5" style={{ color: "var(--titanium-accent)" }} />}
        </span>
        <span
          className="min-w-0 flex-1 truncate text-[13px] font-medium"
          style={{ color: selectedNode ? "var(--ink-primary)" : "var(--subtle-label)" }}
        >
          {selectedNode ? stripLeadingFlag(selectedNode) : placeholder}
        </span>
        <ChevronsUpDown className="h-3.5 w-3.5 shrink-0" style={{ color: "var(--subtle-label)" }} />
      </button>

      {open && menuPos && typeof document !== "undefined" && createPortal(
        <div
          ref={menuRef}
          className="animate-condense-in fixed rounded-[14px] border p-3"
          style={{
            top: menuPos.top,
            left: menuPos.left,
            width: menuPos.width,
            zIndex: "var(--z-toast)",
            background: "var(--card-surface)",
            borderColor: "var(--card-border)",
            boxShadow: "var(--modal-shadow)",
          }}
        >
          <div className="flex items-center gap-2">
            <div className="relative flex-1">
              <Search className="pointer-events-none absolute top-2.5 left-2.5 h-3.5 w-3.5" style={{ color: "var(--subtle-label)" }} />
              <input
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="搜索节点名称、地区或协议…"
                className="h-8.5 w-full rounded-[9px] border border-[var(--card-border)] pr-3 pl-8 text-[12.5px] transition-colors focus:border-[var(--titanium-accent)]"
                style={{ background: "var(--input-surface)", color: "var(--ink-primary)" }}
              />
            </div>
            <button
              type="button"
              onClick={onRefreshNodes}
              title="刷新代理软件节点列表"
              className="flex h-8.5 w-8.5 cursor-pointer items-center justify-center rounded-[9px] border"
              style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)", color: "var(--label-color)" }}
            >
              <RefreshCw className={`h-3.5 w-3.5 ${isLoading ? "animate-spin" : ""}`} />
            </button>
          </div>

          {selectorGroups.length > 1 && onSelectGroup && (
            <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
              <span className="text-[11px] font-semibold" style={{ color: "var(--subtle-label)" }}>
                策略组
              </span>
              {selectorGroups.map((g) => {
                const active = g === selectedGroup;
                return (
                  <button
                    key={g}
                    type="button"
                    onClick={() => {
                      setRegionFilter(null);
                      onSelectGroup(g);
                    }}
                    className="h-6 cursor-pointer rounded-full border px-2.5 text-[11px] font-semibold"
                    style={{
                      background: active ? "var(--ink-primary)" : "var(--recessed-tray)",
                      color: active ? "var(--primary-cta-fg)" : "var(--label-color)",
                      borderColor: active ? "transparent" : "var(--card-border)",
                    }}
                  >
                    {g}
                  </button>
                );
              })}
            </div>
          )}

          {availableRegions.length >= 2 && (
            <div className="mt-2 flex flex-wrap gap-1.5">
              <button
                type="button"
                onClick={() => setRegionFilter(null)}
                className="h-6 cursor-pointer rounded-full border px-2.5 text-[11px] font-semibold"
                style={{
                  background: regionFilter === null ? "var(--titanium-accent-soft)" : "var(--recessed-tray)",
                  color: regionFilter === null ? "var(--titanium-accent)" : "var(--label-color)",
                  borderColor: regionFilter === null ? "var(--titanium-accent-border)" : "var(--card-border)",
                }}
              >
                全部 {nodes.length}
              </button>
              {availableRegions.map((r) => {
                const active = regionFilter === r.code;
                return (
                  <button
                    key={r.code}
                    type="button"
                    onClick={() => setRegionFilter(active ? null : r.code)}
                    className="h-6 cursor-pointer rounded-full border px-2.5 text-[11px] font-semibold"
                    style={{
                      background: active ? "var(--titanium-accent-soft)" : "var(--recessed-tray)",
                      color: active ? "var(--titanium-accent)" : "var(--label-color)",
                      borderColor: active ? "var(--titanium-accent-border)" : "var(--card-border)",
                    }}
                  >
                    {r.flag} {r.label}
                  </button>
                );
              })}
            </div>
          )}

          <div className="mt-2.5 max-h-[240px] space-y-1 overflow-y-auto">
            {filtered.length === 0 ? (
              <div className="py-6 text-center text-[12.5px]" style={{ color: "var(--subtle-label)" }}>
                没有找到匹配的代理节点
              </div>
            ) : (
              filtered.map((node) => {
                const occupiedBy = occupiedNodes[node];
                const isSelected = selectedNode === node;
                const isCurrent = currentProxyNode === node;
                const isAvoid = avoidNode === node;
                const tag = detectNodeRegion(node);
                const delay = nodeMeta[node]?.lastDelayMs;

                return (
                  <button
                    key={node}
                    type="button"
                    disabled={Boolean(occupiedBy) && !allowOccupiedSelection}
                    onClick={() => {
                      onSelectNode(node);
                      setOpen(false);
                    }}
                    className="flex w-full cursor-pointer items-center gap-2.5 rounded-[9px] border px-2.5 py-2 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-55"
                    style={{
                      background: isSelected ? "var(--safe-green-soft)" : "transparent",
                      borderColor: isSelected ? "var(--safe-green-border)" : "transparent",
                    }}
                  >
                    <span className="text-[14px]">{tag?.flag ?? "🌐"}</span>
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-[13px] font-medium" style={{ color: "var(--ink-primary)" }}>
                        {stripLeadingFlag(node)}
                      </div>
                      <div className="flex items-center gap-2 text-[11px]">
                        {occupiedBy ? (
                          <span style={{ color: "var(--subtle-label)" }}>{allowOccupiedSelection ? `可与「${occupiedBy}」共用出口` : `已被「${occupiedBy}」绑定`}</span>
                        ) : (
                          <>
                            {isCurrent && <span style={{ color: "var(--safe-green)" }}>代理当前正在用</span>}
                            {isAvoid && <span style={{ color: "var(--warn-amber)" }}>净尘前旧节点 · 建议避开</span>}
                          </>
                        )}
                      </div>
                    </div>
                    {delay && delay > 0 && !occupiedBy && (
                      <span
                        className="font-mono-num rounded-full px-2 py-0.5 text-[11px] font-semibold"
                        style={{
                          color: toneColorVar(latencyTone(delay)),
                          background: "var(--recessed-tray)",
                        }}
                      >
                        {delay}ms
                      </span>
                    )}
                    {isSelected && <Check className="h-4 w-4 shrink-0" style={{ color: "var(--safe-green)" }} />}
                  </button>
                );
              })
            )}
          </div>

          {allowUnbound && (
            <>
              <div className="my-2 h-px" style={{ background: "var(--divider-color)" }} />
              <button
                type="button"
                onClick={() => {
                  onSelectNode(null);
                  setOpen(false);
                }}
                className="flex w-full cursor-pointer items-center justify-between rounded-[8px] px-2.5 py-2 text-[12px] font-medium"
                style={{
                  background: selectedNode === null ? "var(--recessed-tray)" : "transparent",
                  color: "var(--label-color)",
                }}
              >
                <span>不绑定节点（手动在代理软件切换）</span>
                {selectedNode === null && <Check className="h-3.5 w-3.5" style={{ color: "var(--safe-green)" }} />}
              </button>
            </>
          )}
        </div>,
        document.body,
      )}
    </div>
  );
}

export function ShieldPolicyGroupPicker({
  selectedGroup,
  detectedGroup,
  groups,
  groupNodes,
  groupCurrentNode,
  onSelect,
  onRefresh,
}: {
  selectedGroup: string | null;
  detectedGroup: string | null;
  groups: string[];
  groupNodes: Record<string, string[]>;
  groupCurrentNode: Record<string, string>;
  onSelect: (group: string | null) => void;
  onRefresh: () => void;
}) {
  const [open, setOpen] = useState(false);
  const ref = useOutsideClose(open, () => setOpen(false));
  const triggerLabel = selectedGroup ?? (detectedGroup ? `自动识别 · ${detectedGroup}` : "自动识别（推荐）");

  return (
    <div ref={ref} className="relative">
      <button
        type="button"
        onClick={() => {
          if (!open) onRefresh();
          setOpen((v) => !v);
        }}
        className="inline-flex h-8 cursor-pointer items-center gap-2 rounded-[9px] border px-3 text-[12px] font-semibold"
        style={{
          background: "var(--input-surface)",
          borderColor: open ? "var(--titanium-accent)" : "var(--card-border)",
          color: "var(--ink-primary)",
        }}
      >
        {selectedGroup === null ? (
          <Wand2 className="h-3.5 w-3.5" style={{ color: "var(--titanium-accent)" }} />
        ) : (
          <Layers className="h-3.5 w-3.5" style={{ color: "var(--titanium-accent)" }} />
        )}
        <span>{triggerLabel}</span>
        <ChevronsUpDown className="h-3 w-3" style={{ color: "var(--subtle-label)" }} />
      </button>

      {open && (
        <div
          className="animate-condense-in absolute right-0 bottom-full mb-1.5 w-[290px] rounded-[12px] border p-2.5"
          style={{
            zIndex: "var(--z-dropdown)",
            background: "var(--card-surface)",
            borderColor: "var(--card-border)",
            boxShadow: "var(--modal-shadow)",
          }}
        >
          <div className="px-2 pb-1.5 text-[11.5px] font-semibold" style={{ color: "var(--subtle-label)" }}>
            选择代理策略组
          </div>
          <button
            type="button"
            onClick={() => {
              onSelect(null);
              setOpen(false);
            }}
            className="flex w-full cursor-pointer items-center justify-between rounded-[8px] px-2.5 py-2 text-left text-[12.5px] font-medium"
            style={{
              background: selectedGroup === null ? "var(--recessed-tray)" : "transparent",
              color: "var(--ink-primary)",
            }}
          >
            <span>{detectedGroup ? `自动识别（当前：${detectedGroup}）` : "自动识别（推荐）"}</span>
            {selectedGroup === null && <Check className="h-3.5 w-3.5" style={{ color: "var(--safe-green)" }} />}
          </button>

          {groups.length > 0 && (
            <>
              <div className="my-1.5 h-px" style={{ background: "var(--divider-color)" }} />
              <div className="max-h-[200px] space-y-1 overflow-y-auto">
                {groups.map((g) => {
                  const active = selectedGroup === g;
                  const rawCur = groupCurrentNode[g];
                  const cur = rawCur ? stripLeadingFlag(rawCur) : null;
                  const count = groupNodes[g]?.length ?? 0;
                  return (
                    <button
                      key={g}
                      type="button"
                      onClick={() => {
                        onSelect(g);
                        setOpen(false);
                      }}
                      className="flex w-full cursor-pointer items-center justify-between rounded-[8px] px-2.5 py-1.5 text-left"
                      style={{
                        background: active ? "var(--recessed-tray)" : "transparent",
                      }}
                    >
                      <div className="min-w-0">
                        <div className="truncate text-[13px] font-medium" style={{ color: "var(--ink-primary)" }}>
                          {g}
                        </div>
                        {cur && (
                          <div className="truncate text-[11px]" style={{ color: "var(--subtle-label)" }}>
                            当前：{cur} · {count} 节点
                          </div>
                        )}
                      </div>
                      {active && <Check className="h-3.5 w-3.5 shrink-0" style={{ color: "var(--safe-green)" }} />}
                    </button>
                  );
                })}
              </div>
            </>
          )}
        </div>
      )}
    </div>
  );
}
