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
            let dir = FileManager.default.homeDirectoryForCurrentUser
                .appendingPathComponent("Library/WebKit/com.local.claude.shield.aegis/WebsiteData/DataStores", isDirectory: true)
                .appendingPathComponent(uuid.uuidString, isDirectory: true)
            let dirLower = FileManager.default.homeDirectoryForCurrentUser
                .appendingPathComponent("Library/WebKit/com.local.claude.shield.aegis/WebsiteData/DataStores", isDirectory: true)
                .appendingPathComponent(uuid.uuidString.lowercased(), isDirectory: true)
            let fm = FileManager.default
            return !fm.fileExists(atPath: dir.path) && !fm.fileExists(atPath: dirLower.path)
        }
    }
}
