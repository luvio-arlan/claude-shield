import Cocoa

// MARK: - Main menu (standard macOS shortcuts; Edit items travel the responder chain)

@MainActor
enum AegisMenu {
    static func build(target: AegisAppDelegate) -> NSMenu {
        let main = NSMenu()
        main.addItem(submenu(appMenu()))
        main.addItem(submenu(fileMenu(target), title: "文件"))
        main.addItem(submenu(editMenu(target), title: "编辑"))
        main.addItem(submenu(viewMenu(target), title: "显示"))
        main.addItem(submenu(historyMenu(target), title: "历史记录"))
        let window = windowMenu(target)
        main.addItem(submenu(window, title: "窗口"))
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

    private static func appMenu() -> NSMenu {
        let m = NSMenu(title: "Aegis")
        m.addItem(item("关于 Aegis", #selector(NSApplication.orderFrontStandardAboutPanel(_:))))
        m.addItem(.separator())
        m.addItem(item("隐藏 Aegis", #selector(NSApplication.hide(_:)), "h"))
        m.addItem(item("隐藏其他", #selector(NSApplication.hideOtherApplications(_:)), "h", [.command, .option]))
        m.addItem(item("全部显示", #selector(NSApplication.unhideAllApplications(_:))))
        m.addItem(.separator())
        m.addItem(item("退出 Aegis", #selector(NSApplication.terminate(_:)), "q"))
        return m
    }

    private static func fileMenu(_ t: AegisAppDelegate) -> NSMenu {
        let m = NSMenu()
        m.addItem(item("新建标签页", #selector(AegisAppDelegate.newTab(_:)), "t", target: t))
        m.addItem(item("新建窗口", #selector(AegisAppDelegate.newWindow(_:)), "n", target: t))
        m.addItem(item("新建无痕窗口", #selector(AegisAppDelegate.newPrivateWindow(_:)), "n", [.command, .shift], target: t))
        m.addItem(item("打开网址…", #selector(AegisAppDelegate.openLocation(_:)), "l", target: t))
        m.addItem(.separator())
        m.addItem(item("关闭标签页", #selector(AegisAppDelegate.closeTab(_:)), "w", target: t))
        m.addItem(item("关闭窗口", #selector(AegisAppDelegate.closeWindow(_:)), "w", [.command, .shift], target: t))
        m.addItem(item("重新打开关闭的标签页", #selector(AegisAppDelegate.reopenClosedTab(_:)), "t", [.command, .shift], target: t))
        m.addItem(.separator())
        m.addItem(item("打印…", #selector(AegisAppDelegate.printPage(_:)), "p", target: t))
        return m
    }

    private static func editMenu(_ t: AegisAppDelegate) -> NSMenu {
        let m = NSMenu()
        m.addItem(item("撤销", Selector(("undo:")), "z"))
        m.addItem(item("重做", Selector(("redo:")), "z", [.command, .shift]))
        m.addItem(.separator())
        m.addItem(item("剪切", #selector(NSText.cut(_:)), "x"))
        m.addItem(item("拷贝", #selector(NSText.copy(_:)), "c"))
        m.addItem(item("粘贴", #selector(NSText.paste(_:)), "v"))
        m.addItem(item("全选", #selector(NSText.selectAll(_:)), "a"))
        m.addItem(.separator())
        m.addItem(item("查找…", #selector(AegisAppDelegate.showFind(_:)), "f", target: t))
        m.addItem(item("查找下一个", #selector(AegisAppDelegate.findNext(_:)), "g", target: t))
        m.addItem(item("查找上一个", #selector(AegisAppDelegate.findPrevious(_:)), "g", [.command, .shift], target: t))
        return m
    }

    private static func viewMenu(_ t: AegisAppDelegate) -> NSMenu {
        let m = NSMenu()
        m.addItem(item("重新加载", #selector(AegisAppDelegate.reloadPage(_:)), "r", target: t))
        m.addItem(item("停止", #selector(AegisAppDelegate.stopLoading(_:)), ".", target: t))
        m.addItem(.separator())
        m.addItem(item("实际大小", #selector(AegisAppDelegate.actualSizePage(_:)), "0", target: t))
        m.addItem(item("放大", #selector(AegisAppDelegate.zoomInPage(_:)), "=", target: t))
        m.addItem(item("缩小", #selector(AegisAppDelegate.zoomOutPage(_:)), "-", target: t))
        m.addItem(.separator())
        m.addItem(item("下载记录", #selector(AegisAppDelegate.showDownloads(_:)), "l", [.command, .option], target: t))
        m.addItem(item("身份与保护状态", #selector(AegisAppDelegate.showIdentity(_:)), "i", [.command, .shift], target: t))
        m.addItem(item("打开 Claude Shield", #selector(AegisAppDelegate.openShield(_:)), target: t))
        m.addItem(.separator())
        m.addItem(item("进入全屏幕", #selector(NSWindow.toggleFullScreen(_:)), "f", [.command, .control]))
        return m
    }

    private static func historyMenu(_ t: AegisAppDelegate) -> NSMenu {
        let m = NSMenu()
        m.addItem(item("后退", #selector(AegisAppDelegate.goBack(_:)), "[", target: t))
        m.addItem(item("前进", #selector(AegisAppDelegate.goForward(_:)), "]", target: t))
        m.addItem(item("返回主页", #selector(AegisAppDelegate.goHome(_:)), "h", [.command, .shift], target: t))
        m.addItem(.separator())
        m.addItem(item("添加 / 移除书签", #selector(AegisAppDelegate.toggleBookmark(_:)), "d", target: t))
        m.addItem(item("清空本地浏览历史", #selector(AegisAppDelegate.clearHistory(_:)), target: t))
        return m
    }

    private static func windowMenu(_ t: AegisAppDelegate) -> NSMenu {
        let m = NSMenu()
        m.addItem(item("最小化", #selector(NSWindow.performMiniaturize(_:)), "m"))
        m.addItem(item("缩放", #selector(NSWindow.performZoom(_:))))
        m.addItem(.separator())
        m.addItem(item("下一个标签页", #selector(AegisAppDelegate.nextTab(_:)), "]", [.command, .shift], target: t))
        m.addItem(item("上一个标签页", #selector(AegisAppDelegate.previousTab(_:)), "[", [.command, .shift], target: t))
        m.addItem(item("下一个标签页", #selector(AegisAppDelegate.nextTab(_:)), "\t", .control, target: t))
        m.addItem(item("上一个标签页", #selector(AegisAppDelegate.previousTab(_:)), "\t", [.control, .shift], target: t))
        for n in 1...9 {
            m.addItem(item(n == 9 ? "最后一个标签页" : "标签页 \(n)",
                           #selector(AegisAppDelegate.selectTabByNumber(_:)), "\(n)", target: t, tag: n))
        }
        m.addItem(.separator())
        m.addItem(item("前置全部窗口", #selector(NSApplication.arrangeInFront(_:))))
        return m
    }
}
