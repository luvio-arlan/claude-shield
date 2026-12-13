import type { DashboardSection, LaunchGuardContext, WindowSurface } from "@/types/core";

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
    if (
      typeof parsed === "object" &&
      parsed !== null &&
      "currentIP" in parsed &&
      "expectedIP" in parsed &&
      "gateOK" in parsed
    ) {
      return parsed as LaunchGuardContext;
    }
  } catch {
    return null;
  }
  return null;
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
