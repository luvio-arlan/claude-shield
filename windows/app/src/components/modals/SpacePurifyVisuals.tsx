import {
  AlertTriangle,
  Bookmark,
  CheckCircle2,
  CheckSquare,
  Globe,
  KeyRound,
  Loader2,
  Monitor,
  ShieldCheck,
  Square,
  Terminal,
} from "lucide-react";
import { type EnvSecretWarning, type PurifyCategoryReport, type PurifyExecutionReport } from "@/types/core";
import { formatBytes } from "@/types/helpers";
import { ShieldChip, ShieldSwitch } from "@/components/ui/ShieldPrimitives";
import { ClawdPixelMascot } from "@/components/guardian/ClawdPixelMascot";

export const PURIFY_BLUEPRINT_STEPS = [
  { id: "gate", title: "拉下断流闸门", subtitle: "暂时隔离 Claude 通道，防止后台静默上报" },
  { id: "processes", title: "请出旧会话进程", subtitle: "让桌面版、终端与 Aegis 安稳退场" },
  { id: "desktop", title: "清净桌面端缓存", subtitle: "抹去旧登录态与追踪存储，并重钉英文环境" },
  { id: "cli", title: "剥离终端身份指纹", subtitle: "清除旧凭据与设备标识，守护你的 Skills 与指令" },
  { id: "aegis", title: "换发全新 Aegis 容器", subtitle: "签发全新独立 WebView2 容器编号，旧容器列队销毁" },
  { id: "verify", title: "二次复检取证", subtitle: "重新核验目录、容器与 Windows 凭据管理器，确认零残留" },
] as const;

