import Foundation

// MARK: - Rust Core Data Models

struct ChannelProbeModel: Codable, Sendable, Equatable {
    func statusHint(_ unavailable: String) -> String {
        if reachable { return "已连通，暂无机房信息" }
        return ip == "..." ? "检测中…" : unavailable
    }

    let ip: String
    let latency_ms: Int?
    let colo: String?
    let loc: String?
    let tls: String?
    let http: String?
    let warp: String?
    let reachable: Bool
}

struct ApiLatencyModel: Codable, Sendable, Equatable {
    let warm_rtt_ms: Int?
    let cold_connect_ms: Int?
    let jitter_ms: Int?
    let status_code: Int?
    let p95_rtt_ms: Int?
    let sample_age_secs: Int?
    let recent_rtts: [Int]?
    let grade: String?

    var sparklineSamples: [Int] { recent_rtts ?? [] }
    var isStale: Bool { (sample_age_secs ?? 0) >= 90 }
    var resolvedGrade: String {
        if let g = grade, !g.isEmpty { return g }
        guard let ms = warm_rtt_ms else { return "—" }
        let p95 = p95_rtt_ms ?? ms
        let jit = jitter_ms ?? 0
        if ms <= 200 && p95 <= 280 && jit <= 20 { return "S" }
        if ms <= 320 && p95 <= 480 && jit <= 45 { return "A" }
        if ms <= 520 && p95 <= 800 { return "B" }
        return "C"
    }
}

struct LocalDefenseModel: Codable, Sendable, Equatable {
    let oauth_locked: Bool
    let original_hidden: Bool
    let original_app_exposed: Bool
    let hide_original_enabled: Bool?
    let sandbox_enabled: Bool
    let telemetry_disabled: Bool
    let desktop_pid: String?
    let desktop_pids: [String]?
    let desktop_proxy_bound: Bool
    let desktop_bypass_locked: Bool?
    let desktop_quic_disabled: Bool
    let desktop_webrtc_locked: Bool
    let active_cli_pids: [String]?
    let unprotected_cli_pids: [String]
    let unprotected_cli_details: [String]?
    let cli_ready: Bool
    let login_item_enabled: Bool
    let daily_patrol_enabled: Bool
    let gate_running: Bool?
    let gate_mode: String?
    let pf_guard_configured: Bool?
    /// 用法守则 report (nil on cores older than the usage guard).
    let usage: UsageReportModel?

    var hideOriginalPreference: Bool { hide_original_enabled ?? true }
    var isDesktopBypassLocked: Bool { desktop_bypass_locked ?? true }
    var allDesktopPIDs: [String] { desktop_pids ?? desktop_pid.map { [$0] } ?? [] }
    var activeCLIPIDs: [String] { active_cli_pids ?? [] }
    var unprotectedCLIDetails: [String] { unprotected_cli_details ?? [] }
    var isGateRunning: Bool { gate_running ?? false }
    var gateModeValue: String { gate_mode ?? "stopped" }
    var isPfGuardConfigured: Bool { pf_guard_configured ?? false }
}

/// One 用法守则 finding (`core/src/usage_guard.rs`). Copy arrives ready to show.
struct UsageFindingModel: Codable, Sendable, Equatable, Identifiable {
    let kind: String
    let pids: [String]?
    let driver: String?
    let title: String
    let detail: String

    var id: String { kind == "burst" ? "burst" : "\(kind):\((pids ?? []).joined(separator: "+"))" }
    var isAIDriven: Bool { kind == "orchestrated" }
    var pidList: [String] { pids ?? [] }
}

struct UsageReportModel: Codable, Sendable, Equatable {
    let strict: Bool
    let findings: [UsageFindingModel]?
    let hourly_output_tokens: Int?
    let hourly_cache_tokens: Int?
    let hourly_turns: Int?
    let warmup_elapsed_hours: Int?
    let concurrent_sessions: Int?
}

struct LaunchDesktopOutcomeModel: Codable, Sendable {
    let ok: Bool
    let already_running: Bool
    let pid: Int?
    let message: String
}

