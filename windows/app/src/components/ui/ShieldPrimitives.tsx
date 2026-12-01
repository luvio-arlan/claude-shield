import type { ReactNode } from "react";
import { Loader2, X } from "lucide-react";
import { soundEngine } from "@/audio/soundEngine";
import type { ShieldTone } from "@/types/core";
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
      className="inline-flex shrink-0 cursor-pointer items-center justify-center rounded-full transition-colors disabled:opacity-35"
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
      className={`w-full rounded-[10px] border px-3 text-[13.5px] font-medium outline-none transition-colors ${mono ? "font-mono-num" : ""} ${className}`}
      style={{
        height,
        background: "var(--input-surface)",
        color: "var(--ink-primary)",
        borderColor: "var(--card-border)",
      }}
    />
  );
}

export interface SegmentItem<T extends string> {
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
}: {
  value: number;
  color?: string;
  height?: number;
}) {
  const pct = Math.max(4, Math.min(100, Math.round(value * 100)));
  return (
    <div
      className="w-full overflow-hidden rounded-full"
      style={{ height, background: "var(--recessed-tray)" }}
    >
      <div
        className="h-full rounded-full transition-all duration-300"
        style={{ width: `${pct}%`, background: color }}
      />
    </div>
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
  const bg =
    tone === "warn"
      ? "var(--amber-banner-bg)"
      : tone === "danger"
        ? "var(--danger-banner-bg)"
        : toneSoftBgVar(tone);
  const border =
    tone === "warn"
      ? "var(--amber-banner-border)"
      : tone === "danger"
        ? "var(--danger-banner-border)"
        : toneBorderVar(tone);

  return (
    <div
      className="flex items-center gap-3.5 rounded-[14px] border px-4 py-3"
      style={{ background: bg, borderColor: border }}
    >
      <div
        className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[10px]"
        style={{ background: toneSoftBgVar(tone), color: toneColorVar(tone) }}
      >
        {icon}
      </div>
      <div className="min-w-0 flex-1">
        <div className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
          {title}
        </div>
        <div className="mt-0.5 text-[12px] leading-relaxed" style={{ color: "var(--label-color)" }}>
          {detail}
        </div>
      </div>
      {isBusy ? (
        <Loader2 className="h-4 w-4 animate-spin" style={{ color: "var(--label-color)" }} />
      ) : (
        actionTitle &&
        onAction && (
          <ShieldPrimaryButton title={actionTitle} height={32} onClick={onAction} />
        )
      )}
      {onDismiss && <ShieldCloseButton size={24} onClick={onDismiss} ariaLabel="暂时关闭" />}
    </div>
  );
}
