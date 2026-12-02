import XCTest
@testable import ClaudeShieldMobile

/// Test-only in-memory Keychain vault (moved out of production `KeychainVault.swift`).
final class InMemoryKeychainVault: KeychainVaultProtocol, @unchecked Sendable {
    private let lock = NSLock()
    private var storage: [String: UpstreamCredential] = [:]

    init() {}

    func save(_ credential: UpstreamCredential, forAlias alias: String) throws {
        let clean = alias.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !clean.isEmpty else { throw KeychainVaultError.invalidAlias }
        lock.lock()
        defer { lock.unlock() }
        storage[clean] = credential
    }

    func load(forAlias alias: String) throws -> UpstreamCredential? {
        let clean = alias.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !clean.isEmpty else { return nil }
        lock.lock()
        defer { lock.unlock() }
        return storage[clean]
    }

    func delete(forAlias alias: String) throws {
        let clean = alias.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !clean.isEmpty else { return }
        lock.lock()
        defer { lock.unlock() }
        storage.removeValue(forKey: clean)
    }
}

final class MobileCoreContractTests: XCTestCase {
    func testRiskScaleThresholdsMatchRustCoreExactly() {
        XCTAssertEqual(MobileRiskScale.gradeSMin, 90)
        XCTAssertEqual(MobileRiskScale.gradeAMin, 78)
        XCTAssertEqual(MobileRiskScale.gradeBMin, 60)
        XCTAssertEqual(MobileRiskScale.gradeCMin, 40)

        let samples: [(Int, String, MobileRiskTone)] = [
            (100, "S", .good),
            (90, "S", .good),
            (89, "A", .good),
            (78, "A", .good),
            (77, "B", .warn),
            (60, "B", .warn),
            (59, "C", .danger),
            (40, "C", .danger),
            (39, "F", .danger),
            (0, "F", .danger),
        ]
        for (score, expectedGrade, expectedTone) in samples {
            let level = MobileRiskScale.level(for: score)
            XCTAssertEqual(level.grade, expectedGrade, "Score \(score) grade mismatch")
            XCTAssertEqual(level.tone, expectedTone, "Score \(score) tone mismatch")
        }

        let unknown = MobileRiskScale.unknownLevel
        XCTAssertEqual(unknown.grade, "?")
        XCTAssertEqual(unknown.tone, .unknown)
        XCTAssertEqual(MobileRiskScale.level(grade: "?", score: 0).grade, "?")
    }

    func testDecodeRustMobileAuditReportFixtureWithHonestIPv6Status() throws {
        let json = """
        {
          "checked_at": "2026-12-02 10:00:00",
          "exit_ip": "45.77.12.34",
          "expected_ip": "45.77.12.34",
          "ip_matched": true,
          "country_code": "US",
          "country": "United States",
          "region": "California",
          "city": "Los Angeles",
          "isp": "NTT",
          "asn": "AS2914",
          "ip_type": "原生静态 ISP",
          "is_residential": true,
          "is_hosting": false,
          "is_proxy_or_vpn": false,
          "is_tor": false,
          "region_supported": true,
          "ip_timezone": "America/Los_Angeles",
          "device_timezone": "Asia/Shanghai",
          "timezone_aligned": false,
          "scamalytics_score": 5,
          "ippure_fraud_score": 10,
          "proxycheck_risk": 0,
          "ipquery_risk": 0,
          "combined_fraud_score": 5,
          "dns_ip": "1.1.1.1",
          "dns_geo": "United States - Cloudflare",
          "dns_leak": false,
          "dns_ecs_leak": false,
          "dns_verified": true,
          "ipv6_leak": false,
          "ipv6_exposed_ip": null,
          "ipv6_status": "inconclusive",
          "api_latency_ms": 142,
          "purity_score": 90,
          "grade": "S",
          "verdict": "极低风险 · 环境几乎无懈可击",
          "risk_headline": "网络环境干净",
          "factors": [
            {
              "severity": "warn",
              "title": "系统时区与出口不一致",
              "detail": "本机 Asia/Shanghai 与出口 America/Los_Angeles 不同",
              "penalty": -10
            }
          ],
          "network_only_notice": "仅检测网络层（出口 IP、归属地、DNS/IPv6 泄露与时区对齐），不涉及支付卡、手机号或账号行为。"
        }
        """
        let report = try JSONDecoder().decode(MobileAuditReport.self, from: Data(json.utf8))
        XCTAssertEqual(report.exit_ip, "45.77.12.34")
        XCTAssertEqual(report.purity_score, 90)
        XCTAssertEqual(report.grade, "S")
        XCTAssertEqual(report.ipv6_status, "inconclusive")
        XCTAssertFalse(report.isTimezoneVerifiedAligned)
        XCTAssertEqual(report.factors.count, 1)
        XCTAssertEqual(report.factors[0].penalty, -10)
    }

