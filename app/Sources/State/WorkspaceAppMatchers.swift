import Cocoa

// MARK: - NSWorkspace launch/terminate matchers for Claude Desktop and Aegis

extension ShieldViewModel {
    nonisolated static func isClaudeDesktopNotification(_ notification: Notification) -> Bool {
        guard let app = notification.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication else {
            return false
        }
        if app.bundleIdentifier == "com.anthropic.claudefordesktop" { return true }
        if app.bundleURL?.lastPathComponent == "Claude.app" { return true }
        if app.executableURL?.lastPathComponent == "Claude" { return true }
        return app.localizedName == "Claude"
    }

    nonisolated static func isAegisNotification(_ notification: Notification) -> Bool {
        guard let app = notification.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication else {
            return false
        }
        if app.bundleIdentifier == SystemURLRouter.aegisBundleID { return true }
        if app.bundleURL?.lastPathComponent == "Aegis.app" { return true }
        return app.executableURL?.lastPathComponent == "Aegis"
    }

    static var isAegisProcessRunning: Bool {
        !NSRunningApplication.runningApplications(withBundleIdentifier: SystemURLRouter.aegisBundleID).isEmpty
    }
}
