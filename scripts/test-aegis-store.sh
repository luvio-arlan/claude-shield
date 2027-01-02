#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/toolchain.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# Compile the production URL policy, session store and download metadata.
# Only the session root is redirected into the private temporary test folder.
{
  echo "import Foundation"
  echo "import Darwin"
  echo "extension AegisTab {"
  awk '/nonisolated static func canonicalPrivateKey/,/^}$/' "$TOOLCHAIN_ROOT/browser/Sources/AegisTab.swift"
  awk '/^enum AegisSession \{/,/^}$/ {
      if (/static var directory:/) {
          print "    static let directory = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)"
          redirect = 1
      } else if (redirect) {
          if (/^    }/) redirect = 0
      } else print
  }' "$TOOLCHAIN_ROOT/browser/Sources/AegisWindowController.swift"
  awk '/^struct AegisDownloadRecord:/,/^}$/' "$TOOLCHAIN_ROOT/browser/Sources/AegisDownloadsPopover.swift"
  awk '/^enum AegisAddress \{/,/^}$/' "$TOOLCHAIN_ROOT/browser/Sources/AegisWindowModel.swift"
} > "$work/Profile.swift"

cat > "$work/StoreTest.swift" <<'SWIFT'
import Foundation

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
        precondition(AegisSession.directory.path == CommandLine.arguments[1])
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

        store.removeFavorite(id: "google")
        let custom = (1...4).map { "https://example.org/\($0)" }
        for raw in custom { precondition(store.addFavorite(title: "Saved", rawURL: raw) == .added) }
        store.restoreDefaultFavorites()
        precondition(Set(custom).isSubset(of: store.favorites.map(\.url)), "Restoring defaults lost user shortcuts")
        store.flushSaveSync()
        store.load(profileID: "away")
        store.load(profileID: "fresh")
        store.removeFavorite(id: "docs")
        store.recordVisit(url: visit, title: "second")
        store.flushSaveSync()
        precondition(!store.favorites.contains { $0.id == "docs" }, "A pending read resurrected a removed shortcut")
        precondition(Set(custom).isSubset(of: store.favorites.map(\.url)))
        precondition(store.history.first?.visitCount == 2, "Pending read lost previous visits")

        let oversized = try path("oversized")
        var snapshot = try JSONSerialization.jsonObject(with: valid) as! [String: Any]
        snapshot["history"] = (0...310).map { i in
            ["url": "https://example.org/\(i)", "title": "History", "visitCount": 1, "lastVisited": 1] as [String: Any]
        }
        try JSONSerialization.data(withJSONObject: snapshot).write(to: oversized)
        store.load(profileID: "oversized")
        let deadline = Date().addingTimeInterval(2)
        while store.searchEngine != .bing && Date() < deadline { RunLoop.main.run(until: Date().addingTimeInterval(0.01)) }
        store.flushSaveSync()
        precondition(store.history.count == 300 && store.history.last?.url == "https://example.org/299")
        let bounded = try JSONSerialization.jsonObject(with: Data(contentsOf: oversized)) as! [String: Any]
        precondition((bounded["history"] as? [Any])?.count == 300)

        let retry = try path("retry")
        try corrupt.write(to: retry)
        store.load(profileID: "retry")
        store.setSearchEngine(.perplexity)
        store.flushSaveSync()
        precondition(store.loadFailed)
        try valid.write(to: retry)
        store.retryLoad()
        store.flushSaveSync()
        precondition(store.searchEngine == .perplexity && store.bookmarks.first?.title == "saved")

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
                    "https://example.com/#access_token=x", "http://localhost:8000/callback",
                    "http://10.1.2.3/", "https://host.local", "file:///private/file",
                    "https://user:private@example.com/", "https://example.com/reset-password/abc"] {
            store.recordVisit(url: URL(string: raw)!, title: "secret")
        }
        precondition(store.history == previous)
        let auto = store.suggestions(for: "example.org", openTabs: [], includeSaved: false)
        precondition(auto.count == 1)
        let legacy = AegisSession.directory.appendingPathComponent("session.json")
        let transient = ["https://example.org/login", "https://example.com/?access_token=private",
                         "https://example.org/sso", "https://example.org/auth%2Fprivate",
                         "http://printer.local/", "https://example.org/#private", "file:///tmp/private"]
        try JSONSerialization.data(withJSONObject: ["windows": [transient + [visit.absoluteString]]]).write(to: legacy)
        precondition(AegisSession.load(profileID: "primary") == [[visit]])
        let cleaned = try String(contentsOf: legacy, encoding: .utf8)
        precondition(!cleaned.contains("private") && !cleaned.contains("login"))
        let excluded = transient.map { URL(string: $0)! }
        let docs = visit.appendingPathComponent("docs")
        AegisSession.save([excluded, [visit] + excluded + [docs], [], [docs]], profileID: "work")
        AegisSession.save([excluded, [visit]], profileID: "other", sync: true)
        // The synchronous write drains the queue. Inspect both files before load can sanitize them.
        func savedWindows(_ profile: String) throws -> [[String]] {
            let data = try Data(contentsOf: AegisSession.fileURL(for: profile))
            let snapshot = try JSONDecoder().decode([String: [[String]]].self, from: data)
            return snapshot["windows"]!
        }
        let workWindows = try savedWindows("work")
        let otherWindows = try savedWindows("other")
        precondition(workWindows == [[visit.absoluteString, docs.absoluteString], [docs.absoluteString]])
        precondition(otherWindows == [[visit.absoluteString]])
        let expectedSession = [[visit, docs], [docs]]
        precondition(AegisSession.load(profileID: "work") == expectedSession)
        let workURL = AegisSession.fileURL(for: "work")
        let attrs = try fm.attributesOfItem(atPath: workURL.path)
        precondition((attrs[.posixPermissions] as? NSNumber)?.intValue == 0o600)
        precondition(AegisSession.load(profileID: "../work") == nil)
        AegisSession.save([excluded], profileID: "../work", sync: true)
        precondition(AegisSession.load(profileID: "work") == expectedSession)

        let linked = AegisSession.fileURL(for: "sibling").deletingLastPathComponent()
        try fm.createSymbolicLink(at: linked, withDestinationURL: workURL.deletingLastPathComponent())
        precondition(AegisSession.load(profileID: "sibling") == nil)
        AegisSession.save([], profileID: "sibling", sync: true)
        precondition(AegisSession.load(profileID: "work") == expectedSession)
        let alias = try path("alias")
        try fm.createSymbolicLink(at: alias, withDestinationURL: fresh)
        store.load(profileID: "alias")
        store.recordVisit(url: visit, title: "ignore")
        store.flushSaveSync()
        precondition(store.loadFailed)
        let aliasTarget = try fm.destinationOfSymbolicLink(atPath: alias.path)
        precondition(aliasTarget == fresh.path)

        let first = NSObject(), second = NSObject()
        let owner = ObjectIdentifier(first)
        let record = AegisDownloadRecord(id: UUID(), filename: "report", destinationPath: "/tmp/report",
            sourceURL: transient[1], sourceHost: "example.com", totalBytes: 1, receivedBytes: 0,
            status: .failed, errorMessage: transient[1], startedAt: Date(), finishedAt: nil)
        let downloads = AegisProfileFiles.file("downloads.json", profileID: "fresh")
        precondition(AegisDownloadRecord.readHistory(from: downloads) == [])
        try AegisProfileFiles.write(Data("{".utf8), to: downloads)
        precondition(AegisDownloadRecord.readHistory(from: downloads) == nil)
        try AegisProfileFiles.write(try JSONEncoder().encode([record]), to: downloads)
        precondition(AegisDownloadRecord.readHistory(from: downloads) == [record])
        precondition(record.sanitizedForHistory().sourceURL == nil)
        let encoded = try JSONEncoder().encode(record.sanitizedForHistory())
        precondition(!String(decoding: encoded, as: UTF8.self).contains("private"))
        precondition(record.isVisible(privateRecord: true, owner: owner, privateViewer: owner))
        precondition(!record.isVisible(privateRecord: true, owner: owner, privateViewer: ObjectIdentifier(second)))
        precondition(!record.isVisible(privateRecord: true, owner: owner, privateViewer: nil))
        precondition(!record.isVisible(privateRecord: false, owner: nil, privateViewer: owner))
        print("Aegis store, session filtering, private downloads, link isolation, read failures and retry passed")
    }

    static func tryIsDirectory(_ url: URL) -> Bool {
        (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true
    }
}
SWIFT

swiftc -target "${TOOLCHAIN_ARCH}-apple-macos${AEGIS_MIN_MACOS}" \
  "$TOOLCHAIN_ROOT/browser/Sources/AegisProfileFiles.swift" "$work/Profile.swift" \
  "$TOOLCHAIN_ROOT/browser/Sources/AegisStore.swift" "$work/StoreTest.swift" -o "$work/test"
"$work/test" "$work"
