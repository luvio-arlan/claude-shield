#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/toolchain.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cat > "$work/PurgeTest.swift" <<'SWIFT'
import Foundation

enum AegisCore {
    static func webkitPurgeQueue(ackUUID: String?) -> [String] { fatalError("no live queue") }
}

@main struct PurgeTest {
    @MainActor static func main() throws {
        let fm = FileManager.default
        let home = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
        let root = home.appendingPathComponent("Library/WebKit/com.local.claude.shield.aegis")
        let uuid = UUID(uuidString: "01deabcd-1234-4234-8234-123456abcdef")!
        func absent() -> Bool { AegisPurge.storeIsAbsent(uuid: uuid, home: home) }
        precondition(absent())
        for layout in ["WebsiteDataStore", "WebsiteData/DataStores"] {
            let base = root.appendingPathComponent(layout)
            for name in [uuid.uuidString, uuid.uuidString.lowercased()] {
                let store = base.appendingPathComponent(name)
                try fm.createDirectory(at: store, withIntermediateDirectories: true)
                precondition(!absent())
                try fm.removeItem(at: store)
                precondition(absent())
            }
            try fm.setAttributes([.posixPermissions: 0], ofItemAtPath: base.path)
            if !fm.isReadableFile(atPath: base.path) { precondition(!absent()) }
            try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: base.path)
            try fm.removeItem(at: base)
            try Data().write(to: base)
            precondition(!absent())
            try fm.removeItem(at: base)
            try fm.createSymbolicLink(atPath: base.path, withDestinationPath: "/tmp")
            precondition(!absent())
            try fm.removeItem(at: base)
        }
        print("WebKit purge fallback verified for both layouts, symlinks, and unreadable paths")
    }
}
SWIFT
swiftc -target "${TOOLCHAIN_ARCH}-apple-macos${AEGIS_MIN_MACOS}" \
  "$TOOLCHAIN_ROOT/browser/Sources/AegisPurge.swift" "$work/PurgeTest.swift" -o "$work/test"
"$work/test" "$work"
