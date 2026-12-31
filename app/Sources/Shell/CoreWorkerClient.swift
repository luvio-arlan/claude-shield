import Foundation
import Darwin

// MARK: - Single-Process In-Process Rust FFI Engine Client (Zero Subprocess / Zero-Copy JSON Decode)

enum TelemetryFetchOutcome: Sendable {
    case snapshot(TelemetrySnapshot)
    case superseded
    case unavailable
}

final class CoreWorkerClient: @unchecked Sendable {
    static let shared = CoreWorkerClient()

    private init() {}

    /// Per-thread `JSONDecoder` so concurrent FFI replies never share mutable decode state,
    /// while hot ticks avoid reallocating lookup tables on every call.
    private static let decoderKey = "com.local.claude.shield.jsonDecoder"

    static func decoder() -> JSONDecoder {
        let dict = Thread.current.threadDictionary
        if let existing = dict[decoderKey] as? JSONDecoder { return existing }
        let created = JSONDecoder()
        dict[decoderKey] = created
        return created
    }

    static func decode<T: Decodable>(_ type: T.Type, from data: Data) -> T? {
        try? decoder().decode(type, from: data)
    }

    private func decodeFFI<T: Decodable>(_ rawPtr: UnsafeMutablePointer<CChar>?, as type: T.Type) -> T? {
        guard let ptr = rawPtr else { return nil }
        defer { claude_shield_free_string(ptr) }
        let len = strlen(ptr)
        guard len > 0 else { return nil }
        let data = Data(bytesNoCopy: ptr, count: len, deallocator: .none)
        return Self.decode(type, from: data)
    }

    private struct SupersededProbeReply: Decodable {
        let superseded: Bool?
    }

    func fetchTelemetryOutcome(mode: TelemetryProbeMode, resetPool: Bool = false, skipApi: Bool = false) -> TelemetryFetchOutcome {
        guard let ptr = claude_shield_telemetry_json(mode == .light, resetPool, skipApi) else {
            return .unavailable
        }
        defer { claude_shield_free_string(ptr) }
        let len = strlen(ptr)
        guard len > 0 else { return .unavailable }
        let data = Data(bytesNoCopy: ptr, count: len, deallocator: .none)
        if let snap = Self.decode(TelemetrySnapshot.self, from: data) {
            return .snapshot(snap)
        }
        if let marker = Self.decode(SupersededProbeReply.self, from: data), marker.superseded == true {
            return .superseded
        }
        return .unavailable
    }

    func fetchTelemetry(mode: TelemetryProbeMode, resetPool: Bool = false, skipApi: Bool = false) -> TelemetrySnapshot? {
        if case .snapshot(let snap) = fetchTelemetryOutcome(mode: mode, resetPool: resetPool, skipApi: skipApi) {
            return snap
        }
        return nil
    }

    func fetchDefenses() -> LocalDefenseModel? {
        decodeFFI(claude_shield_defenses_json(), as: LocalDefenseModel.self)
    }

    func fetchGate(resetPool: Bool = false) -> GateResultModel? {
        decodeFFI(claude_shield_gate_json(resetPool), as: GateResultModel.self)
    }

    func fetchPurity() -> PurityReport? {
        decodeFFI(claude_shield_purity_json(), as: PurityReport.self)
    }

    func runPatrol(notify: Bool, autoKill: Bool) -> PatrolReportModel? {
        decodeFFI(claude_shield_patrol_json(notify, autoKill), as: PatrolReportModel.self)
    }

    func detectEnvironment(port: Int?) -> DetectResultModel? {
        // -1 discovers ports; only an explicit zero requests the system tunnel.
        if let port, !(0...65535).contains(port) { return nil }
        guard let portArg = Int32(exactly: port ?? -1) else { return nil }
        return decodeFFI(claude_shield_detect_json(portArg), as: DetectResultModel.self)
    }

    func hideOriginalApp() -> [String]? {
        decodeFFI(claude_shield_hide_original_json(), as: [String].self)
    }

    func launchDesktop(verifiedIP: String, profileID: String, proxyPort: UInt16) -> LaunchDesktopOutcomeModel? {
        guard isSafeCStr(verifiedIP), isSafeCStr(profileID) else { return nil }
        return verifiedIP.withCString { ip in
            profileID.withCString { id in
                decodeFFI(claude_shield_launch_desktop_json(ip, id, proxyPort), as: LaunchDesktopOutcomeModel.self)
            }
        }
    }

    func killClaude(includeCLI: Bool) -> KillOutcomeModel? {
        decodeFFI(claude_shield_kill_claude_json(includeCLI), as: KillOutcomeModel.self)
    }

