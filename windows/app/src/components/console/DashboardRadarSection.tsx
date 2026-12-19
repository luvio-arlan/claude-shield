import {
  ArrowLeftRight,
  Box,
  EyeOff,
  GitBranch,
  Globe,
  KeyRound,
  Monitor,
  Shield,
  ShieldCheck,
  StopCircle,
  Sunrise,
  Terminal,
  Zap,
} from "lucide-react";
import { useShield } from "@/state/useShield";
import { type ShieldTone } from "@/types/core";
import {
  canManualVerifyGate,
  computeTelemetryFlags,
  isPurityFreshForSnapshot,
  isTimezoneVerified,
  latencyTone,
  purityTone,
  resolveAdoptableNewExitIp,
  resolveObservedDriftIp,
  resolveShieldStatusPresentation,
} from "@/types/helpers";
import { ShieldStatusBadge } from "@/components/ui/AegisEmblem";
import { ShieldLatencyAreaCard } from "@/components/ui/DataCards";
import { ShieldChip, ShieldPrimaryButton, ShieldSecondaryButton, ShieldSwitch } from "@/components/ui/ShieldPrimitives";
import { ShieldSpaceSwitcher } from "@/components/ui/ShieldSelectors";
import { toneBorderVar, toneColorVar, toneSoftBgVar } from "@/components/ui/toneStyles";
import { UsageGuardAlertCard } from "./UsageGuardCards";

