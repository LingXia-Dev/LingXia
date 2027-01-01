#if os(macOS)
import Foundation
#if !LINGXIA_NO_WEBVIEW
import WebKit
#endif
import AppKit
import CLingXiaRustAPI
import os.log

#if !LINGXIA_NO_WEBVIEW
extension macOSLxAppViewController: WKNavigationDelegate {}
#endif
@MainActor
class macOSLxAppViewController: NSViewController {
    private static let log = OSLog(subsystem: "LingXia", category: "macOSLxAppViewController")

    /// Page-navigation slide duration; matches the iOS/Android 300ms transition.

    var appId: String
    internal var currentPath: String
    /// The page instance shown at `currentPath`; nil follows the app's current
    /// page until the runtime names one.
    private var currentPageInstanceId: String?
    private var sessionId: UInt64
    /// Set when this controller hosts an lxapp presented as an aside. The
    /// window's navigation toolbar and the core's current page belong to the
    /// main, so an aside's page changes must not write either.
    internal var hostsAside = false
    /// The aside's own navigation bar. The window toolbar shows the main's
    /// page; an aside page gets the same bar sized to the aside, fed this
    /// app's navigation state. It collapses for `navigationBar: 'none'` and
    /// at the root of the stack unless Home is offered.
    private var asideNavigationBar: MacNavigationToolbar?
    /// The app's tabBar inside the aside (asides never enter the sidebar).
    private var asideTabBar: AsideTabBarView?
    nonisolated(unsafe) private var tabBarObserver: NSObjectProtocol?
    nonisolated(unsafe) private var gpuChromeObserver: NSObjectProtocol?
    private var webViewContainer: NSView!
    #if !LINGXIA_NO_WEBVIEW
    private weak var activeWebView: WKWebView?
    #endif
    /// The GPU page on screen, when the current page renders natively.
    private weak var activeGpuView: NSView?
    /// Covers a freshly swapped-in webview until its document paints:
    /// WKWebView's pre-commit frame is white, which reads as a flash.
    private var loadingPlaceholder: NSView?
    private var loadingObservation: NSKeyValueObservation?
    /// Owns when and how a page slides. Shared with the runner so the two
    /// hosts cannot drift apart again.
    private let pageTransition = LxAppPageTransition()

    nonisolated(unsafe) private var closeAppObserver: NSObjectProtocol?

