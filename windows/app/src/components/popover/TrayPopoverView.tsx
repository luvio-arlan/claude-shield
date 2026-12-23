import { useState } from "react";
import {
  AlertTriangle,
  ArrowDownCircle,
  Box,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Clock,
  EyeOff,
  GitBranch,
  Globe,
  KeyRound,
  Loader2,
  Monitor,
  Play,
  RefreshCw,
  SearchCheck,
  Shield,
  ShieldCheck,
  StopCircle,
  Sunrise,
  Terminal,
  XOctagon,
  Zap,
} from "lucide-react";
import { getShieldBridge } from "@/bridge/tauri";
import { useShield } from "@/state/useShield";
import { UsageGuardAlertCard } from "@/components/console/UsageGuardCards";
import { APP_SHORT_VERSION, type ShieldTone } from "@/types/core";
import {
  apiLatencyTone,
  canManualVerifyGate,
  cityFromTimezone,
  computeTelemetryFlags,
  getDnsAuditStatus,
  getDnsCompactLabel,
  getDnsTone,
  isPurityFreshForSnapshot,
  isTimezoneVerified,
  latencyTone,
  purityTone,
  resolveAdoptableNewExitIp,
  resolveObservedDriftIp,
  resolveShieldStatusPresentation,
  resolveToastTone,
} from "@/types/helpers";
import { ShieldStatusBadge } from "@/components/ui/AegisEmblem";
import {
  ShieldCloseButton,
  ShieldPrimaryButton,
  ShieldSecondaryButton,
  ShieldSegmentedControl,
  ShieldSwitch,
  ShieldToastBanner,
} from "@/components/ui/ShieldPrimitives";
import { profileColorVar, toneBorderVar, toneColorVar, toneSoftBgVar } from "@/components/ui/toneStyles";

type PopoverTab = "radar" | "purity";

