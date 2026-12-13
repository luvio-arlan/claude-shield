// ============================================================================
// Claude Shield Core DTOs — 1:1 Parity with Rust Serialize structs (44 DTOs)
// Verified against scripts/garden_guard/contracts.py & core/src/risk_level.rs
// ============================================================================

export {
  APP_VERSION,
  APP_SHORT_VERSION,
  SAFE_PURITY_THRESHOLD,
  BLOCKED_CLAUDE_REGIONS,
  EXTRA_UNSUPPORTED_REGIONS,
  RISK_GRADE_THRESHOLDS,
  FRAUD_SOURCE_WEIGHTS,
} from "./constants";

// 1. ChannelProbe
export interface ChannelProbe {
  ip: string;
  latency_ms: number | null;
  colo: string | null;
  loc: string | null;
  tls: string | null;
  http: string | null;
  warp: string | null;
  reachable: boolean;
}

// 2. ApiLatencyMetrics
export interface ApiLatencyMetrics {
  warm_rtt_ms: number | null;
  cold_connect_ms: number | null;
  jitter_ms: number | null;
  status_code: number | null;
  p95_rtt_ms: number | null;
  sample_age_secs: number | null;
  recent_rtts: number[] | null;
  grade: string | null;
}

// 3. LocalDefenseAudit
export interface LocalDefenseAudit {
  oauth_locked: boolean;
  original_hidden: boolean;
  original_app_exposed: boolean;
  hide_original_enabled: boolean | null;
  sandbox_enabled: boolean;
  telemetry_disabled: boolean;
  desktop_pid: string | null;
  desktop_pids: string[] | null;
  desktop_proxy_bound: boolean;
  desktop_bypass_locked: boolean | null;
  desktop_quic_disabled: boolean;
  desktop_webrtc_locked: boolean;
  active_cli_pids: string[] | null;
  unprotected_cli_pids: string[];
  unprotected_cli_details: string[] | null;
  cli_ready: boolean;
  login_item_enabled: boolean;
  daily_patrol_enabled: boolean;
  gate_running: boolean | null;
  gate_mode: string | null;
  pf_guard_configured: boolean | null;
  usage: UsageReport | null;
}

// 3b. UsageReport (用法守则)
export interface UsageFinding {
  kind: string;
  pids: string[];
  driver: string;
  title: string;
  detail: string;
}

export interface UsageReport {
  strict: boolean;
  findings: UsageFinding[];
  hourly_output_tokens: number | null;
  hourly_cache_tokens?: number | null;
  hourly_turns?: number | null;
  warmup_elapsed_hours?: number | null;
  concurrent_sessions: number;
}

// 4. LaunchDesktopOutcome
export interface LaunchDesktopOutcome {
  ok: boolean;
  already_running: boolean;
  pid: number | null;
  message: string;
}

// 5. KillOutcome
export interface KillOutcome {
  killed_desktop: number;
  killed_cli: number;
}

// 6. TelemetryJson
export interface TelemetryJson {
  expected_ip: string;
  proxy_port: number;
  target_tz: string;
  region_short: string;
  region_full: string;
  proxy: ChannelProbe;
  tun: ChannelProbe;
  claude_edge: ChannelProbe;
  api_latency: ApiLatencyMetrics;
  defenses: LocalDefenseAudit;
  checked_at: string;
}

// 7. RiskFactor
export interface RiskFactor {
  severity: string;
  title: string;
  detail: string;
  penalty: number;
}

// 8. DnsProbeInfo
export interface DnsProbeInfo {
  ip: string | null;
  geo: string | null;
  leaked: boolean;
}

// 9. PurityReport
export interface PurityReport {
  checked_at: string;
  exit_ip: string;
  expected_ip: string;
  claude_edge_ip: string;
  tun_ip: string;
  dual_channel_match: boolean;
  claude_edge_match: boolean;
  country_code: string;
  country: string;
  region: string;
  city: string;
  isp: string;
  asn: string;
  ip_type: string;
  is_residential: boolean;
  is_hosting: boolean;
  is_proxy_or_vpn: boolean;
  is_tor: boolean;
  is_broadcast: boolean;
  is_anycast: boolean | null;
  is_blacklisted: boolean | null;
  region_supported: boolean;
  ip_timezone: string | null;
  target_timezone: string;
  timezone_aligned: boolean;
  claude_colo: string | null;
  claude_tls: string | null;
  claude_warp: string | null;
  scamalytics_score: number | null;
  ippure_fraud_score: number | null;
  proxycheck_risk: number | null;
  ipquery_risk: number | null;
  combined_fraud_score: number | null;
  dns_proxy: DnsProbeInfo;
  dns_tun: DnsProbeInfo;
  dns_leak: boolean;
  dns_ecs_leak: boolean | null;
  ipv6_leak: boolean;
  ipv6_exposed_ip: string | null;
  purity_score: number;
  grade: string;
  verdict: string;
  risk_headline: string | null;
  factors: RiskFactor[];
}

