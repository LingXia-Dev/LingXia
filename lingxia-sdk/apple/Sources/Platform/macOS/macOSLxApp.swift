import SwiftUI
import os.log
import CLingXiaRustAPI

#if os(macOS)
import AppKit

/// Shared UI layout constants for macOS windows
struct LxAppWindowLayout {
    static let titleBarHeight: CGFloat = 32
}

/// macOS LxApp implementation
@MainActor
class macOSLxApp: ObservableObject {
    static let shared = macOSLxApp()
    private static var isInitialized = false
    private static let log = OSLog(subsystem: "LingXia", category: "macOSLxApp")

    nonisolated(unsafe) private static var lifecycleObservers: [NSObjectProtocol] = []
    nonisolated(unsafe) private static var isHiddenFromUser = false

    private init() {}

    internal static func activeShell() -> LxAppShell? {
        LxAppActiveHost.activeShell
    }

    static func openLxApp(appId: String, path: String, pageInstanceId: String?, sessionId: UInt64) {
        os_log("macOS openLxApp: %@ at path: %@", log: log, type: .info, appId, path)
        _ = LxAppCore.executeOpenLxApp(
            appId: appId,
            path: path,
            sessionId: sessionId,
            pageInstanceId: pageInstanceId
        )
    }

    private static func openShellWindow() {
        if activeShell() == nil {
            let config = Lingxia.resolvedShellConfiguration(
                from: LxAppShellConfiguration(),
                capabilities: LxAppCapabilities(rawValue: LxAppCore.capabilities),
                homeAppId: LxAppCore.getHomeLxAppId()
            )
            let shell = LxAppShell(configuration: config)
            shell.show()
        } else {
            activeShell()?.orderFrontIfActive()
        }
    }

    internal static func handleAppClosing(appId: String) {
        guard let sessionId = LxAppCore.sessionId(for: appId), sessionId > 0 else {
            LXLog.error("handleAppClosing missing session for \(appId)", category: "macOSLxApp")
            return
        }
        let accepted = onLxappClosed(appId, sessionId)
        guard accepted else {
            os_log("Ignoring stale close callback for %@ (session=%{public}llu)", log: log, type: .info, appId, sessionId)
            return
        }
        LxAppCore.removeSessionId(for: appId)

        let currentLxApp = getCurrentLxApp()
        let appidStr = currentLxApp.appid.toString()
        let pathStr = currentLxApp.path.toString()
        let pageInstanceId = currentLxApp.page_instance_id.toString()
        let nextSession = currentLxApp.session_id
        if !appidStr.isEmpty && nextSession > 0 {
            os_log("Opening next LxApp from stack: %@:%@", log: log, type: .info, appidStr, pathStr)
            openLxApp(
                appId: appidStr,
                path: pathStr,
                pageInstanceId: pageInstanceId.isEmpty ? nil : pageInstanceId,
                sessionId: nextSession
            )
        } else {
            os_log("No more LxApps in stack", log: log, type: .info)
        }
    }

    @discardableResult
    static func navigate(
        appId: String,
        path: String,
        pageInstanceId: String?,
        animationType: LxAppAnimation
    ) -> Bool {
        return LxAppCore.executeNavigation(
            appId: appId,
            path: path,
            pageInstanceId: pageInstanceId,
            animationType: animationType
        )
    }

    internal static func openHomeLxApp() {
        guard let _ = LxAppCore.getHomeLxAppId() else { return }

        Task { @MainActor in
            openShellWindow()
        }
    }

    static func initialize() -> Bool {
        if isInitialized { return true }

        LxAppCore.initializeCore()
        isInitialized = LxAppCore.getHomeLxAppId() != nil

        if !isInitialized {
            LXLog.error("Failed to initialize LxApps - no home app ID", category: "macOSLxApp")
        } else {
            installLifecycleObservers()
        }
        return isInitialized
    }

    /// Once per process, from runtime initialization: every macOS host gets the lifecycle.
    static func installLifecycleObservers() {
        guard lifecycleObservers.isEmpty else { return }
        // Seen or not is whether a content window is on screen: minimized, hidden, on
        // another Space or behind the lock screen all hide. Losing activation is not
        // hiding: a window left on screen while another app is active stays shown.
        for name in [NSWindow.didChangeOcclusionStateNotification,
                     NSApplication.didHideNotification,
                     NSApplication.didUnhideNotification] {
            let observer = NotificationCenter.default.addObserver(
                forName: name,
                object: nil,
                queue: .main
            ) { _ in
                Task { @MainActor in
                    handleOcclusionChange()
                }
            }
            lifecycleObservers.append(observer)
        }
        for name in [NSWindow.didBecomeKeyNotification,
                     NSWindow.didResignKeyNotification,
                     NSApplication.didBecomeActiveNotification,
                     NSApplication.didResignActiveNotification] {
            let observer = NotificationCenter.default.addObserver(
                forName: name,
                object: nil,
                queue: .main
            ) { _ in
                Task { @MainActor in
                    syncFocus()
                }
            }
            lifecycleObservers.append(observer)
        }
    }

