import Foundation

// MARK: - Rust Mobile Core DTOs (1:1 contract mirror of core/src/mobile/*.rs)

public struct MobileErrorEnvelope: Codable, Sendable, Equatable {
    public let ok: Bool
    public let error: String
}

public struct RiskFactorModel: Codable, Sendable, Equatable, Identifiable {
    public let severity: String
    public let title: String
    public let detail: String
    public let penalty: Int

    public var id: String { "\(severity)-\(title)-\(penalty)" }

    public var tone: MobileRiskTone {
        switch severity.lowercased() {
        case "good": return .good
        case "warn": return .warn
        case "critical": return .danger
        default: return .unknown
        }
    }
}

public struct MobileAuditReport: Codable, Sendable, Equatable {
    public let checked_at: String
    public let exit_ip: String
    public let expected_ip: String?
    public let ip_matched: Bool
    public let country_code: String
    public let country: String
    public let region: String
    public let city: String
    public let isp: String
    public let asn: String
    public let ip_type: String
    public let is_residential: Bool
    public let is_hosting: Bool
    public let is_proxy_or_vpn: Bool
    public let is_tor: Bool
    public let region_supported: Bool
    public let ip_timezone: String?
    public let device_timezone: String?
    public let timezone_aligned: Bool
    public let scamalytics_score: UInt64?
    public let ippure_fraud_score: UInt64?
    public let proxycheck_risk: UInt64?
    public let ipquery_risk: UInt64?
    public let combined_fraud_score: UInt64?
    public let dns_ip: String?
    public let dns_geo: String?
    public let dns_leak: Bool
    public let dns_ecs_leak: Bool
    public let dns_verified: Bool
    public let ipv6_leak: Bool
    public let ipv6_exposed_ip: String?
    public let ipv6_status: String
    public let api_latency_ms: UInt64?
    public let purity_score: UInt8
    public let grade: String
    public let verdict: String
    public let risk_headline: String
    public let factors: [RiskFactorModel]
    public let network_only_notice: String

