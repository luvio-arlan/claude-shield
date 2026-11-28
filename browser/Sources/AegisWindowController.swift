import Cocoa
import SwiftUI

// MARK: - Window controller (tabs live in the titlebar of a full-size-content window)

@MainActor
final class AegisWindowController: NSWindowController, NSWindowDelegate {
    let model: AegisWindowModel
    var onClose: ((AegisWindowController) -> Void)?

    init(guardian: AegisGuard, urls: [URL?], cascadeFrom previous: NSWindow?) {
        model = AegisWindowModel(guardian: guardian, urls: urls)
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1280, height: 820),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        // An empty compact toolbar centres the traffic lights inside the 40pt tab strip.
        window.toolbar = NSToolbar(identifier: "AegisChrome")
        window.toolbarStyle = .unifiedCompact
        window.tabbingMode = .disallowed
        window.isMovableByWindowBackground = true
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 640, height: 420)
        window.collectionBehavior = [.fullScreenPrimary, .managed]
        window.title = "Aegis"
        let host = NSHostingController(rootView: AegisBrowserView(model: model, guardian: guardian))
        host.sizingOptions = []
        window.contentViewController = host
        super.init(window: window)
        window.delegate = self
        model.window = window
        model.onEmpty = { [weak window] in window?.close() }
        placeWindow(window, cascadeFrom: previous)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    private func placeWindow(_ window: NSWindow, cascadeFrom previous: NSWindow?) {
        if let previous {
            let origin = NSPoint(x: previous.frame.minX + 28, y: previous.frame.maxY - 28)
            window.setFrame(NSRect(origin: .zero, size: previous.frame.size), display: false)
            window.setFrameTopLeftPoint(origin)
            return
        }
        if !window.setFrameUsingName("AegisMainWindow"),
           let screen = NSScreen.main ?? NSScreen.screens.first {
            let vf = screen.visibleFrame
            let w = min(1280, vf.width - 80)
            let h = min(840, vf.height - 60)
            window.setFrame(NSRect(x: vf.midX - w / 2, y: vf.midY - h / 2, width: w, height: h), display: false)
        }
        window.setFrameAutosaveName("AegisMainWindow")
    }

    func windowWillClose(_ notification: Notification) {
        model.tearDownAll()
        onClose?(self)
    }

    func windowDidBecomeKey(_ notification: Notification) {
        if model.selected?.isStartPage == true { model.focusAddressBar() }
    }
}

// MARK: - Session (restore tabs on relaunch; held until the Guard verifies the exit)

enum AegisSession {
    private struct Snapshot: Codable {
        let windows: [[String]]
    }

    static var directory: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/Aegis", isDirectory: true)
    }

    private static var fileURL: URL { directory.appendingPathComponent("session.json") }

    static func load() -> [[URL]] {
        guard let data = try? Data(contentsOf: fileURL),
              let snap = try? JSONDecoder().decode(Snapshot.self, from: data) else { return [] }
        return snap.windows
            .map { $0.compactMap { URL(string: $0) }.filter { ["http", "https"].contains($0.scheme?.lowercased() ?? "") } }
            .filter { !$0.isEmpty }
    }

    static func save(_ windows: [[String]]) {
        let snap = Snapshot(windows: windows.filter { !$0.isEmpty })
        guard let data = try? JSONEncoder().encode(snap) else { return }
        try? FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try? data.write(to: fileURL, options: .atomic)
    }
}

// MARK: - Claude Shield companion (radar keeps watching sleep / drift while Aegis is open)

enum AegisShell {
    static let shieldBundleID = "com.local.claude.shield"

    static func openShield(radarOnly: Bool) {
        guard let url = AegisCore.shieldAppURL else { return }
        let cfg = NSWorkspace.OpenConfiguration()
        cfg.activates = !radarOnly
        cfg.arguments = radarOnly ? ["--radar-only"] : []
        NSWorkspace.shared.openApplication(at: url, configuration: cfg) { _, _ in }
    }

    static func ensureShieldRadarRunning() {
        let running = NSRunningApplication.runningApplications(withBundleIdentifier: shieldBundleID)
            .contains { !$0.isTerminated }
        if !running { openShield(radarOnly: true) }
    }
}
