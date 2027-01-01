#if os(macOS)
import AppKit
#endif
import Foundation

/// Top-level entry point for the LingXia SDK.
@MainActor
public enum Lingxia {
    #if os(macOS)
    private static var launchURL: URL?
    #endif

    /// Posted on the main thread after the user changes the effective display
    /// language. Host-owned native chrome can observe this and rebuild its
    /// localized labels.
    public nonisolated static let displayLanguageDidChangeNotification =
        Notification.Name("LingxiaDisplayLanguageDidChange")

    /// Posted on the main thread after an lxapp registry refresh lands — the
    /// server's name or icon for some app changed. Chrome that draws lxapp rows
    /// observes this and repaints; the refresh is asynchronous, so the paint
    /// that triggered it has already finished by the time the answer arrives.
    public nonisolated static let lxAppRegistryDidChangeNotification =
        Notification.Name("LingxiaLxAppRegistryDidChange")

    /// Effective display language selected by the runtime after resolving a
    /// Runner session override, saved preference, and current system locale.
    ///
    /// Before `quickStart()`/`initializeRuntime()` completes, the Rust side
    /// cannot yet resolve a saved override, so this falls back to the real
    /// system locale (`Locale.current`) instead of silently returning a
    /// fixed default in the wrong language.
    public nonisolated static var displayLanguage: String {
        guard LxAppRuntime.isInitializedUnsafe else {
            return Locale.current.identifier
        }
        return getDisplayLanguage().toString()
    }

    nonisolated static var displayRightToLeft: Bool {
        Locale.characterDirection(forLanguage: displayLanguage) == .rightToLeft
    }

    static func resolvedShellConfiguration(
        from configuration: LxAppShellConfiguration,
        capabilities: LxAppCapabilities,
        homeAppId: String?
    ) -> LxAppShellConfiguration {
        var config = configuration
        guard case .hidden = config.sidebar,
              capabilities.contains(.browser),
              let homeAppId,
              !homeAppId.isEmpty else {
            return config
        }

        config.sidebar = .declarative(LxAppSidebarTree(sections: [
            LxAppSidebarSection(id: "home", tabs: [
                LxAppSidebarTab(
                    id: "home",
                    label: "Home",
                    icon: "house",
                    appId: homeAppId
                )
            ])
        ]))
        return config
    }

    /// Claim the notification-center delegate before the runtime exists.
    ///
    /// Call this from the host `App`'s `init()`. A notification tap that
    /// launched the process is handed over right after `didFinishLaunching`,
    /// and iOS discards it when nothing is listening yet — `quickStart()` from
    /// a view's `onAppear` is already too late, so a cold-start tap would open
    /// the product on its home page instead of the target it carried.
    ///
    /// Idempotent, cheap, and safe before `initializeRuntime()`: it wires one
    /// callback and starts nothing.
    public static func installNotificationDelegate() {
        #if os(macOS)
        MacLocalNotification.installDelegate()
        #elseif os(iOS)
        iOSPushManager.installDelegate()
        #endif
    }

    /// Initialize the LingXia runtime without touching the view layer.
    ///
    /// Use this entry point when building a custom integration around
    /// `LxAppController` / `LxAppHostView`.
    @MainActor
    @discardableResult
    public static func initializeRuntime() throws -> LxAppRuntimeInfo {
        CrashBacktrace.install()
        installNotificationDelegate()
        #if os(iOS)
        DevPairingManager.shared.bootstrapBeforePrefetch()
        #endif
        if LxAppRuntime.shared.info == nil { LxAppDevBundles.waitPumpingRunLoop() }
        do {
            let info = try LxAppRuntime.shared.initialize()
            #if os(macOS)
            macOSLxApp.installLifecycleObservers()
            if let url = launchURL {
                launchURL = nil
                LxApp.handleAppLink(url: url)
            }
            #endif
            #if os(iOS)
            DevPairingManager.shared.startBrowsing()
            #endif
            DevServiceMarkWindow.attachIfNeeded()
            return info
        } catch LxAppRuntimeError.alreadyInitialized {
            if let info = LxAppRuntime.shared.info {
                DevServiceMarkWindow.attachIfNeeded()
                return info
            }
            throw LxAppRuntimeError.initializationFailed(
                message: "runtime reported already initialized, but no runtime info is available"
            )
        }
    }

    /// Make a custom controller the active receiver for runtime-driven open /
    /// navigate / close callbacks. Advanced hosts that do not use the default
    /// shell should call this after creating their controller.
    @MainActor
    public static func activate(controller: LxAppController) {
        LxAppActiveHost.activate(controller: controller)
        DevServiceMarkWindow.attachIfNeeded()
    }

