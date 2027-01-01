import Foundation

#if os(macOS)
import AppKit
#if !LINGXIA_NO_WEBVIEW
import WebKit
#endif

/// Tooling-only SPI consumed by `tools/lingxia-runner`.
@_spi(Runner) public enum LingxiaRunnerSPI {
    /// The lxapp's own capsule actions, as the runtime publishes them.
    ///
    /// The runner had a byte-for-byte copy of this decoder, down to the same
    /// `prefix(7)`, and had lost the token helper along the way — so it built
    /// action tokens by hand in a format only this type defines.
    public enum MoreActions {
        public typealias Snapshot = LxAppMoreActionSnapshot
        public typealias Item = LxAppMoreActionItem

        public static func load(appId: String) -> Snapshot {
            LxAppMoreActionSnapshot.load(appId: appId)
        }
    }

    /// The page transition every macOS host shares.
    ///
    /// The runner draws its own phone chrome but must not draw its own page
    /// animation: when it did, the two implementations drifted and the same
    /// defects had to be fixed twice.
    public typealias PageTransition = LxAppPageTransition

    @MainActor
    public enum Runtime {
        /// Handler receives `(ownerAppId, ownerSessionId, url, aside)`; `aside`
        /// marks an `{ url } with placement: 'aside'` open for compact one-row chrome.
        public static func setOpenUrlHandler(
            _ handler: @escaping (String, UInt64, String, Bool) -> Bool
        ) {
            RunnerBridge.setOpenUrlHandler(handler)
        }

        /// Handler receives `(appId, path, refreshing)` when the Runner owns
        /// the lxapp surface instead of the SDK's standard host controller.
        public static func sessionId(for appId: String) -> UInt64? {
            RunnerBridge.sessionId(for: appId)
        }

        public static func currentAppId() -> String? {
            RunnerBridge.currentAppId()
        }

        public static func currentPath() -> String {
            RunnerBridge.currentPath()
        }

        @MainActor
        @discardableResult
        public static func removeShellTab(for appId: String) -> String? {
            RunnerBridge.removeShellTab(for: appId)
        }

        public static func setSessionId(_ sessionId: UInt64, for appId: String) {
            RunnerBridge.setSessionId(sessionId, for: appId)
        }

        public static func removeSessionId(for appId: String) {
            RunnerBridge.removeSessionId(for: appId)
        }

        /// `pageInstanceId` names the page at `path`; nil means the app's
        /// current page.
        public static func setCurrentApp(
            appId: String,
            path: String,
            pageInstanceId: String? = nil
        ) {
            RunnerBridge.setCurrentApp(appId: appId, path: path, pageInstanceId: pageInstanceId)
        }

        public static func setCurrentPath(_ path: String, pageInstanceId: String? = nil) {
            RunnerBridge.setCurrentPath(path, pageInstanceId: pageInstanceId)
        }
    }

    @MainActor
    public enum WebView {
        #if !LINGXIA_NO_WEBVIEW
        public static func current() -> WKWebView? {
            RunnerBridge.currentWebView()
        }

        public static func removeCurrentFromSuperview() {
            RunnerBridge.removeCurrentWebViewFromSuperview()
        }
        #endif

        /// The WebView of a page of `appId`: the instance named, or the
        /// app's current page when `pageInstanceId` is nil.
        #if !LINGXIA_NO_WEBVIEW
        public static func page(appId: String, pageInstanceId: String? = nil) -> WKWebView? {
            RunnerBridge.pageWebView(appId: appId, pageInstanceId: pageInstanceId)
        }

        public static func attach(_ webView: WKWebView, to container: NSView) {
            RunnerBridge.attachWebView(webView, to: container)
        }

        public static func attachLxApp(_ webView: WKWebView, to container: NSView) {
            // Bound floating surfaces to the lxapp's
            // render container so they stay within the device frame.
            LxAppSurface.hostAnchorView = container
            RunnerBridge.attachLxAppWebView(webView, to: container)
        }
        #endif

        public static func configureUserAgentOverride(
            _ userAgent: String?,
            reloadExisting: Bool
        ) -> Bool {
            RunnerBridge.configureUserAgentOverride(
                userAgent,
                reloadExisting: reloadExisting
            )
        }

        /// App id of the built-in browser, which owns in-page new-tab requests
        /// (`target="_blank"` / `window.open`).
        public static var builtinBrowserAppId: String {
            RunnerBridge.builtinBrowserAppId()
        }