// 10. PatrolReport
export interface PatrolReport {
  timestamp: string;
  passed: boolean;
  purity_score: number;
  grade: string;
  alerts: string[];
  auto_healed: string[];
  purity: PurityReport;
  defenses: LocalDefenseAudit;
  status: string | null;
  unix_ts: number | null;
}

// 11. DetectResult
export interface DetectResult {
  proxy_port: number;
  proxy_reachable: boolean;
  exit_ip: string;
  tun_ip: string;
  tun_matches: boolean;
  detected_tz: string;
  country_code: string;
  city: string;
  isp: string;
  claude_app_installed: boolean;
  claude_app_hidden: boolean;
  claude_cli_path: string | null;
  already_configured: boolean;
}

// 12. SetupReport
export interface SetupReport {
  ok: boolean;
  actions: string[];
  warnings: string[];
  expected_ip: string;
  proxy_port: number;
  target_tz: string;
}

// 13. UninstallReport
export interface UninstallReport {
  ok: boolean;
  restored: string[];
  warnings: string[];
}

// 14. GateJson
export interface GateJson {
  ok: boolean;
  error: string | null;
  expected_ip: string;
  proxy_ip: string;
  tun_ip: string;
  claude_edge_ip: string;
  claude_loc: string | null;
  claude_colo: string | null;
  elapsed_ms: number;
}

// 15. GateAuditEntry
export interface GateAuditEntry {
  timestamp: string;
  host: string;
  port: number;
  proto: string;
  action: string;
}

// 16. ProxyGateStatus
export interface ProxyGateStatus {
  running: boolean;
  mode: string;
  reason: string | null;
  gate_port: number;
  upstream_port: number;
  active_tunnels: number;
  total_allowed: number;
  blocked_telemetry: number;
  blocked_fail_closed: number;
  telemetry_block_enabled: boolean;
  daemon_pid: number | null;
  recent_audit: GateAuditEntry[];
  /** Claude connections the upstream proxy refused or could not reach (lifetime counter). */
  upstream_errors?: number;
  /** Latest upstream dial failed and nothing has succeeded since: the node looks down. */
  upstream_failing?: boolean;
  core_version?: string | null;
}

// 17. PfGuardStatus (WFP Firewall Status on Windows)
export interface PfGuardStatus {
  anchor_name: string;
  anchor_file_exists: boolean;
  pf_conf_hooked: boolean;
  launch_daemon_installed: boolean;
  kernel_verified: boolean;
  active_rules_count: number;
  active: boolean;
  loaded_rules: string;
  verified_at: string | null;
  note: string;
}

// 18. AegisIdentity
export interface AegisIdentity {
  profile_id: string;
  profile_name: string;
  profile_color: string;
  store_uuid: string;
  timezone: string;
  language: string;
  accept_language: string;
  platform: string;
  webrtc: string;
}

// 19. AegisStatus
export interface AegisStatus {
  brand: string;
  installed: boolean;
  app_path: string | null;
  running: boolean;
  supported: boolean;
  configured: boolean;
  oauth_takeover: boolean;
  gate_ready: boolean;
  gate_port: number;
  identity: AegisIdentity;
  proxy_mode: string | null;
}

// 20. AegisLaunchOutcome
export interface AegisLaunchOutcome {
  ok: boolean;
  action: string;
  url: string;
  message: string;
}

// 21. ProtectionReport
export interface ProtectionReport {
  configured: boolean;
  gate_running: boolean;
  gate_port: number;
  aegis_installed: boolean;
  aegis_path: string | null;
  actions: string[];
  warnings: string[];
}

