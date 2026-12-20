import { useEffect, useRef, useState } from "react";
import {
  AlertTriangle, ArrowRight, CheckCircle2, ChevronDown, ChevronRight, EyeOff, Globe, Loader2,
  Lock, RefreshCw, Shield, ShieldCheck, Sparkles, Sunrise, Wand2, Zap,
} from "lucide-react";
import { getShieldBridge } from "@/bridge/tauri";
import { useShield } from "@/state/useShield";
import { type DetectResult, type PurifyExecutionReport, type PurifyScanReport, type SetupReport } from "@/types/core";
import { isRegionBlocked, isValidIpAddress } from "@/types/helpers";
import { AegisEmblem } from "@/components/ui/AegisEmblem";
import {
  ShieldAnnouncementBanner, ShieldCard, ShieldChip, ShieldGhostButton,
  ShieldPrimaryButton, ShieldSecondaryButton, ShieldStatusLine, ShieldSwitch, ShieldTextField,
} from "@/components/ui/ShieldPrimitives";
import { ShieldStepIndicator, ShieldTimezonePicker } from "@/components/ui/RiskScaleViews";
import { ClawdPixelMascot } from "@/components/guardian/ClawdPixelMascot";
import {
  PURIFY_BLUEPRINT_STEPS, PurifyCategoryGrid, PurifyChoreographyCard, PurifyClarityGauge,
  PurifyEnvWarningsCard, PurifyHonestChecklist, PurifyPreserveOptionsBar,
} from "@/components/modals/SpacePurifyVisuals";
import { DeploymentCompletionView } from "./DeploymentCompletionView";

const STEP_LABELS = ["欢迎", "空间净尘", "出口与身份", "防护策略", "准备就绪"] as const;

