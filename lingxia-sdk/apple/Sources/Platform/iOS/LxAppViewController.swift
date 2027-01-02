#if os(iOS)
import UIKit
import SwiftUI
#if !LINGXIA_NO_WEBVIEW
import WebKit
#endif
import os.log
import Combine
import CLingXiaRustAPI
@preconcurrency import ObjectiveC

// Log instance outside of @MainActor to avoid isolation issues
private let lxAppViewControllerLog = OSLog(subsystem: "LingXia", category: "LxAppViewController")

/// Page root that prefers the tab strip for hits in its rect. A newly attached
/// WKWebView's remote layer otherwise steals those taps — first "more" works,
/// the second (after switchTab) does not.
private final class LxAppRootContainer: UIView {
    weak var tabBarHitTarget: UIView?

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        // A GPU page above the bars holds an open dialog; the bars under it take nothing.
        if subviews.last is GpuPageView { return super.hitTest(point, with: event) }
        if let tabBar = tabBarHitTarget,
           !tabBar.isHidden,
           tabBar.alpha > 0.01,
           tabBar.frame.contains(point) {
            let local = convert(point, to: tabBar)
            if let hit = tabBar.hitTest(local, with: event) { return hit }
            // Beside a capsule the touch is the page's under the bar.
            if (tabBar as? LingXiaTabBar)?.isCapsule == true { return super.hitTest(point, with: event) }
            return tabBar
        }
        return super.hitTest(point, with: event)
    }
}

@MainActor
final class LxAppViewController: UIViewController, ObservableObject {
    private static let log = lxAppViewControllerLog

    // Platform-specific UI constraint only - WebView is managed by WebViewManager
    private var currentWebViewTopConstraint: NSLayoutConstraint?
    private var currentWebViewBottomConstraint: NSLayoutConstraint?

    internal var rootContainer: UIView!
    /// The main's right edge; a docked side panel insets it.
    private var rootRightConstraint: NSLayoutConstraint?
    private(set) var asideRegion: LxAppAsideRegion?
    private var overflowHostView: UIView?
    private var overflowHostBottom: NSLayoutConstraint?
    private var webViewContainer: UIView!
    /// The GPU page on screen, when the current page renders natively.
    private weak var activeGpuView: UIView?
    #if !LINGXIA_NO_WEBVIEW
    /// Counts page presentations: a slide that ends after a newer one began must not show its page.
    private var presentationSeq = 0
    /// The WebView the latest presentation shows; nil for a GPU page.
    private weak var presentedWebView: WKWebView?
    #endif
    nonisolated(unsafe) private var gpuChromeObserver: NSObjectProtocol?
    private var globalCapsuleButton: UIView?
    var globalNavigationBar: LingXiaNavigationBar?
    var currentTabBar: LingXiaTabBar? {
        didSet {
            if currentTabBar == nil {
                NSLayoutConstraint.deactivate(capsuleVertical)
                capsuleVertical.removeAll()
            }
            LxAppCapsuleButtons.activeTabBarView = currentTabBar
        }
    }
    /// The GPU page on screen has not shown a frame yet; its tab bar keeps a solid plate.
    private var gpuFramePending = false
    private var cancellables = Set<AnyCancellable>()
    private var backEdgePanGesture: UIScreenEdgePanGestureRecognizer?
    #if !LINGXIA_NO_WEBVIEW
    private var pullToRefreshHelper: PullToRefreshHelper?
    #endif
    private var currentSessionId: UInt64 = 0
    private var runtimeOrientationMask: UIInterfaceOrientationMask = .allButUpsideDown
    private var runtimePreferredOrientation: UIInterfaceOrientation = .portrait
    /// The window's orientation when a lock began, to return to when it ends.
    private var orientationBeforeLock: UIInterfaceOrientationMask?
    /// A return to `orientationBeforeLock` in flight: the sensor is freed once the window is there.
    private var pendingRelease: (orientation: UIInterfaceOrientationMask, deadline: DispatchWorkItem)?
    private var rotationsInFlight = 0

    // Store pending navigation state for deferred NavigationBar initialization
    private var pendingNavigationState: (appId: String, path: String)?
    // The most recently requested navigation target. Retry loops compare
    // against this, never against the *attached* path — that one only updates
    // after a successful attach, so a first-resolve miss (WebView still
    // registering) would strand every retry and leave the container blank.
    private var pendingNavigationPath: String?
    private var pendingNavigationPageId: String?
    nonisolated(unsafe) private var closeAppObserver: NSObjectProtocol?
    nonisolated(unsafe) private var tabBarObserver: NSObjectProtocol?

    #if !LINGXIA_NO_WEBVIEW
    internal func getCurrentWebView() -> WKWebView? {
        return LxAppCore.getCurrentWebView()
    }
    #endif

    private var isSheetHosted: Bool {
        sheetDismissHandler != nil
    }

    // A sheet and its opener keep painting their own bars while the sheet has focus.
    lazy var navigationState = isSheetHosted ? NavigationBarStateManager() : NavigationBarStateManager.shared
    private var hostedAppId: String?
    var chromeAppId: String? { hostedAppId ?? currentTabBar?.appId ?? LxAppCore.currentAppId }
    var chromePath: String {
        chromeAppId == LxAppCore.currentAppId ? getCurrentPath() : navigationState.currentPath
    }

    private var statusBarHeight: CGFloat {
        return isSheetHosted ? 0 : LxAppTheme.getStatusBarHeight()
    }

    private var navigationAreaHeight: CGFloat {
        guard let currentAppId = LxAppCore.currentAppId else {
            return 0
        }

        if shouldUseTransparentMode(for: currentAppId) {
            return 0
        } else {
            return statusBarHeight + NavigationBarState.DEFAULT_HEIGHT
        }
    }

    private func shouldUseTransparentMode(for appId: String, path: String? = nil) -> Bool {
        guard !appId.isEmpty, isViewLoaded else { return false }

        let currentPath = path ?? getCurrentPath()
        guard !currentPath.isEmpty else { return false }

        guard LxAppCore.isInitialized(), !appId.isEmpty, !currentPath.isEmpty else {
            return false
        }

        let navState = lingxia.getNavigationBarState(appId, currentPath)
        return !navState.show_navbar
    }

    public override init(nibName nibNameOrNil: String?, bundle nibBundleOrNil: Bundle?) {
        super.init(nibName: nibNameOrNil, bundle: nibBundleOrNil)
        setupNotificationObservers()
        configureSystemNavigationBar()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    public override func viewDidLoad() {
        super.viewDidLoad()

        configureEdgeToEdgeDisplay()

        //  Allow animation to extend beyond main view bounds
        view.clipsToBounds = false

        // Use the host-declared light canvas until an lxapp resolves its
        // appearance. A fixed black launch backing leaks through native chrome
        // while a transparent page changes to a default-navbar page.
        view.backgroundColor = resolvedCanvasColor()

        setupUI()

        registerForTraitChanges([HostRolesTrait.self]) { (self: Self, _: UITraitCollection) in
            guard let appId = self.chromeAppId, self.rootContainer != nil else { return }
            UIView.performWithoutAnimation {
                self.updateNavigationBarContent(appId: appId, path: self.chromePath)
                self.currentTabBar?.restyle()
                self.restylePage()
            }
        }
        registerForTraitChanges([UITraitUserInterfaceStyle.self]) { (self: Self, _: UITraitCollection) in
            self.setNeedsStatusBarAppearanceUpdate()
        }
    }

    public override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        if let scene = view.window?.windowScene { LxSensors.update(scene) }

        // Apply transparency and styling for current app
        if let currentAppId = chromeAppId, currentAppId == LxAppCore.currentAppId {
            // CRITICAL FIX: Ensure NavigationBarStateManager is updated before applying styling
            let currentPath = LxAppCore.getCurrentPath()
            navigationState.updateState(appId: currentAppId, path: currentPath)
            applyAppStyling(for: currentAppId)
            _ = applyOrientationFromRuntime(for: currentAppId)
        }
    }

