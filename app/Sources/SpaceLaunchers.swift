import Cocoa

// MARK: - Legacy 身份空间 Launchpad shortcut cleanup
//
// Earlier versions generated unsigned shell-script `.app` wrappers under
// `~/Applications/Claude Shield 空间/Claude · <name>.app`, which polluted Launchpad and
// were silently skipped by modern macOS LaunchServices. We now retire those bundles
// cleanly at startup without touching any third-party apps.

enum SpaceLaunchers {
    static let spaceIDKey = "ClaudeShieldSpaceID"

    private static let cleanupQueue = DispatchQueue(label: "com.local.claude.shield.space-launchers-cleanup", qos: .utility)
    private static let dockDomain = "com.apple.dock" as CFString
    private static let lsregisterPath = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"

    static var folder: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Applications", isDirectory: true)
            .appendingPathComponent("Claude Shield 空间", isDirectory: true)
    }

    static func cleanupLegacyLaunchers() {
        let dir = folder
        cleanupQueue.async {
            removeDockTilesSync(under: dir)
            let fm = FileManager.default
            guard fm.fileExists(atPath: dir.path) else { return }
            let entries = (try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil)) ?? []
            for url in entries where url.pathExtension == "app" {
                let info = NSDictionary(contentsOf: url.appendingPathComponent("Contents/Info.plist"))
                guard (info?[spaceIDKey] as? String) != nil else { continue }
                if fm.isExecutableFile(atPath: lsregisterPath) {
                    let proc = Process()
                    proc.executableURL = URL(fileURLWithPath: lsregisterPath)
                    proc.arguments = ["-u", url.path]
                    proc.standardOutput = FileHandle.nullDevice
                    proc.standardError = FileHandle.nullDevice
                    proc.runAndWait()
                }
                if (try? fm.removeItem(at: url)) != nil {
                    NSWorkspace.shared.noteFileSystemChanged(url.path)
                }
            }
            if (try? fm.contentsOfDirectory(atPath: dir.path))?.isEmpty == true {
                if (try? fm.removeItem(at: dir)) != nil {
                    NSWorkspace.shared.noteFileSystemChanged(dir.path)
                }
            }
        }
    }

    static func removeAllDockTiles() {
        let dir = folder
        cleanupQueue.async {
            removeDockTilesSync(under: dir)
        }
    }

    private static func tilePath(_ tile: [String: Any]) -> String? {
        guard let raw = ((tile["tile-data"] as? [String: Any])?["file-data"] as? [String: Any])?["_CFURLString"] as? String,
              !raw.isEmpty else { return nil }
        if let url = URL(string: raw), url.isFileURL {
            return url.standardizedFileURL.path
        }
        return URL(fileURLWithPath: raw).standardizedFileURL.path
    }

    private static func removeDockTilesSync(under dir: URL) {
        CFPreferencesAppSynchronize(dockDomain)
        let apps = (CFPreferencesCopyAppValue("persistent-apps" as CFString, dockDomain) as? [[String: Any]]) ?? []
        let rootPrefix = dir.standardizedFileURL.path + "/"
        let kept = apps.filter { !(tilePath($0)?.hasPrefix(rootPrefix) ?? false) }
        guard kept.count != apps.count else { return }
        CFPreferencesSetAppValue("persistent-apps" as CFString, kept as CFArray, dockDomain)
        CFPreferencesAppSynchronize(dockDomain)
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/killall")
        p.arguments = ["Dock"]
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        p.runAndWait()
    }
}
