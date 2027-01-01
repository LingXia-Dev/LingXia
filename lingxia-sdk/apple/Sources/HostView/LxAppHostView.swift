import Foundation
#if !LINGXIA_NO_WEBVIEW
import WebKit
#endif
import OSLog

#if os(iOS)
import UIKit
public typealias LxAppPlatformView = UIView
#elseif os(macOS)
import AppKit
public typealias LxAppPlatformView = NSView
#endif

/// A view that hosts a single LxApp page with its native View or WebView.
///
/// `LxAppHostView` exposes an
/// `AsyncStream` of events plus a `dispatch(command)` API.
/// It has no chrome (no toolbar, no sidebar) — use `LxAppShell`
/// for the full windowed experience.
///
/// ```swift
/// let controller = LxAppController()
/// let hostView = LxAppHostView(controller: controller)
/// container.addSubview(hostView)
/// let session = try await controller.openHomeApp()
/// try await hostView.mount(session)
///
/// for await event in hostView.events {
///     // handle title changes, navigation requests, etc.
/// }
/// ```
@MainActor
public final class LxAppHostView: LxAppPlatformView {
    private final class WeakHostViewBox {
        weak var value: LxAppHostView?

        init(_ value: LxAppHostView) {
            self.value = value
        }
    }

    #if !LINGXIA_NO_WEBVIEW
    private final class NavigationDelegateProxy: NSObject, WKNavigationDelegate {
        nonisolated(unsafe) weak var hostView: LxAppHostView?
        nonisolated(unsafe) weak var forwardedDelegate: (NSObjectProtocol & WKNavigationDelegate)?

        override func responds(to aSelector: Selector!) -> Bool {
            super.responds(to: aSelector) || forwardedDelegate?.responds(to: aSelector) == true
        }

        override func forwardingTarget(for aSelector: Selector!) -> Any? {
            if forwardedDelegate?.responds(to: aSelector) == true {
                return forwardedDelegate
            }
            return super.forwardingTarget(for: aSelector)
        }