    private enum CodingKeys: String, CodingKey {
        case checked_at, exit_ip, expected_ip, ip_matched, country_code, country, region, city
        case isp, asn, ip_type, is_residential, is_hosting, is_proxy_or_vpn, is_tor
        case region_supported, ip_timezone, device_timezone, timezone_aligned
        case scamalytics_score, ippure_fraud_score, proxycheck_risk, ipquery_risk, combined_fraud_score
        case dns_ip, dns_geo, dns_leak, dns_ecs_leak, dns_verified
        case ipv6_leak, ipv6_exposed_ip, ipv6_status, api_latency_ms
        case purity_score, grade, verdict, risk_headline, factors, network_only_notice
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        checked_at = try c.decode(String.self, forKey: .checked_at)
        exit_ip = try c.decode(String.self, forKey: .exit_ip)
        expected_ip = try c.decodeIfPresent(String.self, forKey: .expected_ip)
        ip_matched = try c.decode(Bool.self, forKey: .ip_matched)
        country_code = try c.decode(String.self, forKey: .country_code)
        country = try c.decode(String.self, forKey: .country)
        region = try c.decode(String.self, forKey: .region)
        city = try c.decode(String.self, forKey: .city)
        isp = try c.decode(String.self, forKey: .isp)
        asn = try c.decode(String.self, forKey: .asn)
        ip_type = try c.decode(String.self, forKey: .ip_type)
        is_residential = try c.decode(Bool.self, forKey: .is_residential)
        is_hosting = try c.decode(Bool.self, forKey: .is_hosting)
        is_proxy_or_vpn = try c.decode(Bool.self, forKey: .is_proxy_or_vpn)
        is_tor = try c.decode(Bool.self, forKey: .is_tor)
        region_supported = try c.decode(Bool.self, forKey: .region_supported)
        ip_timezone = try c.decodeIfPresent(String.self, forKey: .ip_timezone)
        device_timezone = try c.decodeIfPresent(String.self, forKey: .device_timezone)
        timezone_aligned = try c.decode(Bool.self, forKey: .timezone_aligned)
        scamalytics_score = try c.decodeIfPresent(UInt64.self, forKey: .scamalytics_score)
        ippure_fraud_score = try c.decodeIfPresent(UInt64.self, forKey: .ippure_fraud_score)
        proxycheck_risk = try c.decodeIfPresent(UInt64.self, forKey: .proxycheck_risk)
        ipquery_risk = try c.decodeIfPresent(UInt64.self, forKey: .ipquery_risk)
        combined_fraud_score = try c.decodeIfPresent(UInt64.self, forKey: .combined_fraud_score)
        dns_ip = try c.decodeIfPresent(String.self, forKey: .dns_ip)
        dns_geo = try c.decodeIfPresent(String.self, forKey: .dns_geo)
        dns_leak = try c.decode(Bool.self, forKey: .dns_leak)
        dns_ecs_leak = try c.decode(Bool.self, forKey: .dns_ecs_leak)
        dns_verified = try c.decode(Bool.self, forKey: .dns_verified)
        ipv6_leak = try c.decode(Bool.self, forKey: .ipv6_leak)
        ipv6_exposed_ip = try c.decodeIfPresent(String.self, forKey: .ipv6_exposed_ip)
        ipv6_status = try c.decodeIfPresent(String.self, forKey: .ipv6_status) ?? "inconclusive"
        api_latency_ms = try c.decodeIfPresent(UInt64.self, forKey: .api_latency_ms)
        purity_score = try c.decode(UInt8.self, forKey: .purity_score)
        grade = try c.decode(String.self, forKey: .grade)
        verdict = try c.decode(String.self, forKey: .verdict)
        risk_headline = try c.decode(String.self, forKey: .risk_headline)
        factors = try c.decode([RiskFactorModel].self, forKey: .factors)
        network_only_notice = try c.decode(String.self, forKey: .network_only_notice)
    }

    public var riskLevel: MobileRiskLevel {
        MobileRiskScale.level(grade: grade, score: Int(purity_score))
    }

    public var isTimezoneVerifiedAligned: Bool {
        ip_timezone != nil && device_timezone != nil && timezone_aligned
    }
}

public struct MobileQuickGateCheck: Codable, Sendable, Equatable {
    public let ok: Bool
    public let reachable: Bool
    public let exit_ip: String
    public let expected_ip: String?
    public let country_code: String?
    public let region_supported: Bool
    public let ip_matched: Bool
    public let latency_ms: UInt64?
    public let reason: String?
    public let checked_at: String

    private enum CodingKeys: String, CodingKey {
        case ok, reachable, exit_ip, expected_ip, country_code
        case region_supported, ip_matched, latency_ms, reason, checked_at
    }

    public init(
        ok: Bool,
        reachable: Bool,
        exit_ip: String,
        expected_ip: String?,
        country_code: String?,
        region_supported: Bool,
        ip_matched: Bool,
        latency_ms: UInt64?,
        reason: String?,
        checked_at: String
    ) {
        self.ok = ok
        self.reachable = reachable
        self.exit_ip = exit_ip
        self.expected_ip = expected_ip
        self.country_code = country_code
        self.region_supported = region_supported
        self.ip_matched = ip_matched
        self.latency_ms = latency_ms
        self.reason = reason
        self.checked_at = checked_at
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        ok = try c.decode(Bool.self, forKey: .ok)
        reachable = try c.decodeIfPresent(Bool.self, forKey: .reachable) ?? false
        exit_ip = try c.decode(String.self, forKey: .exit_ip)
        expected_ip = try c.decodeIfPresent(String.self, forKey: .expected_ip)
        country_code = try c.decodeIfPresent(String.self, forKey: .country_code)
        region_supported = try c.decode(Bool.self, forKey: .region_supported)
        ip_matched = try c.decode(Bool.self, forKey: .ip_matched)
        latency_ms = try c.decodeIfPresent(UInt64.self, forKey: .latency_ms)
        reason = try c.decodeIfPresent(String.self, forKey: .reason)
        checked_at = try c.decode(String.self, forKey: .checked_at)
    }

