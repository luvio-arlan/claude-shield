import Cocoa
import WebKit

@MainActor
enum AegisPurge {
    static var requestedHeadlessUUID: UUID? {
        let args = CommandLine.arguments
        guard let idx = args.firstIndex(of: "--purge-store"), idx + 1 < args.count else {
            return nil
        }
        return UUID(uuidString: args[idx + 1].trimmingCharacters(in: .whitespacesAndNewlines))
    }

    static func runHeadlessPurge(uuid: UUID) {
        NSApp.setActivationPolicy(.prohibited)
        // Touch default store first so WTF::RunLoop::main() is initialized before remove(forIdentifier:).
        _ = WKWebsiteDataStore.default()
        Task { @MainActor in
            // Bound headless purge so a hung WebKit XPC helper never leaks a zombie process.
            Task.detached {
                try? await Task.sleep(nanoseconds: 15_000_000_000)
                Foundation.exit(1)
            }
            let ok = await removeStore(uuid: uuid)
            if ok {
                _ = AegisCore.webkitPurgeQueue(ackUUID: uuid.uuidString.lowercased())
            }
            Foundation.exit(ok ? 0 : 1)
        }
    }

    static func drainPendingQueue(excluding activeUUIDString: String) {
        let activeLower = activeUUIDString.lowercased()
        Task { @MainActor in
            let queued = await Task.detached(priority: .utility) {
                AegisCore.webkitPurgeQueue(ackUUID: nil)
            }.value
            for raw in queued {
                let lower = raw.lowercased()
                guard lower != activeLower, let parsed = UUID(uuidString: lower) else { continue }
                let ok = await removeStore(uuid: parsed)
                if ok {
                    await Task.detached(priority: .utility) {
                        _ = AegisCore.webkitPurgeQueue(ackUUID: lower)
                    }.value
                }
            }
        }
    }

    private static func removeStore(uuid: UUID) async -> Bool {
        _ = WKWebsiteDataStore.default()
        do {
            try await WKWebsiteDataStore.remove(forIdentifier: uuid)
            return true
        } catch {
            return storeIsAbsent(uuid: uuid, home: FileManager.default.homeDirectoryForCurrentUser)
        }
    }

    static func storeIsAbsent(uuid: UUID, home: URL) -> Bool {
        let root = home.appendingPathComponent("Library/WebKit/com.local.claude.shield.aegis")
        var rootStat = stat()
        if lstat(root.path, &rootStat) == 0 && (rootStat.st_mode & S_IFMT) != S_IFDIR {
            return false
        }
        for layout in ["WebsiteDataStore", "WebsiteData/DataStores"] {
            let base = root.appendingPathComponent(layout)
            do {
                let names = try FileManager.default.contentsOfDirectory(atPath: base.path)
                if names.contains(where: { UUID(uuidString: $0) == uuid }) { return false }
            } catch let error as CocoaError where error.code == .fileReadNoSuchFile {
                continue
            } catch {
                return false
            }
        }
        return true
    }
}
