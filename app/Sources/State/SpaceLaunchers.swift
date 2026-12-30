import Cocoa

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

    private static let legacyCleanupDoneKey = "didCleanupLegacySpaceLaunchers_v11"

    static func cleanupLegacyLaunchers() {
        let dir = folder
        if UserDefaults.standard.bool(forKey: legacyCleanupDoneKey), !FileManager.default.fileExists(atPath: dir.path) {
            return
        }
        cleanupQueue.async {
            removeDockTilesSync(under: dir)
            let fm = FileManager.default
            if !fm.fileExists(atPath: dir.path) {
                UserDefaults.standard.set(true, forKey: legacyCleanupDoneKey)
                return
            }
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
            if !fm.fileExists(atPath: dir.path) {
                UserDefaults.standard.set(true, forKey: legacyCleanupDoneKey)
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
