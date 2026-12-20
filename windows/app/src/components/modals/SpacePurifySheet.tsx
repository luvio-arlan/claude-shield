import { useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowRight,
  Globe,
  HardDrive,
  Loader2,
  Radio,
  RefreshCw,
  ShieldCheck,
  Sparkles,
} from "lucide-react";
import { soundEngine } from "@/audio/soundEngine";
import { getShieldBridge } from "@/bridge/tauri";
import { useShield } from "@/state/useShield";
import { type IdentityProfile, type PurifyExecutionReport, type PurifyScanReport, type SpaceExitMeasurement } from "@/types/core";
import { formatBytes } from "@/types/helpers";
import { SpaceGlyph } from "@/components/ui/AegisEmblem";
import {
  ShieldAnnouncementBanner,
  ShieldChip,
  ShieldCloseButton,
  ShieldGhostButton,
  ShieldPrimaryButton,
  ShieldSecondaryButton,
  ShieldStatusLine,
} from "@/components/ui/ShieldPrimitives";
import { useModalDismiss } from "@/components/ui/toneStyles";
import { ShieldStepIndicator } from "@/components/ui/RiskScaleViews";
import { ShieldProxyNodePicker } from "@/components/ui/ShieldSelectors";
import { ClawdPixelMascot } from "@/components/guardian/ClawdPixelMascot";
import {
  PURIFY_BLUEPRINT_STEPS,
  PurifyCategoryGrid,
  PurifyChoreographyCard,
  PurifyClarityGauge,
  PurifyEnvWarningsCard,
  PurifyHonestChecklist,
  PurifyPreserveOptionsBar,
} from "./SpacePurifyVisuals";

const STAGE_LABELS = ["痕迹透视", "空间净尘", "换新出口", "澄明启程"] as const;