    public var isConfirmedBannedRegion: Bool {
        let cc = country_code?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return reachable && !cc.isEmpty && !region_supported
    }
}

public struct GateAuditEntryModel: Codable, Sendable, Equatable, Identifiable {
    public let timestamp: String
    public let host: String
    public let port: UInt16
    public let proto: String
    public let action: String

    public var id: String { "\(timestamp)-\(host)-\(port)-\(action)" }
}

public struct MobileGateStatus: Codable, Sendable, Equatable {
    public let running: Bool
    public let port: UInt16
    public let mode: String
    public let reason: String?
    public let active_space_id: String
    public let upstream_kind: String
    public let generation: UInt64
    public let active_tunnels: Int
    public let total_allowed: UInt64
    public let blocked_telemetry: UInt64
    public let blocked_fail_closed: UInt64
    public let recent_audit: [GateAuditEntryModel]

    public var isOpen: Bool { running && mode == "open" }

    public var displayLabel: String {
        if !running || mode == "stopped" { return "未启动" }
        switch mode {
        case "open": return "已放行 · 0ms 护航"
        case "frozen_sleep": return "已冻结 · 等待复核"
        case "tripped_drift": return "已熔断 · 网络变动"
        case "paused": return "已暂停"
        default: return "待校验"
        }
    }

    public var statusTone: MobileRiskTone {
        if isOpen { return .good }
        if mode == "tripped_drift" { return .danger }
        if running { return .warn }
        return .unknown
    }

    public static let stopped = MobileGateStatus(
        running: false,
        port: 0,
        mode: "stopped",
        reason: nil,
        active_space_id: "",
        upstream_kind: "none",
        generation: 0,
        active_tunnels: 0,
        total_allowed: 0,
        blocked_telemetry: 0,
        blocked_fail_closed: 0,
        recent_audit: []
    )
}

public struct MobileSpaceConfig: Codable, Sendable, Equatable, Identifiable {
    public let id: String
    public let name: String
    public let color: String
    public let expected_ip: String
    public let target_tz: String
    public let country_code: String
    public let container_uuid: String
    public let is_primary: Bool
    public let upstream_kind: String
    public let upstream_host: String?
    public let upstream_port: UInt16?
    public let credential_ref: String?
    public let min_purity_score: UInt8

    public var containerUUID: UUID {
        UUID(uuidString: container_uuid) ?? MobileSpaceConfig.defaultPrimaryUUID
    }

    public static let defaultPrimaryUUID = UUID(uuidString: "6a3e615c-ae61-4c1d-9e3a-5a1d0000a361")!
}

public struct MobileSpaceStoreSnapshot: Codable, Sendable, Equatable {
    public let active_space_id: String
    public let spaces: [MobileSpaceConfig]

    public var activeSpace: MobileSpaceConfig? {
        spaces.first { $0.id == active_space_id } ?? spaces.first
    }
}

public struct MobileSpaceActionOutcome: Codable, Sendable, Equatable {
    public let ok: Bool
    public let message: String
    public let store: MobileSpaceStoreSnapshot
}

public struct MobileSpaceUpsertInput: Codable, Sendable, Equatable {
    public let id: String?
    public let name: String
    public let color: String
    public let expected_ip: String
    public let target_tz: String
    public let country_code: String
    public let upstream_kind: String
    public let upstream_host: String?
    public let upstream_port: UInt16?
    public let credential_ref: String?
    public let min_purity_score: UInt8

