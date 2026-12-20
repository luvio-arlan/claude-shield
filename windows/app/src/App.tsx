import { Suspense, lazy, useEffect, useMemo, useState } from "react";
import { ErrorBoundary } from "@/components/ui/ErrorBoundary";
import { getShieldBridge } from "@/bridge/tauri";
import { ShieldProvider } from "@/state/ShieldContext";
import { useShield } from "@/state/useShield";
import { parseSurfaceRoute, type ParsedSurfaceRoute } from "@/state/routing";
import type { LaunchGuardContext } from "@/types/core";

const LaunchGuardView = lazy(() =>
  import("@/components/modals/LaunchGuardView").then((m) => ({ default: m.LaunchGuardView })),
);
const DashboardConsoleView = lazy(() =>
  import("@/components/console/DashboardConsoleView").then((m) => ({ default: m.DashboardConsoleView })),
);
const TrayPopoverView = lazy(() =>
  import("@/components/popover/TrayPopoverView").then((m) => ({ default: m.TrayPopoverView })),
);
const TrayContextMenuView = lazy(() =>
  import("@/components/popover/TrayContextMenuView").then((m) => ({ default: m.TrayContextMenuView })),
);

function LaunchGuardSurfaceShell({ initialContext }: { initialContext: LaunchGuardContext | null }) {
  const shield = useShield();
  const bridge = getShieldBridge();
  const [liveContext, setLiveContext] = useState<LaunchGuardContext | null>(initialContext);

  useEffect(() => {
    let active = true;
    let dispose: (() => void) | null = null;
    if (!initialContext) {
      void bridge
        .get_launch_guard_context()
        .then((ctx) => {
          if (active && ctx) setLiveContext(ctx);
        })
        .catch(() => undefined);
    }
    void bridge
      .subscribe<LaunchGuardContext>("launch-guard-context", (payload) => {
        if (active) {
          setLiveContext(payload);
        }
      })
      .then((unsub) => {
        if (active) {
          dispose = unsub;
        } else {
          unsub();
        }
      })
      .catch((err) => {
        console.warn("[launch-guard] subscribe failed:", err);
      });
    return () => {
      active = false;
      dispose?.();
    };
  }, [bridge, initialContext]);

  const effectiveContext = liveContext ?? shield.launchGuardContext;

  return (
    <div className="flex h-full w-full items-start justify-center overflow-y-auto p-4" style={{ background: "transparent" }}>
      {effectiveContext ? (
        <div className="my-auto flex w-full justify-center">
          <LaunchGuardView
            context={effectiveContext}
            onCancel={() => void bridge.window_hide().catch((err) => console.warn("[launch-guard] hide failed:", err))}
            onForceLaunch={() => {
              void shield.forceLaunchClaude(effectiveContext.currentIP).then((ok) => {
                if (ok) {
                  void bridge.window_hide().catch((err) => console.warn("[launch-guard] hide failed:", err));
                }
              });
            }}
          />
        </div>
      ) : (
        <div
          className="my-auto flex items-center gap-2.5 rounded-[14px] border px-5 py-4 text-[13px]"
          style={{
            background: "var(--card-surface)",
            borderColor: "var(--card-border)",
            color: "var(--label-color)",
          }}
        >
          <span
            aria-hidden="true"
            className="h-4 w-4 shrink-0 animate-spin rounded-full border-2 border-current border-t-transparent"
            style={{ color: "var(--titanium-accent)" }}
          />
          <span>正在加载启动门禁上下文…</span>
        </div>
      )}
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
    <ShieldProvider
      initialFirstRun={route.firstRun}
      initialSection={route.section}
      surface={route.surface}
    >
      <ErrorBoundary>
        <Suspense fallback={null}>
          {route.surface === "popover" ? (
            <TrayPopoverView />
          ) : route.surface === "tray-menu" ? (
            <TrayContextMenuView />
          ) : route.surface === "launch-guard" ? (
            <LaunchGuardSurfaceShell initialContext={route.launchGuardContext ?? null} />
          ) : (
            <DashboardConsoleView />
          )}
        </Suspense>
      </ErrorBoundary>
    </ShieldProvider>
  );
}
