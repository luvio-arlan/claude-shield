import { useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowDown,
  ArrowLeftRight,
  BadgeCheck,
  CheckCircle2,
  Globe,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  XOctagon,
} from "lucide-react";
import { getShieldBridge } from "@/bridge/tauri";
import { broadcastShieldSync } from "@/state/shieldSync";
import { SAFE_PURITY_THRESHOLD, type LaunchGuardContext, type PurityReport, type ShieldTone } from "@/types/core";
import { getDnsAuditStatus, isDnsVerified, isRegionBlocked, isTimezoneVerified, launchGuardMeta, purityTone, riskLevelForScore } from "@/types/helpers";
import {
  ShieldCloseButton,
  ShieldGhostButton,
  ShieldPrimaryButton,
  ShieldSecondaryButton,
  ShieldTitleBadge,
} from "@/components/ui/ShieldPrimitives";
import { ShieldScoreRing } from "@/components/ui/RiskScaleViews";
import { toneBorderVar, toneColorVar, toneSoftBgVar } from "@/components/ui/toneStyles";

interface ChannelLedgerEntry {
  id: string;
  label: string;
  ip: string;
  badge: string;
  tone: ShieldTone;
  highlightAnomaly: boolean;
}

interface VerifiedSignalEntry {
  id: string;
  label: string;
  value: string;
  tone: ShieldTone;
}