        func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
            hostView?.documentPainted = false
            hostView?.emit(.didStartLoading)
            forwardedDelegate?.webView?(webView, didStartProvisionalNavigation: navigation)
        }

        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            WebViewManager.hideLxAppScrollIndicators(webView)
            hostView?.emit(.didFinishLoading)
            forwardedDelegate?.webView?(webView, didFinish: navigation)
        }

        func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
            hostView?.documentFailed(webView, error: error)
            forwardedDelegate?.webView?(webView, didFail: navigation, withError: error)
        }

        func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
            hostView?.documentFailed(webView, error: error)
            forwardedDelegate?.webView?(webView, didFailProvisionalNavigation: navigation, withError: error)
        }
    }
    #endif

    private nonisolated(unsafe) static var registry: [LxAppHostViewID: WeakHostViewBox] = [:]

    // MARK: - Properties

    /// Stable identifier for this host view instance.
    public let id = LxAppHostViewID()

    /// Controller driving the sessions rendered by this host view.
    public let controller: LxAppController

    #if !LINGXIA_NO_WEBVIEW
    /// The underlying WKWebView. Exposed read-only for advanced use cases.
    public private(set) var webView: WKWebView?
    #endif

    /// The session currently mounted in this host view.
    public private(set) var mountedSession: LxAppSession?
    /// The hosted GPU page's view, in place of a WebView.
    private var gpuView: LxAppPlatformView?
    private var documentPainted = false
    var resolvePage: (String, UInt64, String) -> PageBindingResult = pageBinding

    /// The app ID currently loaded in this host view.
    public private(set) var appId: String?

    /// The current page path.
    public private(set) var currentPath: String?

    /// Whether the webview can navigate back.
    public private(set) var canGoBack: Bool = false

    private static let log = OSLog(subsystem: "LingXia", category: "LxAppHostView")
    private static let mountRetryDelayNs: UInt64 = 50_000_000
    private static let mountRetryCount = 40
    #if !LINGXIA_NO_WEBVIEW
    private var titleObservation: NSKeyValueObservation?
    private var canGoBackObservation: NSKeyValueObservation?
    private var loadingObservation: NSKeyValueObservation?
    private let navigationDelegateProxy = NavigationDelegateProxy()
    #endif
    private var controllerEventsTask: Task<Void, Never>?

    // MARK: - Events

    /// Continuous stream of host view events. Each call returns an
    /// independent stream (multiple consumers supported).
    public var events: AsyncStream<LxAppHostViewEvent> {
        let id = nextContinuationId
        nextContinuationId += 1
        let (stream, continuation) = AsyncStream.makeStream(of: LxAppHostViewEvent.self)
        continuations[id] = continuation
        continuation.onTermination = { [weak self] _ in
            Task { @MainActor in
                self?.continuations.removeValue(forKey: id)
            }
        }
        return stream
    }

    private var continuations: [Int: AsyncStream<LxAppHostViewEvent>.Continuation] = [:]
    private var nextContinuationId = 0

    // MARK: - Init

    public init(controller: LxAppController, frame: CGRect = .zero) {
        self.controller = controller
        super.init(frame: frame)
        Self.registry[id] = WeakHostViewBox(self)
        #if !LINGXIA_NO_WEBVIEW
        navigationDelegateProxy.hostView = self
        #endif
        observeControllerEvents()
    }

    @available(*, unavailable, message: "Use init(controller:frame:) instead.")
    public override init(frame: CGRect) {
        self.controller = LxAppController()
        super.init(frame: frame)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("LxAppHostView does not support Interface Builder")
    }

    deinit {
        let hostViewId = id
        #if !LINGXIA_NO_WEBVIEW
        nonisolated(unsafe) let titleObservation = titleObservation
        nonisolated(unsafe) let canGoBackObservation = canGoBackObservation
        nonisolated(unsafe) let loadingObservation = loadingObservation
        nonisolated(unsafe) let hostedWebView = webView
        nonisolated(unsafe) let delegateProxy = navigationDelegateProxy
        #endif
        let eventsTask = controllerEventsTask

        let cleanup = { @Sendable in
            MainActor.assumeIsolated {
                Self.registry.removeValue(forKey: hostViewId)
                #if !LINGXIA_NO_WEBVIEW
                titleObservation?.invalidate()
                canGoBackObservation?.invalidate()
                loadingObservation?.invalidate()
                if let hostedWebView,
                   hostedWebView.navigationDelegate === delegateProxy {
                    hostedWebView.navigationDelegate = delegateProxy.forwardedDelegate
                }
                delegateProxy.forwardedDelegate = nil
                delegateProxy.hostView = nil
                #endif
                eventsTask?.cancel()
            }
        }
        if Thread.isMainThread {
            cleanup()
        } else {
            DispatchQueue.main.async(execute: cleanup)
        }
    }

    #if os(iOS)
    /// Back as a close request: the page's open dialog or popover takes it.
    func closeRequest() -> Bool {
        (gpuView as? GpuPageView)?.closeRequest() ?? false
    }
    #endif

    // MARK: - Attach

    #if !LINGXIA_NO_WEBVIEW
    /// Attach an existing WKWebView to this host view.
    ///
    /// The host view takes ownership of layout. The WKWebView is added
    /// as a subview and resized to fill bounds.
    public func attach(
        _ wv: WKWebView,
        appId: String? = nil,
        path: String? = nil,
        reportsPageShow: Bool = true
    ) {
        clearEventObservers()
        self.webView?.removeFromSuperview()
        gpuView?.removeFromSuperview()
        gpuView = nil
        WebViewManager.configureWebViewTransparency(wv, transparent: false)
        WebViewManager.hideLxAppScrollIndicators(wv)
        let resolvedAppId = appId ?? wv.appId
        let resolvedPath = path ?? wv.currentPath
        if let resolvedAppId, let resolvedPath {
            wv.setup(appId: resolvedAppId, path: resolvedPath)
        }
        self.webView = wv
        self.appId = resolvedAppId
        self.currentPath = resolvedPath
        self.canGoBack = wv.canGoBack
        if let appId = self.appId,
           let path = self.currentPath,
           let session = controller.session(forAppId: appId),
           session.path == path {
            self.mountedSession = session
        }

        WebViewManager.attachWebViewToContainer(wv, container: self, reportsPageShow: reportsPageShow)
        setupEventObservers(for: wv)
        emit(.didChangeTitle(wv.title))
        emit(.didUpdateCanGoBack(canGoBack))
        if wv.isLoading {
            emit(.didStartLoading)
        }
    }
    #endif

    /// A GPU page renders natively: host its view where a WebView would go.
    private func attachGpu(token: Int64, appId: String, path: String, reportsPageShow: Bool) {
        #if !LINGXIA_NO_WEBVIEW
        clearEventObservers()
        webView?.removeFromSuperview()
        webView = nil
        #endif
        gpuView?.removeFromSuperview()
        let view = GpuPages.view(for: token)
        view.translatesAutoresizingMaskIntoConstraints = false
        addSubview(view)
        NSLayoutConstraint.activate([
            view.leadingAnchor.constraint(equalTo: leadingAnchor),
            view.trailingAnchor.constraint(equalTo: trailingAnchor),
            view.topAnchor.constraint(equalTo: topAnchor),
            view.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        gpuView = view
        self.appId = appId
        currentPath = path
        canGoBack = false
        if reportsPageShow { lingxia.onPageShow(appId, path) }
    }

    #if !LINGXIA_NO_WEBVIEW
    private func documentFailed(_ view: WKWebView, error: Error) {
        emit(.didFail(LxAppErrorPayload.from(error)))
        #if os(macOS)
        guard (error as NSError).code != NSURLErrorCancelled else { return }
        finishDocumentWait(view)
        #endif
    }
    #endif

    #if os(macOS)
    #if !LINGXIA_NO_WEBVIEW
    private var documentReady: (@MainActor () -> Void)?

    private func finishDocumentWait(_ view: WKWebView) {
        guard webView === view else { return }
        view.cancelDocumentPaintWatch()
        documentPainted = true
        let done = documentReady
        documentReady = nil
        done?()
    }
    #endif

    /// Runs `then` once the mounted page has something to show.
    func whenPageDraws(_ then: @escaping @MainActor () -> Void) {
        if let page = gpuView as? GpuPageView { return page.reveal(orBlank: false, then: then) }
        #if LINGXIA_NO_WEBVIEW
        then()
        #else
        if documentPainted { return then() }
        documentReady = then
        webView?.whenDocumentHasPainted(appPage: true) { [weak self] view in
            self?.finishDocumentWait(view)
        }
        #endif
    }

    private var panelWait: PanelReadiness?

    var awaitPanelView: @MainActor (String, UInt64, String?, @escaping @MainActor (Bool) -> Void) -> Void =
        WebViewManager.awaitPageWebView

    func preparePanel(
        _ page: IndependentPanelPage, session: LxAppSession, show: @autoclosure () -> Bool,
        setupLimitNs: UInt64 = 2_000_000_000,
        onSetupTimeout: (@MainActor () -> Void)? = nil
    ) async throws {
        try Task.checkCancellation()
        if !isMounted(page) && !mountInstance(page.instanceId, session: session, notifyVisible: false) {
            let setup = PanelReadiness()
            var available: Bool?
            let ready = try await setup.untilReady(limitNs: setupLimitNs, onTimeout: onSetupTimeout) { wake in
                if available != nil { return true }
                awaitPanelView(session.appId, page.sessionId, page.instanceId) { success in
                    available = success
                    wake()
                }
                return false
            }
            guard ready, available == true, mountInstance(page.instanceId, session: session, notifyVisible: false)
            else { throw Self.mountError(session, page.instanceId) }
        }
        guard show() else { return }
        let wait = PanelReadiness()
        panelWait = wait
        defer {
            if panelWait === wait { stopPanelWait() }
        }
        let ready = try await wait.untilReady { wake in
            window?.contentView?.layoutSubtreeIfNeeded()
            if let view = gpuView as? GpuPageView { return view.panelFrameReady(wake: wake) }
            #if !LINGXIA_NO_WEBVIEW
            if documentPainted { return true }
            #endif
            whenPageDraws(wake)
            return false
        }
        if !ready {
            LXLog.warn("Panel first frame timed out after \(PanelReadiness.limitMs) ms instance=\(page.instanceId)",
                       category: "LxAppHostView", appId: session.appId, path: session.path)
        }
    }

    private func stopPanelWait() {
        panelWait?.cancel()
        panelWait = nil
        (gpuView as? GpuPageView)?.stopWatchingPanel()
        #if !LINGXIA_NO_WEBVIEW
        documentReady = nil
        webView?.cancelDocumentPaintWatch()
        #endif
    }

    func parkPanel() {
        stopPanelWait()
        (gpuView as? GpuPageView)?.parkPanel()
    }
    #endif

    /// Host the page instance's WebView or GPU view; false while neither exists yet.
    private func attachPage(
        _ pageInstanceId: String,
        session: LxAppSession,
        reportsPageShow: Bool
    ) -> Bool {
        let binding = resolvePage(session.appId, session.id.rawValue, pageInstanceId)
        if binding.gpu_token != 0 {
            attachGpu(token: binding.gpu_token, appId: session.appId, path: session.path, reportsPageShow: reportsPageShow)
            mountedSession = session
            return true
        }
        #if !LINGXIA_NO_WEBVIEW
        if binding.webview_ptr != 0,
           let webView = WebViewManager.managedWebView(pointer: binding.webview_ptr, pageInstanceId: pageInstanceId) {
            attach(webView, appId: session.appId, path: session.path, reportsPageShow: reportsPageShow)
            mountedSession = session
            return true
        }
        #endif
        return false
    }

    /// An isolated instance never resolves by route, so report only the instance.
    private func mountInstance(_ id: String, session: LxAppSession, notifyVisible: Bool) -> Bool {
        guard attachPage(id, session: session, reportsPageShow: false) else { return false }
        _ = notifyPageInstanceMounted(id)
        if notifyVisible { _ = notifyPageInstanceVisible(id) }
        return true
    }

    private static func mountError(_ session: LxAppSession, _ id: String) -> LxAppErrorPayload {
        LxAppErrorPayload(
            code: "webview_not_ready",
            message: "The page instance could not be mounted",
            details: .object([
                "appId": .string(session.appId),
                "path": .string(session.path),
                "sessionId": .number(Double(session.id.rawValue)),
                "pageInstanceId": .string(id),
            ])
        )
    }

    /// Mount an existing controller session into this host view.
    public func mount(
        sessionId: LxAppSessionID,
        notifyVisibleOnMount: Bool = true
    ) async throws {
        guard let session = controller.sessions[sessionId] else {
            throw LxAppErrorPayload(
                code: "session_not_found",
                message: "No controller session exists for \(sessionId.rawValue)"
            )
        }
        try await mount(session, notifyVisibleOnMount: notifyVisibleOnMount)
    }

    /// Mount an already opened session into this host view.
    public func mount(
        _ session: LxAppSession,
        notifyVisibleOnMount: Bool = true
    ) async throws {
        if case .string(let pageInstanceId)? = session.userInfo["pageInstanceId"] {
            for _ in 0..<Self.mountRetryCount {
                if mountInstance(pageInstanceId, session: session, notifyVisible: notifyVisibleOnMount) { return }
                try await Task.sleep(nanoseconds: Self.mountRetryDelayNs)
            }
            throw Self.mountError(session, pageInstanceId)
        }

        for _ in 0..<Self.mountRetryCount {
            // A session that names no instance shows its app's current page.
            let pageInstanceId = Self.currentPageInstanceId(
                appId: session.appId,
                sessionId: session.id.rawValue
            )

            if let pageInstanceId, attachPage(pageInstanceId, session: session, reportsPageShow: true) {
                _ = notifyPageInstanceMounted(pageInstanceId)
                if notifyVisibleOnMount {
                    _ = notifyPageInstanceVisible(pageInstanceId)
                }
                return
            }
            try await Task.sleep(nanoseconds: Self.mountRetryDelayNs)
        }

        throw LxAppErrorPayload(
            code: "webview_not_ready",
            message: "Timed out waiting for the session page to be ready",
            details: .object([
                "appId": .string(session.appId),
                "path": .string(session.path),
                "sessionId": .number(Double(session.id.rawValue)),
            ])
        )
    }

    #if os(macOS)
    /// The session-qualified binding is empty after disposal or a restart. A view
    /// that has moved into a main no longer belongs to the panel either.
    func isMounted(_ page: IndependentPanelPage) -> Bool {
        guard let session = mountedSession,
              case .string(let id)? = session.userInfo["pageInstanceId"],
              id == page.instanceId else { return false }
        let top = resolvePage(session.appId, session.id.rawValue, "")
        guard page.isCurrent(sessionId: session.id.rawValue, top: top.page_instance_id.toString()) else { return false }
        if let view = gpuView as? GpuPageView {
            return view.superview === self && view.token == top.gpu_token
        }
        #if LINGXIA_NO_WEBVIEW
        return false
        #else
        guard let webView, webView.superview === self else { return false }
        return UInt(bitPattern: Unmanaged.passUnretained(webView).toOpaque()) == top.webview_ptr
        #endif
    }
    #endif

    static func currentPageInstanceId(appId: String, sessionId: UInt64) -> String? {
        guard sessionId > 0 else { return nil }
        let id = pageBinding(appId, sessionId, "").page_instance_id.toString()
        return id.isEmpty ? nil : id
    }

    /// Unmount the current session from this host view.
    public func unmount(reason: String = "programmatic") {
        if case .string(let pageInstanceId)? = mountedSession?.userInfo["pageInstanceId"] {
            _ = notifyPageInstanceHidden(pageInstanceId, reason)
        } else if let session = mountedSession {
            if let pageInstanceId = Self.currentPageInstanceId(
                appId: session.appId,
                sessionId: session.id.rawValue
            ) {
                _ = notifyPageInstanceHidden(pageInstanceId, reason)
            }
        }
        #if !LINGXIA_NO_WEBVIEW
        clearEventObservers()
        webView?.removeFromSuperview()
        webView = nil
        #endif
        gpuView?.removeFromSuperview()
        gpuView = nil
        mountedSession = nil
        appId = nil
        currentPath = nil
        canGoBack = false
    }

    // MARK: - Commands

    /// Dispatch a command to this host view.
    public func dispatch(_ command: LxAppHostViewCommand) {
        switch command {
        #if !LINGXIA_NO_WEBVIEW
        case .reload:
            webView?.reload()
        case .goBack:
            webView?.goBack()
        case .scrollToTop:
            #if os(iOS)
            webView?.scrollView.setContentOffset(.zero, animated: true)
            #elseif os(macOS)
            webView?.evaluateJavaScript("window.scrollTo(0,0)", completionHandler: nil)
            #endif
        #else
        case .reload, .goBack, .scrollToTop: break
        #endif
        case .triggerCapsuleAction(let action):
            guard let appId else { return }
            let _ = onLxappEvent(appId, LxAppEvent.capsuleClick, action.rawValue)
        }
    }

    // MARK: - Internal event emission

    /// Emit an event to all active consumers.
    internal func emit(_ event: LxAppHostViewEvent) {
        for (_, c) in continuations {
            c.yield(event)
        }
    }

    internal static func resolve(id: LxAppHostViewID) -> LxAppHostView? {
        if let hostView = registry[id]?.value {
            return hostView
        }
        registry.removeValue(forKey: id)
        return nil
    }

    private func observeControllerEvents() {
        controllerEventsTask = Task { [weak self, controller] in
            for await event in controller.events {
                guard let self else { return }
                switch event {
                case .didNavigate(let sessionId, _, _, _):
                    // A tray follows the platform navigation callback, including while hidden.
                    guard mountedSession?.id == sessionId, mountedSession?.userInfo["appUISurfaceId"] == nil else { continue }
                    try? await mount(sessionId: sessionId)
                case .didClose(let session):
                    guard mountedSession?.id == session.id else { continue }
                    unmount()
                default:
                    continue
                }
            }
        }
    }

    #if !LINGXIA_NO_WEBVIEW
    private func setupEventObservers(for webView: WKWebView) {
        titleObservation = webView.observe(\.title, options: [.new]) { [weak self] webView, _ in
            Task { @MainActor [weak self] in
                self?.emit(.didChangeTitle(webView.title))
            }
        }

        canGoBackObservation = webView.observe(\.canGoBack, options: [.new]) { [weak self] webView, _ in
            Task { @MainActor [weak self] in
                guard let self else { return }
                self.canGoBack = webView.canGoBack
                self.emit(.didUpdateCanGoBack(webView.canGoBack))
            }
        }

        loadingObservation = webView.observe(\.isLoading, options: [.new]) { [weak self] webView, _ in
            Task { @MainActor [weak self] in
                guard let self else { return }
                if webView.isLoading {
                    self.emit(.didStartLoading)
                } else {
                    self.emit(.didFinishLoading)
                }
            }
        }

        if let existingDelegate = webView.navigationDelegate,
           (existingDelegate as AnyObject) !== navigationDelegateProxy {
            navigationDelegateProxy.forwardedDelegate = existingDelegate
        } else {
            navigationDelegateProxy.forwardedDelegate = nil
        }
        webView.navigationDelegate = navigationDelegateProxy
    }

    private func clearEventObservers() {
        #if os(macOS)
        stopPanelWait()
        #endif
        documentPainted = false
        titleObservation?.invalidate()
        canGoBackObservation?.invalidate()
        loadingObservation?.invalidate()
        titleObservation = nil
        canGoBackObservation = nil
        loadingObservation = nil

        if let webView,
           webView.navigationDelegate === navigationDelegateProxy {
            webView.navigationDelegate = navigationDelegateProxy.forwardedDelegate
        }
        navigationDelegateProxy.forwardedDelegate = nil
    }
    #endif

    // MARK: - Layout

    #if !LINGXIA_NO_WEBVIEW
    #if os(macOS)
    public override func layout() {
        super.layout()
        webView?.frame = bounds
    }
    #else
    public override func layoutSubviews() {
        super.layoutSubviews()
        // An embedded host has no LxAppViewController to report the display rotation.
        if let scene = window?.windowScene { LxSensors.update(scene) }
        webView?.frame = bounds
    }
    #endif
    #endif
}

private extension LxAppErrorPayload {
    static func from(_ error: Error) -> LxAppErrorPayload {
        if let payload = error as? LxAppErrorPayload {
            return payload
        }

        let nsError = error as NSError
        return LxAppErrorPayload(
            code: nsError.domain,
            message: nsError.localizedDescription
        )
    }
}
