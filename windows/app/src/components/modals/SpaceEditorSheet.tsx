import { useEffect, useRef, useState } from "react";
import { AlertTriangle, Check, ChevronDown, ChevronRight, Info, Radio, ShieldCheck, Trash2 } from "lucide-react";
import { soundEngine } from "@/audio/soundEngine";
import { getShieldBridge } from "@/bridge/tauri";
import { useShield } from "@/state/useShield";
import { type IdentityProfile, type SpaceExitMeasurement } from "@/types/core";
import { cityFromTimezone } from "@/types/helpers";
import { SpaceGlyph } from "@/components/ui/AegisEmblem";
import {
  ShieldAnnouncementBanner,
  ShieldCloseButton,
  ShieldGhostButton,
  ShieldPrimaryButton,
  ShieldSecondaryButton,
  ShieldTextField,
  SpaceDeleteConfirmBanner,
} from "@/components/ui/ShieldPrimitives";
import { ShieldTimezonePicker } from "@/components/ui/RiskScaleViews";
import { ShieldProxyNodePicker } from "@/components/ui/ShieldSelectors";
import { profileColorVar, useModalDismiss } from "@/components/ui/toneStyles";

const COLOR_TOKENS: ReadonlyArray<readonly [string, string]> = [
  ["jade", "翡翠"], ["violet", "紫罗兰"], ["indigo", "靛蓝"],
  ["amber", "琥珀"], ["teal", "青绿"], ["coral", "珊瑚"], ["slate", "钛灰"],
];

