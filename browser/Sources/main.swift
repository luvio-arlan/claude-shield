import Cocoa
import Darwin

for key in [
    "TZ", "LANG", "LANGUAGE", "LC_ALL", "LC_CTYPE", "LC_NUMERIC", "LC_TIME",
    "LC_COLLATE", "LC_MONETARY", "LC_MESSAGES", "LC_PAPER", "LC_NAME",
    "LC_ADDRESS", "LC_TELEPHONE", "LC_MEASUREMENT", "LC_IDENTIFICATION",
] {
    unsetenv(key)
}
NSTimeZone.resetSystemTimeZone()
AegisIdentityPin.pinLanguage()

MainActor.assumeIsolated {
    let app = NSApplication.shared
    app.setActivationPolicy(AegisPurge.requestedHeadlessUUID != nil ? .prohibited : .regular)
    let delegate = AegisAppDelegate()
    app.delegate = delegate
    app.run()
}