    /// Lxapps whose window last reported holding input focus.
    @MainActor
    private static var focusedAppIds: Set<String> = []

    @MainActor
    private static var keyWindowAppIds: Set<String> {
        guard NSApp.isActive, let key = NSApp.keyWindow, key.canBecomeMain, !(key is NSPanel) else {
            return []
        }
        return appIds(presentedIn: key)
    }

    @MainActor
    private static func appIds(presentedIn window: NSWindow) -> Set<String> {
        if let shell = window.windowController as? LxAppShell {
            return shell.presentedAppIds
        }
        var ids: Set<String> = []
        var pending: [NSViewController] = window.contentViewController.map { [$0] } ?? []
        while let controller = pending.popLast() {
            if let lxapp = controller as? macOSLxAppViewController {
                ids.insert(lxapp.appId)
            }
            pending.append(contentsOf: controller.children)
        }
        return ids
    }

    /// Also called when a window changes which lxapps it shows.
    @MainActor
    static func syncFocus() {
        let focused = keyWindowAppIds
        guard focused != focusedAppIds else { return }
        for appId in focusedAppIds.subtracting(focused) {
            lingxia.onAppFocusChange(appId, false)
        }
        for appId in focused.subtracting(focusedAppIds) {
            lingxia.onAppFocusChange(appId, true)
        }
        focusedAppIds = focused
    }

    /// The menu bar item and panels stay on screen whatever the app does, so they don't count.
    /// A shell window under a cover does, though it cannot be main then.
    @MainActor
    static func showsContent(_ window: NSWindow) -> Bool {
        (window is LxAppWindow || window.canBecomeMain) && !(window is NSPanel)
    }

    /// Seen itself or through a float that covers it.
    @MainActor
    private static var contentWindowOnScreen: Bool {
        !NSApp.isHidden && NSApp.windows.contains { window in
            showsContent(window) && window.isVisible && !window.isMiniaturized
                && ([window] + (window.childWindows ?? [])).contains { $0.occlusionState.contains(.visible) }
        }
    }

    @MainActor
    private static func handleOcclusionChange() {
        let seen = contentWindowOnScreen
        guard seen == isHiddenFromUser else { return }
        isHiddenFromUser = !seen
        guard let currentAppId = LxAppCore.currentAppId else { return }
        os_log("App %{public}@, notifying appId: %@", log: log, type: .info,
               seen ? "came on screen" : "left the screen", currentAppId)
        if seen {
            lingxia.onAppShow(currentAppId)
        } else {
            lingxia.onAppHide(currentAppId)
        }
    }
}

// MARK: - Direct platform implementation
extension macOSLxApp {
    internal static func openLxAppDirect(
        appId: String,
        path: String,
        pageInstanceId: String,
        sessionId: UInt64
    ) {
        shared.handleOpenLxApp(
            appId: appId,
            path: path,
            pageInstanceId: pageInstanceId,
            sessionId: sessionId
        )
    }

    internal static func handleNavigationDirect(
        appId: String,
        path: String,
        pageInstanceId: String?,
        animationType: LxAppAnimation
    ) {
        shared.handleRegularNavigation(
            appId: appId,
            path: path,
            pageInstanceId: pageInstanceId,
            animationType: animationType
        )
        updateNavigationBarDirect(appId: appId, path: path)
        updateSidebarDirect(appId: appId, path: path)
    }

    private static func updateNavigationBarDirect(appId: String, path: String) {
        if let s = Self.activeShell(),
           let viewController = s.getViewController(for: appId) {
            viewController.updateNavigationBar(appId: appId, path: path)
        }
    }

    private static func updateSidebarDirect(appId: String, path: String) {
        NotificationCenter.default.post(name: .sidebarNeedsRefresh, object: appId)
    }

    private func handleOpenLxApp(
        appId: String,
        path: String,
        pageInstanceId: String,
        sessionId: UInt64
    ) {
        if LxAppMacAppUIRuntime.active?.presentInIndependentPanel(
            appId: appId, path: path, pageInstanceId: pageInstanceId, openingSession: sessionId
        ) == true { return }
        if let s = Self.activeShell() {
            s.openLxApp(appId: appId, path: path, pageInstanceId: pageInstanceId, sessionId: sessionId)
            // Restart and self-close also land here; only the explicit
            // activation request may raise the app over others.
            s.orderFrontIfActive()
        } else {
            Self.openShellWindow()
            Self.activeShell()?.openLxApp(
                appId: appId,
                path: path,
                pageInstanceId: pageInstanceId,
                sessionId: sessionId
            )
        }
    }

