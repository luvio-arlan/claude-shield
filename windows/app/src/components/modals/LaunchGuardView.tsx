import { useState } from "react";
import {
  AlertTriangle,
  ArrowDown,
  ArrowLeftRight,
  CheckCircle2,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  XOctagon,
} from "lucide-react";
import { getShieldBridge } from "@/bridge/tauri";
import {
  SAFE_PURITY_THRESHOLD,
  launchGuardMeta,
  purityTone,
  type LaunchGuardContext,
  type PurityReport,
  type ShieldTone,
} from "@/types/core";
import {
  ShieldChip,
  ShieldCloseButton,
  ShieldGhostButton,
  ShieldPrimaryButton,
  ShieldSecondaryButton,
} from "@/components/ui/ShieldPrimitives";
import { toneBorderVar, toneColorVar, toneSoftBgVar } from "@/components/ui/toneStyles";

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

  const meta = launchGuardMeta(ctx);
  const accentTone: ShieldTone = passedAndLaunching ? "good" : meta.isCritical ? "danger" : "warn";
  const accentColor = toneColorVar(accentTone);

  const handleRecheck = async () => {
    if (isRechecking || passedAndLaunching) return;
    setIsRechecking(true);
    try {
      const [gate, purity] = await Promise.all([
        bridge.evaluate_gate({ reset_pool: true }),
        bridge.run_purity_audit(),
      ]);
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
        ipChangedFromLast: Boolean(gate.proxy_ip && ctx.lastLaunchIP && gate.proxy_ip !== ctx.lastLaunchIP),
        purityBelowThreshold: below,
        threshold: ctx.threshold || SAFE_PURITY_THRESHOLD,
      };
      setCtx(fresh);
      const freshMeta = launchGuardMeta(fresh);
      if (fresh.gateOK && !fresh.ipChangedFromLast && !fresh.purityBelowThreshold && !freshMeta.isCritical) {
        setPassedAndLaunching(true);
        window.setTimeout(async () => {
          await bridge.launch_desktop({ skip_gate: false, verified_ip: fresh.currentIP });
          onCancel();
        }, 650);
      }
    } finally {
      setIsRechecking(false);
    }
  };

  const renderPurityCard = (p: PurityReport) => {
    const pTone = purityTone(p.purity_score);
    const pc = toneColorVar(pTone);
    const riskFactors = p.factors
      .filter((f) => f.severity !== "good")
      .sort((a, b) => a.penalty - b.penalty)
      .slice(0, 3);

    const size = 58;
    const stroke = 5.5;
    const r = (size - stroke) / 2;
    const circ = 2 * Math.PI * r;
    const offset = circ * (1 - Math.max(0, Math.min(100, p.purity_score)) / 100);

    return (
      <div
        className="flex flex-col gap-3.5 rounded-[14px] border p-4"
        style={{ background: "var(--card-surface)", borderColor: "var(--card-border)" }}
      >
        <div className="flex items-center gap-3.5">
          <div className="relative flex shrink-0 items-center justify-center" style={{ width: size, height: size }}>
            <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`} className="-rotate-90">
              <circle cx={size / 2} cy={size / 2} r={r} fill="none" stroke={pc} strokeOpacity="0.18" strokeWidth={stroke} />
              <circle
                cx={size / 2}
                cy={size / 2}
                r={r}
                fill="none"
                stroke={pc}
                strokeWidth={stroke}
                strokeLinecap="round"
                strokeDasharray={circ}
                strokeDashoffset={offset}
              />
            </svg>
            <div className="absolute inset-0 flex flex-col items-center justify-center leading-none">
              <span className="font-mono-num text-[17px] font-bold" style={{ color: pc }}>
                {p.purity_score}
              </span>
              <span className="text-[10.5px] font-semibold" style={{ color: "var(--subtle-label)" }}>
                {p.grade} 级
              </span>
            </div>
          </div>

          <div className="min-w-0 flex-1 space-y-1">
            <div className="flex items-center gap-1.5">
              <span className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                纯净度评估
              </span>
              <span
                className="font-mono-num rounded-full px-2 py-0.5 text-[11px] font-semibold"
                style={{
                  color: p.purity_score >= ctx.threshold ? "var(--safe-green)" : pc,
                  background: p.purity_score >= ctx.threshold ? "var(--safe-green-soft)" : toneSoftBgVar(pTone),
                }}
              >
                安全线 ≥ {ctx.threshold}
              </span>
            </div>
            <div className="truncate text-[12px] font-medium" style={{ color: "var(--ink-primary)" }}>
              {p.verdict}
            </div>
            <div className="truncate text-[11.5px]" style={{ color: "var(--subtle-label)" }}>
              {p.ip_type} · {p.country_code} · {p.city}
            </div>
          </div>
        </div>

        {riskFactors.length > 0 ? (
          <>
            <div className="h-px" style={{ background: "var(--divider-color)" }} />
            <div className="space-y-2">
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
                      <div className="text-[12px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                        {f.title}
                      </div>
                      <div className="line-clamp-2 text-[11.5px]" style={{ color: "var(--label-color)" }}>
                        {f.detail}
                      </div>
                    </div>
                    {f.penalty < 0 && (
                      <span
                        className="font-mono-num rounded-[5px] px-1.5 py-0.5 text-[11px] font-bold"
                        style={{ color: fc, background: toneSoftBgVar(fTone) }}
                      >
                        {f.penalty}
                      </span>
                    )}
                  </div>
                );
              })}
            </div>
          </>
        ) : (
          <div
            className="flex items-center gap-2 rounded-[10px] p-2.5 text-[12px] font-medium"
            style={{ background: "var(--safe-green-soft)", color: "var(--label-color)" }}
          >
            <CheckCircle2 className="h-4 w-4 shrink-0" style={{ color: "var(--safe-green)" }} />
            <span>
              {ctx.ipChangedFromLast
                ? "IP 纯净度表现良好，本次拦截仅因出口 IP 变动"
                : "IP 纯净度表现良好，本次拦截因出口通道校验未通过"}
            </span>
          </div>
        )}
      </div>
    );
  };

  const expectedValid = Boolean(ctx.expectedIP && ctx.expectedIP !== "未配置" && ctx.expectedIP !== "检测中...");

  return (
    <div
      role="alertdialog"
      aria-modal="true"
      aria-label={passedAndLaunching ? "安全校验已通过" : meta.headline}
      className="animate-condense-in relative w-full max-w-[640px] overflow-hidden rounded-[20px] border p-6"
      style={{
        background: "var(--canvas-bg)",
        borderColor: toneBorderVar(accentTone),
        boxShadow: "var(--modal-shadow)",
      }}
    >
      <div
        className="pointer-events-none absolute inset-x-0 top-0 h-40"
        style={{
          background: passedAndLaunching
            ? "var(--glow-safe)"
            : meta.isCritical
              ? "var(--glow-danger)"
              : "var(--glow-warn)",
        }}
      />

      <div className="relative space-y-4.5">
        {/* Header */}
        <div className="flex items-start gap-3.5">
          <div
            className="flex h-12 w-12 shrink-0 items-center justify-center rounded-[14px] border"
            style={{
              background: toneSoftBgVar(accentTone),
              borderColor: toneBorderVar(accentTone),
              color: accentColor,
            }}
          >
            {passedAndLaunching ? (
              <ShieldCheck className="h-6 w-6" />
            ) : (
              <ShieldAlert className="h-6 w-6" />
            )}
          </div>
          <div className="min-w-0 flex-1 space-y-1.5">
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="text-[20px] font-bold" style={{ color: "var(--ink-primary)" }}>
                {passedAndLaunching ? "安全校验已通过" : meta.headline}
              </h2>
              <ShieldChip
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
            onClick={onCancel}
          />
        </div>

        {/* Comparison Grid */}
        <div className={`grid gap-3.5 ${ctx.purity ? "grid-cols-1 md:grid-cols-2" : "grid-cols-1"}`}>
          <div
            className="space-y-3.5 rounded-[14px] border p-4"
            style={{ background: "var(--card-surface)", borderColor: "var(--card-border)" }}
          >
            <div className="flex items-center justify-between gap-2">
              <span className="inline-flex items-center gap-1.5 text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                <ArrowLeftRight className="h-3.5 w-3.5" style={{ color: accentColor }} />
                {ctx.ipChangedFromLast ? "出口 IP 变化记录" : "出口通道核对"}
              </span>
              {ctx.claudeLoc && (
                <span className="font-mono-num text-[12px]" style={{ color: "var(--subtle-label)" }}>
                  节点 · {ctx.claudeLoc}
                </span>
              )}
            </div>

            {ctx.ipChangedFromLast && ctx.lastLaunchIP ? (
              <div className="space-y-2">
                <div className="rounded-[10px] px-3 py-2.5" style={{ background: "var(--recessed-tray)" }}>
                  <div className="text-[11.5px]" style={{ color: "var(--subtle-label)" }}>
                    上次安全启动 IP
                  </div>
                  <div className="font-mono-num mt-0.5 text-[15px] font-bold" style={{ color: "var(--ink-primary)" }}>
                    {ctx.lastLaunchIP}
                  </div>
                </div>
                <div className="flex justify-center">
                  <ArrowDown className="h-3.5 w-3.5" style={{ color: accentColor }} />
                </div>
                <div
                  className="flex items-center justify-between rounded-[10px] border px-3 py-2.5"
                  style={{ background: toneSoftBgVar(accentTone), borderColor: toneBorderVar(accentTone) }}
                >
                  <div>
                    <div className="text-[11.5px]" style={{ color: "var(--subtle-label)" }}>
                      当前实际出口 IP
                    </div>
                    <div className="font-mono-num mt-0.5 text-[15px] font-bold" style={{ color: accentColor }}>
                      {ctx.currentIP}
                    </div>
                  </div>
                  <AlertTriangle className="h-4 w-4" style={{ color: accentColor }} />
                </div>
              </div>
            ) : (
              <div
                className="flex items-center justify-between rounded-[10px] border px-3 py-2.5"
                style={{
                  background: ctx.gateOK ? "var(--recessed-tray)" : toneSoftBgVar(accentTone),
                  borderColor: ctx.gateOK ? "transparent" : toneBorderVar(accentTone),
                }}
              >
                <div>
                  <div className="text-[11.5px]" style={{ color: "var(--subtle-label)" }}>
                    当前出口 IP
                  </div>
                  <div
                    className="font-mono-num mt-0.5 text-[15px] font-bold"
                    style={{ color: ctx.gateOK ? "var(--safe-green)" : accentColor }}
                  >
                    {ctx.currentIP}
                  </div>
                </div>
                {!ctx.gateOK && <AlertTriangle className="h-4 w-4" style={{ color: accentColor }} />}
              </div>
            )}

            <div className="space-y-1.5">
              <div className="text-[11.5px] font-semibold" style={{ color: "var(--subtle-label)" }}>
                三项通道对比
              </div>
              <div className="grid grid-cols-3 gap-2">
                {[
                  { label: "绑定节点", value: ctx.expectedIP, ok: expectedValid },
                  { label: "代理出口", value: ctx.currentIP, ok: expectedValid && ctx.currentIP === ctx.expectedIP },
                  { label: "全局出口", value: ctx.tunIP, ok: expectedValid && ctx.tunIP === ctx.expectedIP },
                ].map((ch) => {
                  const t: ShieldTone = ch.ok ? "good" : "danger";
                  return (
                    <div
                      key={ch.label}
                      className="rounded-[9px] border px-2 py-2"
                      style={{ background: toneSoftBgVar(t), borderColor: toneBorderVar(t) }}
                    >
                      <div className="flex items-center gap-1 text-[11px] font-semibold" style={{ color: "var(--label-color)" }}>
                        <span className="h-1.5 w-1.5 rounded-full" style={{ background: toneColorVar(t) }} />
                        {ch.label}
                      </div>
                      <div
                        className="font-mono-num mt-1 truncate text-[11px] font-semibold"
                        style={{ color: ch.ok ? "var(--ink-primary)" : "var(--danger-red)" }}
                      >
                        {ch.value}
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          </div>

          {ctx.purity && renderPurityCard(ctx.purity)}
        </div>

        <div className="h-px" style={{ background: "var(--divider-color)" }} />

        {/* Footer Actions */}
        <div className="flex flex-wrap items-center gap-2.5">
          <ShieldSecondaryButton title="取消" disabled={passedAndLaunching} onClick={onCancel} />
          <div className="ml-auto flex items-center gap-2">
            <ShieldGhostButton
              title="忽略风险强制启动"
              icon={<AlertTriangle className="h-3.5 w-3.5" />}
              tone={meta.isCritical ? "danger" : "warn"}
              disabled={isRechecking || passedAndLaunching}
              onClick={onForceLaunch}
            />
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
