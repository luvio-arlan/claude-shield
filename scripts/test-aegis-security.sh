#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/toolchain.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# Extract real production helpers verbatim from browser/Sources into standalone test module.
{
  echo "import Foundation"
  echo "import Darwin"
  echo "enum AegisTab {"
  awk '/nonisolated static func canonicalPrivateKey/,/^}$/' "$TOOLCHAIN_ROOT/browser/Sources/AegisTab.swift"
} > "$work/AegisTabHelpers.swift"

{
  echo "import Foundation"
  echo "enum AegisSearchEngine { case google; func searchURL(for q: String) -> URL? { URL(string: \"https://www.google.com/search?q=\\(q)\") } }"
  awk '/^enum AegisAddress \{/,/^}$/' "$TOOLCHAIN_ROOT/browser/Sources/AegisWindowModel.swift"
} > "$work/AegisAddressHelpers.swift"

cat > "$work/SecurityTest.swift" <<'SWIFT'
import Foundation
import WebKit

@main struct SecurityTest {
    @MainActor static func main() {
        // 1) AegisTab.isPrivateOrLoopbackHost covers IPv4, IPv6, NAT64, CGNAT, RFC 6890 192.0.0.0/24, mapped IPv4.
        for bad in [
            "localhost", "LOCALHOST.", "foo.localhost", "printer.local",
            "127.0.0.1", "127.1", "0.0.0.0", "10.0.0.1", "172.16.0.1", "192.168.1.1",
            "192.0.0.1", "169.254.169.254", "100.64.0.1", "198.18.0.1", "224.0.0.1",
            "::1", "::", "[::1]", "::ffff:127.0.0.1", "::ffff:192.168.1.1", "::7f00:1",
            "fe80::1", "fc00::1", "fd12::1", "ff02::1", "64:ff9b::127.0.0.1", "64:ff9b:1::1"
        ] {
            precondition(AegisTab.isPrivateOrLoopbackHost(bad), "must block private host: \(bad)")
        }
        for pub in ["claude.ai", "1.1.1.1", "8.8.8.8", "192.0.2.1", "2606:4700:4700::1111"] {
            precondition(!AegisTab.isPrivateOrLoopbackHost(pub), "must allow public host: \(pub)")
        }

        precondition(AegisTab.canAutoSave(URL(string: "https://example.com/docs")!))
        for blocked in ["https://example.com/%6cogin", "https://example.com/auth/session",
                        "https://example.org/sso", "https://example.org/auth", "https://example.org/auth%2Fsession",
                        "https://example.com/?value", "https://example.com/#fragment",
                        "https://guest:secret@example.com", "http://192.168.1.1", "file:///tmp/file"] {
            precondition(!AegisTab.canAutoSave(URL(string: blocked)!))
        }
        // 2) Canonical private URL key matches typed `http://localhost:3000` with WebKit's `http://localhost:3000/`.
        let typed = URL(string: "http://LOCALHOST:3000")!
        let normalized = URL(string: "http://localhost:3000/")!
        let otherPort = URL(string: "http://localhost:3001/")!
        precondition(AegisTab.canonicalPrivateKey(typed) == AegisTab.canonicalPrivateKey(normalized))
        precondition(AegisTab.canonicalPrivateKey(typed) != AegisTab.canonicalPrivateKey(otherPort))

        // 3) AegisAddress directURLIfHostLike handles localhost, IPv4, public domains, and plain search queries.
        precondition(AegisAddress.directURLIfHostLike("localhost:3000")?.absoluteString == "http://localhost:3000")
        precondition(AegisAddress.directURLIfHostLike("127.0.0.1:8080/health")?.absoluteString == "http://127.0.0.1:8080/health")
        precondition(AegisAddress.directURLIfHostLike("claude.ai")?.absoluteString == "https://claude.ai")
        precondition(AegisAddress.directURLIfHostLike("how to use claude") == nil)
        for input in ["example.org?key=private", "example.org#section", "example.org:8443?key=x"] {
            precondition(AegisAddress.resolve(input)?.host == "example.org", "Do not send typed URLs to search")
        }
        precondition(AegisAddress.resolve("localhost?code=x")?.host == "localhost")
        precondition(AegisAddress.resolve("[::1]?code=x")?.scheme == "http")
        precondition(AegisAddress.directURLIfHostLike("example.org words") == nil)

        // 4) AegisTimezone legacy synonym canonicalization.
        precondition(AegisTimezone.same("Asia/Saigon", "Asia/Ho_Chi_Minh"))
        precondition(AegisTimezone.same("Europe/Kiev", "Europe/Kyiv"))
        precondition(AegisTimezone.same("Etc/UTC", "GMT"))
        precondition(!AegisTimezone.same("America/Los_Angeles", "America/New_York"))
        precondition(!AegisTimezone.same("", ""))

        // 5) AegisEngine fail-closed configure rejects malformed UUIDs.
        precondition(!AegisEngine.shared.configure(timezone: "America/Los_Angeles", proxyPort: 17897, storeUUIDString: "not-a-uuid"))

        print("Aegis security invariants (private hosts, canonical keys, address parsing, timezone aliases, fail-closed UUID) passed")
    }
}
SWIFT

swiftc -target "${TOOLCHAIN_ARCH}-apple-macos${AEGIS_MIN_MACOS}" \
  -framework Cocoa -framework WebKit -framework Network \
  "$TOOLCHAIN_ROOT/browser/Sources/AegisEngine.swift" \
  "$work/AegisTabHelpers.swift" \
  "$work/AegisAddressHelpers.swift" \
  "$work/SecurityTest.swift" \
  -o "$work/test"
"$work/test"
