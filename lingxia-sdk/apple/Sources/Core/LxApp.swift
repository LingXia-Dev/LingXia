import Foundation
import OSLog
#if !LINGXIA_NO_WEBVIEW
import WebKit
#endif
import CLingXiaRustAPI
import CLingXiaSwiftAPI
import Darwin

#if os(iOS)
import UIKit
#elseif os(macOS)
import AppKit
#endif

/// FFI event constants for `onLxappEvent()` calls.
struct LxAppEvent {
    static var tabBarClick: LxAppUiEventType { LxAppUiEventType.TabBarClick }
    static var capsuleClick: LxAppUiEventType { LxAppUiEventType.CapsuleClick }
    static var navigationClick: LxAppUiEventType { LxAppUiEventType.NavigationClick }
    static var backPress: LxAppUiEventType { LxAppUiEventType.BackPress }
    static var pullDownRefresh: LxAppUiEventType { LxAppUiEventType.PullDownRefresh }

    static let capsuleActionClose = "close"
    static let navigationActionBack = "back"
    static let navigationActionHome = "home"
    static let navigationActionRefresh = "refresh"
}

struct AppEvent {
    static var panelIconClick: AppUiEventType { AppUiEventType.PanelIconClick }
    static var updateRestartClick: AppUiEventType { AppUiEventType.UpdateRestartClick }
    static var updateInstallClick: AppUiEventType { AppUiEventType.UpdateInstallClick }
    static var trayClick: AppUiEventType { AppUiEventType.TrayClick }
    static var trayMenuClick: AppUiEventType { AppUiEventType.TrayMenuClick }
    static var controlSessionStopClick: AppUiEventType { AppUiEventType.ControlSessionStopClick }
}

let ACTION_CLOSE_LXAPP = "com.lingxia.CLOSE_LXAPP_ACTION"

enum OpenURLTarget: Int32 {
    case external = 0
    case selfTarget = 1
    case newBrowserTab = 2
    /// API-managed tab in the compact aside browser group.
    case asideBrowser = 3
}

enum OpenURLHandlerResult {
    case handled(Bool)
    case useDefault
}

/// Core LxApp management logic shared between platforms
@MainActor
final class LxAppCore {
    private typealias NativeHostAddonRegistrar = @convention(c) () -> Void
    private static let log = OSLog(subsystem: "LingXia", category: "LxAppCore")
    static var resourceBundle: Bundle {
#if SWIFT_PACKAGE
        return Bundle.lingxiaResources
#else
        return Bundle(for: LxAppCore.self)
#endif
    }

    /// Singleton instance
    private static var instance: LxAppCore?

    /// Home LxApp configuration
    internal static var homeLxAppId: String?

    /// Bitmask of host app capabilities, queried from Rust after init.
    static var capabilities: UInt32 = 0
    static let capBrowser: UInt32 = 0x1
    static let capNotifications: UInt32 = 0x2
    static let capTerminal: UInt32 = 0x4
    static let capProxy: UInt32 = 0x8

    /// Global current app state - shared across iOS and macOS
    internal private(set) static var currentAppId: String?
    private static var currentPath: String = ""
    private static var appSessions: [String: UInt64] = [:]

    #if !LINGXIA_NO_WEBVIEW
    /// Current WebView - cached to avoid frequent findWebView calls
    private static var currentWebView: WKWebView?
    #endif
    private static var currentPageInstanceId: String?

    private init() {}