        public static func openBrowserTab(
            ownerAppId: String,
            ownerSessionId: UInt64,
            url: String,
            aside: Bool = false
        ) -> String? {
            RunnerBridge.createBrowserTab(
                ownerAppId: ownerAppId,
                ownerSessionId: ownerSessionId,
                url: url,
                aside: aside
            )
        }

        /// Opens a tab in the managed browser group without an lxapp owner.
        public static func openBrowserTab(url: String) -> String? {
            RunnerBridge.createUnownedBrowserTab(url: url)
        }

        /// Whether the tab belongs to the API-managed aside browser group.
        public static func browserTabIsAside(tabId: String) -> Bool {
            RunnerBridge.browserTabIsAside(tabId: tabId)
        }

        public static func browserTabIds() -> [String] {
            RunnerBridge.browserTabIds()
        }

        public static func browserCurrentTabId() -> String? {
            RunnerBridge.browserCurrentTabId()
        }

        #if !LINGXIA_NO_WEBVIEW
        public static func browserTabWebView(tabId: String) -> WKWebView? {
            RunnerBridge.browserTabWebView(tabId: tabId)
        }
        #endif

        /// Navigate a browser tab via the managed browser runtime (tracks the
        /// tab URL and applies navigation policy) — unlike a raw `WKWebView.load`.
        public static func navigateBrowserTab(tabId: String, url: String) -> Bool {
            RunnerBridge.navigateBrowserTab(tabId: tabId, url: url)
        }

        public static func closeBrowserTab(tabId: String) -> Bool {
            RunnerBridge.closeBrowserTab(tabId: tabId)
        }

        /// What a submitted address does: load `url`, or hand the words to the browser's web UI,
        /// which loads their results in the tab. Nil when the input goes nowhere.
        public enum AddressSubmission {
            case navigate(url: String, displayText: String)
            case search
        }

        public static func handleAddressSubmission(
            rawInput: String,
            currentURL: String?,
            tabId: String
        ) -> AddressSubmission? {
            RunnerBridge.handleBrowserAddressSubmission(
                rawInput: rawInput,
                currentURL: currentURL,
                tabId: tabId
            )
        }
    }

    @MainActor
    public enum PageChrome {
        /// Register the host's capsule geometry, in the lxapp page's CSS pixel
        /// space (the runtime republishes Page Chrome when it needs it). Return
        /// nil while the capsule is hidden.
        public static func setCapsuleRectProvider(
            _ provider: @escaping (String) -> [String: Double]?
        ) {
            LxAppCapsuleButtons.capsuleRectProvider = provider
        }

        /// Register how far the host's floating tab bar covers the lxapp page from below, in CSS
        /// pixels. Return nil when it has none.
        public static func setTabBarInsetProvider(_ provider: @escaping (String) -> Double?) {
            LxAppCapsuleButtons.immersiveTabBarInsetProvider = provider
        }

        /// The current page's content view, WebView or GPU view: the space a capsule rect is in.
        public static func currentPageView() -> NSView? {
            LxAppCore.getCurrentPageView()
        }

        /// Recompute and publish Page Chrome after host-owned geometry changes.
        @discardableResult
        public static func republish(appId: String) -> Bool {
            RunnerBridge.syncHostUI(appId: appId)
        }
    }

    @MainActor
    public enum Tabs {
        public typealias Config = TabBar
        public static let stateChangedNotification = Notification.Name("TabBarDataChanged")

        public static func config(for appId: String) -> Config? {
            RunnerBridge.tabBar(appId: appId)
        }

        /// Signal that the runner chrome finished applying a tabbar state
        /// change; resolves any awaited tabbar update.
        @MainActor
        public static func updateApplied(appId: String) {
            TabBarUpdateWaiters.complete(appId)
        }

        public static func isTransparent(_ colorValue: UInt32) -> Bool {
            RunnerBridge.isTabBarTransparent(colorValue)
        }

        public static func makeView(
            config: Config,
            appId: String,
            onSelect: @escaping (Int, String) -> Void
        ) -> NSView {
            RunnerBridge.makeTabBarView(config: config, appId: appId, onSelect: onSelect)
        }

        public static func refresh(_ view: NSView?) {
            RunnerBridge.refreshTabBarView(view)
        }

        /// Tell the strip which shape it is standing in. A phone-shaped host
        /// has room for five slots and folds the rest behind "more"; desktop
        /// and tablet shapes lay every item out.
        public static func setCompact(_ view: NSView?, compact: Bool) {
            RunnerBridge.setTabBarCompact(view, compact: compact)
        }