    public override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        if let scene = view.window?.windowScene { LxSensors.update(scene) }
        if !isSheetHosted {
            LxAppCapsuleButtons.syncCapsuleTop()
        }
        updateCapsulePlacement()
        reportSurfaceWidth()
        asideRegion?.layout()
    }

    private struct ReportedSurfaceSize: Equatable {
        let appId: String
        let width: CGFloat
        let height: CGFloat
    }

    private var lastReportedSurfaceSize: ReportedSurfaceSize?

    /// Set while a sheet's height follows a drag or a settle: the size the app reads is
    /// reported once it comes to rest, not on every frame.
    var holdsSurfaceReports = false {
        didSet {
            if oldValue && !holdsSurfaceReports && isViewLoaded { reportSurfaceWidth() }
        }
    }

    /// Makes room for a docked side panel at the right edge.
    func setAsideInset(_ inset: CGFloat) {
        guard let constraint = rootRightConstraint, constraint.constant != -inset else { return }
        constraint.constant = -inset
        // A right-to-left capsule sits on the left, clear of the panel.
        let rtl = view.effectiveUserInterfaceLayoutDirection == .rightToLeft
        LxAppCapsuleButtons.setTrailingInset(rtl ? 0 : inset)
        view.setNeedsLayout()
    }

    /// The app's accent, which the collapsed side panel's tongue takes.
    var asideAccentColor: UIColor {
        if let selected = currentTabBar?.config?.selected_color {
            return PlatformColor(argb: selected)
        }
        return view.tintColor
    }

    /// Seed the adaptive surface graph with the current container width so the
    /// core can derive the adaptive context (sizeClass) and drive present_layout.
    /// macOS does this from the desktop shell; the phone host does it here, on
    /// every layout pass (covers first layout, rotation, and size changes).
    /// Reports only a size the core has not had for this app, as macOS guards its own: a
    /// layout pass that repeats at one size must not reach the core each time.
    private func reportSurfaceWidth(force: Bool = false) {
        guard !holdsSurfaceReports || force else { return }
        guard let appId = LxAppCore.currentAppId, !appId.isEmpty else { return }
        let width = view.bounds.width
        let height = view.bounds.height
        guard width > 0, height > 0 else { return }
        let size = ReportedSurfaceSize(appId: appId, width: width, height: height)
        guard force || size != lastReportedSurfaceSize else { return }
        lastReportedSurfaceSize = size
        _ = setSurfaceWidth(appId, Double(width))
        _ = setSurfaceViewport(appId, Double(width), Double(height))
    }

    public override var supportedInterfaceOrientations: UIInterfaceOrientationMask {
        return runtimeOrientationMask
    }

    public override var preferredInterfaceOrientationForPresentation: UIInterfaceOrientation {
        return runtimePreferredOrientation
    }

    private func configureEdgeToEdgeDisplay() {
        modalPresentationStyle = .fullScreen
        edgesForExtendedLayout = [.top, .bottom, .left, .right]
        extendedLayoutIncludesOpaqueBars = true
        additionalSafeAreaInsets = .zero
    }

    private func setupUI() {
        if let navController = navigationController {
            navController.setNavigationBarHidden(true, animated: false)
        }

        // Keep the initial backing consistent with the host page canvas.
        view.backgroundColor = resolvedCanvasColor()
        view.isOpaque = true

        setupRootContainer()
        setupWebViewContainer()
        setupOverflowHost()
        setupGlobalNavigationBar()
        setupBackGestureRecognizer()
        asideRegion = LxAppAsideRegion(owner: self)
    }

    /// The canvas behind the page: the page's own floor, so a strip it does
    /// not cover (pull-to-refresh, a navigation transition) reads as part of the page.
    private func resolvedCanvasColor() -> UIColor {
        // A GPU page names its own floor.
        if let chrome = (activeGpuView as? GpuPageView)?.hostChrome { return chrome.canvas }
        let appId = chromeAppId
        let dark = appId.flatMap { LxAppAppearanceRegistry.resolvedDark(appId: $0) } ?? false

        #if LINGXIA_NO_WEBVIEW
        let shown = ""
        #else
        let shown = presentedWebView?.pageWebTag ?? ""
        #endif
        if let floor = WebViewManager.floor(appId: appId, shown: shown) { return floor }
        #if !LINGXIA_NO_WEBVIEW
        if let underPage = presentedWebView?.underPageBackgroundColor {
            return underPage
        }
        #endif
        return UIColor.systemBackground.resolvedColor(
            with: UITraitCollection(userInterfaceStyle: dark ? .dark : .light))
    }

    private func setupRootContainer() {
        rootContainer = LxAppRootContainer()
        rootContainer.backgroundColor = resolvedCanvasColor()
        rootContainer.translatesAutoresizingMaskIntoConstraints = false
        rootContainer.clipsToBounds = false  // 🎬 Allow animation to extend beyond bounds
        view.addSubview(rootContainer)

        // The side panel docks on the right in either direction, so the main gives up its right edge.
        let right = rootContainer.rightAnchor.constraint(equalTo: view.rightAnchor)
        rootRightConstraint = right
        NSLayoutConstraint.activate([
            rootContainer.topAnchor.constraint(equalTo: view.topAnchor),
            rootContainer.leftAnchor.constraint(equalTo: view.leftAnchor),
            right,
            rootContainer.bottomAnchor.constraint(equalTo: view.bottomAnchor)
        ])
    }

    private func setupWebViewContainer() {
        webViewContainer = UIView()
        // Start with transparent background to avoid black/white flash
        // Background will be set appropriately by applyAppStyling based on page requirements
        webViewContainer.backgroundColor = UIColor.clear
        webViewContainer.isOpaque = false
        webViewContainer.translatesAutoresizingMaskIntoConstraints = false
        rootContainer.addSubview(webViewContainer)

        NSLayoutConstraint.activate([
            webViewContainer.topAnchor.constraint(equalTo: rootContainer.topAnchor),
            webViewContainer.leadingAnchor.constraint(equalTo: rootContainer.leadingAnchor),
            webViewContainer.trailingAnchor.constraint(equalTo: rootContainer.trailingAnchor),
            webViewContainer.bottomAnchor.constraint(equalTo: rootContainer.bottomAnchor)
        ])
    }

    /// Sibling of the page root, sitting above WKWebView and stopping at the
    /// tab strip so "more" stays hittable. Empty host does not eat taps.
    private func setupOverflowHost() {
        let host = UIView()
        host.tag = LxAppTabBarOverflowChrome.hostTag
        host.backgroundColor = .clear
        host.isUserInteractionEnabled = false
        host.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(host)
        overflowHostView = host
        let bottom = host.bottomAnchor.constraint(equalTo: view.bottomAnchor)
        overflowHostBottom = bottom
        NSLayoutConstraint.activate([
            host.topAnchor.constraint(equalTo: view.topAnchor),
            host.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            host.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            bottom
        ])
    }

    private func pinOverflowHost(to tabBar: UIView?) {
        overflowHostBottom?.isActive = false
        guard let host = overflowHostView else { return }
        if let tabBar, (tabBar as? LingXiaTabBar)?.atTop != true {
            overflowHostBottom = host.bottomAnchor.constraint(equalTo: tabBar.topAnchor)
        } else {
            overflowHostBottom = host.bottomAnchor.constraint(equalTo: view.bottomAnchor)
            host.isUserInteractionEnabled = false
        }
        overflowHostBottom?.isActive = true
        view.bringSubviewToFront(host)
    }

    private func setupBackGestureRecognizer() {
        // Mirror Android's back press by listening for a left-edge swipe.
        let edgePan = UIScreenEdgePanGestureRecognizer(target: self, action: #selector(handleBackEdgePan(_:)))
        edgePan.edges = .left
        edgePan.delegate = self
        edgePan.requiresExclusiveTouchType = false
        edgePan.name = "LxAppBackEdgePan"
        view.addGestureRecognizer(edgePan)
        backEdgePanGesture = edgePan
    }

    private func configureSystemNavigationBar() {
        if let navController = navigationController {
            navController.navigationBar.setBackgroundImage(UIImage(), for: .default)
            navController.navigationBar.shadowImage = UIImage()
            navController.navigationBar.isTranslucent = true
        }
    }

    /// Unified navigation entry point - handles all animation types.
    /// `pageInstanceId` names the page to present; nil presents the app's
    /// current page.
    public func navigate(
        appId: String,
        to path: String,
        pageInstanceId: String?,
        with animationType: LxAppAnimation
    ) {
        os_log("Navigate: %@ to %@ with type: %@", log: Self.log, type: .info, appId, path, String(describing: animationType))

        // Ensure view is loaded before navigation
        if !isViewLoaded {
            DispatchQueue.main.async { [weak self] in
                self?.navigate(
                    appId: appId, to: path, pageInstanceId: pageInstanceId, with: animationType)
            }
            return
        }

        // Set current app ID immediately to ensure all subsequent logic
        // operates on the correct app context.
        hostedAppId = appId
        LxAppCore.setCurrentApp(appId: appId, path: path, pageInstanceId: pageInstanceId)

        // Update NavigationBar state and UI
        updateNavigationBar(appId: appId, path: path)

        // Update all UI components based on current navigation state
        updateCapsuleButton(for: appId)
        updateTabBar(for: appId, path: path)

        // Apply app styling to handle transparency and backgrounds
        applyAppStyling(for: appId, path: path)

        // Apply orientation policy for the current page.
        _ = applyOrientationFromRuntime(for: appId)

        // Setup or switch WebView
        handleNavigation(
            appId: appId,
            path: path,
            pageInstanceId: pageInstanceId,
            animationType: animationType
        )

        // Update status bar style
        setNeedsStatusBarAppearanceUpdate()

        // Ensure UI elements are properly layered
        bringUIElementsToFront()
    }

    @discardableResult
    public func applyOrientationFromRuntime(for appId: String, displayChanged: Bool = false) -> Bool {
        guard !appId.isEmpty else { return false }

        let currentPath = (LxAppCore.currentAppId == appId) ? LxAppCore.getCurrentPath() : ""
        let runtimeOrientation = lingxia.getPageOrientation(appId, currentPath)
        let mapped = mapRuntimeOrientation(runtimeOrientation)
        if pendingRelease == nil, displayChanged || mapped.mask == .allButUpsideDown,
           mapped.mask == runtimeOrientationMask,
           mapped.preferred == runtimePreferredOrientation { return true }
        if displayChanged {
            // A lock lifted by a larger display has no previous shape to restore there.
            orientationBeforeLock = nil
        }

        let scene = view.window?.windowScene
        let current = sceneOrientation
        var target = mapped.mask
        if mapped.mask != .allButUpsideDown {
            // A lock while returning from the last one keeps the orientation that one began in.
            if let pending = cancelPendingRelease() {
                orientationBeforeLock = pending
            } else if orientationBeforeLock == nil, runtimeOrientationMask == .allButUpsideDown {
                orientationBeforeLock = current
            }
        } else if let before = orientationBeforeLock {
            // Freeing the lock alone leaves a phone lying flat turned, as its sensor reports
            // nothing new: go back first, then free it once the window is there. The scene can
            // still read `before` while the lock's own rotation is under way, so always ask.
            orientationBeforeLock = nil
            target = before
            let deadline = DispatchWorkItem { [weak self] in
                MainActor.assumeIsolated { self?.releaseOrientation() }
            }
            pendingRelease = (before, deadline)
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.5, execute: deadline)
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in
                MainActor.assumeIsolated { self?.releaseIfReturned() }
            }
        } else if pendingRelease != nil {
            return true
        }
        runtimeOrientationMask = target
        runtimePreferredOrientation = mapped.preferred
        setNeedsUpdateOfSupportedInterfaceOrientations()

        if #available(iOS 16.0, *) {
            if let scene {
                let preferences = UIWindowScene.GeometryPreferences.iOS(interfaceOrientations: target)
                scene.requestGeometryUpdate(
                    preferences,
                    errorHandler: Self.reportGeometryUpdateError
                )
            }
        } else {
            UIViewController.attemptRotationToDeviceOrientation()
        }

        return true
    }

    /// Cancels a return in flight; the orientation it was returning to.
    private func cancelPendingRelease() -> UIInterfaceOrientationMask? {
        guard let pending = pendingRelease else { return nil }
        pending.deadline.cancel()
        pendingRelease = nil
        return pending.orientation
    }

    /// Gives the window back to the sensor; it stays where it is until the device turns.
    private func releaseOrientation() {
        guard cancelPendingRelease() != nil else { return }
        runtimeOrientationMask = .allButUpsideDown
        setNeedsUpdateOfSupportedInterfaceOrientations()
    }

    private var sceneOrientation: UIInterfaceOrientationMask? {
        view.window?.windowScene.map { $0.interfaceOrientation.isLandscape ? .landscape : .portrait }
    }

    /// Frees the sensor once the window has settled in the orientation it is returning to.
    private func releaseIfReturned() {
        guard let pending = pendingRelease, rotationsInFlight == 0,
              sceneOrientation == pending.orientation else { return }
        releaseOrientation()
    }

    public override func viewWillTransition(to size: CGSize, with coordinator: UIViewControllerTransitionCoordinator) {
        super.viewWillTransition(to: size, with: coordinator)
        rotationsInFlight += 1
        coordinator.animate(alongsideTransition: nil) { [weak self] _ in
            guard let self else { return }
            self.rotationsInFlight -= 1
            self.releaseIfReturned()
            if self.mediaFullscreen, let appId = self.chromeAppId, appId == LxAppCore.currentAppId {
                _ = self.applyOrientationFromRuntime(for: appId, displayChanged: true)
            }
        }
    }

    // UIKit invokes the geometry error handler on an arbitrary queue. Keeping
    // it out of this @MainActor class's isolation avoids a Swift concurrency
    // precondition crash on newer iOS versions.
    nonisolated private static func reportGeometryUpdateError(_ error: Error) {
        LXLog.error("requestGeometryUpdate failed", category: "LxAppViewController", error: error)
    }

    private func mapRuntimeOrientation(_ orientation: Int32) -> (mask: UIInterfaceOrientationMask, preferred: UIInterfaceOrientation) {
        switch orientation {
        case 1:
            return (.portrait, .portrait)
        case 2:
            return (.landscape, .landscapeRight)
        case 3:
            return (.portraitUpsideDown, .portraitUpsideDown)
        case 4:
            return (.landscape, .landscapeLeft)
        default:
            return (.allButUpsideDown, .portrait)
        }
    }

    /// Opens a LxApp - creates new state if needed, switches if already exists.
    /// `pageInstanceId` names the page at `path`; nil means the app's current page.
    public func openLxApp(appId: String, path: String, pageInstanceId: String?, sessionId: UInt64) {
        os_log("Opening LxApp: %@ at path: %@", log: Self.log, type: .info, appId, path)
        guard sessionId > 0 else {
            LXLog.error("openLxApp rejected invalid session for \(appId)", category: "LxAppViewController")
            return
        }
        currentSessionId = sessionId
        hostedAppId = appId

        // Capture the outgoing app's page first: once the current app switches,
        // `getCurrentWebView()` already returns a recalled app's own page and
        // the old one would stay visible under it.
        // A sheet's controller never owns the opener's page, which stays live under it.
        #if !LINGXIA_NO_WEBVIEW
        let outgoingWebView = LxAppCore.currentAppId == appId || sheetDismissHandler != nil
            ? nil : getCurrentWebView()
        #endif

        // Set current app state
        LxAppCore.setCurrentApp(appId: appId, path: path, pageInstanceId: pageInstanceId)
        #if !LINGXIA_NO_WEBVIEW
        if let outgoingWebView, outgoingWebView !== getCurrentWebView() {
            parkInactiveWebView(outgoingWebView)
        }
        #endif
        // The core keeps a viewport per session, and a new session in the
        // same view lays nothing out again.
        if isViewLoaded { reportSurfaceWidth(force: true) }

        // Use unified navigation entry point
        navigate(appId: appId, to: path, pageInstanceId: pageInstanceId, with: .none)
    }

    /// When hosted inside `LxAppSheetViewController`, delegates close to dismiss the sheet container.
    internal var sheetDismissHandler: ((String, UInt64, Bool) -> Void)?

    /// Tear down the app a sheet hosted. The sheet may already have been replaced as the
    /// current app, so this touches only this controller's own views.
    internal func releaseSheetHostedApp() {
        #if !LINGXIA_NO_WEBVIEW
        for case let webView as WKWebView in rootContainer?.subviews ?? [] {
            webView.pauseWebView()
            webView.removeFromSuperview()
        }
        #endif
        currentTabBar?.removeFromSuperview()
        currentTabBar = nil
        currentWebViewTopConstraint?.isActive = false
        currentWebViewTopConstraint = nil
    }

    /// Closes a LxApp and removes its state
    public func closeLxApp(appId: String, sessionId: UInt64, notifyRuntime: Bool = true) {
        if let sheetDismissHandler {
            sheetDismissHandler(appId, sessionId, notifyRuntime)
            return
        }
        os_log("Closing LxApp: %@", log: Self.log, type: .info, appId)

        // Not on screen (in the background, or closed before its show ran): nothing to hide.
        guard LxAppCore.currentAppId == appId else {
            if LxAppCore.sessionId(for: appId) == sessionId { LxAppCore.removeSessionId(for: appId) }
            return
        }
        guard sessionId > 0 else {
            LXLog.error("closeLxApp rejected invalid session for \(appId)", category: "LxAppViewController")
            return
        }

        // Ask Rust to validate this close request against current runtime session.
        if notifyRuntime {
            let accepted = onLxappClosed(appId, sessionId)
            guard accepted else {
                os_log("Ignoring stale close callback for %@ (session=%{public}llu)", log: Self.log, type: .info, appId, sessionId)
                return
            }
        }

        // Hide the app if it's currently active
        if LxAppCore.currentAppId == appId {
            hideCurrentLxApp()
        }

        // Clean up app state
        cleanupLxAppState(appId: appId)
        LxAppCore.removeSessionId(for: appId)

        // Clear WebView constraint only, WebView is managed by WebViewManager
        currentWebViewTopConstraint = nil

        // Get next LxApp from Rust stack and open it
        let currentLxApp = getCurrentLxApp()
        let appidStr = currentLxApp.appid.toString()
        let pathStr = currentLxApp.path.toString()
        let pageInstanceId = currentLxApp.page_instance_id.toString()
        let nextSessionId = currentLxApp.session_id
        if !appidStr.isEmpty && nextSessionId > 0 {
            os_log("Opening next LxApp from stack: %@:%@", log: Self.log, type: .info, appidStr, pathStr)
            // Use openLxApp instead of navigate since this is opening a new LxApp
            iOSLxApp.openLxApp(
                appId: appidStr,
                path: pathStr,
                pageInstanceId: pageInstanceId.isEmpty ? nil : pageInstanceId,
                sessionId: nextSessionId
            )
        } else {
            os_log("No more LxApps in stack, view controller will remain empty", log: Self.log, type: .info)
        }
    }

    public func handleNavigation(
        appId: String,
        path: String,
        pageInstanceId: String?,
        animationType: LxAppAnimation
    ) {
        guard LxAppCore.currentAppId == appId else { return }

        pendingNavigationPath = path
        pendingNavigationPageId = pageInstanceId
        #if !LINGXIA_NO_WEBVIEW
        let currentPath = getCurrentPath()

        if let existingWebView = getCurrentWebView(),
           currentPath != path {
            NativeBridge.notifyPageInactive(for: existingWebView)
        }

        if let targetWebView = iOSLxApp.pageWebView(
            appId: appId, sessionId: currentSessionId, pageInstanceId: pageInstanceId) {

            // Handle navigation animations for all cases
            if let existingWebView = getCurrentWebView() {

                // Choose animation based on animation type
                switch animationType {
                case .push, .pop:
                    // Forward/backward use slide animation
                    performSlideTransition(
                        from: existingWebView,
                        to: targetWebView,
                        animationType: animationType,
                        appId: appId,
                        path: path,
                        pageInstanceId: pageInstanceId
                    )
                    return // Early return as performSlideTransition handles the rest
                case .none, .fade:
                    // No animation - immediate transition. Park, don't just hide:
                    // the next lxapp's page slide shares this container.
                    parkInactiveWebView(existingWebView)
                }
            }

            // Show target WebView using shared logic
            attachWebViewToUI(
                webView: targetWebView, for: appId, path: path, pageInstanceId: pageInstanceId)
            // Pin the target explicitly: the cached current webview can lag
            // this navigation and must never receive the target's pin.
            updateWebViewConstraints(for: appId, webView: targetWebView)
            bringUIElementsToFront()
            return
        }
        #endif
        if !showGpuPage(appId: appId, sessionId: currentSessionId, pageInstanceId: pageInstanceId, path: path) {
            showWhenPageReady(
                appId: appId,
                path: path,
                pageInstanceId: pageInstanceId,
                sessionId: currentSessionId,
                animationType: animationType
            )
        }

        // Ensure UI elements are properly layered above WebView content
        bringUIElementsToFront()
    }

    /// Both native and WebView pages may become ready after the navigation request.
    private func showWhenPageReady(
        appId: String,
        path: String,
        pageInstanceId: String?,
        sessionId: UInt64,
        animationType: LxAppAnimation
    ) {
        WebViewManager.awaitPageWebView(
            appId: appId,
            sessionId: sessionId,
            pageInstanceId: pageInstanceId
        ) { [weak self] ready in
            guard let self,
                  LxAppCore.currentAppId == appId,
                  self.currentSessionId == sessionId,
                  self.pendingNavigationPath == path,
                  self.pendingNavigationPageId == pageInstanceId else {
                return
            }

            #if !LINGXIA_NO_WEBVIEW
            if ready, let targetWebView = iOSLxApp.pageWebView(
                appId: appId, sessionId: sessionId, pageInstanceId: pageInstanceId) {
                if let existingWebView = self.getCurrentWebView(),
                   existingWebView !== targetWebView {
                    switch animationType {
                    case .push, .pop:
                        self.performSlideTransition(
                            from: existingWebView,
                            to: targetWebView,
                            animationType: animationType,
                            appId: appId,
                            path: path,
                            pageInstanceId: pageInstanceId
                        )
                        return
                    case .none, .fade:
                        parkInactiveWebView(existingWebView)
                    }
                }

                self.attachWebViewToUI(
                    webView: targetWebView, for: appId, path: path, pageInstanceId: pageInstanceId)
                self.updateWebViewConstraints(for: appId, webView: targetWebView)
                self.bringUIElementsToFront()
                return
            }
            #endif
            if ready, self.showGpuPage(appId: appId, sessionId: sessionId, pageInstanceId: pageInstanceId, path: path) {
                return
            }
            // The page asked for was replaced (an lxapp that relaunches
            // from `onLaunch`): follow the runtime's current page.
            let current = getCurrentLxApp()
            let currentPageId = current.page_instance_id.toString()
            if pageInstanceId != nil,
               current.appid.toString() == appId,
               current.session_id == sessionId,
               !currentPageId.isEmpty,
               currentPageId != pageInstanceId {
                self.handleNavigation(
                    appId: appId,
                    path: current.path.toString(),
                    pageInstanceId: currentPageId,
                    animationType: .none
                )
                return
            }
            os_log("Page not available for %@:%@", log: Self.log, type: .error, appId, path)
        }
    }

    private func updateCapsuleButton(for appId: String) {
        let shouldShow = !LxAppCore.isHomeLxApp(appId)

        if shouldShow {
            // Create capsule button if it doesn't exist
            if globalCapsuleButton == nil {
                LxAppCapsuleButtons.addCapsuleButton(to: self, includesStatusBar: !isSheetHosted)
                globalCapsuleButton = view.viewWithTag(9999) // CAPSULE_BUTTON_TAG
            }
            globalCapsuleButton?.isHidden = false
        } else {
            // Hide capsule button for home app
            globalCapsuleButton?.isHidden = true
        }
    }

    private func updateTabBar(for appId: String, path: String) {
        #if !LINGXIA_NO_WEBVIEW
        let oldInset = tabletWebTop
        defer {
            if oldInset != tabletWebTop { updateWebViewConstraints(for: appId) }
        }
        #endif
        // Tear down the existing tab bar if it belongs to a different mini app
        if let tabBar = currentTabBar, tabBar.appId != appId {
            tabBar.removeFromSuperview()
            currentTabBar = nil
            (rootContainer as? LxAppRootContainer)?.tabBarHitTarget = nil
            pinOverflowHost(to: nil)
        }

        guard let tabConfig = lingxia.getTabBar(appId) else {
            if let tabBar = currentTabBar {
                tabBar.removeFromSuperview()
                currentTabBar = nil
                (rootContainer as? LxAppRootContainer)?.tabBarHitTarget = nil
                pinOverflowHost(to: nil)
            }
            updateWebViewBottomInset(for: appId)
            return
        }

        if currentTabBar == nil {
            currentTabBar = createTabBar(config: tabConfig, appId: appId)
        } else {
            currentTabBar?.restyle()
        }
        updateCapsulePlacement()
        applyBarChrome()
        updateWebViewBottomInset(for: appId)
    }

    /// The bars take the GPU page's palette while it is on screen, and their own colours otherwise.
    private func applyBarChrome() {
        let chrome = (activeGpuView as? GpuPageView)?.hostChrome
        globalNavigationBar?.chrome = chrome
        currentTabBar?.awaitingFrame = gpuFramePending
        currentTabBar?.chrome = chrome
    }

    public override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        guard previousTraitCollection?.userInterfaceStyle != traitCollection.userInterfaceStyle else {
            return
        }
        onHostAppearanceChanged()
    }

    private func standardTabBarInset(for appId: String) -> CGFloat {
        guard let config = lingxia.getTabBar(appId), config.is_visible else { return 0 }
        guard config.presentation != 1 else { return 0 }
        // The bar's band sits above the home-indicator inset, which only a bottom bar takes.
        let bottom = config.position == 0 ? view.safeAreaInsets.bottom : 0
        return config.dimensionPoints + bottom
    }

    private var capsuleVertical: [NSLayoutConstraint] = []
    private var tabletWebTop: CGFloat {
        guard let bar = currentTabBar, bar.atTop, !bar.isHidden else { return 0 }
        return tabletBarY + TabBarMetrics.topBarHeight + 8
    }

    private var tabletBarY: CGFloat {
        max(view.safeAreaInsets.top, statusBarHeight)
            + (sharesNavigationRow() ? 0 : NavigationBarState.DEFAULT_HEIGHT + 4)
    }

    private var sharedNavigationRow = false

    /// Whether the top tab bar stands in the navigation row. A shown navigation bar keeps the row:
    /// its title is centred where the tabs would be, and its opaque plate would cover their material.
    private func sharesNavigationRow() -> Bool {
        let navigation = navigationState
        // A sheet's lxapp publishes its own state; the main's bar stays where it is meanwhile.
        guard let bar = currentTabBar, navigation.currentAppId == bar.appId,
              let state = navigation.currentState else { return sharedNavigationRow }
        // The width of the host's close controls, kept clear on both sides since the bar is centred.
        let side = LxAppTheme.Metrics.capsuleButtonWidth + LxAppTheme.Metrics.capsuleTrailingMargin + 8
        let width = rootContainer?.bounds.width ?? 0
        sharedNavigationRow = !state.show_navbar && bar.topBarWidth(in: width) <= width - 2 * side
        return sharedNavigationRow
    }

    private func updateCapsulePlacement() {
        guard let bar = currentTabBar, bar.isCapsule, bar.superview != nil else { return }
        let top = traitCollection.userInterfaceIdiom == .pad && traitCollection.horizontalSizeClass == .regular
            && view.bounds.width >= 680 && view.bounds.height >= 440 && !isSheetHosted
        let oldTop = bar.atTop
        let y = top ? tabletBarY : -TabBarMetrics.capsuleBarHeight(safeBottom: view.safeAreaInsets.bottom)
        let height = top ? TabBarMetrics.topBarHeight : -y
        let sameBar = capsuleVertical.first?.firstItem === bar
        if sameBar && oldTop == top {
            // A hidden top bar moves when it next shows, not under the page sliding away.
            if top && bar.isHidden { return }
            guard capsuleVertical[0].constant != y || capsuleVertical[1].constant != height else { return }
            capsuleVertical[0].constant = y
            capsuleVertical[1].constant = height
            if top {
                // An open popover hangs from where the bar was.
                bar.dismissOverflowPanel()
                LxAppCapsuleButtons.republishPageChrome()
            }
        } else {
            NSLayoutConstraint.deactivate(capsuleVertical)
            capsuleVertical = [
                bar.topAnchor.constraint(equalTo: top ? view.topAnchor : view.bottomAnchor, constant: y),
                bar.heightAnchor.constraint(equalToConstant: height)
            ]
            NSLayoutConstraint.activate(capsuleVertical)
            bar.atTop = top
            pinOverflowHost(to: bar)
        }
        if top || oldTop {
            // A GPU page reads its inset off the bar's laid-out frame.
            view.layoutIfNeeded()
            #if !LINGXIA_NO_WEBVIEW
            updateWebViewConstraints(for: bar.appId)
            #endif
        }
        NotificationCenter.default.post(name: GpuHostChrome.barChanged, object: bar)
    }

    public override func viewSafeAreaInsetsDidChange() {
        super.viewSafeAreaInsetsDidChange()
        if let appId = LxAppCore.currentAppId {
            updateCapsulePlacement()
            updateWebViewBottomInset(for: appId)
            // The status band comes and goes as a notched phone turns; the page's top follows the bar.
            #if !LINGXIA_NO_WEBVIEW
            updateWebViewConstraints(for: appId)
            #endif
        }
    }

    private func updateWebViewBottomInset(for appId: String) {
        let bottom = -standardTabBarInset(for: appId)
        guard let constraint = currentWebViewBottomConstraint, constraint.constant != bottom else { return }
        constraint.constant = bottom
        #if !LINGXIA_NO_WEBVIEW
        presentedWebView?.setNeedsLayout()
        #endif
    }

    private func hideCurrentLxApp() {
        guard LxAppCore.currentAppId != nil else { return }

        #if !LINGXIA_NO_WEBVIEW
        if let webView = getCurrentWebView() {
            parkInactiveWebView(webView)
        }
        #endif

        currentTabBar?.isHidden = true
        globalNavigationBar?.isHidden = true
        globalCapsuleButton?.isHidden = true
    }

    #if !LINGXIA_NO_WEBVIEW
    /// A hidden page stays in the container. Parking it off-screen keeps a guest
    /// page's slide from revealing the lxapp underneath — WKWebView can still
    /// composite a layer that `isHidden` did not remove.
    private func parkInactiveWebView(_ webView: WKWebView) {
        webView.isHidden = true
        webView.pauseWebView()
        let width = max(rootContainer?.bounds.width ?? view.bounds.width, 1)
        webView.transform = CGAffineTransform(translationX: width, y: 0)
    }
    #endif

    @objc
    private func handleBackEdgePan(_ gesture: UIScreenEdgePanGestureRecognizer) {
        guard let appId = LxAppCore.currentAppId else { return }

        switch gesture.state {
        case .ended, .recognized:
            let translation = gesture.translation(in: view).x
            let velocity = gesture.velocity(in: view).x
            let translationThreshold: CGFloat = 60
            let velocityThreshold: CGFloat = 600

            if translation > translationThreshold || velocity > velocityThreshold {
                if (activeGpuView as? GpuPageView)?.closeRequest() == true {
                    return
                }
                // A side panel over the main is put away whole; its children stay open.
                if let region = asideRegion, region.overlay {
                    region.collapse()
                    return
                }
                let _ = onLxappEvent(appId, LxAppEvent.backPress, "")
            }
        default:
            break
        }
    }

    /// Show the page's GPU view when it renders natively; false for a WebView page.
    private func showGpuPage(appId: String, sessionId: UInt64, pageInstanceId: String?, path: String) -> Bool {
        let token = GpuPages.token(appId: appId, sessionId: sessionId, pageInstanceId: pageInstanceId)
        guard token != 0, rootContainer != nil else { return false }
        let view = GpuPages.view(for: token)
        #if !LINGXIA_NO_WEBVIEW
        presentationSeq += 1
        presentedWebView = nil
        if let existing = getCurrentWebView() {
            parkInactiveWebView(existing)
        }
        #endif
        if activeGpuView !== view {
            // The GPU page on screen stays until this one has a frame to open on: a first visit
            // opens on its content, not on its bare canvas and then a skeleton.
            let outgoing = rootContainer.subviews.compactMap { $0 as? GpuPageView }.filter { $0 !== view }
            if view.superview === rootContainer {
                rootContainer.bringSubviewToFront(view)
            } else {
                // The whole screen: the bars over it are chrome insets the page pads by, and an
                // open dialog's top layer can cover them. Beneath the page on screen, which
                // covers it until the reveal retires it.
                view.translatesAutoresizingMaskIntoConstraints = false
                if let lowest = outgoing.first {
                    rootContainer.insertSubview(view, belowSubview: lowest)
                } else {
                    rootContainer.addSubview(view)
                }
                NSLayoutConstraint.activate([
                    view.topAnchor.constraint(equalTo: rootContainer.topAnchor),
                    view.leadingAnchor.constraint(equalTo: self.view.leadingAnchor),
                    view.trailingAnchor.constraint(equalTo: self.view.trailingAnchor),
                    view.bottomAnchor.constraint(equalTo: self.view.bottomAnchor),
                ])
            }
            activeGpuView = view
            let onTop = outgoing.isEmpty || view.superview?.subviews.last(where: { $0 is GpuPageView }) === view
            // Under the outgoing page, whose frame still shows the material, it needs no plate.
            gpuFramePending = onTop
            if onTop {
                for page in outgoing { page.removeFromSuperview() }
            }
            view.reveal { [weak self, weak view] in
                // Taken away meanwhile: the next page retires these instead.
                guard let self, let view, view === self.activeGpuView else { return }
                if !onTop { for page in outgoing where page !== view { page.removeFromSuperview() } }
                self.gpuFramePending = false
                self.currentTabBar?.awaitingFrame = false
            }
        }
        LxAppCore.setCurrentPath(path, pageInstanceId: pageInstanceId)
        // As for a WebView page: the lock of the page left behind ends here, and back restores its own.
        _ = applyOrientationFromRuntime(for: appId)
        lingxia.onPageShow(appId, path)
        updateNavigationBar(appId: appId, path: path)
        updateTabBar(for: appId, path: path)
        setupGpuPullToRefresh(view, appId: appId, path: path)
        bringUIElementsToFront()
        view.chromeChanged()
        return true
    }

    #if !LINGXIA_NO_WEBVIEW
    private func attachWebViewToUI(
        webView: WKWebView,
        for appId: String,
        path: String,
        pageInstanceId: String?
    ) {
        presentationSeq += 1
        presentedWebView = webView
        for page in (rootContainer?.subviews ?? []).compactMap({ $0 as? GpuPageView }) {
            page.cancelReveal()
            page.removeFromSuperview()
        }
        activeGpuView = nil
        gpuFramePending = false
        // Check if WebView is already properly attached
        if webView.superview == rootContainer && !webView.isHidden {
            // WebView is already attached and visible, just ensure it's configured
            configureWebView(webView)
            // Always ensure WebView is resumed, even if already visible
            webView.resumeWebView()

            // Update current app state AFTER successful attach/switch
            LxAppCore.setCurrentPath(path, pageInstanceId: pageInstanceId)
            _ = applyOrientationFromRuntime(for: appId)

            // Always trigger onPageShow for page content changes, even if same WebView
            lingxia.onPageShow(appId, path)

            updateNavigationBar(appId: appId, path: path)
            updateTabBar(for: appId, path: path)
            updatePullToRefreshForCurrentPage()
            bringUIElementsToFront()

            return
        }

        // Ensure UI is set up before adding WebView
        if rootContainer == nil {
            // If view hasn't loaded yet, defer WebView attachment
            DispatchQueue.main.async { [weak self] in
                self?.attachWebViewToUI(
                    webView: webView, for: appId, path: path, pageInstanceId: pageInstanceId)
            }
            return
        }

        // Setup WebView with app info before attachment
        webView.setup(appId: appId, path: path)

        // Configure WebView appearance
        configureWebView(webView)

        // Calculate correct top offset based on the target page's NavigationBar state
        // This prevents the timing issue where navigationAreaHeight might not be updated yet
        let topOffset = calculateTopOffset(for: appId, path: path)
        let bottomConstraint = webView.bottomAnchor.constraint(
            equalTo: view.bottomAnchor,
            constant: -standardTabBarInset(for: appId)
        )
        let constraints = [
            webView.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            webView.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            webView.topAnchor.constraint(equalTo: rootContainer.topAnchor, constant: topOffset),
            bottomConstraint
        ]

        // `.none` transitions (lxapp/tab switch) show a parked page through this
        // path; without the reset it stays one screen to the right.
        webView.transform = .identity

        // Use shared WebViewManager logic which will trigger onPageShow
        WebViewManager.attachWebViewToContainer(webView, container: rootContainer, constraints: constraints)

        // Install native component overlay for native UI components (video, input, etc.)
        NativeBridge.attachIfNeeded(to: webView)

        // Store the top constraint reference for future updates
        if let topConstraint = constraints.first(where: { $0.firstAnchor == webView.topAnchor }) {
            currentWebViewTopConstraint = topConstraint
        }
        currentWebViewBottomConstraint = bottomConstraint

        // Update current app state AFTER successful attach/switch
        LxAppCore.setCurrentPath(path, pageInstanceId: pageInstanceId)
        _ = applyOrientationFromRuntime(for: appId)

        updateNavigationBar(appId: appId, path: path)
        updateTabBar(for: appId, path: path)
        updatePullToRefreshForCurrentPage()
        bringUIElementsToFront()
    }
    #endif

    /// Calculate the correct top offset for a WebView based on the target page's NavigationBar state
    /// This prevents timing issues where navigationAreaHeight might not be updated yet
    private func calculateTopOffset(for appId: String, path: String) -> CGFloat {
        // Get the NavigationBar state for this specific page
        navigationState.updateState(appId: appId, path: path)
        let state = navigationState.currentState

        let showNavbar = state?.show_navbar ?? false

        return max(tabletWebTop, showNavbar ? statusBarHeight + NavigationBarState.DEFAULT_HEIGHT : 0)
    }

    #if !LINGXIA_NO_WEBVIEW
    private func updateWebViewConstraints(
        for appId: String,
        topOffset: CGFloat? = nil,
        webView explicitWebView: WKWebView? = nil
    ) {
        guard LxAppCore.currentAppId == appId,
              let webView = explicitWebView ?? getCurrentWebView(),
              rootContainer != nil else { return }

        // Only update constraints if WebView is properly attached to the view hierarchy
        guard webView.superview == rootContainer else {
            return
        }

        // Re-pin THIS webview's top, touching only its own constraints. The
        // cached "current" webview can lag a navigation, and the stored top
        // constraint can belong to the freshly attached page — deactivating
        // that one collapses the new page to zero height (a blank screen)
        // while double-pinning the stale one.
        let existingTopPins = rootContainer.constraints.filter {
            $0.firstItem === webView && $0.firstAttribute == .top
        }
        let actualTopOffset = max(tabletWebTop, topOffset ?? navigationAreaHeight)
        if existingTopPins.count == 1, let pin = existingTopPins.first,
           pin.secondItem === rootContainer, pin.secondAttribute == .top,
           pin.constant == actualTopOffset {
            currentWebViewTopConstraint = pin
            return
        }
        NSLayoutConstraint.deactivate(existingTopPins)
        existingTopPins.forEach { rootContainer.removeConstraint($0) }

        let newConstraint = webView.topAnchor.constraint(equalTo: rootContainer.topAnchor, constant: actualTopOffset)
        newConstraint.isActive = true

        // Store constraint reference
        currentWebViewTopConstraint = newConstraint

        // Force layout update
        rootContainer.setNeedsLayout()
        rootContainer.layoutIfNeeded()
    }
    #endif

    private func setupNavigationBar(appId: String) {
        guard LxAppCore.currentAppId == appId,
              rootContainer != nil else { return }

        // Use global navigation bar instead of per-app
        if globalNavigationBar == nil {
            setupGlobalNavigationBar()
        }

        // Update navigation bar with current state
        let currentPath = LxAppCore.getCurrentPath()
        updateNavigationBar(appId: appId, path: currentPath)
    }

    /// Bar contents only — no webview-constraint sync. Used mid-transition,
    /// where the outgoing page's layout must not move and the bar swaps its
    /// content while translated off-screen.
    private func updateNavigationBarContent(appId: String, path: String) {
        navigationState.updateState(appId: appId, path: path)
        globalNavigationBar?.updateWithState(navigationState.currentState)
        setNeedsStatusBarAppearanceUpdate()
    }

    public func updateNavigationBar(appId: String, path: String) {
        guard let navigationBar = globalNavigationBar else {
            LXLog.error("updateNavigationBar: NavigationBar not initialized", category: "LxAppViewController")
            return
        }

        navigationState.updateState(appId: appId, path: path)
        let state = navigationState.currentState

        navigationBar.updateWithState(state)
        applyBarChrome()

        // Update WebView constraints to match NavigationBar state without animation
        UIView.performWithoutAnimation {
            updateCapsulePlacement()
            #if !LINGXIA_NO_WEBVIEW
            updateWebViewConstraints(for: appId)
            #endif
            view.layoutIfNeeded()
        }

        setNeedsStatusBarAppearanceUpdate()
    }

    private func cleanupLxAppState(appId: String) {
        guard LxAppCore.currentAppId == appId else { return }

        // Remove WebView
        #if !LINGXIA_NO_WEBVIEW
        getCurrentWebView()?.removeFromSuperview()
        getCurrentWebView()?.pauseWebView()
        #endif

        // Remove TabBar
        if let tabBar = currentTabBar {
            tabBar.removeFromSuperview()
            currentTabBar = nil
        }

        // Clean up constraints
        if let constraint = currentWebViewTopConstraint {
            constraint.isActive = false
        }
    }

    internal func applyAppStyling(for appId: String, path: String? = nil) {
        guard LxAppCore.currentAppId == appId else { return }

        let currentPath = path ?? LxAppCore.getCurrentPath()
        let shouldUseTransparent = shouldUseTransparentMode(for: appId, path: currentPath)

        if shouldUseTransparent {
            setCompleteTransparency()
            #if !LINGXIA_NO_WEBVIEW
            if let webView = getCurrentWebView() {
                configureWebView(webView)
            }
            #endif
        } else {
            setOpaqueBackgrounds()
        }
    }

    private func setCompleteTransparency() {
        // Main view controller view
        view.backgroundColor = UIColor.clear
        view.isOpaque = false
        view.layer.backgroundColor = UIColor.clear.cgColor

        // Root container
        if let rootContainer = rootContainer {
            rootContainer.backgroundColor = UIColor.clear
            rootContainer.isOpaque = false
            rootContainer.layer.backgroundColor = UIColor.clear.cgColor
        }

        // WebView container
        if let webViewContainer = webViewContainer {
            webViewContainer.backgroundColor = UIColor.clear
            webViewContainer.isOpaque = false
            webViewContainer.layer.backgroundColor = UIColor.clear.cgColor
        }

        // Window transparency
        if !isSheetHosted, let window = view.window {
            window.backgroundColor = UIColor.clear
            window.isOpaque = false
        }

        // Navigation controller transparency
        if let navController = navigationController {
            navController.view.backgroundColor = UIColor.clear
            navController.view.isOpaque = false
        }

        if let navBar = globalNavigationBar {
            navBar.backgroundColor = UIColor.clear
            navBar.layer.backgroundColor = UIColor.clear.cgColor
            navBar.isOpaque = false
        }
    }

    private func setOpaqueBackgrounds() {
        let canvas = resolvedCanvasColor()
        view.backgroundColor = canvas
        view.isOpaque = true
        view.layer.backgroundColor = canvas.cgColor
        rootContainer?.backgroundColor = canvas
        rootContainer?.isOpaque = true
        rootContainer?.layer.backgroundColor = canvas.cgColor
        webViewContainer?.backgroundColor = canvas
        webViewContainer?.isOpaque = true
        webViewContainer?.layer.backgroundColor = canvas.cgColor

        // setCompleteTransparency changes these host containers too. Restore
        // them when the destination page owns a native navbar; otherwise the
        // navbar's asynchronous SwiftUI redraw can reveal the black compositor
        // backing left behind the transparent window.
        if !isSheetHosted, let window = view.window {
            window.backgroundColor = canvas
            window.isOpaque = true
        }
        if let navController = navigationController {
            navController.view.backgroundColor = canvas
            navController.view.isOpaque = true
        }

        #if !LINGXIA_NO_WEBVIEW
        // Configure current WebView only - no need to iterate all apps
        if let webView = presentedWebView {
            configureWebView(webView)
        }
        #endif
    }

    #if !LINGXIA_NO_WEBVIEW
    /// On its page's floor, also where the page draws its own navigation bar: no system background shows through.
    private func configureWebView(_ webView: WKWebView) {
        WebViewManager.configureWebViewTransparency(webView, transparent: false)
        WebViewManager.hideLxAppScrollIndicators(webView)
    }

    private func handlePullToRefresh() {
        guard let webView = pullToRefreshHelper?.webView,
              let appId = webView.appId,
              let webtag = webView.pageWebTag else {
            pullToRefreshHelper?.endRefreshing()
            return
        }

        let _ = onLxappEvent(appId, LxAppEvent.pullDownRefresh, webtag)
    }
    #endif

    private func normalizePath(_ rawPath: String) -> String {
        if rawPath.isEmpty { return "" }
        // Remove query params and hash
        if let queryIndex = rawPath.firstIndex(of: "?") {
            return String(rawPath[..<queryIndex])
        }
        if let hashIndex = rawPath.firstIndex(of: "#") {
            return String(rawPath[..<hashIndex])
        }
        return rawPath
    }

    private func isPullDownRefreshEnabled(appId: String, path: String) -> Bool {
        return lingxia.isPullDownRefreshEnabled(appId, path)
    }

    private func applyTabBarLayoutParams(tabBar: LingXiaTabBar, config: TabBar, for appId: String) {
        let isVertical = config.position == 1 || config.position == 2 // 1=left, 2=right
        let tabBarSize = config.dimensionPoints

        tabBar.translatesAutoresizingMaskIntoConstraints = false

        if isVertical {
            NSLayoutConstraint.activate([
                tabBar.widthAnchor.constraint(equalToConstant: tabBarSize),
                tabBar.topAnchor.constraint(equalTo: rootContainer.topAnchor, constant: statusBarHeight),
                tabBar.bottomAnchor.constraint(equalTo: rootContainer.bottomAnchor)
            ])

            if config.position == 1 { // left
                tabBar.leadingAnchor.constraint(equalTo: rootContainer.leadingAnchor).isActive = true
            } else {
                tabBar.trailingAnchor.constraint(equalTo: rootContainer.trailingAnchor).isActive = true
            }
        } else if LingXiaTabBar.usesCapsule(config) {
            NSLayoutConstraint.activate([
                tabBar.leadingAnchor.constraint(equalTo: rootContainer.leadingAnchor),
                tabBar.trailingAnchor.constraint(equalTo: rootContainer.trailingAnchor)
            ])
        } else {
            // The band holds the items above the safe area; the background
            // runs on to the screen edge under the home indicator.
            NSLayoutConstraint.activate([
                tabBar.topAnchor.constraint(
                    equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -tabBarSize),
                tabBar.leadingAnchor.constraint(equalTo: rootContainer.leadingAnchor),
                tabBar.trailingAnchor.constraint(equalTo: rootContainer.trailingAnchor),
                tabBar.bottomAnchor.constraint(equalTo: view.bottomAnchor)
            ])
        }
    }

    private func restylePage() {
        if activeGpuView != nil || view.isOpaque { setOpaqueBackgrounds() }
        #if !LINGXIA_NO_WEBVIEW
        pullToRefreshHelper?.restyle()
        #endif
        asideRegion?.restyle()
    }

    private func setupNotificationObservers() {
        gpuChromeObserver = NotificationCenter.default.addObserver(
            forName: GpuHostChrome.changed, object: nil, queue: .main
        ) { [weak self] notification in
            let page = notification.object as? UIView
            MainActor.assumeIsolated {
                guard let self, page != nil, page === self.activeGpuView else { return }
                UIView.performWithoutAnimation {
                    self.applyBarChrome()
                    self.restylePage()
                    self.setNeedsStatusBarAppearanceUpdate()
                }
            }
        }
        closeAppObserver = NotificationCenter.default.addObserver(
            forName: NSNotification.Name(ACTION_CLOSE_LXAPP),
            object: nil,
            queue: .main
        ) { [weak self] notification in
            guard let self = self,
                  let userInfo = notification.userInfo,
                  let appId = userInfo["appId"] as? String else { return }

            DispatchQueue.main.async {
                let sessionId = LxAppCore.sessionId(for: appId) ?? self.currentSessionId
                self.closeLxApp(appId: appId, sessionId: sessionId)
            }
        }

        // Add TabBar state change observer
        tabBarObserver = NotificationCenter.default.addObserver(
            forName: .tabBarStateChanged,
            object: nil,
            queue: .main
        ) { [weak self] notification in
            let appId = notification.object as? String
            guard let self = self else { return }

            // Same turn as the post: a `Task { @MainActor }` hop let the user
            // reopen overflow, then this dismiss-on-refresh closed it.
            MainActor.assumeIsolated {
                // Launch-time patches can arrive after init registered this
                // observer but before setupUI created the containers. Rust
                // retains the patch; the first navigation reads the latest
                // state. Still complete its waiter below while unmounted.
                if let appId, appId == self.chromeAppId,
                   self.isViewLoaded, self.rootContainer != nil {
                    let path = self.chromePath
                    self.updateTabBar(for: appId, path: path)
                    self.updateNavigationBar(appId: appId, path: path)
                    self.bringUIElementsToFront()
                    // Appearance changes arrive through this notification too;
                    // restyle so every canvas follows the resolved scheme.
                    if appId == LxAppCore.currentAppId {
                        self.applyAppStyling(for: appId)
                        self.asideRegion?.restyle()
                    } else {
                        self.restylePage()
                    }
                }
                if let appId {
                    TabBarUpdateWaiters.complete(appId)
                }
            }
        }
    }

    deinit {
        if let closeAppObserver = closeAppObserver {
            NotificationCenter.default.removeObserver(closeAppObserver)
        }
        gpuChromeObserver.map(NotificationCenter.default.removeObserver)

        if let tabBarObserver = tabBarObserver {
            NotificationCenter.default.removeObserver(tabBarObserver)
        }
    }

    public override var preferredStatusBarStyle: UIStatusBarStyle {
        if let chrome = (activeGpuView as? GpuPageView)?.hostChrome {
            return chrome.dark ? .lightContent : .darkContent
        }
        let transparent = shouldUseTransparentMode(for: chromeAppId ?? "", path: chromePath)
        let navState = navigationState.currentState

        // When navbar is hidden, the resolved page-chrome foreground governs
        // the glyphs.
        if transparent {
            switch navState?.text_style.toString() ?? "" {
            case "black", "dark":
                return .darkContent
            case "white", "light":
                return .lightContent
            default:
                let dark = chromeAppId.flatMap { LxAppAppearanceRegistry.resolvedDark(appId: $0) }
                    ?? (traitCollection.userInterfaceStyle == .dark)
                return dark ? .lightContent : .darkContent
            }
        }

        // When navbar is shown, determine style based on navbar background color
        if let navState = navState {
            // Check if navbar background is dark
            let backgroundColor = navState.background_color
            let isDark = isColorDark(backgroundColor)

            if isDark {
                return .lightContent
            } else {
                return .darkContent
            }
        }

        return .lightContent // Default to light content for better visibility
    }

    public override var preferredStatusBarUpdateAnimation: UIStatusBarAnimation {
        return UIView.areAnimationsEnabled ? .fade : .none
    }

    public override func setNeedsStatusBarAppearanceUpdate() {
        super.setNeedsStatusBarAppearanceUpdate()
        DevServiceMarkWindow.statusBarChanged()
    }

    /// Helper function to determine if a color is dark
    private func isColorDark(_ argbColor: UInt32) -> Bool {
        // Extract RGB components from ARGB
        let red = CGFloat((argbColor >> 16) & 0xFF) / 255.0
        let green = CGFloat((argbColor >> 8) & 0xFF) / 255.0
        let blue = CGFloat(argbColor & 0xFF) / 255.0

        // Calculate luminance using standard formula
        let luminance = 0.299 * red + 0.587 * green + 0.114 * blue

        // Consider colors with luminance < 0.5 as dark
        return luminance < 0.5
    }

    public override var preferredScreenEdgesDeferringSystemGestures: UIRectEdge {
        return [.bottom]
    }

    public override var prefersHomeIndicatorAutoHidden: Bool {
        return mediaFullscreen
    }

    public override var prefersStatusBarHidden: Bool {
        return mediaFullscreen
    }

    /// A GPU page plays video full screen: the status bar and home indicator step aside.
    private var mediaFullscreen = false

    func setMediaFullscreen(_ on: Bool) {
        guard on != mediaFullscreen else { return }
        mediaFullscreen = on
        setNeedsStatusBarAppearanceUpdate()
        setNeedsUpdateOfHomeIndicatorAutoHidden()
    }

    /// Get current path for the active LxApp - always returns definitive value from Rust
    public func getCurrentPath() -> String {
        return LxAppCore.getCurrentPath()
    }

    #if !LINGXIA_NO_WEBVIEW
    private func setupPullToRefresh(for webView: WKWebView, appId: String, path: String) {
        let normalizedPath = normalizePath(path)
        let enabled = isPullDownRefreshEnabled(appId: appId, path: normalizedPath)

        os_log("setupPullToRefresh: appId=%@, path=%@, enabled=%@", log: Self.log, type: .info, appId, normalizedPath, enabled ? "true" : "false")

        // WKWebView rubber-bands independently of the refresh helper. A page
        // that did not opt in must not expose a dead pull gesture; disabling
        // bounce still preserves ordinary scrolling when content is taller.
        webView.scrollView.bounces = enabled
        webView.scrollView.alwaysBounceVertical = enabled

        if enabled {
            // Only recreate helper if it doesn't exist or is attached to a different WebView
            // This prevents killing active animations during redundant configuration calls
            if pullToRefreshHelper == nil || pullToRefreshHelper?.webView != webView {
                pullToRefreshHelper = PullToRefreshHelper(webView: webView) { [weak self] in
                    self?.handlePullToRefresh()
                }
            }
            pullToRefreshHelper?.setEnabled(true)
        } else {
            // Disable pull-to-refresh
            pullToRefreshHelper?.setEnabled(false)
            pullToRefreshHelper = nil // Clear it to allow garbage collection
        }
    }

    /// Update pull-to-refresh for the current page (called after navigation)
    private func updatePullToRefreshForCurrentPage() {
        guard let appId = LxAppCore.currentAppId,
              let webView = getCurrentWebView() else { return }

        let currentPath = getCurrentPath()
        setupPullToRefresh(for: webView, appId: appId, path: currentPath)
    }

    /// The refresh helper of the page instance `webtag` names. The helper
    /// follows the presented page, so any other instance has none.
    private func refreshHelper(forPage webtag: String) -> PullToRefreshHelper? {
        guard let helper = pullToRefreshHelper, helper.webView?.pageWebTag == webtag else {
            return nil
        }
        return helper
    }
    #endif

    /// The pull of the GPU page on screen, when it is the page instance `webtag` names.
    private func gpuRefresh(forPage webtag: String) -> GpuPullToRefresh? {
        guard let page = activeGpuView as? GpuPageView, let refresh = page.pullToRefresh,
              gpuPageInfo(page.token).webtag.toString() == webtag else { return nil }
        return refresh
    }

    /// Show the indicator of the page instance `webtag` names.
    internal func startPullDownRefresh(appId: String, webtag: String) {
        #if !LINGXIA_NO_WEBVIEW
        if let helper = refreshHelper(forPage: webtag) {
            helper.startRefreshing()
            return
        }
        #endif
        if let refresh = gpuRefresh(forPage: webtag) {
            refresh.startRefreshing()
        } else {
            // No indicator shows this page: its refresh still runs, as on Android.
            LXLog.info("startPullDownRefresh: no indicator for \(webtag); refreshing without one", category: "PullToRefresh")
            _ = onLxappEvent(appId, LxAppEvent.pullDownRefresh, webtag)
        }
    }

    /// Hide the indicator of the page instance `webtag` names.
    internal func stopPullDownRefresh(webtag: String) {
        #if !LINGXIA_NO_WEBVIEW
        refreshHelper(forPage: webtag)?.endRefreshing()
        #endif
        gpuRefresh(forPage: webtag)?.endRefreshing()
    }

    /// Give the GPU page the pull its page declares, or take it away.
    private func setupGpuPullToRefresh(_ page: GpuPageView, appId: String, path: String) {
        guard isPullDownRefreshEnabled(appId: appId, path: normalizePath(path)) else {
            page.pullToRefresh = nil
            return
        }
        guard page.pullToRefresh == nil else { return }
        page.pullToRefresh = GpuPullToRefresh(page: page) { [weak page] in
            guard let page else { return }
            let info = gpuPageInfo(page.token)
            _ = onLxappEvent(info.app_id.toString(), LxAppEvent.pullDownRefresh, info.webtag.toString())
        }
    }

    private func setupGlobalNavigationBar() {
        guard globalNavigationBar == nil else { return }
        guard rootContainer != nil else {
            LXLog.error("setupGlobalNavigationBar: rootContainer is nil", category: "LxAppViewController")
            return
        }

        globalNavigationBar = LingXiaNavigationBar(includesStatusBar: !isSheetHosted, stateManager: navigationState)
        globalNavigationBar?.translatesAutoresizingMaskIntoConstraints = false
        rootContainer.addSubview(globalNavigationBar!)

        // Store height constraint for dynamic updates - include status bar height
        let totalHeight = statusBarHeight + NavigationBarState.DEFAULT_HEIGHT
        let heightConstraint = globalNavigationBar!.heightAnchor.constraint(equalToConstant: totalHeight)
        globalNavigationBar?.heightConstraint = heightConstraint

        NSLayoutConstraint.activate([
            globalNavigationBar!.topAnchor.constraint(equalTo: rootContainer.topAnchor),
            globalNavigationBar!.leadingAnchor.constraint(equalTo: rootContainer.leadingAnchor),
            globalNavigationBar!.trailingAnchor.constraint(equalTo: rootContainer.trailingAnchor),
            heightConstraint
        ])

        globalNavigationBar?.isHidden = true // Initially hidden
    }

    private func createTabBar(config: TabBar, appId: String) -> LingXiaTabBar {
        let tabBar = LingXiaTabBar()
        tabBar.initialize(config: config, appId: appId)
        tabBar.translatesAutoresizingMaskIntoConstraints = false
        tabBar.alpha = 1.0

        // Use universal tab click handler (navigation handled by Rust)
        tabBar.setOnTabSelectedListener { index, _ in
            if let appId = LxAppCore.currentAppId {
                let _ = onLxappEvent(appId, LxAppEvent.tabBarClick, String(index))
            }
        }

        rootContainer.addSubview(tabBar)
        applyTabBarLayoutParams(tabBar: tabBar, config: config, for: appId)
        (rootContainer as? LxAppRootContainer)?.tabBarHitTarget = tabBar
        pinOverflowHost(to: tabBar)

        return tabBar
    }

    /// Ensures UI elements are properly layered above WebView content
    /// Call this after WebView transitions or when UI elements need to be visible
    private func bringUIElementsToFront() {
        // Bring UI elements to front in correct z-order: NavBar -> TabBar -> Capsule
        if let navBar = globalNavigationBar, !navBar.isHidden {
            rootContainer.bringSubviewToFront(navBar)
        }
        if let tabBar = currentTabBar, !tabBar.isHidden {
            rootContainer.bringSubviewToFront(tabBar)
        }
        if let capsule = globalCapsuleButton, !capsule.isHidden {
            rootContainer.bringSubviewToFront(capsule)
        }
        if let host = overflowHostView {
            view.bringSubviewToFront(host)
        }
        currentTabBar?.bringOverflowToFront()
    }

    /// Finalize WebView attachment after animation completes
    #if !LINGXIA_NO_WEBVIEW
    private func finalizeWebViewAttachment(
        webView: WKWebView,
        appId: String,
        path: String,
        pageInstanceId: String?
    ) {
        // Update current app state first
        LxAppCore.setCurrentPath(path, pageInstanceId: pageInstanceId)
        _ = applyOrientationFromRuntime(for: appId)

        // Always trigger onPageShow for navigation transitions
        lingxia.onPageShow(appId, path)

        // Apply proper styling first (this will set transparency if needed)
        applyAppStyling(for: appId, path: path)

        // Update navigation bar and tabBar for the current path after onPageShow
        updateNavigationBar(appId: appId, path: path)
        updateTabBar(for: appId, path: path)

        // Update pull-to-refresh for the new page
        setupPullToRefresh(for: webView, appId: appId, path: path)

        // Ensure navigation bar transparency after forward/backward navigation
        let shouldUseTransparent = shouldUseTransparentMode(for: appId, path: path)
        if shouldUseTransparent {
            if let navigationBar = globalNavigationBar {
                navigationBar.backgroundColor = UIColor.clear
                navigationBar.layer.backgroundColor = UIColor.clear.cgColor
                navigationBar.isOpaque = false
            }
        }

        // Calculate correct navigation area height based on the target state
        let correctTopOffset = shouldUseTransparent ? 0 : (statusBarHeight + NavigationBarState.DEFAULT_HEIGHT)

        // Update constraints with the correct offset immediately
        updateWebViewConstraints(for: appId, topOffset: correctTopOffset)

        // Ensure WebView is visible and active. Clear a park from the last hide.
        webView.transform = .identity
        webView.isHidden = false
        webView.resumeWebView()

        bringUIElementsToFront()
    }

    /// Screenshot-based animation for same WebView navigation
    private func performSameWebViewAnimation(
        webView: WKWebView,
        animationType: LxAppAnimation,
        appId: String,
        path: String,
        pageInstanceId: String?
    ) {
        let isBackward = animationType == .pop

        // Prepare snapshot early for backward BEFORE any UI updates
        var preSnapshot: UIView?
        rootContainer.layoutIfNeeded()
        if isBackward {
            preSnapshot = rootContainer.snapshotView(afterScreenUpdates: false)
            if let s = preSnapshot {
                s.frame = rootContainer.bounds
                s.backgroundColor = resolvedCanvasColor()
            }
        }

        // Ensure WebView is visible and active, and backgrounds are correct
        let canvas = resolvedCanvasColor()
        rootContainer.backgroundColor = canvas
        view.backgroundColor = canvas
        webView.backgroundColor = canvas
        webView.transform = .identity
        webView.isHidden = false
        webView.alpha = 1.0
        webView.resumeWebView()

        if let navigationBar = globalNavigationBar {
            navigationBar.backgroundColor = canvas
            navigationBar.isHidden = false
            navigationBar.alpha = 1.0
        }

        // Update constraints with the correct offset for the TARGET state
        let shouldUseTransparent = shouldUseTransparentMode(for: appId, path: path)
        let correctTopOffset = shouldUseTransparent ? 0 : (statusBarHeight + NavigationBarState.DEFAULT_HEIGHT)
        updateWebViewConstraints(for: appId, topOffset: correctTopOffset)
        bringUIElementsToFront()
        rootContainer.layoutIfNeeded()

        // Use prepared snapshot for backward, otherwise capture after updates for forward
        let containerSnapshot: UIView = {
            if let s = preSnapshot { return s }
            let v = rootContainer.snapshotView(afterScreenUpdates: true) ?? UIView()
            v.frame = rootContainer.bounds
            v.backgroundColor = canvas
            return v
        }()
        containerSnapshot.frame = rootContainer.bounds
        containerSnapshot.backgroundColor = canvas
        rootContainer.addSubview(containerSnapshot)

        // Robust width fallback to avoid zero-distance animations
        let screenWidth: CGFloat =
            rootContainer.bounds.width > 0 ? rootContainer.bounds.width :
            (view.bounds.width > 0 ? view.bounds.width : UIScreen.main.bounds.width)

        // Set initial position for slide animation
        let slideDistance: CGFloat = isBackward ? -screenWidth : screenWidth
        webView.transform = CGAffineTransform(translationX: slideDistance, y: 0)
        globalNavigationBar?.transform = CGAffineTransform(translationX: slideDistance, y: 0)
        // Bar content swaps while translated off-screen (the snapshot shows the
        // old bar until the slide completes).
        updateNavigationBarContent(appId: appId, path: path)

        let seq = presentationSeq
        // Animate the slide transition
        UIView.animate(withDuration: 0.35, delay: 0, options: [.curveEaseInOut], animations: {
            webView.transform = .identity
            self.globalNavigationBar?.transform = .identity

            let snapshotSlide: CGFloat = isBackward ? screenWidth : -screenWidth
            containerSnapshot.transform = CGAffineTransform(translationX: snapshotSlide, y: 0)
        }, completion: { _ in
            containerSnapshot.removeFromSuperview()
            guard seq == self.presentationSeq else { return }
            self.finalizeWebViewAttachment(
                webView: webView, appId: appId, path: path, pageInstanceId: pageInstanceId)
        })
    }

    /// Perform slide transition between WebViews for forward/backward navigation
    private func performSlideTransition(
        from currentWebView: WKWebView,
        to targetWebView: WKWebView,
        animationType: LxAppAnimation,
        appId: String,
        path: String,
        pageInstanceId: String?
    ) {
        let isBackNavigation = animationType == .pop
        let animationDuration: TimeInterval = 0.3
        presentationSeq += 1
        presentedWebView = targetWebView
        let seq = presentationSeq

        // Set up initial positions - use view bounds as fallback if rootContainer bounds is zero
        let screenWidth = rootContainer.bounds.width > 0 ? rootContainer.bounds.width : view.bounds.width
        let slideInTranslation: CGFloat = isBackNavigation ? -screenWidth : screenWidth
        let slideOutTranslation: CGFloat = isBackNavigation ? screenWidth : -screenWidth

        // Ensure target WebView is properly configured for animation. Anchor it
        // at the TARGET page's final top offset up front — correcting it after
        // the animation makes the content jump at the end of the slide.
        if targetWebView.superview != rootContainer {
            rootContainer.addSubview(targetWebView)
            targetWebView.translatesAutoresizingMaskIntoConstraints = false

            NSLayoutConstraint.activate([
                targetWebView.leadingAnchor.constraint(equalTo: rootContainer.leadingAnchor),
                targetWebView.trailingAnchor.constraint(equalTo: rootContainer.trailingAnchor),
                targetWebView.topAnchor.constraint(equalTo: rootContainer.topAnchor, constant: calculateTopOffset(for: appId, path: path)),
                targetWebView.bottomAnchor.constraint(equalTo: rootContainer.bottomAnchor)
            ])
        }
        // A pooled page is already in the container, possibly under a page
        // re-attached since; it must slide in on top.
        rootContainer.bringSubviewToFront(targetWebView)

        // Configure WebView appearance
        configureWebView(targetWebView)
        targetWebView.resumeWebView()

        // Handle same WebView case (forward/backward to same page)
        if currentWebView == targetWebView {
            performSameWebViewAnimation(
                webView: currentWebView,
                animationType: animationType,
                appId: appId,
                path: path,
                pageInstanceId: pageInstanceId
            )
            return

        } else {
            // Different WebViews - normal slide transition
            // Ensure target WebView is properly configured and visible
            targetWebView.transform = .identity
            targetWebView.isHidden = false
            targetWebView.alpha = 1.0

            // Scheme canvas during the slide: a fresh webview has no paint
            // yet, and fixed white flashed on every first dark navigation.
            let canvas = resolvedCanvasColor()
            targetWebView.backgroundColor = canvas
            targetWebView.scrollView.backgroundColor = canvas
            targetWebView.layer.backgroundColor = canvas.cgColor

            // The outgoing custom-navbar page may have cleared the host window.
            // Restore every backing layer for the transition; the destination
            // styling is reapplied when attachment is finalized.
            setOpaqueBackgrounds()

            // The content swap below moves (or hides) the shared bar for the
            // incoming page, baring the outgoing page's strip mid-slide — let
            // a snapshot of the old bar ride out with the old webview instead.
            var outgoingBarSnapshot: UIView?
            if let navigationBar = globalNavigationBar, !navigationBar.isHidden,
               let snapshot = navigationBar.snapshotView(afterScreenUpdates: false) {
                snapshot.frame = navigationBar.frame
                rootContainer.addSubview(snapshot)
                outgoingBarSnapshot = snapshot
            }

            // A direct navigateTo reaches this method without first applying
            // the destination chrome. When a custom-navbar page enters a
            // default-navbar page, the shared bar starts off-screen and its
            // old transparent window backing is otherwise visible until the
            // slide completes. Hold the destination bar colour underneath it.
            let targetNavState = lingxia.getNavigationBarState(appId, path)
            var enteringBarBackdrop: UIView?
            if globalNavigationBar?.isHidden == true, targetNavState.show_navbar,
               let navigationBar = globalNavigationBar {
                rootContainer.layoutIfNeeded()
                let backdrop = UIView(frame: navigationBar.frame)
                backdrop.backgroundColor = UIColor(argb: targetNavState.background_color)
                backdrop.isOpaque = true
                rootContainer.addSubview(backdrop)
                enteringBarBackdrop = backdrop
            }

            // Set initial position for target WebView
            targetWebView.transform = CGAffineTransform(translationX: slideInTranslation, y: 0)

            // Set initial position for navbar
            if let navigationBar = globalNavigationBar {
                navigationBar.transform = CGAffineTransform(translationX: slideInTranslation, y: 0)
            }

            // Swap the bar contents only after the bar is translated off-screen
            // — updating in place flashes the new title over the old page, and
            // the full updateNavigationBar would also re-anchor the OUTGOING
            // webview's constraints (a visible pre-animation jump).
            updateNavigationBarContent(appId: appId, path: path)
            updateTabBar(for: appId, path: path)
            if let navigationBar = globalNavigationBar, !navigationBar.isHidden {
                rootContainer.bringSubviewToFront(navigationBar)
            }

            // Force layout update to ensure proper frame sizes
            rootContainer.layoutIfNeeded()

            // Perform slide animation - WebView and navbar together
            UIView.animate(withDuration: animationDuration, delay: 0, options: [.curveEaseInOut], animations: {
                // Slide target WebView in
                targetWebView.transform = .identity

                // Slide current WebView out
                currentWebView.transform = CGAffineTransform(translationX: slideOutTranslation, y: 0)
                outgoingBarSnapshot?.transform = CGAffineTransform(translationX: slideOutTranslation, y: 0)

                // Animate navbar with WebViews
                if let navigationBar = self.globalNavigationBar {
                    navigationBar.transform = .identity
                }
            }, completion: { _ in
                // Clean up after animation
                outgoingBarSnapshot?.removeFromSuperview()
                enteringBarBackdrop?.removeFromSuperview()
                // A newer presentation (a back during the slide) owns the screen: put away only
                // this slide's page, unless that presentation shows it.
                guard seq == self.presentationSeq else {
                    if targetWebView !== self.presentedWebView {
                        self.parkInactiveWebView(targetWebView)
                    }
                    return
                }
                self.parkInactiveWebView(currentWebView)

                // Properly attach WebView to UI after animation
                self.finalizeWebViewAttachment(
                    webView: targetWebView,
                    appId: appId,
                    path: path,
                    pageInstanceId: pageInstanceId
                )
            })
        }
    }

    /// Perform slide out transition when no target WebView is available
    private func performSlideOutTransition(from currentWebView: WKWebView, animationType: LxAppAnimation) {
        let isBackward = animationType == .pop
        let animationDuration: TimeInterval = 0.3

        let screenWidth = rootContainer.bounds.width
        let slideOutTranslation: CGFloat = isBackward ? screenWidth : -screenWidth

        UIView.animate(withDuration: animationDuration, delay: 0, options: [.curveEaseInOut], animations: {
            currentWebView.transform = CGAffineTransform(translationX: slideOutTranslation, y: 0)
        }, completion: { _ in
            self.parkInactiveWebView(currentWebView)
        })
    }
    #endif
}

extension LxAppViewController: UIGestureRecognizerDelegate {
    /// A guest lxapp's WKWebView is attached later and its scroll pan would
    /// otherwise cancel this edge swipe. Only pans wait: taps and long-presses
    /// near the edge stay immediate. The edge pan fails at once unless the
    /// touch starts on the left edge.
    public func gestureRecognizer(
        _ gestureRecognizer: UIGestureRecognizer,
        shouldBeRequiredToFailBy otherGestureRecognizer: UIGestureRecognizer
    ) -> Bool {
        guard gestureRecognizer === backEdgePanGesture,
              otherGestureRecognizer is UIPanGestureRecognizer,
              let otherView = otherGestureRecognizer.view else {
            return false
        }
        return otherView.isDescendant(of: view)
    }
}

#endif