export function PurifyClarityGauge({ score, grade }: { score: number; grade: string }) {
  const toneColor =
    grade === "clean"
      ? "var(--safe-green)"
      : grade === "light"
        ? "var(--titanium-accent)"
        : grade === "elevated"
          ? "var(--warn-amber)"
          : "var(--danger-red)";
  const gradeTitle =
    grade === "clean"
      ? "澄明无尘"
      : grade === "light"
        ? "轻度痕迹"
        : grade === "elevated"
          ? "建议净尘"
          : "强关联风险";

  const clarity = Math.max(0, Math.min(100, 100 - score));
  const size = 82;
  const stroke = 6.5;
  const r = (size - stroke) / 2;
  const circ = 2 * Math.PI * r;
  const offset = circ * (1 - Math.max(0.06, clarity / 100));

  return (
    <div className="relative flex shrink-0 items-center justify-center" style={{ width: size, height: size }}>
      <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`} className="-rotate-90">
        <circle cx={size / 2} cy={size / 2} r={r} fill="none" stroke="var(--divider-color)" strokeWidth={stroke} />
        <circle
          cx={size / 2}
          cy={size / 2}
          r={r}
          fill="none"
          stroke={toneColor}
          strokeWidth={stroke}
          strokeLinecap="round"
          strokeDasharray={circ}
          strokeDashoffset={offset}
        />
      </svg>
      <div className="absolute inset-0 flex flex-col items-center justify-center leading-tight">
        <span className="font-mono-num text-[20px] font-bold" style={{ color: "var(--ink-primary)" }}>
          {clarity}
        </span>
        <span className="text-[10.5px] font-semibold" style={{ color: toneColor }}>
          {gradeTitle}
        </span>
      </div>
    </div>
  );
}

export function PurifyCategoryGrid({ categories }: { categories: PurifyCategoryReport[] }) {
  return (
    <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
      {categories.map((cat) => {
        const count = cat.tier1_count + cat.tier2_count;
        const toneColor =
          cat.tier1_count > 0
            ? "var(--warn-amber)"
            : cat.tier2_count > 0
              ? "var(--titanium-accent)"
              : "var(--safe-green)";
        const Icon =
          cat.id === "aegis"
            ? Globe
            : cat.id === "desktop"
              ? Monitor
              : cat.id === "cli"
                ? Terminal
                : KeyRound;
        return (
          <div
            key={cat.id}
            className="rounded-[14px] border p-3.5"
            style={{
              background: "var(--recessed-tray)",
              borderColor: count > 0 ? `color-mix(in srgb, ${toneColor} 32%, var(--card-border))` : "var(--card-border)",
            }}
          >
            <div className="flex items-center gap-2.5">
              <span
                className="flex h-7.5 w-7.5 shrink-0 items-center justify-center rounded-[9px]"
                style={{
                  background: `color-mix(in srgb, ${toneColor} 14%, var(--card-surface))`,
                  color: toneColor,
                }}
              >
                <Icon className="h-3.5 w-3.5" />
              </span>
              <div className="min-w-0 flex-1">
                <div className="truncate text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                  {cat.title}
                </div>
                <div className="text-[11px] font-medium" style={{ color: count === 0 ? "var(--safe-green)" : toneColor }}>
                  {count === 0 ? "洁净无痕" : `检出 ${count} 项${cat.bytes > 0 ? ` · ${formatBytes(cat.bytes)}` : ""}`}
                </div>
              </div>
            </div>
            <p className="mt-2 line-clamp-2 text-[12px] leading-relaxed" style={{ color: "var(--label-color)" }}>
              {cat.summary}
            </p>
          </div>
        );
      })}
    </div>
  );
}

export function PurifyPreserveOptionsBar({
  preservableAssets,
  bookmarkCount,
  preserveCLIAssets,
  onToggleCLI,
  preserveAegisBookmarks,
  onToggleBookmarks,
}: {
  preservableAssets: string[];
  bookmarkCount: number;
  preserveCLIAssets: boolean;
  onToggleCLI: () => void;
  preserveAegisBookmarks: boolean;
  onToggleBookmarks: () => void;
}) {
  return (
    <div
      className="overflow-hidden rounded-[14px] border"
      style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
    >
      <div className="flex items-center gap-3 px-4 py-3">
        <ShieldCheck
          className="h-4 w-4 shrink-0"
          style={{ color: preserveCLIAssets ? "var(--safe-green)" : "var(--subtle-label)" }}
        />
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              无损保留我的终端工程资产
            </span>
            <ShieldChip text="不含账号指纹" tone="good" />
          </div>
          <p className="mt-0.5 text-[12px]" style={{ color: "var(--label-color)" }}>
            {preservableAssets.length === 0
              ? "若存在 CLAUDE.md、skills/、commands/ 或 agents/，将自动无损保全"
              : `已识别：${preservableAssets.join("、")}，净尘后字节级完整还原`}
          </p>
        </div>
        <ShieldSwitch checked={preserveCLIAssets} onChange={onToggleCLI} ariaLabel="无损保留终端工程资产" />
      </div>

      <div className="ml-11 h-px" style={{ background: "var(--divider-color)" }} />

      <div className="flex items-center gap-3 px-4 py-3">
        <Bookmark
          className="h-4 w-4 shrink-0"
          style={{ color: preserveAegisBookmarks ? "var(--titanium-accent)" : "var(--subtle-label)" }}
        />
        <div className="min-w-0 flex-1">
          <div className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
            保留 Aegis 书签与搜索引擎
          </div>
          <p className="mt-0.5 text-[12px]" style={{ color: "var(--label-color)" }}>
            {bookmarkCount > 0
              ? `彻底销毁旧 Cookie、登录态与浏览历史，保留 ${bookmarkCount} 条本地书签`
              : "彻底销毁旧 Cookie、登录态与浏览历史，仅保留搜索引擎偏好"}
          </p>
        </div>
        <ShieldSwitch checked={preserveAegisBookmarks} onChange={onToggleBookmarks} ariaLabel="保留 Aegis 书签" />
      </div>
    </div>
  );
}

export function PurifyEnvWarningsCard({ warnings }: { warnings: EnvSecretWarning[] }) {
  return (
    <div
      className="rounded-[14px] border p-3.5"
      style={{ background: "var(--amber-banner-bg)", borderColor: "var(--amber-banner-border)" }}
    >
      <div className="flex items-center gap-2">
        <AlertTriangle className="h-3.5 w-3.5" style={{ color: "var(--warn-amber)" }} />
        <span className="text-[12.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
          检出 {warnings.length} 处终端配置文件环境变量（只读提醒）
        </span>
      </div>
      <p className="mt-1 text-[12px] leading-relaxed" style={{ color: "var(--label-color)" }}>
        为避免误改你的个人终端配置，Claude Shield 不自动编辑以下文件；启用新号前请手动移除或注释对应行：
      </p>
      <div className="mt-2 space-y-1.5">
        {warnings.map((w) => (
          <div
            key={`${w.file_label}:${w.line_number}:${w.var_name}`}
            className="flex items-center justify-between rounded-[8px] px-2.5 py-1.5"
            style={{ background: "var(--card-surface)" }}
          >
            <span className="font-mono-num text-[12px] font-medium" style={{ color: "var(--warn-amber)" }}>
              {w.var_name}
            </span>
            <span className="font-mono-num text-[11.5px]" style={{ color: "var(--subtle-label)" }}>
              {w.file_label} · 第 {w.line_number} 行
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}

export function PurifyChoreographyCard({
  isExecuting,
  report,
  revealedCount,
}: {
  isExecuting: boolean;
  report: PurifyExecutionReport | null;
  revealedCount: number;
}) {
  const isDone = !isExecuting && report !== null;
  const verifiedClean = report?.verified_clean === true;
  const mascotLevel = isDone && verifiedClean ? 3 : isDone ? 2 : 4;

  return (
    <div
      className="rounded-[18px] border p-5"
      style={{
        background: "var(--card-surface)",
        borderColor: isDone && verifiedClean ? "var(--safe-green-border)" : "var(--card-border)",
      }}
    >
      <div className="flex items-center gap-4">
        <div
          className="flex h-16 w-[76px] shrink-0 items-center justify-center rounded-[14px] border"
          style={{
            background: "var(--recessed-tray)",
            borderColor: verifiedClean ? "var(--safe-green-border)" : "var(--card-border)",
          }}
        >
          <ClawdPixelMascot level={mascotLevel} pixelSize={3.1} showShadow />
        </div>
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <h3 className="text-[17px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              {isExecuting ? "小 C 正在为你拂去旧号痕迹…" : verifiedClean ? "本机空间已澄明如初" : "净尘已执行，请核对未清项"}
            </h3>
            {isDone && (
              <ShieldChip
                text={verifiedClean ? "复检 0 残留" : "存在未清项"}
                tone={verifiedClean ? "good" : "warn"}
              />
            )}
          </div>
          <p className="mt-1 text-[13px]" style={{ color: "var(--label-color)" }}>
            {isExecuting
              ? "按安全顺序断流、退场、清缓存并换发全新 Aegis 容器，全程零误删代码与工程资产"
              : report?.verified_clean
                ? `${report.freed_bytes > 0 ? `预计释放 ${formatBytes(report.freed_bytes)} · ` : ""}全新容器 ${report.new_store_uuid.slice(0, 8)} 已就绪，现在可以安心进入下一步`
                : report?.summary ?? ""}
          </p>
        </div>
      </div>

      <div
        className="mt-4 space-y-2.5 rounded-[14px] border p-3.5"
        style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
      >
        {PURIFY_BLUEPRINT_STEPS.map((bp, idx) => {
          const stepRes = report?.steps[idx] ?? null;
          const revealed = idx < revealedCount;
          const active = isExecuting && idx === revealedCount;
          return (
            <div key={bp.id} className="flex items-center gap-3" style={{ opacity: revealed || active ? 1 : 0.6 }}>
              <span className="flex h-4 w-4 shrink-0 items-center justify-center">
                {revealed && stepRes ? (
                  stepRes.ok ? (
                    <CheckCircle2 className="h-4 w-4" style={{ color: "var(--safe-green)" }} />
                  ) : (
                    <AlertTriangle className="h-4 w-4" style={{ color: "var(--warn-amber)" }} />
                  )
                ) : active ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" style={{ color: "var(--titanium-accent)" }} />
                ) : (
                  <span className="h-3 w-3 rounded-full border" style={{ borderColor: "var(--divider-color)" }} />
                )}
              </span>
              <div className="min-w-0 flex-1">
                <div className="text-[13px] font-semibold" style={{ color: revealed || active ? "var(--ink-primary)" : "var(--subtle-label)" }}>
                  {bp.title}
                </div>
                <div className="truncate text-[12px]" style={{ color: "var(--label-color)" }}>
                  {revealed ? (stepRes?.detail ?? bp.subtitle) : bp.subtitle}
                </div>
              </div>
              {revealed && stepRes && stepRes.freed_bytes > 0 && (
                <span className="font-mono-num text-[12px] font-medium" style={{ color: "var(--safe-green)" }}>
                  {formatBytes(stepRes.freed_bytes)}
                </span>
              )}
            </div>
          );
        })}
      </div>

      {report && report.residuals.length > 0 && (
        <div
          className="mt-3 rounded-[12px] border p-3"
          style={{ background: "var(--amber-banner-bg)", borderColor: "var(--amber-banner-border)" }}
        >
          <div className="text-[12px] font-semibold" style={{ color: "var(--warn-amber)" }}>
            以下项目受系统权限或进程占用影响未能自动清除：
          </div>
          <div className="mt-1.5 space-y-1.5 text-[12px]">
            {report.residuals.map((res) => (
              <div key={`${res.category}:${res.label}`}>
                <div className="font-medium" style={{ color: "var(--ink-primary)" }}>
                  • {res.label}：{res.reason}
                </div>
                <div className="pl-3" style={{ color: "var(--label-color)" }}>
                  建议：{res.hint}
                </div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

/**
 * Honest 4-item external boundary checklist (出口 IP · 付款卡 · 手机号 · 邮箱).
 * Strictly zero over-promising claims.
 */
export function PurifyHonestChecklist({
  localVerifiedClean,
  newExitIP,
  checkedNewIP,
  onToggleNewIP,
  checkedPayment,
  onTogglePayment,
  checkedPhoneEmail,
  onTogglePhoneEmail,
}: {
  localVerifiedClean: boolean;
  newExitIP: string | null;
  checkedNewIP: boolean;
  onToggleNewIP: () => void;
  checkedPayment: boolean;
  onTogglePayment: () => void;
  checkedPhoneEmail: boolean;
  onTogglePhoneEmail: () => void;
}) {
  return (
    <div
      className="rounded-[14px] border p-4"
      style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
          启用新账号前，最后确认这 4 件事
        </span>
        <span className="text-[11px] font-medium" style={{ color: "var(--subtle-label)" }}>
          诚实边界提醒
        </span>
      </div>

      <p className="mt-1.5 text-[12px] leading-relaxed" style={{ color: "var(--label-color)" }}>
        Claude Shield 已帮你清净本机环境与浏览器容器；但服务端对出口 IP、付款卡、手机号与邮箱的关联需要你把关：
      </p>

      <div className="mt-3 space-y-2">
        <div
          className="flex items-start gap-2.5 rounded-[9px] px-3 py-2"
          style={{ background: "var(--card-surface)" }}
        >
          {localVerifiedClean ? (
            <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0" style={{ color: "var(--safe-green)" }} />
          ) : (
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" style={{ color: "var(--warn-amber)" }} />
          )}
          <div>
            <div className="text-[12px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              本机痕迹已净零，Aegis 已启用全新独立容器
            </div>
            <div className="text-[11.5px]" style={{ color: "var(--label-color)" }}>
              {localVerifiedClean ? "Shield 已完成复检取证" : "请先处理上方提示的未清项"}
            </div>
          </div>
        </div>

        {[
          {
            checked: checkedNewIP,
            onToggle: onToggleNewIP,
            title: "使用从未关联过封号的全新干净出口 IP",
            detail: newExitIP ? `已绑定新出口 ${newExitIP}` : "避免继续在旧号被封时的节点上注册",
          },
          {
            checked: checkedPayment,
            onToggle: onTogglePayment,
            title: "准备全新的付款卡或未关联封号的支付方式",
            detail: "Stripe 卡指纹与历史封号/退款账单会直接跨号连坐",
          },
          {
            checked: checkedPhoneEmail,
            onToggle: onTogglePhoneEmail,
            title: "准备未注册过的纯净手机号与全新邮箱",
            detail: "避免复用旧号、廉价虚拟接码、+1 别名或旧 Google 账号登录",
          },
        ].map((item) => (
          <button
            key={item.title}
            type="button"
            onClick={item.onToggle}
            className="flex w-full cursor-pointer items-start gap-2.5 rounded-[9px] px-3 py-2 text-left transition-colors"
            style={{ background: "var(--card-surface)" }}
          >
            {item.checked ? (
              <CheckSquare className="mt-0.5 h-4 w-4 shrink-0" style={{ color: "var(--safe-green)" }} />
            ) : (
              <Square className="mt-0.5 h-4 w-4 shrink-0" style={{ color: "var(--subtle-label)" }} />
            )}
            <div>
              <div className="text-[12px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                {item.title}
              </div>
              <div className="text-[11.5px]" style={{ color: "var(--label-color)" }}>
                {item.detail}
              </div>
            </div>
          </button>
        ))}
        <div className="rounded-lg bg-[var(--card-surface)] px-3 py-2 text-xs">
          <strong>新环境前 72 小时建议平稳使用，优先用 Aegis 隔离浏览器</strong>
          <p className="mt-1 text-[var(--label-color)]">前 3 天先轻量对话与小步编辑，避免首小时高频突发调用和连续自动压缩；桌面端会同步本机设备信息，建议环境稳定后再启用（用法自查已自动收紧 72 小时频次提醒）。</p>
        </div>
      </div>
    </div>
  );
}