struct KillOutcomeModel: Codable, Sendable {
    let killed_desktop: Int
    let killed_cli: Int
}

struct TelemetrySnapshot: Codable, Sendable, Equatable {
    static let blockedRegions: Set<String> = ["CN", "HK", "MO", "RU", "BY", "KP", "IR", "SY", "CU", "VE", "AF", "MM", "YE"]
    /// Extra non-country / anonymous Cloudflare `loc` markers rejected by Rust `is_region_supported`.
    static let extraUnsupportedRegions: Set<String> = ["T1", "XX", "A1", "A2", "O1"]

    let expected_ip: String
    let proxy_port: Int
    let target_tz: String
    let region_short: String
    let region_full: String
    let proxy: ChannelProbeModel
    let tun: ChannelProbeModel
    let claude_edge: ChannelProbeModel
    let api_latency: ApiLatencyModel
    let defenses: LocalDefenseModel
    let checked_at: String

    var proxyOK: Bool { !expected_ip.isEmpty && expected_ip != "未配置" && proxy.reachable && proxy.ip == expected_ip }
    var tunOK: Bool { !expected_ip.isEmpty && expected_ip != "未配置" && tun.reachable && tun.ip == expected_ip }
    var bannedRegionCode: String? {
        for raw in [claude_edge.loc, tun.loc] {
            if let loc = raw?.trimmingCharacters(in: .whitespacesAndNewlines).uppercased(),
               !loc.isEmpty,
               Self.blockedRegions.contains(loc) || Self.extraUnsupportedRegions.contains(loc) {
                return loc
            }
        }
        return nil
    }
    var regionBanned: Bool { bannedRegionCode != nil }
    var desktopRunning: Bool { defenses.desktop_pid != nil || !defenses.allDesktopPIDs.isEmpty }
    var desktopUnprotected: Bool {
        desktopRunning
            && (!defenses.desktop_proxy_bound
                || !defenses.isDesktopBypassLocked
                || !defenses.desktop_quic_disabled
                || !defenses.desktop_webrtc_locked)
    }
    var hasActiveCLI: Bool { !defenses.activeCLIPIDs.isEmpty }
    var hasUnprotectedCLI: Bool { !defenses.unprotected_cli_pids.isEmpty }
    var anyClaudeRunning: Bool { desktopRunning || hasActiveCLI }

    var isConfirmedIPDrift: Bool {
        guard !expected_ip.isEmpty && expected_ip != "未配置" else { return false }
        let proxyDrifted = proxy.reachable && proxy.ip != expected_ip
        let tunDrifted = tun.reachable && tun.ip != expected_ip
        return proxyDrifted || tunDrifted
    }

    var isConfirmedNetworkBreach: Bool { isConfirmedIPDrift || regionBanned }
    /// Mirrors the Rust gate: an exit whose country Cloudflare did not report is never re-opened.
    var exitRegionKnown: Bool {
        [claude_edge.loc, tun.loc].compactMap { $0?.trimmingCharacters(in: .whitespacesAndNewlines) }
            .contains { $0.utf8.count == 2 && $0.utf8.allSatisfy { (65...90).contains($0) || (97...122).contains($0) } }
    }

    var edgeOK: Bool { claude_edge.reachable && claude_edge.ip == expected_ip }
    var isSafe: Bool { proxyOK && tunOK && edgeOK && exitRegionKnown && !regionBanned && !desktopUnprotected && !hasUnprotectedCLI }

    static let defenseCount = 9
    func defenseScore(pf: PfGuardStatusModel?) -> Int {
        var s = 0
        if proxyOK && !regionBanned { s += 1 }
        if tunOK && !regionBanned { s += 1 }
        if defenses.oauth_locked { s += 1 }
        if defenses.original_hidden { s += 1 }
        if defenses.sandbox_enabled && defenses.telemetry_disabled { s += 1 }
        if !desktopUnprotected && !hasUnprotectedCLI && (defenses.cli_ready || desktopRunning) { s += 1 }
        if defenses.login_item_enabled { s += 1 }
        if defenses.daily_patrol_enabled { s += 1 }
        if pf?.isVerified == true { s += 1 }
        return s
    }

