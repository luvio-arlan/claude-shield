import XCTest
@testable import ClaudeShieldMobile

final class OneTapAndCopyTests: XCTestCase {
    func testSubscriptionHostNeverRendersTokenOrCredentials() {
        XCTAssertEqual(subscriptionHost("https://sub.example.com/api/v1/client/subscribe?token=SECRET"), "sub.example.com")
        XCTAssertEqual(subscriptionHost("https://user:pass@airport.example.org:8443/link"), "airport.example.org:8443")
        XCTAssertEqual(subscriptionHost("  "), "")
        XCTAssertEqual(subscriptionHost(nil), "")
    }

    func testPlaceholderSerialIsNeverShownAsANumber() {
        let placeholder = MobileGuardianSerialStore.placeholderSerial
        XCTAssertEqual(guardianSerialLabel(placeholder, syncing: true), "编号领取中")
        XCTAssertEqual(guardianSerialLabel(placeholder, syncing: false), "编号待领取")
        XCTAssertEqual(guardianSerialLabel("NO.0042", syncing: true), "NO.0042")
    }

    func testLocalSerialDefaultsToFounder() async {
        let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("cs-ios-serial-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: tmp) }
        let store = MobileGuardianSerialStore(baseDir: tmp)
        let serial = await store.ensureSerialFormatted()
        XCTAssertEqual(serial, "NO.0001")
    }

    func testTimezoneCityUsesChineseCityNames() {
        XCTAssertEqual(timezoneCity("Asia/Shanghai"), "上海")
        XCTAssertEqual(timezoneCity("America/Los_Angeles"), "洛杉矶")
        XCTAssertEqual(timezoneCity("America/Argentina/Buenos_Aires"), "Buenos Aires")
        XCTAssertEqual(timezoneCity(nil), "未知")
    }

    func testManagedProfileClientsAreClashFamilyOnly() {
        XCTAssertEqual(LocalIOSProxyDetector.managedProfileAppIds, ["stash", "clash"])
    }
}