    /// Shared openLxApp logic - used by both iOS and macOS platforms.
    /// `pageInstanceId` is the page the runtime named when it asked for this
    /// open; an open that starts here lands on the instance its route resolves
    /// to. `startOnly` says the configuration declares `path` as where the lxapp
    /// starts. Returns the instance presented, or nil when the open was rejected.
    internal static func executeOpenLxApp(
        appId: String,
        path: String,
        sessionId: UInt64,
        presentation: Int32 = 0,
        panelId: String = "",
        pageInstanceId: String? = nil,
        startOnly: Bool = false
    ) -> String? {
        guard sessionId > 0 else {
            LXLog.error("executeOpenLxApp rejected invalid session for \(appId)", category: "LxAppCore")
            return nil
        }

        // owner_page_instance_id is for nested page ownership, not UI panel id.
        let created = createPageInstance(
            appId, path, sessionId, presentation, "", startOnly, pageInstanceId != nil
        )
        let finalPath = created.resolved_path.toString()
        let createError = created.error.toString()
        guard created.ok, !finalPath.isEmpty else {
            os_log(
                "executeOpenLxApp rejected by Rust for %@ session=%{public}llu ok=%{public}@ error=%{public}@",
                log: log,
                type: .info,
                appId,
                sessionId,
                created.ok ? "true" : "false",
                createError
            )
            return nil
        }
        let presentedPageId = pageInstanceId ?? created.page_instance_id.toString()
        appSessions[appId] = sessionId
        let isPanel = (presentation == 1)
        let isSheet = (presentation == 2)

        // Check for custom handler first (e.g., Runner's Capsule mode)
        if !isSheet, let handler = openLxAppHandler, handler(appId, finalPath) {
            return presentedPageId
        }

        // Panel presentation bypasses normal tab routing on macOS.
        #if os(macOS)
        if isSheet {
            LXLog.error("presentation: 'sheet' is not supported on macOS", category: "LxAppCore")
            return nil
        }
        if isPanel,
           macOSLxApp.handlePanelLxAppOpened(
            appId: appId,
            path: finalPath,
            pageInstanceId: presentedPageId,
            sessionId: sessionId,
            panelId: panelId
           ) {
            return presentedPageId
        }
        #endif

        // Direct platform calls instead of using renderer protocol
        #if os(iOS)
        if isSheet {
            return iOSLxApp.openLxAppSheetDirect(
                appId: appId,
                path: finalPath,
                pageInstanceId: presentedPageId,
                sessionId: sessionId,
                sheetPayload: panelId
            ) ? presentedPageId : nil
        }
        return iOSLxApp.openLxAppDirect(
            appId: appId,
            path: finalPath,
            pageInstanceId: presentedPageId,
            sessionId: sessionId
        ) ? presentedPageId : nil
        #elseif os(macOS)
        macOSLxApp.openLxAppDirect(
            appId: appId,
            path: finalPath,
            pageInstanceId: presentedPageId,
            sessionId: sessionId
        )
        return presentedPageId
        #endif
    }

    /// Shared navigate logic - used by both iOS and macOS platforms.
    /// `pageInstanceId` names the page to present; nil presents the app's
    /// current page.
    @discardableResult
    internal static func executeNavigation(
        appId: String,
        path: String,
        pageInstanceId: String?,
        animationType: LxAppAnimation
    ) -> Bool {
        os_log("Core executeNavigation: %@ to %@ with type: %@", log: log, type: .info, appId, path, String(describing: animationType))

        guard !appId.isEmpty else {
            LXLog.error("Empty appId provided for navigation", category: "LxAppCore")
            return false
        }

        // Check for custom handler first (e.g., Runner's Capsule mode)
        if let handler = navigationHandler, handler(appId, path, animationType) {
            return true
        }

        // Direct platform calls - no need for complex preparation logic
        #if os(iOS)
        return iOSLxApp.handleNavigationDirect(
            appId: appId,
            path: path,
            pageInstanceId: pageInstanceId,
            animationType: animationType
        )
        #elseif os(macOS)
        macOSLxApp.handleNavigationDirect(
            appId: appId,
            path: path,
            pageInstanceId: pageInstanceId,
            animationType: animationType
        )
        return true
        #endif
    }

    nonisolated(unsafe) private static var nativeRegistrationPerformed = false

    /// Skip auto-opening window after initialization (for tools like Runner that manage their own windows)
    nonisolated(unsafe) internal static var skipAutoOpenWindow = false

