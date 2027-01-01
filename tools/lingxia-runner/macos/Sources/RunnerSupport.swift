import AppKit
import WebKit
@_spi(Runner) import lingxia

typealias RunnerTabBarConfig = TabBar
typealias RunnerNavigationBarState = NavigationBarState
/// The SDK's page transition. The runner draws its own phone chrome but shares
/// this, so a fix to how a page slides lands on both hosts at once.
typealias RunnerPageTransition = LingxiaRunnerSPI.PageTransition

enum RunnerSupport {
    /// The lxapp's capsule actions, decoded by the SDK so the runner cannot
    /// drift from the token format only the SDK defines.
    enum MoreActions {
        static func load(appId: String) -> LingxiaRunnerSPI.MoreActions.Snapshot {
            LingxiaRunnerSPI.MoreActions.load(appId: appId)
        }
    }

    @MainActor
    enum Runtime {
        /// Handler receives `(ownerAppId, ownerSessionId, url, aside)`.
        static func setOpenUrlHandler(_ handler: @escaping (String, UInt64, String, Bool) -> Bool) {
            LingxiaRunnerSPI.Runtime.setOpenUrlHandler(handler)
        }

        static func sessionId(for appId: String) -> UInt64? {
            LingxiaRunnerSPI.Runtime.sessionId(for: appId)
        }

        static func currentAppId() -> String? {
            LingxiaRunnerSPI.Runtime.currentAppId()
        }

        static func currentPath() -> String {
            LingxiaRunnerSPI.Runtime.currentPath()
        }

        @MainActor
        @discardableResult
        static func removeShellTab(for appId: String) -> String? {
            LingxiaRunnerSPI.Runtime.removeShellTab(for: appId)
        }

        static func setSessionId(_ sessionId: UInt64, for appId: String) {
            LingxiaRunnerSPI.Runtime.setSessionId(sessionId, for: appId)
        }

        static func removeSessionId(for appId: String) {
            LingxiaRunnerSPI.Runtime.removeSessionId(for: appId)
        }

        static func setCurrentApp(appId: String, path: String, pageInstanceId: String? = nil) {
            LingxiaRunnerSPI.Runtime.setCurrentApp(
                appId: appId, path: path, pageInstanceId: pageInstanceId)
        }

        static func setCurrentPath(_ path: String, pageInstanceId: String? = nil) {
            LingxiaRunnerSPI.Runtime.setCurrentPath(path, pageInstanceId: pageInstanceId)
        }
    }

    @MainActor
    enum PageChrome {
        static func setCapsuleRectProvider(
            _ provider: @escaping (String) -> [String: Double]?
        ) {
            LingxiaRunnerSPI.PageChrome.setCapsuleRectProvider(provider)
        }

        static func currentPageView() -> NSView? {
            LingxiaRunnerSPI.PageChrome.currentPageView()
        }

        @discardableResult
        static func republish(appId: String) -> Bool {
            LingxiaRunnerSPI.PageChrome.republish(appId: appId)
        }
    }

    @MainActor
    enum WebView {
        static func current() -> WKWebView? {
            LingxiaRunnerSPI.WebView.current()
        }

        static func removeCurrentFromSuperview() {
            LingxiaRunnerSPI.WebView.removeCurrentFromSuperview()
        }

        /// The instance named, or the app's current page when nil.
        static func page(appId: String, pageInstanceId: String? = nil) -> WKWebView? {
            LingxiaRunnerSPI.WebView.page(appId: appId, pageInstanceId: pageInstanceId)
        }

        static func attach(_ webView: WKWebView, to container: NSView) {
            LingxiaRunnerSPI.WebView.attach(webView, to: container)
        }

        static func attachLxApp(_ webView: WKWebView, to container: NSView) {
            LingxiaRunnerSPI.WebView.attachLxApp(webView, to: container)
        }

        static func configureUserAgentOverride(
            _ userAgent: String?,
            reloadExisting: Bool
        ) -> Bool {
            LingxiaRunnerSPI.WebView.configureUserAgentOverride(
                userAgent,
                reloadExisting: reloadExisting
            )
        }

    }

    @MainActor
    enum Browser {
        /// App id that owns in-page new-tab requests (`target="_blank"` /
        /// `window.open`) from inside the in-app browser.
        static var builtinAppId: String {
            LingxiaRunnerSPI.WebView.builtinBrowserAppId
        }

