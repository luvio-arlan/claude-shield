import Foundation

extension ProxyGateStatusModel {
    /// A switch, probe or cleanup owns its pause. Only the exact manual pause
    /// that was displayed can be submitted for a user-initiated recovery.
    func recoveryRequest(version: String) -> (action: String, reason: String?)? {
        guard running, core_version == version else { return nil }
        if mode == "frozen_sleep" || mode == "tripped_drift" { return ("verify_now", nil) }
        guard mode == "paused", reason == "manual_pause", let daemon_pid, daemon_pid > 1,
              let cut_revision else { return nil }
        return ("resume_manual", "\(daemon_pid):\(cut_revision)")
    }
}

enum TelemetryProbeMode: String, Sendable {
    case light
    case full
}

struct TelemetryRequest {
    let mode: TelemetryProbeMode
    let resetPool: Bool
    let userInitiated: Bool
    let skipApiOverride: Bool?

    init(mode: TelemetryProbeMode, resetPool: Bool, userInitiated: Bool, skipApiOverride: Bool?) {
        // Automatic route changes need fresh web, system and API evidence first.
        // Only the optional RTT sampling is deferred.
        let routeCheck = resetPool && !userInitiated
        self.mode = routeCheck ? .light : mode
        self.resetPool = resetPool || userInitiated
        self.userInitiated = userInitiated
        self.skipApiOverride = routeCheck ? true : skipApiOverride
    }

    // A new route supersedes pending measurements for the old route. A passive
    // refresh cannot turn an urgent route check back into a latency burst.
    func merging(_ previous: Self?) -> Self {
        guard let previous else { return self }
        if resetPool && !userInitiated && mode == .light { return self }
        if previous.resetPool && !resetPool && !userInitiated { return previous }
        let user = userInitiated || previous.userInitiated
        let full = mode == .full || previous.mode == .full
        return Self(mode: full ? .full : .light, resetPool: resetPool || previous.resetPool || user,
                    userInitiated: user, skipApiOverride: full || user ? nil : skipApiOverride ?? previous.skipApiOverride)
    }
}

struct LaunchCheckRevision: Equatable, Sendable {
    let profile: UInt64
    let route: UInt64
    let expectedIP: String?
    let proxyPort: Int?
    let profileID: String?

    func matchesAdoption(from previous: Self, exit: String) -> Bool {
        profileID != nil && profileID == previous.profileID && profile == (previous.profile &+ 1)
            && route == previous.route && proxyPort == previous.proxyPort && expectedIP == exit
            && previous.expectedIP != exit
    }
}

/// Parsed once: launch checks and popover renders compare many cached timestamps.
let purityTimestampFormatter: DateFormatter = {
    let formatter = DateFormatter()
    formatter.calendar = Calendar(identifier: .gregorian)
    formatter.locale = Locale(identifier: "en_US_POSIX")
    formatter.dateFormat = "yyyy-MM-dd HH:mm:ss"
    return formatter
}()

extension LaunchGuardContext {
    var apiSkipped: Bool { apiProbe == nil && !gateOK && edgeIP != nil }
    var routeAnomalyCount: Int {
        let valid = !["", "未配置", "检测中..."].contains(expectedIP)
        let apiOK = apiProbe?.verified(for: expectedIP) == true
        return [valid, valid && currentIP == expectedIP, valid && tunIP == expectedIP,
                apiSkipped || (valid && apiOK)].filter { !$0 }.count
    }

    var criticalReason: String? {
        guard let p = purity else { return "纯净度核验未完成" }
        if !p.claude_edge_match || p.claude_edge_ip != currentIP { return "网页出口与当前绑定不一致" }
        if !p.dual_channel_match || p.tun_ip != currentIP { return "系统出口未通过一致性核验" }
        if let api = p.api_edge, api.reachable && api.ip != currentIP { return "Claude API 出口与当前网页出口不一致" }
        if !p.region_supported { return "当前出口地区不受支持" }
        if p.dnsStatus == .leaked { return "DNS 或 ECS 检测发现泄露" }
        if p.ipv6_route_risk == true { return "存在公网 IPv6 路由，防火墙隔离未核验" }
        if p.ipv6_leak { return "IPv6 检测发现泄露" }
        if p.is_tor || p.is_blacklisted == true { return "当前出口被标记为高风险" }
        if p.purity_score < 60 { return "当前评分低于 60 分" }
        return nil
    }