function formatLastSwitchTime(ts: number): string {
  const date = new Date(ts * 1000);
  const now = new Date();
  const hhmm = `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
  if (date.toDateString() === now.toDateString()) return `今天 ${hhmm}`;
  const yest = new Date(now.getTime() - 86400_000);
  if (date.toDateString() === yest.toDateString()) return `昨天 ${hhmm}`;
  return `${date.getMonth() + 1}月${date.getDate()}日 ${hhmm}`;
}

export function DashboardRadarSection({
  onCreateSpace,
}: {
  onCreateSpace: () => void;
}) {
  const shield = useShield();
  const { snapshot, purity, profileStore, weeklySummary, gateStatus } = shield;
  const flags = computeTelemetryFlags(snapshot);
  const status = resolveShieldStatusPresentation(snapshot, flags, shield.networkPhase, gateStatus);
  const freshPurity = isPurityFreshForSnapshot(snapshot, flags, purity) ? purity : null;
  const observedIp = !flags.isSafe ? resolveObservedDriftIp(snapshot, gateStatus) : null;
  const adoptableIp = resolveAdoptableNewExitIp(snapshot, flags);
  const canVerify = canManualVerifyGate(snapshot, gateStatus);
  const heroTone = status.tone;
  const heroHeading = status.heroHeading;
  const heroChipText = status.heroChip;

  const activeProfile = profileStore?.profiles.find((p) => p.id === profileStore.active_profile_id) ?? profileStore?.profiles[0];
  const tzKnown = purity?.ip_timezone != null;
  const tzOK = isTimezoneVerified(purity);
  const d = snapshot.defenses;
  const wantsAegisOAuth = shield.aegisStatus?.oauth_takeover ?? true;

  const defenseTiles = [
    {
      icon: Globe,
      title: "时区与语言",
      value: tzKnown ? `${snapshot.region_short} · en-US` : "时区待体检确认",
      ok: tzOK,
      dim: !tzKnown,
      onClick: () => shield.setSection(tzOK ? "purity" : "spaces"),
    },
    {
      icon: KeyRound,
      title: "Claude 登录",
      value: !d.oauth_locked ? "未接管" : wantsAegisOAuth ? "在 Aegis 中打开" : "仅复制链接",
      ok: d.oauth_locked,
      dim: false,
      onClick: () => shield.setSection("browser"),
    },
    {
      icon: EyeOff,
      title: "原版防误触",
      value: d.original_hidden ? "已安全隐藏" : d.original_app_exposed ? "暴露在桌面" : "无桌面快捷方式",
      ok: d.original_hidden || !d.original_app_exposed,
      dim: false,
      onClick: () => {
        if (d.original_app_exposed) void shield.hideOriginalNow();
        else shield.setSection("settings");
      },
    },
    {
      icon: Box,
      title: "系统沙盒与隐私",
      value: d.sandbox_enabled && d.telemetry_disabled ? "已开启" : "部分未启",
      ok: d.sandbox_enabled && d.telemetry_disabled,
      dim: false,
      onClick: () => shield.setSection("settings"),
    },
    {
      icon: Monitor,
      title: "Claude 桌面版",
      value: d.desktop_pid ? (flags.desktopUnprotected ? `未绑定 · #${d.desktop_pid}` : `保护中 · #${d.desktop_pid}`) : "未运行",
      ok: !flags.desktopUnprotected,
      dim: !flags.desktopRunning,
      onClick: () => void shield.launchClaudeSafe(),
    },
    {
      icon: Terminal,
      title: "Claude Code",
      value: flags.hasUnprotectedCLI
        ? "发现未保护进程"
        : flags.hasActiveCLI
          ? `守护中 · ${(d.active_cli_pids ?? []).length} 个进程`
          : d.cli_ready
            ? "本地门禁就绪"
            : "待配置",
      ok: d.cli_ready && !flags.hasUnprotectedCLI,
      dim: false,
      tooltip: d.unprotected_cli_details?.length ? d.unprotected_cli_details.join("\n") : undefined,
      onClick: () => shield.setSection("settings"),
    },
  ];

  return (
    <div className="space-y-4">
      {/* Hero Status Banner */}
      <div
        className="flex flex-wrap items-center gap-4 rounded-[18px] border px-5.5 py-5"
        style={{
          background: `linear-gradient(135deg, ${toneSoftBgVar(heroTone)}, var(--card-surface) 58%)`,
          borderColor: toneBorderVar(heroTone),
          boxShadow: "var(--card-shadow)",
        }}
      >
        <ShieldStatusBadge isSafe={heroTone === "good"} tone={heroTone} />

        <div className="min-w-0 flex-1 space-y-1.5">
          <div className="flex flex-wrap items-center gap-2">
            <h2 className="text-[20px] font-bold" style={{ color: "var(--ink-primary)" }}>
              {heroHeading}
            </h2>
            <ShieldChip text={heroChipText} tone={heroTone} />
            {profileStore && activeProfile && (
              <ShieldSpaceSwitcher
                active={activeProfile}
                profiles={profileStore.profiles}
                verifiedAt={shield.verifiedAtMap}
                isSwitching={shield.isSwitchingSpace}
                styleVariant="heroPill"
                onSwitch={(target) => {
                  if (target.id !== activeProfile.id) void shield.switchProfile(target.id);
                }}
                onCreateSpace={onCreateSpace}
                onManageSpaces={() => shield.setSection("spaces")}
              />
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <span className="font-mono-num selectable text-[13.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              {snapshot.expected_ip}
            </span>
            {observedIp ? (
              <span className="font-mono-num selectable text-[12.5px] font-semibold" style={{ color: toneColorVar(heroTone) }}>
                → 实际 {observedIp}
              </span>
            ) : (snapshot.claude_edge.colo ?? snapshot.proxy.colo) ? (
              <span className="font-mono-num text-[12px]" style={{ color: "var(--label-color)" }}>
                Cloudflare {snapshot.claude_edge.colo ?? snapshot.proxy.colo}
                {(snapshot.claude_edge.loc ?? snapshot.proxy.loc) ? ` · ${snapshot.claude_edge.loc ?? snapshot.proxy.loc}` : ""}
              </span>
            ) : null}
          </div>

          {!flags.isSafe && activeProfile?.mihomo_node && (
            <div className="pt-1">
              <ShieldSecondaryButton
                title={shield.isReconnectingNode ? "正在切回绑定节点…" : `切回绑定节点「${activeProfile.mihomo_node}」`}
                icon={<ArrowLeftRight className="h-3.5 w-3.5" />}
                isLoading={shield.isReconnectingNode}
                height={30}
                onClick={() => void shield.reconnectBoundNode()}
              />
            </div>
          )}

          {weeklySummary?.last_node_switch_ts && (
            <div className="inline-flex items-center gap-1.5 text-[11.5px] font-medium" style={{ color: "var(--label-color)" }}>
              <ArrowLeftRight className="h-3 w-3" style={{ color: "var(--titanium-accent)" }} />
              <span>
                最近一次自动换节点：{formatLastSwitchTime(weeklySummary.last_node_switch_ts)} · 切到「
                {weeklySummary.last_node_switch_to ?? ""}」
              </span>
            </div>
          )}
        </div>

        {adoptableIp || canVerify ? (
          <div className="flex flex-col items-end gap-1.5">
            {adoptableIp && (
              <ShieldPrimaryButton
                title={shield.isAdoptingExit ? "正在采用…" : "采用新出口"}
                icon={<ShieldCheck className="h-3.5 w-3.5" />}
                isLoading={shield.isAdoptingExit}
                disabled={shield.isVerifyingGate}
                height={32}
                onClick={() => void shield.adoptCurrentExit()}
              />
            )}
            {canVerify && (
              <ShieldSecondaryButton
                title={shield.isVerifyingGate ? "核验中…" : "立即核验"}
                icon={<Zap className="h-3.5 w-3.5" />}
                isLoading={shield.isVerifyingGate}
                disabled={shield.isAdoptingExit}
                height={30}
                onClick={() => void shield.verifyGateNow()}
              />
            )}
          </div>
        ) : freshPurity ? (
          <button
            type="button"
            onClick={() => shield.setSection("purity")}
            title="查看完整 IP 纯净度与防泄露体检报告"
            className="flex cursor-pointer flex-col items-end rounded-[12px] px-4 py-2.5 transition-opacity hover:opacity-90"
            style={{ background: toneSoftBgVar(purityTone(freshPurity.purity_score)) }}
          >
            <div className="flex items-center gap-1.5">
              <span
                className="font-mono-num text-[24px] font-bold leading-none"
                style={{ color: toneColorVar(purityTone(freshPurity.purity_score)) }}
              >
                {freshPurity.purity_score}
              </span>
              <span
                className="rounded-[5.5px] px-1.5 py-0.5 text-[12px] font-extrabold"
                style={{
                  background: toneColorVar(purityTone(freshPurity.purity_score)),
                  color: "var(--solid-fill-fg)",
                }}
              >
                {freshPurity.grade}
              </span>
            </div>
            <span className="mt-1 text-[12px] font-medium" style={{ color: "var(--label-color)" }}>
              IP 纯净度
            </span>
          </button>
        ) : (
          <div className="text-right">
            <div className="font-mono-num text-[22px] font-bold" style={{ color: toneColorVar(heroTone) }}>
              {flags.defenseScore}/8
            </div>
            <div className="text-[12px]" style={{ color: "var(--label-color)" }}>
              防线就绪
            </div>
          </div>
        )}
      </div>

      <UsageGuardAlertCard />

      {/* Dual-Channel Exit Cards */}
      <div className="grid grid-cols-1 gap-3.5 md:grid-cols-2">
        {[
          {
            title: `代理出口 :${snapshot.proxy_port}`,
            ip: snapshot.proxy.ip,
            subtitle: snapshot.claude_edge.colo ?? snapshot.proxy.colo
              ? `Cloudflare ${snapshot.claude_edge.colo ?? snapshot.proxy.colo}${(snapshot.claude_edge.loc ?? snapshot.proxy.loc) ? ` · ${snapshot.claude_edge.loc ?? snapshot.proxy.loc}` : ""}`
              : "检测中…",
            latency: snapshot.proxy.latency_ms,
            ok: flags.proxyOK,
            icon: GitBranch,
          },
          {
            title: "系统全局出口",
            ip: snapshot.tun.ip,
            subtitle: snapshot.tun.colo
              ? `Cloudflare ${snapshot.tun.colo}${snapshot.tun.loc ? ` · ${snapshot.tun.loc}` : ""}`
              : "检测中…",
            latency: snapshot.tun.latency_ms,
            ok: flags.tunOK,
            icon: Shield,
          },
        ].map((card) => {
          const dotColor = card.ok ? "var(--safe-green)" : "var(--danger-red)";
          const latTone = card.latency !== null && card.ok ? latencyTone(card.latency) : "neutral";
          return (
            <div
              key={card.title}
              className="rounded-[14px] border px-4.5 py-4"
              style={{
                background: "var(--card-surface)",
                borderColor: "var(--card-border)",
                boxShadow: "var(--card-shadow)",
              }}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="inline-flex items-center gap-2 text-[13px] font-medium" style={{ color: "var(--label-color)" }}>
                  <span className="h-2 w-2 rounded-full" style={{ background: dotColor }} />
                  {card.title}
                </span>
                {card.latency !== null && (
                  <span
                    className="font-mono-num rounded-full px-2 py-0.5 text-[12px] font-medium"
                    style={{ color: toneColorVar(latTone), background: toneSoftBgVar(latTone) }}
                  >
                    {card.latency} ms
                  </span>
                )}
              </div>
              <div className="mt-2 flex items-center gap-2">
                <card.icon className="h-3.5 w-3.5 shrink-0" style={{ color: dotColor }} />
                <span className="font-mono-num selectable text-[16.5px] font-bold" style={{ color: "var(--ink-primary)" }}>
                  {card.ip}
                </span>
              </div>
              <div className="font-mono-num mt-1.5 truncate text-[12px]" style={{ color: "var(--subtle-label)" }}>
                {card.subtitle}
              </div>
            </div>
          );
        })}
      </div>

      {/* API Latency Area Card */}
      <ShieldLatencyAreaCard metrics={snapshot.api_latency} />

      {/* Local Defense Matrix */}
      <div className="space-y-2.5">
        <div className="flex items-baseline justify-between">
          <span className="text-[13px] font-semibold" style={{ color: "var(--label-color)" }}>
            防护项目
          </span>
          <span
            className="font-mono-num text-[12px] font-medium"
            style={{ color: flags.isSafe ? "var(--safe-green)" : "var(--warn-amber)" }}
          >
            {flags.defenseScore}/8 项已启用
          </span>
        </div>

        <div className="grid grid-cols-2 gap-3.5 lg:grid-cols-3">
          {defenseTiles.map((tile) => {
            const tone: ShieldTone = tile.dim ? "neutral" : tile.ok ? "good" : "warn";
            const tint = toneColorVar(tone);
            return (
              <button
                key={tile.title}
                type="button"
                title={tile.tooltip}
                onClick={tile.onClick}
                className="flex cursor-pointer items-center gap-3 rounded-[12px] border border-[var(--card-border)] px-3.5 py-3.5 text-left transition-colors hover:border-[var(--border-hover)]"
                style={{
                  background: "var(--card-surface)",
                  boxShadow: "var(--card-shadow)",
                }}
              >
                <span
                  className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[9px]"
                  style={{ background: toneSoftBgVar(tone), color: tint }}
                >
                  <tile.icon className="h-4 w-4" />
                </span>
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[12px] font-medium" style={{ color: "var(--label-color)" }}>
                    {tile.title}
                  </div>
                  <div
                    className="mt-0.5 truncate text-[13.5px] font-semibold"
                    style={{ color: tile.dim ? "var(--label-color)" : "var(--ink-primary)" }}
                  >
                    {tile.value}
                  </div>
                </div>
              </button>
            );
          })}
        </div>
      </div>

      {/* Core Protection Toggles */}
      <div className="grid grid-cols-1 gap-3.5 md:grid-cols-2">
        {[
          {
            icon: Zap,
            title: "唤醒与异常处理",
            subtitle: "出口异常时瞬间断网，并立即关闭 Claude",
            checked: shield.autoKillOnBreach,
            onToggle: shield.toggleAutoKillOnBreach,
          },
          {
            icon: Sunrise,
            title: d.daily_patrol_enabled ? "开机自启与每日体检" : "开机自动启动",
            subtitle: d.daily_patrol_enabled ? "登录静默守护 · 每日自动检测" : "登录自动启动系统托盘雷达",
            checked: shield.loginAutoStart,
            onToggle: () => void shield.toggleLoginAutoStart(),
          },
        ].map((item) => (
          <div
            key={item.title}
            className="flex items-center gap-3 rounded-[14px] border px-4.5 py-4"
            style={{
              background: "var(--card-surface)",
              borderColor: "var(--card-border)",
              boxShadow: "var(--card-shadow)",
            }}
          >
            <span
              className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[9px]"
              style={{
                background: item.checked ? "var(--safe-green-soft)" : "var(--recessed-tray)",
                color: item.checked ? "var(--safe-green)" : "var(--subtle-label)",
              }}
            >
              <item.icon className="h-4 w-4" />
            </span>
            <div className="min-w-0 flex-1">
              <div className="truncate text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                {item.title}
              </div>
              <div className="mt-0.5 truncate text-[12px]" style={{ color: "var(--label-color)" }}>
                {item.subtitle}
              </div>
            </div>
            <ShieldSwitch checked={item.checked} onChange={item.onToggle} ariaLabel={item.title} />
          </div>
        ))}
      </div>

      {/* Quick Action Bar */}
      <div className="flex flex-wrap items-center gap-3.5">
        <div className="min-w-[200px] flex-1">
          <ShieldSecondaryButton
            title={shield.isOpeningAegis ? "正在打开 Aegis…" : "用 Aegis 打开 Claude"}
            icon={<Shield className="h-4 w-4" />}
            isLoading={shield.isOpeningAegis}
            fullWidth
            height={44}
            onClick={() => void shield.openAegis("https://claude.ai/")}
          />
        </div>
        {flags.anyClaudeRunning && (
          <div className="min-w-[200px] flex-1">
            <ShieldSecondaryButton
              title={flags.hasActiveCLI ? "急停全部 Claude 进程" : "急停 Claude 桌面版"}
              icon={<StopCircle className="h-4 w-4" />}
              tone="danger"
              fullWidth
              height={44}
              onClick={() => void shield.emergencyKillClaude(true)}
            />
          </div>
        )}
      </div>
    </div>
  );
}
