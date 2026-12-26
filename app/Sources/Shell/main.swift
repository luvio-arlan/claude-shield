import Cocoa
import Darwin

signal(SIGPIPE, SIG_IGN)
unsetenv("TZ")
NSTimeZone.resetSystemTimeZone()

MainActor.assumeIsolated {
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    let delegate = AppDelegate()
    app.delegate = delegate
    app.run()
}
