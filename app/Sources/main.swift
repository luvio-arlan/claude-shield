import Cocoa

// Claude Shield is the control panel, not a Claude client: every time it shows (防护记录, 巡检,
// 系统防火墙 verified_at, Rust `chrono::Local`) must be the user's own macOS clock. A `TZ` pinned
// for Claude Code in the shell profile leaks in when the app is started via `open` from a
// terminal, so drop it before anything reads the time zone. Claude Desktop (guard.rs) and Aegis
// (AegisEngine) receive the exit-region time zone explicitly and never rely on this inheritance.
unsetenv("TZ")
NSTimeZone.resetSystemTimeZone()

MainActor.assumeIsolated {
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    let delegate = AppDelegate()
    app.delegate = delegate
    app.run()
}
