import Cocoa
import Darwin

unsetenv("TZ")
unsetenv("LANG")
unsetenv("LC_ALL")
AegisIdentityPin.pinLanguage()

MainActor.assumeIsolated {
    let app = NSApplication.shared
    app.setActivationPolicy(.regular)
    let delegate = AegisAppDelegate()
    app.delegate = delegate
    app.run()
}