    func testDecodeRustQuickGateCheckReachableVsBannedRegion() throws {
        let unreachableJSON = """
        {
          "ok": false,
          "reachable": false,
          "exit_ip": "无法连通",
          "expected_ip": null,
          "country_code": null,
          "region_supported": false,
          "ip_matched": false,
          "latency_ms": null,
          "reason": "无法连通 Claude 边缘节点，已按安全优先阻止放行",
          "checked_at": "10:12:00"
        }
        """
        let unreachable = try JSONDecoder().decode(MobileQuickGateCheck.self, from: Data(unreachableJSON.utf8))
        XCTAssertFalse(unreachable.ok)
        XCTAssertFalse(unreachable.reachable)
        XCTAssertFalse(unreachable.isConfirmedBannedRegion)

        let bannedJSON = """
        {
          "ok": false,
          "reachable": true,
          "exit_ip": "203.0.113.9",
          "expected_ip": null,
          "country_code": "HK",
          "region_supported": false,
          "ip_matched": true,
          "latency_ms": 88,
          "reason": "当前出口地区 HK 不在 Claude 合规范围内，已拒绝放行",
          "checked_at": "10:12:05"
        }
        """
        let banned = try JSONDecoder().decode(MobileQuickGateCheck.self, from: Data(bannedJSON.utf8))
        XCTAssertFalse(banned.ok)
        XCTAssertTrue(banned.reachable)
        XCTAssertTrue(banned.isConfirmedBannedRegion)
    }