    func replacingDefenses(_ newDefenses: LocalDefenseModel) -> TelemetrySnapshot {
        TelemetrySnapshot(
            expected_ip: expected_ip,
            proxy_port: proxy_port,
            target_tz: target_tz,
            region_short: region_short,
            region_full: region_full,
            proxy: proxy,
            tun: tun,
            claude_edge: claude_edge,
            api_latency: api_latency,
            defenses: newDefenses,
            checked_at: checked_at
        )
    }

    static let initial = TelemetrySnapshot(
        expected_ip: "检测中...", proxy_port: 7897, target_tz: "America/Los_Angeles",
        region_short: "LA", region_full: "Los Angeles",
        proxy: ChannelProbeModel(ip: "...", latency_ms: nil, colo: nil, loc: nil, tls: nil, http: nil, warp: nil, reachable: false),
        tun: ChannelProbeModel(ip: "...", latency_ms: nil, colo: nil, loc: nil, tls: nil, http: nil, warp: nil, reachable: false),
        claude_edge: ChannelProbeModel(ip: "...", latency_ms: nil, colo: nil, loc: nil, tls: nil, http: nil, warp: nil, reachable: false),
        api_latency: ApiLatencyModel(warm_rtt_ms: nil, cold_connect_ms: nil, jitter_ms: nil, status_code: nil, p95_rtt_ms: nil, sample_age_secs: nil, recent_rtts: nil, grade: nil),
        defenses: LocalDefenseModel(
            oauth_locked: false, original_hidden: false, original_app_exposed: false, hide_original_enabled: true,
            sandbox_enabled: false, telemetry_disabled: false, desktop_pid: nil, desktop_pids: [],
            desktop_proxy_bound: true, desktop_bypass_locked: true, desktop_quic_disabled: true, desktop_webrtc_locked: true,
            active_cli_pids: [], unprotected_cli_pids: [], unprotected_cli_details: [], cli_ready: false,
            login_item_enabled: false, daily_patrol_enabled: false, gate_running: false, gate_mode: "stopped",
            pf_guard_configured: false, usage: nil
        ),
        checked_at: "--:--:--"
    )
}

struct RiskFactorModel: Codable, Sendable, Identifiable {
    var id: String { "\(title)-\(detail)" }
    let severity: String
    let title: String
    let detail: String
    let penalty: Int
}

struct DnsProbeModel: Codable, Sendable {
    let ip: String?
    let geo: String?
    let leaked: Bool
}

struct PurityReport: Codable, Sendable {
    let checked_at: String
    let exit_ip: String
    let expected_ip: String
    let claude_edge_ip: String
    let tun_ip: String
    let dual_channel_match: Bool
    let claude_edge_match: Bool
    let country_code: String
    let country: String
    let region: String
    let city: String
    let isp: String
    let asn: String
    let ip_type: String
    let is_residential: Bool
    let is_hosting: Bool
    let is_proxy_or_vpn: Bool
    let is_tor: Bool
    let is_broadcast: Bool
    let is_anycast: Bool?
    let is_blacklisted: Bool?
    let region_supported: Bool
    let ip_timezone: String?
    let target_timezone: String
    let timezone_aligned: Bool
    let claude_colo: String?
    let claude_tls: String?
    let claude_warp: String?
    let scamalytics_score: Int?
    let ippure_fraud_score: Int?
    let proxycheck_risk: Int?
    let ipquery_risk: Int?
    let combined_fraud_score: Int?
    let dns_proxy: DnsProbeModel
    let dns_tun: DnsProbeModel
    let dns_leak: Bool
    let dns_ecs_leak: Bool?
    let ipv6_leak: Bool
    let ipv6_exposed_ip: String?
    let purity_score: Int
    let grade: String
    let verdict: String
    let risk_headline: String?
    let factors: [RiskFactorModel]

    /// The shared exposure-risk level (same scale as the phone check).
    var riskLevel: RiskLevelModel { RiskLevelModel.forScore(purity_score, headline: risk_headline) }
}

enum LeakTileTone: Equatable, Sendable {
    case safe
    case warn
    case danger
}

