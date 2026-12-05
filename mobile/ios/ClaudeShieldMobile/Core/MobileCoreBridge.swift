import Foundation

public enum MobileCoreBridgeError: LocalizedError, Equatable {
    case initializationFailed
    case emptyResponse
    case coreReturnedError(String)
    case decodingFailed(String)

    public var errorDescription: String? {
        switch self {
        case .initializationFailed:
            return "移动端核心初始化失败，请确认应用私有存储目录可写。"
        case .emptyResponse:
            return "移动端核心未返回有效数据。"
        case .coreReturnedError(let message):
            return message
        case .decodingFailed(let detail):
            return "解析核心返回数据失败：\(detail)"
        }
    }
}

/// Thread-safe Sendable bridge wrapping all 23 `claude_shield_mobile_*` C ABI functions.
/// Every returned C string is freed deterministically via `claude_shield_mobile_free_string`.
public final class MobileCoreBridge: @unchecked Sendable {
    public static let shared = MobileCoreBridge()

    private let controlQueue = DispatchQueue(label: "com.local.claude.shield.mobile.control", qos: .userInteractive)
    private let probeQueue = DispatchQueue(
        label: "com.local.claude.shield.mobile.probe",
        qos: .userInitiated,
        attributes: .concurrent
    )
    private let initLock = NSLock()
    private var initializedDir: String?

    public init() {}

