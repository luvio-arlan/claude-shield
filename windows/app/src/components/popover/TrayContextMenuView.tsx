import {
  ArrowDownCircle,
  Compass,
  Hand,
  Loader2,
  Monitor,
  PlayCircle,
  Power,
  RefreshCw,
  SearchCheck,
  ShieldCheck,
} from "lucide-react";
import { useEffect, type ReactNode } from "react";
import { soundEngine } from "@/audio/soundEngine";
import { getShieldBridge } from "@/bridge/tauri";
import { useShield } from "@/state/useShield";
import { APP_SHORT_VERSION } from "@/types/core";
import { computeTelemetryFlags, latencyTone, purityTone, resolveShieldStatusPresentation } from "@/types/helpers";
import { profileColorVar, toneBorderVar, toneColorVar, toneSoftBgVar } from "@/components/ui/toneStyles";

function MenuRow({
  icon,
  title,
  tint,
  badge,
  danger = false,
  loading = false,
  onClick,
}: {
  icon: ReactNode;
  title: string;
  tint: string;
  badge?: { text: string; color: string };
  danger?: boolean;
  loading?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      disabled={loading}
      onClick={() => {
        soundEngine.play("softTap");
        onClick();
      }}
      className="shield-interactive-row flex w-full cursor-pointer items-center gap-2 rounded-[8px] px-2 py-1.5 text-left disabled:opacity-60"
      style={{
        color: danger ? "var(--danger-red)" : "var(--ink-primary)",
        background: danger ? "var(--danger-red-soft)" : "transparent",
      }}
    >
      <span
        className="flex h-5.5 w-5.5 shrink-0 items-center justify-center rounded-[6.5px]"
        style={{
          background: danger ? "var(--danger-red-soft)" : "var(--recessed-tray)",
          color: danger ? "var(--danger-red)" : tint,
        }}
      >
        {loading ? <Loader2 className="h-3 w-3 animate-spin" /> : icon}
      </span>
      <span className="min-w-0 flex-1 truncate text-[12.5px] font-medium">{title}</span>
      {badge && !loading && (
        <span
          className="font-mono-num shrink-0 rounded-full px-1.5 py-0.5 text-[10.5px] font-semibold"
          style={{ color: badge.color, background: "var(--recessed-tray)" }}
        >
          {badge.text}
        </span>
      )}
    </button>
  );
}