    func testDecodeRustGateStatusGenerationSpacesRulesAndCoopFixtures() throws {
        let gateJSON = """
        {
          "running": true,
          "port": 51234,
          "mode": "frozen_sleep",
          "reason": "mobile_unverified",
          "active_space_id": "primary",
          "upstream_kind": "system_tun_direct",
          "generation": 7,
          "active_tunnels": 0,
          "total_allowed": 12,
          "blocked_telemetry": 3,
          "blocked_fail_closed": 1,
          "recent_audit": [
            {
              "timestamp": "10:00:01",
              "host": "statsig.anthropic.com",
              "port": 443,
              "proto": "CONNECT",
              "action": "blocked_telemetry"
            }
          ]
        }
        """
        let gate = try JSONDecoder().decode(MobileGateStatus.self, from: Data(gateJSON.utf8))
        XCTAssertTrue(gate.running)
        XCTAssertFalse(gate.isOpen)
        XCTAssertEqual(gate.port, 51234)
        XCTAssertEqual(gate.generation, 7)
        XCTAssertEqual(gate.recent_audit.count, 1)

        let spacesJSON = """
        {
          "active_space_id": "primary",
          "spaces": [
            {
              "id": "primary",
              "name": "主力身份",
              "color": "jade",
              "expected_ip": "45.77.12.34",
              "target_tz": "America/Los_Angeles",
              "country_code": "US",
              "container_uuid": "6a3e615c-ae61-4c1d-9e3a-5a1d0000a361",
              "is_primary": true,
              "upstream_kind": "remote_socks5",
              "upstream_host": "us.proxy.example",
              "upstream_port": 1080,
              "credential_ref": "keychain:primary",
              "min_purity_score": 78
            }
          ]
        }
        """
        let snapshot = try JSONDecoder().decode(MobileSpaceStoreSnapshot.self, from: Data(spacesJSON.utf8))
        XCTAssertEqual(snapshot.activeSpace?.id, "primary")
        XCTAssertEqual(snapshot.activeSpace?.upstream_port, 1080)

        let failedOutcomeJSON = """
        {
          "ok": false,
          "message": "代理端口无效，保存失败",
          "store": \(spacesJSON)
        }
        """
        let failedOutcome = try JSONDecoder().decode(MobileSpaceActionOutcome.self, from: Data(failedOutcomeJSON.utf8))
        XCTAssertFalse(failedOutcome.ok)
        XCTAssertEqual(failedOutcome.message, "代理端口无效，保存失败")
        XCTAssertEqual(failedOutcome.store.active_space_id, "primary")

        let coopSpaceJSON = """
        {
          "kind": "space_benchmark",
          "version": 1,
          "space_name": "主力 · 洛杉矶",
          "expected_ip": "45.77.12.34",
          "target_tz": "America/Los_Angeles",
          "country_code": "US",
          "min_purity_score": 78
        }
        """
        let coopSpace = try JSONDecoder().decode(CoopQrParseResult.self, from: Data(coopSpaceJSON.utf8))
        if case .spaceBenchmark(let payload) = coopSpace {
            XCTAssertEqual(payload.expected_ip, "45.77.12.34")
        } else {
            XCTFail("Expected spaceBenchmark")
        }

        let coopLanJSON = """
        {
          "kind": "desktop_phone_check",
          "submit_url": "http://192.168.1.42:54321/c/0123456789abcdef0123456789abcdef",
          "token": "0123456789abcdef0123456789abcdef",
          "is_lan": true,
          "host": "192.168.1.42",
          "port": 54321,
          "trusted_origin": true,
          "recipient_host": "192.168.1.42:54321"
        }
        """
        let coopLan = try JSONDecoder().decode(CoopQrParseResult.self, from: Data(coopLanJSON.utf8))
        if case .desktopPhoneCheck(let target) = coopLan {
            XCTAssertTrue(target.is_lan)
            XCTAssertTrue(target.trusted_origin)
            XCTAssertEqual(target.recipient_host, "192.168.1.42:54321")
            XCTAssertEqual(target.port, 54321)
        } else {
            XCTFail("Expected desktopPhoneCheck")
        }

        let coopUntrustedJSON = """
        {
          "kind": "desktop_phone_check",
          "submit_url": "https://evil.example.com/c/0123456789abcdef0123456789abcdef",
          "token": "0123456789abcdef0123456789abcdef",
          "is_lan": false,
          "host": "evil.example.com",
          "port": 443,
          "trusted_origin": false,
          "recipient_host": "evil.example.com"
        }
        """
        let coopUntrusted = try JSONDecoder().decode(CoopQrParseResult.self, from: Data(coopUntrustedJSON.utf8))
        if case .desktopPhoneCheck(let target) = coopUntrusted {
            XCTAssertFalse(target.is_lan)
            XCTAssertFalse(target.trusted_origin)
            XCTAssertEqual(target.recipient_host, "evil.example.com")
        } else {
            XCTFail("Expected untrusted desktopPhoneCheck")
        }
    }

    func testUpstreamSpecEncodesTransportProtectedAndRedactsDebug() throws {
        let spec = MobileUpstreamSpec.remoteSocks5(
            host: "jp.proxy.example",
            port: 1080,
            username: "alice",
            secret: "topsecret",
            transportProtected: true
        )
        XCTAssertFalse(spec.debugDescription.contains("alice"))
        XCTAssertFalse(spec.debugDescription.contains("topsecret"))
        XCTAssertTrue(spec.debugDescription.contains("***"))

        let data = try JSONEncoder().encode(spec)
        let json = try XCTUnwrap(String(data: data, encoding: .utf8))
        XCTAssertTrue(json.contains("\"kind\":\"remote_socks5\""))
        XCTAssertTrue(json.contains("\"host\":\"jp.proxy.example\""))
        XCTAssertTrue(json.contains("\"port\":1080"))
        XCTAssertTrue(json.contains("\"transport_protected\":true"))
        let decoded = try JSONDecoder().decode(MobileUpstreamSpec.self, from: data)
        XCTAssertEqual(decoded, spec)

        let unprotected = MobileUpstreamSpec.remoteHttpConnect(
            host: "us.proxy.example",
            port: 8080,
            username: "bob",
            secret: "pw",
            transportProtected: false
        )
        let uData = try JSONEncoder().encode(unprotected)
        let uJSON = try XCTUnwrap(String(data: uData, encoding: .utf8))
        XCTAssertTrue(uJSON.contains("\"transport_protected\":false"))
    }

