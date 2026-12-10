import { useEffect, useState } from "react";
import { BookOpen } from "lucide-react";
import {
  ShieldCard,
  ShieldChip,
  ShieldCloseButton,
  ShieldGhostButton,
  ShieldPrimaryButton,
  ShieldSecondaryButton,
  ShieldSwitch,
} from "@/components/ui/ShieldPrimitives";
import { useShield } from "@/state/useShield";
import { usageFindingId } from "@/state/useUsageGuard";

function outputText(tokens: number | null | undefined) {
  if (tokens == null) return "统计中";
  if (tokens < 1000) return "< 1 千 token";
  if (tokens < 10_000) return `${tokens} token`;
  return `${(tokens / 10_000).toFixed(tokens < 100_000 ? 1 : 0)} 万 token`;
}

const USAGE_ADVICE_ITEMS = [
  {
    title: "避免用订阅账号做自动化编排",
    detail: "用第三方 Agent 框架或脚本在后台高并发调用订阅 OAuth 容易触发异常使用检测；自动化脚本建议使用独立 API Key。",
  },
  {
    title: "保持单一稳定住宅出口",
    detail: "短时间内频繁跨国切 IP、或与多账号共用同一出口 IP 会显著提高账号关联风险，建议为每个账号配置独立身份空间。",
  },
  {
    title: "减少同时运行的会话并发数",
    detail: "同时开启过多 Claude Code 终端或短时海量输出可能触发频率预警，必要时开启严格模式拦截后台代跑。",
  },
  {
    title: "使用 Aegis 隔离浏览器登录",
    detail: "将 Claude 登录态、时区、语言与系统浏览器物理隔离，避免本地端口探测和第三方 Cookie 关联。",
  },
];

function UsageAdviceDialog({ onClose }: { onClose: () => void }) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="安全使用避坑建议"
      className="fixed inset-0 flex items-center justify-center p-6"
      style={{ zIndex: "var(--z-modal)", background: "var(--backdrop-scrim)" }}
      onClick={onClose}
    >
      <div
        className="animate-condense-in w-full max-w-[540px] space-y-4 rounded-[20px] border p-5.5"
        style={{
          background: "var(--card-surface)",
          borderColor: "var(--card-border)",
          boxShadow: "var(--modal-shadow)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <span
              className="flex h-8.5 w-8.5 items-center justify-center rounded-[9px]"
              style={{ background: "var(--recessed-tray)", color: "var(--titanium-accent)" }}
            >
              <BookOpen className="h-4 w-4" />
            </span>
            <div>
              <h2 className="text-[16px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                安全使用避坑建议
              </h2>
              <p className="text-[12px]" style={{ color: "var(--label-color)" }}>
                仅作本地网络与使用习惯参考，无法替代平台合规要求
              </p>
            </div>
          </div>
          <ShieldCloseButton onClick={onClose} ariaLabel="关闭避坑建议" />
        </div>
        <div className="space-y-2.5">
          {USAGE_ADVICE_ITEMS.map((item) => (
            <div
              key={item.title}
              className="rounded-[12px] border px-3.5 py-2.5"
              style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
            >
              <div className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                {item.title}
              </div>
              <p className="mt-1 text-[12px] leading-relaxed" style={{ color: "var(--label-color)" }}>
                {item.detail}
              </p>
            </div>
          ))}
        </div>
        <div className="flex justify-end">
          <ShieldPrimaryButton title="知道了" height={34} onClick={onClose} />
        </div>
      </div>
    </div>
  );
}

export function UsageGuardSettingsCard() {
  const { usageReport, isUsageStrict, usageStrictPending, setUsageStrict } = useShield();
  const [adviceOpen, setAdviceOpen] = useState(false);
  const flagged = Boolean(usageReport?.findings.length);
  return (
    <>
      <ShieldCard padding="p-5">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <h2 className="font-semibold">用法守则</h2>
            <ShieldChip
              tone={!usageReport ? "neutral" : flagged ? "warn" : "good"}
              text={!usageReport ? "检测中" : flagged ? "需要注意" : isUsageStrict ? "严格拦截" : "守护中"}
            />
          </div>
          <ShieldGhostButton
            title="避坑建议"
            icon={<BookOpen className="h-3.5 w-3.5" />}
            onClick={() => setAdviceOpen(true)}
          />
        </div>
        <p className="mt-1 text-xs text-[var(--label-color)]">发现其他程序或 AI 在后台用订阅账号调用 Claude 时提醒你</p>
        <dl className="my-3 grid grid-cols-2 rounded-lg bg-[var(--recessed-tray)] p-3 text-center text-xs">
          <div><dt>最近一小时输出</dt><dd className="font-semibold">{outputText(usageReport?.hourly_output_tokens)}</dd></div>
          <div><dt>正在运行的会话</dt><dd className="font-semibold">{usageReport ? `${usageReport.concurrent_sessions} 个` : "统计中"}</dd></div>
        </dl>
        <div className="flex items-center justify-between gap-3">
          <div><strong>严格模式</strong><p className="text-xs text-[var(--label-color)]">直接拦截 AI 代跑，不只提醒；设置了 API Key 的调用照常放行</p></div>
          <ShieldSwitch ariaLabel="严格模式" checked={isUsageStrict} disabled={usageStrictPending !== null} onChange={() => void setUsageStrict(!isUsageStrict)} />
        </div>
        <p className="mt-3 text-xs text-[var(--subtle-label)]">这些规则只能避开明显的高风险用法，无法保证账号不被封禁。</p>
      </ShieldCard>
      {adviceOpen && <UsageAdviceDialog onClose={() => setAdviceOpen(false)} />}
    </>
  );
}

export function UsageGuardAlertCard() {
  const shield = useShield();
  const [first] = shield.visibleUsageFindings;
  if (!first) return null;
  const orchestrated = first.kind === "orchestrated";
  return (
    <ShieldCard padding="p-3" tintBorder="var(--amber-banner-border)">
      <div className="flex items-center justify-between gap-2"><strong>{first.title}</strong>
        {shield.visibleUsageFindings.length > 1 && <ShieldChip text={`共 ${shield.visibleUsageFindings.length} 项`} tone="warn" />}
      </div>
      <p className="my-2 text-xs text-[var(--label-color)]">{first.detail}</p>
      <div className="flex gap-2">
        {orchestrated && <ShieldSecondaryButton title="结束这个调用" tone="warn" isLoading={shield.usageBlockingIds.has(usageFindingId(first))}
          onClick={() => void shield.blockAIDrivenClaude(first)} />}
        <ShieldGhostButton title={orchestrated ? "这次忽略" : "知道了"} onClick={() => shield.dismissUsageFinding(first)} />
      </div>
    </ShieldCard>
  );
}