export function LaunchGuardView({
  context: initialContext,
  onCancel,
  onForceLaunch,
}: {
  context: LaunchGuardContext;
  onCancel: () => void;
  onForceLaunch: () => void;
}) {
  const bridge = getShieldBridge();
  const [ctx, setCtx] = useState<LaunchGuardContext>(initialContext);
  const [isRechecking, setIsRechecking] = useState(false);
  const [passedAndLaunching, setPassedAndLaunching] = useState(false);
  const launchTimerRef = useRef<number | null>(null);
  const mountedRef = useRef(true);
  const recheckGenRef = useRef(0);

  const clearLaunchTimer = () => {
    if (launchTimerRef.current !== null) {
      window.clearTimeout(launchTimerRef.current);
      launchTimerRef.current = null;
    }
  };

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      recheckGenRef.current += 1;
      clearLaunchTimer();
    };
  }, []);

  useEffect(() => {
    recheckGenRef.current += 1;
    setCtx(initialContext);
    setPassedAndLaunching(false);
    setIsRechecking(false);
    clearLaunchTimer();
  }, [initialContext]);

  const handleCancel = () => {
    if (passedAndLaunching) return;
    recheckGenRef.current += 1;
    clearLaunchTimer();
    onCancel();
  };

  const handleForceLaunch = () => {
    if (isRechecking || passedAndLaunching) return;
    recheckGenRef.current += 1;
    clearLaunchTimer();
    onForceLaunch();
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !passedAndLaunching) {
        recheckGenRef.current += 1;
        clearLaunchTimer();
        onCancel();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel, passedAndLaunching]);

  const meta = launchGuardMeta(ctx);
  const accentTone: ShieldTone = passedAndLaunching ? "good" : meta.isCritical ? "danger" : "warn";
  const accentColor = toneColorVar(accentTone);

  const expectedValid = Boolean(
    ctx.expectedIP && ctx.expectedIP !== "未配置" && ctx.expectedIP !== "检测中...",
  );
  const proxyOK = expectedValid && ctx.currentIP === ctx.expectedIP;
  const tunOK = expectedValid && ctx.tunIP === ctx.expectedIP;
  const anomalyCount = (expectedValid ? 0 : 1) + (proxyOK ? 0 : 1) + (tunOK ? 0 : 1);

  const channels: ChannelLedgerEntry[] = [
    {
      id: "expected",
      label: "绑定节点",
      ip: ctx.expectedIP,
      badge: expectedValid ? "基准" : "未配置",
      tone: expectedValid ? "neutral" : "danger",
      highlightAnomaly: !expectedValid,
    },
    {
      id: "proxy",
      label: "代理出口",
      ip: ctx.currentIP,
      badge: proxyOK ? "一致" : "偏离",
      tone: proxyOK ? "good" : "danger",
      highlightAnomaly: !proxyOK,
    },
    {
      id: "tun",
      label: "全局出口",
      ip: ctx.tunIP,
      badge: tunOK ? "一致" : "偏离",
      tone: tunOK ? "good" : "danger",
      highlightAnomaly: !tunOK,
    },
  ];

  const canAdoptExit = Boolean(
    ctx.currentIP &&
      ctx.currentIP !== "无法连通" &&
      ctx.tunIP === ctx.currentIP &&
      ctx.currentIP !== ctx.expectedIP &&
      ctx.purity?.region_supported !== false &&
      !isRegionBlocked(ctx.claudeLoc) &&
      !ctx.purityBelowThreshold,
  );

  const handleAdoptAndLaunch = async () => {
    if (isRechecking || passedAndLaunching) return;
    const gen = ++recheckGenRef.current;
    setIsRechecking(true);
    try {
      const adopted = await bridge.space_action({ action: "adopt_current" });
      if (!mountedRef.current || recheckGenRef.current !== gen) return;
      if (!adopted.ok) return setCtx((p) => ({ ...p, gateOK: false, gateError: adopted.message }));
      broadcastShieldSync({ kind: "refresh-state" });
      setPassedAndLaunching(true);
      const out = await bridge.launch_desktop({ skip_gate: false, verified_ip: ctx.currentIP });
      if (!mountedRef.current || recheckGenRef.current !== gen) return;
      if (out.ok) onCancel();
      else {
        setPassedAndLaunching(false);
        setCtx((p) => ({ ...p, gateOK: false, gateError: out.message }));
      }
    } catch {
      if (mountedRef.current && recheckGenRef.current === gen) setPassedAndLaunching(false);
    } finally {
      if (mountedRef.current && recheckGenRef.current === gen) setIsRechecking(false);
    }
  };

  const handleRecheck = async () => {
    if (isRechecking || passedAndLaunching) return;
    const gen = ++recheckGenRef.current;
    setIsRechecking(true);
    try {
      const [gate, purity] = await Promise.all([
        bridge.evaluate_gate({ reset_pool: true }),
        bridge.run_purity_audit(),
      ]);
      if (!mountedRef.current || recheckGenRef.current !== gen) return;
      const below = purity.purity_score < ctx.threshold;
      const fresh: LaunchGuardContext = {
        currentIP: gate.proxy_ip || "无法连通",
        lastLaunchIP: ctx.lastLaunchIP,
        expectedIP: gate.expected_ip,
        tunIP: gate.tun_ip,
        gateOK: gate.ok,
        gateError: gate.error,
        claudeLoc: gate.claude_loc,
        purity,
        ipChangedFromLast: Boolean(
          gate.proxy_ip && ctx.lastLaunchIP && gate.proxy_ip !== ctx.lastLaunchIP,
        ),
        purityBelowThreshold: below,
        threshold: ctx.threshold || SAFE_PURITY_THRESHOLD,
      };
      setCtx(fresh);
      const freshMeta = launchGuardMeta(fresh);
      if (
        fresh.gateOK &&
        !fresh.ipChangedFromLast &&
        !fresh.purityBelowThreshold &&
        !freshMeta.isCritical
      ) {
        setPassedAndLaunching(true);
        clearLaunchTimer();
        launchTimerRef.current = window.setTimeout(() => {
          launchTimerRef.current = null;
          if (!mountedRef.current || recheckGenRef.current !== gen) return;
          void bridge
            .launch_desktop({ skip_gate: false, verified_ip: fresh.currentIP })
            .then((out) => {
              if (!mountedRef.current || recheckGenRef.current !== gen) return;
              if (out.ok) {
                onCancel();
              } else {
                setPassedAndLaunching(false);
                setCtx((prev) => ({ ...prev, gateOK: false, gateError: out.message }));
              }
            })
            .catch((err) => {
              console.warn("[launch-guard] delayed launch failed:", err);
              if (!mountedRef.current || recheckGenRef.current !== gen) return;
              setPassedAndLaunching(false);
              setCtx((prev) => ({ ...prev, gateOK: false, gateError: "启动失败，请重试" }));
            });
        }, 650);
      }
    } catch (err) {
      console.warn("[launch-guard] recheck failed:", err);
      if (!mountedRef.current || recheckGenRef.current !== gen) return;
      setCtx((prev) => ({ ...prev, gateOK: false, gateError: "重新检测失败，请检查代理连接后重试" }));
    } finally {
      if (mountedRef.current && recheckGenRef.current === gen) {
        setIsRechecking(false);
      }
    }
  };

  const renderPurityCard = (p: PurityReport) => {
    const pTone = purityTone(p.purity_score);
    const pc = toneColorVar(pTone);
    const meetsFloor = p.purity_score >= ctx.threshold;
    const floorTone: ShieldTone = meetsFloor ? "good" : pTone;
    const riskLevel = riskLevelForScore(p.purity_score, p.risk_headline);
    const riskFactors = p.factors
      .filter((f) => f.severity !== "good")
      .sort((a, b) => a.penalty - b.penalty)
      .slice(0, 3);

    const locationParts = [p.country_code, p.city]
      .map((part) => part.trim())
      .filter((part) => part.length > 0 && part !== "Unknown" && part !== "-");
    const locationLine = locationParts.join(" · ");

    const dnsStatus = getDnsAuditStatus(p);
    const dnsVerified = isDnsVerified(p);
    const tzVerified = isTimezoneVerified(p);

    const verifiedSignals: VerifiedSignalEntry[] = [
      {
        id: "dns",
        label: "DNS",
        value:
          dnsStatus === "leaked"
            ? "存在泄露"
            : dnsVerified
              ? "零泄露"
              : "待复测",
        tone: dnsStatus === "leaked" ? "danger" : dnsVerified ? "good" : "warn",
      },
      {
        id: "ipv6",
        label: "IPv6",
        value: p.ipv6_leak ? "存在泄露" : "已封闭",
        tone: p.ipv6_leak ? "danger" : "good",
      },
      {
        id: "tz",
        label: "时区",
        value:
          p.ip_timezone == null
            ? "待确认"
            : tzVerified
              ? "已对齐"
              : "存在偏移",
        tone: tzVerified ? "good" : "warn",
      },
    ];

    return (
      <div
        className="flex h-full flex-col gap-3 rounded-[14px] border p-4"
        style={{
          background: "var(--card-surface)",
          borderColor: "var(--card-border)",
          boxShadow: "var(--card-shadow)",
        }}
      >
        <div className="flex items-center justify-between gap-2">
          <span
            className="inline-flex items-center gap-1.5 text-[13px] font-semibold"
            style={{ color: "var(--ink-primary)" }}
          >
            {meetsFloor ? (
              <BadgeCheck className="h-3.5 w-3.5 shrink-0" style={{ color: pc }} />
            ) : (
              <ShieldAlert className="h-3.5 w-3.5 shrink-0" style={{ color: pc }} />
            )}
            <span>纯净度评估</span>
          </span>
          <span
            className="font-mono-num shrink-0 rounded-full border px-2 py-0.5 text-[11px] font-semibold"
            style={{
              color: toneColorVar(floorTone),
              background: toneSoftBgVar(floorTone),
              borderColor: toneBorderVar(floorTone),
            }}
          >
            安全线 ≥ {ctx.threshold}
          </span>
        </div>

        <div className="flex items-center gap-3.5">
          <ShieldScoreRing score={p.purity_score} level={riskLevel} size={64} />

          <div className="min-w-0 flex-1 space-y-1">
            <div
              className="line-clamp-2 text-[13px] leading-snug font-semibold"
              style={{ color: "var(--ink-primary)" }}
            >
              {p.verdict}
            </div>
            {p.ip_type && (
              <div className="text-[11.5px] font-medium" style={{ color: "var(--label-color)" }}>
                {p.ip_type}
              </div>
            )}
            {locationLine && (
              <div
                className="flex items-start gap-1 text-[11.5px] leading-snug"
                style={{ color: "var(--subtle-label)" }}
              >
                <Globe className="mt-0.5 h-3 w-3 shrink-0" />
                <span className="break-words">{locationLine}</span>
              </div>
            )}
          </div>
        </div>

        <div className="h-px" style={{ background: "var(--divider-color)" }} />

        {riskFactors.length > 0 ? (
          <div className="flex flex-1 flex-col space-y-2">
            {riskFactors.map((f, idx) => {
              const fTone: ShieldTone = f.severity === "critical" ? "danger" : "warn";
              const fc = toneColorVar(fTone);
              return (
                <div key={`${f.title}-${idx}`} className="flex items-start gap-2">
                  {f.severity === "critical" ? (
                    <XOctagon className="mt-0.5 h-3.5 w-3.5 shrink-0" style={{ color: fc }} />
                  ) : (
                    <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" style={{ color: fc }} />
                  )}
                  <div className="min-w-0 flex-1">
                    <div
                      className="text-[12px] font-semibold"
                      style={{ color: "var(--ink-primary)" }}
                    >
                      {f.title}
                    </div>
                    <div
                      className="line-clamp-4 text-[11.5px] leading-relaxed"
                      style={{ color: "var(--label-color)" }}
                    >
                      {f.detail}
                    </div>
                  </div>
                  {f.penalty < 0 && (
                    <span
                      className="font-mono-num shrink-0 rounded-[5px] px-1.5 py-0.5 text-[11px] font-bold"
                      style={{ color: fc, background: toneSoftBgVar(fTone) }}
                    >
                      {f.penalty}
                    </span>
                  )}
                </div>
              );
            })}
          </div>
        ) : (
          <div className="flex flex-1 flex-col gap-3">
            <div className="grid grid-cols-3 gap-1.5">
              {verifiedSignals.map((sig) => (
                <div
                  key={sig.id}
                  data-signal={sig.id}
                  data-tone={sig.tone}
                  className="rounded-[9px] border px-2.5 py-2"
                  style={{
                    background:
                      sig.tone === "good" ? "var(--recessed-tray)" : toneSoftBgVar(sig.tone),
                    borderColor:
                      sig.tone === "good" ? "var(--card-border)" : toneBorderVar(sig.tone),
                  }}
                >
                  <div
                    className="text-[11px] font-medium"
                    style={{ color: "var(--subtle-label)" }}
                  >
                    {sig.label}
                  </div>
                  <div className="mt-1 flex items-center gap-1.5">
                    <span
                      className="h-1.5 w-1.5 shrink-0 rounded-full"
                      style={{ background: toneColorVar(sig.tone) }}
                    />
                    <span
                      className="text-[11.5px] font-semibold whitespace-nowrap"
                      style={{
                        color:
                          sig.tone === "good" ? "var(--ink-primary)" : toneColorVar(sig.tone),
                      }}
                    >
                      {sig.value}
                    </span>
                  </div>
                </div>
              ))}
            </div>

            <div className="mt-auto">
              <div
                className="flex items-start gap-2 rounded-[10px] border px-3 py-2.5 text-[12px] leading-snug font-medium"
                style={{
                  background: "var(--safe-green-soft)",
                  borderColor: "var(--safe-green-border)",
                  color: "var(--label-color)",
                }}
              >
                <CheckCircle2
                  className="mt-0.5 h-3.5 w-3.5 shrink-0"
                  style={{ color: "var(--safe-green)" }}
                />
                <span>
                  {ctx.ipChangedFromLast
                    ? "IP 纯净度表现良好，本次拦截仅因出口 IP 变动"
                    : "IP 纯净度表现良好，本次拦截仅因出口通道校验未通过"}
                </span>
              </div>
            </div>
          </div>
        )}
      </div>
    );
  };

  const summaryTone: ShieldTone = anomalyCount > 0 ? "danger" : "good";

  return (
    <div
      role="alertdialog"
      aria-modal="true"
      aria-label={passedAndLaunching ? "安全校验已通过" : meta.headline}
      className="animate-condense-in relative w-full max-w-[640px] overflow-hidden rounded-[22px] border p-6"
      style={{
        background: "var(--canvas-bg)",
        borderColor: "var(--card-border)",
        boxShadow: "var(--modal-shadow)",
      }}
    >
      {/* Restrained top atmosphere wash */}
      <div
        className="pointer-events-none absolute inset-x-0 top-0 h-[104px] opacity-65"
        style={{
          background: passedAndLaunching
            ? "var(--glow-safe)"
            : meta.isCritical
              ? "var(--glow-danger)"
              : "var(--glow-warn)",
        }}
      />

      {/* Refined 2.5px status accent trim */}
      <div
        className="pointer-events-none absolute inset-x-0 top-0 h-[2.5px]"
        style={{
          background: `linear-gradient(90deg, transparent 0%, ${accentColor} 50%, transparent 100%)`,
        }}
      />

      <div className="relative space-y-4.5">
        {/* Header */}
        <div className="flex items-start gap-3.5">
          <div
            className="flex h-[46px] w-[46px] shrink-0 items-center justify-center rounded-[13px] border p-[2px]"
            style={{
              background: toneSoftBgVar(accentTone),
              borderColor: toneBorderVar(accentTone),
              color: accentColor,
            }}
          >
            <div
              className="flex h-full w-full items-center justify-center rounded-[10.5px] border"
              style={{ borderColor: toneBorderVar(accentTone) }}
            >
              {passedAndLaunching ? (
                <ShieldCheck className="h-[21px] w-[21px]" />
              ) : (
                <ShieldAlert className="h-[21px] w-[21px]" />
              )}
            </div>
          </div>

          <div className="min-w-0 flex-1 space-y-1.5">
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="text-[20px] font-bold" style={{ color: "var(--ink-primary)" }}>
                {passedAndLaunching ? "安全校验已通过" : meta.headline}
              </h2>
              <ShieldTitleBadge
                text={passedAndLaunching ? "正在启动" : meta.badgeText}
                tone={accentTone}
              />
            </div>
            <p className="text-[13px] leading-relaxed" style={{ color: "var(--label-color)" }}>
              {passedAndLaunching
                ? "出口 IP 与纯净度已符合安全标准，正在安全拉起 Claude 桌面版…"
                : meta.subtitle}
            </p>
          </div>

          <ShieldCloseButton
            size={28}
            disabled={passedAndLaunching}
            ariaLabel="关闭并取消启动"
            onClick={handleCancel}
          />
        </div>

        {/* Equal-Height Diagnostic Cards */}
        <div
          className={`grid items-stretch gap-3.5 ${ctx.purity ? "grid-cols-1 md:grid-cols-2" : "grid-cols-1"}`}
        >
          {/* Left Card: Tabular Channel Ledger */}
          <div
            className="flex h-full flex-col gap-3 rounded-[14px] border p-4"
            style={{
              background: "var(--card-surface)",
              borderColor: "var(--card-border)",
              boxShadow: "var(--card-shadow)",
            }}
          >
            <div className="flex items-center justify-between gap-2">
              <span
                className="inline-flex min-w-0 items-center gap-1.5 text-[13px] font-semibold"
                style={{ color: "var(--ink-primary)" }}
              >
                <ArrowLeftRight
                  className="h-3.5 w-3.5 shrink-0"
                  style={{ color: anomalyCount > 0 ? accentColor : "var(--safe-green)" }}
                />
                <span className="truncate">
                  {ctx.ipChangedFromLast ? "出口 IP 变化记录" : "出口通道核对"}
                </span>
              </span>

              <div className="flex shrink-0 items-center gap-1.5">
                {ctx.claudeLoc && (
                  <span
                    className="font-mono-num rounded-full px-2 py-0.5 text-[11px] font-semibold"
                    style={{
                      background: "var(--recessed-tray)",
                      color: "var(--subtle-label)",
                    }}
                  >
                    {ctx.claudeLoc}
                  </span>
                )}
                <span
                  className="rounded-full border px-2 py-0.5 text-[11px] font-semibold whitespace-nowrap"
                  style={{
                    color: toneColorVar(summaryTone),
                    background: toneSoftBgVar(summaryTone),
                    borderColor: toneBorderVar(summaryTone),
                  }}
                >
                  {anomalyCount > 0 ? `${anomalyCount} 项异常` : "通道一致"}
                </span>
              </div>
            </div>

            {ctx.ipChangedFromLast && ctx.lastLaunchIP && (
              <div
                className="space-y-1.5 rounded-[11px] border px-3 py-2.5"
                style={{
                  background: toneSoftBgVar(accentTone),
                  borderColor: toneBorderVar(accentTone),
                }}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[11.5px] font-medium" style={{ color: "var(--subtle-label)" }}>
                    上次安全启动
                  </span>
                  <span
                    className="font-mono-num selectable text-[12.5px] font-semibold whitespace-nowrap"
                    style={{ color: "var(--ink-primary)" }}
                  >
                    {ctx.lastLaunchIP}
                  </span>
                </div>
                <div className="flex items-center gap-1.5">
                  <div className="h-px flex-1" style={{ background: "var(--divider-color)" }} />
                  <ArrowDown className="h-3 w-3 shrink-0" style={{ color: accentColor }} />
                  <div className="h-px flex-1" style={{ background: "var(--divider-color)" }} />
                </div>
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[11.5px] font-semibold" style={{ color: accentColor }}>
                    当前实际出口
                  </span>
                  <span
                    className="font-mono-num selectable text-[12.5px] font-bold whitespace-nowrap"
                    style={{ color: accentColor }}
                  >
                    {ctx.currentIP}
                  </span>
                </div>
              </div>
            )}

            {/* Full-Width 3-Row Tabular Channel Ledger */}
            <div
              className="overflow-hidden rounded-[12px] border"
              style={{
                background: "var(--recessed-tray)",
                borderColor: "var(--card-border)",
              }}
            >
              {channels.map((ch, idx) => (
                <div
                  key={ch.id}
                  data-channel={ch.id}
                  data-anomaly={ch.highlightAnomaly ? "true" : "false"}
                  className="flex items-stretch"
                  style={{
                    borderTop: idx > 0 ? "1px solid var(--divider-color)" : undefined,
                    background: ch.highlightAnomaly ? "var(--danger-red-soft)" : "transparent",
                  }}
                >
                  <div
                    className="w-[3px] shrink-0"
                    style={{
                      background: ch.highlightAnomaly ? "var(--danger-red)" : "transparent",
                    }}
                  />
                  <div className="min-w-0 flex-1 px-3 py-2.5">
                    <div className="flex items-center justify-between gap-2">
                      <span
                        className="text-[11.5px]"
                        style={{
                          fontWeight: ch.highlightAnomaly ? 600 : 500,
                          color: ch.highlightAnomaly
                            ? "var(--ink-primary)"
                            : "var(--label-color)",
                        }}
                      >
                        {ch.label}
                      </span>
                      <span
                        className="inline-flex shrink-0 items-center gap-1 rounded-full border px-2 py-0.5 text-[11px] font-semibold leading-none whitespace-nowrap"
                        style={{
                          color:
                            ch.tone === "neutral"
                              ? "var(--subtle-label)"
                              : toneColorVar(ch.tone),
                          background:
                            ch.tone === "neutral"
                              ? "var(--card-surface)"
                              : toneSoftBgVar(ch.tone),
                          borderColor:
                            ch.tone === "neutral"
                              ? "var(--card-border)"
                              : toneBorderVar(ch.tone),
                        }}
                      >
                        {ch.tone !== "neutral" && (
                          <span
                            className="h-1.5 w-1.5 rounded-full"
                            style={{ background: toneColorVar(ch.tone) }}
                          />
                        )}
                        {ch.badge}
                      </span>
                    </div>
                    <div
                      className="font-mono-num selectable mt-1 text-[13.5px] whitespace-nowrap"
                      style={{
                        fontWeight: ch.highlightAnomaly ? 700 : 600,
                        color: ch.highlightAnomaly ? "var(--danger-red)" : "var(--ink-primary)",
                      }}
                    >
                      {ch.ip}
                    </div>
                  </div>
                </div>
              ))}
            </div>

            {!ctx.ipChangedFromLast && (
              <div className="mt-auto flex items-start gap-1.5 pt-0.5 text-[11.5px] leading-snug">
                {anomalyCount > 0 ? (
                  <RefreshCw
                    className="mt-0.5 h-3 w-3 shrink-0"
                    style={{ color: "var(--subtle-label)" }}
                  />
                ) : (
                  <CheckCircle2
                    className="mt-0.5 h-3 w-3 shrink-0"
                    style={{ color: "var(--safe-green)" }}
                  />
                )}
                <span style={{ color: "var(--subtle-label)" }}>
                  {anomalyCount > 0
                    ? "切回已绑定节点并确认全局路由一致后，点击重新检测"
                    : ctx.purity
                      ? "三项出口通道校验一致，本次拦截源于 IP 纯净度评估"
                      : "出口已发生变更，点击重新检测以完成纯净度与安全评估"}
                </span>
              </div>
            )}
          </div>

          {ctx.purity && renderPurityCard(ctx.purity)}
        </div>

        <div className="h-px" style={{ background: "var(--divider-color)" }} />

        {/* Footer Actions */}
        <div className="flex flex-wrap items-center gap-2.5">
          <ShieldSecondaryButton title="取消" disabled={passedAndLaunching} onClick={handleCancel} />
          <div className="ml-auto flex items-center gap-2">
            <ShieldGhostButton
              title="忽略风险强制启动"
              icon={<AlertTriangle className="h-3.5 w-3.5" />}
              tone={meta.isCritical ? "danger" : "warn"}
              disabled={isRechecking || passedAndLaunching}
              onClick={handleForceLaunch}
            />
            {canAdoptExit && (
              <ShieldSecondaryButton
                title="采用新出口并启动"
                icon={<ShieldCheck className="h-3.5 w-3.5" />}
                disabled={isRechecking || passedAndLaunching}
                onClick={() => void handleAdoptAndLaunch()}
              />
            )}
            <ShieldPrimaryButton
              title={isRechecking ? "正在检测…" : "重新检测并启动"}
              icon={<RefreshCw className="h-3.5 w-3.5" />}
              isLoading={isRechecking}
              disabled={passedAndLaunching}
              onClick={() => void handleRecheck()}
            />
          </div>
        </div>
      </div>
    </div>
  );
}