    @MainActor
    func testFullAuditAdmissionEnforcesSystemVPNAndMinPurityScore() throws {
        let reportJSON = """
        {
          "checked_at": "2026-12-02 10:00:00",
          "exit_ip": "45.77.12.34",
          "expected_ip": null,
          "ip_matched": true,
          "country_code": "US",
          "country": "United States",
          "region": "California",
          "city": "Los Angeles",
          "isp": "NTT",
          "asn": "AS2914",
          "ip_type": "原生静态 ISP",
          "is_residential": true,
          "is_hosting": false,
          "is_proxy_or_vpn": false,
          "is_tor": false,
          "region_supported": true,
          "ip_timezone": "America/Los_Angeles",
          "device_timezone": "America/Los_Angeles",
          "timezone_aligned": true,
          "scamalytics_score": 15,
          "ippure_fraud_score": 15,
          "proxycheck_risk": 10,
          "ipquery_risk": 10,
          "combined_fraud_score": 14,
          "dns_ip": "1.1.1.1",
          "dns_geo": "United States",
          "dns_leak": false,
          "dns_ecs_leak": false,
          "dns_verified": true,
          "ipv6_leak": false,
          "ipv6_exposed_ip": null,
          "ipv6_status": "unreachable",
          "api_latency_ms": 120,
          "purity_score": 74,
          "grade": "B",
          "verdict": "中等风险",
          "risk_headline": "一般",
          "factors": [],
          "network_only_notice": "仅检测网络层"
        }
        """
        let report = try JSONDecoder().decode(MobileAuditReport.self, from: Data(reportJSON.utf8))
        let space = MobileSpaceConfig(
            id: "primary",
            name: "主力",
            color: "jade",
            expected_ip: "",
            target_tz: "America/Los_Angeles",
            country_code: "US",
            container_uuid: MobileSpaceConfig.defaultPrimaryUUID.uuidString,
            is_primary: true,
            upstream_kind: "system_tun_direct",
            upstream_host: nil,
            upstream_port: nil,
            credential_ref: nil,
            min_purity_score: 78
        )

        // #003: system_tun_direct without active VPN MUST be denied even when expected_ip is empty.
        let noVPN = ShieldMobileViewModel.evaluateFullAuditAdmission(
            report: report,
            space: space,
            hasActiveVPN: false
        )
        XCTAssertFalse(noVPN.allowed)
        XCTAssertEqual(noVPN.freezeReason, "system_vpn_inactive")

        // #022: purity_score (74) < min_purity_score (78) MUST keep gate frozen.
        let belowMin = ShieldMobileViewModel.evaluateFullAuditAdmission(
            report: report,
            space: space,
            hasActiveVPN: true
        )
        XCTAssertFalse(belowMin.allowed)
        XCTAssertEqual(belowMin.freezeReason, "purity_below_threshold")

        // Lower threshold (70) with active VPN -> allowed.
        let relaxedSpace = MobileSpaceConfig(
            id: "primary",
            name: "主力",
            color: "jade",
            expected_ip: "",
            target_tz: "America/Los_Angeles",
            country_code: "US",
            container_uuid: MobileSpaceConfig.defaultPrimaryUUID.uuidString,
            is_primary: true,
            upstream_kind: "system_tun_direct",
            upstream_host: nil,
            upstream_port: nil,
            credential_ref: nil,
            min_purity_score: 70
        )
        let allowed = ShieldMobileViewModel.evaluateFullAuditAdmission(
            report: report,
            space: relaxedSpace,
            hasActiveVPN: true
        )
        XCTAssertTrue(allowed.allowed)
        XCTAssertNil(allowed.freezeReason)

        // #022: hasQualifyingFullAudit requires matching space, matching exit IP, active VPN, and min_purity_score.
        XCTAssertTrue(
            ShieldMobileViewModel.hasQualifyingFullAudit(
                report: report,
                auditedSpaceId: "primary",
                space: relaxedSpace,
                currentExitIP: "45.77.12.34",
                hasActiveVPN: true
            )
        )
        XCTAssertFalse(
            ShieldMobileViewModel.hasQualifyingFullAudit(
                report: report,
                auditedSpaceId: "other-space",
                space: relaxedSpace,
                currentExitIP: "45.77.12.34",
                hasActiveVPN: true
            )
        )
        XCTAssertFalse(
            ShieldMobileViewModel.hasQualifyingFullAudit(
                report: report,
                auditedSpaceId: "primary",
                space: relaxedSpace,
                currentExitIP: "198.51.100.77",
                hasActiveVPN: true
            )
        )
        XCTAssertFalse(
            ShieldMobileViewModel.hasQualifyingFullAudit(
                report: report,
                auditedSpaceId: "primary",
                space: space,
                currentExitIP: "45.77.12.34",
                hasActiveVPN: true
            )
        )
        XCTAssertFalse(
            ShieldMobileViewModel.hasQualifyingFullAudit(
                report: nil,
                auditedSpaceId: "primary",
                space: relaxedSpace,
                currentExitIP: "45.77.12.34",
                hasActiveVPN: true
            )
        )
    }

