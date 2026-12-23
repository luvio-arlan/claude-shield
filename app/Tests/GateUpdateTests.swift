import Foundation

@main struct GateUpdateTests {
    static func main() throws {
        func launch(_ ok: Bool, warning: Bool = false, tun: String = "192.0.2.2", region: String = "US") -> LaunchGuardContext {
            LaunchGuardContext(currentIP: "192.0.2.2", lastLaunchIP: nil, expectedIP: ok ? "192.0.2.2" : "192.0.2.1",
                               tunIP: tun, gateOK: ok, gateError: ok ? nil : "出口不一致", claudeLoc: region,
                               purity: nil, ipChangedFromLast: false, purityBelowThreshold: warning, threshold: 78)
        }
        precondition(launch(true).allowsLaunch())
        let warning = launch(true, warning: true)
        precondition(!warning.allowsLaunch() && warning.allowsLaunch(ignoringWarnings: true))
        let drift = launch(false)
        precondition(!drift.allowsLaunch(ignoringWarnings: true) && drift.canAdoptExit)
        precondition(!launch(false, tun: "无法连通").canAdoptExit && !launch(false, region: "XX").canAdoptExit)
        precondition(SpaceExitMeasurementModel.proxyPort(" 7890 ", excluding: 17897) == 7890)
        for invalid in ["", "0", "65536", "17897", "999999999999999999999999"] {
            precondition(SpaceExitMeasurementModel.proxyPort(invalid, excluding: 17897) == nil)
        }
        let decoder = JSONDecoder()
        precondition(TelemetrySnapshot.initial.proxy.statusHint("检查端口") == "检测中…")
        let down = try decoder.decode(ChannelProbeModel.self, from: Data(#"{"ip":"无法连通","reachable":false}"#.utf8))
        precondition(down.statusHint("检查端口") == "检查端口")
        let encoded = try JSONEncoder().encode(TelemetrySnapshot.initial)
        var fixture = try JSONSerialization.jsonObject(with: encoded) as! [String: Any]
        fixture["expected_ip"] = "192.0.2.1"
        for key in ["proxy", "tun", "claude_edge"] {
            fixture[key] = ["ip": "192.0.2.1", "reachable": true, "loc": "?"] as [String: Any]
        }
        let unknown = try decoder.decode(TelemetrySnapshot.self, from: JSONSerialization.data(withJSONObject: fixture))
        precondition(!unknown.exitRegionKnown && !unknown.isSafe, "A malformed region cannot authorize reopen")
        func gate(_ pid: Int, _ revision: Int, _ mode: String) throws -> ProxyGateStatusModel {
            let values: [String: Any] = [
                "running": true, "daemon_pid": pid, "status_revision": revision, "mode": mode,
                "gate_port": 17897, "upstream_port": 7897, "active_tunnels": 0, "total_allowed": 0,
                "blocked_telemetry": 0, "blocked_fail_closed": 0, "telemetry_block_enabled": true, "recent_audit": []
            ]
            return try decoder.decode(ProxyGateStatusModel.self, from: JSONSerialization.data(withJSONObject: values))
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
        for reason in ["route_changed", "network_changed", "utun_changed", "tun_lost", "ip_drift"] {
            cooldownRaw["reason"] = reason
            let changed = try decoder.decode(ProxyGateStatusModel.self, from: JSONSerialization.data(withJSONObject: cooldownRaw))
            precondition(changed.signalsRouteChange(after: current) && !changed.signalsRouteChange(after: changed))
        }
        print("Live gate state checks passed (500 transitions, stale replies, daemon restart, cooldown DTO).")
    }
}
