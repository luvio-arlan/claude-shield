import { useId, type ReactNode } from "react";
import { AlertTriangle, Check, Loader2, Trash2, X } from "lucide-react";
import { soundEngine } from "@/audio/soundEngine";
import type { IdentityProfile, ShieldTone } from "@/types/core";
import { toneBorderVar, toneChipStyle, toneColorVar, toneSoftBgVar } from "./toneStyles";

export function ShieldCard({
  children,
  className = "",
  padding = "p-5",
  tintBorder,
}: {
  children: ReactNode;
  className?: string;
  padding?: string;
  tintBorder?: string;
}) {
  return (
    <div
      className={`shield-card w-full ${padding} ${className}`}
      style={tintBorder ? { borderColor: tintBorder } : undefined}
    >
      {children}
    </div>
  );
}

export function ShieldStatusLine({
  tone,
  text,
  className = "",
}: {
  tone: ShieldTone;
  text: string;
  className?: string;
}) {
  return (
    <span className={`inline-flex items-center gap-1.5 text-[13px] font-medium ${className}`} style={{ color: "var(--label-color)" }}>
      <span
        className="inline-block h-2 w-2 shrink-0 rounded-full"
        style={{
          background: toneColorVar(tone),
          boxShadow: `0 0 6px ${toneSoftBgVar(tone)}`,
        }}
      />
      <span className="truncate">{text}</span>
    </span>
  );
}

export function ShieldChip({
  text,
  icon,
  tone = "neutral",
  bold = false,
  className = "",
}: {
  text: string;
  icon?: ReactNode;
  tone?: ShieldTone;
  bold?: boolean;
  className?: string;
}) {
  return (
    <span
      className={`inline-flex h-[25px] items-center gap-1.5 rounded-full border px-2.5 text-[12px] font-semibold leading-none whitespace-nowrap ${className}`}
      style={toneChipStyle(tone, bold)}
    >
      {icon}
      <span>{text}</span>
    </span>
  );
}

export function ShieldTitleBadge({
  text,
  tone = "neutral",
  dot = true,
  className = "",
}: {
  text: string;
  tone?: ShieldTone;
  dot?: boolean;
  className?: string;
}) {
  const color = tone === "neutral" ? "var(--label-color)" : toneColorVar(tone);
  const bg = tone === "neutral" ? "var(--recessed-tray)" : toneSoftBgVar(tone);
  const border = tone === "neutral" ? "var(--card-border)" : toneBorderVar(tone);
  return (
    <span
      className={`inline-flex h-[20px] items-center gap-1.5 rounded-full border px-2 text-[11.5px] font-semibold leading-none whitespace-nowrap ${className}`}
      style={{ color, background: bg, borderColor: border }}
    >
      {dot && <span className="h-[5px] w-[5px] shrink-0 rounded-full" style={{ background: color }} />}
      <span>{text}</span>
    </span>
  );
}

export function ShieldSwitch({
  checked,
  onChange,
  compact = false,
  disabled = false,
  ariaLabel,
}: {
  checked: boolean;
  onChange: () => void;
  compact?: boolean;
  disabled?: boolean;
  ariaLabel?: string;
}) {
  const trackW = compact ? 34 : 44;
  const trackH = compact ? 20 : 25;
  const thumb = compact ? 16 : 21;
  const offset = checked ? trackW - thumb - 2 : 2;

  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel ?? (checked ? "已开启" : "已关闭")}
      disabled={disabled}
      onClick={() => {
        soundEngine.play(checked ? "toggleOff" : "toggleOn");
        onChange();
      }}
      className="relative inline-flex shrink-0 cursor-pointer items-center rounded-full transition-colors duration-200 disabled:cursor-not-allowed disabled:opacity-50"
      style={{
        width: trackW,
        height: trackH,
        background: checked ? "var(--safe-green)" : "var(--switch-track-off)",
      }}
    >
      <span
        className="pointer-events-none block rounded-full shadow-sm transition-transform duration-200"
        style={{
          width: thumb,
          height: thumb,
          background: "var(--switch-thumb)",
          transform: `translateX(${offset}px)`,
        }}
      />
    </button>
  );
}

