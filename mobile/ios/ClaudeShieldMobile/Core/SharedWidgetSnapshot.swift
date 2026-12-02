import Foundation
import WidgetKit

/// Lightweight, strictly non-sensitive radar summary shared between the main app and WidgetKit.
/// Contains zero credentials, browsing URLs, or personal identifiers.
public struct SharedWidgetSnapshot: Codable, Sendable, Equatable {
    public let exitIP: String
    public let countryCode: String
    public let grade: String
    public let score: Int?
    public let checkedAt: String
    public let gateMode: String
    public let spaceName: String
    public let lastExitIP: String?
    public let quickReachable: Bool?
    public let lastQuickCheckAt: String?

    public init(
        exitIP: String,
        countryCode: String,
        grade: String,
        score: Int?,
        checkedAt: String,
        gateMode: String,
        spaceName: String = "主力身份",
        lastExitIP: String? = nil,
        quickReachable: Bool? = nil,
        lastQuickCheckAt: String? = nil
    ) {
        self.exitIP = exitIP
        self.countryCode = countryCode
        self.grade = grade
        self.score = score
        self.checkedAt = checkedAt
        self.gateMode = gateMode
        self.spaceName = spaceName
        self.lastExitIP = lastExitIP
        self.quickReachable = quickReachable
        self.lastQuickCheckAt = lastQuickCheckAt
    }

    public var riskLevel: MobileRiskLevel {
        MobileRiskScale.level(grade: grade, score: score)
    }

    public static func observedGateMode(running: Bool, mode: String) -> String {
        running ? mode : "stopped"
    }

    public var gateLabel: String {
        switch gateMode {
        case "open": return "闸门已放行"
        case "frozen_sleep": return "闸门待复核"
        case "tripped_drift": return "已触发熔断"
        case "paused": return "闸门已暂停"
        default: return "闸门未启动"
        }
    }

    public var displayExitIP: String {
        if let last = lastExitIP, !last.isEmpty { return last }
        return exitIP
    }

    public static let placeholder = SharedWidgetSnapshot(
        exitIP: "待检测",
        countryCode: "--",
        grade: "?",
        score: nil,
        checkedAt: "尚未体检",
        gateMode: "stopped",
        spaceName: "主力身份",
        lastExitIP: nil,
        quickReachable: nil,
        lastQuickCheckAt: nil
    )

    public static let unsignedAppGroupNotice =
        "未签名侧载模式未配置 App Group，桌面小组件暂无法跨进程同步实时状态"
}

/// Optional App Group storage with automatic fallback to `Application Support` / `UserDefaults`
/// so unsigned sideloaded IPAs work cleanly without paid Apple Developer entitlements.
public enum SharedWidgetSnapshotStore {
    public static let appGroupIdentifier = "group.com.local.claude.shield.mobile"
    private static let fileName = "widget_snapshot.json"
    private static let defaultsKey = "com.local.claude.shield.mobile.widget_snapshot"

    public static var isAppGroupSharedAvailable: Bool {
        FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroupIdentifier) != nil
    }

    private static func snapshotFileURL() -> URL? {
        if let groupURL = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroupIdentifier) {
            return groupURL.appendingPathComponent(fileName)
        }
        guard let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first else {
            return nil
        }
        let dir = support.appendingPathComponent("ClaudeShieldMobile", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir.appendingPathComponent(fileName)
    }

    public static func save(_ snapshot: SharedWidgetSnapshot, reloadWidgets: Bool = true) {
        guard let data = try? JSONEncoder().encode(snapshot) else { return }
        if let url = snapshotFileURL() {
            try? data.write(to: url, options: [.atomic])
        }
        if let suite = UserDefaults(suiteName: appGroupIdentifier) {
            suite.set(data, forKey: defaultsKey)
        } else {
            UserDefaults.standard.set(data, forKey: defaultsKey)
        }
        if reloadWidgets {
            WidgetCenter.shared.reloadAllTimelines()
        }
    }

    public static func load() -> SharedWidgetSnapshot {
        if let url = snapshotFileURL(),
           let data = try? Data(contentsOf: url),
           let decoded = try? JSONDecoder().decode(SharedWidgetSnapshot.self, from: data) {
            return decoded
        }
        let defaults = UserDefaults(suiteName: appGroupIdentifier) ?? UserDefaults.standard
        if let data = defaults.data(forKey: defaultsKey),
           let decoded = try? JSONDecoder().decode(SharedWidgetSnapshot.self, from: data) {
            return decoded
        }
        return .placeholder
    }
}
