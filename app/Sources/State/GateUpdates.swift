import Foundation

extension ProxyGateStatusModel {
    func signalsRouteChange(after previous: ProxyGateStatusModel?) -> Bool {
        guard isClosedByGate, let reason,
              ["network_changed", "utun_changed", "tun_lost", "route_changed", "ip_drift"].contains(reason) else { return false }
        return previous?.reason != reason || previous?.mode != mode || previous?.displayObservedIP != displayObservedIP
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

extension TelemetrySnapshot {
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
            proxy: proxy, tun: tun, claude_edge: claude_edge, api_latency: api_latency,
            defenses: defenses, checked_at: checked_at
        )
    }
}