    func testObservedGateModeReportsStoppedWhenGateNotRunning() {
        XCTAssertEqual(SharedWidgetSnapshot.observedGateMode(running: false, mode: "open"), "stopped")
        XCTAssertEqual(SharedWidgetSnapshot.observedGateMode(running: false, mode: "stopped"), "stopped")
        XCTAssertEqual(SharedWidgetSnapshot.observedGateMode(running: true, mode: "open"), "open")
        XCTAssertEqual(SharedWidgetSnapshot.observedGateMode(running: true, mode: "tripped_drift"), "tripped_drift")
    }

    func testInMemoryKeychainVaultLifecycle() throws {
        let vault = InMemoryKeychainVault()
        let cred = UpstreamCredential(username: "u1", secret: "p1")
        XCTAssertNil(try vault.load(forAlias: "space-jp"))
        XCTAssertFalse(cred.debugDescription.contains("p1"))

        try vault.save(cred, forAlias: "space-jp")
        XCTAssertEqual(try vault.load(forAlias: "space-jp"), cred)

        try vault.delete(forAlias: "space-jp")
        XCTAssertNil(try vault.load(forAlias: "space-jp"))

        XCTAssertThrowsError(try vault.save(cred, forAlias: "   "))
    }

    func testWidgetSnapshotSerializationContainsNoSecretsAndPreservesQuickCheckFields() throws {
        let snap = SharedWidgetSnapshot(
            exitIP: "45.77.12.34",
            countryCode: "US",
            grade: "S",
            score: 94,
            checkedAt: "10:15:00",
            gateMode: "open",
            spaceName: "主力身份",
            lastExitIP: "45.77.12.99",
            quickReachable: true,
            lastQuickCheckAt: "10:20:00"
        )
        let data = try JSONEncoder().encode(snap)
        let raw = try XCTUnwrap(String(data: data, encoding: .utf8))
        XCTAssertFalse(raw.contains("password"))
        XCTAssertFalse(raw.contains("secret"))
        let decoded = try JSONDecoder().decode(SharedWidgetSnapshot.self, from: data)
        XCTAssertEqual(decoded, snap)
        XCTAssertEqual(decoded.riskLevel.grade, "S")
        XCTAssertEqual(decoded.gateLabel, "闸门已放行")
        XCTAssertEqual(decoded.displayExitIP, "45.77.12.99")
        XCTAssertEqual(decoded.quickReachable, true)
        XCTAssertEqual(decoded.lastQuickCheckAt, "10:20:00")
    }

