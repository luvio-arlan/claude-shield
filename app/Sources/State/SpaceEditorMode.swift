import Foundation

enum SpaceEditorMode: Equatable {
    case create
    case edit(IdentityProfileModel)
    case editPort(IdentityProfileModel)

    var editingProfile: IdentityProfileModel? {
        switch self {
        case .edit(let profile), .editPort(let profile): return profile
        case .create: return nil
        }
    }

    func updatedBinding(group: String?, node: String?, clear: Bool) -> (group: String, node: String)? {
        let old = editingProfile
        if let group, let node, !group.isEmpty, !node.isEmpty {
            return old?.mihomo_group == group && old?.mihomo_node == node ? nil : (group, node)
        }
        return clear && (old?.mihomo_node != nil || old?.mihomo_group != nil) ? ("", "") : nil
    }

    // Only discover on an explicit exit check; opening the form must not initiate network probes.
    func discoverPort(defaultPort: Int, excluding gatePort: Int?) async -> Int {
        guard self == .create else { return defaultPort }
        let result = await Task.detached(priority: .userInitiated) {
            RustCoreBridge.detectEnvironment(port: defaultPort)
        }.value
        guard let result, result.proxy_reachable else { return defaultPort }
        return SpaceExitMeasurementModel.editorPort(preferred: result.proxy_port, fallback: defaultPort,
                                                     excluding: gatePort) ?? defaultPort
    }
}
