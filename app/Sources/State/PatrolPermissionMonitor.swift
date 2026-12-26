import Cocoa
import Foundation
import os
import UserNotifications

enum PatrolBackgroundState: Equatable, Sendable {
    case checking
    case ready
    case backgroundDisallowed
    case scheduleNotLoaded
}

enum PatrolNotificationState: Equatable, Sendable {
    case checking
    case authorized
    case notDetermined
    case denied
}

enum BtmDisposition: Equatable, Sendable {
    case allowed
    case disallowed
    case notFound
}

struct PatrolPermissionStatus: Equatable, Sendable {
    let background: PatrolBackgroundState
    let notifications: PatrolNotificationState
    let lastPatrolSummary: String?

    static let checking = PatrolPermissionStatus(
        background: .checking,
        notifications: .checking,
        lastPatrolSummary: nil
    )

    var isFullyVerified: Bool {
        background == .ready && notifications == .authorized
    }

    var needsAttention: Bool {
        background == .backgroundDisallowed
            || background == .scheduleNotLoaded
            || notifications == .notDetermined
            || notifications == .denied
    }

    var badgeText: String {
        switch background {
        case .backgroundDisallowed: return "后台权限未开"
        case .scheduleNotLoaded: return "调度未生效"
        case .checking: return "检查权限中"
        case .ready:
            switch notifications {
            case .authorized: return "已生效"
            case .notDetermined: return "待授权通知"
            case .denied: return "通知已关闭"
            case .checking: return "检查权限中"
            }
        }
    }

    var badgeTone: ShieldTone {
        if isFullyVerified { return .good }
        if needsAttention { return .warn }
        return .neutral
    }

    var calloutDetail: String? {
        switch background {
        case .backgroundDisallowed:
            return "系统已禁止后台定时巡检：请在「系统设置 → 通用 → 登录项与扩展」中允许「claude-shield-core」在后台运行"
        case .scheduleNotLoaded:
            return "每日 09:30 定时调度尚未加载到系统后台，点击一键重新注册即可生效"
        case .checking:
            return nil
        case .ready:
            switch notifications {
            case .notDetermined:
                return "后台 09:30 定时调度已就绪，但尚未授权系统通知；授权后巡检发现异常才会弹窗提醒"
            case .denied:
                return "后台 09:30 定时调度已就绪，但系统通知权限已关闭；请在「系统设置 → 通知 → Claude Shield」中开启提醒"
            case .authorized, .checking:
                return nil
            }
        }
    }
}

struct PendingPatrolNotification: Codable, Sendable {
    let unix_ts: Int64
    let title: String
    let body: String
    let sound: String?
}

final class ShieldNotificationDelegate: NSObject, UNUserNotificationCenterDelegate {
    static let shared = ShieldNotificationDelegate()

    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        completionHandler([.banner, .sound, .list])
    }
}

enum PatrolPermissionMonitor {
    static let patrolLabel = "com.local.claude.shield.patrol"
    private static let patrolPlistName = "\(patrolLabel).plist"

    private static var hasAppBundle: Bool {
        Bundle.main.bundleURL.pathExtension == "app"
    }

