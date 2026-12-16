import Cocoa

// MARK: - Main menu (standard macOS shortcuts; Edit items travel the responder chain)

@MainActor
enum AegisMenu {
    static func build(target: AegisAppDelegate, language: AegisUILanguage? = nil) -> NSMenu {
        let s = AegisStrings.of(language ?? AegisSettings.shared.uiLanguage)
        let main = NSMenu()
        main.addItem(submenu(appMenu(target, s: s)))
        main.addItem(submenu(fileMenu(target, s: s), title: s.menuFile))
        main.addItem(submenu(editMenu(target, s: s), title: s.menuEdit))
        main.addItem(submenu(viewMenu(target, s: s), title: s.menuView))
        main.addItem(submenu(historyMenu(target, s: s), title: s.menuHistory))
        let window = windowMenu(target, s: s)
        main.addItem(submenu(window, title: s.menuWindow))
        NSApp.windowsMenu = window
        return main
    }

    private static func submenu(_ menu: NSMenu, title: String? = nil) -> NSMenuItem {
        let item = NSMenuItem()
        if let title { menu.title = title }
        item.submenu = menu
        return item
    }

    private static func item(_ title: String, _ action: Selector?, _ key: String = "",
                             _ mods: NSEvent.ModifierFlags = .command, target: AnyObject? = nil, tag: Int = 0) -> NSMenuItem {
        let it = NSMenuItem(title: title, action: action, keyEquivalent: key)
        it.keyEquivalentModifierMask = mods
        it.target = target
        it.tag = tag
        return it
    }

