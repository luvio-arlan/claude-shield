import { Suspense, lazy, useMemo } from "react";
import { getShieldBridge } from "@/bridge/tauri";
import { ShieldProvider } from "@/state/ShieldContext";
import { useShield } from "@/state/useShield";
import { parseSurfaceRoute, type ParsedSurfaceRoute } from "@/state/routing";
import {
  SAFE_PURITY_THRESHOLD,
  type LaunchGuardContext,
} from "@/types/core";
import { LaunchGuardView } from "@/components/modals/LaunchGuardView";

const DashboardConsoleView = lazy(() =>
  import("@/components/console/DashboardConsoleView").then((m) => ({ default: m.DashboardConsoleView })),
);
const TrayPopoverView = lazy(() =>
  import("@/components/popover/TrayPopoverView").then((m) => ({ default: m.TrayPopoverView })),
);
const TrayContextMenuView = lazy(() =>
  import("@/components/popover/TrayContextMenuView").then((m) => ({ default: m.TrayContextMenuView })),
);

function LaunchGuardSurfaceShell() {
  const shield = useShield();
  const bridge = getShieldBridge();

  const fallbackContext: LaunchGuardContext = useMemo(
    () =>
      shield.launchGuardContext ?? {
        currentIP: shield.snapshot.proxy.ip === "..." ? "198.51.100.77" : shield.snapshot.proxy.ip,
        lastLaunchIP: shield.snapshot.expected_ip === "检测中..." ? "45.77.128.42" : shield.snapshot.expected_ip,
        expectedIP: shield.snapshot.expected_ip === "检测中..." ? "45.77.128.42" : shield.snapshot.expected_ip,
        tunIP: shield.snapshot.tun.ip === "..." ? "45.77.128.42" : shield.snapshot.tun.ip,
        gateOK: false,
        gateError: "出口 IP 与白名单不一致，直接启动可能触发风控。",
        claudeLoc: shield.snapshot.claude_edge.loc ?? "US",
        purity: shield.purity,
        ipChangedFromLast: true,
        purityBelowThreshold: false,
        threshold: SAFE_PURITY_THRESHOLD,
      },
    [shield.launchGuardContext, shield.purity, shield.snapshot],
  );

  return (
    <div className="flex min-h-full w-full items-center justify-center p-4" style={{ background: "transparent" }}>
      <LaunchGuardView
        context={fallbackContext}
        onCancel={() => void bridge.window_hide()}
        onForceLaunch={() => void shield.forceLaunchClaude()}
      />
    </div>
  );
}

export function App({
  initialRoute,
}: {
  initialRoute?: ParsedSurfaceRoute;
} = {}) {
  const route = useMemo(
    () =>
      initialRoute ??
      parseSurfaceRoute(
        typeof window !== "undefined" ? window.location.search : "",
        typeof window !== "undefined" ? window.location.hash : "",
      ),
    [initialRoute],
  );

  return (
    <ShieldProvider initialFirstRun={route.firstRun} initialSection={route.section}>
      <Suspense fallback={null}>
        {route.surface === "popover" ? (
          <TrayPopoverView />
        ) : route.surface === "tray-menu" ? (
          <TrayContextMenuView />
        ) : route.surface === "launch-guard" ? (
          <LaunchGuardSurfaceShell />
        ) : (
          <DashboardConsoleView />
        )}
      </Suspense>
    </ShieldProvider>
  );
}