enum DnsAuditStatus: Equatable, Sendable {
    case clean
    case unverified
    case leaked

    var tone: LeakTileTone {
        switch self {
        case .clean: return .safe
        case .unverified: return .warn
        case .leaked: return .danger
        }
    }

    var dashboardLabel: String {
        switch self {
        case .clean: return "零泄露"
        case .unverified: return "待复测"
        case .leaked: return "检测到泄露!"
        }
    }

    var compactLabel: String {
        switch self {
        case .clean: return "零泄露"
        case .unverified: return "待复测"
        case .leaked: return "泄露!"
        }
    }
}

extension PurityReport {
    /// Mirrors Rust `is_dns_verified`: BOTH proxy and TUN DNS probes must return geo data.
    var dnsVerified: Bool {
        dns_proxy.geo != nil && dns_tun.geo != nil
    }

    var dnsStatus: DnsAuditStatus {
        if dns_leak || (dns_ecs_leak ?? false) { return .leaked }
        return dnsVerified ? .clean : .unverified
    }

    /// True when live telemetry proves the network is healthy (`isSafe`), yet this cached purity
    /// report still shows a stale exit, an unreachable/mismatched channel, or missing fraud intel.
    func needsRecoveryRefresh(against snap: TelemetrySnapshot) -> Bool {
        guard snap.isSafe else { return false }
        if exit_ip != snap.expected_ip { return true }
        if !dual_channel_match || !claude_edge_match { return true }
        if combined_fraud_score == nil { return true }
        return false
    }
}

struct PatrolReportModel: Codable, Sendable {
    let timestamp: String
    let passed: Bool
    let purity_score: Int
    let grade: String
    let alerts: [String]
    let auto_healed: [String]
    let purity: PurityReport
    let defenses: LocalDefenseModel
    /// `passed` | `attention` | `offline` (network unmeasurable, nothing judged). Older cores omit it.
    let status: String?
    let unix_ts: Int64?
}

struct DetectResultModel: Codable, Sendable {
    let proxy_port_open: Bool?
    let proxy_port: Int
    let proxy_reachable: Bool
    let exit_ip: String
    let tun_ip: String
    let tun_matches: Bool
    let detected_tz: String
    let country_code: String
    let city: String
    let isp: String
    let claude_app_installed: Bool
    let claude_app_hidden: Bool
    let claude_cli_path: String?
    let already_configured: Bool
}

struct SetupReportModel: Codable, Sendable {
    let ok: Bool
    let actions: [String]
    let warnings: [String]
    let expected_ip: String
    let proxy_port: Int
    let target_tz: String
}

struct UninstallReportModel: Codable, Sendable {
    let ok: Bool
    let restored: [String]
    let warnings: [String]
}

struct GateResultModel: Codable, Sendable {
    let ok: Bool
    let error: String?
    let expected_ip: String
    let proxy_ip: String
    let tun_ip: String
    let claude_edge_ip: String
    let claude_loc: String?
    let claude_colo: String?
    let elapsed_ms: Int
}

struct LaunchGuardContext: Sendable {
    static let safePurityThreshold = 78 // A-grade safety floor (S: 90-100, A: 78-89)

    let currentIP: String
    let lastLaunchIP: String?
    let expectedIP: String
    let tunIP: String
    let edgeIP: String?
    let gateOK: Bool
    let gateError: String?
    let claudeLoc: String?
    let purity: PurityReport?
    let ipChangedFromLast: Bool
    let purityBelowThreshold: Bool
    let threshold: Int

    func allowsLaunch(ignoringWarnings: Bool = false) -> Bool {
        gateOK && !isCritical && (ignoringWarnings || (!ipChangedFromLast && !purityBelowThreshold))
    }

    var canAdoptExit: Bool {
        guard !gateOK, currentIP != expectedIP, tunIP == currentIP, edgeIP == currentIP,
              !currentIP.isEmpty, currentIP != "无法连通", purity?.region_supported != false else { return false }
        let code = (claudeLoc ?? "").trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        return code.utf8.count == 2 && code.utf8.allSatisfy { (65...90).contains($0) } && !TelemetrySnapshot.blockedRegions.contains(code) && !TelemetrySnapshot.extraUnsupportedRegions.contains(code)
    }

