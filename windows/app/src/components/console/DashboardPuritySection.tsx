import { useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Home,
  SearchCheck,
  Server,
  Smartphone,
  XOctagon,
} from "lucide-react";
import { useShield } from "@/state/useShield";
import { FRAUD_SOURCE_WEIGHTS, type ShieldTone } from "@/types/core";
import { flagAndPlace, getDnsAuditStatus, getDnsDashboardLabel, getDnsTone, isTimezoneVerified, needsPurityRecoveryRefresh, riskLevelForScore } from "@/types/helpers";
import { ShieldBarListCard } from "@/components/ui/DataCards";
import {
  ShieldAnnouncementBanner,
  ShieldCard,
  ShieldChip,
  ShieldEmptyState,
  ShieldPrimaryButton,
  ShieldSecondaryButton,
  ShieldSegmentedControl,
  ShieldSkeleton,
} from "@/components/ui/ShieldPrimitives";
import { ShieldRiskBadge, ShieldScoreRing } from "@/components/ui/RiskScaleViews";
import { toneColorVar, toneSoftBgVar } from "@/components/ui/toneStyles";

type FactorFilter = "all" | "warn" | "good";

export function DashboardPuritySection({
  onOpenPhoneCheck,
}: {
  onOpenPhoneCheck: () => void;
}) {
  const shield = useShield();
  const [filter, setFilter] = useState<FactorFilter>("all");
  const recoveredKeyRef = useRef<string | null>(null);
  const p = shield.purity;

  useEffect(() => {
    if (!p || shield.isAuditing) return;
    if (!needsPurityRecoveryRefresh(p, shield.snapshot)) return;
    const key = `${p.exit_ip}|${shield.snapshot.proxy.ip}|${p.purity_score}`;
    if (recoveredKeyRef.current === key) return;
    recoveredKeyRef.current = key;
    void shield.refreshPurity(true);
  }, [p, shield]);

  if (!p) {
    if (!shield.isAuditing) {
      return (
        <ShieldCard padding="p-6">
          <ShieldEmptyState
            icon={<SearchCheck className="h-5 w-5" />}
            title="尚未生成出口体检报告"
            detail="点击下方按钮立即检测当前出口 IP 纯净度、DNS 通道与多源风控评分。"
            actionTitle="立即开始体检"
            onAction={() => void shield.refreshPurity(false)}
          />
        </ShieldCard>
      );
    }
    return (
      <div className="space-y-4">
        <ShieldCard>
          <div className="flex items-center gap-5">
            <ShieldSkeleton height={82} width={82} rounded={41} />
            <div className="flex-1 space-y-2.5">
              <ShieldSkeleton height={18} width="45%" />
              <ShieldSkeleton height={14} width="70%" />
              <ShieldSkeleton height={12} width="55%" />
            </div>
          </div>
        </ShieldCard>
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
          {[0, 1, 2, 3].map((idx) => (
            <ShieldCard key={idx} padding="p-4">
              <div className="space-y-2">
                <ShieldSkeleton height={12} width="50%" />
                <ShieldSkeleton height={18} width="70%" />
              </div>
            </ShieldCard>
          ))}
        </div>
      </div>
    );
  }

  const level = riskLevelForScore(p.purity_score, p.risk_headline);
  const dnsStatus = getDnsAuditStatus(p);
  const tzVerified = isTimezoneVerified(p);

  const fraudReturned = [p.scamalytics_score, p.proxycheck_risk, p.ipquery_risk, p.ippure_fraud_score].filter(
    (s) => s !== null,
  ).length;

  const fraudEntries = FRAUD_SOURCE_WEIGHTS.map((w) => {
    let score: number | null = null;
    if (w.id === "scamalytics") score = p.scamalytics_score;
    else if (w.id === "proxycheck") score = p.proxycheck_risk;
    else if (w.id === "ipquery") score = p.ipquery_risk;
    else if (w.id === "ippure") score = p.ippure_fraud_score;
    return {
      id: w.id,
      name: w.name,
      weightLabel: w.weightLabel,
      score,
    };
  });

  const warnCount = p.factors.filter((f) => f.severity !== "good").length;
  const passCount = p.factors.filter((f) => f.severity === "good").length;
  const filteredFactors = p.factors.filter((f) => {
    if (filter === "warn") return f.severity !== "good";
    if (filter === "good") return f.severity === "good";
    return true;
  });

  const leakTiles: Array<{ title: string; value: string; tone: ShieldTone }> = [
    {
      title: "Claude 连通",
      value: p.claude_edge_match ? (p.claude_colo ?? "一致") : "异常",
      tone: p.claude_edge_match ? "good" : "danger",
    },
    {
      title: "DNS 通道",
      value: getDnsDashboardLabel(dnsStatus),
      tone: getDnsTone(dnsStatus),
    },
    {
      title: "IPv6 隔离",
      value: p.ipv6_leak ? "检测到泄露" : "已封闭",
      tone: p.ipv6_leak ? "danger" : "good",
    },
    {
      title: "时区对齐",
      value: p.ip_timezone === null ? "待确认" : tzVerified ? "一致" : "存在偏移",
      tone: p.ip_timezone === null ? "warn" : tzVerified ? "good" : "warn",
    },
  ];

  const isStaleExit = Boolean(
    shield.snapshot.expected_ip &&
      shield.snapshot.expected_ip !== "检测中..." &&
      shield.snapshot.expected_ip !== "未配置" &&
      p.exit_ip !== shield.snapshot.expected_ip,
  );

  return (
    <div className="space-y-4">
      {isStaleExit && (
        <ShieldAnnouncementBanner
          icon={<AlertTriangle className="h-4 w-4" />}
          title={`当前展示旧出口 ${p.exit_ip} 的历史体检记录`}
          detail="空间或出口已切换，点击「重新体检」即可刷新当前出口数据"
          tone="warn"
          actionTitle="重新体检"
          isBusy={shield.isAuditing}
          onAction={() => void shield.refreshPurity(false)}
        />
      )}
      {/* Hero Risk Card */}
      <ShieldCard padding="p-5.5">
        <div className="flex flex-wrap items-center gap-5">
          <ShieldScoreRing score={p.purity_score} level={level} size={96} />

          <div className="min-w-0 flex-1 space-y-2">
            <ShieldRiskBadge level={level} />
            <p className="text-[15px] font-semibold leading-snug" style={{ color: "var(--ink-primary)" }}>
              {p.risk_headline && p.risk_headline.length > 0 ? p.risk_headline : p.verdict}
            </p>
            <div className="flex flex-wrap items-center gap-1.5">
              {p.is_residential ? (
                <ShieldChip text="家庭宽带" icon={<Home className="h-3 w-3" />} tone="good" bold />
              ) : p.is_hosting ? (
                <ShieldChip text="机房 IP" icon={<Server className="h-3 w-3" />} tone="warn" />
              ) : null}
              {p.ip_type && p.ip_type !== "离线" && <ShieldChip text={p.ip_type} tone="neutral" />}
              <ShieldChip text={flagAndPlace(p)} tone={p.region_supported ? "neutral" : "danger"} />
            </div>
            <div className="font-mono-num selectable truncate text-[12px]" style={{ color: "var(--subtle-label)" }}>
              {[p.exit_ip, p.asn, p.isp].filter((x) => x && x !== "-").join("  ·  ")}
            </div>
          </div>

          <div className="flex w-[150px] shrink-0 flex-col gap-2">
            <ShieldPrimaryButton
              title={shield.isAuditing ? "体检中…" : "重新体检"}
              icon={<SearchCheck className="h-3.5 w-3.5" />}
              isLoading={shield.isAuditing}
              fullWidth
              onClick={() => void shield.refreshPurity(false)}
            />
            <ShieldSecondaryButton
              title="给手机体检"
              icon={<Smartphone className="h-3.5 w-3.5" />}
              fullWidth
              titleAttr="在手机上扫码，检查手机出口是否与电脑一致、有没有泄露"
              onClick={onOpenPhoneCheck}
            />
          </div>
        </div>
      </ShieldCard>

      {/* 4-Tile Leak Matrix */}
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        {leakTiles.map((tile) => {
          const color = toneColorVar(tile.tone);
          const Icon = tile.tone === "good" ? CheckCircle2 : tile.tone === "warn" ? AlertTriangle : XOctagon;
          return (
            <div
              key={tile.title}
              className="rounded-[14px] border px-4 py-3.5"
              style={{
                background: "var(--card-surface)",
                borderColor: "var(--card-border)",
                boxShadow: "var(--card-shadow)",
              }}
            >
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-medium" style={{ color: "var(--label-color)" }}>
                  {tile.title}
                </span>
                <Icon className="h-3.5 w-3.5" style={{ color }} />
              </div>
              <div className="font-mono-num mt-1.5 truncate text-[13.5px] font-semibold" style={{ color }}>
                {tile.value}
              </div>
            </div>
          );
        })}
      </div>

      {/* Multi-Source Fraud Engine Breakdown (exact weights from purity_intel.rs) */}
      <ShieldBarListCard
        title="风控评分明细"
        subtitle={
          p.combined_fraud_score !== null
            ? `综合评分 ${p.combined_fraud_score} / 100 · ${fraudReturned}/4 家已返回`
            : "风控数据源暂未返回"
        }
        entries={fraudEntries}
      />

      {/* Filterable Factors Ledger */}
      <div className="space-y-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="text-[13px] font-semibold" style={{ color: "var(--label-color)" }}>
            检测项明细
          </span>
          <ShieldSegmentedControl<FactorFilter>
            items={[
              { id: "all", title: "全部", badge: String(p.factors.length) },
              {
                id: "warn",
                title: "需关注",
                badge: String(warnCount),
                badgeColor: warnCount > 0 ? "var(--warn-amber)" : "var(--subtle-label)",
              },
              { id: "good", title: "已通过", badge: String(passCount), badgeColor: "var(--safe-green)" },
            ]}
            value={filter}
            onChange={setFilter}
            height={28}
          />
        </div>

        {filteredFactors.length === 0 ? (
          <ShieldCard padding="p-5">
            <ShieldEmptyState
              icon={filter === "good" ? <AlertTriangle className="h-5 w-5" /> : <CheckCircle2 className="h-5 w-5" />}
              title={filter === "good" ? "还没有通过的检测项" : "当前筛选下没有异常项"}
              detail={filter === "good" ? "请先处理「需关注」里的问题，再重新体检。" : "所有已检测指标均符合安全预期。"}
            />
          </ShieldCard>
        ) : (
          <ShieldCard padding="p-0">
            <div className="divide-y" style={{ borderColor: "var(--divider-color)" }}>
              {filteredFactors.map((f, idx) => {
                const fTone: ShieldTone = f.severity === "good" ? "good" : f.severity === "warn" ? "warn" : "danger";
                const color = toneColorVar(fTone);
                const Icon = fTone === "good" ? CheckCircle2 : fTone === "warn" ? AlertTriangle : XOctagon;
                return (
                  <div key={`${f.title}-${idx}`} className="flex items-start gap-3 px-4 py-3">
                    <Icon className="mt-0.5 h-4 w-4 shrink-0" style={{ color }} />
                    <div className="min-w-0 flex-1">
                      <div className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                        {f.title}
                      </div>
                      <div className="mt-0.5 text-[12px] leading-relaxed" style={{ color: "var(--label-color)" }}>
                        {f.detail}
                      </div>
                    </div>
                    {f.penalty < 0 ? (
                      <span
                        className="font-mono-num rounded-full px-2.5 py-0.5 text-[12px] font-semibold"
                        style={{ color, background: toneSoftBgVar(fTone) }}
                      >
                        {f.penalty}
                      </span>
                    ) : (
                      <span
                        className="rounded-full px-2.5 py-0.5 text-[12px] font-semibold"
                        style={{ color: "var(--safe-green)", background: "var(--safe-green-soft)" }}
                      >
                        通过
                      </span>
                    )}
                  </div>
                );
              })}
            </div>
          </ShieldCard>
        )}
      </div>
    </div>
  );
}
