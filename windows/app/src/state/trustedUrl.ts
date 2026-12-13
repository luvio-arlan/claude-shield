const RELEASES_FALLBACK_URL = "https://github.com/luvio-arlan/claude-shield/releases";

export function isTrustedGitHubUrl(raw: string): boolean {
  try {
    const parsed = new URL(raw.trim());
    return (
      parsed.protocol === "https:" &&
      parsed.port === "" &&
      parsed.hostname.toLowerCase() === "github.com" &&
      parsed.pathname.startsWith("/luvio-arlan/claude-shield/")
    );
  } catch {
    return false;
  }
}

export function openTrustedGitHubUrl(raw: string): void {
  if (typeof window === "undefined") return;
  const target = isTrustedGitHubUrl(raw) ? raw.trim() : RELEASES_FALLBACK_URL;
  window.open(target, "_blank", "noopener,noreferrer");
}
