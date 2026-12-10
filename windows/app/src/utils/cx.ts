/** Merge conditional BoardUI / Tailwind class names cleanly. */
export function cx(...parts: Array<string | false | null | undefined>): string {
  return parts.filter(Boolean).join(" ");
}