    /// Custom handler for openLxApp - for tools like Runner that manage their own windows
    /// Return true to indicate the call was handled, false to use default behavior
    nonisolated(unsafe) internal static var openLxAppHandler: ((String, String) -> Bool)?

    /// Custom handler for navigation - for tools like Runner that manage their own windows
    /// Return true to indicate the call was handled, false to use default behavior
    nonisolated(unsafe) internal static var navigationHandler: ((String, String, LxAppAnimation) -> Bool)?

    /// Custom handler for openURL - for tools like Runner that own their browser presentation.
    nonisolated(unsafe) internal static var openUrlHandler: ((String, UInt64, String, OpenURLTarget) -> OpenURLHandlerResult)?

    /// Initialize the LxApp system (internal core initialization)
    internal static func initializeCore(autoOpenHome: Bool = true) {
        if instance != nil {
            return
        }

        #if !LINGXIA_NO_WEBVIEW
        if isWebViewSupported() {
            WebViewManager.registerRuntimeClasses()
        }
        #endif

        // Discover and invoke native host registration once before initialization.
        if !nativeRegistrationPerformed {
            registerNativeHostAddon()
            nativeRegistrationPerformed = true
        }

        if let info = LxAppRuntime.shared.info {
            bootstrapFromRuntimeInfo(info, autoOpenHome: autoOpenHome)
        } else {
            performInitialization(autoOpenHome: autoOpenHome)
        }
    }

    /// Check if LxApp system is initialized and ready for use
    internal static func isInitialized() -> Bool {
        return instance != nil
    }

    private static func bootstrapFromRuntimeInfo(
        _ info: LxAppRuntimeInfo,
        autoOpenHome: Bool
    ) {
        instance = LxAppCore()
        homeLxAppId = info.lxAppId
        capabilities = info.capabilities.rawValue

        if autoOpenHome && !skipAutoOpenWindow && info.lxAppId != nil {
            DispatchQueue.main.async {
                LxAppPlatform.openHomeLxApp()
            }
        }
    }

    private static func performInitialization(autoOpenHome: Bool) {
        // Get platform-specific directory configuration
        let directoryConfig = LxAppDirectoryFactory.createDirectoryConfig()

        LxAppDevBundles.waitPumpingRunLoop()
        let initResult = lingxiaInit(
            directoryConfig.dataPath, directoryConfig.cachesPath, Locale.lingxiaPreferredLanguages)

        if initResult.ok {
            LxAppHostFormFactor.applyPadFlag()
            LxAppAppearanceRegistry.observeHostLocale()
            GpuOverlays.start()
            instance = LxAppCore()
            let rawHomeAppId = initResult.home_app_id.toString()
            let homeAppId = rawHomeAppId.isEmpty ? nil : rawHomeAppId
            homeLxAppId = homeAppId
            capabilities = getAppCapabilities()
            #if !LINGXIA_NO_WEBVIEW
            if isWebViewSupported() && shouldEnableWebViewDebugging() {
                enableWebViewDebugging()
            }
            #endif
            os_log("LxApp initialized successfully with home app: %{public}@", log: log, type: .info, homeAppId ?? "none")

            // Auto-open home lxapp after initialization (unless skipped by external tools)
            if autoOpenHome && !skipAutoOpenWindow && homeAppId != nil {
                DispatchQueue.main.async {
                    LxAppPlatform.openHomeLxApp()
                }
            }
        } else {
            instance = nil
            LXLog.error("Failed to initialize native runtime: \(initResult.error.toString())", category: "LxAppCore")
        }
    }

    /// Enable WebView debugging
    internal static func enableWebViewDebugging() {
        WebViewManager.enableDebugging()
    }

    /// Called by `LxAppRuntime.initialize()` to ensure the native host addon
    /// is registered exactly once. Safe to call multiple times.
    internal static func registerNativeHostAddonOnce() {
        guard !nativeRegistrationPerformed else { return }
        registerNativeHostAddon()
        nativeRegistrationPerformed = true
    }

