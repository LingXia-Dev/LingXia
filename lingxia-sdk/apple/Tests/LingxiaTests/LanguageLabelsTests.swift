#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

@MainActor
final class LanguageLabelsTests: XCTestCase {
    override func setUp() async throws {
        let ask = L10n.askLanguage
        addTeardownBlock { L10n.askLanguage = ask }
        speak("en-US")
    }

    private func speak(_ language: String) {
        L10n.askLanguage = { language }
        NotificationCenter.default.post(name: Lingxia.displayLanguageDidChangeNotification, object: nil)
    }

    /// Everything a person reads or hears of `view` and what is in it.
    private func words(_ view: NSView) -> Set<String> {
        var words = [view.toolTip, view.accessibilityLabel()]
        if let field = view as? NSTextField { words += [field.stringValue, field.placeholderString] }
        if let button = view as? NSButton { words.append(button.title) }
        return view.subviews.reduce(Set(words.compactMap { $0 })) { $0.union(self.words($1)) }
    }

    /// `view` was made in English: it follows to Chinese and back.
    private func assertFollows(
        _ view: NSView, _ keys: [String], file: StaticString = #filePath, line: UInt = #line
    ) {
        let english = Set(keys.map { L10n.string($0) })
        speak("zh-CN")
        let chinese = Set(keys.map { L10n.string($0) })
        XCTAssertTrue(english.isDisjoint(with: chinese), "the SDK has both", file: file, line: line)
        speak("en-US")
        for (language, now, before) in [("en-US", english, chinese), ("zh-CN", chinese, english), ("en-US", english, chinese)] {
            speak(language)
            let shown = words(view)
            XCTAssertEqual(now.subtracting(shown), [], "missing in \(language)", file: file, line: line)
            XCTAssertEqual(before.intersection(shown), [], "left over in \(language)", file: file, line: line)
        }
    }

    private func pictureButtons(_ view: NSView) -> [NSButton] {
        view.subviews.flatMap { pictureButtons($0) + [$0].compactMap { $0 as? NSButton }.filter { $0.imagePosition == .imageOnly } }
    }