    public static func defaultDataDirectory() -> URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        let dir = base.appendingPathComponent("ClaudeShieldMobile", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    @discardableResult
    public func ensureInitialized(dataDir: URL = MobileCoreBridge.defaultDataDirectory()) -> Bool {
        initLock.lock()
        defer { initLock.unlock() }
        let path = dataDir.path
        if initializedDir == path {
            return true
        }
        try? FileManager.default.createDirectory(at: dataDir, withIntermediateDirectories: true)
        let ok = path.withCString { ptr in
            claude_shield_mobile_init(ptr)
        }
        if ok {
            initializedDir = path
        }
        return ok
    }

    public func coreVersion() -> String {
        takeCString(claude_shield_mobile_version()) ?? "5.1.0"
    }

    // MARK: - 0ms Local Proxy Gate

    public func startGate(spaceId: String, upstream: MobileUpstreamSpec = .systemTunDirect) async throws -> MobileGateStatus {
        let upJSON = try encodeUpstreamJSON(upstream)
        return try await runOnQueue(controlQueue) {
            let raw = self.withOptionalCStrings(spaceId, upJSON) { sp, up in
                self.takeCString(claude_shield_mobile_gate_start(sp, up))
            }
            return try self.decodeJSON(MobileGateStatus.self, raw: raw)
        }
    }

    public func gateStatus() -> MobileGateStatus {
        let raw = takeCString(claude_shield_mobile_gate_status_json())
        return (try? decodeJSON(MobileGateStatus.self, raw: raw)) ?? .stopped
    }

    /// Synchronous 0ms gate mode transition (used by `NWPathMonitor` for immediate TCP RST cut).
    @discardableResult
    public func setGateModeSync(_ mode: String, reason: String?) -> MobileGateStatus? {
        let raw = withOptionalCStrings(mode, reason) { m, r in
            takeCString(claude_shield_mobile_gate_set_mode_json(m, r))
        }
        return try? decodeJSON(MobileGateStatus.self, raw: raw)
    }

    public func setGateMode(_ mode: String, reason: String? = nil) async throws -> MobileGateStatus {
        try await runOnQueue(controlQueue) {
            let raw = self.withOptionalCStrings(mode, reason) { m, r in
                self.takeCString(claude_shield_mobile_gate_set_mode_json(m, r))
            }
            return try self.decodeJSON(MobileGateStatus.self, raw: raw)
        }
    }

    public func openGateVerified(
        spaceId: String,
        expectedGeneration: UInt64,
        reason: String? = nil
    ) async throws -> MobileGateStatus {
        try await runOnQueue(controlQueue) {
            let raw = self.withOptionalCStrings(spaceId, reason) { sp, r in
                self.takeCString(
                    claude_shield_mobile_gate_open_verified_json(sp, expectedGeneration, r)
                )
            }
            return try self.decodeJSON(MobileGateStatus.self, raw: raw)
        }
    }

    public func rebindGate(spaceId: String, upstream: MobileUpstreamSpec) async throws -> MobileGateStatus {
        let upJSON = try encodeUpstreamJSON(upstream)
        return try await runOnQueue(controlQueue) {
            let raw = self.withOptionalCStrings(spaceId, upJSON) { sp, up in
                self.takeCString(claude_shield_mobile_gate_rebind_json(sp, up))
            }
            return try self.decodeJSON(MobileGateStatus.self, raw: raw)
        }
    }

    @discardableResult
    public func stopGate() -> Bool {
        claude_shield_mobile_gate_stop()
    }

    // MARK: - Network Purity Audit & Quick Pre-Launch Check

    public func runAudit(
        expectedIP: String?,
        deviceTimezone: String = TimeZone.current.identifier,
        upstream: MobileUpstreamSpec = .systemTunDirect
    ) async throws -> MobileAuditReport {
        _ = ensureInitialized()
        let upJSON = try encodeUpstreamJSON(upstream)
        return try await runOnQueue(probeQueue) {
            let raw = self.withThreeOptionalCStrings(expectedIP, deviceTimezone, upJSON) { exp, tz, up in
                self.takeCString(claude_shield_mobile_audit_json(exp, tz, up))
            }
            return try self.decodeJSON(MobileAuditReport.self, raw: raw)
        }
    }

    public func quickGateCheck(
        expectedIP: String?,
        upstream: MobileUpstreamSpec = .systemTunDirect
    ) async throws -> MobileQuickGateCheck {
        _ = ensureInitialized()
        let upJSON = try encodeUpstreamJSON(upstream)
        return try await runOnQueue(probeQueue) {
            let raw = self.withOptionalCStrings(expectedIP, upJSON) { exp, up in
                self.takeCString(claude_shield_mobile_quick_gate_check_json(exp, up))
            }
            return try self.decodeJSON(MobileQuickGateCheck.self, raw: raw)
        }
    }

    // MARK: - 5-Client Anti-Leak Rules

    public func listRuleClients() async throws -> [MobileRuleSummary] {
        try await runOnQueue(controlQueue) {
            let raw = self.takeCString(claude_shield_mobile_rules_list_json())
            return try self.decodeJSON([MobileRuleSummary].self, raw: raw)
        }
    }

    public func generateRules(
        clientId: String,
        proxyGroup: String,
        blockTelemetry: Bool,
        blockIPv6: Bool,
        blockQuic: Bool
    ) async throws -> MobileRuleBundle {
        try await runOnQueue(controlQueue) {
            let raw = self.withOptionalCStrings(clientId, proxyGroup) { cid, grp in
                self.takeCString(
                    claude_shield_mobile_rules_generate_json(cid, grp, blockTelemetry, blockIPv6, blockQuic)
                )
            }
            return try self.decodeJSON(MobileRuleBundle.self, raw: raw)
        }
    }

    /// Complete one-tap Clash profile wrapping the user's own airport subscription (Rust truth).
    public func generateClashProfile(
        subscriptionURL: String,
        blockTelemetry: Bool,
        blockIPv6: Bool,
        blockQuic: Bool
    ) async throws -> MobileRuleBundle {
        try await runOnQueue(controlQueue) {
            let raw = subscriptionURL.withCString { url in
                self.takeCString(
                    claude_shield_mobile_clash_profile_json(url, blockTelemetry, blockIPv6, blockQuic)
                )
            }
            return try self.decodeJSON(MobileRuleBundle.self, raw: raw)
        }
    }

    // MARK: - Multi-Identity Spaces & Space Purify

    public func listSpaces() async throws -> MobileSpaceStoreSnapshot {
        guard ensureInitialized() else { throw MobileCoreBridgeError.initializationFailed }
        return try await runOnQueue(controlQueue) {
            let raw = self.takeCString(claude_shield_mobile_spaces_json())
            return try self.decodeJSON(MobileSpaceStoreSnapshot.self, raw: raw)
        }
    }

    public func upsertSpace(_ input: MobileSpaceUpsertInput) async throws -> MobileSpaceActionOutcome {
        guard ensureInitialized() else { throw MobileCoreBridgeError.initializationFailed }
        let payloadData = try JSONEncoder().encode(input)
        guard let payloadStr = String(data: payloadData, encoding: .utf8) else {
            throw MobileCoreBridgeError.decodingFailed("编码空间参数失败")
        }
        return try await runOnQueue(controlQueue) {
            let raw = payloadStr.withCString { ptr in
                self.takeCString(claude_shield_mobile_space_upsert_json(ptr))
            }
            return try self.decodeJSON(MobileSpaceActionOutcome.self, raw: raw)
        }
    }

    public func switchSpace(spaceId: String) async throws -> MobileSpaceActionOutcome {
        guard ensureInitialized() else { throw MobileCoreBridgeError.initializationFailed }
        return try await runOnQueue(controlQueue) {
            let raw = spaceId.withCString { ptr in
                self.takeCString(claude_shield_mobile_space_switch_json(ptr))
            }
            return try self.decodeJSON(MobileSpaceActionOutcome.self, raw: raw)
        }
    }

    public func purifyRotateSpace(spaceId: String) async throws -> PurifyRotateOutcome {
        guard ensureInitialized() else { throw MobileCoreBridgeError.initializationFailed }
        return try await runOnQueue(controlQueue) {
            let raw = spaceId.withCString { ptr in
                self.takeCString(claude_shield_mobile_space_purify_rotate_json(ptr))
            }
            return try self.decodeJSON(PurifyRotateOutcome.self, raw: raw)
        }
    }

    public func deleteSpace(spaceId: String) async throws -> MobileSpaceActionOutcome {
        guard ensureInitialized() else { throw MobileCoreBridgeError.initializationFailed }
        return try await runOnQueue(controlQueue) {
            let raw = spaceId.withCString { ptr in
                self.takeCString(claude_shield_mobile_space_delete_json(ptr))
            }
            return try self.decodeJSON(MobileSpaceActionOutcome.self, raw: raw)
        }
    }

    // MARK: - Shield Events & Desktop Co-op QR

    public func loadEvents(sinceTimestamp: Int64 = 0) async throws -> [ShieldEventModel] {
        guard ensureInitialized() else { throw MobileCoreBridgeError.initializationFailed }
        return try await runOnQueue(controlQueue) {
            let raw = self.takeCString(claude_shield_mobile_events_json(sinceTimestamp))
            return try self.decodeJSON([ShieldEventModel].self, raw: raw)
        }
    }

    public func loadEventsSummary() async throws -> ShieldEventsWeeklySummaryModel {
        guard ensureInitialized() else { throw MobileCoreBridgeError.initializationFailed }
        return try await runOnQueue(controlQueue) {
            let raw = self.takeCString(claude_shield_mobile_events_summary_json())
            return try self.decodeJSON(ShieldEventsWeeklySummaryModel.self, raw: raw)
        }
    }

    public func parseCoopQR(_ qrText: String) async throws -> CoopQrParseResult {
        try await runOnQueue(controlQueue) {
            let raw = qrText.withCString { ptr in
                self.takeCString(claude_shield_mobile_coop_parse_qr_json(ptr))
            }
            return try self.decodeJSON(CoopQrParseResult.self, raw: raw)
        }
    }

    public func exportSpaceQR(spaceId: String) async throws -> ExportSpaceQrOutcome {
        guard ensureInitialized() else { throw MobileCoreBridgeError.initializationFailed }
        return try await runOnQueue(controlQueue) {
            let raw = spaceId.withCString { ptr in
                self.takeCString(claude_shield_mobile_coop_export_space_qr_json(ptr))
            }
            return try self.decodeJSON(ExportSpaceQrOutcome.self, raw: raw)
        }
    }

    public func coopSubmitPhoneCheck(
        qrUrl: String,
        reportJson: String,
        languagesCsv: String,
        allowUntrusted: Bool
    ) async throws -> DesktopPhoneCheckSubmitOutcome {
        try await runOnQueue(probeQueue) {
            let raw = self.withThreeOptionalCStrings(qrUrl, reportJson, languagesCsv) { u, rep, langs in
                self.takeCString(
                    claude_shield_mobile_coop_submit_phone_check_json(u, rep, langs, allowUntrusted)
                )
            }
            return try self.decodeJSON(DesktopPhoneCheckSubmitOutcome.self, raw: raw)
        }
    }

    // MARK: - Helpers

    private func takeCString(_ ptr: UnsafeMutablePointer<CChar>?) -> String? {
        guard let ptr else { return nil }
        defer { claude_shield_mobile_free_string(ptr) }
        return String(cString: ptr)
    }

    private func encodeUpstreamJSON(_ spec: MobileUpstreamSpec) throws -> String? {
        if case .systemTunDirect = spec {
            return nil
        }
        let data = try JSONEncoder().encode(spec)
        return String(data: data, encoding: .utf8)
    }

    private func decodeJSON<T: Decodable>(_ type: T.Type, raw: String?) throws -> T {
        guard let raw, !raw.isEmpty, let data = raw.data(using: .utf8) else {
            throw MobileCoreBridgeError.emptyResponse
        }
        if let err = try? JSONDecoder().decode(MobileErrorEnvelope.self, from: data), !err.ok {
            throw MobileCoreBridgeError.coreReturnedError(err.error)
        }
        do {
            return try JSONDecoder().decode(T.self, from: data)
        } catch {
            throw MobileCoreBridgeError.decodingFailed(error.localizedDescription)
        }
    }

    private func runOnQueue<T: Sendable>(
        _ queue: DispatchQueue,
        work: @escaping @Sendable () throws -> T
    ) async throws -> T {
        try await withCheckedThrowingContinuation { continuation in
            queue.async {
                do {
                    continuation.resume(returning: try work())
                } catch {
                    continuation.resume(throwing: error)
                }
            }
        }
    }

    private func withOptionalCStrings<R>(
        _ a: String?,
        _ b: String?,
        body: (UnsafePointer<CChar>?, UnsafePointer<CChar>?) -> R
    ) -> R {
        func runWithB(_ aPtr: UnsafePointer<CChar>?) -> R {
            if let b, !b.isEmpty {
                return b.withCString { bPtr in body(aPtr, bPtr) }
            }
            return body(aPtr, nil)
        }
        if let a, !a.isEmpty {
            return a.withCString { aPtr in runWithB(aPtr) }
        }
        return runWithB(nil)
    }

    private func withThreeOptionalCStrings<R>(
        _ a: String?,
        _ b: String?,
        _ c: String?,
        body: (UnsafePointer<CChar>?, UnsafePointer<CChar>?, UnsafePointer<CChar>?) -> R
    ) -> R {
        withOptionalCStrings(a, b) { aPtr, bPtr in
            if let c, !c.isEmpty {
                return c.withCString { cPtr in body(aPtr, bPtr, cPtr) }
            }
            return body(aPtr, bPtr, nil)
        }
    }
}
