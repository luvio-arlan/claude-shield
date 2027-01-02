import Cocoa
import SwiftUI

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
        window.tabbingMode = .disallowed
        window.isMovableByWindowBackground = false
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 720, height: 480)
        window.collectionBehavior = [.fullScreenPrimary, .managed]
        window.title = model.windowTitle(for: AegisStrings.current.newTabTitle)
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
            let size = previous.frame.size
            let screen = previous.screen ?? NSScreen.main ?? NSScreen.screens.first
            var topLeft = NSPoint(x: previous.frame.minX + 28, y: previous.frame.maxY - 28)
            if let vf = screen?.visibleFrame {
                if topLeft.x + size.width > vf.maxX { topLeft.x = vf.minX + 28 }
                if topLeft.y - size.height < vf.minY { topLeft.y = vf.maxY - 28 }
            }
            window.setFrame(NSRect(origin: .zero, size: size), display: false)
            window.setFrameTopLeftPoint(topLeft)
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
        model.guardian.onWindowBecameActive()
    }

    func windowDidMiniaturize(_ notification: Notification) {
        AegisEngine.shared.releaseStandbyWebView()
    }
}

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

    static func fileURL(for profileID: String) -> URL {
        AegisProfileFiles.file("session.json", profileID: profileID)
    }

    private static func restorable<Entry>(_ windows: [[Entry]], url: (Entry) -> URL?) -> [[URL]] {
        windows.map { entries in
            entries.compactMap { entry -> URL? in
                guard let candidate = url(entry), AegisTab.canAutoSave(candidate) else { return nil }
                return candidate
            }
        }.filter { !$0.isEmpty }
    }

    // A missing file is a fresh session. A failed read must not authorize a
    // later save over user data whose contents we could not validate.
    static func load(profileID: String) -> [[URL]]? {
        guard AegisProfileFiles.validID(profileID) else { return nil }
        return writeQueue.sync {
            var source = fileURL(for: profileID)
            let snapshot: Snapshot
            do {
                let data: Data
                do {
                    data = try AegisProfileFiles.read(source)
                } catch CocoaError.fileReadNoSuchFile where profileID == "primary" {
                    source = legacyFileURL
                    data = try AegisProfileFiles.read(source)
                }
                snapshot = try JSONDecoder().decode(Snapshot.self, from: data)
            } catch CocoaError.fileReadNoSuchFile {
                return []
            } catch {
                return nil
            }
            let urls = restorable(snapshot.windows) { URL(string: $0) }
            let safe = urls.map { $0.map(\.absoluteString) }
            if safe != snapshot.windows, let data = try? JSONEncoder().encode(Snapshot(windows: safe)) {
                try? AegisProfileFiles.write(data, to: source)
            }
            return urls
        }
    }

    static func save(_ windows: [[URL]], profileID: String, sync: Bool = false) {
        guard AegisProfileFiles.validID(profileID) else { return }
        let target = fileURL(for: profileID)
        let write = {
            let safe = restorable(windows) { $0 }
            let snap = Snapshot(windows: safe.map { $0.map(\.absoluteString) })
            guard let data = try? JSONEncoder().encode(snap) else { return }
            try? AegisProfileFiles.write(data, to: target)
        }
        if sync { writeQueue.sync { write() } }
        else { writeQueue.async { write() } }
    }

}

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
