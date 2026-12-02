import Cocoa
import SwiftUI

// MARK: - Window controller (tabs live in the titlebar of a full-size-content window)

@MainActor
final class AegisWindowController: NSWindowController, NSWindowDelegate {
    let model: AegisWindowModel
    var onBeforeClose: ((AegisWindowController) -> Void)?
    var onClose: ((AegisWindowController) -> Void)?

    init(
        guardian: AegisGuard,
        urls: [URL?],
        cascadeFrom previous: NSWindow?,
        deferBackgroundTabs: Bool = false,
        isPrivate: Bool = false
    ) {
        model = AegisWindowModel(guardian: guardian, urls: urls, deferBackgroundTabs: deferBackgroundTabs, isPrivate: isPrivate)
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1280, height: 820),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        // Do NOT attach an empty NSToolbar (on macOS 26+ it renders an opaque toolbar layer
        // above SwiftUI content and clips the tab strip). Keep fullSizeContentView + safeAreaRegions=[].
        window.tabbingMode = .disallowed
        // Keep window dragging scoped to the tab strip (AegisWindowDragArea) so SwiftUI buttons
        // inside ScrollView/start page never get swallowed as background window drags.
        window.isMovableByWindowBackground = false
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 720, height: 480)
        window.collectionBehavior = [.fullScreenPrimary, .managed]
        window.title = isPrivate ? "无痕 · Aegis" : "Aegis"
        let host = NSHostingController(rootView: AegisBrowserView(model: model, guardian: guardian))
        host.sizingOptions = []
        host.safeAreaRegions = []
        window.contentViewController = host
        super.init(window: window)
        window.delegate = self
        model.window = window
        model.onEmpty = { [weak window] in window?.close() }
        placeWindow(window, cascadeFrom: previous, persistFrame: !isPrivate)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    private func placeWindow(_ window: NSWindow, cascadeFrom previous: NSWindow?, persistFrame: Bool) {
        if let previous {
            let origin = NSPoint(x: previous.frame.minX + 28, y: previous.frame.maxY - 28)
            window.setFrame(NSRect(origin: .zero, size: previous.frame.size), display: false)
            window.setFrameTopLeftPoint(origin)
            return
        }
        if !(persistFrame && window.setFrameUsingName("AegisMainWindow")),
           let screen = NSScreen.main ?? NSScreen.screens.first {
            let vf = screen.visibleFrame
            let w = min(1280, vf.width - 80)
            let h = min(840, vf.height - 60)
            window.setFrame(NSRect(x: vf.midX - w / 2, y: vf.midY - h / 2, width: w, height: h), display: false)
        }
        if persistFrame {
            window.setFrameAutosaveName("AegisMainWindow")
        }
    }

    func windowWillClose(_ notification: Notification) {
        onBeforeClose?(self)
        model.tearDownAll()
        onClose?(self)
    }

    func windowDidBecomeKey(_ notification: Notification) {
        // Wake paused recovery immediately when user returns to an Aegis window.
        model.guardian.onWindowBecameActive()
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

    private static let writeQueue = DispatchQueue(label: "com.local.claude.shield.aegis.session", qos: .utility)

    private static var legacyFileURL: URL { directory.appendingPathComponent("session.json") }

    /// Same folder rule as `AegisStore` (letters, digits, `-`, `_`): an odd profile id can never
    /// escape `profiles/`, and both files of one space always land in the same folder.
    static func fileURL(for profileID: String) -> URL {
        let filtered = profileID.filter { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") }
        let safe = filtered.isEmpty ? "primary" : filtered
        return directory
            .appendingPathComponent("profiles", isDirectory: true)
            .appendingPathComponent(safe, isDirectory: true)
            .appendingPathComponent("session.json")
    }

    static func load(profileID: String) -> [[URL]] {
        let url = fileURL(for: profileID)
        let sourceURL: URL
        if FileManager.default.fileExists(atPath: url.path) {
            sourceURL = url
        } else if profileID == "primary", FileManager.default.fileExists(atPath: legacyFileURL.path) {
            sourceURL = legacyFileURL
        } else {
            return []
        }
        guard let data = try? Data(contentsOf: sourceURL),
              let snap = try? JSONDecoder().decode(Snapshot.self, from: data) else { return [] }
        return snap.windows
            .map { $0.compactMap { URL(string: $0) }.filter { ["http", "https"].contains($0.scheme?.lowercased() ?? "") } }
            .filter { !$0.isEmpty }
    }

    static func save(_ windows: [[String]], profileID: String, sync: Bool = false) {
        let snap = Snapshot(windows: windows.filter { !$0.isEmpty })
        let target = fileURL(for: profileID)
        let parent = target.deletingLastPathComponent()
        let write = {
            guard let data = try? JSONEncoder().encode(snap) else { return }
            try? FileManager.default.createDirectory(at: parent, withIntermediateDirectories: true)
            try? data.write(to: target, options: .atomic)
        }
        // One serial queue: an older snapshot can never land after a newer one.
        if sync {
            writeQueue.sync { write() }
        } else {
            writeQueue.async { write() }
        }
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
