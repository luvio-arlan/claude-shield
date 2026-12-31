/// Readiness describes the protected launch path. Only a live process can be protecting a session.
enum ApplicationProtection: Equatable {
    case ready, protecting, unprotected, pending, unavailable, unsupported, needsSetup, network

    static func evaluate(networkReady: Bool, running: Bool, configured: Bool,
                         unprotected: Bool = false) -> Self {
        if unprotected { return .unprotected }
        guard networkReady else { return .network }
        guard configured else { return running ? .pending : .needsSetup }
        return running ? .protecting : .ready
    }

    static func desktop(_ snapshot: TelemetrySnapshot, networkReady: Bool) -> Self {
        let d = snapshot.defenses
        if networkReady && !snapshot.desktopRunning && !d.original_hidden && !d.original_app_exposed {
            return .unavailable
        }
        return evaluate(networkReady: networkReady, running: snapshot.desktopRunning,
                        configured: snapshot.desktopRunning || (d.original_hidden && !d.original_app_exposed),
                        unprotected: snapshot.desktopUnprotected)
    }

    static func code(_ snapshot: TelemetrySnapshot, networkReady: Bool) -> Self {
        evaluate(networkReady: networkReady, running: snapshot.hasActiveCLI,
                 configured: snapshot.defenses.cli_ready, unprotected: snapshot.hasUnprotectedCLI)
    }

    static func aegis(_ app: AegisStatusModel?, networkReady: Bool, profileID: String?, gatePort: Int?) -> Self {
        guard let app else { return .pending }
        guard app.supported else { return .unsupported }
        guard app.installed else { return .unavailable }
        guard networkReady else { return .network }
        guard app.configured else { return .needsSetup }
        guard app.gate_ready, app.gate_port > 0, app.gate_port == gatePort,
              !app.identity.profile_id.isEmpty, app.identity.profile_id == profileID else { return .pending }
        return app.running ? .protecting : .ready
    }
}

extension TelemetrySnapshot {
    var unprotectedProcessName: String? {
        if desktopUnprotected && hasUnprotectedCLI { return "桌面版和 Claude Code" }
        if desktopUnprotected { return "Claude 桌面版" }
        return hasUnprotectedCLI ? "Claude Code" : nil
    }
}
