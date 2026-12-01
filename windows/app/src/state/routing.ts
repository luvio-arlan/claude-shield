import type { DashboardSection, WindowSurface } from "@/types/core";

export interface ParsedSurfaceRoute {
  surface: WindowSurface;
  section: DashboardSection;
  firstRun: boolean;
}

const VALID_SECTIONS: ReadonlySet<string> = new Set([
  "radar",
  "spaces",
  "browser",
  "purity",
  "events",
  "settings",
]);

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

  return { surface, section, firstRun };
}