    var isCritical: Bool {
        !gateOK || currentIP == "无法连通" || currentIP.isEmpty || criticalReason != nil
    }

    var badgeText: String {
        if gateOK && isCritical { return "发现高危项" }
        if !gateOK { return "出口通道异常" }
        if ipChangedFromLast && purityBelowThreshold { return purity == nil ? "IP 变更 · 未检纯净度" : "IP 变更 · 低纯净度" }
        if ipChangedFromLast { return "出口 IP 变更" }
        return purity == nil ? "纯净度未完成校验" : "纯净度低于安全线"
    }

    var headline: String {
        isCritical ? "高危风险 · 启动已拦截" : "安全预警 · 启动已暂停"
    }

    var subtitle: String {
        if !gateOK {
            return gateError ?? "出口 IP 与白名单或双通道不一致，直接启动可能触发风控。"
        }
        if let criticalReason { return "\(criticalReason)。请检查网络设置后重新检测。" }
        if purity == nil && purityBelowThreshold {
            return ipChangedFromLast
                ? "检测到出口 IP 与上次启动不一致，且未能完成纯净度检测，建议重新检测确认无泄露后再启动。"
                : "未能完成当前出口 IP 纯净度检测，建议重新检测确认无 DNS / IPv6 泄露后再启动。"
        }
        if ipChangedFromLast && purityBelowThreshold {
            return "检测到出口 IP 与上次启动不一致，且当前纯净度低于 \(threshold) 分安全线。"
        }
        if ipChangedFromLast {
            return "当前出口 IP 与上次启动记录不同，频繁切换 IP 可能增加账号风控概率。"
        }
        return "当前出口 IP 纯净度未达到 \(threshold) 分（A 级）安全阈值，建议更换节点后再启动。"
    }
}

struct GateAuditEntryModel: Codable, Sendable, Identifiable, Equatable {
    var id: String { "\(timestamp)-\(host)-\(port)-\(action)" }
    let timestamp: String
    let host: String
    let port: Int
    let proto: String
    let action: String
}

struct ProxyGateStatusModel: Codable, Sendable, Equatable {
    let running: Bool
    let mode: String
    let reason: String?
    let gate_port: Int
    let upstream_port: Int
    let active_tunnels: Int
    let total_allowed: UInt64
    let blocked_telemetry: UInt64
    let blocked_fail_closed: UInt64
    let telemetry_block_enabled: Bool
    let daemon_pid: Int?
    let status_revision: UInt64?
    let recent_audit: [GateAuditEntryModel]
    /// Optional so an older gate daemon (pre push channel) still decodes.
    let upstream_errors: UInt64?
    let upstream_failing: Bool?
    let core_version: String?
    let observed_exit_ip: String?
    let cooldown_remaining_secs: UInt32?
    var isOpen: Bool { running && mode == "open" }
    var isClosedByGate: Bool { running && mode != "open" }
    var isUpstreamFailing: Bool { upstream_failing ?? false }
}

struct PfGuardStatusModel: Codable, Sendable, Equatable {
    let anchor_name: String
    let anchor_file_exists: Bool
    let pf_conf_hooked: Bool
    let launch_daemon_installed: Bool
    let kernel_verified: Bool
    let active_rules_count: Int
    let active: Bool
    let loaded_rules: String
    let verified_at: String?
    let note: String

    var isVerified: Bool { active && kernel_verified && active_rules_count > 0 }
    var needsReactivation: Bool { hasAnySystemArtifact && !isVerified }

    var hasAnySystemArtifact: Bool {
        anchor_file_exists || pf_conf_hooked || launch_daemon_installed || active
    }
}

// MARK: - Aegis (the single isolated browser) & Autopilot

struct AegisIdentityModel: Codable, Sendable, Equatable {
    let profile_id: String
    let profile_name: String
    let profile_color: String
    let store_uuid: String
    let timezone: String
    let language: String
    let accept_language: String
    let platform: String
    let webrtc: String