        static func openTab(
            ownerAppId: String,
            ownerSessionId: UInt64,
            url: String,
            aside: Bool = false
        ) -> String? {
            LingxiaRunnerSPI.WebView.openBrowserTab(
                ownerAppId: ownerAppId,
                ownerSessionId: ownerSessionId,
                url: url,
                aside: aside
            )
        }

        static func openTab(url: String) -> String? {
            LingxiaRunnerSPI.WebView.openBrowserTab(url: url)
        }

        /// Whether the tab belongs to the API-managed aside browser group.
        static func isAside(tabId: String) -> Bool {
            LingxiaRunnerSPI.WebView.browserTabIsAside(tabId: tabId)
        }

        static func tabIds() -> [String] {
            LingxiaRunnerSPI.WebView.browserTabIds()
        }

        static func currentTabId() -> String? {
            LingxiaRunnerSPI.WebView.browserCurrentTabId()
        }

        static func webView(tabId: String) -> WKWebView? {
            LingxiaRunnerSPI.WebView.browserTabWebView(tabId: tabId)
        }

        /// Navigate a tab through the managed browser runtime (not a raw
        /// `WKWebView.load`, which the browser's navigation policy ignores).
        static func navigate(tabId: String, url: String) -> Bool {
            LingxiaRunnerSPI.WebView.navigateBrowserTab(tabId: tabId, url: url)
        }

        static func closeTab(tabId: String) -> Bool {
            LingxiaRunnerSPI.WebView.closeBrowserTab(tabId: tabId)
        }

        static func handleAddressSubmission(
            rawInput: String,
            currentURL: String?,
            tabId: String
        ) -> LingxiaRunnerSPI.WebView.AddressSubmission? {
            LingxiaRunnerSPI.WebView.handleAddressSubmission(
                rawInput: rawInput,
                currentURL: currentURL,
                tabId: tabId
            )
        }
    }

    @MainActor
    enum PullToRefresh {
        static func setTopInsetProvider(_ provider: ((NSView) -> CGFloat)?) {
            LingxiaRunnerSPI.PullToRefresh.setTopInsetProvider(provider)
        }
    }

    @MainActor
    enum TabBar {
        static let stateChangedNotification = LingxiaRunnerSPI.Tabs.stateChangedNotification

        static func config(for appId: String) -> RunnerTabBarConfig? {
            LingxiaRunnerSPI.Tabs.config(for: appId)
        }

        static func isTransparent(_ colorValue: UInt32) -> Bool {
            LingxiaRunnerSPI.Tabs.isTransparent(colorValue)
        }

        static func makeView(
            config: RunnerTabBarConfig,
            appId: String,
            onSelect: @escaping (Int, String) -> Void
        ) -> NSView {
            LingxiaRunnerSPI.Tabs.makeView(config: config, appId: appId, onSelect: onSelect)
        }

        static func refresh(_ view: NSView?) {
            LingxiaRunnerSPI.Tabs.refresh(view)
        }

        static func setCompact(_ view: NSView?, compact: Bool) {
            LingxiaRunnerSPI.Tabs.setCompact(view, compact: compact)
        }

        static func floats(_ config: RunnerTabBarConfig?) -> Bool {
            config.map { LingxiaRunnerSPI.Tabs.floats($0) } ?? false
        }

        static func setPhone(_ view: NSView?, screenWidth: CGFloat, gap: CGFloat, page: NSView?) {
            LingxiaRunnerSPI.Tabs.setPhone(view, screenWidth: screenWidth, gap: gap, page: page)
        }

        static func setDisplayScale(_ view: NSView?, scale: CGFloat) {
            LingxiaRunnerSPI.Tabs.setDisplayScale(view, scale: scale)
        }

        static func setSelectedIndex(_ view: NSView?, index: Int, notifyListener: Bool) {
            LingxiaRunnerSPI.Tabs.setSelectedIndex(view, index: index, notifyListener: notifyListener)
        }
    }

    @MainActor
    enum Navigation {
        static let stateChangedNotification = LingxiaRunnerSPI.NavigationBars.stateChangedNotification

        static func state(appId: String, path: String) -> RunnerNavigationBarState? {
            LingxiaRunnerSPI.NavigationBars.state(appId: appId, path: path)
        }

        static func updateState(appId: String, path: String) {
            LingxiaRunnerSPI.NavigationBars.updateState(appId: appId, path: path)
        }

