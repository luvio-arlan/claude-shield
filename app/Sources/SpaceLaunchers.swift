import Cocoa
import Combine
import SwiftUI

// MARK: - 身份空间 launchers: one generated app per space, like a phone's second space
//
// `~/Applications/Claude Shield 空间/Claude · <名称>.app` carries the space's color + initial.
// Clicking it asks Claude Shield to enter that space (the one fail-closed transition) and then
// opens Claude Desktop with that space's own login. Deleting the space removes the app and its
// Dock tile. The launcher is a tiny shell stub: it holds no secrets and can only name a space id.

@MainActor
final class SpaceLaunchers {
    static let shared = SpaceLaunchers()

    static let spaceIDKey = "ClaudeShieldSpaceID"
    private static let colorKey = "ClaudeShieldSpaceColor"
    private static let launcherVersion = "1"

    private var cancellable: AnyCancellable?

    static var folder: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Applications", isDirectory: true)
            .appendingPathComponent("Claude Shield 空间", isDirectory: true)
    }

    func attach(vm: ShieldViewModel) {
        guard cancellable == nil else { return }
        cancellable = vm.$profileStore
            .compactMap { $0 }
            .removeDuplicates()
            .debounce(for: .milliseconds(400), scheduler: RunLoop.main)
            .sink { [weak self] store in self?.sync(store) }
    }

    static func displayName(_ space: IdentityProfileModel) -> String {
        let clean = space.name.replacingOccurrences(of: "/", with: "-").replacingOccurrences(of: ":", with: "-")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        return "Claude · \(clean.isEmpty ? space.id : clean)"
    }

    static func bundleURL(for space: IdentityProfileModel) -> URL {
        folder.appendingPathComponent("\(displayName(space)).app", isDirectory: true)
    }

    // MARK: Sync

    func sync(_ store: ProfileStoreModel) {
        let fm = FileManager.default
        let wanted = store.profiles.filter { !$0.is_primary }
        let existing = (try? fm.contentsOfDirectory(at: Self.folder, includingPropertiesForKeys: nil)) ?? []
        var present: [String: (URL, String?, String?)] = [:]
        for url in existing where url.pathExtension == "app" {
            let info = NSDictionary(contentsOf: url.appendingPathComponent("Contents/Info.plist"))
            guard let id = info?[Self.spaceIDKey] as? String else { continue } // never touch foreign apps
            let stale = !wanted.contains { $0.id == id }
            if stale {
                Self.removeDockTile(for: url)
                try? fm.removeItem(at: url)
            } else {
                present[id] = (url, info?[Self.colorKey] as? String, info?["CFBundleVersion"] as? String)
            }
        }
        for space in wanted {
            let target = Self.bundleURL(for: space)
            if let (url, color, version) = present[space.id] {
                if url == target && color == space.color && version == Self.launcherVersion { continue }
                Self.removeDockTile(for: url)
                try? fm.removeItem(at: url)
            }
            Self.write(space, to: target)
        }
        if wanted.isEmpty, (try? fm.contentsOfDirectory(atPath: Self.folder.path))?.isEmpty == true {
            try? fm.removeItem(at: Self.folder)
        }
    }

    private static func write(_ space: IdentityProfileModel, to app: URL) {
        let fm = FileManager.default
        let contents = app.appendingPathComponent("Contents", isDirectory: true)
        let macos = contents.appendingPathComponent("MacOS", isDirectory: true)
        let resources = contents.appendingPathComponent("Resources", isDirectory: true)
        do {
            try fm.createDirectory(at: macos, withIntermediateDirectories: true)
            try fm.createDirectory(at: resources, withIntermediateDirectories: true)
            // Space ids are `id-<hex>` (core/src/profiles.rs); refuse anything else outright.
            guard space.id.range(of: "^id-[0-9a-f]{4,32}$", options: .regularExpression) != nil else { return }
            let script = """
            #!/bin/sh
            # Claude Shield 身份空间启动器：进入「\(space.name.replacingOccurrences(of: "\n", with: " "))」并打开 Claude 桌面版
            exec /usr/bin/open -n -b \(SystemURLRouter.shieldBundleID) --args --enter-space \(space.id) --then desktop
            """
            let exe = macos.appendingPathComponent("launch")
            try script.write(to: exe, atomically: true, encoding: .utf8)
            try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: exe.path)
            let plist: [String: Any] = [
                "CFBundleExecutable": "launch",
                "CFBundleIdentifier": "com.local.claude.shield.space.\(space.id)",
                "CFBundleName": displayName(space),
                "CFBundleDisplayName": displayName(space),
                "CFBundlePackageType": "APPL",
                "CFBundleIconFile": "space.icns",
                "CFBundleVersion": launcherVersion,
                "LSUIElement": true,
                spaceIDKey: space.id,
                colorKey: space.color,
            ]
            (plist as NSDictionary).write(to: contents.appendingPathComponent("Info.plist"), atomically: true)
            renderIcon(space, into: resources.appendingPathComponent("space.icns"))
            NSWorkspace.shared.noteFileSystemChanged(app.path)
            let lsregister = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
            if fm.isExecutableFile(atPath: lsregister) {
                let p = Process()
                p.executableURL = URL(fileURLWithPath: lsregister)
                p.arguments = ["-f", app.path]
                try? p.run()
            }
        } catch {
            try? fm.removeItem(at: app)
        }
    }

    /// Render the space glyph into a full .icns (macOS icon grid: ~10% transparent margin).
    private static func renderIcon(_ space: IdentityProfileModel, into icns: URL) {
        let fm = FileManager.default
        let set = fm.temporaryDirectory.appendingPathComponent("cs-space-\(space.id)-\(UUID().uuidString).iconset", isDirectory: true)
        defer { try? fm.removeItem(at: set) }
        guard (try? fm.createDirectory(at: set, withIntermediateDirectories: true)) != nil else { return }
        for (pt, scale) in [(16, 1), (16, 2), (32, 1), (32, 2), (128, 1), (128, 2), (256, 1), (256, 2), (512, 1), (512, 2)] {
            let px = CGFloat(pt * scale)
            let view = SpaceGlyph(colorToken: space.color, name: space.name, isPrimary: false, size: px * 0.8)
                .frame(width: px, height: px)
            let renderer = ImageRenderer(content: view)
            renderer.scale = 1
            guard let cg = renderer.cgImage else { continue }
            let rep = NSBitmapImageRep(cgImage: cg)
            guard let png = rep.representation(using: .png, properties: [:]) else { continue }
            let file = scale == 1 ? "icon_\(pt)x\(pt).png" : "icon_\(pt)x\(pt)@2x.png"
            try? png.write(to: set.appendingPathComponent(file))
        }
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
        p.arguments = ["-c", "icns", set.path, "-o", icns.path]
        try? p.run()
        p.waitUntilExit()
    }

    // MARK: Dock (only on an explicit click; removal when the space is deleted)

    private static let dockDomain = "com.apple.dock" as CFString

    private static func dockApps() -> [[String: Any]] {
        CFPreferencesAppSynchronize(dockDomain)
        return (CFPreferencesCopyAppValue("persistent-apps" as CFString, dockDomain) as? [[String: Any]]) ?? []
    }

    private static func tileURL(_ tile: [String: Any]) -> String {
        ((tile["tile-data"] as? [String: Any])?["file-data"] as? [String: Any])?["_CFURLString"] as? String ?? ""
    }

    private static func setDockApps(_ apps: [[String: Any]]) {
        CFPreferencesSetAppValue("persistent-apps" as CFString, apps as CFArray, dockDomain)
        CFPreferencesAppSynchronize(dockDomain)
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/killall")
        p.arguments = ["Dock"]
        try? p.run()
    }

    static func isInDock(_ space: IdentityProfileModel) -> Bool {
        let url = bundleURL(for: space).absoluteString
        return dockApps().contains { tileURL($0) == url }
    }

    static func addToDock(_ space: IdentityProfileModel) -> Bool {
        let app = bundleURL(for: space)
        guard FileManager.default.fileExists(atPath: app.path), !isInDock(space) else { return isInDock(space) }
        var apps = dockApps()
        apps.append(["tile-data": ["file-data": ["_CFURLString": app.absoluteString, "_CFURLStringType": 15], "file-label": displayName(space)], "tile-type": "file-tile"])
        setDockApps(apps)
        return true
    }

    private static func removeDockTile(for app: URL) {
        let url = app.absoluteString
        let apps = dockApps()
        let kept = apps.filter { tileURL($0) != url }
        if kept.count != apps.count { setDockApps(kept) }
    }

    static func revealInFinder(_ space: IdentityProfileModel) {
        NSWorkspace.shared.activateFileViewerSelecting([bundleURL(for: space)])
    }
}
