import Cocoa
import Darwin

// Aegis — the native, isolated browser of the Claude Shield suite.
// Drop shell-inherited TZ/LANG/LC_ALL so the engine pins control locale/timezone cleanly,
// then pin the engine language BEFORE AppKit/WebKit initialise (drives navigator.language,
// Intl default locale and Date strings in every web process).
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