export function OnboardingWizardView({
  onFinishToConsole,
  onLaunchClaude,
}: {
  onFinishToConsole: () => void;
  onLaunchClaude: () => void;
}) {
  const shield = useShield();
  const bridge = getShieldBridge();

  const [step, setStep] = useState(0);
  const [profileName, setProfileName] = useState("主力身份");
  const [expectedIP, setExpectedIP] = useState(
    shield.snapshot.expected_ip !== "未配置" && shield.snapshot.expected_ip !== "检测中..."
      ? shield.snapshot.expected_ip
      : "",
  );
  const [proxyPortText, setProxyPortText] = useState(String(shield.snapshot.proxy_port || 7897));
  const [targetTZ, setTargetTZ] = useState(shield.snapshot.target_tz || "America/Los_Angeles");
  const [enableWfpGuard, setEnableWfpGuard] = useState(true);
  const [hideOriginal, setHideOriginal] = useState(true);
  const [enableAutostart, setEnableAutostart] = useState(true);
  const [showSystemPaths, setShowSystemPaths] = useState(false);

  const [isDetecting, setIsDetecting] = useState(false);
  const [detected, setDetected] = useState<DetectResult | null>(null);
  const [isApplying, setIsApplying] = useState(false);
  const [applyStage, setApplyStage] = useState(0);
  const [setupReport, setSetupReport] = useState<SetupReport | null>(null);
  const [wfpActivated, setWfpActivated] = useState(false);
  const [wfpMessage, setWfpMessage] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Step 1 Space Purify state
  const [purifyScan, setPurifyScan] = useState<PurifyScanReport | null>(null);
  const [purifyScanError, setPurifyScanError] = useState<string | null>(null);
  const [purifyExec, setPurifyExec] = useState<PurifyExecutionReport | null>(null);
  const [isScanningPurify, setIsScanningPurify] = useState(false);
  const [isExecutingPurify, setIsExecutingPurify] = useState(false);
  const [revealedSteps, setRevealedSteps] = useState(0);
  const [preserveCLI, setPreserveCLI] = useState(true);
  const [preserveBookmarks, setPreserveBookmarks] = useState(true);
  const [purifiedInWizard, setPurifiedInWizard] = useState(false);
  const mountedRef = useRef(true);

  const [checkedNewIP, setCheckedNewIP] = useState(false);
  const [checkedPayment, setCheckedPayment] = useState(false);
  const [checkedPhoneEmail, setCheckedPhoneEmail] = useState(false);

  const runPurifyScan = async () => {
    setIsScanningPurify(true);
    setPurifyScanError(null);
    try {
      const rep = await bridge.purify_scan({ profile_id: null });
      if (!mountedRef.current) return;
      setPurifyScan(rep);
    } catch (err) {
      console.warn("[onboarding] purify preview scan failed:", err);
      if (mountedRef.current) setPurifyScanError("暂时无法扫描本机历史痕迹，你可以重试或直接跳过继续配置。");
    } finally {
      if (mountedRef.current) setIsScanningPurify(false);
    }
  };

  const runAutoDetect = async () => {
    setIsDetecting(true);
    setErrorMsg(null);
    const preferred = Number(proxyPortText.trim());
    try {
      const res = await bridge.detect_environment({
        preferred_port: Number.isInteger(preferred) && preferred > 0 && preferred <= 65535 ? preferred : null,
      });
      if (!mountedRef.current) return;
      setDetected(res);
      setProxyPortText(String(res.proxy_port));
      if (res.exit_ip) setExpectedIP(res.exit_ip);
      if (res.detected_tz) {
        setTargetTZ(res.detected_tz);
        const city = res.city || res.detected_tz.split("/").pop()?.replace(/_/g, " ") || "";
        if (city) {
          setProfileName((prev) => (prev === "主力身份" || prev.startsWith("主力身份 ·") ? `主力身份 · ${city}` : prev));
        }
      }
      if (!res.proxy_reachable) {
        setErrorMsg("未检测到可用的本地代理（已扫描 7897/7890/10808 等端口），请先开启代理后点击「重新检测」。");
      }
    } catch {
      if (mountedRef.current) setErrorMsg("无法调用安全核心探测网络环境，请检查代理软件是否已启动。");
    } finally {
      if (mountedRef.current) setIsDetecting(false);
    }
  };

  useEffect(() => {
    mountedRef.current = true;
    void runPurifyScan();
    return () => {
      mountedRef.current = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const executePurifyInWizard = async () => {
    setIsExecutingPurify(true);
    setRevealedSteps(0);
    setPurifyExec(null);
    try {
      const rep = await bridge.purify_execute({
        profile_id: null,
        preserve_cli_assets: preserveCLI,
        preserve_aegis_bookmarks: preserveBookmarks,
      });
      if (!mountedRef.current) return;
      setPurifyExec(rep);
      const total = Math.max(rep.steps.length, PURIFY_BLUEPRINT_STEPS.length);
      for (let i = 1; i <= total; i += 1) {
        if (!mountedRef.current) return;
        setRevealedSteps(i);
        await new Promise((r) => window.setTimeout(r, 100));
      }
      if (mountedRef.current && rep.verified_clean) setPurifiedInWizard(true);
    } catch (err) {
      console.warn("[onboarding] purify execute failed:", err);
      if (mountedRef.current) setErrorMsg("环境清理未能完成，请重试或跳过此步。");
    } finally {
      if (mountedRef.current) setIsExecutingPurify(false);
    }
  };

  const validateNetworkStep = (): boolean => {
    const ip = expectedIP.trim();
    const port = Number(proxyPortText.trim());
    if (!ip || ip === "未配置" || !isValidIpAddress(ip)) {
      setErrorMsg("请输入有效的 IPv4 或 IPv6 出口地址（例如 45.77.12.34）。");
      return false;
    }
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      setErrorMsg("请输入有效的本地代理端口（例如 7897 或 7890）。");
      return false;
    }
    if (!targetTZ.trim()) {
      setErrorMsg("请选择或填写与出口节点一致的目标时区（例如 America/Los_Angeles）。");
      return false;
    }
    if (detected && detected.exit_ip === ip) {
      if (isRegionBlocked(detected.country_code)) {
        setErrorMsg(`当前检测到的出口位于 Claude 不支持的地区（${detected.country_code}），请先切换支持地区节点后再重新检测。`);
        return false;
      }
      if (!detected.proxy_reachable) {
        setErrorMsg(`本地代理端口 :${port} 当前不可连通，请先启动代理软件并点击「重新检测」。`);
        return false;
      }
    }
    setErrorMsg(null);
    return true;
  };

  const handleApply = async () => {
    if (!validateNetworkStep()) return;
    const port = Number(proxyPortText.trim()) || 7897;
    setIsApplying(true);
    setApplyStage(0);
    setErrorMsg(null);
    try {
      const rep = await bridge.run_setup({
        expected_ip: expectedIP.trim(),
        proxy_port: port,
        target_tz: targetTZ.trim(),
        hide_original: hideOriginal,
        autostart: enableAutostart,
        patrol: enableAutostart,
        profile_name: profileName.trim() || "主力身份",
      });
      if (!mountedRef.current) return;
      if (!rep.ok) {
        setErrorMsg(rep.warnings[0] ?? "本地防护部署失败，请检查权限后重试。");
        setIsApplying(false);
        return;
      }
      setSetupReport(rep);
      setApplyStage(1);

      if (enableWfpGuard) {
        try {
          const fw = await bridge.toggle_firewall({ enable: true, proxy_port: port });
          if (!mountedRef.current) return;
          setWfpActivated(fw.status.active);
          setWfpMessage(fw.message);
        } catch (fwErr) {
          console.warn("[onboarding] WFP firewall activation cancelled or failed:", fwErr);
          if (!mountedRef.current) return;
          setWfpActivated(false);
          setWfpMessage("未开启 WFP 系统级防泄露（管理员授权已取消或失败），稍后可在设置中开启");
        }
      } else {
        setWfpActivated(false);
        setWfpMessage("你选择暂不开启 WFP 系统级防泄露");
      }
      setApplyStage(2);
      await shield.refreshAll({ full: true, resetPool: true });
      await shield.refreshPurity(true);
      if (mountedRef.current) setStep(4);
    } catch {
      if (mountedRef.current) setErrorMsg("本地防护部署失败，请检查权限后重试。");
    } finally {
      if (mountedRef.current) setIsApplying(false);
    }
  };

  const hasManagedTraces = Boolean(purifyScan && (purifyScan.tier1_items > 0 || purifyScan.tier2_items > 0));

  return (
    <div className="relative flex min-h-full w-full justify-center overflow-y-auto px-6 py-8" style={{ background: "var(--canvas-bg)" }}>
      <div className="pointer-events-none absolute inset-x-0 top-0 h-56" style={{ background: "var(--glow-safe)" }} />

      <div className="relative flex w-full max-w-[720px] flex-col gap-6">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <AegisEmblem size={30} />
            <span className="text-[17px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              Claude Shield
            </span>
          </div>
          {!shield.isFirstRun && (
            <ShieldGhostButton title="返回控制台" onClick={onFinishToConsole} />
          )}
        </div>

        <ShieldStepIndicator
          steps={STEP_LABELS}
          currentIndex={step}
          onSelectStep={isApplying || isExecutingPurify ? undefined : (idx) => idx < step && setStep(idx)}
        />

        {/* Step 0: Welcome */}
        {step === 0 && (
          <div
            className="animate-condense-in relative overflow-hidden rounded-[22px] border p-8"
            style={{
              background: "var(--card-surface)",
              borderColor: "var(--card-border)",
              boxShadow: "var(--card-shadow-elevated)",
            }}
          >
            <div className="flex flex-col items-center gap-7 text-center">
              <div className="flex flex-col items-center gap-3">
                <AegisEmblem size={66} />
                <h1 className="text-[26px] font-bold tracking-tight" style={{ color: "var(--ink-primary)" }}>
                  欢迎使用 Claude Shield
                </h1>
                <p className="max-w-[520px] text-[14px]" style={{ color: "var(--label-color)" }}>
                  不到一分钟即可完成配置，为 Claude 桌面版、终端与网页建立固定身份和全面防泄露保护
                </p>
              </div>

              <div
                className="grid w-full grid-cols-1 divide-y rounded-[14px] border sm:grid-cols-3 sm:divide-x sm:divide-y-0"
                style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
              >
                {[
                  { icon: Zap, title: "断线自动保护", subtitle: "唤醒或切节点瞬间阻断直连" },
                  { icon: Globe, title: "Aegis 专属浏览器", subtitle: "独立容器固定时区与语言" },
                  { icon: Lock, title: "WFP 系统级防泄露", subtitle: "内核防火墙拦截 IPv6 与 QUIC" },
                ].map((p) => (
                  <div key={p.title} className="flex flex-col items-center gap-1.5 px-3 py-4" style={{ borderColor: "var(--divider-color)" }}>
                    <p.icon className="h-4.5 w-4.5" style={{ color: "var(--safe-green)" }} />
                    <div className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                      {p.title}
                    </div>
                    <div className="text-[12px]" style={{ color: "var(--label-color)" }}>
                      {p.subtitle}
                    </div>
                  </div>
                ))}
              </div>

              <div className="flex w-full flex-wrap items-center justify-between gap-3">
                {hasManagedTraces && purifyScan ? (
                  <ShieldStatusLine
                    tone="warn"
                    text={`检出本机存在 ${purifyScan.total_items} 项历史 Claude 痕迹，下一步可一键净尘`}
                  />
                ) : (
                  <ShieldStatusLine tone="good" text="所有本地配置均透明可查，卸载时一键无损还原" />
                )}
                <ShieldPrimaryButton
                  title="开始配置"
                  icon={<ArrowRight className="h-4 w-4" />}
                  onClick={() => setStep(1)}
                />
              </div>
            </div>
          </div>
        )}

        {/* Step 1: Space Purify */}
        {step === 1 && (
          <ShieldCard padding="p-7">
            <div className="space-y-4">
              {isExecutingPurify || purifyExec ? (
                <>
                  <PurifyChoreographyCard
                    isExecuting={isExecutingPurify}
                    report={purifyExec}
                    revealedCount={revealedSteps}
                  />
                  {purifyExec && purifyExec.env_warnings.length > 0 && (
                    <PurifyEnvWarningsCard warnings={purifyExec.env_warnings} />
                  )}
                  <div className="h-px" style={{ background: "var(--divider-color)" }} />
                  <div className="flex items-center justify-between">
                    {isExecutingPurify ? (
                      <span className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
                        正在安全净化本机空间，请稍候…
                      </span>
                    ) : (
                      <>
                        <ShieldSecondaryButton
                          title="重新复检"
                          icon={<RefreshCw className="h-3.5 w-3.5" />}
                          onClick={() => {
                            setPurifyExec(null);
                            void runPurifyScan();
                          }}
                        />
                        <ShieldPrimaryButton
                          title="继续绑定全新出口 IP"
                          icon={<ArrowRight className="h-4 w-4" />}
                          onClick={() => {
                            setStep(2);
                            void runAutoDetect();
                          }}
                        />
                      </>
                    )}
                  </div>
                </>
              ) : isScanningPurify && !purifyScan ? (
                <div className="flex items-center gap-3 py-6 text-[13px]" style={{ color: "var(--label-color)" }}>
                  <Loader2 className="h-4 w-4 animate-spin" />
                  <span>正在静默体检本机历史 Claude 痕迹…</span>
                </div>
              ) : purifyScan && !hasManagedTraces && purifyScan.env_warnings.length === 0 ? (
                <>
                  <div
                    className="flex flex-col items-center gap-3 rounded-[14px] p-5 text-center"
                    style={{ background: "var(--recessed-tray)" }}
                  >
                    <ClawdPixelMascot level={3} pixelSize={3.4} showShadow />
                    <h2 className="text-[20px] font-bold" style={{ color: "var(--ink-primary)" }}>
                      本机空间澄明无尘
                    </h2>
                    <p className="text-[13px]" style={{ color: "var(--label-color)" }}>
                      未检测到旧 Claude 登录态、缓存或 Windows 凭据残留，可以直接为你绑定稳定出口并开启防线
                    </p>
                  </div>
                  <div className="flex items-center justify-between">
                    <ShieldSecondaryButton title="上一步" onClick={() => setStep(0)} />
                    <div className="flex items-center gap-2">
                      <ShieldSecondaryButton title="重新体检" icon={<RefreshCw className="h-3.5 w-3.5" />} onClick={() => void runPurifyScan()} />
                      <ShieldPrimaryButton
                        title="下一步：绑定出口与身份"
                        icon={<ArrowRight className="h-4 w-4" />}
                        onClick={() => {
                          setStep(2);
                          void runAutoDetect();
                        }}
                      />
                    </div>
                  </div>
                </>
              ) : purifyScan ? (
                <>
                  <div className="flex items-center gap-4">
                    <PurifyClarityGauge score={purifyScan.risk_score} grade={purifyScan.risk_grade} />
                    <div>
                      <div className="flex items-center gap-2">
                        <h2 className="text-[20px] font-bold" style={{ color: "var(--ink-primary)" }}>
                          先帮这台电脑拂去旧号痕迹
                        </h2>
                        <ShieldChip text="按需可选" tone="neutral" />
                      </div>
                      <p className="mt-1 text-[13px]" style={{ color: "var(--label-color)" }}>
                        如果你之前的账号曾被封禁或准备启用新账号，建议先净化本机空间再配置出口；若当前账号正常，可直接跳过。
                      </p>
                    </div>
                  </div>
                  <PurifyCategoryGrid categories={purifyScan.categories} />
                  <PurifyPreserveOptionsBar
                    preservableAssets={purifyScan.preservable_assets}
                    bookmarkCount={purifyScan.aegis_bookmark_count}
                    preserveCLIAssets={preserveCLI}
                    onToggleCLI={() => setPreserveCLI((v) => !v)}
                    preserveAegisBookmarks={preserveBookmarks}
                    onToggleBookmarks={() => setPreserveBookmarks((v) => !v)}
                  />
                  {purifyScan.env_warnings.length > 0 && <PurifyEnvWarningsCard warnings={purifyScan.env_warnings} />}
                  <div className="h-px" style={{ background: "var(--divider-color)" }} />
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <ShieldGhostButton title="上一步" onClick={() => setStep(0)} />
                    <div className="flex items-center gap-2">
                      <ShieldSecondaryButton
                        title="当前账号正常，跳过清理"
                        onClick={() => {
                          setStep(2);
                          void runAutoDetect();
                        }}
                      />
                      <ShieldPrimaryButton
                        title="先净化本机空间"
                        icon={<Sparkles className="h-3.5 w-3.5" />}
                        onClick={() => void executePurifyInWizard()}
                      />
                    </div>
                  </div>
                </>
              ) : (
                <>
                  <ShieldAnnouncementBanner
                    icon={<AlertTriangle className="h-4 w-4" />}
                    title="未能完成历史痕迹扫描"
                    detail={purifyScanError ?? "暂时无法读取本机扫描结果，可重试或跳过清理继续配置。"}
                    tone="warn"
                  />
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <ShieldSecondaryButton title="上一步" onClick={() => setStep(0)} />
                    <div className="flex items-center gap-2">
                      <ShieldSecondaryButton title="重新体检" icon={<RefreshCw className="h-3.5 w-3.5" />} onClick={() => void runPurifyScan()} />
                      <ShieldPrimaryButton title="跳过清理，继续配置" icon={<ArrowRight className="h-4 w-4" />} onClick={() => { setStep(2); void runAutoDetect(); }} />
                    </div>
                  </div>
                </>
              )}
            </div>
          </ShieldCard>
        )}

        {/* Step 2: Network & Identity */}
        {step === 2 && (
          <ShieldCard padding="p-7">
            <div className="space-y-5">
              {purifiedInWizard && (
                <div
                  className="flex items-center gap-2.5 rounded-[11px] border px-3.5 py-2.5 text-[12px] font-medium"
                  style={{ background: "var(--safe-green-soft)", borderColor: "var(--safe-green-border)", color: "var(--ink-primary)" }}
                >
                  <CheckCircle2 className="h-4 w-4 shrink-0" style={{ color: "var(--safe-green)" }} />
                  <span>
                    本机空间已净零（新容器 {purifyExec?.new_store_uuid.slice(0, 8) ?? ""}）— 请确认代理已切换到未关联旧号的全新干净节点
                  </span>
                </div>
              )}

              <div className="flex items-center justify-between gap-3">
                <div>
                  <h2 className="text-[20px] font-bold" style={{ color: "var(--ink-primary)" }}>
                    绑定出口节点与固定身份
                  </h2>
                  <p className="mt-0.5 text-[13px]" style={{ color: "var(--label-color)" }}>
                    自动识别当前稳定出口 IP 及对应地区时区
                  </p>
                </div>
                <ShieldSecondaryButton
                  title={isDetecting ? "检测中…" : "重新检测"}
                  icon={<Wand2 className="h-3.5 w-3.5" />}
                  isLoading={isDetecting}
                  onClick={() => void runAutoDetect()}
                />
              </div>

              {detected && detected.exit_ip && (
                <div
                  className="flex items-center justify-between rounded-[11px] px-3.5 py-2.5 text-[13px]"
                  style={{ background: "var(--recessed-tray)" }}
                >
                  <span className="inline-flex items-center gap-2 font-medium" style={{ color: "var(--ink-primary)" }}>
                    <span
                      className="h-2 w-2 rounded-full"
                      style={{ background: detected.tun_matches ? "var(--safe-green)" : "var(--warn-amber)" }}
                    />
                    {[detected.country_code || "未知地区", detected.city || "已识别", detected.isp].filter(Boolean).join(" · ")}
                  </span>
                  <span
                    className="text-[12px] font-semibold"
                    style={{ color: detected.tun_matches ? "var(--safe-green)" : "var(--warn-amber)" }}
                  >
                    {detected.tun_matches ? "代理与全局出口一致" : "建议开启 TUN 全局模式"}
                  </span>
                </div>
              )}

              <div className="space-y-1.5">
                <label className="block text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
                  身份名称
                </label>
                <ShieldTextField value={profileName} onChange={setProfileName} placeholder="例如：主力身份 · 洛杉矶" mono={false} />
              </div>

              <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-[1fr_140px]">
                <div className="space-y-1.5">
                  <label className="block text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
                    绑定出口 IP
                  </label>
                  <ShieldTextField value={expectedIP} onChange={setExpectedIP} placeholder="例如 45.77.12.34" />
                </div>
                <div className="space-y-1.5">
                  <label className="block text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
                    本地代理端口
                  </label>
                  <ShieldTextField value={proxyPortText} onChange={setProxyPortText} placeholder="7897" />
                </div>
              </div>

              <div className="space-y-2">
                <div className="flex items-center justify-between text-[12px]">
                  <span className="font-semibold" style={{ color: "var(--label-color)" }}>
                    锁定目标时区
                  </span>
                  <span style={{ color: "var(--subtle-label)" }}>浏览器与桌面版自动锁定英文环境</span>
                </div>
                <ShieldTextField value={targetTZ} onChange={setTargetTZ} placeholder="America/Los_Angeles" />
                <ShieldTimezonePicker selectedTZ={targetTZ} onSelect={setTargetTZ} />
              </div>

              {errorMsg && (
                <ShieldAnnouncementBanner
                  icon={<AlertTriangle className="h-4 w-4" />}
                  title="请检查网络配置"
                  detail={errorMsg}
                  tone="warn"
                />
              )}

              <div className="h-px" style={{ background: "var(--divider-color)" }} />

              <div className="flex items-center justify-between">
                <ShieldSecondaryButton title="上一步" onClick={() => setStep(1)} />
                <ShieldPrimaryButton
                  title="下一步"
                  icon={<ArrowRight className="h-4 w-4" />}
                  onClick={() => validateNetworkStep() && setStep(3)}
                />
              </div>
            </div>
          </ShieldCard>
        )}

        {/* Step 3: Protection Strategy */}
        {step === 3 && (
          <ShieldCard padding="p-7">
            <div className="space-y-5">
              <div>
                <h2 className="text-[20px] font-bold" style={{ color: "var(--ink-primary)" }}>
                  确认防护策略
                </h2>
                <p className="mt-0.5 text-[13px]" style={{ color: "var(--label-color)" }}>
                  已按推荐方案为你勾选，每一项都真实生效并支持随时还原
                </p>
              </div>

              <div
                className="space-y-3 rounded-[15px] border p-4"
                style={{
                  background: "var(--recessed-tray)",
                  borderColor: enableWfpGuard ? "var(--safe-green-border)" : "var(--card-border)",
                }}
              >
                <div className="flex items-center gap-3.5">
                  <span
                    className="flex h-10 w-10 shrink-0 items-center justify-center rounded-[11px] border"
                    style={{
                      background: "var(--card-surface)",
                      borderColor: "var(--card-border)",
                      color: enableWfpGuard ? "var(--safe-green)" : "var(--subtle-label)",
                    }}
                  >
                    <Shield className="h-4.5 w-4.5" />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                        WFP 系统级防泄露
                      </span>
                      <ShieldChip text="推荐开启" tone="good" />
                      <span className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
                        需管理员 UAC 授权
                      </span>
                    </div>
                    <p className="mt-0.5 text-[13px]" style={{ color: "var(--label-color)" }}>
                      在 Windows WFP 内核防火墙层拦截 IPv6、QUIC、WebRTC 与直连 DNS 泄露
                    </p>
                  </div>
                  <ShieldSwitch checked={enableWfpGuard} onChange={() => setEnableWfpGuard((v) => !v)} />
                </div>

                <button
                  type="button"
                  onClick={() => setShowSystemPaths((v) => !v)}
                  className="inline-flex cursor-pointer items-center gap-1 text-[12px] font-medium"
                  style={{ color: "var(--subtle-label)" }}
                >
                  {showSystemPaths ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronRight className="h-3.5 w-3.5" />}
                  查看涉及的系统组件
                </button>
                {showSystemPaths && (
                  <div
                    className="font-mono-num space-y-1 rounded-[10px] border p-3 text-[11.5px]"
                    style={{ background: "var(--card-surface)", borderColor: "var(--card-border)", color: "var(--label-color)" }}
                  >
                    <div>• Windows Filtering Platform Sublayer: com.local.claude.shield.wfp</div>
                    <div>• Windows 服务：ClaudeShieldFirewall（LocalSystem，卸载自动清理）</div>
                    <div>• 本地配置：%USERPROFILE%\.config\claude-guard\</div>
                  </div>
                )}
              </div>

              <div
                className="divide-y rounded-[15px] border"
                style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
              >
                <div className="flex items-center gap-3.5 px-4 py-3.5" style={{ borderColor: "var(--divider-color)" }}>
                  <span
                    className="flex h-8.5 w-8.5 shrink-0 items-center justify-center rounded-[9px]"
                    style={{ background: "var(--card-surface)", color: hideOriginal ? "var(--safe-green)" : "var(--subtle-label)" }}
                  >
                    <EyeOff className="h-4 w-4" />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                      隐藏原版 Claude 快捷方式
                    </div>
                    <div className="text-[12px]" style={{ color: "var(--label-color)" }}>
                      防止误点原版应用导致直连，卸载时自动恢复原位
                    </div>
                  </div>
                  <ShieldSwitch checked={hideOriginal} onChange={() => setHideOriginal((v) => !v)} />
                </div>

                <div className="flex items-center gap-3.5 px-4 py-3.5">
                  <span
                    className="flex h-8.5 w-8.5 shrink-0 items-center justify-center rounded-[9px]"
                    style={{ background: "var(--card-surface)", color: enableAutostart ? "var(--safe-green)" : "var(--subtle-label)" }}
                  >
                    <Sunrise className="h-4 w-4" />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                      开机静默守护与每日体检
                    </div>
                    <div className="text-[12px]" style={{ color: "var(--label-color)" }}>
                      登录自动启动系统托盘雷达，每天定时检查防线状态
                    </div>
                  </div>
                  <ShieldSwitch checked={enableAutostart} onChange={() => setEnableAutostart((v) => !v)} />
                </div>
              </div>

              {isApplying && (
                <div
                  className="space-y-2.5 rounded-[14px] border p-4"
                  style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
                >
                  <div className="flex items-center gap-2 text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                    <Loader2 className="h-4 w-4 animate-spin" style={{ color: "var(--titanium-accent)" }} />
                    正在为你部署全套安全防线…
                  </div>
                  {[
                    { title: "写入出口绑定与身份配置", done: applyStage > 0 },
                    { title: "同步 Aegis 浏览器与 0ms 断线保护", done: applyStage > 0 },
                    { title: enableWfpGuard ? "激活 WFP 系统级防火墙防泄露" : "跳过防火墙配置", done: applyStage >= 2 },
                  ].map((s) => (
                    <div key={s.title} className="flex items-center gap-2 text-[12.5px]" style={{ color: "var(--label-color)" }}>
                      <CheckCircle2
                        className="h-3.5 w-3.5"
                        style={{ color: s.done ? "var(--safe-green)" : "var(--subtle-label)" }}
                      />
                      <span>{s.title}</span>
                    </div>
                  ))}
                </div>
              )}

              {errorMsg && (
                <ShieldAnnouncementBanner
                  icon={<AlertTriangle className="h-4 w-4" />}
                  title="部署遇到问题"
                  detail={errorMsg}
                  tone="warn"
                />
              )}

              <div className="h-px" style={{ background: "var(--divider-color)" }} />

              <div className="flex items-center justify-between">
                <ShieldSecondaryButton title="上一步" disabled={isApplying} onClick={() => setStep(2)} />
                <ShieldPrimaryButton
                  title={isApplying ? "正在部署并验证…" : "一键开启防护"}
                  icon={<ShieldCheck className="h-4 w-4" />}
                  isLoading={isApplying}
                  onClick={() => void handleApply()}
                />
              </div>
            </div>
          </ShieldCard>
        )}

        {/* Step 4: Ready */}
        {step === 4 && (
          <div className="space-y-4">
            <DeploymentCompletionView
              title="全套防线已准备就绪"
              subtitle={
                purifiedInWizard
                  ? "本机空间已澄明且全套防护已锁定，启用新号前请核对下方外部风控清单"
                  : "你的 Claude 专属安全环境已锁定，随时开始安心使用"
              }
              expectedIP={expectedIP.trim()}
              proxyPort={Number(proxyPortText.trim()) || 7897}
              targetTZ={targetTZ.trim()}
              actions={setupReport?.actions ?? []}
              firewallActive={shield.firewallStatus?.active ?? wfpActivated}
              firewallRuleCount={shield.firewallStatus?.active_rules_count ?? 0}
              firewallMessage={wfpMessage}
              desktopInstalled={detected?.claude_app_installed ?? true}
              onOpenAegis={() => {
                void shield.openAegis("https://claude.ai/");
                onFinishToConsole();
              }}
              onLaunchClaude={() => {
                onFinishToConsole();
                onLaunchClaude();
              }}
              onPrimaryFinish={onFinishToConsole}
            />

            {purifiedInWizard && (
              <PurifyHonestChecklist
                localVerifiedClean={purifyExec?.verified_clean === true}
                newExitIP={expectedIP.trim()}
                checkedNewIP={checkedNewIP}
                onToggleNewIP={() => setCheckedNewIP((v) => !v)}
                checkedPayment={checkedPayment}
                onTogglePayment={() => setCheckedPayment((v) => !v)}
                checkedPhoneEmail={checkedPhoneEmail}
                onTogglePhoneEmail={() => setCheckedPhoneEmail((v) => !v)}
              />
            )}
          </div>
        )}
      </div>
    </div>
  );
}