    private static var nativeNotifyMarkerURL: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".config/claude-guard/native_notify_ready")
    }

    static var pendingPatrolNotifyURL: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".config/claude-guard/pending_patrol_notify.json")
    }

    static func installNotificationDelegateIfSupported() {
        guard hasAppBundle else { return }
        UNUserNotificationCenter.current().delegate = ShieldNotificationDelegate.shared
    }

    nonisolated static func deliverPendingPatrolNotificationIfAny(now: Date = Date()) -> Bool {
        let url = pendingPatrolNotifyURL
        guard FileManager.default.fileExists(atPath: url.path) else { return false }
        let claimed = url.deletingLastPathComponent().appendingPathComponent(".pending_patrol_notify.\(UUID().uuidString).tmp")
        do {
            try FileManager.default.moveItem(at: url, to: claimed)
        } catch {
            return false
        }
        defer { try? FileManager.default.removeItem(at: claimed) }
        guard let data = try? Data(contentsOf: claimed),
              let item = try? JSONDecoder().decode(PendingPatrolNotification.self, from: data) else {
            return false
        }
        let age = abs(now.timeIntervalSince1970 - Double(item.unix_ts))
        guard age <= 900 else { return false }
        postNotification(title: item.title, body: item.body, sound: item.sound)
        return true
    }

    static func inspect() async -> PatrolPermissionStatus {
        let notifState = await fetchNotificationState()
        syncNativeNotifyMarker(authorized: notifState == .authorized)
        // Run blocking launchctl/sfltool subprocesses on GCD utility queue (never Swift's cooperative pool).
        let bgAndSummary = await withCheckedContinuation { (cont: CheckedContinuation<(PatrolBackgroundState, String?), Never>) in
            DispatchQueue.global(qos: .utility).async {
                cont.resume(returning: (inspectBackgroundState(), loadLastPatrolSummary()))
            }
        }
        return PatrolPermissionStatus(
            background: bgAndSummary.0,
            notifications: notifState,
            lastPatrolSummary: bgAndSummary.1
        )
    }

    static func requestNotificationAuthorization() async -> PatrolNotificationState {
        guard hasAppBundle else { return .denied }
        _ = await withCheckedContinuation { (cont: CheckedContinuation<Bool, Never>) in
            UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound]) { granted, _ in
                cont.resume(returning: granted)
            }
        }
        let fresh = await fetchNotificationState()
        syncNativeNotifyMarker(authorized: fresh == .authorized)
        return fresh
    }

    static func fetchNotificationState() async -> PatrolNotificationState {
        guard hasAppBundle else { return .notDetermined }
        return await withCheckedContinuation { cont in
            UNUserNotificationCenter.current().getNotificationSettings { settings in
                switch settings.authorizationStatus {
                case .authorized, .provisional:
                    cont.resume(returning: .authorized)
                case .denied:
                    cont.resume(returning: .denied)
                case .notDetermined:
                    cont.resume(returning: .notDetermined)
                @unknown default:
                    cont.resume(returning: .notDetermined)
                }
            }
        }
    }

    private static func syncNativeNotifyMarker(authorized: Bool) {
        let url = nativeNotifyMarkerURL
        let dir = url.deletingLastPathComponent()
        guard FileManager.default.fileExists(atPath: dir.path) else { return }
        let desired = authorized ? "1\n" : "0\n"
        if let existing = try? String(contentsOf: url, encoding: .utf8), existing == desired {
            return
        }
        try? desired.write(to: url, atomically: true, encoding: .utf8)
    }

    nonisolated static func postNotification(title: String, body: String, sound: String? = "Sosumi") {
        Task.detached(priority: .utility) {
            if hasAppBundle {
                let state = await fetchNotificationState()
                if state == .authorized {
                    let content = UNMutableNotificationContent()
                    content.title = title
                    content.body = body
                    if sound != nil {
                        content.sound = .default
                    }
                    let req = UNNotificationRequest(
                        identifier: "shield-\(UUID().uuidString)",
                        content: content,
                        trigger: nil
                    )
                    let delivered = await withCheckedContinuation { (cont: CheckedContinuation<Bool, Never>) in
                        UNUserNotificationCenter.current().add(req) { err in
                            cont.resume(returning: err == nil)
                        }
                    }
                    if delivered { return }
                }
            }
            DispatchQueue.global(qos: .utility).async {
                postViaOsascript(title: title, body: body, sound: sound)
            }
        }
    }

    nonisolated private static func postViaOsascript(title: String, body: String, sound: String?) {
        let script: String
        var args = ["-e"]
        if let sound, !sound.isEmpty {
            script = "on run argv\ndisplay notification (item 1 of argv) with title (item 2 of argv) sound name (item 3 of argv)\nend run"
            args.append(contentsOf: [script, "--", body, title, sound])
        } else {
            script = "on run argv\ndisplay notification (item 1 of argv) with title (item 2 of argv)\nend run"
            args.append(contentsOf: [script, "--", body, title])
        }
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
        proc.arguments = args
        proc.standardOutput = FileHandle.nullDevice
        proc.standardError = FileHandle.nullDevice
        proc.runAndWait()
    }

    @MainActor
    static func openLoginItemsSettings() {
        openSettingsURLs([
            "x-apple.systempreferences:com.apple.LoginItems-Settings.extension",
            "x-apple.systempreferences:com.apple.preference.users"
        ])
    }

    @MainActor
    static func openNotificationSettings() {
        openSettingsURLs([
            "x-apple.systempreferences:com.apple.Notifications-Settings.extension",
            "x-apple.systempreferences:com.apple.preference.notifications"
        ])
    }

    @MainActor
    private static func openSettingsURLs(_ candidates: [String]) {
        for raw in candidates {
            if let url = URL(string: raw), NSWorkspace.shared.open(url) {
                return
            }
        }
    }

    // MARK: - Live Inspection & Pure Parsers

    private static func inspectBackgroundState() -> PatrolBackgroundState {
        let fm = FileManager.default
        let home = fm.homeDirectoryForCurrentUser
        let plistPath = home.appendingPathComponent("Library/LaunchAgents/\(patrolPlistName)").path
        let corePath = home.appendingPathComponent(".local/bin/claude-shield-core").path
        guard fm.fileExists(atPath: plistPath), fm.isExecutableFile(atPath: corePath) else {
            return .scheduleNotLoaded
        }

        let uid = getuid()
        if let disabledOut = runCapture("/bin/launchctl", ["print-disabled", "gui/\(uid)"], timeout: 2.0),
           isServiceDisabledInLaunchctl(disabledOut, label: patrolLabel) {
            return .backgroundDisallowed
        }
        if let printOut = runCapture("/bin/launchctl", ["print", "gui/\(uid)/\(patrolLabel)"], timeout: 2.0),
           isPatrolScheduleLoaded(printOut) {
            return .ready
        }
        // Only query slow BTM dump (~10s+) when launchd confirms the schedule is NOT loaded,
        // to distinguish user-disabled Login Items from an unregistered agent.
        if let btmOut = runCapture("/usr/bin/sfltool", ["dumpbtm"], timeout: 15.0),
           parseBtmDisposition(btmOut, uid: uid, label: patrolLabel) == .disallowed {
            return .backgroundDisallowed
        }
        return .scheduleNotLoaded
    }

    static func parseBtmDisposition(_ output: String, uid: UInt32, label: String) -> BtmDisposition {
        let sectionHeader = "Records for UID \(uid) "
        var inUserSection = false
        var matchedBlock = false
        var currentDisp: String?
        let targetPlist = "/\(label).plist"

        func evaluateBlock() -> BtmDisposition? {
            guard matchedBlock else { return nil }
            let lower = (currentDisp ?? "").lowercased()
            if lower.contains("disallowed") { return .disallowed }
            if lower.contains("allowed") { return .allowed }
            return .disallowed
        }

        for rawLine in output.split(whereSeparator: \.isNewline) {
            let line = rawLine.trimmingCharacters(in: .whitespaces)
            if line.hasPrefix("Records for UID ") {
                if inUserSection, let res = evaluateBlock() { return res }
                inUserSection = line.hasPrefix(sectionHeader)
                matchedBlock = false
                currentDisp = nil
                continue
            }
            guard inUserSection else { continue }
            if line.hasPrefix("#") && line.hasSuffix(":") {
                if let res = evaluateBlock() { return res }
                matchedBlock = false
                currentDisp = nil
                continue
            }
            if line.hasPrefix("Disposition:") {
                currentDisp = line
            } else if line.hasPrefix("Identifier:") {
                let val = line.dropFirst("Identifier:".count).trimmingCharacters(in: .whitespaces)
                if val == label || val.hasSuffix(".\(label)") {
                    matchedBlock = true
                }
            } else if line.hasPrefix("URL:") && line.hasSuffix(targetPlist) {
                matchedBlock = true
            }
        }
        return evaluateBlock() ?? .notFound
    }

    static func isServiceDisabledInLaunchctl(_ output: String, label: String) -> Bool {
        let needle = "\"\(label)\""
        for rawLine in output.split(whereSeparator: \.isNewline) {
            let line = rawLine.trimmingCharacters(in: .whitespaces)
            guard line.contains(needle) else { continue }
            if line.contains("=> disabled") || line.contains("=> true") {
                return true
            }
        }
        return false
    }

    static func isPatrolScheduleLoaded(_ printOutput: String) -> Bool {
        !printOutput.contains("Could not find service")
            && printOutput.contains("com.apple.launchd.calendarinterval")
    }

    private struct LastPatrolStamp: Decodable {
        let timestamp: String
        let passed: Bool
        let status: String?
        let unix_ts: Int64?
    }

    static func loadLastPatrolSummary() -> String? {
        let url = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".config/claude-guard/last_patrol.json")
        guard let data = try? Data(contentsOf: url) else { return nil }
        return formatLastPatrolSummary(from: data)
    }

    static func formatLastPatrolSummary(from data: Data, now: Date = Date()) -> String? {
        guard let stamp = try? JSONDecoder().decode(LastPatrolStamp.self, from: data) else { return nil }
        let outcome: String = {
            switch stamp.status {
            case "passed": return "通过"
            case "offline": return "未联网"
            case "attention": return "需关注"
            default: return stamp.passed ? "通过" : "需关注"
            }
        }()
        let parts = stamp.timestamp.split(separator: " ")
        guard parts.count == 2 else { return "上次巡检 \(outcome)" }
        let datePart = String(parts[0])
        let timePart = String(parts[1].prefix(5))
        let f = DateFormatter()
        f.calendar = Calendar(identifier: .gregorian)
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd"
        let today = f.string(from: now)
        let dayLabel = (datePart == today) ? "今天" : String(datePart.suffix(5))
        return "上次\(dayLabel) \(timePart) \(outcome)"
    }

    private static func runCapture(_ executable: String, _ arguments: [String], timeout: TimeInterval = 4.0) -> String? {
        let proc = Process()
        let pipe = Pipe()
        let exited = DispatchSemaphore(value: 0)
        let drained = DispatchSemaphore(value: 0)
        let captured = OSAllocatedUnfairLock(initialState: Data())
        proc.executableURL = URL(fileURLWithPath: executable)
        proc.arguments = arguments
        proc.standardOutput = pipe
        proc.standardError = pipe
        proc.terminationHandler = { _ in exited.signal() }
        do { try proc.run() } catch { return nil }
        DispatchQueue.global(qos: .utility).async {
            defer { drained.signal() }
            while let chunk = try? pipe.fileHandleForReading.read(upToCount: 8192), !chunk.isEmpty {
                captured.withLock { data in
                    if data.count < 2_097_152 {
                        data.append(chunk)
                    }
                }
            }
        }
        if exited.wait(timeout: .now() + timeout) == .timedOut {
            if proc.isRunning { proc.terminate() }
            if exited.wait(timeout: .now() + 0.5) == .timedOut, proc.isRunning {
                kill(proc.processIdentifier, SIGKILL)
                _ = exited.wait(timeout: .now() + 0.5)
            }
            return nil
        }
        _ = drained.wait(timeout: .now() + 1.0)
        let data = captured.withLock { $0 }
        let out = String(decoding: data, as: UTF8.self)
        return proc.terminationStatus == 0 || !out.isEmpty ? out : nil
    }
}
