import { useState } from "react";
import { AlertTriangle, ArrowUpRight, CheckCircle2, ChevronDown, ChevronRight, Monitor, PlayCircle } from "lucide-react";
import { cityFromTimezone } from "@/types/helpers";
import { AegisEmblem } from "@/components/ui/AegisEmblem";
import {
  ShieldAnnouncementBanner,
  ShieldPrimaryButton,
  ShieldStatusLine,
} from "@/components/ui/ShieldPrimitives";

export function DeploymentCompletionView({
  title,
  subtitle,
  expectedIP,
  proxyPort,
  targetTZ,
  actions,
  firewallActive,
  firewallRuleCount,
  firewallMessage,
  desktopInstalled = true,
  onOpenAegis,
  onLaunchClaude,
  onPrimaryFinish,
  primaryFinishTitle = "进入控制台",
}: {
  title: string;
  subtitle: string;
  expectedIP: string;
  proxyPort: number;
  targetTZ: string;
  actions: string[];
  firewallActive: boolean;
  firewallRuleCount: number;
  firewallMessage: string | null;
  desktopInstalled?: boolean;
  onOpenAegis: () => void;
  onLaunchClaude: () => void;
  onPrimaryFinish: () => void;
  primaryFinishTitle?: string;
}) {
  const [showDetails, setShowDetails] = useState(false);
  const city = cityFromTimezone(targetTZ);

  return (
    <div className="animate-condense-in space-y-5">
      <div
        className="relative overflow-hidden rounded-[22px] border p-7"
        style={{
          background: "var(--card-surface)",
          borderColor: "var(--safe-green-border)",
          boxShadow: "var(--card-shadow-elevated)",
        }}
      >
        <div
          className="pointer-events-none absolute inset-x-0 top-0 h-44"
          style={{ background: "var(--glow-safe)" }}
        />

        <div className="relative flex flex-col items-center gap-5 text-center">
          <div className="flex flex-col items-center gap-2.5">
            <div className="relative pt-1">
              <AegisEmblem size={60} />
              <span
                className="absolute -right-1.5 bottom-0 flex h-6 w-6 items-center justify-center rounded-full"
                style={{ background: "var(--card-surface)" }}
              >
                <CheckCircle2 className="h-5 w-5" style={{ color: "var(--safe-green)" }} />
              </span>
            </div>
            <h2 className="text-[24px] font-bold" style={{ color: "var(--ink-primary)" }}>
              {title}
            </h2>
            <p className="max-w-[520px] text-[14px]" style={{ color: "var(--label-color)" }}>
              {subtitle}
            </p>
          </div>

          <div
            className="grid w-full grid-cols-3 divide-x rounded-[13px] border text-left"
            style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
          >
            {[
              { label: "已绑定出口", value: expectedIP, mono: true },
              { label: "代理端口", value: `:${proxyPort}`, mono: true },
              { label: "固定身份", value: `${city} · en-US`, mono: false },
            ].map((cell) => (
              <div key={cell.label} className="px-4 py-3" style={{ borderColor: "var(--divider-color)" }}>
                <div className="text-[11.5px] font-medium" style={{ color: "var(--subtle-label)" }}>
                  {cell.label}
                </div>
                <div
                  className={`mt-0.5 truncate text-[13.5px] font-semibold ${cell.mono ? "font-mono-num" : ""}`}
                  style={{ color: "var(--ink-primary)" }}
                >
                  {cell.value}
                </div>
              </div>
            ))}
          </div>

          <div
            className="flex flex-wrap items-center justify-center gap-4 rounded-full border px-5 py-2.5"
            style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
          >
            <ShieldStatusLine tone="good" text="断线自动保护" />
            <ShieldStatusLine tone="good" text="Aegis 浏览器就绪" />
            <ShieldStatusLine
              tone={firewallActive ? "good" : "warn"}
              text={
                firewallActive
                  ? `WFP 防火墙已生效${firewallRuleCount > 0 ? `（${firewallRuleCount} 条）` : ""}`
                  : "WFP 系统级防泄露待开启"
              }
            />
          </div>

          {!firewallActive && firewallMessage && (
            <div className="w-full text-left">
              <ShieldAnnouncementBanner
                icon={<AlertTriangle className="h-4 w-4" />}
                title="WFP 系统级防泄露未激活"
                detail={firewallMessage}
                tone="warn"
              />
            </div>
          )}

          <div className={`grid w-full gap-3.5 ${desktopInstalled ? "grid-cols-1 sm:grid-cols-2" : "grid-cols-1"}`}>
            <button
              type="button"
              onClick={onOpenAegis}
              className="shield-interactive-card flex cursor-pointer items-center gap-3.5 rounded-[15px] border p-4 text-left"
              style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
            >
              <AegisEmblem size={38} />
              <div className="min-w-0 flex-1">
                <div className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                  打开 Aegis 浏览器
                </div>
                <div className="truncate text-[12px]" style={{ color: "var(--label-color)" }}>
                  独立身份访问 claude.ai，零串号风险
                </div>
              </div>
              <ArrowUpRight className="h-4 w-4 shrink-0" style={{ color: "var(--subtle-label)" }} />
            </button>

            {desktopInstalled && (
              <button
                type="button"
                onClick={onLaunchClaude}
                className="shield-interactive-card flex cursor-pointer items-center gap-3.5 rounded-[15px] border p-4 text-left"
                style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
              >
                <span
                  className="flex h-10 w-10 shrink-0 items-center justify-center rounded-[11px] border"
                  style={{ background: "var(--card-surface)", borderColor: "var(--card-border)", color: "var(--safe-green)" }}
                >
                  <PlayCircle className="h-5 w-5" />
                </span>
                <div className="min-w-0 flex-1">
                  <div className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                    安全启动 Claude 桌面版
                  </div>
                  <div className="truncate text-[12px]" style={{ color: "var(--label-color)" }}>
                    自动绑定代理、锁定英文与异常拦截
                  </div>
                </div>
                <ArrowUpRight className="h-4 w-4 shrink-0" style={{ color: "var(--subtle-label)" }} />
              </button>
            )}
          </div>

          {actions.length > 0 && (
            <div className="w-full text-left">
              <button
                type="button"
                onClick={() => setShowDetails((v) => !v)}
                className="inline-flex cursor-pointer items-center gap-1.5 text-[12px] font-semibold"
                style={{ color: "var(--subtle-label)" }}
              >
                {showDetails ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronRight className="h-3.5 w-3.5" />}
                查看全部 {actions.length} 项生效明细
              </button>
              {showDetails && (
                <div
                  className="mt-2.5 space-y-2 rounded-[12px] p-3.5 text-[12px]"
                  style={{ background: "var(--recessed-tray)", color: "var(--label-color)" }}
                >
                  {actions.map((item) => (
                    <div key={item} className="flex items-start gap-2">
                      <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0" style={{ color: "var(--safe-green)" }} />
                      <span>{item}</span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>
      </div>

      <div className="flex justify-end">
        <ShieldPrimaryButton
          title={primaryFinishTitle}
          icon={<Monitor className="h-3.5 w-3.5" />}
          onClick={onPrimaryFinish}
        />
      </div>
    </div>
  );
}