    func killPIDs(_ pids: [String]) -> Int {
        guard !pids.isEmpty else { return 0 }
        let csv = pids.joined(separator: ",")
        struct KillCount: Decodable { let killed: Int }
        let res = csv.withCString { cStr in
            decodeFFI(claude_shield_kill_pids_json(cStr), as: KillCount.self)
        }
        return res?.killed ?? 0
    }

    struct UsageGuardResult: Decodable { let ok: Bool?; let killed: Int?; let strict: Bool? }

    /// 用法守则 actions: `set_strict` (`1`/`0`), `alert` (finding kind), `block` (CSV PIDs).
    func usageGuard(_ action: String, _ arg: String = "") -> UsageGuardResult? {
        action.withCString { a in
            arg.withCString { b in decodeFFI(claude_shield_usage_guard_json(a, b), as: UsageGuardResult.self) }
        }
    }

    /// Drop superseded telemetry when a replacement is queued. Gate checks run independently.
    func preemptProbes() {
        claude_shield_preempt_probes()
    }

    /// Blocking: next status the gate daemon pushes (mode change / upstream health / heartbeat).
    /// `nil` = push channel lost. Call ONLY from `GateWatchPump`'s dedicated thread.
    func nextGatePush() -> ProxyGateStatusModel? {
        decodeFFI(claude_shield_gate_watch_next_json(), as: ProxyGateStatusModel.self)
    }

    func fetchGateDaemonStatus() -> ProxyGateStatusModel? {
        decodeFFI(claude_shield_gate_daemon_status_json(), as: ProxyGateStatusModel.self)
    }

    /// One FFI crossing for gate + firewall + Aegis + identities (replaces four separate reads).
    func fetchProtectionStatus() -> ProtectionStatusBatchModel? {
        decodeFFI(claude_shield_protection_status_json(), as: ProtectionStatusBatchModel.self)
    }

    private func isSafeCStr(_ s: String?) -> Bool {
        guard let s else { return true }
        return !s.utf8.contains(0)
    }

    func controlGateDaemon(action: String, reason: String?) -> ProxyGateStatusModel? {
        guard isSafeCStr(action), isSafeCStr(reason) else { return nil }
        return action.withCString { actPtr in
            if let reason = reason, !reason.isEmpty {
                return reason.withCString { rsnPtr in
                    decodeFFI(claude_shield_gate_daemon_control_json(actPtr, rsnPtr), as: ProxyGateStatusModel.self)
                }
            }
            return decodeFFI(claude_shield_gate_daemon_control_json(actPtr, nil), as: ProxyGateStatusModel.self)
        }
    }

    func fetchPfStatus() -> PfGuardStatusModel? {
        decodeFFI(claude_shield_pf_status_json(), as: PfGuardStatusModel.self)
    }

    func fetchAegisStatus() -> AegisStatusModel? {
        decodeFFI(claude_shield_aegis_status_json(), as: AegisStatusModel.self)
    }

    func openAegis(url: String?) -> AegisLaunchOutcomeModel? {
        guard isSafeCStr(url) else { return nil }
        if let url, !url.isEmpty {
            return url.withCString { ptr in
                decodeFFI(claude_shield_aegis_open_json(ptr), as: AegisLaunchOutcomeModel.self)
            }
        }
        return decodeFFI(claude_shield_aegis_open_json(nil), as: AegisLaunchOutcomeModel.self)
    }

    func handleOAuthURL(_ url: String) -> AegisLaunchOutcomeModel? {
        guard isSafeCStr(url) else { return nil }
        return url.withCString { ptr in
            decodeFFI(claude_shield_aegis_handle_oauth_json(ptr), as: AegisLaunchOutcomeModel.self)
        }
    }

    func setOAuthTakeover(_ enabled: Bool) -> AegisStatusModel? {
        decodeFFI(claude_shield_aegis_set_oauth_json(enabled), as: AegisStatusModel.self)
    }

    func ensureProtection(appBundlePath: String?) -> ProtectionReportModel? {
        guard isSafeCStr(appBundlePath) else { return nil }
        if let path = appBundlePath, !path.isEmpty {
            return path.withCString { ptr in
                decodeFFI(claude_shield_ensure_protection_json(ptr), as: ProtectionReportModel.self)
            }
        }
        return decodeFFI(claude_shield_ensure_protection_json(nil), as: ProtectionReportModel.self)
    }

    func fetchProfiles() -> ProfileStoreModel? {
        decodeFFI(claude_shield_profiles_json(), as: ProfileStoreModel.self)
    }