    private static func registerNativeHostAddon() {
        guard let registrar = resolveNativeHostAddonRegistrar() else {
            os_log("Native host addon registrar not found", log: log, type: .info)
            return
        }
        os_log("Registering native host addon", log: log, type: .info)
        registrar()
    }

    /// Discover the native host addon registrar symbol via `dlsym(RTLD_DEFAULT, ...)`.
    ///
    /// The host app (or its static Rust library) is expected to define:
    /// ```c
    /// void lingxia_register_host_addon(void);
    /// ```
    /// The corresponding `-u` linker flag in Package.swift ensures the symbol is
    /// not stripped even when the only reference is this runtime lookup.
    private static func resolveNativeHostAddonRegistrar() -> NativeHostAddonRegistrar? {
        // RTLD_DEFAULT (-2): search all loaded images in default order.
        let rtldDefault = UnsafeMutableRawPointer(bitPattern: -2)
        guard let raw = dlsym(rtldDefault, "lingxia_register_host_addon") else {
            return nil
        }
        return unsafeBitCast(raw, to: NativeHostAddonRegistrar.self)
    }

    /// Called by `LxAppController.close()` to close an LxApp from the Swift side.
    internal static func executeCloseLxApp(appId: String, sessionId: UInt64) {
        #if os(iOS)
        if iOSLxApp.getInstanceUnsafe() != nil {
            iOSLxApp.closeLxApp(appId: appId, sessionId: sessionId, notifyRuntime: true)
            return
        }
        #endif

        let accepted = onLxappClosed(appId, sessionId)
        if !accepted {
            os_log(
                "executeCloseLxApp ignored stale session for %{public}@ session=%{public}llu",
                log: log,
                type: .info,
                appId,
                sessionId
            )
        }
    }

    /// Check if app is home LxApp
    static func isHomeLxApp(_ appId: String) -> Bool {
        return appId == homeLxAppId
    }

    /// Set current app state - shared across platforms. `pageInstanceId`
    /// names the page at `path`; nil means the app's current page.
    static func setCurrentApp(appId: String, path: String, pageInstanceId: String?) {
        currentAppId = appId
        currentPath = path
        currentPageInstanceId = pageInstanceId

        #if !LINGXIA_NO_WEBVIEW
        // Update WebView cache when app/path changes
        if let sessionId = appSessions[appId], sessionId > 0 {
            currentWebView = WebViewManager.pageWebView(
                appId: appId,
                sessionId: sessionId,
                pageInstanceId: pageInstanceId
            )
        } else {
            currentWebView = nil
        }
        #endif
    }

    /// Get current path for active app - always returns definitive value, never nil
    static func getCurrentPath() -> String {
        guard currentAppId != nil else { return "/" }
        return currentPath.isEmpty ? "/" : currentPath
    }

    /// Update current path. `pageInstanceId` names the page at `path`; nil
    /// means the app's current page.
    static func setCurrentPath(_ path: String, pageInstanceId: String?) {
        guard let appId = currentAppId else { return }
        currentPath = path
        currentPageInstanceId = pageInstanceId

        #if !LINGXIA_NO_WEBVIEW
        // Update WebView cache when path changes
        if let sessionId = appSessions[appId], sessionId > 0 {
            currentWebView = WebViewManager.pageWebView(
                appId: appId,
                sessionId: sessionId,
                pageInstanceId: pageInstanceId
            )
        } else {
            currentWebView = nil
        }
        #endif
    }

    #if !LINGXIA_NO_WEBVIEW
    /// Get current WebView - cached for efficiency
    static func getCurrentWebView() -> WKWebView? {
        return currentWebView
    }
    #endif