// 22. IdentityProfile
export interface IdentityProfile {
  id: string;
  name: string;
  color: string;
  expected_ip: string;
  proxy_port: number;
  target_tz: string;
  store_uuid: string;
  cli_config_dir: string | null;
  is_primary: boolean;
  mihomo_group: string | null;
  mihomo_node: string | null;
}

// 23. ProfileStoreSnapshot
export interface ProfileStoreSnapshot {
  active_profile_id: string;
  profiles: IdentityProfile[];
}

// 24. ProfileActionOutcome
export interface ProfileActionOutcome {
  ok: boolean;
  message: string;
  store: ProfileStoreSnapshot;
}

// 25. SpaceSwitchOutcome
export interface SpaceSwitchOutcome {
  ok: boolean;
  stage: string;
  message: string;
  from_name: string;
  to_name: string;
  expected_ip: string | null;
  observed_ip: string | null;
  store: ProfileStoreSnapshot;
}

// 26. SpaceSwitchInflight
export interface SpaceSwitchInflight {
  from_id: string;
  to_id: string;
  prev_group: string | null;
  prev_node: string | null;
  prev_global?: string | null;
  started_at: number;
}

// 27. SpaceExitMeasurement
export interface SpaceExitMeasurement {
  ok: boolean;
  message: string;
  exit_ip: string;
  country_code: string;
  city: string;
  detected_tz: string;
  isp: string;
  proxy_port: number;
  burned_match?: string | null;
  burned_detail?: string | null;
}

// 28. ShieldEvent
export interface ShieldEvent {
  ts: number;
  kind: string;
  profile_id: string;
  detail: string;
  count: number;
}

// 29. ShieldEventsWeeklySummary
export interface ShieldEventsWeeklySummary {
  week_start_ts: number;
  gate_trips: number;
  leaks_blocked: number;
  telemetry_blocked: number;
  purity_changes: number;
  protections: number;
  last_week_protections: number;
  last_node_switch_ts: number | null;
  last_node_switch_to: string | null;
  guard_since_ts: number | null;
  guarded_days: number;
}

// 30. PhoneCheckItem
export interface PhoneCheckItem {
  key: string;
  group: string;
  title: string;
  status: string;
  detail: string;
  penalty: number;
}

// 31. RiskLevel
export interface RiskLevel {
  grade: string;
  label: string;
  tone: string;
  short: string;
  headline: string;
}

// 32. PhoneCheckResult
export interface PhoneCheckResult {
  score: number | null;
  level: RiskLevel;
  phone_ip: string | null;
  phone_country: string | null;
  mac_ip: string | null;
  mac_country: string | null;
  fraud_score: number | null;
  items: PhoneCheckItem[];
  checked_at: number;
}

// 33. PhoneCheckSession
export interface PhoneCheckSession {
  phase: string;
  url: string | null;
  expires_at: number;
  remaining_secs: number;
  error: string | null;
  result: PhoneCheckResult | null;
}

// 34. NodeSwitchPlan
export interface NodeSwitchPlan {
  action: string;
  trigger: string | null;
  target: string | null;
  target_delay_ms: number | null;
  message: string;
  probe_names: string[];
}

// 35. NodeSwitchOutcome
export interface NodeSwitchOutcome {
  ok: boolean;
  message: string;
  new_ip: string | null;
  country: string | null;
}

// 36. NodeSwitchInflight
export interface NodeSwitchInflight {
  group: string;
  from: string;
  to: string;
  country: string;
  prev_global?: string | null;
  started_at: number;
}

// 37. MihomoResponse
export interface MihomoResponse {
  ok: boolean;
  status: number;
  body: string;
  error: string | null;
}

// 38. PurifyItem
export interface PurifyItem {
  id: string;
  label: string;
  tier: number;
  bytes: number;
  count: number;
  kind: string;
}

// 39. PurifyCategoryReport
export interface PurifyCategoryReport {
  id: string;
  title: string;
  summary: string;
  tier1_count: number;
  tier2_count: number;
  bytes: number;
  items: PurifyItem[];
}

// 40. EnvSecretWarning
export interface EnvSecretWarning {
  file_label: string;
  var_name: string;
  line_number: number;
}