    static func launchPurity(currentIP: String, cached: PurityReport?, ignoringWarnings: Bool,
                             recheck: Bool = false, fetch: () -> PurityReport?) -> PurityReport? {
        guard !currentIP.isEmpty, currentIP != "无法连通" else { return nil }
        let matching = cached?.exit_ip == currentIP ? cached : nil
        let isFresh: (PurityReport) -> Bool = { report in
            guard let date = purityTimestampFormatter.date(from: report.checked_at) else { return false }
            return (0..<14_400).contains(-date.timeIntervalSinceNow)
        }
        if !recheck, !ignoringWarnings, let matching, isFresh(matching), matching.apiVerified,
           matching.dual_channel_match, matching.claude_edge_match {
            return matching
        }
        // A failed refresh cannot erase a known hazard on this exit.
        guard let fresh = fetch(), fresh.exit_ip == currentIP, isFresh(fresh) else {
            guard let matching, matching.dnsStatus == .leaked || matching.ipv6_leak || matching.ipv6_route_risk == true else { return nil }
            return matching
        }
        if let matching, matching.ipv6_leak, fresh.ipv6_rules_verified != true { return matching }
        if let matching, matching.ipv6_route_risk == true, fresh.ipv6_route_risk == nil,
           fresh.ipv6_rules_verified != true { return matching }
        if let matching, matching.dnsStatus == .leaked, !fresh.dnsVerified { return matching }
        return fresh
    }
}

extension ProxyGateStatusModel {
    func reopensSameCut(_ held: Self?, version: String) -> Bool {
        guard let held, held.running, held.mode == "frozen_sleep", held.reason == "exit_verifying",
              isOpen, daemon_pid != nil, let cut_revision, cut_revision > 0,
              let revision = status_revision, let prior = held.status_revision, revision > prior else { return false }
        return held.cut_revision == cut_revision && held.daemon_pid == daemon_pid
            && gate_port == held.gate_port && upstream_port == held.upstream_port
            && core_version == version && held.core_version == version
    }

    func signalsRouteChange(after previous: ProxyGateStatusModel?, adopting: Bool = false) -> Bool {
        guard isClosedByGate, let reason,
              ["network_changed", "utun_changed", "tun_lost", "route_changed", "binding_changed", "ip_drift", "api_drift"].contains(reason) else { return false }
        // Adoption verifies this exact binding again. Unrelated route changes still cancel it.
        if adopting && reason == "binding_changed" { return false }
        return previous?.cut_revision != cut_revision || previous?.reason != reason || previous?.mode != mode || previous?.displayObservedIP != displayObservedIP
    }

    func canFollow(_ previous: ProxyGateStatusModel?) -> Bool {
        guard let previous, daemon_pid == previous.daemon_pid, let last = previous.status_revision else { return true }
        guard let revision = status_revision else { return false }
        return revision >= last
    }

    var displayObservedIP: String? {
        guard let ip = observed_exit_ip?.trimmingCharacters(in: .whitespacesAndNewlines),
              !ip.isEmpty, ip != "unreachable" else { return nil }
        return ip
    }
}

extension ChannelProbeModel {
    var regionCode: String? {
        guard reachable, let value = loc?.trimmingCharacters(in: .whitespacesAndNewlines),
              value.utf8.count == 2, value.utf8.allSatisfy({ (65...90).contains($0) || (97...122).contains($0) }) else { return nil }
        return value.uppercased()
    }

    func verified(for ip: String) -> Bool {
        guard let regionCode else { return false }
        return reachable && self.ip == ip && !TelemetrySnapshot.blockedRegions.contains(regionCode)
            && !TelemetrySnapshot.extraUnsupportedRegions.contains(regionCode)
    }

    var locationLabel: String? {
        let codes = [colo, loc].compactMap { $0 }.filter { !$0.isEmpty }
        return codes.isEmpty ? nil : codes.joined(separator: " · ")
    }
}

extension PurityReport {
    var hasExitMeasurement: Bool { !exit_ip.isEmpty && exit_ip != "无法连通" && exit_ip != "—" }
    // A completed audit can document a blocked route. Freshness and safety are independent.
    func historyNote(revision: LaunchCheckRevision?, current: LaunchCheckRevision) -> String? {
        guard hasExitMeasurement else { return nil }
        if let bound = current.expectedIP, expected_ip != bound { return "历史报告 · 身份绑定已变更" }
        return revision == current ? nil : "历史报告 · " + checked_at
    }