    /// The current page's content view: its WebView, or its GPU view for a View page.
    static func getCurrentPageView() -> PlatformView? {
        #if !LINGXIA_NO_WEBVIEW
        if let webView = currentWebView { return webView }
        #endif
        guard let appId = currentAppId, let sessionId = appSessions[appId], sessionId > 0 else {
            return nil
        }
        let token = GpuPages.token(
            appId: appId, sessionId: sessionId, pageInstanceId: currentPageInstanceId)
        return token == 0 ? nil : GpuPages.existingView(for: token)
    }

    /// Get home LxApp ID
    static func getHomeLxAppId() -> String? {
        return homeLxAppId
    }

    static func sessionId(for appId: String) -> UInt64? {
        return appSessions[appId]
    }

    static func setSessionId(_ sessionId: UInt64, for appId: String) {
        if sessionId > 0 {
            appSessions[appId] = sessionId
        }
    }

    static func removeSessionId(for appId: String) {
        appSessions.removeValue(forKey: appId)
    }
}

/// Main LxApp interface - unified API for both iOS and macOS
/// This class provides a clean, consistent API that delegates to platform-specific implementations
@MainActor
final class LxApp {

    static let log = OSLog(subsystem: "LingXia", category: "LxApp")

    nonisolated static func executeOnMain<T: Sendable>(_ operation: @MainActor @Sendable () throws -> T) rethrows -> T {
        if Thread.isMainThread {
            return try MainActor.assumeIsolated {
                try operation()
            }
        } else {
            return try DispatchQueue.main.sync {
                try MainActor.assumeIsolated {
                    try operation()
                }
            }
        }
    }

    /// Fire-and-forget counterpart of `executeOnMain` for render-only bridges
    /// whose caller discards the result. A JS worker must never synchronously
    /// wait on the main queue: during a synchronous open the main thread is
    /// itself waiting on that worker, so `DispatchQueue.main.sync` deadlocks.
    nonisolated static func dispatchOnMain(_ operation: @MainActor @Sendable @escaping () -> Void) {
        if Thread.isMainThread {
            MainActor.assumeIsolated {
                operation()
            }
        } else {
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    operation()
                }
            }
        }
    }

    nonisolated(unsafe) internal static var skipAutoOpenWindow: Bool {
        get { LxAppCore.skipAutoOpenWindow }
        set { LxAppCore.skipAutoOpenWindow = newValue }
    }

    nonisolated(unsafe) internal static var openLxAppHandler: ((String, String) -> Bool)? {
        get { LxAppCore.openLxAppHandler }
        set { LxAppCore.openLxAppHandler = newValue }
    }

    nonisolated(unsafe) internal static var navigationHandler: ((String, String, LxAppAnimation) -> Bool)? {
        get { LxAppCore.navigationHandler }
        set { LxAppCore.navigationHandler = newValue }
    }

    nonisolated(unsafe) internal static var openUrlHandler: ((String, UInt64, String, OpenURLTarget) -> OpenURLHandlerResult)? {
        get { LxAppCore.openUrlHandler }
        set { LxAppCore.openUrlHandler = newValue }
    }

    public static func enableWebViewDebugging() {
        LxAppCore.enableWebViewDebugging()
    }

    #if os(iOS)
    /// Configure transparent system bars (iOS only)
    public static func configureTransparentSystemBars(viewController: UIViewController, lightStatusBarIcons: Bool = false) {
        LxAppPlatform.configureTransparentSystemBars(viewController: viewController, lightStatusBarIcons: lightStatusBarIcons)
    }
    #endif

    #if os(iOS)
    /// Get the topmost view controller (iOS only)
    public static func topViewController() -> UIViewController? {
        guard let windowScene = UIApplication.shared.connectedScenes.first as? UIWindowScene,
              let window = windowScene.windows.first,
              let rootViewController = window.rootViewController else {
            return nil
        }
        return LxAppViewHierarchyHelper.findTopmostViewController(from: rootViewController)
    }
    #endif

    /// Open home LxApp (internal use)
    internal static func openHomeLxApp() {
        LxAppPlatform.openHomeLxApp()
    }
}