// 41. PurifyScanReport
export interface PurifyScanReport {
  profile_id: string;
  profile_name: string;
  is_primary: boolean;
  store_uuid: string;
  expected_ip: string;
  last_purified_from_ip: string | null;
  risk_score: number;
  risk_grade: string;
  headline: string;
  total_items: number;
  tier1_items: number;
  tier2_items: number;
  total_bytes: number;
  preservable_assets: string[];
  aegis_bookmark_count: number;
  categories: PurifyCategoryReport[];
  env_warnings: EnvSecretWarning[];
  pending_webkit_purges: number;
}

// 42. PurifyStepResult
export interface PurifyStepResult {
  id: string;
  title: string;
  detail: string;
  ok: boolean;
  freed_bytes: number;
  removed_count: number;
  duration_ms: number;
}

// 43. PurifyResidual
export interface PurifyResidual {
  category: string;
  label: string;
  reason: string;
  hint: string;
}

// 44. PurifyExecutionReport
export interface PurifyExecutionReport {
  ok: boolean;
  verified_clean: boolean;
  profile_id: string;
  profile_name: string;
  before_score: number;
  after_score: number;
  freed_bytes: number;
  removed_items: number;
  preserved_assets: string[];
  previous_expected_ip: string;
  old_store_uuid: string;
  new_store_uuid: string;
  webkit_purged_immediately: boolean;
  steps: PurifyStepResult[];
  residuals: PurifyResidual[];
  env_warnings: EnvSecretWarning[];
  summary: string;
}

// ============================================================================
// Additional Windows UI & Bridge Helper Types
// ============================================================================

export type ShieldTone = "good" | "warn" | "danger" | "info" | "neutral";
export type ThemePreference = "system" | "light" | "dark";
export type DashboardSection = "radar" | "spaces" | "browser" | "purity" | "events" | "gallery" | "settings";
export type WindowSurface = "console" | "popover" | "tray-menu" | "launch-guard";
export type NetworkPhase = "steady" | "settling" | "offline" | "retrying";

export interface CachedSnapshotPayload {
  telemetry: TelemetryJson | null;
  purity: PurityReport | null;
}

export interface UsageGuardActionResult {
  ok?: boolean;
  strict?: boolean;
  killed?: number;
}

export interface AppUpdateHighlight {
  title: string;
  detail: string | null;
}

export interface AppUpdateInfo {
  title?: string;
  highlights?: AppUpdateHighlight[];
  installer_size?: number;
  checksum_url?: string | null;
  version: string;
  tag_name: string;
  notes_summary: string;
  html_url: string;
  download_url: string | null;
}

export interface AppUpdateProgressEvent {
  phase: "downloading" | "installing" | string;
  progress: number;
  stage: string;
}

export type UpdatePhase =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "upToDate" }
  | { kind: "available"; info: AppUpdateInfo }
  | { kind: "downloading"; info: AppUpdateInfo; progress: number; stage?: string }
  | { kind: "installing"; info: AppUpdateInfo; stage: string }
  | { kind: "failed"; message: string };

export interface GuardianSerialClaimResult {
  serial: number;
  source: string;
}

export interface WslBridgeStatus {
  wsl_detected: boolean;
  distros: string[];
  bridge_configured: boolean;
  proxy_port: number;
}

export interface LaunchGuardContext {
  currentIP: string;
  lastLaunchIP: string | null;
  expectedIP: string;
  tunIP: string;
  gateOK: boolean;
  gateError: string | null;
  claudeLoc: string | null;
  purity: PurityReport | null;
  ipChangedFromLast: boolean;
  purityBelowThreshold: boolean;
  threshold: number;
}


// Re-export pure domain helpers so consumers can import from @/types/core.
export {
  isRegionBlocked,
  isDnsVerified,
  isTimezoneVerified,
  getDnsAuditStatus,
  getDnsDashboardLabel,
  getDnsCompactLabel,
  getDnsTone,
  riskLevelForScore,
  purityTone,
  latencyTone,
  apiLatencyTone,
  resolveApiGrade,
  cityFromTimezone,
  computeTelemetryFlags,
  resolveShieldStatusPresentation,
  resolveToastTone,
  isLaunchGuardCritical,
  launchGuardMeta,
  formatBytes,
  needsPurityRecoveryRefresh,
  formatProxyModeName,
  flagAndPlace,
  type DnsAuditStatus,
  type ShieldStatusPresentation,
} from "./helpers";
