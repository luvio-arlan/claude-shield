import Foundation
import Darwin

// MARK: - Aegis ⇄ Rust Core Bridge (in-process FFI, zero subprocess)
//
// Every network/identity decision lives in the Rust core (`core/src/spaces/aegis.rs`). These DTOs are
// strict SUBSETS of the Rust structs (Codable ignores extra keys) and garden-guard verifies that
// every field below exists on the Rust side.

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
}

/// Exact match with Rust `AegisRuntime`.
struct AegisRuntimeModel: Codable, Sendable {
    let ok: Bool
    let configured: Bool
    let gate_enabled: Bool
    let proxy_port: Int
    let expected_ip: String
    let identity: AegisIdentityModel
    let fast_verified: Bool
    let fast_loc: String?
    let fast_colo: String?
    let proxy_mode: String?
    let message: String
}

/// Subset of Rust `GateJson` (exit verification: proxy + TUN + Claude edge vs whitelist).
struct AegisExitCheckModel: Codable, Sendable, Equatable {
    let ok: Bool
    let error: String?
    let expected_ip: String
    let proxy_ip: String
    let tun_ip: String?
    let claude_loc: String?
    let claude_colo: String?
    let elapsed_ms: Int
}

/// Subset of Rust `ProxyGateStatus` (the 0ms fail-closed gate).
struct AegisGateStateModel: Codable, Sendable {
    let running: Bool
    let mode: String
    let reason: String?
    let gate_port: Int
    let upstream_port: Int
    let cooldown_remaining_secs: UInt32?

    let core_version: String?
    let upstream_failing: Bool?

    var compatible: Bool { core_version == AppReleaseConfig.currentVersion }
    var isOpen: Bool { running && compatible && upstream_failing != true && mode == "open" }
    /// Automatic cuts that a passed exit verification may lift (never a manual `paused`).
    var isAutoCut: Bool { running && (mode == "frozen_sleep" || mode == "tripped_drift") }
}

/// Subset of Rust `IdentityProfile` / `ProfileStoreSnapshot`.
struct AegisProfileSummaryModel: Codable, Sendable, Identifiable, Equatable {
    let id: String
    let name: String
    let color: String
    let expected_ip: String
    let proxy_port: Int
    let target_tz: String
    let store_uuid: String
    let is_primary: Bool
}

struct AegisProfileStoreModel: Codable, Sendable, Equatable {
    let active_profile_id: String
    let profiles: [AegisProfileSummaryModel]
}

enum AegisCore {
    private static func decode<T: Decodable>(_ raw: UnsafeMutablePointer<CChar>?, as type: T.Type) -> T? {
        guard let ptr = raw else { return nil }
        defer { claude_shield_free_string(ptr) }
        let len = strlen(ptr)
        guard len > 0 else { return nil }
        let data = Data(bytesNoCopy: ptr, count: len, deallocator: .none)
        return try? JSONDecoder().decode(type, from: data)
    }

    /// Blocking (may start the gate daemon): call off the main thread.
    static func runtime() -> AegisRuntimeModel? {
        decode(claude_shield_aegis_runtime_json(), as: AegisRuntimeModel.self)
    }

    /// Blocking network probe (~0.3–1.5s): call off the main thread.
    static func verifyExit(resetPool: Bool = false) -> AegisExitCheckModel? {
        decode(claude_shield_gate_json(resetPool), as: AegisExitCheckModel.self)
    }

    static func gateState() -> AegisGateStateModel? {
        decode(claude_shield_gate_daemon_status_json(), as: AegisGateStateModel.self)
    }

    @discardableResult
    static func controlGate(_ action: String, reason: String? = nil) -> AegisGateStateModel? {
        action.withCString { actPtr in
            if let reason, !reason.isEmpty {
                return reason.withCString { rsnPtr in
                    decode(claude_shield_gate_daemon_control_json(actPtr, rsnPtr), as: AegisGateStateModel.self)
                }
            }
            return decode(claude_shield_gate_daemon_control_json(actPtr, nil), as: AegisGateStateModel.self)
        }
    }

    static func drainInbox(for identity: AegisIdentityModel) -> [URL] {
        let raw = identity.profile_id.withCString { profile in
            identity.store_uuid.withCString { store in
                decode(claude_shield_aegis_drain_profile_inbox_json(profile, store), as: [String].self) ?? []
            }
        }
        return raw.compactMap { URL(string: $0) }
    }

    static func profiles() -> AegisProfileStoreModel? {
        decode(claude_shield_profiles_json(), as: AegisProfileStoreModel.self)
    }

    private struct ProxyModeSnapshot: Decodable {
        let proxy_mode: String?
    }

    /// Lightweight read of the user's mihomo routing mode (`global` / `rule` / `direct` / `script`).
    static func proxyMode() -> String? {
        decode(claude_shield_aegis_status_json(), as: ProxyModeSnapshot.self)?.proxy_mode
    }

    static func markRunning(_ running: Bool) {
        _ = claude_shield_aegis_mark_running(running)
    }

    static func webkitPurgeQueue(ackUUID: String?) -> [String] {
        "webkit_queue".withCString { act in
            if let ack = ackUUID, !ack.isEmpty {
                return ack.withCString {
                    decode(claude_shield_purify_json(act, $0, nil, nil), as: [String].self) ?? []
                }
            }
            return decode(claude_shield_purify_json(act, nil, nil, nil), as: [String].self) ?? []
        }
    }

    static var inboxDirectory: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".config/claude-guard/aegis/inbox", isDirectory: true)
    }

    static var shieldAppURL: URL? {
        let candidates = [
            URL(fileURLWithPath: "/Applications/Claude Shield.app"),
            FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Applications/Claude Shield.app")
        ]
        return candidates.first { FileManager.default.fileExists(atPath: $0.path) }
    }
}
