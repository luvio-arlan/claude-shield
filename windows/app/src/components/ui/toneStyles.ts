import { useEffect, useRef, type CSSProperties, type MouseEvent } from "react";
import type { ShieldTone } from "@/types/core";

export function riskToneToShieldTone(tone: string): ShieldTone {
  if (tone === "good") return "good";
  if (tone === "warn") return "warn";
  if (tone === "danger") return "danger";
  return "neutral";
}

export const TIMEZONE_PRESETS: ReadonlyArray<{ label: string; tz: string }> = [
  { label: "美西 · 洛杉矶", tz: "America/Los_Angeles" },
  { label: "美东 · 纽约", tz: "America/New_York" },
  { label: "日本 · 东京", tz: "Asia/Tokyo" },
  { label: "新加坡", tz: "Asia/Singapore" },
  { label: "英国 · 伦敦", tz: "Europe/London" },
  { label: "德国 · 法兰克福", tz: "Europe/Berlin" },
];

export function toneColorVar(tone: ShieldTone): string {
  switch (tone) {
    case "good":
      return "var(--safe-green)";
    case "warn":
      return "var(--warn-amber)";
    case "danger":
      return "var(--danger-red)";
    case "info":
      return "var(--titanium-accent)";
    default:
      return "var(--subtle-label)";
  }
}

export function toneSoftBgVar(tone: ShieldTone): string {
  switch (tone) {
    case "good":
      return "var(--safe-green-soft)";
    case "warn":
      return "var(--warn-amber-soft)";
    case "danger":
      return "var(--danger-red-soft)";
    case "info":
      return "var(--titanium-accent-soft)";
    default:
      return "var(--recessed-tray)";
  }
}

export function toneBorderVar(tone: ShieldTone): string {
  switch (tone) {
    case "good":
      return "var(--safe-green-border)";
    case "warn":
      return "var(--warn-amber-border)";
    case "danger":
      return "var(--danger-red-border)";
    case "info":
      return "var(--titanium-accent-border)";
    default:
      return "var(--card-border)";
  }
}

export function profileColorVar(token: string): string {
  switch (token.toLowerCase()) {
    case "amber":
      return "var(--profile-amber)";
    case "indigo":
      return "var(--profile-indigo)";
    case "violet":
      return "var(--profile-violet)";
    case "coral":
      return "var(--profile-coral)";
    case "teal":
      return "var(--profile-teal)";
    case "slate":
      return "var(--profile-slate)";
    default:
      return "var(--profile-jade)";
  }
}

export function toneChipStyle(tone: ShieldTone, bold = false): CSSProperties {
  if (bold) {
    return {
      background: toneColorVar(tone),
      color: "var(--solid-fill-fg)",
      borderColor: "transparent",
    };
  }
  return {
    background: toneSoftBgVar(tone),
    color: tone === "neutral" ? "var(--label-color)" : toneColorVar(tone),
    borderColor: toneBorderVar(tone),
  };
}

/** Escape-key + pointerdown-origin backdrop dismissal shared across modal dialogs. */
export function useModalDismiss(enabled: boolean, onDismiss: () => void) {
  const backdropDownRef = useRef(false);
  const onDismissRef = useRef(onDismiss);
  onDismissRef.current = onDismiss;

  useEffect(() => {
    if (!enabled) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onDismissRef.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [enabled]);

  return {
    onMouseDown: (e: MouseEvent) => {
      backdropDownRef.current = e.target === e.currentTarget;
    },
    onClick: () => {
      if (backdropDownRef.current && enabled) onDismissRef.current();
      backdropDownRef.current = false;
    },
  };
}