export function TrayPopoverView() {
  const shield = useShield();
  const bridge = getShieldBridge();
  const [tab, setTab] = useState<PopoverTab>("radar");
  const [showSpaceTray, setShowSpaceTray] = useState(false);

  const { snapshot, purity, profileStore, weeklySummary, gateStatus } = shield;
  const flags = computeTelemetryFlags(snapshot);
  const status = resolveShieldStatusPresentation(snapshot, flags, shield.networkPhase, gateStatus);
  const freshPurity = isPurityFreshForSnapshot(snapshot, flags, purity) ? purity : null;
  const observedIp = !flags.isSafe ? resolveObservedDriftIp(snapshot, gateStatus) : null;
  const adoptableIp = resolveAdoptableNewExitIp(snapshot, flags);
  const canVerify = canManualVerifyGate(snapshot, gateStatus);
  const accentTone = status.tone;
  const headerTitle = status.popoverTitle;
  const headerBadge = status.popoverBadge;

  const activeProfile =
    profileStore?.profiles.find((p) => p.id === profileStore.active_profile_id) ?? profileStore?.profiles[0] ?? null;
  const d = snapshot.defenses;
  const tzKnown = purity?.ip_timezone != null;
  const tzOK = isTimezoneVerified(purity);

  const showUpdateBanner =
    shield.availableUpdate !== null && shield.dismissedUpdateVersion !== shield.availableUpdate.version;

  const openConsole = (target: "radar" | "purity" | "spaces") => {
    shield.setSection(target);
    void bridge.window_open_console({ section: target, is_first_run: false });
  };

  return (
    <div
      className="relative flex h-full w-[420px] flex-col overflow-hidden border"
      style={{
        background: "var(--popover-glass-wash)",
        borderColor: "var(--card-border)",
      }}
    >
      <div
        className="pointer-events-none absolute inset-x-0 top-0 h-36"
        style={{
          background:
            accentTone === "danger"
              ? "var(--glow-danger)"
              : accentTone === "good"
                ? "var(--glow-safe)"
                : "var(--glow-warn)",
        }}
      />

      <div className="relative min-h-0 flex-1 space-y-2.5 overflow-y-auto p-3.5 pb-2.5">
        {/* Header Card */}
        <div
          className="rounded-[14px] border"
          style={{
            background: `linear-gradient(135deg, ${toneSoftBgVar(accentTone)}, var(--popover-card-surface) 60%)`,
            borderColor: toneBorderVar(accentTone),
            boxShadow: "var(--card-shadow)",
          }}
        >
          <div className="flex items-center gap-2.5 px-3 py-2.5">
            <ShieldStatusBadge isSafe={accentTone === "good"} tone={accentTone} size={36} />

            <div className="min-w-0 flex-1 space-y-1">
              <div role="status" aria-atomic="true" className="flex items-baseline gap-1.5">
                <span className={`truncate text-[14.5px] font-bold ${accentTone === "good" ? "animate-condense-in" : ""}`} style={{ color: "var(--ink-primary)" }}>
                  {headerTitle}
                </span>
                <span
                  className="shrink-0 rounded-full border px-2 py-0.5 text-[11px] font-semibold"
                  style={{
                    color: toneColorVar(accentTone),
                    background: toneSoftBgVar(accentTone),
                    borderColor: toneBorderVar(accentTone),
                  }}
                >
                  {headerBadge}
                </span>
              </div>

              <div className="flex items-center gap-1.5 text-[11.5px]">
                <span className="font-mono-num shrink-0 font-semibold" style={{ color: "var(--ink-primary)" }}>
                  {snapshot.expected_ip}
                </span>
                {observedIp ? (
                  <span className="font-mono-num truncate font-semibold" style={{ color: toneColorVar(accentTone) }}>
                    → 观测 {observedIp}
                  </span>
                ) : flags.isSafe && snapshot.api_latency.warm_rtt_ms !== null ? (
                  <span
                    className="font-mono-num truncate font-semibold"
                    style={{
                      color: toneColorVar(
                        apiLatencyTone(snapshot.api_latency.warm_rtt_ms, snapshot.api_latency.jitter_ms),
                      ),
                    }}
                  >
                    · API {snapshot.api_latency.warm_rtt_ms}ms
                    {snapshot.api_latency.jitter_ms !== null ? ` ±${snapshot.api_latency.jitter_ms}` : ""}
                  </span>
                ) : snapshot.claude_edge.colo ?? snapshot.proxy.colo ? (
                  <span className="truncate" style={{ color: "var(--label-color)" }}>
                    · 机房 {snapshot.claude_edge.colo ?? snapshot.proxy.colo}
                  </span>
                ) : null}
              </div>
            </div>

            {adoptableIp || canVerify ? (
              <div className="flex shrink-0 flex-col items-end gap-1">
                {adoptableIp && (
                  <ShieldPrimaryButton
                    title={shield.isAdoptingExit ? "采用中…" : "采用新出口"}
                    icon={<ShieldCheck className="h-3 w-3" />}
                    isLoading={shield.isAdoptingExit}
                    disabled={shield.isVerifyingGate}
                    height={26}
                    onClick={() => void shield.adoptCurrentExit()}
                  />
                )}
                {canVerify && (
                  <ShieldSecondaryButton
                    title={shield.isVerifyingGate ? "核验中…" : "立即核验"}
                    icon={<Zap className="h-3 w-3" />}
                    isLoading={shield.isVerifyingGate}
                    disabled={shield.isAdoptingExit}
                    height={25}
                    onClick={() => void shield.verifyGateNow()}
                  />
                )}
              </div>
            ) : freshPurity ? (
              <button
                type="button"
                onClick={() => setTab((cur) => (cur === "radar" ? "purity" : "radar"))}
                className="flex shrink-0 cursor-pointer flex-col items-end rounded-[9px] px-2 py-1"
                style={{ background: toneSoftBgVar(purityTone(freshPurity.purity_score)) }}
              >
                <div className="flex items-center gap-1">
                  <span
                    className="font-mono-num text-[15px] font-bold leading-none"
                    style={{ color: toneColorVar(purityTone(freshPurity.purity_score)) }}
                  >
                    {freshPurity.purity_score}
                  </span>
                  <span
                    className="rounded-[4px] px-1 py-0.5 text-[10.5px] font-extrabold leading-none"
                    style={{
                      background: toneColorVar(purityTone(freshPurity.purity_score)),
                      color: "var(--solid-fill-fg)",
                    }}
                  >
                    {freshPurity.grade}
                  </span>
                </div>
                <span className="mt-0.5 text-[10.5px] font-medium" style={{ color: "var(--label-color)" }}>
                  IP 纯净度
                </span>
              </button>
            ) : (
              <div className="shrink-0 text-right">
                <div className="font-mono-num text-[15px] font-bold" style={{ color: toneColorVar(accentTone) }}>
                  {flags.defenseScore}/8
                </div>
                <div className="text-[10.5px]" style={{ color: "var(--label-color)" }}>
                  防线就绪
                </div>
              </div>
            )}
          </div>

          {profileStore && profileStore.profiles.length > 1 && activeProfile && (
            <div className="px-1.5 pb-1">
              <div className="mx-1.5 mb-1 h-px" style={{ background: "var(--divider-color)" }} />
              <button
                type="button"
                onClick={() => setShowSpaceTray((v) => !v)}
                className="flex w-full cursor-pointer items-center gap-2 rounded-[8.5px] px-2 py-1.5 text-left transition-colors"
                style={{
                  background: showSpaceTray ? "var(--recessed-tray)" : "transparent",
                }}
                title="点击切换身份空间"
              >
                <span className="shrink-0 text-[11px] font-medium" style={{ color: "var(--subtle-label)" }}>
                  身份空间
                </span>
                <span className="inline-flex min-w-0 items-center gap-1.5">
                  <span
                    className="h-[6.5px] w-[6.5px] shrink-0 rounded-full"
                    style={{ background: profileColorVar(activeProfile.color) }}
                  />
                  <span className="min-w-0 truncate text-[12px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                    {activeProfile.name}
                  </span>
                </span>
                <span
                  className="ml-auto inline-flex shrink-0 items-center gap-1 text-[11px] font-medium"
                  style={{ color: showSpaceTray ? profileColorVar(activeProfile.color) : "var(--label-color)" }}
                >
                  {showSpaceTray ? "收起" : "切换"}
                  {showSpaceTray ? <ChevronUp className="h-3 w-3 shrink-0" /> : <ChevronDown className="h-3 w-3 shrink-0" />}
                </span>
              </button>
            </div>
          )}
        </div>

        {/* Inline Space Switcher Drawer */}
        {showSpaceTray && profileStore && activeProfile && (
          <div
            className="animate-condense-in space-y-1.5 rounded-[12px] border p-2.5"
            style={{ background: "var(--popover-card-surface)", borderColor: "var(--card-border)" }}
          >
            <div className="flex items-center justify-between px-1 text-[11px] font-semibold">
              <span style={{ color: "var(--subtle-label)" }}>快速切换身份空间</span>
              <button
                type="button"
                onClick={() => {
                  setShowSpaceTray(false);
                  openConsole("spaces");
                }}
                className="cursor-pointer"
                style={{ color: "var(--titanium-accent)" }}
              >
                管理空间
              </button>
            </div>
            {profileStore.profiles.map((prof) => {
              const isActive = prof.id === activeProfile.id;
              return (
                <button
                  key={prof.id}
                  type="button"
                  disabled={isActive}
                  onClick={() => {
                    setShowSpaceTray(false);
                    void shield.switchProfile(prof.id);
                  }}
                  className="flex w-full cursor-pointer items-center gap-2 rounded-[8px] px-2.5 py-1.5 text-left disabled:cursor-default"
                  style={{ background: isActive ? "var(--recessed-tray)" : "transparent" }}
                >
                  <span className="h-2 w-2 rounded-full" style={{ background: profileColorVar(prof.color) }} />
                  <span className="truncate text-[12px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                    {prof.name}
                  </span>
                  <span className="font-mono-num ml-auto text-[11px]" style={{ color: "var(--subtle-label)" }}>
                    {prof.expected_ip} · {cityFromTimezone(prof.target_tz)}
                  </span>
                  {isActive && <CheckCircle2 className="h-3.5 w-3.5 shrink-0" style={{ color: "var(--safe-green)" }} />}
                </button>
              );
            })}
          </div>
        )}

        {/* Update Banner */}
        {showUpdateBanner && shield.availableUpdate && (
          <div
            className="flex items-center gap-2.5 rounded-[12px] border px-3 py-2"
            style={{ background: "var(--titanium-accent-soft)", borderColor: "var(--titanium-accent-border)" }}
          >
            <ArrowDownCircle className="h-4 w-4 shrink-0" style={{ color: "var(--titanium-accent)" }} />
            <div className="min-w-0 flex-1">
              <div className="text-[12px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                发现新版本 {shield.availableUpdate.tag_name}
              </div>
              <div className="truncate text-[11px]" style={{ color: "var(--label-color)" }}>
                {shield.availableUpdate.notes_summary}
              </div>
            </div>
            <button
              type="button"
              title="重新检测最新版本"
              aria-label="重新检测最新版本"
              onClick={() => void shield.checkForUpdates(true)}
              className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-full transition-opacity hover:opacity-80"
              style={{ background: "var(--recessed-tray)", color: "var(--label-color)" }}
            >
              <RefreshCw className="h-3 w-3" />
            </button>
            <ShieldPrimaryButton
              title={shield.availableUpdate.download_url ? "立即更新" : "前往下载"}
              height={26}
              onClick={() => shield.availableUpdate && void shield.installUpdate(shield.availableUpdate)}
            />
            <ShieldCloseButton
              size={22}
              ariaLabel="暂不提示此版本"
              onClick={() => shield.availableUpdate && shield.dismissUpdateBanner(shield.availableUpdate.version)}
            />
          </div>
        )}

        <UsageGuardAlertCard />

        {/* Segmented Tab Bar */}
        <ShieldSegmentedControl<PopoverTab>
          items={[
            { id: "radar", title: "防护概览", icon: <Shield className="h-3 w-3" /> },
            {
              id: "purity",
              title: "网络体检",
              icon: <SearchCheck className="h-3 w-3" />,
              badge: freshPurity ? `${freshPurity.purity_score}分` : undefined,
              badgeColor: freshPurity ? toneColorVar(purityTone(freshPurity.purity_score)) : undefined,
            },
          ]}
          value={tab}
          onChange={(next) => {
            setTab(next);
            if (next === "purity" && !purity) void shield.refreshPurity(true);
          }}
          fullWidth
          height={30}
        />

        {/* Tab Body */}
        {tab === "radar" ? (
          <div className="space-y-2.5">
            {/* Dual Tunnel Row */}
            <div className="grid grid-cols-2 gap-2">
              {[
                {
                  title: `代理出口 :${snapshot.proxy_port}`,
                  ip: snapshot.proxy.ip,
                  sub: snapshot.claude_edge.colo ?? snapshot.proxy.colo
                    ? `机房 ${snapshot.claude_edge.colo ?? snapshot.proxy.colo}${(snapshot.claude_edge.loc ?? snapshot.proxy.loc) ? ` · ${snapshot.claude_edge.loc ?? snapshot.proxy.loc}` : ""}`
                    : null,
                  ms: snapshot.proxy.latency_ms,
                  ok: flags.proxyOK,
                  icon: GitBranch,
                },
                {
                  title: "系统全局出口",
                  ip: snapshot.tun.ip,
                  sub: snapshot.tun.colo
                    ? `机房 ${snapshot.tun.colo}${snapshot.tun.loc ? ` · ${snapshot.tun.loc}` : ""}`
                    : null,
                  ms: snapshot.tun.latency_ms,
                  ok: flags.tunOK,
                  icon: Shield,
                },
              ].map((t) => {
                const dot = t.ok ? "var(--safe-green)" : "var(--danger-red)";
                return (
                  <div
                    key={t.title}
                    className="rounded-[12px] border px-2.5 py-2"
                    style={{ background: "var(--popover-card-surface)", borderColor: "var(--card-border)" }}
                  >
                    <div className="flex items-center justify-between gap-1 text-[11px]">
                      <span className="inline-flex items-center gap-1.5 font-semibold" style={{ color: "var(--label-color)" }}>
                        <span className="h-1.5 w-1.5 rounded-full" style={{ background: dot }} />
                        {t.title}
                      </span>
                      {t.ms !== null && (
                        <span
                          className="font-mono-num rounded-full px-1.5 py-0.5 text-[10.5px] font-bold"
                          style={{
                            color: toneColorVar(t.ok ? latencyTone(t.ms) : "neutral"),
                            background: toneSoftBgVar(t.ok ? latencyTone(t.ms) : "neutral"),
                          }}
                        >
                          {t.ms}ms
                        </span>
                      )}
                    </div>
                    <div className="mt-1 flex items-center gap-1.5">
                      <t.icon className="h-3 w-3 shrink-0" style={{ color: dot }} />
                      <span className="font-mono-num truncate text-[12px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                        {t.ip}
                      </span>
                    </div>
                    {t.sub && (
                      <div className="font-mono-num mt-0.5 truncate text-[11px]" style={{ color: "var(--label-color)" }}>
                        {t.sub}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>

            {/* 6 Compact Defense Tiles */}
            <div className="grid grid-cols-2 gap-2">
              {[
                {
                  icon: Globe,
                  title: "时区与语言",
                  value: tzKnown ? `${snapshot.region_short} · en-US` : "时区待确认",
                  ok: tzOK,
                  dim: !tzKnown,
                },
                {
                  icon: KeyRound,
                  title: "Claude 登录",
                  value: !d.oauth_locked ? "未接管" : (shield.aegisStatus?.oauth_takeover ?? true) ? "在 Aegis 打开" : "仅复制链接",
                  ok: d.oauth_locked,
                  dim: false,
                },
                {
                  icon: EyeOff,
                  title: "原版防误触",
                  value: d.original_hidden ? "已安全隐藏" : d.original_app_exposed ? "暴露在桌面" : "无桌面快捷方式",
                  ok: d.original_hidden || !d.original_app_exposed,
                  dim: false,
                },
                {
                  icon: Box,
                  title: "沙盒与隐私",
                  value: d.sandbox_enabled && d.telemetry_disabled ? "已开启" : "部分未启",
                  ok: d.sandbox_enabled && d.telemetry_disabled,
                  dim: false,
                },
                {
                  icon: Monitor,
                  title: "Claude 桌面版",
                  value: d.desktop_pid ? (flags.desktopUnprotected ? `未绑定 · #${d.desktop_pid}` : `保护中 · #${d.desktop_pid}`) : "未运行",
                  ok: !flags.desktopUnprotected,
                  dim: !flags.desktopRunning,
                },
                {
                  icon: Terminal,
                  title: "Claude Code",
                  value: flags.hasUnprotectedCLI
                    ? "发现未保护进程"
                    : flags.hasActiveCLI
                      ? `守护中 · ${(d.active_cli_pids ?? []).length} 进程`
                      : d.cli_ready
                        ? "本地门禁就绪"
                        : "待配置",
                  ok: d.cli_ready && !flags.hasUnprotectedCLI,
                  dim: false,
                },
              ].map((tile) => {
                const t: ShieldTone = tile.dim ? "neutral" : tile.ok ? "good" : "warn";
                return (
                  <div
                    key={tile.title}
                    className="flex items-center gap-2 rounded-[11px] border px-2.5 py-2"
                    style={{ background: "var(--popover-card-surface)", borderColor: "var(--card-border)" }}
                  >
                    <span
                      className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[8px]"
                      style={{ background: toneSoftBgVar(t), color: toneColorVar(t) }}
                    >
                      <tile.icon className="h-3.5 w-3.5" />
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="text-[11px] font-medium" style={{ color: "var(--label-color)" }}>
                        {tile.title}
                      </div>
                      <div
                        className="truncate text-[12px] font-semibold"
                        style={{ color: tile.dim ? "var(--label-color)" : "var(--ink-primary)" }}
                      >
                        {tile.value}
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>

            {/* Weekly Protection Line */}
            <div className="flex items-center gap-1.5 px-1 text-[11.5px] font-medium" style={{ color: "var(--label-color)" }}>
              <Clock className="h-3 w-3" />
              <span>
                {weeklySummary
                  ? weeklySummary.protections > 0
                    ? `本周已自动保护 ${weeklySummary.protections} 次`
                    : "本周暂无需要拦截的风险"
                  : "正在读取防护记录…"}
              </span>
            </div>

            {/* Compact Toggles */}
            <div
              className="divide-y rounded-[12px] border"
              style={{ background: "var(--popover-card-surface)", borderColor: "var(--card-border)" }}
            >
              <div className="flex items-center justify-between px-3 py-2" style={{ borderColor: "var(--divider-color)" }}>
                <span className="inline-flex items-center gap-2 text-[12.5px] font-medium" style={{ color: "var(--ink-primary)" }}>
                  <Zap className="h-3.5 w-3.5" style={{ color: shield.autoKillOnBreach ? "var(--safe-green)" : "var(--label-color)" }} />
                  异常与唤醒自动保护
                </span>
                <ShieldSwitch compact checked={shield.autoKillOnBreach} onChange={shield.toggleAutoKillOnBreach} />
              </div>
              <div className="flex items-center justify-between px-3 py-2">
                <span className="inline-flex items-center gap-2 text-[12.5px] font-medium" style={{ color: "var(--ink-primary)" }}>
                  <Sunrise className="h-3.5 w-3.5" style={{ color: shield.loginAutoStart ? "var(--safe-green)" : "var(--label-color)" }} />
                  {d.daily_patrol_enabled ? "开机自启与每日体检" : "开机自动启动"}
                </span>
                <ShieldSwitch compact checked={shield.loginAutoStart} onChange={() => void shield.toggleLoginAutoStart()} />
              </div>
            </div>

            {/* Action Buttons */}
            <div className="space-y-2">
              <ShieldPrimaryButton
                title={
                  shield.isCheckingLaunch
                    ? "正在检测出口与纯净度…"
                    : flags.desktopRunning
                      ? "切回 Claude 桌面版"
                      : "安全启动 Claude 桌面版"
                }
                icon={flags.desktopRunning ? <Monitor className="h-3.5 w-3.5" /> : <Play className="h-3.5 w-3.5" />}
                isLoading={shield.isCheckingLaunch}
                fullWidth
                height={38}
                onClick={() => void shield.launchClaudeSafe()}
              />
              <div className="flex items-center gap-2">
                <ShieldSecondaryButton
                  title={shield.isOpeningAegis ? "打开中…" : "打开 Aegis"}
                  icon={<Shield className="h-3.5 w-3.5" />}
                  isLoading={shield.isOpeningAegis}
                  fullWidth
                  height={34}
                  onClick={() => void shield.openAegis("https://claude.ai/")}
                />
                <ShieldSecondaryButton
                  title={shield.isRefreshing ? "测速中" : "重新测速"}
                  icon={<RefreshCw className="h-3.5 w-3.5" />}
                  isLoading={shield.isRefreshing}
                  fullWidth
                  height={34}
                  onClick={() => void shield.refreshAll({ full: true, userInitiated: true })}
                />
                {flags.anyClaudeRunning && (
                  <ShieldSecondaryButton
                    title="急停"
                    icon={<StopCircle className="h-3.5 w-3.5" />}
                    tone="danger"
                    fullWidth
                    height={34}
                    onClick={() => void shield.emergencyKillClaude(true)}
                  />
                )}
              </div>
            </div>
          </div>
        ) : (
          /* Purity Tab */
          <div className="space-y-2.5">
            {purity ? (
              <>
                <div
                  className="flex items-center gap-3 rounded-[12px] border p-3"
                  style={{
                    background: "var(--popover-card-surface)",
                    borderColor: toneBorderVar(purityTone(purity.purity_score)),
                  }}
                >
                  <div className="text-center">
                    <div
                      className="font-mono-num text-[22px] font-bold leading-none"
                      style={{ color: toneColorVar(purityTone(purity.purity_score)) }}
                    >
                      {purity.purity_score}
                    </div>
                    <div className="mt-1 text-[11px] font-semibold" style={{ color: "var(--label-color)" }}>
                      {purity.grade}级
                    </div>
                  </div>
                  <div className="min-w-0 flex-1 space-y-0.5">
                    <div className="flex items-center gap-1.5 text-[12px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                      <span>{purity.ip_type}</span>
                      <span
                        className="font-mono-num rounded-full px-1.5 py-0.5 text-[10.5px]"
                        style={{
                          color: purity.region_supported ? "var(--safe-green)" : "var(--danger-red)",
                          background: purity.region_supported ? "var(--safe-green-soft)" : "var(--danger-red-soft)",
                        }}
                      >
                        {purity.country_code}
                      </span>
                    </div>
                    <div
                      className="truncate text-[11.5px] font-semibold"
                      style={{ color: toneColorVar(purityTone(purity.purity_score)) }}
                    >
                      {purity.verdict}
                    </div>
                    <div className="font-mono-num truncate text-[11px]" style={{ color: "var(--label-color)" }}>
                      {purity.asn} · {purity.isp} | 综合风险: {purity.combined_fraud_score ?? "—"}
                    </div>
                  </div>
                </div>

                <div className="grid grid-cols-4 gap-1.5">
                  {[
                    { title: "Claude", value: purity.claude_edge_match ? (purity.claude_colo ?? "一致") : "异常", tone: (purity.claude_edge_match ? "good" : "danger") as ShieldTone },
                    { title: "DNS", value: getDnsCompactLabel(getDnsAuditStatus(purity)), tone: getDnsTone(getDnsAuditStatus(purity)) },
                    { title: "IPv6", value: purity.ipv6_leak ? "泄露" : "已封闭", tone: (purity.ipv6_leak ? "danger" : "good") as ShieldTone },
                    {
                      title: "时区",
                      value: purity.ip_timezone === null ? "待确认" : isTimezoneVerified(purity) ? "一致" : "偏移",
                      tone: (purity.ip_timezone === null ? "warn" : isTimezoneVerified(purity) ? "good" : "warn") as ShieldTone,
                    },
                  ].map((pill) => (
                    <div
                      key={pill.title}
                      className="rounded-[9px] border py-1.5 text-center"
                      style={{ background: toneSoftBgVar(pill.tone), borderColor: toneBorderVar(pill.tone) }}
                    >
                      <div className="text-[10.5px]" style={{ color: "var(--label-color)" }}>
                        {pill.title}
                      </div>
                      <div className="font-mono-num text-[11px] font-bold" style={{ color: toneColorVar(pill.tone) }}>
                        {pill.value}
                      </div>
                    </div>
                  ))}
                </div>

                <div className="max-h-[210px] space-y-1.5 overflow-y-auto pr-0.5">
                  {purity.factors.map((f, idx) => {
                    const fTone: ShieldTone = f.severity === "good" ? "good" : f.severity === "warn" ? "warn" : "danger";
                    const Icon = fTone === "good" ? CheckCircle2 : fTone === "warn" ? AlertTriangle : XOctagon;
                    return (
                      <div
                        key={`${f.title}-${idx}`}
                        className="flex items-start gap-2 rounded-[9px] border px-2.5 py-1.5"
                        style={{ background: "var(--popover-card-surface)", borderColor: "var(--card-border)" }}
                      >
                        <Icon className="mt-0.5 h-3.5 w-3.5 shrink-0" style={{ color: toneColorVar(fTone) }} />
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center justify-between gap-2 text-[11.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                            <span className="truncate">{f.title}</span>
                            {f.penalty < 0 && (
                              <span className="font-mono-num" style={{ color: toneColorVar(fTone) }}>
                                {f.penalty}
                              </span>
                            )}
                          </div>
                          <div className="line-clamp-2 text-[11px]" style={{ color: "var(--label-color)" }}>
                            {f.detail}
                          </div>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </>
            ) : (
              <div
                className="flex flex-col items-center justify-center gap-2 rounded-[12px] border py-12 text-[12px]"
                style={{ background: "var(--popover-card-surface)", borderColor: "var(--card-border)", color: "var(--label-color)" }}
              >
                {shield.isAuditing ? (
                  <>
                    <Loader2 className="h-4 w-4 animate-spin" />
                    <span>正在执行多源 IP 纯净度与防泄露体检…</span>
                  </>
                ) : (
                  <>
                    <SearchCheck className="h-4 w-4" style={{ color: "var(--subtle-label)" }} />
                    <span>尚未生成出口体检报告，点击下方按钮立即体检</span>
                  </>
                )}
              </div>
            )}

            <ShieldSecondaryButton
              title={shield.isAuditing ? "全面体检中…" : "重新全面体检"}
              icon={<SearchCheck className="h-3.5 w-3.5" />}
              isLoading={shield.isAuditing}
              fullWidth
              height={34}
              onClick={() => void shield.refreshPurity(false)}
            />
          </div>
        )}

      </div>

      {/* Pinned Footer Bar */}
      <div
        className="relative flex shrink-0 items-center justify-between gap-2 border-t px-3.5 py-2.5"
        style={{ borderColor: "var(--divider-color)" }}
      >
        <div className="flex items-center gap-2">
          <button type="button" title={shield.updateCheckHelpText} onClick={() => void shield.checkForUpdates(true)} className="font-mono-num text-[11px]" style={{ color: "var(--subtle-label)" }}>
            {APP_SHORT_VERSION}
          </button>
          {shield.firewallStatus?.active && (
            <span className="inline-flex items-center gap-1 text-[11px] font-medium" style={{ color: "var(--safe-green)" }}>
              <ShieldCheck className="h-3 w-3" />
              WFP 防火墙生效
            </span>
          )}
        </div>
        <button
          type="button"
          onClick={() => openConsole(tab === "purity" ? "purity" : "radar")}
          className="inline-flex h-6.5 cursor-pointer items-center gap-1.5 rounded-full border px-2.5 text-[11px] font-semibold"
          style={{
            background: "var(--safe-green-soft)",
            borderColor: "var(--safe-green-border)",
            color: "var(--titanium-accent)",
          }}
        >
          <Monitor className="h-3 w-3" />
          控制台
        </button>
      </div>

      {shield.toastMessage && (
        <div aria-live="polite" className="pointer-events-none absolute inset-x-0 bottom-12 flex justify-center px-3">
          <ShieldToastBanner message={shield.toastMessage} tone={resolveToastTone(shield.toastMessage)} />
        </div>
      )}
    </div>
  );
}