    var apiVerified: Bool { api_edge?.verified(for: exit_ip) == true }
    var serviceCheck: (label: String, tone: LeakTileTone) {
        if !claude_edge_match { return claude_edge_ip == "无法连通" ? ("待复测", .warn) : ("网页偏离", .danger) }
        if !dual_channel_match { return tun_ip == "无法连通" ? ("系统待核验", .warn) : ("系统偏离", .danger) }
        guard let api = api_edge, api.reachable else { return ("API 待核验", .warn) }
        if api.ip != exit_ip { return ("API 偏离", .danger) }
        return apiVerified ? ("一致", .safe) : ("待复测", .warn)
    }
}

extension TelemetrySnapshot {
    private var bound: Bool { !expected_ip.isEmpty && expected_ip != "未配置" && expected_ip != "检测中..." }
    var proxyOK: Bool { bound && proxy.reachable && proxy.ip == expected_ip }
    var tunOK: Bool { bound && tun.reachable && tun.ip == expected_ip }
    var edgeOK: Bool { bound && claude_edge.reachable && claude_edge.ip == expected_ip }
    var apiOK: Bool { bound && api_edge?.verified(for: expected_ip) == true }
    /// A labelled history chart may keep older samples. Live indicators and
    /// routing decisions need a recent measurement on a verified API route.
    var currentAPILatency: ApiLatencyModel? {
        guard !api_latency.isStale, let ms = api_latency.warm_rtt_ms, ms > 0, apiOK else { return nil }
        return api_latency
    }
    var exitRegionKnown: Bool { [claude_edge, tun].allSatisfy { $0.regionCode != nil } }
    var bannedRegionCode: String? {
        [claude_edge, tun, api_edge].compactMap { $0 }.filter(\.reachable)
            .compactMap { $0.loc?.trimmingCharacters(in: .whitespacesAndNewlines).uppercased() }
            .first { Self.blockedRegions.contains($0) || Self.extraUnsupportedRegions.contains($0) }
    }
    var regionBanned: Bool { bannedRegionCode != nil }
    var apiDrift: Bool { bound && api_edge?.reachable == true && api_edge?.ip != expected_ip }
    var driftIP: String? {
        guard bound else { return nil }
        return [api_edge, claude_edge, proxy, tun].compactMap { $0 }
            .first { $0.reachable && !$0.ip.isEmpty && $0.ip != "无法连通" && $0.ip != expected_ip }?.ip
    }
    var isConfirmedIPDrift: Bool { driftIP != nil }
    var isConfirmedNetworkBreach: Bool { isConfirmedIPDrift || regionBanned }
    var isSafe: Bool {
        proxyOK && tunOK && edgeOK && apiOK && exitRegionKnown && !regionBanned && !desktopUnprotected && !hasUnprotectedCLI
    }
    var rawSystem: ChannelProbeModel { system_canary ?? tun }
    var hasSplitRoute: Bool {
        guard claude_edge.reachable else { return false }
        return [proxy_canary, rawSystem, tun, api_edge].compactMap { $0 }.contains { $0.reachable && $0.ip != claude_edge.ip }
    }
    func routeStatus(_ probe: ChannelProbeModel?) -> (label: String?, failed: Bool, verified: Bool) {
        guard let probe, probe.reachable else { return ("未核验", false, false) }
        guard bound else { return ("未绑定", false, false) }
        if probe.ip != expected_ip { return ("与绑定不符", true, false) }
        if probe.regionCode == nil { return ("地区待核验", false, false) }
        if !probe.verified(for: expected_ip) { return ("地区受限", true, false) }
        return (nil, false, true)
    }

    var apiLabel: String {
        if api_edge == nil && isConfirmedNetworkBreach { return "出口异常，已跳过" }
        if api_edge == nil && system_canary != nil && !tunOK { return "等待系统核验" }
        guard let api = api_edge, api.reachable else { return "未核验" }
        if apiDrift { return "与绑定不符" }
        return apiOK ? (api.locationLabel ?? "已核验") : "地区待核验"
    }
    var canAdoptRoute: Bool {
        bound && proxy.ip != expected_ip && proxy.verified(for: proxy.ip) && tun.verified(for: proxy.ip)
            && claude_edge.verified(for: proxy.ip) && (api_edge?.verified(for: proxy.ip) ?? true)
    }