    public init(
        id: String? = nil,
        name: String,
        color: String,
        expected_ip: String,
        target_tz: String,
        country_code: String,
        upstream_kind: String = "system_tun_direct",
        upstream_host: String? = nil,
        upstream_port: UInt16? = nil,
        credential_ref: String? = nil,
        min_purity_score: UInt8 = 78
    ) {
        self.id = id
        self.name = name
        self.color = color
        self.expected_ip = expected_ip
        self.target_tz = target_tz
        self.country_code = country_code
        self.upstream_kind = upstream_kind
        self.upstream_host = upstream_host
        self.upstream_port = upstream_port
        self.credential_ref = credential_ref
        self.min_purity_score = min_purity_score
    }
}

public struct PurifyRotateOutcome: Codable, Sendable, Equatable {
    public let ok: Bool
    public let old_uuid: String
    public let new_uuid: String
    public let store: MobileSpaceStoreSnapshot
}

public struct MobileRuleBundle: Codable, Sendable, Equatable {
    public let client_id: String
    public let display_name: String
    public let filename: String
    public let mime_type: String
    public let content: String
    public let install_hint: String
    public let rules_count: Int
}

public struct MobileRuleSummary: Codable, Sendable, Equatable, Identifiable {
    public let client_id: String
    public let display_name: String
    public let filename: String
    public let platforms: [String]

    public var id: String { client_id }
}

public struct ShieldEventModel: Codable, Sendable, Equatable, Identifiable {
    public let ts: Int64
    public let kind: String
    public let profile_id: String
    public let detail: String
    public let count: UInt64

    public var id: String { "\(ts)-\(kind)-\(profile_id)-\(detail)-\(count)" }
}

public struct ShieldEventsWeeklySummaryModel: Codable, Sendable, Equatable {
    public let week_start_ts: Int64
    public let gate_trips: UInt64
    public let leaks_blocked: UInt64
    public let telemetry_blocked: UInt64
    public let purity_changes: UInt64
    public let protections: UInt64
    public let last_week_protections: UInt64
    public let last_node_switch_ts: Int64?
    public let last_node_switch_to: String?
    public let guard_since_ts: Int64?
    public let guarded_days: UInt64

    public static let empty = ShieldEventsWeeklySummaryModel(
        week_start_ts: 0,
        gate_trips: 0,
        leaks_blocked: 0,
        telemetry_blocked: 0,
        purity_changes: 0,
        protections: 0,
        last_week_protections: 0,
        last_node_switch_ts: nil,
        last_node_switch_to: nil,
        guard_since_ts: nil,
        guarded_days: 0
    )
}

public struct SpaceBenchmarkQrModel: Codable, Sendable, Equatable {
    public let version: UInt8
    public let space_name: String
    public let expected_ip: String
    public let target_tz: String
    public let country_code: String
    public let min_purity_score: UInt8
}

public struct DesktopPhoneCheckQrModel: Codable, Sendable, Equatable, Identifiable {
    public let submit_url: String
    public let token: String
    public let is_lan: Bool
    public let host: String
    public let port: UInt16
    public let trusted_origin: Bool
    public let recipient_host: String

    public var id: String { "\(submit_url)#\(token)" }
}

public struct DesktopPhoneCheckSubmitOutcome: Codable, Sendable, Equatable {
    public let ok: Bool
    public let status_code: UInt16
    public let recipient_host: String
    public let trusted_origin: Bool
    public let message: String
}

public enum CoopQrParseResult: Codable, Sendable, Equatable {
    case spaceBenchmark(SpaceBenchmarkQrModel)
    case desktopPhoneCheck(DesktopPhoneCheckQrModel)

    private enum CodingKeys: String, CodingKey {
        case kind
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let kind = try container.decode(String.self, forKey: .kind)
        switch kind {
        case "space_benchmark":
            self = .spaceBenchmark(try SpaceBenchmarkQrModel(from: decoder))
        case "desktop_phone_check":
            self = .desktopPhoneCheck(try DesktopPhoneCheckQrModel(from: decoder))
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .kind,
                in: container,
                debugDescription: "Unsupported Coop QR kind: \(kind)"
            )
        }
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .spaceBenchmark(let payload):
            try container.encode("space_benchmark", forKey: .kind)
            try payload.encode(to: encoder)
        case .desktopPhoneCheck(let payload):
            try container.encode("desktop_phone_check", forKey: .kind)
            try payload.encode(to: encoder)
        }
    }
}