export function SpacePurifySheet({
  profile,
  onClose,
}: {
  profile: IdentityProfile;
  onClose: () => void;
}) {
  const shield = useShield();
  const bridge = getShieldBridge();

  const [stage, setStage] = useState<0 | 1 | 2 | 3>(0);
  const [scanReport, setScanReport] = useState<PurifyScanReport | null>(null);
  const [execReport, setExecReport] = useState<PurifyExecutionReport | null>(null);
  const [isScanning, setIsScanning] = useState(false);
  const [isExecuting, setIsExecuting] = useState(false);
  const [revealedCount, setRevealedCount] = useState(0);
  const [preserveCLI, setPreserveCLI] = useState(true);
  const [preserveBookmarks, setPreserveBookmarks] = useState(true);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const [selectedGroup, setSelectedGroup] = useState<string | null>(profile.mihomo_group);
  const [selectedNode, setSelectedNode] = useState<string | null>(profile.mihomo_node);
  const [measuredExit, setMeasuredExit] = useState<SpaceExitMeasurement | null>(null);
  const [isMeasuring, setIsMeasuring] = useState(false);
  const measurementId = useRef(0);
  const mountedRef = useRef(true);
  const [exitApplied, setExitApplied] = useState(false);
  const [exitFeedback, setExitFeedback] = useState<string | null>(null);

  const [checkedNewIP, setCheckedNewIP] = useState(false);
  const [checkedPayment, setCheckedPayment] = useState(false);
  const [checkedPhoneEmail, setCheckedPhoneEmail] = useState(false);

  const runScan = async () => {
    setIsScanning(true);
    setErrorMsg(null);
    try {
      const rep = await bridge.purify_scan({ profile_id: profile.id });
      if (!mountedRef.current) return;
      setScanReport(rep);
    } catch {
      if (mountedRef.current) setErrorMsg("无法扫描本机空间痕迹，请重试。");
    } finally {
      if (mountedRef.current) setIsScanning(false);
    }
  };

  useEffect(() => {
    mountedRef.current = true;
    ++measurementId.current;
    setStage(0);
    setScanReport(null);
    setExecReport(null);
    setRevealedCount(0);
    setErrorMsg(null);
    setSelectedGroup(profile.mihomo_group);
    setSelectedNode(profile.mihomo_node);
    setMeasuredExit(null);
    setIsMeasuring(false);
    setExitApplied(false);
    setExitFeedback(null);
    setCheckedNewIP(false);
    setCheckedPayment(false);
    setCheckedPhoneEmail(false);
    soundEngine.play("sheetOpen");
    void runScan();
    void shield.refreshSelectorGroups();
    return () => {
      mountedRef.current = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [profile.id]);

  const previousIP = execReport?.previous_expected_ip ?? scanReport?.last_purified_from_ip ?? scanReport?.expected_ip ?? profile.expected_ip;
  const isMeasuredSame = Boolean(measuredExit?.ok && ((previousIP && measuredExit.exit_ip === previousIP) || measuredExit.burned_match === "exact"));
  const isMeasuredSubnetBurned = Boolean(measuredExit?.ok && measuredExit.burned_match === "subnet24");
  const isMeasuredFresh = Boolean(measuredExit?.ok && measuredExit.exit_ip && !isMeasuredSame && !isMeasuredSubnetBurned);

  const resolvedGroup =
    (selectedGroup && shield.groupNodes[selectedGroup] ? selectedGroup : null) ??
    (shield.preferredGroup && shield.groupNodes[shield.preferredGroup] ? shield.preferredGroup : null) ??
    shield.selectorGroups[0] ??
    null;
  const availableNodes = resolvedGroup ? (shield.groupNodes[resolvedGroup] ?? []) : [];

  const occupiedByOthers: Record<string, string> = {};
  for (const p of shield.profileStore?.profiles ?? []) {
    if (p.id !== profile.id && p.mihomo_node) occupiedByOthers[p.mihomo_node] = p.name;
  }

  const executePurify = async () => {
    setIsExecuting(true);
    setErrorMsg(null);
    setRevealedCount(0);
    setStage(1);
    try {
      const rep = await bridge.purify_execute({
        profile_id: profile.id,
        preserve_cli_assets: preserveCLI,
        preserve_aegis_bookmarks: preserveBookmarks,
      });
      if (!mountedRef.current) return;
      setExecReport(rep);
      const total = Math.max(rep.steps.length, PURIFY_BLUEPRINT_STEPS.length);
      for (let i = 1; i <= total; i += 1) {
        if (!mountedRef.current) return;
        setRevealedCount(i);
        await new Promise((r) => window.setTimeout(r, 120));
      }
      await shield.refreshAll({ full: true, resetPool: true });
      await shield.refreshEvents();
    } catch {
      if (mountedRef.current) {
        setErrorMsg("净尘执行未能返回结果，请检查本地核心状态后重试。");
        setStage(0);
      }
    } finally {
      if (mountedRef.current) setIsExecuting(false);
    }
  };

  const invalidateMeasurement = () => {
    ++measurementId.current;
    setMeasuredExit(null);
    setCheckedNewIP(false);
    setExitFeedback(null);
    setIsMeasuring(false);
  };

  const measureCandidate = async (group: string | null, node: string | null) => {
    invalidateMeasurement();
    const id = measurementId.current;
    setIsMeasuring(true);
    try {
      const res = (await bridge.space_action({
        action: "measure",
        a: String(profile.proxy_port),
        b: group,
        c: node,
        d: profile.id,
      })) as SpaceExitMeasurement | null;
      if (!mountedRef.current || id !== measurementId.current) return;
      if (res?.ok && (res.proxy_port < 1 || res.proxy_port > 65535)) {
        setExitFeedback("检测端口无效，请重新核验出口。");
        return;
      }
      setMeasuredExit(res);
      if (!res || !res.ok) {
        setExitFeedback(res?.message || "该节点未能通过出口校验，请换另一个支持地区的节点。");
      } else if ((previousIP && res.exit_ip === previousIP) || res.burned_match === "exact") {
        setExitFeedback(res.burned_detail || `当前出口 ${res.exit_ip} 与近期重置记录相同，建议更换独立出口。`);
      } else if (res.burned_match === "subnet24") {
        setExitFeedback(res.burned_detail || `当前出口 ${res.exit_ip} 与近期重置出口同属 /24 网段，建议更换不同网段的出口。`);
      } else {
        setCheckedNewIP(true);
      }
    } catch {
      if (mountedRef.current && id === measurementId.current) setExitFeedback("暂时无法探测出口，请检查代理软件是否正在运行。");
    } finally {
      if (mountedRef.current && id === measurementId.current) setIsMeasuring(false);
    }
  };

  const applyRotatedExit = async () => {
    if (!measuredExit?.ok || !measuredExit.exit_ip || isMeasuredSame || isMeasuring) return;
    const hasMihomo = shield.selectorGroups.length > 0;
    const clearStale = !hasMihomo && Boolean(profile.mihomo_node || profile.mihomo_group);
    const out = await shield.upsertProfile({
      id: profile.id,
      name: profile.name,
      color: profile.color,
      expected_ip: measuredExit.exit_ip,
      proxy_port: measuredExit.proxy_port || profile.proxy_port,
      target_tz: measuredExit.detected_tz || profile.target_tz,
      mihomo_group: hasMihomo ? resolvedGroup : clearStale ? "" : null,
      mihomo_node: hasMihomo ? selectedNode : clearStale ? "" : null,
    });
    if (out.ok) {
      setExitApplied(true);
      setCheckedNewIP(isMeasuredFresh);
      soundEngine.play("successChime");
      setStage(3);
    } else {
      setExitFeedback(out.message);
    }
  };

  const handleClose = () => {
    soundEngine.play("sheetClose");
    onClose();
  };
  const modalBackdrop = useModalDismiss(!isExecuting, handleClose);

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={`空间净尘 · ${profile.name}`}
      className="fixed inset-0 flex items-center justify-center p-6"
      style={{ zIndex: "var(--z-modal)", background: "var(--backdrop-scrim)" }}
      {...modalBackdrop}
    >
      <div
        className="animate-condense-in flex max-h-[88vh] w-full max-w-[740px] flex-col gap-4 rounded-[22px] border p-6"
        style={{
          background: "var(--card-surface)",
          borderColor: "var(--card-border)",
          boxShadow: "var(--modal-shadow)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center gap-3.5">
          <SpaceGlyph colorToken={profile.color} name={profile.name} isPrimary={profile.is_primary} size={42} />
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <h2 className="truncate text-[17px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                空间净尘 · {profile.name}
              </h2>
              <ShieldChip text={profile.is_primary ? "主身份空间" : "独立隔离空间"} tone="neutral" />
            </div>
            <p className="mt-0.5 text-[12px]" style={{ color: "var(--label-color)" }}>
              旧账号的经历留在过去就好——先彻底清净本机关联痕迹，再以全新身份稳妥启程
            </p>
          </div>
          {!isExecuting && <ShieldCloseButton onClick={handleClose} />}
        </div>

        <ShieldStepIndicator steps={STAGE_LABELS} currentIndex={stage} />

        {/* Body */}
        <div className="flex-1 space-y-4 overflow-y-auto pr-1">
          {stage === 0 && (
            <>
              {isScanning && !scanReport ? (
                <div
                  className="flex items-center gap-3 rounded-[14px] p-5 text-[13px]"
                  style={{ background: "var(--recessed-tray)", color: "var(--label-color)" }}
                >
                  <Loader2 className="h-4 w-4 animate-spin" />
                  <span>正在静默体检本机桌面端、终端、Aegis 容器与 Windows 凭据管理器痕迹…</span>
                </div>
              ) : scanReport ? (
                <>
                  <div
                    className="flex items-center gap-4 rounded-[14px] border p-4"
                    style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
                  >
                    <PurifyClarityGauge score={scanReport.risk_score} grade={scanReport.risk_grade} />
                    <div className="min-w-0 flex-1">
                      <div className="text-[15px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                        {scanReport.headline}
                      </div>
                      <div className="mt-2 flex flex-wrap items-center gap-3 text-[12px]" style={{ color: "var(--label-color)" }}>
                        <span>{scanReport.total_items} 项本地痕迹</span>
                        {scanReport.total_bytes > 0 && (
                          <span className="inline-flex items-center gap-1">
                            <HardDrive className="h-3.5 w-3.5" />
                            {formatBytes(scanReport.total_bytes)}
                          </span>
                        )}
                        <span className="font-mono-num">当前容器 {scanReport.store_uuid.slice(0, 8)}</span>
                      </div>
                    </div>
                  </div>

                  <PurifyCategoryGrid categories={scanReport.categories} />

                  <PurifyPreserveOptionsBar
                    preservableAssets={scanReport.preservable_assets}
                    bookmarkCount={scanReport.aegis_bookmark_count}
                    preserveCLIAssets={preserveCLI}
                    onToggleCLI={() => setPreserveCLI((v) => !v)}
                    preserveAegisBookmarks={preserveBookmarks}
                    onToggleBookmarks={() => setPreserveBookmarks((v) => !v)}
                  />

                  {scanReport.env_warnings.length > 0 && (
                    <PurifyEnvWarningsCard warnings={scanReport.env_warnings} />
                  )}

                  {!profile.is_primary && (
                    <ShieldStatusLine
                      tone="good"
                      text={`仅清理「${profile.name}」专属隔离目录，不会影响你的主空间或其他账号`}
                    />
                  )}
                </>
              ) : (
                errorMsg && (
                  <ShieldAnnouncementBanner
                    icon={<AlertTriangle className="h-4 w-4" />}
                    title="扫描未完成"
                    detail={errorMsg}
                    tone="warn"
                  />
                )
              )}
            </>
          )}

          {stage === 1 && (
            <>
              <PurifyChoreographyCard
                isExecuting={isExecuting}
                report={execReport}
                revealedCount={revealedCount}
              />
              {execReport && execReport.env_warnings.length > 0 && (
                <PurifyEnvWarningsCard warnings={execReport.env_warnings} />
              )}
            </>
          )}

          {stage === 2 && (
            <div className="space-y-4">
              <ShieldStatusLine
                tone="good"
                text={`本机空间已净零（全新容器 ${execReport?.new_store_uuid.slice(0, 8) ?? ""}）——现在为新账号切换全新出口`}
              />

              <div className="grid grid-cols-[1fr_auto_1fr] items-center gap-3">
                <div className="rounded-[12px] p-3.5" style={{ background: "var(--recessed-tray)" }}>
                  <div className="text-[11px]" style={{ color: "var(--subtle-label)" }}>
                    净尘前旧出口（建议避开）
                  </div>
                  <div
                    className={`font-mono-num mt-1 text-[13.5px] font-semibold ${isMeasuredFresh ? "line-through" : ""}`}
                    style={{ color: "var(--label-color)" }}
                  >
                    {previousIP || "未记录"}
                  </div>
                </div>
                <ArrowRight className="h-4 w-4" style={{ color: "var(--subtle-label)" }} />
                <div
                  className="rounded-[12px] border p-3.5"
                  style={{
                    background: "var(--recessed-tray)",
                    borderColor: isMeasuredFresh
                      ? "var(--safe-green-border)"
                      : isMeasuredSame || isMeasuredSubnetBurned
                        ? "var(--warn-amber-border)"
                        : "transparent",
                  }}
                >
                  <div
                    className="text-[11px]"
                    style={{ color: isMeasuredFresh ? "var(--safe-green)" : "var(--subtle-label)" }}
                  >
                    当前探测新出口
                  </div>
                  <div
                    className="font-mono-num mt-1 text-[13.5px] font-semibold"
                    style={{
                      color: measuredExit?.ok
                        ? isMeasuredFresh
                          ? "var(--safe-green)"
                          : "var(--warn-amber)"
                        : "var(--subtle-label)",
                    }}
                  >
                    {measuredExit?.ok
                      ? `${measuredExit.exit_ip}${measuredExit.country_code ? ` · ${measuredExit.country_code}` : ""}`
                      : "尚未探测"}
                  </div>
                </div>
              </div>

              {shield.selectorGroups.length > 0 && resolvedGroup ? (
                <div className="space-y-2">
                  <div className="text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
                    直接选择一个新代理节点（策略组：{resolvedGroup}）
                  </div>
                  <div className="flex items-center gap-2.5">
                    <ShieldProxyNodePicker
                      selectedGroup={resolvedGroup}
                      selectedNode={selectedNode}
                      selectorGroups={shield.selectorGroups}
                      nodes={availableNodes}
                      currentProxyNode={shield.groupCurrentNode[resolvedGroup] ?? null}
                      nodeMeta={shield.nodeMeta}
                      occupiedNodes={occupiedByOthers}
                      avoidNode={profile.mihomo_node}
                      placeholder="选择全新代理节点…"
                      allowUnbound={false}
                      isLoading={shield.isLoadingGroups}
                      onSelectGroup={(g) => {
                        invalidateMeasurement();
                        setSelectedGroup(g);
                        setSelectedNode(null);
                      }}
                      onSelectNode={(n) => {
                        setSelectedGroup(resolvedGroup);
                        setSelectedNode(n);
                        if (n) void measureCandidate(resolvedGroup, n);
                        else invalidateMeasurement();
                      }}
                      onRefreshNodes={() => void shield.refreshSelectorGroups()}
                    />
                    <ShieldSecondaryButton
                      title={isMeasuring ? "测出口中…" : "测试当前出口"}
                      icon={<Radio className="h-3.5 w-3.5" />}
                      isLoading={isMeasuring}
                      height={40}
                      onClick={() => void measureCandidate(resolvedGroup, selectedNode)}
                    />
                  </div>
                </div>
              ) : (
                <div
                  className="flex items-center justify-between gap-3 rounded-[12px] p-3.5"
                  style={{ background: "var(--recessed-tray)" }}
                >
                  <p className="text-[12px]" style={{ color: "var(--label-color)" }}>
                    请在你的代理软件中切换到未关联旧号的全新干净节点，再点击右侧按钮实时核验。
                  </p>
                  <ShieldSecondaryButton
                    title={isMeasuring ? "核验中…" : "探测当前出口"}
                    isLoading={isMeasuring}
                    height={34}
                    onClick={() => {
                      setSelectedGroup(null);
                      setSelectedNode(null);
                      void measureCandidate(null, null);
                    }}
                  />
                </div>
              )}

              {exitFeedback && (
                <ShieldAnnouncementBanner
                  icon={<AlertTriangle className="h-4 w-4" />}
                  title={isMeasuredSame ? "近期已重置出口" : isMeasuredSubnetBurned ? "同 /24 网段提醒" : "出口核验提示"}
                  detail={exitFeedback}
                  tone="warn"
                />
              )}
            </div>
          )}

          {stage === 3 && (
            <div className="space-y-4">
              <div
                className="flex flex-col items-center gap-3 rounded-[18px] border p-5 text-center"
                style={{
                  background: "var(--recessed-tray)",
                  borderColor: "var(--safe-green-border)",
                }}
              >
                <ClawdPixelMascot level={execReport?.verified_clean ? 9 : 3} pixelSize={3.4} showShadow />
                <div>
                  <h3 className="text-[20px] font-bold" style={{ color: "var(--ink-primary)" }}>
                    {execReport?.verified_clean ? "空间已澄明，随时安心启程" : "空间清理已收尾"}
                  </h3>
                  <p className="mt-1 text-[12px]" style={{ color: "var(--label-color)" }}>
                    {execReport?.summary ?? "本机关联痕迹已处理完成"}
                  </p>
                </div>
                <div
                  className="grid w-full grid-cols-3 divide-x rounded-[11px] border text-left"
                  style={{
                    background: "var(--card-surface)",
                    borderColor: "var(--card-border)",
                  }}
                >
                  {[
                    { label: "清除痕迹", val: `${execReport?.removed_items ?? 0} 项 · ${formatBytes(execReport?.freed_bytes ?? 0)}` },
                    { label: "全新容器", val: execReport?.new_store_uuid.slice(0, 8) ?? "已换发" },
                    { label: "当前出口", val: (exitApplied ? measuredExit?.exit_ip : null) ?? profile.expected_ip },
                  ].map((c) => (
                    <div key={c.label} className="px-3 py-2.5" style={{ borderColor: "var(--divider-color)" }}>
                      <div className="text-[11px]" style={{ color: "var(--subtle-label)" }}>
                        {c.label}
                      </div>
                      <div className="font-mono-num mt-0.5 truncate text-[12px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                        {c.val}
                      </div>
                    </div>
                  ))}
                </div>
              </div>

              <PurifyHonestChecklist
                localVerifiedClean={execReport?.verified_clean === true}
                newExitIP={exitApplied ? measuredExit?.exit_ip ?? null : null}
                checkedNewIP={checkedNewIP}
                onToggleNewIP={() => setCheckedNewIP((v) => !v)}
                checkedPayment={checkedPayment}
                onTogglePayment={() => setCheckedPayment((v) => !v)}
                checkedPhoneEmail={checkedPhoneEmail}
                onTogglePhoneEmail={() => setCheckedPhoneEmail((v) => !v)}
              />
            </div>
          )}
        </div>

        <div className="h-px" style={{ background: "var(--divider-color)" }} />

        {/* Footer */}
        <div className="flex items-center justify-between gap-2.5">
          {stage === 0 && (
            <>
              <ShieldGhostButton title="暂不清理" onClick={handleClose} />
              <div className="flex items-center gap-2">
                <ShieldSecondaryButton
                  title={isScanning ? "扫描中…" : "重新扫描"}
                  icon={<RefreshCw className="h-3.5 w-3.5" />}
                  isLoading={isScanning}
                  height={34}
                  onClick={() => void runScan()}
                />
                <ShieldPrimaryButton
                  title="立即净尘并换新容器"
                  icon={<Sparkles className="h-3.5 w-3.5" />}
                  disabled={!scanReport || isScanning}
                  height={34}
                  onClick={() => void executePurify()}
                />
              </div>
            </>
          )}

          {stage === 1 && (
            isExecuting ? (
              <span className="text-[12px] font-medium" style={{ color: "var(--subtle-label)" }}>
                正在安全净化本机空间，请稍候片刻…
              </span>
            ) : (
              <>
                <ShieldGhostButton title="稍后处理出口" onClick={() => setStage(3)} />
                <ShieldPrimaryButton
                  title="下一步：切换全新出口"
                  icon={<ArrowRight className="h-3.5 w-3.5" />}
                  height={34}
                  onClick={() => setStage(2)}
                />
              </>
            )
          )}

          {stage === 2 && (
            <>
              <ShieldGhostButton title="暂缓更换，先看清单" onClick={() => setStage(3)} />
              <ShieldPrimaryButton
                title={isMeasuredSame ? "不能复用旧出口，请换节点" : isMeasuredSubnetBurned ? "仍要绑定这个同段出口" : isMeasuredFresh ? "绑定这个全新出口" : "先探测全新出口"}
                icon={<ShieldCheck className="h-3.5 w-3.5" />}
                disabled={!measuredExit?.exit_ip || !measuredExit.ok || isMeasuredSame || isMeasuring}
                height={34}
                onClick={() => void applyRotatedExit()}
              />
            </>
          )}

          {stage === 3 && (
            <>
              <ShieldSecondaryButton title="返回身份空间" height={34} onClick={handleClose} />
              <ShieldPrimaryButton
                title="打开全新 Aegis 前往 Claude"
                icon={<Globe className="h-3.5 w-3.5" />}
                height={34}
                onClick={() => {
                  handleClose();
                  void shield.openAegis("https://claude.ai/");
                }}
              />
            </>
          )}
        </div>
      </div>
    </div>
  );
}
