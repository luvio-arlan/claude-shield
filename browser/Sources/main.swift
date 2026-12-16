import Cocoa
import Darwin

unsetenv("TZ")
unsetenv("LANG")
unsetenv("LC_ALL")
AegisIdentityPin.pinLanguage()

MainActor.assumeIsolated {
    let app = NSApplication.shared
    app.setActivationPolicy(AegisPurge.requestedHeadlessUUID != nil ? .prohibited : .regular)
    let delegate = AegisAppDelegate()
    app.delegate = delegate
    app.run()
}
