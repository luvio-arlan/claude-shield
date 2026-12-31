#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/toolchain.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cat > "$work/StoreTest.swift" <<'SWIFT'
import Foundation

enum AegisSession {
    static let directory = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
}
enum AegisAddress {
    static func directURLIfHostLike(_ input: String) -> URL? { URL(string: input) }
}
struct AegisTab {
    let id: UUID
    let title: String
    let isStartPage: Bool
    let sessionURL: URL?
}
struct AegisStrings {
    static let current = Self()
    func suggestionDirectURL(_ input: String) -> String { input }
    func suggestionSearchWith(_ input: String) -> String { input }
    func suggestionSwitchTab(_ input: String) -> String { input }
    func suggestionBookmark(_ input: String) -> String { input }
    func suggestionFavorite(_ input: String) -> String { input }
    func builtinFavoriteTitle(_ item: AegisFavorite) -> String { item.title }
}

@main struct StoreTest {
    @MainActor static func main() throws {
        let store = AegisStore.shared
        let fm = FileManager.default
        let fixture = #"{"searchEngine":"bing","favorites":[],"bookmarks":[{"url":"https://example.com","title":"saved","addedAt":1}],"history":[]}"#
        let valid = Data(fixture.utf8)
        let corrupt = Data(fixture.replacingOccurrences(of: "[]}", with: "null}").utf8)
        let visit = URL(string: "https://example.org")!
        func path(_ name: String) throws -> URL {
            let dir = AegisSession.directory.appendingPathComponent("profiles/" + name)
            try fm.createDirectory(at: dir, withIntermediateDirectories: true)
            return dir.appendingPathComponent("store.json")
        }

        let fresh = try path("fresh")
        store.load(profileID: "fresh")
        store.recordVisit(url: visit, title: "first")
        store.flushSaveSync()
        precondition(fm.fileExists(atPath: fresh.path))

        for name in ["valid", "override", "corrupt", "denied", "unreadable"] {
            let dst = try path(name)
            let bytes = name == "corrupt" ? corrupt : valid
            if name == "unreadable" {
                try fm.createDirectory(at: dst, withIntermediateDirectories: false)
            } else {
                try bytes.write(to: dst)
            }
            if name == "denied" {
                try fm.setAttributes([.posixPermissions: 0], ofItemAtPath: dst.path)
                if fm.isReadableFile(atPath: dst.path) { continue } // Privileged test host
            }
            store.load(profileID: name)
            store.recordVisit(url: visit, title: "early")
            if name == "override" { store.setSearchEngine(.google) }
            store.flushSaveSync()
            precondition(store.loadFailed == (name != "valid" && name != "override"))
            if name == "valid" || name == "override" {
                let expected: AegisSearchEngine = name == "override" ? .google : .bing
                precondition(store.searchEngine == expected && store.bookmarks.first?.title == "saved")
                let saved = try JSONSerialization.jsonObject(with: Data(contentsOf: dst)) as? [String: Any]
                precondition(saved?["searchEngine"] as? String == expected.rawValue)
                precondition((saved?["bookmarks"] as? [Any])?.count == 1)
                continue
            }
            if name == "denied" {
                try fm.setAttributes([.posixPermissions: 0o600], ofItemAtPath: dst.path)
            }
            store.recordVisit(url: visit, title: "after error")
            store.flushSaveSync()
            if name == "unreadable" {
                precondition(tryIsDirectory(dst))
                try fm.removeItem(at: dst)
            } else {
                let untouched = try Data(contentsOf: dst)
                precondition(untouched == bytes)
            }
            try valid.write(to: dst)
            store.retryLoad()
            store.recordVisit(url: visit, title: "retry")
            store.flushSaveSync()
            precondition(store.searchEngine == .bing && store.bookmarks.first?.title == "saved")
        }
        let previous = store.history
        for raw in ["https://example.com/oauth", "https://example.com/?code=secret",
                    "https://example.com/#access_token=x", "http://localhost:8000/callback"] {
            store.recordVisit(url: URL(string: raw)!, title: "secret")
        }
        precondition(store.history == previous)
        print("Aegis store load, early edits, failed read protection and retry passed")
    }

    static func tryIsDirectory(_ url: URL) -> Bool {
        (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true
    }
}
SWIFT

swiftc -target "${TOOLCHAIN_ARCH}-apple-macos${AEGIS_MIN_MACOS}" \
  "$TOOLCHAIN_ROOT/browser/Sources/AegisStore.swift" "$work/StoreTest.swift" -o "$work/test"
"$work/test" "$work"