export function SpaceEditorSheet({
  editing,
  onClose,
}: {
  editing: IdentityProfile | null;
  onClose: () => void;
}) {
  const shield = useShield();
  const bridge = getShieldBridge();
  const isCreating = editing === null;

  const usedColors = new Set((shield.profileStore?.profiles ?? []).map((p) => p.color));
  const defaultColor = COLOR_TOKENS.find(([t]) => !usedColors.has(t))?.[0] ?? "violet";

  const [name, setName] = useState(editing?.name ?? "");
  const [color, setColor] = useState(editing?.color ?? defaultColor);
  const [group, setGroup] = useState<string | null>(editing?.mihomo_group ?? null);
  const [node, setNode] = useState<string | null>(editing?.mihomo_node ?? null);
  const [expectedIP, setExpectedIP] = useState(editing?.expected_ip ?? "");
  const [portText, setPortText] = useState(
    String(editing?.proxy_port ?? shield.mihomoListenPort ?? shield.snapshot.proxy_port),
  );
  const [tz, setTz] = useState(editing?.target_tz ?? shield.snapshot.target_tz);
  const [measured, setMeasured] = useState<SpaceExitMeasurement | null>(null);
  const [isDetecting, setIsDetecting] = useState(false);
  const measurementId = useRef(0);
  const portEditedRef = useRef(false);
  const mountedRef = useRef(true);
  const [showAdvanced, setShowAdvanced] = useState(false);
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const [errorState, setErrorState] = useState<{ title: string; detail: string; retryTitle?: string } | null>(null);

  useEffect(() => {
    mountedRef.current = true;
    soundEngine.play("sheetOpen");
    void shield.refreshSelectorGroups();
    return () => {
      mountedRef.current = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (
      isCreating &&
      !portEditedRef.current &&
      !isDetecting &&
      !measured &&
      shield.mihomoListenPort &&
      shield.mihomoListenPort !== shield.gateStatus?.gate_port
    ) {
      setPortText(String(shield.mihomoListenPort));
    }
  }, [isCreating, isDetecting, measured, shield.mihomoListenPort, shield.gateStatus?.gate_port]);

  const hasMihomo = shield.selectorGroups.length > 0;
  const resolvedGroup =
    (group && shield.groupNodes[group] ? group : null) ??
    (shield.preferredGroup && shield.groupNodes[shield.preferredGroup] ? shield.preferredGroup : null) ??
    shield.selectorGroups[0] ??
    null;
  const availableNodes = resolvedGroup ? (shield.groupNodes[resolvedGroup] ?? []) : [];
  const effectiveGroup = hasMihomo ? resolvedGroup : null;
  const effectiveNode = hasMihomo ? node : null;
  const profiles = shield.profileStore?.profiles ?? [];

  const occupiedNodes: Record<string, string> = {};
  for (const p of profiles) {
    if (p.id !== editing?.id && p.mihomo_node) occupiedNodes[p.mihomo_node] = p.name;
  }

  const parsedPort = Number(portText.trim());
  const sharedExitPeerNames = profiles
    .filter((peer) => peer.id !== editing?.id && measured?.exit_ip && peer.expected_ip === measured.exit_ip)
    .map((peer) => peer.name);
  const needsMeasure = (() => {
    if (measured?.ok && measured.proxy_port === parsedPort) return false;
    if (!editing) return true;
    const nodeChanged = hasMihomo && ((node ?? null) !== (editing.mihomo_node ?? null) || (group ?? null) !== (editing.mihomo_group ?? null));
    const portChanged = parsedPort !== editing.proxy_port;
    const ipMissing = !editing.expected_ip || editing.expected_ip === "未配置";
    return nodeChanged || portChanged || ipMissing;
  })();

  const handleClose = () => {
    if (isDetecting) return;
    soundEngine.play("sheetClose");
    onClose();
  };
  const modalBackdrop = useModalDismiss(!isDetecting, handleClose);

  const invalidateMeasurement = () => {
    ++measurementId.current;
    setMeasured(null);
    setIsDetecting(false);
  };

  const changePort = (value: string) => {
    portEditedRef.current = true;
    invalidateMeasurement();
    setPortText(value);
  };

  const setSaveError = (detail: string, title?: string, retryTitle?: string) => {
    setErrorState({ title: title ?? (isCreating ? "暂不能创建" : "暂不能保存"), detail, retryTitle });
  };

  const setProbeError = (detail: string, retry = true) =>
    setErrorState({ title: "出口核验未通过", detail, retryTitle: retry ? "重新检测" : undefined });

  const measureExit = async () => {
    if (!Number.isInteger(parsedPort) || parsedPort < 1 || parsedPort > 65535) {
      setProbeError("请输入有效的本地代理端口（1–65535）", false);
      return;
    }
    setErrorState(null);
    invalidateMeasurement();
    const id = measurementId.current;
    setIsDetecting(true);
    try {
      const m = (await bridge.space_action({
        action: "measure",
        a: String(parsedPort),
        b: effectiveNode ? effectiveGroup : null,
        c: effectiveNode,
        d: editing?.id ?? null,
      })) as SpaceExitMeasurement | null;
      if (!mountedRef.current || measurementId.current !== id) return;
      if (!m?.ok || !m.exit_ip) {
        setMeasured(null);
        setProbeError(m?.message || "出口核验失败，请确认代理软件运行正常");
      } else {
        const resolvedPort = m.proxy_port >= 1 && m.proxy_port <= 65535 ? m.proxy_port : parsedPort;
        if (resolvedPort !== parsedPort) setPortText(String(resolvedPort));
        setMeasured({ ...m, proxy_port: resolvedPort });
        setExpectedIP(m.exit_ip);
        if (m.detected_tz) setTz(m.detected_tz);
        if (m.city) {
          const detectedCity = m.city;
          setName((prev) => (!prev.trim() ? `空间 · ${detectedCity}` : prev));
        }
      }
    } catch {
      if (mountedRef.current && measurementId.current === id) {
        setProbeError("出口核验失败，请确认代理软件运行正常");
      }
    } finally {
      if (mountedRef.current && measurementId.current === id) setIsDetecting(false);
    }
  };

  const handleSave = async () => {
    const trimmedName = name.trim();
    if (!trimmedName) return setSaveError("请填写空间名称（例如：工作账号）");
    if (!Number.isInteger(parsedPort) || parsedPort < 1 || parsedPort > 65535) return setSaveError("请输入有效的本地代理端口（1–65535）");
    if (!tz.trim()) return setSaveError("请填写目标时区（例如 America/Los_Angeles）");
    if (needsMeasure) return setSaveError("请先点击「检测出口」核验节点真实出口 IP，确认一致后再保存。", "需要先检测出口", "立即检测");
    const finalIP = (measured?.proxy_port === parsedPort ? measured.exit_ip : expectedIP).trim();
    const clearStale =
      !hasMihomo &&
      (Boolean(measured?.ok && measured.proxy_port === parsedPort) || parsedPort !== editing?.proxy_port) &&
      Boolean(editing?.mihomo_node || editing?.mihomo_group);
    const clearOpt = editing?.mihomo_node || editing?.mihomo_group ? "" : null;
    const out = await shield.upsertProfile({
      id: editing?.id ?? null,
      name: trimmedName,
      color,
      expected_ip: finalIP,
      proxy_port: parsedPort,
      target_tz: tz.trim(),
      mihomo_group: hasMihomo ? (node ? resolvedGroup : clearOpt) : clearStale ? "" : null,
      mihomo_node: hasMihomo ? (node ?? clearOpt) : clearStale ? "" : null,
    });
    if (out.ok) handleClose();
    else setSaveError(out.message);
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={isCreating ? "新建身份空间" : "编辑身份空间"}
      className="fixed inset-0 flex items-center justify-center p-6"
      style={{ zIndex: "var(--z-modal)", background: "var(--backdrop-scrim)" }}
      {...modalBackdrop}
    >
      <div
        className="animate-condense-in flex max-h-[88vh] w-full max-w-[552px] flex-col overflow-hidden rounded-[22px] border"
        style={{
          background: "var(--card-surface)",
          borderColor: "var(--card-border)",
          boxShadow: "var(--modal-shadow)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex shrink-0 items-center gap-3.5 px-6 pt-6 pb-4">
          <SpaceGlyph
            colorToken={color}
            name={name || (isCreating ? "新" : "主")}
            isPrimary={editing?.is_primary ?? false}
            size={46}
          />
          <div className="min-w-0 flex-1">
            <h2 className="text-[17px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              {isCreating ? "新建身份空间" : "编辑身份空间"}
            </h2>
            <p className="text-[12px]" style={{ color: "var(--label-color)" }}>
              {isCreating ? "独立保存登录与容器；支持独立或共用干净出口" : "修改名称、颜色或重新绑定出口节点"}
            </p>
          </div>
          <ShieldCloseButton onClick={handleClose} disabled={isDetecting} />
        </div>

        {/* Scrollable Form Body */}
        <div className="min-h-0 flex-1 space-y-5 overflow-y-auto px-6 pb-4">

        {/* Name & Color */}
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-[1fr_auto]">
          <div className="space-y-1.5">
            <label className="block text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
              空间名称
            </label>
            <ShieldTextField value={name} onChange={setName} placeholder="例如：工作账号" mono={false} height={36} />
          </div>
          <div className="space-y-1.5">
            <label className="block text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
              标识颜色
            </label>
            <div className="flex h-9 items-center gap-2">
              {COLOR_TOKENS.map(([token, label]) => {
                const c = profileColorVar(token);
                return (
                  <button
                    key={token}
                    type="button"
                    title={label}
                    aria-label={label}
                    onClick={() => setColor(token)}
                    className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full"
                    style={{ border: `1.5px solid ${color === token ? c : "transparent"}` }}
                  >
                    <span className="h-4.5 w-4.5 rounded-full" style={{ background: c }} />
                  </button>
                );
              })}
            </div>
          </div>
        </div>

        {/* Exit Node & Verification */}
        <div className="space-y-2.5">
          <div className="flex items-center justify-between">
            <span className="text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
              {hasMihomo ? "出口节点" : "代理出口"}
            </span>
            <span className="text-[11px]" style={{ color: "var(--subtle-label)" }}>
              {hasMihomo && resolvedGroup
                ? `策略组 · ${resolvedGroup} · ${availableNodes.length} 个可用节点`
                : "通用代理模式 · 适配任意代理客户端"}
            </span>
          </div>

          <div className="flex items-center gap-2.5">
            {shield.selectorGroups.length > 0 ? (
              <ShieldProxyNodePicker
                selectedGroup={resolvedGroup}
                selectedNode={node}
                selectorGroups={shield.selectorGroups}
                nodes={availableNodes}
                currentProxyNode={resolvedGroup ? (shield.groupCurrentNode[resolvedGroup] ?? null) : null}
                nodeMeta={shield.nodeMeta}
                occupiedNodes={occupiedNodes}
                allowOccupiedSelection
                placeholder={isCreating ? "选择代理出口节点…" : "未绑定（跟随当前代理）"}
                allowUnbound
                isLoading={shield.isLoadingGroups}
                onSelectGroup={(g) => {
                  setGroup(g);
                  setNode(null);
                  invalidateMeasurement();
                }}
                onSelectNode={(n) => {
                  setNode(n);
                  invalidateMeasurement();
                  setErrorState(null);
                  if (isCreating) setExpectedIP("");
                  else if (n === null && editing) setExpectedIP(editing.expected_ip);
                }}
                onRefreshNodes={() => void shield.refreshSelectorGroups()}
              />
            ) : (
              <div className="flex flex-1 items-center gap-2">
                <span className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
                  端口
                </span>
                <ShieldTextField value={portText} onChange={changePort} placeholder="7897" height={40} className="max-w-[120px]" />
              </div>
            )}
            <ShieldSecondaryButton
              title={isDetecting ? "核验中…" : "检测出口"}
              icon={<Radio className="h-3.5 w-3.5" />}
              tone={needsMeasure && (!hasMihomo || node !== null) ? "good" : "neutral"}
              isLoading={isDetecting}
              height={40}
              onClick={() => void measureExit()}
            />
          </div>

          {measured?.ok && measured.proxy_port === parsedPort ? (
            <>
              <div
                className="flex items-center justify-between rounded-[10px] border px-3 py-2 text-[12px]"
                style={{ background: "var(--safe-green-soft)", borderColor: "var(--safe-green-border)" }}
              >
                <span className="inline-flex items-center gap-2">
                  <ShieldCheck className="h-3.5 w-3.5" style={{ color: "var(--safe-green)" }} />
                  <span className="font-mono-num font-semibold" style={{ color: "var(--ink-primary)" }}>{measured.exit_ip}</span>
                  <span style={{ color: "var(--label-color)" }}>· {[measured.country_code, measured.city].filter(Boolean).join(" · ")}</span>
                </span>
                <span className="font-semibold" style={{ color: "var(--safe-green)" }}>已核验</span>
              </div>
              {measured.burned_match && measured.burned_detail && (
                <ShieldAnnouncementBanner
                  icon={<AlertTriangle />}
                  title={measured.burned_match === "exact" ? "近期已重置出口" : "同 /24 网段提醒"}
                  detail={measured.burned_detail}
                />
              )}
              {sharedExitPeerNames.length > 0 && (
                <ShieldAnnouncementBanner
                  icon={<Info />}
                  tone="info"
                  title="共用出口"
                  detail={`与「${sharedExitPeerNames.join("、")}」共用出口 IP。登录与容器互相隔离，切换时自动关闭旧进程，请确保出口干净独享。`}
                />
              )}
            </>
          ) : editing && !needsMeasure ? (
            <div className="flex items-center justify-between rounded-[10px] px-3 py-2 text-[12px]" style={{ background: "var(--recessed-tray)" }}>
              <span className="inline-flex items-center gap-2">
                <span className="h-2 w-2 rounded-full" style={{ background: "var(--safe-green)" }} />
                <span className="font-mono-num" style={{ color: "var(--ink-primary)" }}>{editing.expected_ip}</span>
                <span style={{ color: "var(--label-color)" }}>· {cityFromTimezone(tz)}</span>
              </span>
              <span style={{ color: "var(--subtle-label)" }}>当前出口</span>
            </div>
          ) : (
            <div className="flex items-center gap-1.5 px-1 text-[12px]" style={{ color: "var(--subtle-label)" }}>
              <Info className="h-3.5 w-3.5" />
              <span>点击「检测出口」核验真实 IP 并匹配时区</span>
            </div>
          )}
        </div>

        {/* Advanced Disclosure */}
        <div className="space-y-2.5">
          <button
            type="button"
            onClick={() => setShowAdvanced((v) => !v)}
            className="flex w-full cursor-pointer items-center justify-between rounded-[10px] px-3 py-2 text-[12px]"
            style={{ background: "var(--recessed-tray)", color: "var(--label-color)" }}
          >
            <span className="inline-flex items-center gap-1.5 font-semibold">
              {showAdvanced ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronRight className="h-3.5 w-3.5" />}
              高级设置
            </span>
            <span className="font-mono-num" style={{ color: "var(--subtle-label)" }}>
              :{portText} · {cityFromTimezone(tz)} · en-US
            </span>
          </button>

          {showAdvanced && (
            <div
              className="space-y-3 rounded-[14px] border p-3.5"
              style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
            >
              {hasMihomo && (
                <div className="flex items-center justify-between gap-3">
                  <span className="text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
                    本地代理端口
                  </span>
                  <ShieldTextField value={portText} onChange={changePort} placeholder="7897" height={34} className="max-w-[110px]" />
                </div>
              )}
              <div className="space-y-2">
                <div className="flex items-center justify-between">
                  <span className="text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
                    目标时区
                  </span>
                  <span className="text-[11px]" style={{ color: "var(--subtle-label)" }}>
                    语言自动锁定 en-US
                  </span>
                </div>
                <ShieldTextField value={tz} onChange={setTz} placeholder="America/Los_Angeles" height={34} />
                <ShieldTimezonePicker selectedTZ={tz} onSelect={setTz} />
              </div>
            </div>
          )}
        </div>
        </div>

        {/* Pinned Error & Footer */}
        <div className="shrink-0 space-y-3.5 border-t px-6 pt-3.5 pb-6" style={{ borderColor: "var(--divider-color)" }}>
          {confirmingDelete && editing && !editing.is_primary && (
            <SpaceDeleteConfirmBanner
              target={editing}
              profiles={profiles}
              activeId={shield.profileStore?.active_profile_id}
              onCancel={() => setConfirmingDelete(false)}
              onSwitch={(id) => {
                setConfirmingDelete(false);
                handleClose();
                void shield.switchProfile(id);
              }}
              onConfirm={async () => {
                const out = await shield.deleteProfile(editing.id);
                if (out.ok) handleClose();
                else {
                  setConfirmingDelete(false);
                  setSaveError(out.message, "暂不能删除");
                }
              }}
            />
          )}

          {errorState && (
            <ShieldAnnouncementBanner
              icon={<AlertTriangle className="h-4 w-4" />}
              title={errorState.title}
              detail={errorState.detail}
              tone="warn"
              actionTitle={errorState.retryTitle}
              isBusy={Boolean(errorState.retryTitle) && isDetecting}
              onAction={errorState.retryTitle ? () => void measureExit() : undefined}
            />
          )}

          <div className="flex items-center justify-between gap-2.5">
            <div>
              {editing &&
                (editing.is_primary ? (
                  <span className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
                    主空间不可删除
                  </span>
                ) : (
                  <ShieldSecondaryButton
                    title="删除空间"
                    icon={<Trash2 className="h-3.5 w-3.5" />}
                    tone="danger"
                    disabled={isDetecting || shield.isMutatingProfile}
                    height={34}
                    onClick={() => {
                      setErrorState(null);
                      setConfirmingDelete((v) => !v);
                    }}
                  />
                ))}
            </div>
            <div className="flex items-center gap-2.5">
              <ShieldGhostButton title="取消" disabled={isDetecting} onClick={handleClose} />
              <ShieldPrimaryButton
                title={isCreating ? "创建空间" : "保存修改"}
                icon={<Check className="h-3.5 w-3.5" />}
                isLoading={shield.isMutatingProfile}
                disabled={isDetecting}
                height={36}
                onClick={() => void handleSave()}
              />
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
