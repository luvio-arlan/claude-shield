import { ShieldCard, ShieldChip, ShieldGhostButton, ShieldSecondaryButton, ShieldSwitch } from "@/components/ui/ShieldPrimitives";
import { useShield } from "@/state/useShield";
import { usageFindingId } from "@/state/useUsageGuard";

function outputText(tokens: number | null | undefined) {
  if (tokens == null) return "统计中";
  if (tokens < 1000) return "< 1 千 token";
  if (tokens < 10_000) return `${tokens} token`;
  return `${(tokens / 10_000).toFixed(tokens < 100_000 ? 1 : 0)} 万 token`;
}

export function UsageGuardSettingsCard() {
  const { usageReport, isUsageStrict, usageStrictPending, setUsageStrict } = useShield();
  const flagged = Boolean(usageReport?.findings.length);
  return (
    <ShieldCard padding="p-5">
      <div className="flex items-center gap-2">
        <h2 className="font-semibold">用法守则</h2>
        <ShieldChip tone={!usageReport ? "neutral" : flagged ? "warn" : "good"}
          text={!usageReport ? "检测中" : flagged ? "需要注意" : isUsageStrict ? "严格拦截" : "守护中"} />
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