    /// "Los Angeles" from "America/Los_Angeles".
    var cityName: String {
        timezone.split(separator: "/").last.map { $0.replacingOccurrences(of: "_", with: " ") } ?? timezone
    }
}

struct AegisStatusModel: Codable, Sendable, Equatable {
    let brand: String
    let installed: Bool
    let app_path: String?
    let running: Bool
    let supported: Bool
    let configured: Bool
    let oauth_takeover: Bool
    let gate_ready: Bool
    let gate_port: Int
    let identity: AegisIdentityModel
    let proxy_mode: String?

    var normalizedProxyMode: String? {
        proxy_mode?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    }

    var isGlobalProxyMode: Bool { normalizedProxyMode == "global" }

    var isNonGlobalProxyMode: Bool {
        guard let mode = normalizedProxyMode, !mode.isEmpty else { return false }
        return mode != "global"
    }

    var proxyModeDisplayName: String {
        switch normalizedProxyMode {
        case "global": return "全局模式"
        case "rule": return "规则模式"
        case "direct": return "直连模式"
        case "script": return "脚本模式"
        case let other? where !other.isEmpty: return "\(other) 模式"
        default: return "未知模式"
        }
    }

    var proxyModeRecheckMessage: String {
        switch normalizedProxyMode {
        case "global": return "已切为全局模式，Aegis 全流量受纯净节点保护"
        case "direct": return "当前仍为直连模式，请先在代理软件中切为全局"
        case "rule": return "当前仍为规则模式，请先在代理软件中切为全局"
        case "script": return "当前仍为脚本模式，请先在代理软件中切为全局"
        case let other? where !other.isEmpty: return "当前仍为 \(other) 模式，请先在代理软件中切为全局"
        default: return "暂未读到代理软件模式，请确认代理运行正常"
        }
    }
}

struct AegisLaunchOutcomeModel: Codable, Sendable {
    let ok: Bool
    let action: String
    let url: String
    let message: String
}

struct ProtectionReportModel: Codable, Sendable {
    let configured: Bool
    let gate_running: Bool
    let gate_port: Int
    let aegis_installed: Bool
    let aegis_path: String?
    let actions: [String]
    let warnings: [String]
}

// MARK: - Multi-Identity Spaces

struct IdentityProfileModel: Codable, Sendable, Identifiable, Equatable {
    let id: String
    let name: String
    let color: String
    let expected_ip: String
    let proxy_port: Int
    let target_tz: String
    let store_uuid: String
    let cli_config_dir: String?
    let is_primary: Bool
    let mihomo_group: String?
    let mihomo_node: String?

    var cityName: String {
        target_tz.split(separator: "/").last.map { $0.replacingOccurrences(of: "_", with: " ") } ?? target_tz
    }
}

struct ProfileStoreModel: Codable, Sendable, Equatable {
    let active_profile_id: String
    let profiles: [IdentityProfileModel]

    var activeProfile: IdentityProfileModel? {
        profiles.first { $0.id == active_profile_id } ?? profiles.first
    }
}

struct ProfileActionOutcomeModel: Codable, Sendable {
    let ok: Bool
    let message: String
    let store: ProfileStoreModel
}

// MARK: - 身份空间 entry + exit measurement — mirrors core/src/space_switch.rs + space_exit.rs

struct SpaceSwitchOutcomeModel: Codable, Sendable {
    let ok: Bool
    let stage: String
    let message: String
    let from_name: String
    let to_name: String
    let expected_ip: String?
    let observed_ip: String?
    let store: ProfileStoreModel
}

struct SpaceSwitchInflightModel: Codable, Sendable, Equatable {
    let from_id: String
    let to_id: String
    let prev_group: String?
    let prev_node: String?
    let prev_global: String?
    let started_at: Int64
}

struct SpaceExitMeasurementModel: Codable, Sendable, Equatable {
    static func proxyPort(_ text: String, excluding gatePort: Int?) -> Int? {
        guard let port = Int(text.trimmingCharacters(in: .whitespacesAndNewlines)),
              (1...65535).contains(port), port != gatePort else { return nil }
        return port
    }

