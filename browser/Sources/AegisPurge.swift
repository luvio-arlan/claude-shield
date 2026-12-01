import Cocoa
import WebKit

// MARK: - Headless & Startup WebKit Container Reclamation (Space Purify)
//
// `WKWebsiteDataStore(forIdentifier:)` is scoped strictly to the owning app's bundle ID
// (`com.local.claude.shield.aegis`), so Aegis itself executes `WKWebsiteDataStore.remove(forIdentifier:)`
// either via a silent `--purge-store <uuid>` invocation during Space Purify or asynchronously on startup.

@MainActor
enum AegisPurge {
    /// Returns the UUID passed via `--purge-store <uuid>` if Aegis was invoked in headless purge mode.
    static var requestedHeadlessUUID: UUID? {
        let args = CommandLine.arguments
        guard let idx = args.firstIndex(of: "--purge-store"), idx + 1 < args.count else {
            return nil
        }
        return UUID(uuidString: args[idx + 1].trimmingCharacters(in: .whitespacesAndNewlines))
    }

    /// Silent zero-window purge mode invoked by Rust core during Space Purify.
    static func runHeadlessPurge(uuid: UUID) {
        NSApp.setActivationPolicy(.prohibited)
        // Initialize WebKit2's main RunLoop before calling `WKWebsiteDataStore.remove(forIdentifier:)`.
        // Without touching an instance first, WebKit's IO completion callback dispatches onto an
        // uninitialized `WTF::RunLoop::main()` and SIGSEGVs on macOS 14–27.
        _ = WKWebsiteDataStore.default()
        Task { @MainActor in
            let ok = await removeStore(uuid: uuid)
            if ok {
                _ = AegisCore.webkitPurgeQueue(ackUUID: uuid.uuidString.lowercased())
            }
            Foundation.exit(ok ? 0 : 1)
        }
    }

    /// Reclaims any queued old WebKit stores in the background after Aegis opens a new session.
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
            // If the store did not exist on disk (e.g. never opened), WebKit may report an error;
            // verify the store directory is genuinely absent before marking reclaimed.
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