        /// Whether a phone floats this bar over the page as a capsule.
        public static func floats(_ config: Config) -> Bool { config.floatsOnPhone }

        public static let floatingHeight = TabBarMetrics.capsuleHeight

        /// The iOS host's gap between a floating bar and the screen's bottom edge.
        public static func floatingGap(safeBottom: CGFloat) -> CGFloat {
            TabBarMetrics.capsuleBottomGap(safeBottom: safeBottom)
        }

        /// Float an immersive bar as a phone `screenWidth` wide does, `gap` above its bottom
        /// edge; `page` is the GPU page under it, or nil. Lengths in the phone's points.
        public static func setPhone(_ view: NSView?, screenWidth: CGFloat, gap: CGFloat, page: NSView?) {
            RunnerBridge.setTabBarPhone(view, screenWidth: screenWidth, gap: gap, page: page)
        }

        /// Scale SDK-owned tabbar chrome with a device frame reduced to fit the
        /// Runner's current display.
        public static func setDisplayScale(_ view: NSView?, scale: CGFloat) {
            RunnerBridge.setTabBarDisplayScale(view, scale: scale)
        }

        /// Tell the runtime which machine it is standing in for, so a tab item
        /// declared `showOn: ["mobile"]` appears in a phone shape and not in a
        /// desktop one, and pull-to-refresh slides the page over a spinner as
        /// on a device instead of showing the desktop refresh bar. A tablet
        /// stays mobile and sets `pad` so the compact strip uses the ten-item
        /// declaration cap. Only the runner simulates a host it was not built
        /// for.
        public static func setSimulatedHostClass(mobile: Bool, pad: Bool = false) {
            RunnerBridge.setSimulatedHostClass(mobile: mobile, pad: pad)
        }

        public static func setSelectedIndex(
            _ view: NSView?,
            index: Int,
            notifyListener: Bool
        ) {
            RunnerBridge.setTabBarSelectedIndex(view, index: index, notifyListener: notifyListener)
        }
    }

    @MainActor
    public enum PullToRefresh {
        /// Height of runner chrome (a simulated status bar) covering the top
        /// of a page container, so a mobile pull-to-refresh spinner and hold
        /// clear it the way a device's safe area does.
        public static func setTopInsetProvider(_ provider: ((NSView) -> CGFloat)?) {
            RunnerBridge.setPullToRefreshTopInsetProvider(provider)
        }
    }

    @MainActor
    public enum NavigationBars {
        public typealias State = NavigationBarState
        public static let stateChangedNotification = Notification.Name("NavBarDataChanged")

        public static func state(
            appId: String,
            path: String
        ) -> State? {
            RunnerBridge.navigationBarState(appId: appId, path: path)
        }

        public static func updateState(appId: String, path: String) {
            RunnerBridge.updateNavigationBarState(appId: appId, path: path)
        }

        public static func currentState() -> State? {
            RunnerBridge.navigationBarCurrentState()
        }
    }

    @MainActor
    public enum Assets {
        public static func image(named name: String, size: CGSize? = nil) -> NSImage? {
            RunnerBridge.icon(named: name, size: size)
        }
    }

    @MainActor
    public enum SurfaceShell {
        public static func make(controller: LxAppController) -> LxAppShell {
            RunnerBridge.makeSurfaceShell(controller: controller)
        }

        public static func activate(_ shell: LxAppShell) {
            RunnerBridge.activateSurfaceShell(shell)
        }

        /// Moves the live URL asides between `shell` and the phone frame's side panel, page
        /// state intact. Into the phone once its screen is up; into the shell once it is active
        /// and before the lxapp opens there.
        public static func moveAsides(_ shell: LxAppShell, intoPhone: Bool) {
            LxAppSurface.moveAsides(to: intoPhone ? .phone : .shell, shell: shell)
        }

        /// Gives the core this shell's width now, so a commit that follows is laid out for it.
        public static func reportWidth(_ shell: LxAppShell) {
            shell.reportSurfaceWidth()
        }

        public static func setTrafficLightsVisible(_ shell: LxAppShell, visible: Bool) {
            RunnerBridge.setSurfaceShellTrafficLightsVisible(shell, visible: visible)
        }

        public static func setTopAccessory(_ shell: LxAppShell, view: NSView?, height: CGFloat) {
            RunnerBridge.setSurfaceShellTopAccessory(shell, view: view, height: height)
        }