    func testLocalRuleHandoffLoopbackAndFilenameSanitization() async throws {
        XCTAssertEqual(
            LocalRuleHandoffServer.sanitizeFilename("claude-shield-shadowrocket.sgmodule"),
            "claude-shield-shadowrocket.sgmodule"
        )
        XCTAssertEqual(LocalRuleHandoffServer.sanitizeFilename("../evil.yaml"), "claude-shield-rules.txt")
        XCTAssertEqual(LocalRuleHandoffServer.sanitizeFilename("bad name.yaml"), "claude-shield-rules.txt")

        let sample = "#!name=Claude Shield\nDOMAIN-SUFFIX,claude.ai,Claude\n"
        let published = try XCTUnwrap(
            LocalRuleHandoffServer.shared.publish(
                filename: "claude-shield-shadowrocket.sgmodule",
                mimeType: "text/plain; charset=utf-8",
                content: sample,
                ttlSeconds: 30
            )
        )
        defer { LocalRuleHandoffServer.shared.stopActive() }

        XCTAssertTrue(published.hasPrefix("http://127.0.0.1:"))
        XCTAssertTrue(published.hasSuffix("/claude-shield-shadowrocket.sgmodule"))

        let validURL = try XCTUnwrap(URL(string: published))
        let (data, resp) = try await URLSession.shared.data(from: validURL)
        let http = try XCTUnwrap(resp as? HTTPURLResponse)
        XCTAssertEqual(http.statusCode, 200)
        XCTAssertEqual(String(data: data, encoding: .utf8), sample)

        let wrongTokenURL = try XCTUnwrap(URL(string: published.replacingOccurrences(of: "/r/", with: "/r/wrong")))
        let (_, badResp) = try await URLSession.shared.data(from: wrongTokenURL)
        let badHttp = try XCTUnwrap(badResp as? HTTPURLResponse)
        XCTAssertEqual(badHttp.statusCode, 404)
    }

    func testLocalIOSProxyDeepLinksCoverAllSupportedClients() {
        let localURL = "http://127.0.0.1:49152/r/abcdef01/claude-shield.sgmodule"
        XCTAssertTrue(
            LocalIOSProxyDetector.buildDeepLinkURL(appId: "shadowrocket", localHttpURL: localURL)?
                .absoluteString.hasPrefix("shadowrocket://install?module=") == true
        )
        XCTAssertTrue(
            LocalIOSProxyDetector.buildDeepLinkURL(appId: "surge", localHttpURL: localURL)?
                .absoluteString.hasPrefix("surge:///install-module?url=") == true
        )
        XCTAssertTrue(
            LocalIOSProxyDetector.buildDeepLinkURL(appId: "loon", localHttpURL: localURL)?
                .absoluteString.hasPrefix("loon://import?plugin=") == true
        )
        XCTAssertTrue(
            LocalIOSProxyDetector.buildDeepLinkURL(appId: "stash", localHttpURL: localURL)?
                .absoluteString.hasPrefix("stash://install-override?url=") == true
        )
        XCTAssertTrue(
            LocalIOSProxyDetector.buildDeepLinkURL(appId: "singbox", localHttpURL: localURL)?
                .absoluteString.hasPrefix("sing-box://import-remote-profile?url=") == true
        )
        XCTAssertTrue(
            LocalIOSProxyDetector.buildDeepLinkURL(appId: "clash", localHttpURL: localURL)?
                .absoluteString.hasPrefix("clash://install-config?url=") == true
        )
    }

    func testGuardianRankAndSerialPoWAndWardrobePersistence() throws {
        XCTAssertEqual(MobileGuardianRank.all.count, 9)
        let r0 = MobileGuardianRank.resolve(guardedDays: 0, protections: 0, telemetryBlocked: 0, totalEvents: 0)
        XCTAssertEqual(r0.rank.level, 1)
        XCTAssertEqual(r0.rank.title, "秉烛巡夜")

        let r9 = MobileGuardianRank.resolve(guardedDays: 200, protections: 10, telemetryBlocked: 400, totalEvents: 20)
        XCTAssertEqual(r9.rank.level, 9)
        XCTAssertEqual(r9.rank.title, "海晏河清")

        XCTAssertEqual(MobileGuardianSerialStore.formatSerial(7), "NO.0007")
        XCTAssertEqual(MobileGuardianSerialStore.formatSerial(0), "NO.····")

        let hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        let nonce = MobileGuardianSerialStore.solvePoW(deviceHash: hash)
        let powHex = MobileGuardianSerialStore.sha256Hex("\(hash):\(nonce)")
        XCTAssertTrue(powHex.hasPrefix("0000"))

        let tmpDir = FileManager.default.temporaryDirectory.appendingPathComponent("cs-wardrobe-test-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: tmpDir) }
        let store = MobileGuardianSerialStore(baseDir: tmpDir)
        XCTAssertNil(store.loadEquippedLevel())
        store.saveEquippedLevel(4)
        XCTAssertEqual(store.loadEquippedLevel(), 4)
        store.saveEquippedLevel(nil)
        XCTAssertNil(store.loadEquippedLevel())
    }
}
