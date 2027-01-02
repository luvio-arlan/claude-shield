import Foundation
import Darwin

@main struct GateUpdateTests {
    static func main() throws {
        try SetupFormTests.run()
        precondition(CityScene.resolve(" Tokyo ").index == 12)
        precondition(CityScene.resolve("北京市").title == "北京")
        precondition(CityScene.resolve("Zürich").title == "苏黎世")
        precondition(CityScene.resolve("Nairobi").index == 71)
        precondition(CityScene.resolve("Reykjavík") == CityScene(title: "Reykjavík", index: 0))
        precondition(CityScene.resolve(nil) == CityScene(title: "位置未知", index: 0))
        precondition(CityScene.background(forTimeZone: "America/Los_Angeles").title == "洛杉矶")
        precondition(CityScene.background(forTimeZone: "Europe/Berlin").title == "法兰克福")
        precondition(CityScene.resolve("Berlin").title == "柏林")
        precondition(CityScene.background(forTimeZone: "Asia/Tokyo").index == 12)
        precondition(ApplicationProtection.evaluate(networkReady: true, running: false, configured: true) == .ready)
        precondition(ApplicationProtection.evaluate(networkReady: true, running: true, configured: true) == .protecting)
        precondition(ApplicationProtection.evaluate(networkReady: true, running: false, configured: false) == .needsSetup)
        precondition(ApplicationProtection.evaluate(networkReady: true, running: true, configured: false) == .pending)
        for running in [true, false] {
            precondition(ApplicationProtection.evaluate(networkReady: false, running: running, configured: true) == .network)
            precondition(ApplicationProtection.evaluate(networkReady: false, running: running, configured: true, unprotected: true) == .unprotected)
        }
        let urgent = TelemetryRequest(mode: .light, resetPool: true, userInitiated: false, skipApiOverride: true)
        let manual = TelemetryRequest(mode: .full, resetPool: true, userInitiated: true, skipApiOverride: nil)
        let tick = TelemetryRequest(mode: .light, resetPool: false, userInitiated: false, skipApiOverride: false)
        let automatic = TelemetryRequest(mode: .full, resetPool: true, userInitiated: false, skipApiOverride: nil)
        precondition(automatic.mode == .light && automatic.skipApiOverride == true)
        precondition(manual.mode == .full && manual.skipApiOverride == nil)
        let afterSwitch = tick.merging(urgent.merging(manual))
        precondition(afterSwitch.mode == .light && afterSwitch.resetPool && afterSwitch.skipApiOverride == true)
        precondition(!afterSwitch.userInitiated && manual.merging(tick).userInitiated)
        func launch(_ ok: Bool, warning: Bool = false, tun: String = "192.0.2.2", region: String = "US", edge: String? = "192.0.2.2") -> LaunchGuardContext {
            LaunchGuardContext(currentIP: "192.0.2.2", lastLaunchIP: nil, expectedIP: ok ? "192.0.2.2" : "192.0.2.1",
                               tunIP: tun, edgeIP: edge, gateOK: ok, gateError: ok ? nil : "出口不一致", claudeLoc: region,
                               purity: nil, ipChangedFromLast: false, purityBelowThreshold: warning, threshold: 78)
        }
        precondition(!launch(true).allowsLaunch())
        var blocked = launch(false, tun: "192.0.2.1")
        precondition(blocked.apiSkipped && blocked.routeAnomalyCount == 1)
        precondition(!blocked.allowsLaunch(ignoringWarnings: true))
        let warning = launch(true, warning: true)
        precondition(!warning.allowsLaunch() && !warning.allowsLaunch(ignoringWarnings: true))
        var auditCalls = 0
        for ignore in [true, false] {
            _ = LaunchGuardContext.launchPurity(currentIP: warning.currentIP, cached: nil, ignoringWarnings: ignore) {
                auditCalls += 1
                return nil
            }
            precondition(auditCalls == (ignore ? 1 : 2), "Overrides must also check missing evidence")
        }
        let checked = LaunchCheckRevision(profile: 1, route: 2, expectedIP: warning.currentIP, proxyPort: 7890, profileID: "primary")
        let path = MenuLatency.Route(revision: checked, epoch: 1, ip: warning.currentIP, port: 7890)
        let changed = MenuLatency.Route(revision: checked, epoch: 2, ip: warning.currentIP, port: 7890)
        var latency = MenuLatency()
        let start = ContinuousClock.now
        precondition(!latency.record(route: path, ms: 326, age: 0, skipped: false, now: start))
        precondition(!latency.record(route: path, ms: 326, age: 10, skipped: true, now: start + .seconds(11)))
        precondition(latency.record(route: path, ms: nil, age: nil, skipped: false))
        precondition(!latency.record(route: path, ms: nil, age: nil, skipped: false))
        precondition(latency.value(for: path, now: start + .seconds(59)) == 326)
        precondition(latency.value(for: path, now: start + .seconds(60)) == nil)
        precondition(latency.value(for: changed) == nil)
        precondition(!latency.record(route: path, ms: 280, age: 5, skipped: false, now: start))
        precondition(latency.value(for: path) == 280 && !latency.missing)
        precondition(latency.value(for: path, now: start + .seconds(55)) == nil)
        precondition(!latency.record(route: nil, ms: nil, age: nil, skipped: false))
        precondition(latency.value(for: path) == nil)
        precondition(latency.record(route: changed, ms: nil, age: nil, skipped: true))
        precondition(latency.value(for: changed) == nil)
        func adopted(profile: UInt64 = 2, route: UInt64 = 2, port: Int = 7890, id: String = "primary") -> LaunchCheckRevision {
            LaunchCheckRevision(profile: profile, route: route, expectedIP: "192.0.2.3", proxyPort: port, profileID: id)
        }
        precondition(adopted().matchesAdoption(from: checked, exit: "192.0.2.3"))
        for invalid in [adopted(profile: 1), adopted(profile: 3), adopted(route: 3), adopted(port: 7891), adopted(id: "id-abcd")] {
            precondition(!invalid.matchesAdoption(from: checked, exit: "192.0.2.3"))
        }
        precondition(!adopted().matchesAdoption(from: checked, exit: "192.0.2.4"))
        precondition(!launch(false, region: "").canAdoptExit && !launch(false, edge: nil).canAdoptExit)
        let drift = launch(false)
        precondition(!drift.allowsLaunch(ignoringWarnings: true) && drift.canAdoptExit)
        precondition(!launch(false, tun: "无法连通").canAdoptExit && !launch(false, region: "XX").canAdoptExit)
        let basePurityJSON: [String: Any] = [
            "checked_at": purityTimestampFormatter.string(from: Date()), "exit_ip": "192.0.2.2", "expected_ip": "192.0.2.2",
            "claude_edge_ip": "192.0.2.2", "tun_ip": "192.0.2.2", "dual_channel_match": true, "claude_edge_match": true,
            "country_code": "US", "country": "United States", "region": "CA", "city": "LA", "isp": "ISP", "asn": "AS1",
            "ip_type": "Residential", "is_residential": true, "is_hosting": false, "is_proxy_or_vpn": false,
            "is_tor": false, "is_broadcast": false, "is_blacklisted": false, "region_supported": true,
            "target_timezone": "America/Los_Angeles", "timezone_aligned": true,
            "dns_proxy": ["leaked": false], "dns_tun": ["leaked": false],
            "dns_leak": false, "dns_ecs_leak": false, "ipv6_leak": false,
            "purity_score": 70, "grade": "B", "verdict": "B", "factors": []
        ]
        func purityWith(_ patch: [String: Any]) throws -> PurityReport {
            var d = basePurityJSON
            for (k, v) in patch { d[k] = v }
            return try JSONDecoder().decode(PurityReport.self, from: JSONSerialization.data(withJSONObject: d))
        }
        let unavailable = try purityWith(["exit_ip": "无法连通"])
        precondition(!unavailable.hasExitMeasurement)
        let auditRevision = LaunchCheckRevision(profile: 1, route: 1, expectedIP: "192.0.2.2", proxyPort: 7897, profileID: "current")
        let blockedReport = try purityWith(["tun_ip": "198.51.100.2", "dual_channel_match": false])
        precondition(blockedReport.historyNote(revision: auditRevision, current: auditRevision) == nil)
        precondition(blockedReport.historyNote(revision: nil, current: auditRevision) != nil)
        precondition(blockedReport.serviceCheck.label == "系统偏离" && blockedReport.serviceCheck.tone == .danger)
        precondition(!blockedReport.apiVerified)
        let knownRisk = try purityWith(["dns_leak": true])
        let inconclusive = try purityWith(["purity_score": 90])
        let resolver: [String: Any] = ["geo": "US", "ip": "1.1.1.1", "leaked": false]
        let previousFormat = try purityWith(["dns_proxy": resolver, "dns_tun": resolver])
        precondition(previousFormat.dnsStatus == .unverified)
        let resolved = try purityWith(["purity_score": 90, "dns_verified": true,
                                       "dns_proxy": resolver, "dns_tun": resolver])
        precondition(resolved.dnsStatus == .clean)
        let partialDNS = try purityWith(["dns_verified": true, "dns_proxy": resolver])
        precondition(partialDNS.dnsStatus == .unverified)
        let retained = LaunchGuardContext.launchPurity(currentIP: warning.currentIP, cached: knownRisk,
            ignoringWarnings: false, recheck: true) { inconclusive }
        precondition(retained?.dns_leak == true, "An incomplete check must not clear known DNS leakage")
        let routeRisk = try purityWith(["ipv6_route_risk": true])
        let noPublicRoute = try purityWith(["ipv6_route_risk": false, "ipv6_rules_verified": false])
        for sample in [nil, inconclusive, noPublicRoute] as [PurityReport?] {
            let result = LaunchGuardContext.launchPurity(currentIP: warning.currentIP, cached: routeRisk,
                ignoringWarnings: true, recheck: true) { sample }
            precondition(result?.ipv6_route_risk == (sample?.ipv6_route_risk != false),
                         "An unknown IPv6 result must not clear a known public route")
        }
        let other = try purityWith(["exit_ip": "192.0.2.99"])
        let stale = try purityWith(["checked_at": "2001-01-01 00:00:00", "purity_score": 95])
        for ignore in [true, false] {
            precondition(LaunchGuardContext.launchPurity(currentIP: warning.currentIP, cached: stale,
                ignoringWarnings: ignore, recheck: true) { nil } == nil)
            precondition(LaunchGuardContext.launchPurity(currentIP: warning.currentIP, cached: nil,
                ignoringWarnings: ignore, recheck: true) { stale } == nil)
        }
        precondition(stale.ipv6Label == "未核验")
        let updated = LaunchGuardContext.launchPurity(currentIP: warning.currentIP, cached: stale,
            ignoringWarnings: false) { knownRisk }
        precondition(updated?.dns_leak == true, "Expired scores must not hide new critical findings")
        let overrideUpdated = LaunchGuardContext.launchPurity(currentIP: warning.currentIP, cached: stale,
            ignoringWarnings: true) { knownRisk }
        precondition(overrideUpdated?.dns_leak == true, "Ignoring advisory warnings must still refresh expired scores to catch new critical findings")
        let nowFmt = DateFormatter()
        nowFmt.calendar = Calendar(identifier: .gregorian)
        nowFmt.locale = Locale(identifier: "en_US_POSIX")
        nowFmt.dateFormat = "yyyy-MM-dd HH:mm:ss"
        let freshCached = try purityWith(["checked_at": nowFmt.string(from: Date()), "purity_score": 92,
                                          "api_edge": ["ip": "192.0.2.2", "reachable": true, "loc": "US"]])
        var freshFetches = 0
        let reused = LaunchGuardContext.launchPurity(currentIP: warning.currentIP, cached: freshCached,
            ignoringWarnings: false, recheck: false) { freshFetches += 1; return nil }
        precondition(reused?.purity_score == 92 && freshFetches == 0, "Fresh matching cached purity must be reused without refetch")
        precondition(warning.badgeText == "纯净度未完成校验", "Missing purity report must surface unverified warning copy")
        for fresh in [nil, other, resolved] as [PurityReport?] {
            let result = LaunchGuardContext.launchPurity(currentIP: warning.currentIP, cached: knownRisk,
                ignoringWarnings: false, recheck: true) { fresh }
            precondition(result?.dns_leak == (fresh?.exit_ip != warning.currentIP))
        }
        let gradeB = LaunchGuardContext(
            currentIP: "192.0.2.2", lastLaunchIP: nil, expectedIP: "192.0.2.2", tunIP: "192.0.2.2", edgeIP: "192.0.2.2",
            gateOK: true, gateError: nil, claudeLoc: "US", purity: try purityWith([:]),
            ipChangedFromLast: false, purityBelowThreshold: true, threshold: 78
        )
        precondition(!gradeB.isCritical && !gradeB.allowsLaunch() && gradeB.allowsLaunch(ignoringWarnings: true))
        for patch in [
            ["dns_leak": true], ["dns_ecs_leak": true], ["ipv6_leak": true], ["ipv6_route_risk": true], ["is_tor": true],
            ["dns_proxy": ["leaked": true]], ["dns_tun": ["leaked": true]],
            ["tun_ip": "198.51.100.1", "dual_channel_match": false], ["claude_edge_ip": "198.51.100.1", "claude_edge_match": false],
            ["is_blacklisted": true], ["region_supported": false], ["purity_score": 59]
        ] as [[String: Any]] {
            let crit = LaunchGuardContext(
                currentIP: "192.0.2.2", lastLaunchIP: nil, expectedIP: "192.0.2.2", tunIP: "192.0.2.2", edgeIP: "192.0.2.2",
                gateOK: true, gateError: nil, claudeLoc: "US", purity: try purityWith(patch),
                ipChangedFromLast: false, purityBelowThreshold: true, threshold: 78
            )
            precondition(crit.isCritical && !crit.allowsLaunch(ignoringWarnings: true), "Critical hazard must never be bypassed: \(patch)")
        }
        precondition(SpaceExitMeasurementModel.verifiedPort(0, vpn: true, excluding: 17897) == 0)
        precondition(SpaceExitMeasurementModel.verifiedPort(0, vpn: false, excluding: 17897) == nil)
        precondition(SpaceExitMeasurementModel.verifiedPort(7897, vpn: true, excluding: 17897) == nil)
        precondition(SpaceExitMeasurementModel.editorPort(preferred: 10808, fallback: 7897, excluding: 17897) == 10808)
        for missing in [nil, 0, 17897, 65536] as [Int?] {
            precondition(SpaceExitMeasurementModel.editorPort(preferred: missing, fallback: 7897, excluding: 17897) == 7897)
        }
        precondition(SpaceExitMeasurementModel.editorPort(preferred: nil, fallback: 17897, excluding: 17897) == nil)
        precondition(SpaceExitMeasurementModel.proxyPort(" 7890 ", excluding: 17897) == 7890)
        for invalid in ["", "0", "65536", "17897", "999999999999999999999999"] {
            precondition(SpaceExitMeasurementModel.proxyPort(invalid, excluding: 17897) == nil)
        }
        let decoder = JSONDecoder()
        precondition(TelemetrySnapshot.initial.proxy.statusHint("检查端口") == "检测中…")
        let down = try decoder.decode(ChannelProbeModel.self, from: Data(#"{"ip":"无法连通","reachable":false}"#.utf8))
        precondition(down.statusHint("检查端口") == "检查端口")
        func firewall(installed: Bool, active: Bool, verified: Bool, count: Int) -> PfGuardStatusModel {
            PfGuardStatusModel(anchor_name: "test", anchor_file_exists: installed, pf_conf_hooked: installed,
                               launch_daemon_installed: installed, kernel_verified: verified, active_rules_count: count,
                               active: active, loaded_rules: "", verified_at: nil, note: "")
        }
        let off = firewall(installed: false, active: false, verified: false, count: 0)
        let on = firewall(installed: true, active: true, verified: true, count: 20)
        precondition(!off.needsReactivation && !off.isVerified && on.isVerified && !on.needsReactivation)
        for broken in [firewall(installed: true, active: false, verified: false, count: 0),
                       firewall(installed: true, active: true, verified: false, count: 20),
                       firewall(installed: true, active: true, verified: true, count: 0)] {
            precondition(broken.needsReactivation && !broken.isVerified)
            func score(_ pf: PfGuardStatusModel) -> Int {
                ProtectionReadiness.score(ProtectionReadiness.build(.init(snapshot: .initial, hasCurrentRoute: false, pf: pf, aegis: nil,
                    systemURLRouterActive: false, firewallBusy: false, hideOriginalBusy: false)))
            }
            precondition(score(broken) + 1 == score(on))
        }
        let encoded = try JSONEncoder().encode(TelemetrySnapshot.initial)
        var fixture = try JSONSerialization.jsonObject(with: encoded) as! [String: Any]
        fixture["expected_ip"] = "192.0.2.1"
        for key in ["proxy", "tun", "claude_edge"] {
            fixture[key] = ["ip": "192.0.2.1", "reachable": true, "loc": "?"] as [String: Any]
        }
        let unknown = try decoder.decode(TelemetrySnapshot.self, from: JSONSerialization.data(withJSONObject: fixture))
        precondition(!unknown.exitRegionKnown && !unknown.isSafe, "A malformed region cannot authorize reopen")
        fixture["tun"] = ["ip": "192.0.2.1", "reachable": true, "loc": "US"] as [String: Any]
        fixture["claude_edge"] = ["ip": "无法连通", "reachable": false] as [String: Any]
        let fallback = try decoder.decode(TelemetrySnapshot.self, from: JSONSerialization.data(withJSONObject: fixture))
        precondition(fallback.proxyOK && fallback.tunOK && !fallback.exitRegionKnown && !fallback.isSafe)
        precondition(!fallback.isConfirmedIPDrift, "An unavailable service edge is not confirmed drift")
        func route(_ patch: [String: Any]) throws -> TelemetrySnapshot {
            let fields = fixture.merging(patch) { _, fresh in fresh }
            return try decoder.decode(TelemetrySnapshot.self, from: JSONSerialization.data(withJSONObject: fields))
        }
        let bound: [String: Any] = ["ip": "192.0.2.1", "reachable": true, "loc": "US"]
        let otherExit: [String: Any] = ["ip": "198.51.100.2", "reachable": true, "loc": "US"]
        for key in ["proxy", "tun", "claude_edge"] { fixture[key] = bound }
        let legacy = try route([:])
        precondition(!legacy.isSafe && !legacy.isConfirmedIPDrift, "No API proof, even with healthy web/system channels")
        let unknownAPI = try route(["api_edge": ["reachable": false, "ip": "无法连通"]])
        precondition(!unknownAPI.isSafe && !unknownAPI.isConfirmedNetworkBreach)
        let splitAPI = try route(["api_edge": otherExit])
        precondition(splitAPI.apiDrift && splitAPI.driftIP == "198.51.100.2" && !splitAPI.isSafe && !splitAPI.canAdoptRoute)
        let apiBanned = try route(["api_edge": ["ip": "192.0.2.1", "reachable": true, "loc": "HK"]])
        precondition(apiBanned.regionBanned && !apiBanned.isSafe)
        let safe = try route(["api_edge": bound, "proxy_canary": bound])
        precondition(safe.isSafe && !safe.hasSplitRoute && safe.apiOK)
        func diagnostics(_ snapshot: TelemetrySnapshot) -> String {
            DiagnosticsSummary.render(.init(appVersion: "13.0.0", coreVersion: nil, osVersion: "macOS",
                snapshot: snapshot, hasCurrentRoute: true, gate: nil, pf: nil, purity: nil, checklist: []))
        }
        let measuredAPI = try route(["api_edge": bound, "api_latency": ["warm_rtt_ms": 123, "sample_age_secs": 89]])
        let oldAPI = try route(["api_edge": bound, "api_latency": ["warm_rtt_ms": 123, "sample_age_secs": 90]])
        precondition(diagnostics(measuredAPI).contains("API 延迟：123 ms"))
        precondition(diagnostics(oldAPI).contains("API 延迟：—"))
        let privateProbe = try route(["api_edge": ["ip": "198.51.100.2", "reachable": true, "loc": "US",
                                                   "colo": "secret.example"], "api_latency": ["warm_rtt_ms": 123]])
        let mismatch = diagnostics(privateProbe)
        precondition(mismatch.contains("Claude API：与绑定不符") && !mismatch.contains("或待核验"))
        precondition(!mismatch.contains("secret.example") && !mismatch.contains("198.51.100.2") && !mismatch.contains("123 ms"))
        precondition(diagnostics(unknownAPI).contains("Claude API：不可达"))
        precondition(diagnostics(legacy).contains("Claude API：未核验"))
        precondition(diagnostics(apiBanned).contains("Claude API：地区受限"))
        let rawSplit = try route(["api_edge": bound, "system_canary": otherExit])
        let proxySplit = try route(["api_edge": bound, "proxy_canary": otherExit])
        for split in [rawSplit, proxySplit] {
            precondition(split.hasSplitRoute && split.isSafe && !split.isConfirmedNetworkBreach)
            precondition(split.replacingDefenses(split.defenses).hasSplitRoute)
        }
        precondition(rawSplit.rawSystem.ip == "198.51.100.2" && rawSplit.tun.ip == "192.0.2.1")
        let systemSplit = try route(["system_canary": bound, "proxy_canary": bound,
                                     "tun": ["ip": "198.51.100.2", "reachable": true, "loc": "SG"]])
        precondition(systemSplit.hasSplitRoute && !systemSplit.isSafe && systemSplit.isConfirmedNetworkBreach)
        precondition(systemSplit.driftIP == "198.51.100.2" && !systemSplit.canAdoptRoute)
        precondition(systemSplit.apiLabel == "出口异常，已跳过")
        precondition(systemSplit.routeStatus(systemSplit.tun).failed && systemSplit.routeStatus(systemSplit.claude_edge).verified)
        blocked.apiProbe = unknownAPI.api_edge
        precondition(!blocked.apiSkipped && blocked.routeAnomalyCount == 2)
        precondition(!safe.replacingIdentity(expectedIP: "192.0.2.1", proxyPort: 1234, targetTZ: "UTC").isSafe)
        let rawFailure = try route(["api_edge": bound, "system_canary": otherExit, "tun": ["reachable": false, "ip": "无法连通"]])
        precondition(!rawFailure.isSafe && !rawFailure.isConfirmedIPDrift, "A transit sample cannot stand in for a failed confirmation")
        let partial = try route(["api_edge": bound, "tun": ["reachable": true, "ip": "192.0.2.1"]])
        precondition(!partial.isSafe && !partial.exitRegionKnown)
        let candidate = try route(["proxy": otherExit, "claude_edge": otherExit, "tun": otherExit])
        precondition(candidate.canAdoptRoute && !candidate.isSafe)
        var adoption = drift
        adoption.apiProbe = splitAPI.api_edge
        precondition(!adoption.canAdoptExit, "A divergent API must prevent offering adoption")
        adoption.apiProbe = unknownAPI.api_edge
        precondition(!adoption.canAdoptExit)
        adoption.apiProbe = try purityWith(["api_edge": ["reachable": true, "ip": "192.0.2.2", "loc": "US"]]).api_edge
        precondition(adoption.canAdoptExit)
        let splitReport = try purityWith(["api_edge": bound])
        precondition(!splitReport.apiVerified && splitReport.serviceCheck.tone == .danger)
        func gate(_ pid: Int, _ revision: Int, _ mode: String, cut: Int? = nil, reason: String? = nil) throws -> ProxyGateStatusModel {
            var values: [String: Any] = [
                "running": true, "daemon_pid": pid, "status_revision": revision, "mode": mode,
                "gate_port": 17897, "upstream_port": 7897, "active_tunnels": 0, "total_allowed": 0,
                "blocked_telemetry": 0, "blocked_fail_closed": 0, "telemetry_block_enabled": true, "recent_audit": []
            ]
            values["reason"] = reason
            if let cut {
                values["cut_revision"] = cut
                values["core_version"] = "test"
                if mode == "frozen_sleep" { values["reason"] = "exit_verifying" }
            }
            return try decoder.decode(ProxyGateStatusModel.self, from: JSONSerialization.data(withJSONObject: values))
        }
        let held = try gate(10, 2, "frozen_sleep", cut: 1)
        let opened = try gate(10, 3, "open", cut: 1)
        precondition(opened.reopensSameCut(held, version: "test"))
        do {
            let paused = try gate(11, 7, "paused", cut: 4, reason: "manual_pause")
            let manual = paused.recoveryRequest(version: "test")
            precondition(manual?.action == "resume_manual" && manual?.reason == "11:4")
            precondition(held.recoveryRequest(version: "test")?.action == "verify_now")
            precondition(paused.recoveryRequest(version: "older") == nil)
            for reason in ["space_switch", "space_purify", "node_switch", "space_probe"] {
                let owned = try gate(11, 7, "paused", cut: 4, reason: reason)
                precondition(owned.recoveryRequest(version: "test") == nil)
            }
            precondition(!opened.reopensSameCut(held, version: "old"))
        }
        for invalid in try [gate(10, 4, "open", cut: 2), gate(11, 3, "open", cut: 1),
                            gate(10, 3, "open"), gate(10, 1, "open", cut: 1), gate(10, 3, "paused", cut: 1)] {
            precondition(!invalid.reopensSameCut(held, version: "test"))
        }
        var current = try gate(10, 0, "open")
        for i in 1...500 {
            let newer = try gate(10, i, i % 2 == 0 ? "open" : "tripped_drift")
            precondition(newer.canFollow(current) && !current.canFollow(newer))
            let merged = unknown.withLiveGate(newer)
            precondition(merged.defenses.gateModeValue == newer.mode && merged.defenses.isGateRunning)
            current = newer
        }
        let replacement = try gate(11, 0, "paused")
        precondition(replacement.canFollow(current))
        var cooldownRaw: [String: Any] = [
            "running": true, "daemon_pid": 11, "status_revision": 2, "mode": "tripped_drift",
            "gate_port": 17897, "upstream_port": 7897, "active_tunnels": 0, "total_allowed": 0,
            "blocked_telemetry": 0, "blocked_fail_closed": 3, "telemetry_block_enabled": true,
            "cooldown_remaining_secs": 18, "recent_audit": []
        ]
        let cooled = try decoder.decode(ProxyGateStatusModel.self, from: JSONSerialization.data(withJSONObject: cooldownRaw))
        precondition(cooled.cooldown_remaining_secs == 18 && cooled.isClosedByGate)
        precondition(!cooled.signalsRouteChange(after: current))
        for reason in ["route_changed", "binding_changed", "network_changed", "utun_changed", "tun_lost", "ip_drift"] {
            cooldownRaw["reason"] = reason
            let changed = try decoder.decode(ProxyGateStatusModel.self, from: JSONSerialization.data(withJSONObject: cooldownRaw))
            precondition(changed.signalsRouteChange(after: current) && !changed.signalsRouteChange(after: changed))
            precondition(changed.signalsRouteChange(after: current, adopting: true) == (reason != "binding_changed"))
        }
        do {
            func detected(_ reachable: Bool = true, matches: Bool = true, configured: Bool = false,
                          tun: String = "192.0.2.1", api: String? = nil) throws -> DetectResultModel {
                var fields: [String: Any] = [
                    "proxy_port": 7897, "proxy_reachable": reachable, "tun_matches": matches,
                    "exit_ip": "192.0.2.1", "tun_ip": tun, "already_configured": configured,
                    "detected_tz": "UTC", "country_code": "US", "city": "", "isp": "",
                    "claude_app_installed": false, "claude_app_hidden": false
                ]
                if let api { fields["api_edge"] = ["ip": api, "reachable": true, "loc": "US"] as [String: Any] }
                return try decoder.decode(DetectResultModel.self, from: JSONSerialization.data(withJSONObject: fields))
            }
            for result in try [detected(false), detected(matches: false), detected(tun: "192.0.2.2"),
                               detected(configured: true), detected(api: "192.0.2.2")] {
                precondition(!result.canSuggestExit)
            }
            for result in try [detected(), detected(configured: true, api: "192.0.2.1")] {
                precondition(result.canSuggestExit && result.exitCheckLabel.contains("一致"))
            }
        }
        do {
            let fm = FileManager.default
            let directory = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
            try fm.createDirectory(at: directory, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
            defer { try? fm.removeItem(at: directory) }
            let file = directory.appendingPathComponent("pending_patrol_notify.json")
            let now = Date(timeIntervalSince1970: 10_000)
            func claim() -> PatrolNotice? { PatrolNotice.claim(in: directory, now: now) }
            let legacy = Data(#"{"unix_ts":9999,"title":"sensitive","body":"192.0.2.1","sound":"sensitive"}"#.utf8)
            try legacy.write(to: file)
            let notice = claim()!
            precondition(!notice.title.contains("sensitive") && !notice.body.contains("192.0.2.1"))
            precondition(notice.sound == nil && claim() == nil)
            try Data(#"{"unix_ts":9999,"alerts":2,"repaired":1}"#.utf8).write(to: file)
            let alert = claim()!
            precondition(alert.body.contains("2 项") && alert.sound == "Sosumi")
            for ts in [9099, 10001] {
                try JSONSerialization.data(withJSONObject: ["unix_ts": ts]).write(to: file)
                precondition(claim() == nil)
            }
            try Data(repeating: 65, count: 16_385).write(to: file)
            precondition(claim() == nil)
            let other = directory.appendingPathComponent("other")
            try legacy.write(to: other)
            try fm.createSymbolicLink(at: file, withDestinationURL: other)
            precondition(claim() == nil && fm.fileExists(atPath: other.path))
            try fm.removeItem(at: file)
            precondition(mkfifo(file.path, 0o600) == 0)
            precondition(claim() == nil)
            try fm.removeItem(at: file)
            try fm.createDirectory(at: file, withIntermediateDirectories: false)
            precondition(claim() == nil && fm.fileExists(atPath: file.path))
        }
        // One checklist drives both score and actions.
        let readySnapRaw: [String: Any] = [
            "expected_ip": "192.0.2.1", "proxy_port": 7897, "target_tz": "America/Los_Angeles",
            "region_short": "LA", "region_full": "Los Angeles",
            "proxy": ["ip": "192.0.2.1", "reachable": true, "loc": "US"],
            "tun": ["ip": "192.0.2.1", "reachable": true, "loc": "US"],
            "claude_edge": ["ip": "192.0.2.1", "reachable": true, "loc": "US"],
            "api_edge": ["ip": "192.0.2.1", "reachable": true, "loc": "US"],
            "api_latency": [:], "checked_at": "00:00:00",
            "defenses": [
                "oauth_locked": true, "original_hidden": true, "original_app_exposed": false,
                "sandbox_enabled": true, "telemetry_disabled": true,
                "desktop_proxy_bound": true, "desktop_quic_disabled": true, "desktop_webrtc_locked": true,
                "unprotected_cli_pids": [], "cli_ready": true,
                "login_item_enabled": true, "daily_patrol_enabled": true, "gate_running": true, "gate_mode": "open"
            ]
        ]
        let readySnap = try decoder.decode(TelemetrySnapshot.self, from: JSONSerialization.data(withJSONObject: readySnapRaw))
        precondition(ProtectionReadiness.builtins(readySnap.defenses, exitReady: true, login: .active).ready)
        precondition(ProtectionReadiness.builtins(readySnap.defenses, exitReady: false, login: .active).labels == "断线保护")
        precondition(ProtectionReadiness.builtins(readySnap.defenses, exitReady: true, login: .needsRouter).labels == "登录接管")
        for (key, title) in [("sandbox_enabled", "系统沙盒"), ("telemetry_disabled", "关闭非必要遥测"), ("cli_ready", "终端门禁")] {
            var raw = readySnapRaw["defenses"] as! [String: Any]
            raw[key] = false
            let model = try decoder.decode(LocalDefenseModel.self, from: JSONSerialization.data(withJSONObject: raw))
            let defaults = ProtectionReadiness.builtins(model, exitReady: true, login: .active)
            precondition(!defaults.ready && defaults.labels == title)
        }
        let installed = AegisStatusModel(brand: "Aegis", installed: true, app_path: nil, running: false,
            supported: true, configured: true, oauth_takeover: true, gate_ready: true, gate_port: 17897,
            identity: AegisIdentityModel(profile_id: "primary", profile_name: "Work", profile_color: "blue",
                store_uuid: "example", timezone: "UTC", language: "en", accept_language: "en", platform: "Mac",
                webrtc: "off"), proxy_mode: nil)
        let now = Date()
        precondition(RouteFreshness.isCurrent(now.addingTimeInterval(-12), now: now))
        for age in [nil, 46.0, -1.0] as [Double?] {
            precondition(!RouteFreshness.isCurrent(age.map { now.addingTimeInterval(-$0) }, now: now))
        }
        let staleItems = ProtectionReadiness.build(.init(snapshot: readySnap, hasCurrentRoute: false, pf: on,
            aegis: nil, systemURLRouterActive: true, firewallBusy: false, hideOriginalBusy: false))
        precondition(staleItems.filter { ["transport", "system", "login"].contains($0.id) }.allSatisfy { !$0.ok && $0.isPending })
        let paused = ProtectionReadiness.build(.init(snapshot: readySnap.replacingGate(running: true, mode: "paused"),
            hasCurrentRoute: true, pf: on, aegis: installed, systemURLRouterActive: true, firewallBusy: false, hideOriginalBusy: false))
        precondition(paused.first?.ok == false && paused.first?.value == "已暂停")
        precondition(!paused[1].ok && !ProtectionReadiness.repairs(paused).contains(.runCheckup))
        precondition(ProtectionReadiness.headline(paused).contains("已暂停"))
        precondition(paused.first { $0.id == "processes" }?.action != .launchClaude)
        let latestPause = try gate(10, 9, "paused", cut: 8, reason: "manual_pause")
        precondition(readySnap.withLiveGate(latestPause).defenses.gateModeValue == "paused")
        precondition(LoginTakeover.evaluate(locked: true, aegis: nil, routerActive: true) == .unknown)
        precondition(LoginTakeover.evaluate(locked: false, aegis: installed, routerActive: true) == .unlocked)
        precondition(LoginTakeover.evaluate(locked: true, aegis: installed, routerActive: false) == .needsRouter)
        let readyInput = ProtectionReadiness.Input(snapshot: readySnap, hasCurrentRoute: true, pf: on, aegis: installed,
                                                    systemURLRouterActive: true, firewallBusy: false, hideOriginalBusy: false)
        let readyItems = ProtectionReadiness.build(readyInput)
        precondition(readyItems.count == TelemetrySnapshot.defenseCount)
        precondition(ProtectionReadiness.score(readyItems) == 9)
        precondition(ProtectionReadiness.pendingActions(readyItems).isEmpty)
        let missingRouter = ProtectionReadiness.build(.init(snapshot: readySnap, hasCurrentRoute: true, pf: on, aegis: installed,
            systemURLRouterActive: false, firewallBusy: false, hideOriginalBusy: false))
        precondition(ProtectionReadiness.score(missingRouter) == 8)
        let degradedSnap = readySnap.replacingDefenses(LocalDefenseModel(
            oauth_locked: false, original_hidden: false, original_app_exposed: true, hide_original_enabled: true,
            sandbox_enabled: false, telemetry_disabled: false, desktop_pid: nil, desktop_pids: [],
            desktop_proxy_bound: true, desktop_bypass_locked: true, desktop_quic_disabled: true, desktop_webrtc_locked: true,
            active_cli_pids: [], unprotected_cli_pids: [], unprotected_cli_details: [], cli_ready: false,
            login_item_enabled: false, daily_patrol_enabled: false, gate_running: true, gate_mode: "open",
            pf_guard_configured: false, usage: nil
        ))
        let degraded = ProtectionReadiness.build(ProtectionReadiness.Input(
            snapshot: degradedSnap, hasCurrentRoute: true, pf: off, aegis: nil,
            systemURLRouterActive: false, firewallBusy: false, hideOriginalBusy: false))
        precondition(ProtectionReadiness.score(degraded) == 2)
        let repairItems = degraded + ProtectionReadiness.build(.init(snapshot: .initial, hasCurrentRoute: false, pf: off,
            aegis: nil, systemURLRouterActive: false, firewallBusy: false, hideOriginalBusy: false))
        precondition(ProtectionReadiness.repairs(repairItems) == [.hideOriginal, .enableFirewall, .runCheckup])
        precondition(ProtectionReadiness.pendingActions(degraded).count == degraded.count - ProtectionReadiness.score(degraded))
        precondition(ProtectionReadiness.headline(degraded).contains("可以补强"))
        precondition(ProtectionReadiness.headline(readyItems).contains("全部 9 项"))
        precondition(ProtectionReadiness.build(readyInput).allSatisfy { $0.title.isEmpty == false && $0.detail.isEmpty == false })
        let report = DiagnosticsSummary.render(DiagnosticsSummary.Input(
            appVersion: "13.0.0", coreVersion: "13.0.0", osVersion: "macOS 15.0",
            snapshot: readySnap, hasCurrentRoute: true, gate: cooled, pf: on, purity: try purityWith([:]), checklist: degraded))
        precondition(report.contains("13.0.0") && report.contains("防护项："))
        precondition(!report.contains("192.0.2.1"), "Diagnostics must never include the exit IP")
        precondition(report.contains("已隐去 IP"))
        precondition(DiagnosticsSummary.pfStateText(on).contains("20 条规则"))
        precondition(DiagnosticsSummary.gateStateText(cooled).hasPrefix("已拦截"))
        cooldownRaw["reason"] = "Work / secret.example?token=private"
        let unsafeGate = try decoder.decode(ProxyGateStatusModel.self, from: JSONSerialization.data(withJSONObject: cooldownRaw))
        let redacted = DiagnosticsSummary.render(.init(appVersion: "13.1.0", coreVersion: "192.0.2.123",
            osVersion: "macOS 15", snapshot: readySnap, hasCurrentRoute: false, gate: unsafeGate, pf: nil,
            purity: nil, checklist: staleItems))
        precondition(!redacted.contains("secret.example") && !redacted.contains("192.0.2.123"))
        precondition(!redacted.contains("已核验") && !redacted.contains("00:00:00"))
        precondition(readyItems.first { $0.id == "firewall" }?.changesState == false)
        precondition(readyItems.filter { ["transport", "system"].contains($0.id) }.allSatisfy { $0.action == .openPurity })
        print("Live gate state checks passed (500 transitions, stale replies, daemon restart, cooldown DTO, readiness checklist, private notifications, diagnostics).")
    }
}