        static func currentState() -> RunnerNavigationBarState? {
            LingxiaRunnerSPI.NavigationBars.currentState()
        }
    }

    @MainActor
    enum Assets {
        static func image(named name: String, size: CGSize? = nil) -> NSImage? {
            LingxiaRunnerSPI.Assets.image(named: name, size: size)
        }
    }

    @MainActor
    enum SurfaceShell {
        static func make(controller: LxAppController) -> LxAppShell {
            LingxiaRunnerSPI.SurfaceShell.make(controller: controller)
        }

        static func activate(_ shell: LxAppShell) {
            LingxiaRunnerSPI.SurfaceShell.activate(shell)
        }

        static func moveAsides(_ shell: LxAppShell, intoPhone: Bool) {
            LingxiaRunnerSPI.SurfaceShell.moveAsides(shell, intoPhone: intoPhone)
        }

        static func reportWidth(_ shell: LxAppShell) {
            LingxiaRunnerSPI.SurfaceShell.reportWidth(shell)
        }

        static func setTrafficLightsVisible(_ shell: LxAppShell, visible: Bool) {
            LingxiaRunnerSPI.SurfaceShell.setTrafficLightsVisible(shell, visible: visible)
        }

        static func setTopAccessory(_ shell: LxAppShell, view: NSView?, height: CGFloat) {
            LingxiaRunnerSPI.SurfaceShell.setTopAccessory(shell, view: view, height: height)
        }

        static func setKeepsSizeOffScreen(_ shell: LxAppShell, keeps: Bool) {
            LingxiaRunnerSPI.SurfaceShell.setKeepsSizeOffScreen(shell, keeps: keeps)
        }

        static func setDeviceCompactProjectionEnabled(
            _ shell: LxAppShell,
            enabled: Bool
        ) {
            LingxiaRunnerSPI.SurfaceShell.setDeviceCompactProjectionEnabled(
                shell,
                enabled: enabled
            )
        }

        static func setBrowserPageActionsVisible(_ shell: LxAppShell, visible: Bool) {
            LingxiaRunnerSPI.SurfaceShell.setBrowserPageActionsVisible(shell, visible: visible)
        }

        static func setBrowserClosesWindowOnLastTab(_ shell: LxAppShell, enabled: Bool) {
            LingxiaRunnerSPI.SurfaceShell.setBrowserClosesWindowOnLastTab(shell, enabled: enabled)
        }

        static func open(
            _ shell: LxAppShell,
            appId: String,
            path: String,
            sessionId: UInt64
        ) {
            LingxiaRunnerSPI.SurfaceShell.open(
                shell,
                appId: appId,
                path: path,
                sessionId: sessionId
            )
        }

        static func navigate(
            _ shell: LxAppShell,
            appId: String,
            path: String,
            pageInstanceId: String?,
            animationType: LxAppAnimation
        ) {
            LingxiaRunnerSPI.SurfaceShell.navigate(
                shell,
                appId: appId,
                path: path,
                pageInstanceId: pageInstanceId,
                animationType: animationType
            )
        }

        static func presentBrowserTab(_ shell: LxAppShell, tabId: String) {
            LingxiaRunnerSPI.SurfaceShell.presentBrowserTab(shell, tabId: tabId)
        }
    }
}

/// Shows a Runner window. Only the first window of a launch activates the Runner, and not when
/// the launch was scripted (`--background`). Every later window (an lxapp opened, a device
/// changed, a host rebuilt, a browser tab, an automation call) follows the Runner: in front while
/// the user has it active, else beside its other windows, never over another app's.
@MainActor
enum RunnerFront {
    static let launchInactive = ProcessInfo.processInfo.environment["LINGXIA_LAUNCH_INACTIVE"] == "1"
    private static var launched = false

    static func show(_ window: NSWindow?) {
        guard let window else { return }
        defer { LingxiaRunnerSPI.GpuPage.shown(window) }
        let launching = !launched
        launched = true
        if NSApp.isActive || (launching && !launchInactive) {
            window.makeKeyAndOrderFront(nil)
            if launching { NSApp.activate(ignoringOtherApps: true) }
            return
        }
        guard !window.isVisible else { return }
        let sibling = NSApp.orderedWindows.first {
            $0 !== window && $0.isVisible && !$0.isMiniaturized && $0.level == window.level
        }
        if let sibling {
            window.order(.above, relativeTo: sibling.windowNumber)
        } else {
            window.orderBack(nil)
        }
    }
}
