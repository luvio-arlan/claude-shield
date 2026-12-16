import { useEffect, useMemo } from "react";
import { UpdateHighlights } from "@/components/ui/UpdateHighlights";
import { ArrowDownToLine, ExternalLink, Minimize2, RotateCw } from "lucide-react";
import { soundEngine } from "@/audio/soundEngine";
import { openTrustedGitHubUrl } from "@/state/trustedUrl";
import {
  APP_SHORT_VERSION,
  type AppUpdateInfo,
  type UpdatePhase,
} from "@/types/core";
import {
  ShieldCloseButton,
  ShieldMeterBar,
  ShieldOrbitalSpinner,
  ShieldPrimaryButton,
  ShieldShimmerText,
  type OrbitalSpinnerStatus,
} from "@/components/ui/ShieldPrimitives";

const FALLBACK_RELEASES_URL = "https://github.com/luvio-arlan/claude-shield/releases/latest";
const UPDATE_PROGRESS_GRADIENT = [
  "var(--update-progress-start)",
  "var(--update-progress-end)",
] as const;

interface AppUpdateViewProps {
  phase: UpdatePhase;
  info?: AppUpdateInfo | null;
  currentVersion?: string;
  previewMode?: boolean;
  onMinimize: () => void;
  onRetry?: () => void;
  onOpenReleasePage?: (url: string) => void;
}

function resolveSpinnerStatus(phase: UpdatePhase): OrbitalSpinnerStatus {
  switch (phase.kind) {
    case "installing":
      return "verifying";
    case "upToDate":
      return "complete";
    case "failed":
      return "failed";
    case "available":
      return "idle";
    default:
      return "running";
  }
}

function resolveTitle(phase: UpdatePhase): string {
  switch (phase.kind) {
    case "checking":
      return "正在检查 Claude Shield 更新";
    case "downloading":
      return "正在更新 Claude Shield";
    case "installing":
      return "正在安全安装 Claude Shield";
    case "upToDate":
      return "Claude Shield 已是最新版本";
    case "failed":
      return "更新暂未完成";
    case "available":
      return "发现 Claude Shield 新版本";
    default:
      return "正在更新 Claude Shield";
  }
}

function resolveSubtitle(phase: UpdatePhase): string {
  switch (phase.kind) {
    case "downloading":
      return "更新期间防护网关与规则持续运行，Claude 不会中断";
    case "installing":
      return phase.stage || "正在校验签名并准备安全安装…";
    case "checking":
      return "正在通过加密通道核对官方发布清单…";
    case "upToDate":
      return "当前客户端与防护引擎均已处于最新稳定状态";
    case "failed":
      return phase.message || "更新过程中遇到网络波动，请稍后重试或手动下载最新版本";
    case "available":
      return phase.info.notes_summary || "更新期间防护网关与规则持续运行，Claude 不会中断";
    default:
      return "更新期间防护网关与规则持续运行，Claude 不会中断";
  }
}