    /// `binding`: nil keeps the identity's node binding, ("", "") clears it, (group, node) binds.
    func upsertProfile(
        id: String?,
        name: String,
        color: String,
        expectedIP: String,
        proxyPort: Int,
        targetTZ: String,
        binding: (group: String, node: String)? = nil
    ) -> ProfileActionOutcomeModel? {
        guard let port = UInt16(exactly: proxyPort),
              isSafeCStr(id), isSafeCStr(name), isSafeCStr(color), isSafeCStr(expectedIP),
              isSafeCStr(targetTZ), isSafeCStr(binding?.group), isSafeCStr(binding?.node) else { return nil }
        func withOpt<R>(_ v: String?, _ body: (UnsafePointer<CChar>?) -> R) -> R {
            guard let v else { return body(nil) }
            return v.withCString { body($0) }
        }
        return withOpt(id.flatMap { $0.isEmpty ? nil : $0 }) { idPtr in
            name.withCString { namePtr in
                color.withCString { colorPtr in
                    expectedIP.withCString { ipPtr in
                        targetTZ.withCString { tzPtr in
                            withOpt(binding?.group) { gPtr in
                                withOpt(binding?.node) { nPtr in
                                    decodeFFI(
                                        claude_shield_profile_upsert_json(idPtr, namePtr, colorPtr, ipPtr, port, tzPtr, gPtr, nPtr),
                                        as: ProfileActionOutcomeModel.self
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    func deleteProfile(id: String) -> ProfileActionOutcomeModel? {
        guard isSafeCStr(id) else { return nil }
        return id.withCString { ptr in
            decodeFFI(claude_shield_profile_delete_json(ptr), as: ProfileActionOutcomeModel.self)
        }
    }

    /// 身份空间 actions (blocking — call off the main thread). See `core/src/space_exit.rs::dispatch`.
    private func space(_ action: String, _ args: [String?]) -> UnsafeMutablePointer<CChar>? {
        guard isSafeCStr(action), args.allSatisfy({ isSafeCStr($0) }) else { return nil }
        func with(_ i: Int, _ body: (UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>?) -> UnsafeMutablePointer<CChar>? {
            guard i < args.count, let v = args[i] else { return body(nil) }
            return v.withCString { body($0) }
        }
        return action.withCString { act in
            with(0) { a in with(1) { b in with(2) { c in with(3) { d in claude_shield_space_json(act, a, b, c, d) } } } }
        }
    }

    func beginSpaceSwitch(id: String) -> SpaceSwitchOutcomeModel? { decodeFFI(space("begin", [id]), as: SpaceSwitchOutcomeModel.self) }
    func verifySpaceSwitch() -> SpaceSwitchOutcomeModel? { decodeFFI(space("verify", []), as: SpaceSwitchOutcomeModel.self) }
    func rollbackSpaceSwitch() -> SpaceSwitchOutcomeModel? { decodeFFI(space("rollback", []), as: SpaceSwitchOutcomeModel.self) }
    func spaceSwitchInflight() -> SpaceSwitchInflightModel? { decodeFFI(space("inflight", []), as: SpaceSwitchInflightModel.self) }
    func spaceVerifiedTimes() -> [String: Int64]? { decodeFFI(space("verified", []), as: [String: Int64].self) }

    func measureSpaceExit(port: Int, group: String?, node: String?, editingID: String?) -> SpaceExitMeasurementModel? {
        guard (0...65535).contains(port) else { return nil }
        return decodeFFI(space("measure", [String(port), group, node, editingID]), as: SpaceExitMeasurementModel.self)
    }

    func adoptCurrentExit(profileID: String, exit: String, port: Int) -> ProfileActionOutcomeModel? {
        decodeFFI(space("adopt_current", [profileID, exit, String(port)]), as: ProfileActionOutcomeModel.self)
    }

    func fetchEvents(since ts: Int64) -> [ShieldEventModel]? {
        decodeFFI(claude_shield_events_json(ts), as: [ShieldEventModel].self)
    }

    func fetchWeeklyEventSummary() -> ShieldEventsWeeklySummaryModel? {
        decodeFFI(claude_shield_events_weekly_summary_json(), as: ShieldEventsWeeklySummaryModel.self)
    }

    func startPhoneCheck() -> PhoneCheckSessionModel? {
        decodeFFI(claude_shield_phone_check_start_json(), as: PhoneCheckSessionModel.self)
    }

    func phoneCheckStatus() -> PhoneCheckSessionModel? {
        decodeFFI(claude_shield_phone_check_status_json(), as: PhoneCheckSessionModel.self)
    }

    func stopPhoneCheck() {
        claude_shield_phone_check_stop()
    }

    /// Whether a local mihomo controller (Unix socket or loopback TCP) answers right now.
    func mihomoAvailable() -> Bool {
        claude_shield_mihomo_available()
    }

    func mihomoSelections() -> [String: String]? {
        decodeFFI(claude_shield_mihomo_selections_json(), as: [String: String].self)
    }

    func mihomoRequest(method: String, path: String, body: String?) -> MihomoResponseModel? {
        guard isSafeCStr(method), isSafeCStr(path), isSafeCStr(body) else { return nil }
        return method.withCString { m in path.withCString { p in
            if let body { return body.withCString { b in decodeFFI(claude_shield_mihomo_request_json(m, p, b), as: MihomoResponseModel.self) } }
            return decodeFFI(claude_shield_mihomo_request_json(m, p, nil), as: MihomoResponseModel.self)
        } }
    }

    func planNodeSwitch(_ inputJSON: String) -> NodeSwitchPlanModel? {
        guard isSafeCStr(inputJSON) else { return nil }
        return inputJSON.withCString { decodeFFI(claude_shield_node_switch_plan_json($0), as: NodeSwitchPlanModel.self) }
    }

    func runNodeSwitch(profile: IdentityProfileModel, group: String, from: String, to: String, country: String) -> NodeSwitchOutcomeModel? {
        struct Request: Encodable {
            let profile: IdentityProfileModel
            let group, from, to, country: String
        }
        let request = Request(profile: profile, group: group, from: from, to: to, country: country)
        guard let data = try? JSONEncoder().encode(request) else { return nil }
        return String(decoding: data, as: UTF8.self).withCString {
            decodeFFI(claude_shield_node_switch_run_json($0), as: NodeSwitchOutcomeModel.self)
        }
    }

    func reconnectBoundNode(_ profile: IdentityProfileModel) -> NodeSwitchOutcomeModel? {
        guard let data = try? JSONEncoder().encode(profile) else { return nil }
        return String(decoding: data, as: UTF8.self).withCString {
            decodeFFI(claude_shield_reconnect_bound_json($0), as: NodeSwitchOutcomeModel.self)
        }
    }

    func restoreNodeSwitch() -> NodeSwitchOutcomeModel? {
        decodeFFI(claude_shield_node_switch_restore_json(), as: NodeSwitchOutcomeModel.self)
    }

    func nodeSwitchInflight() -> NodeSwitchInflightModel? {
        decodeFFI(claude_shield_node_switch_inflight_json(), as: NodeSwitchInflightModel.self)
    }

    @discardableResult
    func recordNodeReputation(node: String, exitIP: String, country: String, score: Int) -> Bool {
        guard isSafeCStr(node), isSafeCStr(exitIP), isSafeCStr(country) else { return false }
        return node.withCString { n in exitIP.withCString { i in country.withCString { c in
            claude_shield_node_reputation_record(n, i, c, UInt8(clamping: score))
        } } }
    }

    private func purify(_ action: String, _ args: [String?]) -> UnsafeMutablePointer<CChar>? {
        guard isSafeCStr(action), args.allSatisfy({ isSafeCStr($0) }) else { return nil }
        func with(_ i: Int, _ body: (UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>?) -> UnsafeMutablePointer<CChar>? {
            guard i < args.count, let v = args[i], !v.isEmpty else { return body(nil) }
            return v.withCString { body($0) }
        }
        return action.withCString { act in
            with(0) { a in with(1) { b in with(2) { c in claude_shield_purify_json(act, a, b, c) } } }
        }
    }

    func scanSpacePurify(profileID: String?) -> PurifyScanReportModel? {
        decodeFFI(purify("scan", [profileID]), as: PurifyScanReportModel.self)
    }

    func executeSpacePurify(
        reviewed: PurifyScanReportModel,
        preserveCLIAssets: Bool,
        preserveAegisBookmarks: Bool
    ) -> PurifyExecutionReportModel? {
        let scope = ["profile_id": reviewed.profile_id, "profile_name": reviewed.profile_name,
                     "store_uuid": reviewed.store_uuid, "expected_ip": reviewed.expected_ip]
        guard let data = try? JSONSerialization.data(withJSONObject: scope),
              let json = String(data: data, encoding: .utf8) else { return nil }
        return decodeFFI(
            purify("exec_reviewed", [json, preserveCLIAssets ? "1" : "0", preserveAegisBookmarks ? "1" : "0"]),
            as: PurifyExecutionReportModel.self
        )
    }

    func shutdown() {
        claude_shield_shutdown()
    }
}
