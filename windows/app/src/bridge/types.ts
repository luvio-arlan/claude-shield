import type {
  AegisLaunchOutcome,
  AegisStatus,
  AppUpdateInfo,
  CachedSnapshotPayload,
  UsageGuardActionResult,
  DashboardSection,
  DetectResult,
  GateJson,
  GuardianSerialClaimResult,
  KillOutcome,
  LaunchDesktopOutcome,
  LaunchGuardContext,
  LocalDefenseAudit,
  MihomoResponse,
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
  SpaceSwitchInflight,
  SpaceSwitchOutcome,
  TelemetryJson,
  UninstallReport,
  WslBridgeStatus,
} from "@/types/core";

export interface SetupParams {
  expected_ip: string;
  proxy_port: number;
  target_tz: string;
  hide_original: boolean;
  autostart: boolean;
  patrol: boolean;
  profile_name?: string;
}

export interface UpsertProfileParams {
  id: string | null;
  name: string;
  color: string;
  expected_ip: string;
  proxy_port: number;
  target_tz: string;
  mihomo_group: string | null;
  mihomo_node: string | null;
}

export interface SpaceActionResults {
  inflight: SpaceSwitchInflight | null;
  verified: Record<string, number>;
  measure: SpaceExitMeasurement;
  adopt_current: ProfileActionOutcome;
}

export interface NodeSwitchPlanInput {
  auto_enabled: boolean;
  profile_id: string;
  group: string;
  current_node: string;
  current_country: string;
  purity_score: number | null;
  candidates: Array<{ name: string; delay_ms: number | null }>;
}

export interface ShieldBridge {
  isTauriRuntime(): boolean;

  get_telemetry(params?: { light?: boolean; reset_pool?: boolean; skip_api?: boolean }): Promise<TelemetryJson>;
  get_cached_snapshot(): Promise<CachedSnapshotPayload>;
  get_defenses(): Promise<LocalDefenseAudit>;
  usage_guard_action(params: { action: "set_strict" | "block" | "alert"; arg?: string | null }): Promise<UsageGuardActionResult>;
  evaluate_gate(params?: { reset_pool?: boolean }): Promise<GateJson>;
  run_purity_audit(): Promise<PurityReport>;
  run_patrol(params?: { notify?: boolean; auto_kill?: boolean }): Promise<PatrolReport>;
  detect_environment(params?: { preferred_port?: number | null }): Promise<DetectResult>;
  run_setup(params: SetupParams): Promise<SetupReport>;
  run_uninstall(): Promise<UninstallReport>;
  launch_desktop(params?: { skip_gate?: boolean; verified_ip?: string | null }): Promise<LaunchDesktopOutcome>;
  kill_claude(params?: { include_cli?: boolean }): Promise<KillOutcome>;
  kill_pids(params: { pids: string[] }): Promise<{ killed: number }>;
  hide_original(): Promise<{ ok: boolean; message: string }>;

  get_gate_status(): Promise<ProxyGateStatus>;
  control_gate(params: { action: string; reason?: string | null }): Promise<ProxyGateStatus>;
  set_auto_kill_on_breach(params: { enabled: boolean }): Promise<boolean>;
  get_firewall_status(): Promise<PfGuardStatus>;
  toggle_firewall(params: { enable: boolean; proxy_port: number }): Promise<{ ok: boolean; message: string; status: PfGuardStatus }>;

  get_aegis_status(): Promise<AegisStatus>;
  open_aegis(params?: { url?: string | null }): Promise<AegisLaunchOutcome>;
  set_oauth_takeover(params: { enabled: boolean }): Promise<AegisStatus>;
  ensure_protection(): Promise<ProtectionReport>;

  get_profiles(): Promise<ProfileStoreSnapshot>;
  upsert_profile(params: UpsertProfileParams): Promise<ProfileActionOutcome>;
  switch_space(params: { id: string; fromId: string }): Promise<SpaceSwitchOutcome>;
  take_switch_recovery(): Promise<string | null>;
  delete_profile(params: { id: string }): Promise<ProfileActionOutcome>;
  space_action<K extends keyof SpaceActionResults>(params: {
    action: K;
    a?: string | null;
    b?: string | null;
    c?: string | null;
    d?: string | null;
  }): Promise<SpaceActionResults[K]>;

  get_events(params: { since_ts: number }): Promise<ShieldEvent[]>;
  get_events_weekly_summary(): Promise<ShieldEventsWeeklySummary>;

  start_phone_check(): Promise<PhoneCheckSession>;
  get_phone_check_status(): Promise<PhoneCheckSession>;
  stop_phone_check(): Promise<void>;

  mihomo_request(params: { method: "GET" | "PUT"; path: string; body?: string | null }): Promise<MihomoResponse>;
  get_mihomo_selections(): Promise<Record<string, string>>;
  is_mihomo_available(): Promise<boolean>;

  evaluate_node_switch(params: { input: NodeSwitchPlanInput }): Promise<NodeSwitchPlan>;

  purify_scan(params?: { profile_id?: string | null }): Promise<PurifyScanReport>;
  purify_execute(params: {
    profile_id?: string | null;
    preserve_cli_assets: boolean;
    preserve_aegis_bookmarks: boolean;
  }): Promise<PurifyExecutionReport>;

  check_app_update(): Promise<AppUpdateInfo | null>;
  install_app_update(params: { info: AppUpdateInfo }): Promise<{ ok: boolean; message: string }>;
  claim_guardian_serial(params?: { proxy_port?: number }): Promise<GuardianSerialClaimResult>;

  window_hide(): Promise<void>;
  window_open_console(params?: { section?: DashboardSection; is_first_run?: boolean }): Promise<void>;
  window_open_launch_guard(params: { context: LaunchGuardContext }): Promise<void>;
  get_launch_guard_context(): Promise<LaunchGuardContext | null>;
  get_wsl_bridge_status(): Promise<WslBridgeStatus>;

  subscribe<T>(event: string, handler: (payload: T) => void): Promise<() => void>;
}