    public static func enableWebViewDebugging() {
        LxApp.enableWebViewDebugging()
    }

    public static func handleAppLink(url: URL) {
        #if os(macOS)
        if LxAppRuntime.shared.info == nil, url.scheme == "https" {
            launchURL = url
            return
        }
        #endif
        LxApp.handleAppLink(url: url)
    }

    @MainActor
    public static func handleAppActivation() -> Bool {
        #if os(macOS)
        return LxAppMacAppUIRuntime.handleAppActivation()
        #else
        return false
        #endif
    }

    #if os(macOS)
    /// Return this from `applicationShouldTerminate`: it asks the user first when programs are still
    /// running in the terminal.
    @MainActor
    public static func handleAppTermination() -> NSApplication.TerminateReply {
        LxAppMacAppUIRuntime.handleAppTermination()
    }
    #endif

    /// Run the product's command line and exit, when this process was invoked
    /// as one.
    ///
    /// Call this at the very top of `main`, before AppKit: the product's
    /// executable doubles as its command line, and a command must neither open
    /// a window nor initialize the runtime — initialization opens the app's
    /// databases and would collide with an instance already running.
    ///
    /// Returns normally when the process should carry on and become the app.
    public static func runProductCommandIfInvoked() {
        // Registration only publishes the linked host addon. It does not
        // initialize AppKit or LingXia, and lets Rust install host-owned CLI
        // commands before it classifies and parses this process's arguments.
        LxAppCore.registerNativeHostAddonOnce()
        let directories = LxAppDirectoryFactory.createDirectoryConfig()
        let code = productRunCliIfInvoked(directories.dataPath)
        if code >= 0 {
            exit(code)
        }
        // Becoming the app: start a dev session's bundle pull while AppKit launches.
        LxAppDevBundles.start()
    }

    #if os(macOS)
    /// Default product entry point: loads bundled `app.json` plus
    /// `macos-ui.json` / `ui.json` and uses them to build the host shell.
    ///
    /// ```swift
    /// @main struct MyApp: App {
    ///     init() {
    ///         try! Lingxia.quickStart()
    ///     }
    /// }
    /// ```
    @MainActor
    @discardableResult
    public static func quickStart() throws -> LxAppShell {
        if let currentShell = LxAppActiveHost.activeShell {
            currentShell.show()
            return currentShell
        }

        let bundleConfig = try LxAppAppUIBundleLoader.loadFromMainBundle()
        _ = try initializeRuntime()

        let controller = LxAppController()
        let shellConfiguration = LxAppShellConfiguration(
            sidebar: .declarative(.init()),
            toolbar: .declarative(.default)
        )
        let shell = LxAppShell(
            controller: controller,
            configuration: shellConfiguration,
            startupBehavior: .managedByAppUI
        )
        let hostRuntime = try LxAppMacAppUIRuntime(
            bundleConfig: bundleConfig,
            controller: controller,
            shell: shell
        )
        shell.retainAppUIRuntime(hostRuntime)
        try hostRuntime.start()
        DevServiceMarkWindow.attachIfNeeded()
        LxAppMacMainMenu.installIfNeeded()
        return shell
    }
    #else
    /// Default product entry point: puts the launch cover on screen first,
    /// then boots the runtime underneath it. The boot blocks the main
    /// thread, so running it before the cover's frame would keep the launch
    /// screen up through the entire initialization; deferred two frames, the
    /// cover is already what the user is looking at while the runtime boots.
    ///
    /// ```swift
    /// @main struct MyApp: App {
    ///     init() {
    ///         try! Lingxia.quickStart()
    ///     }
    /// }
    /// ```
    @MainActor
    public static func quickStart() throws {
        if !LxAppRuntime.shared.isInitialized { LingXiaSplashOverlay.attachIfNeeded() }
        let coverShown = DispatchTime.now() + 0.032
        // A dev session's bundle pull runs off the main thread under the cover.
        LxAppDevBundles.whenFinished {
            DispatchQueue.main.asyncAfter(deadline: max(coverShown, .now())) {
                do {
                    _ = try startShell()
                } catch {
                    NSLog("Lingxia.quickStart failed: \(error)")
                }
            }
        }
    }

    @MainActor
    private static func startShell() throws -> LxAppShell {
        if let currentShell = LxAppActiveHost.activeShell {
            currentShell.show()
            return currentShell
        }

        let info = try initializeRuntime()
        DevServiceMarkWindow.attachIfNeeded()
        let controller = LxAppController()
        let config = resolvedShellConfiguration(
            from: LxAppShellConfiguration(),
            capabilities: info.capabilities,
            homeAppId: info.lxAppId
        )

        let shell = LxAppShell(controller: controller, configuration: config)
        shell.show()
        return shell
    }
    #endif
}
