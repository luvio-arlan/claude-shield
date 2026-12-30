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
let isHeadlessPurge = CommandLine.arguments.contains("--purge-store")
if !isHeadlessPurge {
    AegisIdentityPin.pinLanguage()
}

MainActor.assumeIsolated {
    if isHeadlessPurge && AegisPurge.requestedHeadlessUUID == nil {
        Foundation.exit(1)
    }
    let app = NSApplication.shared
    app.setActivationPolicy(isHeadlessPurge ? .prohibited : .regular)
    let delegate = AegisAppDelegate()
    app.delegate = delegate
    app.run()
}