export function AppUpdateView({
  phase,
  info,
  currentVersion = APP_SHORT_VERSION,
  previewMode = false,
  onMinimize,
  onRetry,
  onOpenReleasePage,
}: AppUpdateViewProps) {
  const effectiveInfo: AppUpdateInfo | null = useMemo(() => {
    if (phase.kind === "downloading" || phase.kind === "installing" || phase.kind === "available") {
      return phase.info;
    }
    return info ?? null;
  }, [info, phase]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        soundEngine.play("softTap");
        onMinimize();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onMinimize]);

  const spinnerStatus = resolveSpinnerStatus(phase);
  const title = resolveTitle(phase);
  const subtitle = resolveSubtitle(phase);
  const isActiveProgress = phase.kind === "downloading" || phase.kind === "installing";
  const isShimmering =
    phase.kind === "checking" || phase.kind === "downloading" || phase.kind === "installing";
  const isIndeterminate = phase.kind === "checking";

  const progressValue =
    phase.kind === "downloading"
      ? Math.max(0, Math.min(1, phase.progress))
      : phase.kind === "installing" || phase.kind === "upToDate"
        ? 1
        : 0;
  const percentText =
    phase.kind === "checking"
      ? "正在连接…"
      : phase.kind === "installing"
        ? "100%"
        : `${Math.round(progressValue * 100)}%`;

  const releaseUrl = effectiveInfo?.html_url || FALLBACK_RELEASES_URL;
  const targetTag = effectiveInfo?.tag_name
    ? effectiveInfo.tag_name.startsWith("v")
      ? effectiveInfo.tag_name
      : `v${effectiveInfo.tag_name}`
    : null;
  const normalizedCurrent = currentVersion.startsWith("v") ? currentVersion : `v${currentVersion}`;

  const handleOpenExternal = () => {
    soundEngine.play("softTap");
    if (onOpenReleasePage) {
      onOpenReleasePage(releaseUrl);
      return;
    }
    if (typeof window !== "undefined") {
      openTrustedGitHubUrl(releaseUrl);
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={title}
      data-update-phase={phase.kind}
      className="animate-condense-in fixed inset-0 flex flex-col items-center justify-center px-6 py-8"
      style={{
        zIndex: "var(--z-overlay)",
        background: "var(--canvas-bg)",
      }}
    >
      {/* Top-right restrained dismiss / background action */}
      <div className="absolute top-5 right-6 flex items-center gap-2">
        {isActiveProgress && !previewMode ? (
          <button
            type="button"
            onClick={() => {
              soundEngine.play("softTap");
              onMinimize();
            }}
            className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-full border px-3.5 text-[12px] font-medium transition-colors"
            style={{
              background: "var(--card-surface)",
              borderColor: "var(--card-border)",
              color: "var(--label-color)",
              boxShadow: "var(--card-shadow)",
            }}
          >
            <Minimize2 className="h-3.5 w-3.5" />
            <span>后台继续</span>
          </button>
        ) : (
          <ShieldCloseButton
            size={30}
            ariaLabel="关闭更新视图"
            onClick={onMinimize}
          />
        )}
      </div>

      {/* Centered minimalist vertical composition */}
      <div className="flex w-full max-w-[420px] flex-col items-center text-center">
        <ShieldOrbitalSpinner size={56} status={spinnerStatus} />

        <h2 className="mt-7 text-[20px] font-semibold tracking-[-0.015em] leading-snug">
          <ShieldShimmerText active={isShimmering}>{title}</ShieldShimmerText>
        </h2>

        <p
          className="mt-2.5 max-w-[368px] text-[13.5px] leading-relaxed"
          style={{
            color: phase.kind === "failed" ? "var(--danger-red)" : "var(--label-color)",
          }}
        >
          {subtitle}
        </p>

        {phase.kind === "available" && <UpdateHighlights highlights={phase.info.highlights} />}
        {targetTag && (
          <div
            className="font-mono-num mt-2 text-[11.5px] font-medium tracking-[0.01em]"
            style={{ color: "var(--subtle-label)" }}
          >
            {normalizedCurrent} → {targetTag}
          </div>
        )}

        {/* 332px x 8px capsule shimmer progress bar */}
        {phase.kind !== "failed" && (
          <div className="mt-7 w-full max-w-[332px]">
            <ShieldMeterBar
              value={progressValue}
              height={8}
              shimmer={isActiveProgress || isIndeterminate}
              indeterminate={isIndeterminate}
              gradient={
                phase.kind === "upToDate"
                  ? ["var(--safe-green)", "var(--safe-green)"]
                  : UPDATE_PROGRESS_GRADIENT
              }
              glow={phase.kind === "upToDate" ? undefined : "var(--update-progress-glow)"}
            />
          </div>
        )}

        {/* Centered tabular-nums percentage */}
        {phase.kind !== "failed" && (
          <div
            className="font-mono-num mt-3.5 text-[14px] font-medium"
            style={{ color: "var(--ink-primary)" }}
          >
            {percentText}
          </div>
        )}

        {/* Retry primary CTA in failed state */}
        {phase.kind === "failed" && onRetry && (
          <div className="mt-7">
            <ShieldPrimaryButton
              title="重试更新"
              icon={<RotateCw className="h-3.5 w-3.5" />}
              height={36}
              onClick={onRetry}
            />
          </div>
        )}

        {/* Available state direct install trigger if opened manually */}
        {phase.kind === "available" && onRetry && (
          <div className="mt-6">
            <ShieldPrimaryButton
              title="立即下载并安装"
              icon={<ArrowDownToLine className="h-3.5 w-3.5" />}
              height={36}
              onClick={onRetry}
            />
          </div>
        )}

        {/* Bottom underlined link: download latest release */}
        <button
          type="button"
          onClick={handleOpenExternal}
          className="mt-5 inline-flex cursor-pointer items-center gap-1 text-[13px] font-medium underline underline-offset-4 transition-opacity hover:opacity-80"
          style={{ color: "var(--subtle-label)" }}
        >
          <span>下载最新版本</span>
          <ExternalLink className="h-3 w-3 opacity-70" />
        </button>
      </div>
    </div>
  );
}