    func withLiveGate(_ gate: ProxyGateStatusModel?) -> TelemetrySnapshot {
        guard let gate else { return self }
        if defenses.isGateRunning == gate.running && defenses.gateModeValue == gate.mode { return self }
        return replacingGate(running: gate.running, mode: gate.mode)
    }

    func replacingGate(running: Bool, mode: String) -> TelemetrySnapshot {
        let d = defenses
        return replacingDefenses(LocalDefenseModel(
            oauth_locked: d.oauth_locked, original_hidden: d.original_hidden,
            original_app_exposed: d.original_app_exposed, hide_original_enabled: d.hide_original_enabled,
            sandbox_enabled: d.sandbox_enabled, telemetry_disabled: d.telemetry_disabled,
            desktop_pid: d.desktop_pid, desktop_pids: d.desktop_pids,
            desktop_proxy_bound: d.desktop_proxy_bound, desktop_bypass_locked: d.desktop_bypass_locked,
            desktop_quic_disabled: d.desktop_quic_disabled, desktop_webrtc_locked: d.desktop_webrtc_locked,
            active_cli_pids: d.active_cli_pids, unprotected_cli_pids: d.unprotected_cli_pids,
            unprotected_cli_details: d.unprotected_cli_details, cli_ready: d.cli_ready,
            login_item_enabled: d.login_item_enabled, daily_patrol_enabled: d.daily_patrol_enabled,
            gate_running: running, gate_mode: mode, pf_guard_configured: d.pf_guard_configured, usage: d.usage
        ))
    }

    func replacingIdentity(expectedIP: String, proxyPort: Int, targetTZ: String) -> TelemetrySnapshot {
        TelemetrySnapshot(
            expected_ip: expectedIP, proxy_port: proxyPort, target_tz: targetTZ,
            region_short: region_short, region_full: region_full,
            proxy: proxy, tun: tun, claude_edge: claude_edge, api_edge: nil,
            proxy_canary: nil, system_canary: nil,
            api_latency: Self.initial.api_latency,
            defenses: defenses, checked_at: checked_at
        )
    }
}

extension SpaceExitMeasurementModel {
    static func verifiedPort(_ port: Int, vpn: Bool, excluding gatePort: Int?) -> Int? {
        if vpn { return port == 0 ? 0 : nil }
        return proxyPort(String(port), excluding: gatePort)
    }

    static func editorPort(preferred: Int?, fallback: Int, excluding gatePort: Int?) -> Int? {
        if let preferred, let valid = proxyPort(String(preferred), excluding: gatePort) { return valid }
        return proxyPort(String(fallback), excluding: gatePort)
    }
}

/// Display only. A cached RTT must never count as a successful probe.
struct MenuLatency {
    struct Route: Equatable {
        let revision: LaunchCheckRevision
        let epoch: UInt64
        let ip: String
        let port: Int
    }

    private var route: Route?
    private var ms: Int?
    private(set) var deadline: ContinuousClock.Instant?
    private(set) var missing = false

    func value(for current: Route, now: ContinuousClock.Instant = .now) -> Int? {
        guard current == route, let deadline, now < deadline else { return nil }
        return ms
    }

    // Retry the first miss only. Skipped checks and retries never renew the sample.
    mutating func record(route current: Route?, ms sample: Int?, age: Int?, skipped: Bool,
                         now: ContinuousClock.Instant = .now) -> Bool {
        if current != route || current == nil { self = Self() }
        guard let current else { return false }
        route = current
        guard let sample else {
            let retry = skipped || !missing
            missing = true
            return retry
        }
        missing = false
        ms = sample
        let remaining = 60 - min(60, max(0, age ?? 60))
        let expiry = now.advanced(by: .seconds(remaining))
        deadline = skipped ? min(deadline ?? expiry, expiry) : expiry
        return false
    }
}

extension DetectResultModel {
    /// An older core can return a system-only address in exit_ip. Never offer
    /// that value to the wizard. Existing bindings also require API evidence.
    var canSuggestExit: Bool {
        guard proxy_reachable, tun_matches, !exit_ip.isEmpty, exit_ip == tun_ip else { return false }
        return api_edge?.verified(for: exit_ip) ?? !already_configured
    }

    var exitCheckLabel: String {
        if canSuggestExit { return api_edge == nil ? "网页与系统出口一致" : "三条通道出口一致" }
        if !proxy_reachable { return "线路未连通" }
        if !tun_matches || tun_ip != exit_ip { return "系统出口待核验" }
        return "API 出口待核验"
    }
}