    fileprivate func handleRegularNavigation(
        appId: String,
        path: String,
        pageInstanceId: String?,
        animationType: LxAppAnimation
    ) {
        if LxAppMacAppUIRuntime.active?.presentInIndependentPanel(
            appId: appId, path: path, pageInstanceId: pageInstanceId, animation: animationType
        ) == true { return }
        // An aside lxapp navigates inside its own panel: the main (and a
        // browser covering it) stays as it is.
        if let s = Self.activeShell(),
           let viewController = s.asideViewController(for: appId) {
            viewController.navigate(
                appId: appId, to: path, pageInstanceId: pageInstanceId, with: animationType)
            return
        }

        if let s = Self.activeShell() {
           s.browserCoordinator.deactivate()
        }

        if let s = Self.activeShell(),
           let viewController = s.ensureViewController(
               for: appId, path: path, pageInstanceId: pageInstanceId) {
            viewController.navigate(
                appId: appId, to: path, pageInstanceId: pageInstanceId, with: animationType)
        }
    }

    @MainActor
    internal static func getViewController(for appId: String) -> macOSLxAppViewController? {
        activeShell()?.getViewController(for: appId)
    }

    @MainActor
    internal static func refreshNavigationBar(appId: String) {
        activeShell()?.refreshNavigationBar(for: appId)
    }

    @MainActor
    internal static var contentPanelView: NSView? {
        activeShell()?.contentPanelView
    }

    @MainActor
    internal static func browserSitePinsChanged() {
        activeShell()?.refreshSidebarPins()
    }

    @MainActor
    internal static func browserAddressBarActionsChanged() {
        activeShell()?.refreshAddressBarActions()
    }

    @MainActor
    internal static func browserTabsChanged() {
        activeShell()?.synchronizeBrowserTabsFromCore()
        LxAppSurface.closeSurfacesWhoseBrowserTabIsGone()
    }

    @MainActor
    internal static func presentInternalBrowserTab(tabId: String) -> Bool {
        let normalized = tabId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !normalized.isEmpty else {
            LXLog.error("presentInternalBrowserTab invalid tab id: \(tabId)", category: "macOSLxApp")
            return false
        }

        if activeShell() == nil {
            openShellWindow()
        }

        guard let s = activeShell() else { return false }
        s.presentInternalBrowserTab(id: normalized)
        s.orderFrontIfActive()
        return true
    }

    @MainActor
    internal static func prepareInternalBrowserTabForInput(tabId: String) -> Bool {
        let normalized = tabId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !normalized.isEmpty else { return false }
        if activeShell() == nil {
            openShellWindow()
        }
        guard let s = activeShell() else { return false }
        return s.prepareInternalBrowserTabForInput(id: normalized)
    }

    @MainActor
    internal static func consumeSelfTargetNavigationInActiveBrowserTab(urlString: String) -> Bool {
        guard let s = activeShell() else { return false }
        return s.consumeSelfTargetNavigationInActiveBrowserTab(urlString: urlString)
    }
}

// MARK: - Pull-to-Refresh Bridge Functions
extension LxApp {
    @objc nonisolated public static func startPullDownRefresh(appid: RustStr, webtag: RustStr) -> Bool {
        let appIdStr = appid.toString()
        let webtagStr = webtag.toString()

        Task { @MainActor in
            // Addressed by page, not by host: the indicator belongs to the web
            // view, so every host that mounts one drives the same controller.
            MacPullToRefreshController.controller(appId: appIdStr, webtag: webtagStr)?
                .startRefreshing()
            os_log("startPullDownRefresh called for %@", log: OSLog(subsystem: "LingXia", category: "PullToRefresh"), type: .info, webtagStr)
        }
        return true
    }

    @objc nonisolated public static func stopPullDownRefresh(appid: RustStr, webtag: RustStr) -> Bool {
        let appIdStr = appid.toString()
        let webtagStr = webtag.toString()

        Task { @MainActor in
            MacPullToRefreshController.controller(appId: appIdStr, webtag: webtagStr)?
                .endRefreshing()
            os_log("stopPullDownRefresh called for %@", log: OSLog(subsystem: "LingXia", category: "PullToRefresh"), type: .info, webtagStr)
        }
        return true
    }
}

#endif