    let ok: Bool
    let message: String
    let exit_ip: String
    let country_code: String
    let city: String
    let detected_tz: String
    let isp: String
    let proxy_port: Int
    let burned_match: String?
    let burned_detail: String?
}

// MARK: - Protection timeline (防护记录) — mirrors core/src/shield_events.rs

struct ShieldEventModel: Codable, Sendable, Equatable, Hashable {
    let ts: Int64
    let kind: String
    let profile_id: String
    let detail: String
    let count: UInt64
}

struct ShieldEventsWeeklySummaryModel: Codable, Sendable, Equatable {
    let week_start_ts: Int64
    let gate_trips: UInt64
    let leaks_blocked: UInt64
    let telemetry_blocked: UInt64
    let purity_changes: UInt64
    let protections: UInt64
    let last_week_protections: UInt64
    let last_node_switch_ts: Int64?
    let last_node_switch_to: String?
    let guard_since_ts: Int64?
    let guarded_days: UInt64
}

// MARK: - 扫码给手机体检 — mirrors core/src/phone_check.rs + phone_check_verdict.rs

struct PhoneCheckItemModel: Codable, Sendable, Equatable, Hashable {
    let key: String
    let group: String
    let title: String
    let status: String
    let detail: String
    let penalty: Int
}

/// Mirrors core/src/risk_level.rs — the ONE exposure-risk scale for Mac and phone.
struct RiskLevelModel: Codable, Sendable, Equatable, Hashable {
    let grade: String
    let label: String
    let tone: String
    let short: String
    let headline: String

    /// Same thresholds as Rust (`GRADE_*_MIN`), enforced by garden-guard RISK_SCALE_PARITY.
    static let gradeSMin = 90
    static let gradeAMin = 78
    static let gradeBMin = 60
    static let gradeCMin = 40

    /// Local fallback for older cached reports without a Rust-provided headline.
    static func forScore(_ score: Int, headline: String?) -> RiskLevelModel {
        let (g, l, t, tail): (String, String, String, String) = {
            if score >= gradeSMin { return ("S", "极低风险", "good", "环境几乎无懈可击") }
            if score >= gradeAMin { return ("A", "低风险", "good", "干净，可放心使用") }
            if score >= gradeBMin { return ("B", "中等风险", "warn", "建议先处理提示项") }
            if score >= gradeCMin { return ("C", "较高风险", "danger", "建议立即更换节点") }
            return ("F", "高风险", "danger", "网络异常，请先排查")
        }()
        return RiskLevelModel(grade: g, label: l, tone: t, short: "\(l) · \(tail)", headline: headline ?? "")
    }
}

struct PhoneCheckResultModel: Codable, Sendable, Equatable {
    let score: Int?
    let level: RiskLevelModel
    let phone_ip: String?
    let phone_country: String?
    let mac_ip: String?
    let mac_country: String?
    let fraud_score: UInt64?
    let items: [PhoneCheckItemModel]
    let checked_at: Int64
}

struct PhoneCheckSessionModel: Codable, Sendable, Equatable {
    let phase: String
    let url: String?
    let expires_at: Int64
    let remaining_secs: UInt64
    let error: String?
    let result: PhoneCheckResultModel?
}

// MARK: - 同地区自动换节点 — mirrors core/src/node_switch.rs + node_switch_exec.rs

struct NodeSwitchPlanModel: Codable, Sendable, Equatable {
    let action: String
    let trigger: String?
    let target: String?
    let target_delay_ms: UInt64?
    let message: String
    let probe_names: [String]
}

struct NodeSwitchOutcomeModel: Codable, Sendable, Equatable {
    let ok: Bool
    let message: String
    let new_ip: String?
    let country: String?
}

struct NodeSwitchInflightModel: Codable, Sendable, Equatable {
    let group: String
    let from: String
    let to: String
    let country: String
    let prev_global: String?
    let started_at: Int64
}

struct MihomoResponseModel: Codable, Sendable, Equatable {
    let ok: Bool
    let status: UInt16
    let body: String
    let error: String?
}
