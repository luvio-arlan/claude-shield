import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AegisLaunchOutcome,
  AegisStatus,
  AppUpdateInfo,
  CachedSnapshotPayload,
  UsageGuardActionResult,
  DetectResult,
  GateJson,
  GuardianSerialClaimResult,
  KillOutcome,
  LaunchDesktopOutcome,
  LaunchGuardContext,
  LocalDefenseAudit,
  MihomoResponse,
  NodeSwitchOutcome,
  NodeSwitchPlan,
  PatrolReport,
  PfGuardStatus,
  PhoneCheckSession,
  ProfileActionOutcome,
  ProfileStoreSnapshot,
  ProtectionReport,
  ProxyGateStatus,
  PurityReport,
  PurifyExecutionReport,
  PurifyScanReport,
  SetupReport,
  ShieldEvent,
  ShieldEventsWeeklySummary,
  SpaceExitMeasurement,
  SpaceSwitchOutcome,
  TelemetryJson,
  UninstallReport,
  WslBridgeStatus,
} from "@/types/core";
import { createMockBridge } from "./mockAdapter";
import type { ShieldBridge } from "./types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriEnvironment(): boolean {
  return typeof window !== "undefined" && typeof window.__TAURI_INTERNALS__ !== "undefined";
}

function createTauriBridge(): ShieldBridge {
  return {
    isTauriRuntime: () => true,

    get_telemetry: (params) => invoke<TelemetryJson>("get_telemetry", params ?? {}),
    get_cached_snapshot: () => invoke<CachedSnapshotPayload>("get_cached_snapshot"),
    get_defenses: () => invoke<LocalDefenseAudit>("get_defenses"),
    evaluate_gate: (params) => invoke<GateJson>("evaluate_gate", params ?? {}),
    run_purity_audit: () => invoke<PurityReport>("run_purity_audit"),
    run_patrol: (params) => invoke<PatrolReport>("run_patrol", params ?? {}),
    detect_environment: (params) => invoke<DetectResult>("detect_environment", params ?? {}),
    run_setup: (params) => invoke<SetupReport>("run_setup", { ...params }),
    run_uninstall: () => invoke<UninstallReport>("run_uninstall"),
    launch_desktop: (params) => invoke<LaunchDesktopOutcome>("launch_desktop", params ?? {}),
    kill_claude: (params) => invoke<KillOutcome>("kill_claude", params ?? {}),
    kill_pids: (params) => invoke<{ killed: number }>("kill_pids", { ...params }),
    hide_original: () => invoke<{ ok: boolean; message: string }>("hide_original"),

    get_gate_status: () => invoke<ProxyGateStatus>("get_gate_status"),
    control_gate: (params) => invoke<ProxyGateStatus>("control_gate", { ...params }),
    set_auto_kill_on_breach: (params) => invoke<boolean>("set_auto_kill_on_breach", { ...params }),
    get_firewall_status: () => invoke<PfGuardStatus>("get_firewall_status"),
    toggle_firewall: (params) =>
      invoke<{ ok: boolean; message: string; status: PfGuardStatus }>("toggle_firewall", { ...params }),

    get_aegis_status: () => invoke<AegisStatus>("get_aegis_status"),
    open_aegis: (params) => invoke<AegisLaunchOutcome>("open_aegis", params ?? {}),
    set_oauth_takeover: (params) => invoke<AegisStatus>("set_oauth_takeover", { ...params }),
    ensure_protection: () => invoke<ProtectionReport>("ensure_protection"),

    get_profiles: () => invoke<ProfileStoreSnapshot>("get_profiles"),
    upsert_profile: (params) => invoke<ProfileActionOutcome>("upsert_profile", { ...params }),
    switch_profile: (params) => invoke<ProfileActionOutcome>("switch_profile", { ...params }),
    delete_profile: (params) => invoke<ProfileActionOutcome>("delete_profile", { ...params }),
    space_action: (params) =>
      invoke<SpaceSwitchOutcome | SpaceExitMeasurement | Record<string, number> | null>("space_action", { ...params }),

    get_events: (params) => invoke<ShieldEvent[]>("get_events", { ...params }),
    get_events_weekly_summary: () => invoke<ShieldEventsWeeklySummary>("get_events_weekly_summary"),

    start_phone_check: () => invoke<PhoneCheckSession>("start_phone_check"),
    get_phone_check_status: () => invoke<PhoneCheckSession>("get_phone_check_status"),
    stop_phone_check: async () => {
      await invoke("stop_phone_check");
    },

    mihomo_request: (params) => invoke<MihomoResponse>("mihomo_request", { ...params }),
    get_mihomo_selections: () => invoke<Record<string, string>>("get_mihomo_selections"),
    is_mihomo_available: () => invoke<boolean>("is_mihomo_available"),

    plan_node_switch: (params) => invoke<NodeSwitchPlan>("plan_node_switch", { ...params }),
    begin_node_switch: (params) => invoke<NodeSwitchOutcome>("begin_node_switch", { ...params }),
    complete_node_switch: () => invoke<NodeSwitchOutcome>("complete_node_switch"),

    purify_scan: (params) => invoke<PurifyScanReport>("purify_scan", params ?? {}),
    purify_execute: (params) => invoke<PurifyExecutionReport>("purify_execute", { ...params }),

    check_app_update: () => invoke<AppUpdateInfo | null>("check_app_update"),
    usage_guard_action: (params) => invoke<UsageGuardActionResult>("usage_guard_action", { ...params }),
    install_app_update: (params) => invoke<{ ok: boolean; message: string }>("install_app_update", { ...params }),
    claim_guardian_serial: (params) => invoke<GuardianSerialClaimResult>("claim_guardian_serial", params ?? {}),

    window_hide: async () => {
      await invoke("window_hide");
    },
    window_open_console: async (params) => {
      await invoke("window_open_console", params ?? {});
    },
    window_open_launch_guard: async (params) => {
      await invoke("window_open_launch_guard", { ...params });
    },
    get_launch_guard_context: () => invoke<LaunchGuardContext | null>("get_launch_guard_context"),
    get_wsl_bridge_status: () => invoke<WslBridgeStatus>("get_wsl_bridge_status"),

    async subscribe<T>(event: string, handler: (payload: T) => void) {
      const unlisten = await listen<T>(event, (ev) => handler(ev.payload));
      return () => {
        unlisten();
      };
    },
  };
}

let cachedBridge: ShieldBridge | null = null;

export function getShieldBridge(): ShieldBridge {
  if (!cachedBridge) {
    cachedBridge = isTauriEnvironment() ? createTauriBridge() : createMockBridge();
  }
  return cachedBridge;
}

export function setShieldBridgeForTest(bridge: ShieldBridge | null): void {
  cachedBridge = bridge;
}
