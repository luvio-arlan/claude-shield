import { SAFE_PURITY_THRESHOLD, type DashboardSection, type LaunchGuardContext, type WindowSurface } from "@/types/core";

export interface ParsedSurfaceRoute {
  surface: WindowSurface;
  section: DashboardSection;
  firstRun: boolean;
  launchGuardContext?: LaunchGuardContext | null;
}

const VALID_SECTIONS: ReadonlySet<string> = new Set([
  "radar",
  "spaces",
  "browser",
  "purity",
  "events",
  "gallery",
  "settings",
]);

function parseLaunchGuardContext(raw: string | null): LaunchGuardContext | null {
  if (!raw) {
    return null;
  }
  try {
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null) return null;
    const obj = parsed as Record<string, unknown>;
    if (
      typeof obj.currentIP !== "string" ||
      typeof obj.expectedIP !== "string" ||
      typeof obj.gateOK !== "boolean"
    ) {
      return null;
    }
    const rawPurity = obj.purity;
    const validPurity =
      rawPurity !== null &&
      typeof rawPurity === "object" &&
      typeof (rawPurity as Record<string, unknown>).purity_score === "number" &&
      Array.isArray((rawPurity as Record<string, unknown>).factors)
        ? (rawPurity as LaunchGuardContext["purity"])
        : null;
    return {
      currentIP: obj.currentIP,
      lastLaunchIP: typeof obj.lastLaunchIP === "string" ? obj.lastLaunchIP : null,
      expectedIP: obj.expectedIP,
      tunIP: typeof obj.tunIP === "string" ? obj.tunIP : "",
      gateOK: obj.gateOK,
      gateError: typeof obj.gateError === "string" ? obj.gateError : null,
      claudeLoc: typeof obj.claudeLoc === "string" ? obj.claudeLoc : null,
      purity: validPurity,
      ipChangedFromLast: Boolean(obj.ipChangedFromLast),
      purityBelowThreshold: Boolean(obj.purityBelowThreshold),
      threshold: typeof obj.threshold === "number" && Number.isFinite(obj.threshold) ? obj.threshold : SAFE_PURITY_THRESHOLD,
    };
  } catch (err) {
    console.warn("[routing] invalid launch-guard context query:", err);
    return null;
  }
}

export function parseSurfaceRoute(search: string, hash: string): ParsedSurfaceRoute {
  const params = new URLSearchParams(search);
  const hashQuery = hash.includes("?") ? hash.slice(hash.indexOf("?")) : "";
  const hashParams = new URLSearchParams(hashQuery);

  const rawView = (params.get("view") ?? hashParams.get("view") ?? "console").toLowerCase();
  const surface: WindowSurface =
    rawView === "popover" || rawView === "tray-menu" || rawView === "launch-guard"
      ? rawView
      : "console";

  const rawSection = (params.get("section") ?? hashParams.get("section") ?? "radar").toLowerCase();
  const section: DashboardSection = VALID_SECTIONS.has(rawSection)
    ? (rawSection as DashboardSection)
    : "radar";

  const firstRun = (params.get("firstRun") ?? hashParams.get("firstRun")) === "1";
  const launchGuardContext = parseLaunchGuardContext(params.get("context") ?? hashParams.get("context"));

  return launchGuardContext
    ? { surface, section, firstRun, launchGuardContext }
    : { surface, section, firstRun };
}
