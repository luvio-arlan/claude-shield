import Cocoa

// Aegis — the native, isolated browser of the Claude Shield suite.
// Pin the engine language BEFORE AppKit/WebKit initialise: it drives navigator.language,
// the Intl default locale and Date strings in every web process (verified on macOS 27).
AegisIdentityPin.pinLanguage()

MainActor.assumeIsolated {
    let app = NSApplication.shared
    app.setActivationPolicy(.regular)
    let delegate = AegisAppDelegate()
    app.delegate = delegate
    app.run()
}