    private static func appMenu(_ t: AegisAppDelegate, s: AegisStrings) -> NSMenu {
        let m = NSMenu(title: "Aegis")
        m.addItem(item(s.menuAboutAegis, #selector(NSApplication.orderFrontStandardAboutPanel(_:))))
        m.addItem(.separator())
        m.addItem(item(s.menuSettings, #selector(AegisAppDelegate.showSettings(_:)), ",", target: t))
        m.addItem(.separator())
        m.addItem(item(s.menuHideAegis, #selector(NSApplication.hide(_:)), "h"))
        m.addItem(item(s.menuHideOthers, #selector(NSApplication.hideOtherApplications(_:)), "h", [.command, .option]))
        m.addItem(item(s.menuShowAll, #selector(NSApplication.unhideAllApplications(_:))))
        m.addItem(.separator())
        m.addItem(item(s.menuQuitAegis, #selector(NSApplication.terminate(_:)), "q"))
        return m
    }

    private static func fileMenu(_ t: AegisAppDelegate, s: AegisStrings) -> NSMenu {
        let m = NSMenu()
        m.addItem(item(s.menuNewTab, #selector(AegisAppDelegate.newTab(_:)), "t", target: t))
        m.addItem(item(s.menuNewWindow, #selector(AegisAppDelegate.newWindow(_:)), "n", target: t))
        m.addItem(item(s.menuNewPrivateWindow, #selector(AegisAppDelegate.newPrivateWindow(_:)), "n", [.command, .shift], target: t))
        m.addItem(item(s.menuOpenLocation, #selector(AegisAppDelegate.openLocation(_:)), "l", target: t))
        m.addItem(.separator())
        m.addItem(item(s.menuCloseTab, #selector(AegisAppDelegate.closeTab(_:)), "w", target: t))
        m.addItem(item(s.menuCloseWindow, #selector(AegisAppDelegate.closeWindow(_:)), "w", [.command, .shift], target: t))
        m.addItem(item(s.menuReopenClosedTab, #selector(AegisAppDelegate.reopenClosedTab(_:)), "t", [.command, .shift], target: t))
        m.addItem(.separator())
        m.addItem(item(s.menuPrint, #selector(AegisAppDelegate.printPage(_:)), "p", target: t))
        return m
    }

    private static func editMenu(_ t: AegisAppDelegate, s: AegisStrings) -> NSMenu {
        let m = NSMenu()
        m.addItem(item(s.menuUndo, Selector(("undo:")), "z"))
        m.addItem(item(s.menuRedo, Selector(("redo:")), "z", [.command, .shift]))
        m.addItem(.separator())
        m.addItem(item(s.menuCut, #selector(NSText.cut(_:)), "x"))
        m.addItem(item(s.menuCopy, #selector(NSText.copy(_:)), "c"))
        m.addItem(item(s.menuPaste, #selector(NSText.paste(_:)), "v"))
        m.addItem(item(s.menuSelectAll, #selector(NSText.selectAll(_:)), "a"))
        m.addItem(.separator())
        m.addItem(item(s.menuFind, #selector(AegisAppDelegate.showFind(_:)), "f", target: t))
        m.addItem(item(s.menuFindNext, #selector(AegisAppDelegate.findNext(_:)), "g", target: t))
        m.addItem(item(s.menuFindPrevious, #selector(AegisAppDelegate.findPrevious(_:)), "g", [.command, .shift], target: t))
        return m
    }

    private static func viewMenu(_ t: AegisAppDelegate, s: AegisStrings) -> NSMenu {
        let m = NSMenu()
        m.addItem(item(s.menuReload, #selector(AegisAppDelegate.reloadPage(_:)), "r", target: t))
        m.addItem(item(s.menuStop, #selector(AegisAppDelegate.stopLoading(_:)), ".", target: t))
        m.addItem(.separator())
        m.addItem(item(s.menuActualSize, #selector(AegisAppDelegate.actualSizePage(_:)), "0", target: t))
        m.addItem(item(s.menuZoomIn, #selector(AegisAppDelegate.zoomInPage(_:)), "=", target: t))
        m.addItem(item(s.menuZoomOut, #selector(AegisAppDelegate.zoomOutPage(_:)), "-", target: t))
        m.addItem(.separator())
        m.addItem(item(s.menuDownloads, #selector(AegisAppDelegate.showDownloads(_:)), "l", [.command, .option], target: t))
        m.addItem(item(s.menuIdentityStatus, #selector(AegisAppDelegate.showIdentity(_:)), "i", [.command, .shift], target: t))
        m.addItem(item(s.menuOpenShield, #selector(AegisAppDelegate.openShield(_:)), target: t))
        m.addItem(.separator())
        m.addItem(item(s.menuFullScreen, #selector(NSWindow.toggleFullScreen(_:)), "f", [.command, .control]))
        return m
    }

    private static func historyMenu(_ t: AegisAppDelegate, s: AegisStrings) -> NSMenu {
        let m = NSMenu()
        m.addItem(item(s.menuBack, #selector(AegisAppDelegate.goBack(_:)), "[", target: t))
        m.addItem(item(s.menuForward, #selector(AegisAppDelegate.goForward(_:)), "]", target: t))
        m.addItem(item(s.menuHome, #selector(AegisAppDelegate.goHome(_:)), "h", [.command, .shift], target: t))
        m.addItem(.separator())
        m.addItem(item(s.menuToggleBookmark, #selector(AegisAppDelegate.toggleBookmark(_:)), "d", target: t))
        m.addItem(item(s.menuClearHistory, #selector(AegisAppDelegate.clearHistory(_:)), target: t))
        return m
    }

    private static func windowMenu(_ t: AegisAppDelegate, s: AegisStrings) -> NSMenu {
        let m = NSMenu()
        m.addItem(item(s.menuMinimize, #selector(NSWindow.performMiniaturize(_:)), "m"))
        m.addItem(item(s.menuZoomWindow, #selector(NSWindow.performZoom(_:))))
        m.addItem(.separator())
        m.addItem(item(s.menuNextTab, #selector(AegisAppDelegate.nextTab(_:)), "\t", .control, target: t))
        m.addItem(item(s.menuPreviousTab, #selector(AegisAppDelegate.previousTab(_:)), "\t", [.control, .shift], target: t))
        let altNext = item(s.menuNextTab, #selector(AegisAppDelegate.nextTab(_:)), "]", [.command, .shift], target: t)
        altNext.isAlternate = true
        m.addItem(altNext)
        let altPrev = item(s.menuPreviousTab, #selector(AegisAppDelegate.previousTab(_:)), "[", [.command, .shift], target: t)
        altPrev.isAlternate = true
        m.addItem(altPrev)
        for n in 1...9 {
            m.addItem(item(n == 9 ? s.menuLastTab : s.menuTabNumber(n),
                           #selector(AegisAppDelegate.selectTabByNumber(_:)), "\(n)", target: t, tag: n))
        }
        m.addItem(.separator())
        m.addItem(item(s.menuBringAllToFront, #selector(NSApplication.arrangeInFront(_:))))
        return m
    }
}
