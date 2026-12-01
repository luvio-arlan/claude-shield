import Cocoa
import Combine
import SwiftUI

// MARK: - 身份空间 launchers: one generated app per space, like a phone's second space
//
// `~/Applications/Claude Shield 空间/Claude · <名称>.app` carries the space's color + initial.
// Clicking it asks Claude Shield to enter that space (the one fail-closed transition) and then
// opens Claude Desktop with that space's own login. Deleting the space removes the app and its
// Dock tile. Icon PNGs are rendered on MainActor, then iconutil/disk writes run off-thread.

@MainActor
final class SpaceLaunchers: ObservableObject {
    static let shared = SpaceLaunchers()

    nonisolated static let spaceIDKey = "ClaudeShieldSpaceID"
    nonisolated private static let colorKey = "ClaudeShieldSpaceColor"
    nonisolated private static let launcherVersion = "2"

    nonisolated private static let writeQueue = DispatchQueue(label: "com.local.claude.shield.space-launchers", qos: .utility)
    nonisolated private static let genLock = NSLock()
    nonisolated(unsafe) private static var latestGeneration: UInt64 = 0

    @Published private(set) var dockTilePaths: Set<String> = []
    private var hasLoadedDockPaths = false
    private var cancellable: AnyCancellable?

    nonisolated static var folder: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Applications", isDirectory: true)
            .appendingPathComponent("Claude Shield 空间", isDirectory: true)
    }

    func attach(vm: ShieldViewModel) {
        guard cancellable == nil else { return }
        refreshDockCacheAsync()
        cancellable = vm.$profileStore
            .compactMap { $0 }
            .removeDuplicates()
            .debounce(for: .milliseconds(400), scheduler: RunLoop.main)
            .sink { [weak self] store in self?.sync(store) }
    }

    func refreshDockCacheAsync() {
        Self.writeQueue.async {
            let paths = Set(Self.dockApps().compactMap { Self.tilePath($0) })
            DispatchQueue.main.async {
                SpaceLaunchers.shared.dockTilePaths = paths
                SpaceLaunchers.shared.hasLoadedDockPaths = true
            }
        }
    }

    nonisolated static func displayName(_ space: IdentityProfileModel) -> String {
        let clean = space.name.replacingOccurrences(of: "/", with: "-").replacingOccurrences(of: ":", with: "-")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        return "Claude · \(clean.isEmpty ? space.id : clean)"
    }

    nonisolated static func bundleURL(for space: IdentityProfileModel) -> URL {
        folder.appendingPathComponent("\(displayName(space)).app", isDirectory: true)
    }

    // MARK: Sync

    func sync(_ store: ProfileStoreModel) {
        let wanted = store.profiles.filter { !$0.is_primary }
        let gen = Self.bumpGeneration()
        let shieldID = SystemURLRouter.shieldBundleID
        Self.writeQueue.async {
            guard Self.isCurrentGeneration(gen) else { return }
            let fm = FileManager.default
            let folder = Self.folder
            let existing = (try? fm.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
            var present: [String: (URL, String?, String?)] = [:]
            for url in existing where url.pathExtension == "app" {
                let info = NSDictionary(contentsOf: url.appendingPathComponent("Contents/Info.plist"))
                guard let id = info?[Self.spaceIDKey] as? String else { continue } // never touch foreign apps
                let stale = !wanted.contains { $0.id == id }
                if stale {
                    Self.removeDockTileOffMain(for: url)
                    try? fm.removeItem(at: url)
                } else {
                    present[id] = (url, info?[Self.colorKey] as? String, info?["CFBundleVersion"] as? String)
                }
            }

            var needsBuild: [(space: IdentityProfileModel, target: URL)] = []
            for space in wanted {
                let target = Self.bundleURL(for: space)
                if let (url, color, version) = present[space.id] {
                    if url.standardizedFileURL == target.standardizedFileURL && color == space.color && version == Self.launcherVersion {
                        continue
                    }
                    Self.removeDockTileOffMain(for: url)
                    try? fm.removeItem(at: url)
                }
                needsBuild.append((space, target))
            }

            if wanted.isEmpty, (try? fm.contentsOfDirectory(atPath: folder.path))?.isEmpty == true {
                try? fm.removeItem(at: folder)
            }

            guard !needsBuild.isEmpty, Self.isCurrentGeneration(gen) else { return }
            DispatchQueue.main.async {
                guard Self.isCurrentGeneration(gen) else { return }
                let pendingWrites = needsBuild.map { (space: $0.space, target: $0.target, images: Self.renderIconImages($0.space)) }
                Self.writeQueue.async {
                    for item in pendingWrites {
                        guard Self.isCurrentGeneration(gen) else { return }
                        Self.writeBundleOffMain(item.space, to: item.target, images: item.images, shieldBundleID: shieldID, generation: gen)
                    }
                }
            }
        }
    }

    nonisolated private static func bumpGeneration() -> UInt64 {
        genLock.lock()
        defer { genLock.unlock() }
        latestGeneration &+= 1
        return latestGeneration
    }

    nonisolated private static func isCurrentGeneration(_ gen: UInt64) -> Bool {
        genLock.lock()
        defer { genLock.unlock() }
        return latestGeneration == gen
    }

    /// Render the space glyph CGImages on MainActor (ImageRenderer requires MainActor); PNG encoding runs off-main.
    private static func renderIconImages(_ space: IdentityProfileModel) -> [(String, CGImage)] {
        var result: [(String, CGImage)] = []
        for (pt, scale) in [(16, 1), (16, 2), (32, 1), (32, 2), (128, 1), (128, 2), (256, 1), (256, 2), (512, 1), (512, 2)] {
            let px = CGFloat(pt * scale)
            let view = SpaceGlyph(colorToken: space.color, name: space.name, isPrimary: false, size: px * 0.8)
                .frame(width: px, height: px)
            let renderer = ImageRenderer(content: view)
            renderer.scale = 1
            guard let cg = renderer.cgImage else { continue }
            let file = scale == 1 ? "icon_\(pt)x\(pt).png" : "icon_\(pt)x\(pt)@2x.png"
            result.append((file, cg))
        }
        return result
    }

    nonisolated private static func writeBundleOffMain(
        _ space: IdentityProfileModel,
        to app: URL,
        images: [(String, CGImage)],
        shieldBundleID: String,
        generation: UInt64
    ) {
        let fm = FileManager.default
        // Space ids are `id-<hex>` (core/src/profiles.rs); refuse anything else outright.
        guard space.id.range(of: "^id-[0-9a-f]{4,32}$", options: .regularExpression) != nil else { return }
        let parent = app.deletingLastPathComponent()
        let staging = parent.appendingPathComponent(".\(space.id).\(UUID().uuidString).staging.app", isDirectory: true)
        let contents = staging.appendingPathComponent("Contents", isDirectory: true)
        let macos = contents.appendingPathComponent("MacOS", isDirectory: true)
        let resources = contents.appendingPathComponent("Resources", isDirectory: true)
        do {
            try fm.createDirectory(at: macos, withIntermediateDirectories: true)
            try fm.createDirectory(at: resources, withIntermediateDirectories: true)
            let cleanName = space.name
                .replacingOccurrences(of: "\r", with: " ")
                .replacingOccurrences(of: "\n", with: " ")
            let script = """
            #!/bin/sh
            # Claude Shield 身份空间启动器：进入「\(cleanName)」并打开 Claude 桌面版
            exec /usr/bin/open -n -b \(shieldBundleID) --args --enter-space \(space.id) --then desktop
            """
            let exe = macos.appendingPathComponent("launch")
            try script.write(to: exe, atomically: true, encoding: .utf8)
            try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: exe.path)

            let cleanLabel = space.name.replacingOccurrences(of: "/", with: "-").replacingOccurrences(of: ":", with: "-")
                .trimmingCharacters(in: .whitespacesAndNewlines)
            let title = "Claude · \(cleanLabel.isEmpty ? space.id : cleanLabel)"
            let plist: [String: Any] = [
                "CFBundleExecutable": "launch",
                "CFBundleIdentifier": "com.local.claude.shield.space.\(space.id)",
                "CFBundleName": title,
                "CFBundleDisplayName": title,
                "CFBundlePackageType": "APPL",
                "CFBundleIconFile": "space.icns",
                "CFBundleVersion": launcherVersion,
                "LSUIElement": true,
                spaceIDKey: space.id,
                colorKey: space.color,
            ]
            (plist as NSDictionary).write(to: contents.appendingPathComponent("Info.plist"), atomically: true)

            let iconset = fm.temporaryDirectory.appendingPathComponent("cs-space-\(space.id)-\(UUID().uuidString).iconset", isDirectory: true)
            defer { try? fm.removeItem(at: iconset) }
            try fm.createDirectory(at: iconset, withIntermediateDirectories: true)
            for (file, cg) in images {
                let rep = NSBitmapImageRep(cgImage: cg)
                if let data = rep.representation(using: .png, properties: [:]) {
                    try? data.write(to: iconset.appendingPathComponent(file))
                }
            }
            let icns = resources.appendingPathComponent("space.icns")
            let iconProc = Process()
            iconProc.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
            iconProc.arguments = ["-c", "icns", iconset.path, "-o", icns.path]
            iconProc.runAndWait()

            // Abort before moving into place if a newer sync superseded this build (e.g., space deleted/renamed).
            guard isCurrentGeneration(generation) else {
                try? fm.removeItem(at: staging)
                return
            }

            if fm.fileExists(atPath: app.path) {
                try? fm.removeItem(at: app)
            }
            try fm.moveItem(at: staging, to: app)
            NSWorkspace.shared.noteFileSystemChanged(app.path)
            let lsregister = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
            if fm.isExecutableFile(atPath: lsregister) {
                let p = Process()
                p.executableURL = URL(fileURLWithPath: lsregister)
                p.arguments = ["-f", app.path]
                p.standardOutput = FileHandle.nullDevice
                p.standardError = FileHandle.nullDevice
                p.runAndWait()
            }
        } catch {
            try? fm.removeItem(at: staging)
        }
    }

    // MARK: Dock (only on an explicit click; removal on space deletion or uninstall)

    nonisolated private static let dockDomain = "com.apple.dock" as CFString

    nonisolated private static func dockApps() -> [[String: Any]] {
        CFPreferencesAppSynchronize(dockDomain)
        return (CFPreferencesCopyAppValue("persistent-apps" as CFString, dockDomain) as? [[String: Any]]) ?? []
    }

    nonisolated private static func tilePath(_ tile: [String: Any]) -> String? {
        guard let raw = ((tile["tile-data"] as? [String: Any])?["file-data"] as? [String: Any])?["_CFURLString"] as? String,
              !raw.isEmpty else { return nil }
        if let url = URL(string: raw), url.isFileURL {
            return url.standardizedFileURL.path
        }
        return URL(fileURLWithPath: raw).standardizedFileURL.path
    }

    private static func setDockApps(_ apps: [[String: Any]]) {
        CFPreferencesSetAppValue("persistent-apps" as CFString, apps as CFArray, dockDomain)
        CFPreferencesAppSynchronize(dockDomain)
        shared.dockTilePaths = Set(apps.compactMap { tilePath($0) })
        shared.hasLoadedDockPaths = true
        writeQueue.async {
            let p = Process()
            p.executableURL = URL(fileURLWithPath: "/usr/bin/killall")
            p.arguments = ["Dock"]
            p.standardOutput = FileHandle.nullDevice
            p.standardError = FileHandle.nullDevice
            p.runAndWait()
        }
    }

    static func isInDock(_ space: IdentityProfileModel) -> Bool {
        if !shared.hasLoadedDockPaths {
            shared.refreshDockCacheAsync()
        }
        let targetPath = bundleURL(for: space).standardizedFileURL.path
        return shared.dockTilePaths.contains(targetPath)
    }

    static func addToDock(_ space: IdentityProfileModel) -> Bool {
        let app = bundleURL(for: space)
        guard FileManager.default.fileExists(atPath: app.path) else { return false }
        let targetPath = app.standardizedFileURL.path
        var apps = dockApps()
        if apps.contains(where: { tilePath($0) == targetPath }) {
            shared.dockTilePaths.insert(targetPath)
            shared.hasLoadedDockPaths = true
            return true
        }
        apps.append(["tile-data": ["file-data": ["_CFURLString": app.absoluteString, "_CFURLStringType": 15], "file-label": displayName(space)], "tile-type": "file-tile"])
        setDockApps(apps)
        return true
    }

    nonisolated private static func removeDockTileOffMain(for app: URL) {
        let targetPath = app.standardizedFileURL.path
        let apps = dockApps()
        let kept = apps.filter { tilePath($0) != targetPath }
        guard kept.count != apps.count else { return }
        CFPreferencesSetAppValue("persistent-apps" as CFString, kept as CFArray, dockDomain)
        CFPreferencesAppSynchronize(dockDomain)
        let updatedPaths = Set(kept.compactMap { tilePath($0) })
        DispatchQueue.main.async {
            shared.dockTilePaths = updatedPaths
            shared.hasLoadedDockPaths = true
        }
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/killall")
        p.arguments = ["Dock"]
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        p.runAndWait()
    }

    static func removeAllDockTiles() {
        let rootPrefix = folder.standardizedFileURL.path + "/"
        let apps = dockApps()
        let kept = apps.filter { !(tilePath($0)?.hasPrefix(rootPrefix) ?? false) }
        if kept.count != apps.count { setDockApps(kept) }
    }

    static func revealInFinder(_ space: IdentityProfileModel) {
        NSWorkspace.shared.activateFileViewerSelecting([bundleURL(for: space)])
    }
}