public struct ExportSpaceQrOutcome: Codable, Sendable, Equatable {
    public let ok: Bool
    public let uri: String
    public let payload: SpaceBenchmarkQrModel
}

/// In-memory upstream specification sent to Rust FFI only (never persisted to disk).
public enum MobileUpstreamSpec: Codable, Sendable, Equatable, CustomDebugStringConvertible {
    case systemTunDirect
    case remoteHttpConnect(
        host: String,
        port: UInt16,
        username: String?,
        secret: String?,
        transportProtected: Bool = false
    )
    case remoteSocks5(
        host: String,
        port: UInt16,
        username: String?,
        secret: String?,
        transportProtected: Bool = false
    )

    private enum CodingKeys: String, CodingKey {
        case kind
        case host
        case port
        case username
        case secret = "password"
        case transportProtected = "transport_protected"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let kind = try c.decode(String.self, forKey: .kind)
        switch kind {
        case "system_tun_direct":
            self = .systemTunDirect
        case "remote_http_connect":
            self = .remoteHttpConnect(
                host: try c.decode(String.self, forKey: .host),
                port: try c.decode(UInt16.self, forKey: .port),
                username: try c.decodeIfPresent(String.self, forKey: .username),
                secret: try c.decodeIfPresent(String.self, forKey: .secret),
                transportProtected: try c.decodeIfPresent(Bool.self, forKey: .transportProtected) ?? false
            )
        case "remote_socks5":
            self = .remoteSocks5(
                host: try c.decode(String.self, forKey: .host),
                port: try c.decode(UInt16.self, forKey: .port),
                username: try c.decodeIfPresent(String.self, forKey: .username),
                secret: try c.decodeIfPresent(String.self, forKey: .secret),
                transportProtected: try c.decodeIfPresent(Bool.self, forKey: .transportProtected) ?? false
            )
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .kind,
                in: c,
                debugDescription: "Unknown upstream kind: \(kind)"
            )
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .systemTunDirect:
            try c.encode("system_tun_direct", forKey: .kind)
        case .remoteHttpConnect(let host, let port, let username, let secret, let transportProtected):
            try c.encode("remote_http_connect", forKey: .kind)
            try c.encode(host, forKey: .host)
            try c.encode(port, forKey: .port)
            try c.encodeIfPresent(username, forKey: .username)
            try c.encodeIfPresent(secret, forKey: .secret)
            try c.encode(transportProtected, forKey: .transportProtected)
        case .remoteSocks5(let host, let port, let username, let secret, let transportProtected):
            try c.encode("remote_socks5", forKey: .kind)
            try c.encode(host, forKey: .host)
            try c.encode(port, forKey: .port)
            try c.encodeIfPresent(username, forKey: .username)
            try c.encodeIfPresent(secret, forKey: .secret)
            try c.encode(transportProtected, forKey: .transportProtected)
        }
    }

    public var debugDescription: String {
        switch self {
        case .systemTunDirect:
            return "MobileUpstreamSpec.systemTunDirect"
        case .remoteHttpConnect(let host, let port, let username, let secret, let transportProtected):
            let u = username == nil ? "<none>" : "***"
            let s = secret == nil ? "<none>" : "***"
            return "MobileUpstreamSpec.remoteHttpConnect(host: \(host), port: \(port), username: \(u), secret: \(s), transportProtected: \(transportProtected))"
        case .remoteSocks5(let host, let port, let username, let secret, let transportProtected):
            let u = username == nil ? "<none>" : "***"
            let s = secret == nil ? "<none>" : "***"
            return "MobileUpstreamSpec.remoteSocks5(host: \(host), port: \(port), username: \(u), secret: \(s), transportProtected: \(transportProtected))"
        }
    }
}