    func testTheStandardMenuKeepsItsShortcutsAndServicesWhenItChangesLanguage() throws {
        let app = NSApplication.shared
        let (main, windows, services) = (app.mainMenu, app.windowsMenu, app.servicesMenu)
        defer {
            app.mainMenu = main
            app.windowsMenu = windows
            app.servicesMenu = services
        }
        app.mainMenu = NSMenu()
        LxAppMacMainMenu.installIfNeeded()
        for language in ["en-US", "zh-CN"] {
            speak(language)
            let menu = try XCTUnwrap(app.mainMenu?.items.first?.submenu)
            let submenu = try XCTUnwrap(app.servicesMenu)
            XCTAssertTrue(menu.item(withTitle: L10n.string("lx_app_services"))?.submenu === submenu)
            let hide = try XCTUnwrap(menu.items.first {
                $0.keyEquivalent == "h" && $0.keyEquivalentModifierMask == .command
            })
            XCTAssertEqual(hide.action, #selector(NSApplication.hide(_:)))
            XCTAssertTrue(hide.title.contains(L10n.AppMenu.hostAppName))
            let others = try XCTUnwrap(menu.items.first {
                $0.keyEquivalent == "h" && $0.keyEquivalentModifierMask == [.command, .option]
            })
            XCTAssertEqual(others.action, #selector(NSApplication.hideOtherApplications(_:)))
            XCTAssertEqual(others.title, L10n.string("lx_app_hide_others"))
            XCTAssertEqual(menu.item(withTitle: L10n.string("lx_app_show_all"))?.action,
                           #selector(NSApplication.unhideAllApplications(_:)))
            let fullScreen = try XCTUnwrap(app.windowsMenu?.items.first {
                $0.keyEquivalent == "f" && $0.keyEquivalentModifierMask == [.control, .command]
            })
            XCTAssertEqual(fullScreen.action, #selector(NSWindow.toggleFullScreen(_:)))
            XCTAssertEqual(fullScreen.title, L10n.string("lx_app_enter_full_screen"))
        }
    }

    /// A window in full screen, without the screen.
    private final class FullScreenWindow: NSWindow {
        override var styleMask: NSWindow.StyleMask {
            get { super.styleMask.union(.fullScreen) }
            set { super.styleMask = newValue }
        }
    }

    func testTheFullScreenItemSaysWhatItDoesInTheAppsLanguage() {
        let frame = NSRect(x: 0, y: 0, width: 400, height: 300)
        let mask: NSWindow.StyleMask = [.titled, .resizable]
        let windowed = NSWindow(contentRect: frame, styleMask: mask, backing: .buffered, defer: true)
        let full = FullScreenWindow(contentRect: frame, styleMask: mask, backing: .buffered, defer: true)
        let target = LxAppMacMainMenu.FullScreenTarget.shared
        let item = NSMenuItem(
            title: "", action: #selector(NSWindow.toggleFullScreen(_:)), keyEquivalent: "")
        for language in ["zh-CN", "en-US"] {
            speak(language)
            _ = target.validate(item, for: full)
            XCTAssertEqual(item.title, L10n.string("lx_app_exit_full_screen"))
            _ = target.validate(item, for: windowed)
            XCTAssertEqual(item.title, L10n.string("lx_app_enter_full_screen"))
            XCTAssertFalse(target.validate(item, for: nil), "no window")
        }
    }

    func testTheUpdateCardKeepsTheVersionAndNotesAcrossLanguages() {
        for store in [false, true] {
            let info = UpdateReadyInfo(json: """
                {"version":"1.2.3","releaseNotes":["New feature"],"openStore":\(store)}
                """)
            let card = UpdateAvailableCard(info: info, onRestart: { XCTFail() }, onLater: { XCTFail() })
            assertFollows(card.root, [
                "lx_update_card_title", "lx_update_card_notes_title", "lx_update_card_later",
                store ? "lx_update_card_open_store" : "lx_update_card_restart",
            ])
            speak("zh-CN")
            XCTAssertTrue(words(card.root).contains(L10n.string("lx_update_card_version", "1.2.3")))
            XCTAssertTrue(words(card.root).contains { $0.contains("New feature") })
            speak("en-US")
        }
    }

    func testThePinLimitAlertFollows() {
        let alert = shellPinLimitAlert()
        for language in ["zh-CN", "en-US"] {
            speak(language)
            XCTAssertEqual(alert.messageText, L10n.string("lx_shell_pin_limit_title"))
            XCTAssertEqual(alert.informativeText, L10n.string("lx_shell_pin_limit_message"))
            XCTAssertEqual(alert.buttons.first?.title, L10n.string("lx_common_ok"))
        }
    }

    func testRecoveryFollowsEvenDuringRetry() throws {
        let page = GpuPageView(token: -1)
        page.showRecovery(message: 2, action: 0, covers: false, back: true, detail: "E_TIMEOUT")
        let panel = try XCTUnwrap(page.recoveryPanel)
        assertFollows(panel, ["lx_gpu_recovery_update_failed", "lx_gpu_recovery_back", "lx_gpu_recovery_retry"])
        func retry(in view: NSView) -> NSButton? {
            if view.accessibilityIdentifier() == "lx-recovery-action" { return view as? NSButton }
            return view.subviews.compactMap { retry(in: $0) }.first
        }
        let button = try XCTUnwrap(retry(in: panel))
        button.performClick(nil)
        assertFollows(panel, ["lx_gpu_recovery_retrying"])
        XCTAssertFalse(button.isEnabled)
        XCTAssertTrue(page.recoveryPanel === panel)
        XCTAssertTrue(words(panel).contains("E_TIMEOUT"))
    }

    func testTheSidebarFollows() {
        let sidebar = SidebarView(frame: NSRect(x: 0, y: 0, width: 240, height: 600))
        sidebar.setBrowserRootVisible(true)
        assertFollows(sidebar, ["lx_sidebar_collapse", "lx_sidebar_expand", "lx_browser_new_tab"])
    }

    func testABrowserRowFollowsAndNamesItsButtons() {
        let row = SidebarBrowserItemView(id: "tab")
        row.configure(title: "Example", url: "https://example.com", isSelected: true, favicon: nil)
        assertFollows(row, ["lx_common_close", "lx_sidebar_more_actions", "lx_browser_label"])
    }

    func testTheSidePanelStripFollows() {
        let strip = AsideSlotTabStripView(frame: NSRect(x: 0, y: 0, width: 400, height: 40))
        strip.onMenu = { _ in nil }
        strip.update(tabs: [AsideSlotTab(id: "a", title: "Notes")], activeId: "a")
        assertFollows(strip, ["lx_aside_collapse", "lx_aside_maximize", "lx_aside_tab_menu"])
        strip.setMaximized(true)
        assertFollows(strip, ["lx_aside_restore"])
        speak("zh-CN")
        XCTAssertTrue(words(strip).contains(L10n.string("lx_aside_close_tab", "Notes")))
    }

    func testTheCompactBrowserBarFollows() {
        let bar = CompactBrowserBar(mode: .main(dismissible: true))
        assertFollows(bar, [
            "lx_common_back", "lx_common_forward", "lx_common_refresh", "lx_common_close",
            "lx_browser_new_tab", "lx_browser_tabs", "lx_browser_address_placeholder",
        ])
    }

    func testTheTongueOfAPutAwayPanelFollowsWithItsNewestTitle() {
        let tongue = CollapsedAsideHandleView(
            handle: CollapsedAsideHandle(kind: "lxapp", position: .right, title: "Notes", graphAppId: "app"))
        tongue.handle = CollapsedAsideHandle(kind: "lxapp", position: .right, title: "Tasks", graphAppId: "app")
        for language in ["zh-CN", "en-US"] {
            speak(language)
            XCTAssertEqual(tongue.toolTip, L10n.string("lx_aside_show_content", "Tasks"))
            XCTAssertEqual(tongue.accessibilityLabel(), tongue.toolTip)
        }
    }

    func testTheBrowserToolbarFollows() {
        let browser = BrowserTabCoordinator()
        browser.setupBrowserViewIfNeeded()
        defer { browser.cleanup() }
        assertFollows(browser.toolbar, [
            "lx_common_back", "lx_common_forward", "lx_common_refresh",
            "lx_browser_bookmarks", "lx_browser_page_menu", "lx_browser_address_placeholder",
        ])
    }

    func testEveryPictureButtonSaysAName() {
        let browser = BrowserTabCoordinator()
        browser.setupBrowserViewIfNeeded()
        defer { browser.cleanup() }
        let row = SidebarBrowserItemView(id: "tab")
        let strip = AsideSlotTabStripView(frame: NSRect(x: 0, y: 0, width: 400, height: 40))
        strip.update(tabs: [AsideSlotTab(id: "a", title: "Notes")], activeId: "a")
        for view in [row, strip, CompactBrowserBar(mode: .main(dismissible: true)), browser.toolbar] {
            let buttons = pictureButtons(view)
            XCTAssertFalse(buttons.isEmpty)
            for button in buttons {
                XCTAssertFalse((button.accessibilityLabel() ?? "").isEmpty, "\(type(of: view)): \(button)")
            }
        }
    }

    func testTheSettingsEntryIsMadeInTheLanguageInEffect() {
        let source = LxAppStaticSettingsSource.fromBootstrapJSON(#"{"kind":"nativeAction","actionId":"preferences"}"#)
        var labels: [String?] = []
        for language in ["zh-CN", "en-US"] {
            speak(language)
            labels.append(LxAppStaticSettingsSource.mergeHeader(runtimeItems: [], source: source).first?.label)
            XCTAssertEqual(labels.last, L10n.string("lx_browser_settings"))
        }
        XCTAssertNotEqual(labels[0], labels[1])
    }

    func testAViewStopsFollowingWhenItGoesAndAtASecondCall() {
        var calls: [String] = []
        autoreleasepool {
            let view = NSView()
            view.onLanguageChange { _ in calls.append("first") }
            view.onLanguageChange { _ in calls.append("second") }
            speak("zh-CN")
        }
        speak("en-US")
        XCTAssertEqual(calls, ["second"])
    }
}
#endif