export function ShieldPrimaryButton({
  title,
  icon,
  isLoading = false,
  disabled = false,
  fullWidth = false,
  height = 38,
  onClick,
  titleAttr,
}: {
  title: string;
  icon?: ReactNode;
  isLoading?: boolean;
  disabled?: boolean;
  fullWidth?: boolean;
  height?: number;
  onClick: () => void;
  titleAttr?: string;
}) {
  return (
    <button
      type="button"
      disabled={disabled || isLoading}
      title={titleAttr}
      onClick={() => {
        soundEngine.play("primaryTap");
        onClick();
      }}
      className={`shield-primary-btn inline-flex cursor-pointer items-center justify-center gap-1.5 px-4 text-[13.5px] font-medium whitespace-nowrap disabled:cursor-not-allowed disabled:opacity-45 ${fullWidth ? "w-full" : ""}`}
      style={{ height }}
    >
      {isLoading ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : icon}
      <span>{title}</span>
    </button>
  );
}

export function ShieldSecondaryButton({
  title,
  icon,
  tone = "neutral",
  isLoading = false,
  disabled = false,
  fullWidth = false,
  height = 36,
  onClick,
  titleAttr,
}: {
  title: string;
  icon?: ReactNode;
  tone?: ShieldTone;
  isLoading?: boolean;
  disabled?: boolean;
  fullWidth?: boolean;
  height?: number;
  onClick: () => void;
  titleAttr?: string;
}) {
  const toneStyle =
    tone === "danger"
      ? { color: "var(--danger-red)", borderColor: "var(--danger-red-border)", background: "var(--danger-red-soft)" }
      : tone === "warn"
        ? { color: "var(--warn-amber)", borderColor: "var(--warn-amber-border)", background: "var(--warn-amber-soft)" }
        : tone === "good"
          ? { color: "var(--safe-green)", borderColor: "var(--safe-green-border)", background: "var(--safe-green-soft)" }
          : undefined;

  return (
    <button
      type="button"
      disabled={disabled || isLoading}
      title={titleAttr}
      onClick={() => {
        soundEngine.play("softTap");
        onClick();
      }}
      className={`shield-secondary-btn inline-flex cursor-pointer items-center justify-center gap-1.5 px-3.5 text-[13px] font-semibold whitespace-nowrap disabled:cursor-not-allowed disabled:opacity-45 ${fullWidth ? "w-full" : ""}`}
      style={{ height, ...toneStyle }}
    >
      {isLoading ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : icon}
      <span>{title}</span>
    </button>
  );
}

export function ShieldGhostButton({
  title,
  icon,
  tone = "neutral",
  disabled = false,
  onClick,
  titleAttr,
}: {
  title: string;
  icon?: ReactNode;
  tone?: ShieldTone;
  disabled?: boolean;
  onClick: () => void;
  titleAttr?: string;
}) {
  const color =
    tone === "danger"
      ? "var(--danger-red)"
      : tone === "warn"
        ? "var(--warn-amber)"
        : "var(--label-color)";

  return (
    <button
      type="button"
      disabled={disabled}
      title={titleAttr}
      onClick={() => {
        soundEngine.play("softTap");
        onClick();
      }}
      className="shield-ghost-btn inline-flex h-[34px] cursor-pointer items-center justify-center gap-1.5 px-3 text-[13px] font-medium whitespace-nowrap disabled:cursor-not-allowed disabled:opacity-45"
      style={{ color }}
    >
      {icon}
      <span>{title}</span>
    </button>
  );
}

export function ShieldCloseButton({
  onClick,
  size = 26,
  ariaLabel = "关闭",
  disabled = false,
}: {
  onClick: () => void;
  size?: number;
  ariaLabel?: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      aria-label={ariaLabel}
      title={ariaLabel}
      disabled={disabled}
      onClick={() => {
        soundEngine.play("softTap");
        onClick();
      }}
      className="inline-flex shrink-0 cursor-pointer items-center justify-center rounded-full transition-colors hover:bg-[var(--recessed-hover)] hover:text-[var(--ink-primary)] disabled:opacity-35"
      style={{
        width: size,
        height: size,
        background: "var(--recessed-tray)",
        color: "var(--subtle-label)",
      }}
    >
      <X style={{ width: Math.max(11, size * 0.46), height: Math.max(11, size * 0.46) }} />
    </button>
  );
}

export function ShieldTextField({
  value,
  onChange,
  placeholder,
  mono = true,
  height = 38,
  className = "",
  ariaLabel,
}: {
  value: string;
  onChange: (next: string) => void;
  placeholder: string;
  mono?: boolean;
  height?: number;
  className?: string;
  ariaLabel?: string;
}) {
  return (
    <input
      type="text"
      value={value}
      aria-label={ariaLabel ?? placeholder}
      onChange={(e) => onChange(e.target.value)}
      placeholder={placeholder}
      className={`w-full rounded-[10px] border border-[var(--card-border)] px-3 text-[13.5px] font-medium transition-colors focus:border-[var(--titanium-accent)] ${mono ? "font-mono-num" : ""} ${className}`}
      style={{
        height,
        background: "var(--input-surface)",
        color: "var(--ink-primary)",
      }}
    />
  );
}