    init(appId: String, path: String, pageInstanceId: String?, sessionId: UInt64) {
        self.appId = appId
        self.currentPath = path
        self.currentPageInstanceId = pageInstanceId
        self.sessionId = sessionId
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    deinit {
        closeAppObserver.map(NotificationCenter.default.removeObserver)
        tabBarObserver.map(NotificationCenter.default.removeObserver)
        gpuChromeObserver.map(NotificationCenter.default.removeObserver)
    }

    override func loadView() {
        view = NSView()
        view.wantsLayer = true
        applyPageCanvasBackground()
    }

    override func viewDidLoad() {
        super.viewDidLoad()

        setupLayout()
        setupNotificationObservers()
        loadPageContent()
    }

    override func viewDidLayout() {
        super.viewDidLayout()
        reportSurfaceViewport()
    }

    override func viewDidAppear() {
        super.viewDidAppear()
        reportSurfaceViewport()
    }

    /// The page's viewport: in an aside the view also holds the navigation
    /// bar and tabBar above the page.
    func surfaceViewportSize() -> CGSize? {
        guard isViewLoaded, view.window != nil else { return nil }
        let size = (webViewContainer ?? view).bounds.size
        return size.width > 0 && size.height > 0 ? size : nil
    }

    @discardableResult
    func reportSurfaceViewport() -> Bool {
        guard let size = surfaceViewportSize() else { return false }
        // Measured but not reported while another host presents this lxapp.
        guard SurfaceViewportPresenter.admits(appId: appId, from: view.window) else { return true }
        _ = setSurfaceViewport(appId, Double(size.width), Double(size.height))
        return true
    }

    // MARK: - UI Setup

    private func setupLayout() {
        view.wantsLayer = true
        applyPageCanvasBackground()

        setupWebViewContainer()

        let contentTop: NSLayoutYAxisAnchor
        if hostsAside {
            let bar = MacNavigationToolbar(followsSharedState: false)
            bar.pageState = { [weak self] in self?.pageNavigationState }
            bar.collapsesWithoutNavigation = true
            bar.translatesAutoresizingMaskIntoConstraints = false
            bar.onNavigationAction = { [weak self] action in
                guard let self else { return }
                let event: String
                switch action {
                case "home": event = LxAppEvent.navigationActionHome
                case "refresh": event = LxAppEvent.navigationActionRefresh
                default: event = LxAppEvent.navigationActionBack
                }
                _ = onLxappEvent(self.appId, LxAppEvent.navigationClick, event)
            }
            view.addSubview(bar)
            NSLayoutConstraint.activate([
                bar.topAnchor.constraint(equalTo: view.topAnchor),
                bar.leadingAnchor.constraint(equalTo: view.leadingAnchor),
                bar.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            ])
            asideNavigationBar = bar
            let tabBar = AsideTabBarView(appId: appId)
            view.addSubview(tabBar)
            NSLayoutConstraint.activate([
                tabBar.topAnchor.constraint(equalTo: bar.bottomAnchor),
                tabBar.leadingAnchor.constraint(equalTo: view.leadingAnchor),
                tabBar.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            ])
            asideTabBar = tabBar
            contentTop = tabBar.bottomAnchor
            updateNavigationBar(appId: appId, path: currentPath)
        } else {
            contentTop = view.topAnchor
        }

        NSLayoutConstraint.activate([
            webViewContainer.topAnchor.constraint(equalTo: contentTop),
            webViewContainer.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            webViewContainer.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            webViewContainer.bottomAnchor.constraint(equalTo: view.bottomAnchor)
        ])

        view.needsLayout = true
        view.layoutSubtreeIfNeeded()
    }

    private func setupWebViewContainer() {
        webViewContainer = NSView()
        webViewContainer.wantsLayer = true
        webViewContainer.layer?.masksToBounds = true
        webViewContainer.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(webViewContainer)
    }

    // MARK: - WebView

    private func loadPageContent() {
        if !showPageIfReady(pageInstanceId: currentPageInstanceId, animation: .none) {
            // The first mount can race the page's WebView creation; converge
            // like navigate() does instead of silently staying blank.
            showWhenPageReady(
                appId: appId,
                pageInstanceId: currentPageInstanceId,
                sessionId: sessionId,
                animationType: .none
            )
        }
    }

    #if !LINGXIA_NO_WEBVIEW
    private func showWebViewToUser(
        _ webView: WKWebView,
        pageInstanceId: String?,
        animation: LxAppAnimation = .none
    ) {
        // A controller-backed host can observe the same committed navigation
        // after the platform callback already attached it. Keep that repeated
        // delivery idempotent instead of detaching and constraining the same
        // WebView again.
        if animation == .none,
           activeWebView === webView,
           webView.superview === webViewContainer {
            webView.resumeWebView()
            return
        }

        // Same target webview (navigate to the already-shown page): a container
        // CATransition has no sublayer change to animate, so drive the slide from
        // a snapshot of the current page. Different webview: swap under a
        // CATransition (new page slides in over the old).
        if animation != .none, let current = activeWebView, current === webView {
            performSameWebViewTransition(webView: webView, animation: animation)
            return
        }
        // Sliding a page that has not painted yet shows its content settling —
        // React mounting, images and fonts landing — inside a frame that is
        // already moving. Hold the outgoing page instead and slide once the
        // incoming one can draw itself. Tab switches (`.none`) must not wait:
        // a later click cancels the pending swap, so "not that fast" tabbar
        // clicks never change the page.
        if animation != .none,
           activeWebView !== webView,
           LxAppPageTransition.needsPaintWait(webView, animation: animation) {
            let sessionId = self.sessionId
            let path = currentPath
            pageTransition.whenPagePaints(
                webView,
                stillCurrent: { [weak self] in
                    guard let self else { return false }
                    return self.sessionId == sessionId && self.currentPath == path
                        && self.currentPageInstanceId == pageInstanceId
                        && self.activeWebView !== webView
                },
                swap: { [weak self] in
                    self?.performWebViewSwap(webView, animation: animation)
                }
            )
            return
        }

        pageTransition.cancelPendingWait()
        performWebViewSwap(webView, animation: animation)
    }

    private func performWebViewSwap(
        _ webView: WKWebView,
        animation: LxAppAnimation
    ) {
        if activeWebView !== webView {
            pageTransition.install(animation, on: webViewContainer)
        }

        // Detaching the focused WebView hands first responder back to the
        // window, which would take the next Backspace or Escape to the main's
        // path. An aside keeps focus on the page it now shows.
        let keepsFocus = hostsAside && activeWebView.map { old in
            old !== webView && responderIsInside(old)
        } ?? false

        if let old = activeWebView, old !== webView {
            WebViewManager.detachLxAppWebView(old)
        }
        GpuPageMount.detachAll(in: webViewContainer)
        if activeGpuView != nil {
            activeGpuView = nil
            applyPageCanvasBackground()
        }

        for subview in webViewContainer.subviews {
            guard let existingWebView = subview as? WKWebView, existingWebView !== webView else {
                continue
            }
            WebViewManager.detachLxAppWebView(existingWebView)
        }

        WebViewManager.attachLxAppWebView(webView, to: webViewContainer)
        activeWebView = webView
        coverUntilContentPaints(webView)
        if keepsFocus {
            view.window?.makeFirstResponder(webView)
        }
    }

    #endif
    /// Show the page's GPU view when it renders natively; false for a WebView page.
    private func showGpuPage(pageInstanceId: String?) -> Bool {
        guard let view = GpuPageMount.view(appId: appId, sessionId: sessionId, pageInstanceId: pageInstanceId)
        else { return false }
        if activeGpuView === view, view.superview === webViewContainer { return true }
        pageTransition.cancelPendingWait()
        #if !LINGXIA_NO_WEBVIEW
        if let old = activeWebView {
            WebViewManager.detachLxAppWebView(old)
            activeWebView = nil
        }
        #endif
        // The GPU page on screen stays until this one has its content.
        GpuPageMount.attach(view, to: webViewContainer, over: true)
        activeGpuView = view
        WebViewManager.clearPagePlaceholder(self.view)
        applyGpuChrome()
        GpuPageMount.shown(appId: appId, path: currentPath)
        return true
    }

    #if !LINGXIA_NO_WEBVIEW
    /// Whether the window's first responder is `webView` or a view inside it.
    private func responderIsInside(_ webView: WKWebView) -> Bool {
        guard let responder = view.window?.firstResponder else { return false }
        if responder === webView { return true }
        return (responder as? NSView)?.isDescendant(of: webView) ?? false
    }

    #endif

    /// The ground behind the page. Anything that exposes it — a fade, a seam
    /// during a swap, rubber-band overscroll — should show the page's own
    /// canvas rather than the window chrome colour, which is a different grey.
    /// A GPU page's palette paints the ground around it; its pull-to-refresh strip reads the
    /// same canvas through `refreshBackground`.
    private func applyGpuChrome() {
        guard let chrome = (activeGpuView as? GpuPageView)?.chrome else { return }
        view.layer?.backgroundColor = chrome.canvas.cgColor
        webViewContainer.layer?.backgroundColor = chrome.canvas.cgColor
    }

    private func applyPageCanvasBackground() {
        guard activeGpuView == nil else { return }
        webViewContainer?.layer?.backgroundColor = nil
        WebViewManager.configureOpaquePagePlaceholder(view, appId: appId)
    }

    #if !LINGXIA_NO_WEBVIEW
    /// While the incoming webview still loads its document, show the page's
    /// background color instead of WebKit's white pre-commit frame, and fade
    /// it away once the load finishes.
    private func coverUntilContentPaints(_ webView: WKWebView) {
        loadingObservation?.invalidate()
        loadingObservation = nil
        loadingPlaceholder?.removeFromSuperview()
        loadingPlaceholder = nil

        // A fresh instance may swap in before its document load is even
        // queued (url == nil), not just mid-load.
        guard webView.isLoading || webView.url == nil else { return }

        let placeholder = NSView(frame: webViewContainer.bounds)
        placeholder.autoresizingMask = [.width, .height]
        WebViewManager.configureOpaquePagePlaceholder(placeholder, appId: appId)
        webViewContainer.addSubview(placeholder, positioned: .above, relativeTo: webView)
        loadingPlaceholder = placeholder

        let loadHasStarted = webView.isLoading
        loadingObservation = webView.observe(\.isLoading, options: [.new]) { [weak self] observed, change in
            // Reveal on the load FINISHING; the not-yet-started false state
            // never fires here because KVO only reports changes.
            guard change.newValue == false else { return }
            Task { @MainActor [weak self] in
                self?.revealLoadedContent()
            }
            _ = observed
        }
        // The load can finish between the check and the observation.
        if loadHasStarted && !webView.isLoading {
            revealLoadedContent()
        }
        // Never let the cover outlive a load that failed to start or report.
        let coveredPlaceholder = placeholder
        DispatchQueue.main.asyncAfter(deadline: .now() + 4.0) { [weak self] in
            guard let self, self.loadingPlaceholder === coveredPlaceholder else { return }
            self.revealLoadedContent()
        }
    }

    /// Drop the placeholder once the page can draw itself.
    ///
    /// Fading it while the navigation transition is still running reads as a
    /// second animation: the page slides in as a flat colour and then that
    /// colour dissolves, so one navigation looks like two. Most loads finish
    /// inside the 300ms slide, so during it the placeholder is removed outright
    /// and the slide is the only motion. A load that lands after the slide has
    /// nothing to collide with, and there the short fade still reads as content
    /// arriving rather than as a flash.
    private func revealLoadedContent() {
        loadingObservation?.invalidate()
        loadingObservation = nil
        guard let placeholder = loadingPlaceholder else { return }
        loadingPlaceholder = nil
        guard !pageTransition.isRunning else {
            placeholder.removeFromSuperview()
            return
        }
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = 0.15
            placeholder.animator().alphaValue = 0
        }, completionHandler: {
            placeholder.removeFromSuperview()
        })
    }

    /// Navigating to the page already on screen (same WKWebView instance): the
    /// webview now shows the destination, so snapshot the outgoing page, slide it
    /// out while the webview slides in from the opposite edge. `.fade` cross-fades
    /// the snapshot out instead.
    private func performSameWebViewTransition(webView: WKWebView, animation: LxAppAnimation) {
        guard webView.superview === webViewContainer,
              webViewContainer.bounds.width > 0
        else {
            // Not laid out yet — just show it without an animation.
            webView.resumeWebView()
            activeWebView = webView
            return
        }
        let bounds = webViewContainer.bounds
        webViewContainer.layoutSubtreeIfNeeded()
        webView.takeSnapshot(with: nil) { [weak self] image, _ in
            guard let self, let image else {
                webView.resumeWebView()
                self?.activeWebView = webView
                return
            }
            MainActor.assumeIsolated {
                let snap = NSImageView(frame: bounds)
                snap.wantsLayer = true
                snap.imageScaling = .scaleAxesIndependently
                snap.image = image
                snap.autoresizingMask = [.width, .height]
                self.webViewContainer.addSubview(snap, positioned: .above, relativeTo: webView)

                let width = bounds.width
                let forward = animation != .pop
                webView.resumeWebView()
                self.activeWebView = webView

                CATransaction.begin()
                CATransaction.setCompletionBlock { snap.removeFromSuperview() }
                if animation == .fade {
                    let fade = CABasicAnimation(keyPath: "opacity")
                    fade.fromValue = 1.0
                    fade.toValue = 0.0
                    fade.duration = LxAppPageTransition.duration
                    snap.layer?.add(fade, forKey: "lxFadeOut")
                    snap.layer?.opacity = 0.0
                } else {
                    // Incoming webview starts off-screen on the leading/trailing
                    // edge and slides to rest; the snapshot slides out the other way.
                    let inFrom: CGFloat = forward ? width : -width
                    let outTo: CGFloat = forward ? -width : width
                    self.slide(layer: webView.layer, from: inFrom, to: 0)
                    self.slide(layer: snap.layer, from: 0, to: outTo)
                }
                CATransaction.commit()
            }
        }
    }

    #endif
    private func slide(layer: CALayer?, from: CGFloat, to: CGFloat) {
        guard let layer else { return }
        let anim = CABasicAnimation(keyPath: "transform.translation.x")
        anim.fromValue = from
        anim.toValue = to
        anim.duration = LxAppPageTransition.duration
        anim.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
        anim.fillMode = .forwards
        layer.add(anim, forKey: "lxSlide")
        layer.transform = CATransform3DMakeTranslation(to, 0, 0)
    }

    #if !LINGXIA_NO_WEBVIEW
    func currentWebView() -> WKWebView? {
        activeWebView
    }
    #endif

    var presentedPage: (path: String, pageInstanceId: String?) {
        (currentPath, currentPageInstanceId)
    }

    // MARK: - Notifications

    private func setupNotificationObservers() {
        gpuChromeObserver = NotificationCenter.default.addObserver(
            forName: GpuHostChrome.changed, object: nil, queue: .main
        ) { [weak self] notification in
            let page = notification.object as? NSView
            MainActor.assumeIsolated {
                guard let self, page != nil, page === self.activeGpuView else { return }
                self.applyGpuChrome()
            }
        }
        if hostsAside {
            tabBarObserver = NotificationCenter.default.addObserver(
                forName: .tabBarStateChanged, object: nil, queue: .main
            ) { [weak self] notification in
                let appId = notification.object as? String
                MainActor.assumeIsolated {
                    guard let self, appId == nil || appId == self.appId else { return }
                    // A scheme change posts this too; the aside's chrome sits on
                    // the canvas, so it must follow the new scheme.
                    self.applyPageCanvasBackground()
                    self.asideTabBar?.refresh()
                }
            }
        }
        closeAppObserver = NotificationCenter.default.addObserver(
            forName: NSNotification.Name(ACTION_CLOSE_LXAPP), object: nil, queue: .main
        ) { [weak self] notification in
            let appId = notification.userInfo?["appId"] as? String
            Task { @MainActor in
                guard let self = self, let targetAppId = appId, targetAppId == self.appId else { return }
                self.view.window?.close()
            }
        }
    }

    // MARK: - Navigation

    /// `pageInstanceId` names the page to present; nil presents the app's
    /// current page.
    @MainActor
    func navigate(
        appId: String,
        to path: String,
        pageInstanceId: String?,
        with animationType: LxAppAnimation
    ) {
        guard !appId.isEmpty else { return }

        // A restart can navigate before the view loads; force it so `webViewContainer`
        // (built in viewDidLoad) isn't a nil IUO. (`loadViewIfNeeded()` is macOS 14+.)
        _ = self.view

        self.currentPath = path
        self.currentPageInstanceId = pageInstanceId
        updateNavigationBar(appId: appId, path: path)
        if !showPageIfReady(pageInstanceId: pageInstanceId, animation: animationType) {
            showWhenPageReady(
                appId: appId,
                pageInstanceId: pageInstanceId,
                sessionId: sessionId,
                animationType: animationType
            )
        }
        if !hostsAside {
            LxAppCore.setCurrentPath(path, pageInstanceId: pageInstanceId)
        }
    }

    private func showPageIfReady(pageInstanceId: String?, animation: LxAppAnimation) -> Bool {
        #if !LINGXIA_NO_WEBVIEW
        if let webView = findManagedWebView(pageInstanceId: pageInstanceId) {
            showWebViewToUser(webView, pageInstanceId: pageInstanceId, animation: animation)
            return true
        }
        #endif
        return showGpuPage(pageInstanceId: pageInstanceId)
    }

    /// A newer navigation supersedes the pending mount.
    @MainActor
    private func showWhenPageReady(
        appId: String,
        pageInstanceId: String?,
        sessionId: UInt64,
        animationType: LxAppAnimation
    ) {
        let path = currentPath
        WebViewManager.awaitPageWebView(
            appId: appId,
            sessionId: sessionId,
            pageInstanceId: pageInstanceId
        ) { [weak self] ready in
            guard let self,
                  self.appId == appId,
                  self.sessionId == sessionId,
                  self.currentPath == path,
                  self.currentPageInstanceId == pageInstanceId else { return }
            if ready, self.showPageIfReady(pageInstanceId: pageInstanceId, animation: animationType) {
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
                self.navigate(
                    appId: appId,
                    to: current.path.toString(),
                    pageInstanceId: currentPageId,
                    with: .none
                )
            }
        }
    }

    internal func updateSessionId(_ value: UInt64) {
        if value > 0 {
            sessionId = value
        }
        // The shell calls this each time it shows the lxapp in this view. The
        // core keeps one viewport per lxapp session, another skin (a phone
        // frame) may have reported its own since, and a view shown again at
        // its old size lays nothing out.
        reportSurfaceViewport()
    }

    /// Escape the page did not use: an aside that is maximized goes back to
    /// its dock. It never collapses the aside (too easy to hit by accident).
    /// WebKit hands an unconsumed Escape up the responder chain as
    /// `cancelOperation:`; a plain `keyDown` only arrives from native chrome
    /// inside the controller.
    override func cancelOperation(_ sender: Any?) {
        if leaveAsideMaximize() { return }
        nextResponder?.tryToPerform(#selector(NSResponder.cancelOperation(_:)), with: sender)
    }

    /// Keys the page did not use. WebKit re-sends an unhandled key event and
    /// then passes it up the responder chain, so a key arrives here only when
    /// no input, textarea or contenteditable took it: Backspace keeps deleting
    /// text in a field, and pops the stack of a plain page. Back follows
    /// focus: an aside pops its own stack and never the main's. A page with
    /// nothing to pop still consumes the key, so the window does not act on
    /// it for the main.
    override func keyDown(with event: NSEvent) {
        // Only the four modifier keys matter: special keys carry other bits
        // (the function flag, device bits on a synthesized Delete).
        let modifiers = event.modifierFlags.intersection([.shift, .control, .option, .command])
        if event.keyCode == 53, modifiers.isEmpty, leaveAsideMaximize() {
            return
        }
        if event.keyCode == 51, modifiers.isEmpty {
            if hostsAside {
                _ = navigateBackFromKeyboard()
            } else {
                _ = LxAppWindow.navigateMainBackFromKeyboard()
            }
            return
        }
        super.keyDown(with: event)
    }

    private func leaveAsideMaximize() -> Bool {
        guard hostsAside, isAsideSlotMaximized(appId, "lxapp") else { return false }
        _ = setAsideSlotMaximized(appId, "lxapp", false)
        return true
    }

    /// Keyboard Back for an aside page: pops this app's own stack when its
    /// page offers Back. Returns whether it navigated.
    @MainActor
    func navigateBackFromKeyboard() -> Bool {
        guard hostsAside, !currentPath.isEmpty,
              lingxia.getNavigationBarState(appId, currentPath).show_back_button else { return false }
        _ = onLxappEvent(appId, LxAppEvent.navigationClick, LxAppEvent.navigationActionBack)
        return true
    }

    @MainActor
    var pageNavigationState: NavigationBarState? {
        guard !currentPath.isEmpty else { return nil }
        return lingxia.getNavigationBarState(appId, currentPath)
    }

    func updateNavigationBar(appId: String, path: String) {
        // The window toolbar is the main's; an aside shows its own bar.
        if hostsAside {
            guard !path.isEmpty else { return }
            asideNavigationBar?.apply(lingxia.getNavigationBarState(appId, path))
            asideTabBar?.refresh()
            return
        }
        NavigationBarStateManager.shared.updateState(appId: appId, path: path)
    }

    #if !LINGXIA_NO_WEBVIEW
    private func findManagedWebView(pageInstanceId: String?) -> WKWebView? {
        WebViewManager.pageWebView(
            appId: appId,
            sessionId: sessionId,
            pageInstanceId: pageInstanceId
        )
    }
    #endif

    // MARK: - Native Components

    @MainActor
    func pauseNativeComponents() {
        #if !LINGXIA_NO_WEBVIEW
        if let webView = findManagedWebView(pageInstanceId: currentPageInstanceId) {
            MacNativeBridge.notifyPageInactive(for: webView)
        }
        #endif
    }

    @MainActor
    func resumeNativeComponents() {
        #if !LINGXIA_NO_WEBVIEW
        if let webView = findManagedWebView(pageInstanceId: currentPageInstanceId) {
            MacNativeBridge.notifyPageActive(for: webView)
        }
        #endif
    }

    @MainActor
    func destroyNativeComponents() {
        #if !LINGXIA_NO_WEBVIEW
        if let webView = findManagedWebView(pageInstanceId: currentPageInstanceId) {
            MacNativeBridge.notifyPageDestroyed(for: webView)
        }
        #endif
    }
}

#endif