        /// The shell's window keeps a simulated device's size on a screen too small for it.
        public static func setKeepsSizeOffScreen(_ shell: LxAppShell, keeps: Bool) {
            (shell.window as? LxAppWindow)?.keepsSizeOffScreen = keeps
        }

        public static func setDeviceCompactProjectionEnabled(
            _ shell: LxAppShell,
            enabled: Bool
        ) {
            RunnerBridge.setSurfaceShellDeviceCompactProjectionEnabled(shell, enabled: enabled)
        }

        public static func setBrowserPageActionsVisible(
            _ shell: LxAppShell,
            visible: Bool
        ) {
            RunnerBridge.setSurfaceShellBrowserPageActionsVisible(shell, visible: visible)
        }

        public static func setBrowserRootVisible(_ shell: LxAppShell, visible: Bool) {
            RunnerBridge.setSurfaceShellBrowserRootVisible(shell, visible: visible)
        }

        public static func setBrowserClosesWindowOnLastTab(
            _ shell: LxAppShell,
            enabled: Bool
        ) {
            RunnerBridge.setSurfaceShellBrowserClosesWindowOnLastTab(shell, enabled: enabled)
        }

        public static func open(
            _ shell: LxAppShell,
            appId: String,
            path: String,
            pageInstanceId: String? = nil,
            sessionId: UInt64
        ) {
            RunnerBridge.openInSurfaceShell(
                shell,
                appId: appId,
                path: path,
                pageInstanceId: pageInstanceId,
                sessionId: sessionId
            )
        }

        public static func navigate(
            _ shell: LxAppShell,
            appId: String,
            path: String,
            pageInstanceId: String? = nil,
            animationType: LxAppAnimation
        ) {
            RunnerBridge.navigateSurfaceShell(
                shell,
                appId: appId,
                path: path,
                pageInstanceId: pageInstanceId,
                animationType: animationType
            )
        }

        public static func presentBrowserTab(_ shell: LxAppShell, tabId: String) {
            RunnerBridge.presentBrowserTabInSurfaceShell(shell, tabId: tabId)
        }

        /// The viewport `appId`'s page has in the shell, or nil before it is laid out.
        public static func viewportSize(_ shell: LxAppShell, appId: String) -> CGSize? {
            shell.surfaceViewportSize(appId: appId)
        }
    }

    /// The side panel over the phone screen.
    @MainActor
    public enum PhoneAside {
        /// The device's status bar height on the screen; the panel's strip starts below it.
        public static func setStatusInset(_ inset: @escaping @MainActor () -> CGFloat) {
            LxAppPhoneAsideRegion.statusInset = inset
        }
    }

    /// One viewport per lxapp reaches the core: the presenting host's.
    @MainActor
    public enum SurfaceViewport {
        /// `host` (a window) presents `appId` from now on; other hosts' reports are dropped.
        /// Once the switch settles, `measure` gives the page's viewport in its own points, or
        /// nil while it cannot yet.
        public static func present(appId: String, by host: AnyObject, measure: @escaping @MainActor () -> CGSize?) {
            SurfaceViewportPresenter.present(appId: appId, by: host, measure: measure)
        }

        /// Whether a report from `host` reaches the core.
        public static func admits(appId: String, from host: AnyObject?) -> Bool {
            SurfaceViewportPresenter.admits(appId: appId, from: host)
        }

        public static func devicePoints(_ size: CGSize, displayScale: CGFloat) -> CGSize {
            SurfaceViewportPresenter.devicePoints(size, displayScale: displayScale)
        }

        /// Lay open floats (covers, sheets, drawers) out again over the window that now
        /// presents their lxapp; call after the device, posture or orientation changes.
        public static func relayoutFloats() {
            LxAppSurface.relayoutFloats()
        }
    }

    /// GPU pages in the Runner's simulated phone, mounted as the macOS lxapp host mounts them.
    @MainActor
    public enum GpuPage {
        /// The page's GPU view, or nil when it renders in a WebView.
        public static func view(appId: String, pageInstanceId: String?) -> NSView? {
            guard let session = RunnerBridge.sessionId(for: appId) else { return nil }
            return GpuPageMount.view(appId: appId, sessionId: session, pageInstanceId: pageInstanceId)
        }

        /// Pin `view` in `container`; the GPU page there stays on screen until `view` has a
        /// frame to open on (see `GpuPageMount.attach(_:to:over:retired:)`).
        public static func attach(_ view: NSView, to container: NSView) {
            guard let view = view as? GpuPageView else { return }
            // Surfaces find the phone's screen from here, as from a WebView page's container.
            LxAppSurface.hostAnchorView = container
            GpuPageMount.attach(view, to: container, over: true)
        }

