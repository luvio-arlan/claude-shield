import { createContext, useContext } from "react";
import type { SetupParams, UpsertProfileParams } from "@/bridge/types";
import type {
  AegisStatus,
  AppUpdateInfo,
  DashboardSection,
  LaunchGuardContext,
  NetworkPhase,
  PfGuardStatus,
  ProfileStoreSnapshot,
  ProxyGateStatus,
  PurityReport,
  ShieldEvent,
  ShieldEventsWeeklySummary,
  TelemetryJson,
  ThemePreference,
  UpdatePhase,
  WslBridgeStatus,
} from "@/types/core";
import type { MihomoNodeMeta } from "./nodeHelpers";
import type { useUsageGuard } from "./useUsageGuard";

export interface ShieldContextValue extends ReturnType<typeof useUsageGuard> {
  snapshot: TelemetryJson;
  purity: PurityReport | null;
  profileStore: ProfileStoreSnapshot | null;
  aegisStatus: AegisStatus | null;
  gateStatus: ProxyGateStatus | null;
  firewallStatus: PfGuardStatus | null;
  wslStatus: WslBridgeStatus | null;
  events: ShieldEvent[];
  weeklySummary: ShieldEventsWeeklySummary | null;
  eventsLoaded: boolean;
  serialFormatted: string;
  equippedCardLevel: number | null;
  equipCardLevel: (level: number | null) => void;

  section: DashboardSection;
  setSection: (s: DashboardSection) => void;
  isFirstRun: boolean;
  showOnboarding: boolean;
  setShowOnboarding: (show: boolean) => void;
  completeOnboarding: () => void;

  theme: ThemePreference;
  setTheme: (next: ThemePreference) => void;
  networkPhase: NetworkPhase;
  toastMessage: string | null;
  showToast: (msg: string) => void;

  isRefreshing: boolean;
  isAuditing: boolean;
  isOpeningAegis: boolean;
  isCheckingLaunch: boolean;
  isTogglingFirewall: boolean;
  isSwitchingSpace: boolean;
  switchingTargetId: string | null;
  isReconnectingNode: boolean;
  isMutatingProfile: boolean;
  isVerifyingGate: boolean;
  isAdoptingExit: boolean;
  verifiedAtMap: Record<string, number>;

  autoKillOnBreach: boolean;
  toggleAutoKillOnBreach: () => void;
  loginAutoStart: boolean;
  toggleLoginAutoStart: () => Promise<void>;
  hideOriginal: boolean;
  toggleHideOriginal: () => Promise<void>;
  dailyPatrol: boolean;
  toggleDailyPatrol: () => Promise<void>;
  weeklyDigest: boolean;
  toggleWeeklyDigest: () => void;
  soundEnabled: boolean;
  toggleSoundEnabled: () => void;

  autoNodeSwitch: boolean;
  toggleAutoNodeSwitch: () => void;
  preferredGroup: string | null;
  setPreferredGroup: (g: string | null) => void;
  selectorGroups: string[];
  groupNodes: Record<string, string[]>;
  groupCurrentNode: Record<string, string>;
  nodeMeta: Record<string, MihomoNodeMeta>;
  mihomoListenPort: number | null;
  isLoadingGroups: boolean;
  refreshSelectorGroups: () => Promise<void>;

  updatePhase: UpdatePhase;
  availableUpdate: AppUpdateInfo | null;
  dismissedUpdateVersion: string | null;
  updateOverlayOpen: boolean;
  setUpdateOverlayOpen: (open: boolean) => void;
  updatePreviewMode: boolean;
  checkForUpdates: (manual?: boolean) => Promise<void>;
  checkForUpdatesIfStale: (minIntervalMs?: number, delayMs?: number) => void;
  lastUpdateCheckAt: number | null;
  formattedLastUpdateCheck: string | null;
  updateCheckHelpText: string;
  dismissUpdateError: () => void;
  installUpdate: (info: AppUpdateInfo) => Promise<void>;
  dismissUpdateBanner: (version: string) => void;

  dismissedFirewallReminder: boolean;
  dismissFirewallReminder: () => void;

  launchGuardContext: LaunchGuardContext | null;
  setLaunchGuardContext: (ctx: LaunchGuardContext | null) => void;

  refreshAll: (opts?: { full?: boolean; resetPool?: boolean; userInitiated?: boolean }) => Promise<void>;
  refreshPurity: (silent?: boolean) => Promise<void>;
  refreshEvents: () => Promise<void>;
  openAegis: (url?: string) => Promise<void>;
  setOAuthTakeover: (enabled: boolean) => Promise<void>;
  ensureProtection: () => Promise<void>;
  launchClaudeSafe: () => Promise<void>;
  forceLaunchClaude: (verifiedIP?: string) => Promise<boolean>;
  emergencyKillClaude: (includeCli?: boolean) => Promise<void>;
  hideOriginalNow: () => Promise<void>;
  toggleFirewall: (enable: boolean) => Promise<void>;
  switchProfile: (id: string, thenOpen?: "desktop" | "aegis") => Promise<void>;
  reconnectBoundNode: () => Promise<void>;
  verifyGateNow: () => Promise<void>;
  adoptCurrentExit: () => Promise<boolean>;
  upsertProfile: (params: UpsertProfileParams) => Promise<{ ok: boolean; message: string }>;
  deleteProfile: (id: string) => Promise<{ ok: boolean; message: string }>;
  runUninstall: () => Promise<void>;
  applySetupPreferences: (params: SetupParams, toast: string) => Promise<boolean>;
}

export const ShieldContext = createContext<ShieldContextValue | null>(null);

export function useShield(): ShieldContextValue {
  const ctx = useContext(ShieldContext);
  if (!ctx) throw new Error("useShield must be used inside ShieldProvider");
  return ctx;
}