interface SegmentItem<T extends string> {
  id: T;
  title: string;
  icon?: ReactNode;
  badge?: string;
  badgeColor?: string;
}

export function ShieldSegmentedControl<T extends string>({
  items,
  value,
  onChange,
  fullWidth = false,
  height = 30,
}: {
  items: SegmentItem<T>[];
  value: T;
  onChange: (id: T) => void;
  fullWidth?: boolean;
  height?: number;
}) {
  return (
    <div
      role="group"
      className={`inline-flex items-center gap-0.5 rounded-[10px] border p-[3px] ${fullWidth ? "w-full" : ""}`}
      style={{
        background: "var(--recessed-tray)",
        borderColor: "var(--card-border)",
      }}
    >
      {items.map((item) => {
        const active = item.id === value;
        return (
          <button
            key={item.id}
            type="button"
            aria-pressed={active}
            onClick={() => {
              if (!active) soundEngine.play("softTap");
              onChange(item.id);
            }}
            className={`inline-flex cursor-pointer items-center justify-center gap-1.5 rounded-[8px] px-2.5 text-[12px] transition-all whitespace-nowrap ${fullWidth ? "flex-1" : ""}`}
            style={{
              height,
              background: active ? "var(--active-segment-fill)" : "transparent",
              color: active ? "var(--ink-primary)" : "var(--label-color)",
              fontWeight: active ? 600 : 500,
              boxShadow: active ? "var(--card-shadow)" : "none",
            }}
          >
            {item.icon}
            <span>{item.title}</span>
            {item.badge && (
              <span
                className="font-mono-num rounded-full px-1.5 py-0.5 text-[11px] font-bold leading-none"
                style={{
                  color: item.badgeColor ?? "var(--label-color)",
                  background: "var(--recessed-tray)",
                }}
              >
                {item.badge}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}

export function ShieldToastBanner({
  message,
  tone = "good",
  onDismiss,
}: {
  message: string;
  tone?: ShieldTone;
  onDismiss?: () => void;
}) {
  return (
    <div
      role="status"
      className="animate-condense-in inline-flex max-w-[440px] items-center gap-2 rounded-full border px-4 py-2.5 text-[13px] font-medium"
      style={{
        zIndex: "var(--z-toast)",
        background: "var(--toast-surface)",
        color: "var(--toast-ink)",
        borderColor: "var(--card-border)",
        boxShadow: "var(--modal-shadow)",
      }}
    >
      <span
        className="h-2 w-2 shrink-0 rounded-full"
        style={{ background: toneColorVar(tone) }}
      />
      <span className="truncate">{message}</span>
      {onDismiss && (
        <button
          type="button"
          onClick={onDismiss}
          aria-label="关闭提示"
          className="ml-1 opacity-70 hover:opacity-100"
        >
          <X className="h-3 w-3" />
        </button>
      )}
    </div>
  );
}

export function ShieldMeterBar({
  value,
  color = "var(--safe-green)",
  height = 6,
  shimmer = false,
  indeterminate = false,
  gradient,
  glow,
}: {
  value: number;
  color?: string;
  height?: number;
  shimmer?: boolean;
  indeterminate?: boolean;
  gradient?: readonly [string, string];
  glow?: string;
}) {
  const clamped = Math.max(0, Math.min(1, Number.isFinite(value) ? value : 0));
  const pct = clamped === 0 ? 0 : Math.max(4, Math.min(100, Math.round(clamped * 100)));
  const fillBg = gradient ? `linear-gradient(90deg, ${gradient[0]}, ${gradient[1]})` : color;

  return (
    <div
      className="relative w-full overflow-hidden rounded-full"
      style={{ height, background: "var(--recessed-tray)" }}
    >
      {indeterminate ? (
        <div
          className={`shield-meter-indeterminate h-full rounded-full ${shimmer ? "shield-meter-shimmer" : ""}`}
          style={{
            background: fillBg,
            boxShadow: glow,
          }}
        />
      ) : (
        <div
          className={`relative h-full rounded-full transition-all duration-300 ${shimmer && pct > 0 ? "shield-meter-shimmer" : ""}`}
          style={{
            width: `${pct}%`,
            background: fillBg,
            boxShadow: pct > 0 ? glow : undefined,
          }}
        >
          {glow && pct > 0 && pct < 100 && (
            <span
              aria-hidden="true"
              className="pointer-events-none absolute top-1/2 right-0 h-full w-3 -translate-y-1/2 rounded-full"
              style={{
                background: gradient ? gradient[1] : color,
                boxShadow: glow,
              }}
            />
          )}
        </div>
      )}
    </div>
  );
}

export type OrbitalSpinnerStatus = "running" | "verifying" | "complete" | "failed" | "idle";

export function ShieldOrbitalSpinner({
  size = 56,
  status = "running",
}: {
  size?: number;
  status?: OrbitalSpinnerStatus;
}) {
  const uid = useId();
  const isSpinning = status === "running" || status === "verifying";
  const headColor =
    status === "complete"
      ? "var(--safe-green)"
      : status === "failed"
        ? "var(--danger-red)"
        : "var(--update-ring-head)";
  const trackColor =
    status === "complete"
      ? "var(--safe-green-soft)"
      : status === "failed"
        ? "var(--danger-red-soft)"
        : "var(--update-ring-track)";
  const auraSize = Math.round(size * 1.85);

  return (
    <div
      className="relative inline-flex shrink-0 items-center justify-center"
      style={{ width: size, height: size }}
      data-orbital-status={status}
    >
      {/* Subtle breathing aura */}
      {status !== "idle" && (
        <span
          aria-hidden="true"
          className={`pointer-events-none absolute rounded-full ${isSpinning ? "shield-orbital-aura" : ""}`}
          style={{
            width: auraSize,
            height: auraSize,
            background:
              status === "complete"
                ? "var(--safe-green-soft)"
                : status === "failed"
                  ? "var(--danger-red-soft)"
                  : "var(--update-aura-glow)",
            filter: status === "complete" || status === "failed" ? "blur(14px)" : undefined,
            opacity: status === "complete" || status === "failed" ? 0.55 : 1,
          }}
        />
      )}

      <svg
        width={size}
        height={size}
        viewBox="0 0 56 56"
        fill="none"
        aria-hidden="true"
        className="relative overflow-visible"
      >
        <defs>
          <linearGradient id={`${uid}-arc`} x1="28" y1="4" x2="28" y2="52" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor={headColor} stopOpacity="1" />
            <stop offset="68%" stopColor={headColor} stopOpacity="0.88" />
            <stop offset="100%" stopColor={headColor} stopOpacity="0.08" />
          </linearGradient>
        </defs>

        {/* Base orbital ring */}
        <circle
          cx="28"
          cy="28"
          r="23"
          stroke={trackColor}
          strokeWidth="2.1"
        />

        {/* Rotating comet-tail orbital arc */}
        {isSpinning ? (
          <g className="shield-orbital-arc">
            <circle
              cx="28"
              cy="28"
              r="23"
              stroke={`url(#${uid}-arc)`}
              strokeWidth="2.4"
              strokeLinecap="round"
              strokeDasharray="66 80"
              strokeDashoffset="14"
            />
          </g>
        ) : (
          <circle
            cx="28"
            cy="28"
            r="23"
            stroke={headColor}
            strokeWidth="2.2"
          />
        )}

        {/* Center core dot when spinning or calmly awaiting action */}
        {(isSpinning || status === "idle") && (
          <circle
            cx="28"
            cy="28"
            r={status === "verifying" ? 7.2 : status === "idle" ? 5.6 : 6.6}
            fill={headColor}
            className={isSpinning ? "shield-orbital-core" : undefined}
          />
        )}
      </svg>

      {status === "complete" && (
        <Check
          className="absolute"
          style={{ width: size * 0.38, height: size * 0.38, color: "var(--safe-green)" }}
          strokeWidth={2.5}
        />
      )}
      {status === "failed" && (
        <AlertTriangle
          className="absolute"
          style={{ width: size * 0.36, height: size * 0.36, color: "var(--danger-red)" }}
          strokeWidth={2.2}
        />
      )}
    </div>
  );
}

export function ShieldShimmerText({
  children,
  active = true,
  className = "",
}: {
  children: ReactNode;
  active?: boolean;
  className?: string;
}) {
  return (
    <span
      className={`${active ? "shield-shimmer-text" : ""} ${className}`.trim()}
      style={active ? undefined : { color: "var(--ink-primary)" }}
    >
      {children}
    </span>
  );
}

export function ShieldSkeleton({
  height = 14,
  width,
  rounded = 6,
}: {
  height?: number;
  width?: number | string;
  rounded?: number;
}) {
  return (
    <div
      className="animate-skeleton"
      style={{
        height,
        width: width ?? "100%",
        borderRadius: rounded,
        background: "var(--recessed-tray)",
      }}
    />
  );
}

export function ShieldEmptyState({
  icon,
  title,
  detail,
  actionTitle,
  onAction,
}: {
  icon: ReactNode;
  title: string;
  detail: string;
  actionTitle?: string;
  onAction?: () => void;
}) {
  return (
    <div className="flex w-full flex-col items-center justify-center gap-3 px-5 py-8 text-center">
      <div
        className="flex h-12 w-12 items-center justify-center rounded-full"
        style={{ background: "var(--recessed-tray)", color: "var(--titanium-accent)" }}
      >
        {icon}
      </div>
      <div className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
        {title}
      </div>
      <p className="max-w-[360px] text-[13px] leading-relaxed" style={{ color: "var(--label-color)" }}>
        {detail}
      </p>
      {actionTitle && onAction && (
        <div className="pt-1">
          <ShieldSecondaryButton title={actionTitle} onClick={onAction} />
        </div>
      )}
    </div>
  );
}

function bannerColors(tone: ShieldTone) {
  return {
    background: tone === "warn" ? "var(--amber-banner-bg)" : tone === "danger" ? "var(--danger-banner-bg)" : toneSoftBgVar(tone),
    borderColor: tone === "warn" ? "var(--amber-banner-border)" : tone === "danger" ? "var(--danger-banner-border)" : toneBorderVar(tone),
  };
}

export function ShieldAnnouncementBanner({
  icon,
  title,
  detail,
  tone = "warn",
  actionTitle,
  isBusy = false,
  onAction,
  onDismiss,
}: {
  icon: ReactNode;
  title: string;
  detail: string;
  tone?: ShieldTone;
  actionTitle?: string;
  isBusy?: boolean;
  onAction?: () => void;
  onDismiss?: () => void;
}) {
  return (
    <div className="flex items-center gap-3.5 rounded-[14px] border px-4 py-3" style={bannerColors(tone)}>
      <div
        className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[10px]"
        style={{ background: toneSoftBgVar(tone), color: toneColorVar(tone) }}
      >
        {icon}
      </div>
      <div className="min-w-0 flex-1">
        <div className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>{title}</div>
        <div className="mt-0.5 whitespace-pre-line text-[12px] leading-relaxed" style={{ color: "var(--label-color)" }}>{detail}</div>
      </div>
      {isBusy ? (
        <Loader2 className="h-4 w-4 animate-spin" style={{ color: "var(--label-color)" }} />
      ) : (
        actionTitle && onAction && <ShieldPrimaryButton title={actionTitle} height={32} onClick={onAction} />
      )}
      {onDismiss && <ShieldCloseButton size={24} onClick={onDismiss} ariaLabel="暂时关闭" />}
    </div>
  );
}

export function SpaceDeleteConfirmBanner({
  target, profiles, activeId, onCancel, onSwitch, onConfirm,
}: {
  target: IdentityProfile; profiles: IdentityProfile[]; activeId?: string;
  onCancel: () => void; onSwitch: (fallbackId: string) => void; onConfirm: () => void;
}) {
  const isActive = target.id === activeId;
  const fallback = profiles.find((p) => p.is_primary && p.id !== target.id) ?? profiles.find((p) => p.id !== target.id);
  const tone: ShieldTone = isActive ? "warn" : "danger";
  return (
    <div className="flex flex-wrap items-center gap-2.5 rounded-[12px] border px-3.5 py-2.5 text-[12px]" style={bannerColors(tone)}>
      <span className="shrink-0" style={{ color: toneColorVar(tone) }}>
        {isActive ? <AlertTriangle className="h-3.5 w-3.5" /> : <Trash2 className="h-3.5 w-3.5" />}
      </span>
      <span className="min-w-0 flex-1 font-medium" style={{ color: "var(--ink-primary)" }}>
        {isActive ? `「${target.name}」正在使用中，删除前需先切换到其他空间。` : `删除「${target.name}」？登录与 Aegis 数据会一并清除，无法恢复。`}
      </span>
      <div className="flex items-center gap-2">
        <ShieldGhostButton title="取消" onClick={onCancel} />
        {isActive
          ? fallback && <ShieldSecondaryButton title="切回主空间" height={28} onClick={() => onSwitch(fallback.id)} />
          : <ShieldSecondaryButton title="确认删除" tone="danger" height={28} onClick={onConfirm} />}
      </div>
    </div>
  );
}