        public static func detach(_ view: NSView?) {
            GpuPageMount.detach(view)
        }

        /// Every GPU page in `container`, including one still on screen under a new page.
        public static func detachAll(in container: NSView) {
            GpuPageMount.detachAll(in: container)
        }

        public static func shown(appId: String, path: String) {
            GpuPageMount.shown(appId: appId, path: path)
        }

        /// Calls `ready` once the page exists (a GPU page has no WebView to wait for).
        public static func whenReady(
            appId: String, pageInstanceId: String?, _ ready: @escaping @MainActor (Bool) -> Void
        ) {
            WebViewManager.awaitPageWebView(
                appId: appId, sessionId: RunnerBridge.sessionId(for: appId) ?? 0,
                pageInstanceId: pageInstanceId, completion: ready)
        }

        /// The simulated phone around the page: its viewport, its system bars, the host bars
        /// drawn over the page and its width, in the phone's points. The page lays out in
        /// `viewport` however small the view is shown.
        public static func simulate(
            _ view: NSView, viewport: CGSize, safeArea: NSEdgeInsets, chromeTop: CGFloat,
            chromeBottom: CGFloat
        ) {
            (view as? GpuPageView)?.simulation = .init(
                viewport: viewport, safeArea: safeArea, chromeTop: chromeTop,
                chromeBottom: chromeBottom)
        }

        /// Pages measure themselves once, after all of `change`.
        public static func changeDevice(_ change: () -> Void) {
            GpuPages.changeDevice(change)
        }

        /// Takes `window` off screen for another one, which gets the toasts and dialogs from now on.
        public static func hideForAnotherWindow(_ window: NSWindow) {
            window.orderOut(nil)
            GpuOverlays.replaced(window)
        }

        /// `window` takes its lxapp's toasts and dialogs: shown again behind another app, it gets
        /// neither focus nor a visibility change that would tell.
        public static func shown(_ window: NSWindow) {
            GpuOverlays.presents(window, touched: true)
        }

        /// The simulated device's pixels per point: GPU pages report it and render at it
        /// whatever screen their window is on. Nil follows the window's screen.
        public static func setPixelRatio(_ ratio: CGFloat?) {
            GpuPages.simulatedPixelRatio = ratio
        }

        /// The simulated device's hardware as JSON, by which its pages show glass or not. Nil
        /// goes by the Mac's own.
        public static func setHardware(_ json: String?) {
            GpuPages.simulatedHardware = json
        }

        /// The simulated foldable device's local hinge JSON (`{x,y,width,height,orientation,posture}`),
        /// or nil when no hinge intersects the screen.
        public static func setHinge(_ hingeJson: String?) {
            GpuPages.simulatedHinge = hingeJson
        }

        /// Window points above the simulated screen in a shell window, so a docked page's
        /// hinge is measured from the screen's top rather than the window's.
        public static func setScreenTopInset(_ inset: CGFloat) {
            GpuPages.simulatedScreenTopInset = inset
        }

        /// The simulated device's system text size (a factor of the default) and its
        /// increased-contrast setting, which GPU pages read as their environment's. Nil
        /// follows the Mac.
        public static func setAccessibility(textScale: CGFloat?, highContrast: Bool?) {
            let bars = GpuPages.simulatedTextScale != textScale
            GpuPages.simulatedTextScale = textScale
            GpuPages.simulatedHighContrast = highContrast
            if bars { NotificationCenter.default.post(name: .tabBarStateChanged, object: nil) }
        }

        /// Called when a top-layer dialog opens or closes: lift the page above the phone's bars.
        public static func onTopLayer(_ view: NSView, _ handler: @escaping @MainActor (Bool) -> Void) {
            guard let page = view as? GpuPageView else { return }
            page.topLayerChanged = handler
            // A page can come back with its dialog still open.
            if page.topLayerOpen { handler(true) }
        }

        /// The colour the page asks its host to paint around it, once its first frame resolved it.
        public static func canvas(_ view: NSView) -> NSColor? {
            (view as? GpuPageView)?.chrome?.canvas
        }

        public static let chromeChanged = GpuHostChrome.changed
    }
}

#else

/// Tooling-only SPI is macOS-only. The symbol still exists on non-macOS
/// targets so the package can compile for iOS without exposing any runner APIs.
@_spi(Runner) public enum LingxiaRunnerSPI {}

#endif