export function TrayContextMenuView({
  onQuit,
}: {
  onQuit?: () => void;
}) {
  const shield = useShield();
  const bridge = getShieldBridge();
  const { snapshot, purity, profileStore } = shield;
  const flags = computeTelemetryFlags(snapshot);
  const isInitialLoading = snapshot.expected_ip === "检测中...";
  const status = resolveShieldStatusPresentation(snapshot, flags, shield.networkPhase, shield.gateStatus);
  const statusTone = status.tone;
  const statusTitle = status.trayTitle;
  const displayPurity =
    purity && !isInitialLoading && snapshot.expected_ip !== "未配置" && purity.exit_ip === snapshot.expected_ip
      ? purity
      : null;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        void bridge.window_hide();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [bridge]);

  const bestLatency = snapshot.api_latency.warm_rtt_ms;
  const activeSpace =
    profileStore && profileStore.profiles.length > 1
      ? profileStore.profiles.find((p) => p.id === profileStore.active_profile_id) ?? null
      : null;

  return (
    <div
      className="w-[256px] overflow-hidden rounded-[12px] border"
      style={{
        background: "var(--popover-glass-wash)",
        borderColor: "var(--card-border)",
        boxShadow: "var(--modal-shadow)",
      }}
    >
      {/* Status Header */}
      <div className="p-2.5 pb-2">
        <div
          className="space-y-1.5 rounded-[11px] border px-2.5 py-2"
          style={{
            background: `linear-gradient(135deg, ${toneSoftBgVar(statusTone)}, var(--popover-card-surface) 60%)`,
            borderColor: toneBorderVar(statusTone),
          }}
        >
          <div className="flex items-center justify-between gap-1.5">
            <span className="inline-flex items-center gap-1.5 text-[13px] font-bold" style={{ color: "var(--ink-primary)" }}>
              <span className="h-2 w-2 rounded-full" style={{ background: toneColorVar(statusTone) }} />
              {statusTitle}
            </span>
            {displayPurity ? (
              <span
                className="font-mono-num rounded-full px-1.5 py-0.5 text-[10.5px] font-bold"
                style={{
                  color: toneColorVar(purityTone(displayPurity.purity_score)),
                  background: toneSoftBgVar(purityTone(displayPurity.purity_score)),
                }}
              >
                {displayPurity.grade} · {displayPurity.purity_score}
              </span>
            ) : bestLatency !== null ? (
              <span
                className="font-mono-num rounded-full px-1.5 py-0.5 text-[10.5px] font-bold"
                style={{
                  color: toneColorVar(latencyTone(bestLatency)),
                  background: toneSoftBgVar(latencyTone(bestLatency)),
                }}
              >
                {bestLatency}ms
              </span>
            ) : null}
          </div>

          <div className="flex items-center justify-between gap-1 text-[11px]">
            <span className="font-mono-num truncate" style={{ color: "var(--label-color)" }}>
              {isInitialLoading ? "正在检测网络出口…" : `${snapshot.region_short} · ${snapshot.expected_ip}`}
            </span>
            {displayPurity && bestLatency !== null && (
              <span
                className="font-mono-num shrink-0 font-semibold"
                style={{ color: toneColorVar(latencyTone(bestLatency)) }}
              >
                {bestLatency}ms
              </span>
            )}
          </div>

          {activeSpace && (
            <span
              className="inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-[11px] font-semibold"
              style={{
                background: "var(--recessed-tray)",
                borderColor: "var(--card-border)",
                color: "var(--ink-primary)",
              }}
            >
              <span className="h-1.5 w-1.5 rounded-full" style={{ background: profileColorVar(activeSpace.color) }} />
              {activeSpace.name}
            </span>
          )}
        </div>
      </div>

      <div className="mx-3 h-px" style={{ background: "var(--divider-color)" }} />

      {/* Quick Entry */}
      <div className="space-y-0.5 p-1.5">
        <div className="px-2 py-0.5 text-[10.5px] font-semibold" style={{ color: "var(--subtle-label)" }}>
          快捷入口
        </div>
        <MenuRow
          icon={<Monitor className="h-3 w-3" />}
          title="打开控制台"
          tint="var(--titanium-accent)"
          onClick={() => void bridge.window_open_console({ section: "radar" })}
        />
        <MenuRow
          icon={<PlayCircle className="h-3 w-3" />}
          title={flags.desktopRunning ? "切回 Claude 桌面版" : "安全启动 Claude 桌面版"}
          tint="var(--safe-green)"
          onClick={() => void shield.launchClaudeSafe()}
        />
        <MenuRow
          icon={<Compass className="h-3 w-3" />}
          title="打开 Aegis 浏览器"
          tint="var(--titanium-accent)"
          onClick={() => void shield.openAegis("https://claude.ai/")}
        />
      </div>

      <div className="mx-3 h-px" style={{ background: "var(--divider-color)" }} />

      {/* Operations */}
      <div className="space-y-0.5 p-1.5">
        <div className="px-2 py-0.5 text-[10.5px] font-semibold" style={{ color: "var(--subtle-label)" }}>
          常用运维
        </div>
        <MenuRow
          icon={<RefreshCw className="h-3 w-3" />}
          title={shield.isRefreshing ? "正在测速与校验…" : "重新测速与校验"}
          tint="var(--label-color)"
          loading={shield.isRefreshing}
          onClick={() => void shield.refreshAll({ full: true, userInitiated: true })}
        />
        <MenuRow
          icon={<SearchCheck className="h-3 w-3" />}
          title="网络体检"
          tint="var(--label-color)"
          badge={
            displayPurity
              ? { text: `${displayPurity.purity_score}分 · ${displayPurity.grade}`, color: toneColorVar(purityTone(displayPurity.purity_score)) }
              : undefined
          }
          onClick={() => void bridge.window_open_console({ section: "purity" })}
        />
        <MenuRow
          icon={<ArrowDownCircle className="h-3 w-3" />}
          title={shield.availableUpdate ? (shield.availableUpdate.download_url ? "立即更新" : "前往下载") : "检查更新"}
          tint={shield.availableUpdate ? "var(--safe-green)" : "var(--label-color)"}
          badge={
            shield.availableUpdate
              ? { text: shield.availableUpdate.tag_name, color: "var(--safe-green)" }
              : shield.updatePhase.kind === "upToDate"
                ? { text: "已是最新", color: "var(--safe-green)" }
                : undefined
          }
          onClick={() => {
            if (shield.availableUpdate) void shield.installUpdate(shield.availableUpdate);
            else void shield.checkForUpdates(true);
          }}
        />
        {flags.anyClaudeRunning && (
          <MenuRow
            icon={<Hand className="h-3 w-3" />}
            title="急停所有 Claude 进程"
            tint="var(--danger-red)"
            danger
            onClick={() => void shield.emergencyKillClaude(true)}
          />
        )}
      </div>

      <div className="mx-3 h-px" style={{ background: "var(--divider-color)" }} />

      {/* Quit & Footer */}
      <div className="space-y-1.5 p-1.5 pb-2.5">
        <MenuRow
          icon={<Power className="h-3 w-3" />}
          title="退出 Claude Shield"
          tint="var(--label-color)"
          onClick={() => {
            if (onQuit) onQuit();
            else void bridge.window_hide();
          }}
        />
        <div className="flex items-center justify-between px-2 text-[11px]">
          <span className="font-mono-num" style={{ color: "var(--subtle-label)" }}>
            {APP_SHORT_VERSION}
          </span>
          {shield.firewallStatus?.active && (
            <span className="inline-flex items-center gap-1 font-medium" style={{ color: "var(--safe-green)" }}>
              <ShieldCheck className="h-3 w-3" />
              WFP 生效
            </span>
          )}
        </div>
      </div>
    </div>
  );
}
