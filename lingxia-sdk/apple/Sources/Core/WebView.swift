import Foundation
#if !LINGXIA_NO_WEBVIEW
import WebKit
#endif
import CLingXiaRustAPI
import OSLog
@preconcurrency import ObjectiveC

#if os(iOS)
import UIKit
#elseif os(macOS)
import AppKit
#endif

#if !LINGXIA_NO_WEBVIEW
/// WebView extensions for display-related functionality
extension WKWebView {

    private static var appIdKey: UInt8 = 0
    private static var currentPathKey: UInt8 = 0
    private static var nativeComponentPageInstanceKey: UInt8 = 0
    private static var nativeComponentAttachmentGenerationKey: UInt8 = 0
    private static var pageWebTagKey: UInt8 = 0

    var appId: String? {
        get {
            return objc_getAssociatedObject(self, &Self.appIdKey) as? String
        }
        set {
            objc_setAssociatedObject(self, &Self.appIdKey, newValue, .OBJC_ASSOCIATION_COPY_NONATOMIC)
        }
    }

    var currentPath: String? {
        get {
            return objc_getAssociatedObject(self, &Self.currentPathKey) as? String
        }
        set {
            objc_setAssociatedObject(self, &Self.currentPathKey, newValue, .OBJC_ASSOCIATION_COPY_NONATOMIC)
        }
    }

    /// The full webview tag of the lxapp page this web view shows, the way
    /// the runtime names it. Kept from bind time, so it still names the page
    /// once the runtime has dropped the instance.
    var pageWebTag: String? {
        objc_getAssociatedObject(self, &Self.pageWebTagKey) as? String
    }

    /// The page's webtag for automation's hit test; empty for a WebView of no page.
    @objc var automationWebTag: String { pageWebTag ?? "" }

    @MainActor
    fileprivate func bindPageWebTag(pageInstanceId: String) {
        let bound = objc_getAssociatedObject(
            self, &Self.nativeComponentPageInstanceKey) as? String ?? ""
        guard pageWebTag == nil || bound != pageInstanceId else { return }
        let webtag = pageInstanceId.isEmpty ? "" : lingxia.pageWebTag(pageInstanceId).toString()
        objc_setAssociatedObject(
            self,
            &Self.pageWebTagKey,
            webtag.isEmpty ? nil : webtag,
            .OBJC_ASSOCIATION_COPY_NONATOMIC
        )
    }

    var nativeComponentSurfaceBinding: NativeComponentSurfaceBinding {
        guard let pageInstanceID = objc_getAssociatedObject(
            self, &Self.nativeComponentPageInstanceKey) as? String,
            !pageInstanceID.isEmpty
        else {
            return .unproven
        }
        let generation = (objc_getAssociatedObject(
            self, &Self.nativeComponentAttachmentGenerationKey) as? NSNumber)?.uint64Value ?? 0
        let identity = UInt(bitPattern: Unmanaged.passUnretained(self).toOpaque())
        guard let binding = NativeComponentPageBinding(
            pageInstanceID: pageInstanceID,
            webViewIdentity: identity,
            attachmentGeneration: generation
        ) else {
            return .unproven
        }
        return .lxAppPage(binding)
    }

    /// Bind the native-component handler to one native-created PageInstance.
    /// Empty bindings explicitly classify browser/external surfaces as unproven.
    @MainActor
    fileprivate func bindNativeComponentPageInstance(_ rawPageInstanceID: String?) {
        let pageInstanceID = rawPageInstanceID?
            .trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let current = objc_getAssociatedObject(
            self, &Self.nativeComponentPageInstanceKey) as? String ?? ""
        guard current != pageInstanceID else { return }
        let generation = (objc_getAssociatedObject(
            self, &Self.nativeComponentAttachmentGenerationKey) as? NSNumber)?.uint64Value ?? 0
        objc_setAssociatedObject(
            self,
            &Self.nativeComponentAttachmentGenerationKey,
            NSNumber(value: generation &+ 1),
            .OBJC_ASSOCIATION_RETAIN_NONATOMIC
        )
        objc_setAssociatedObject(
            self,
            &Self.nativeComponentPageInstanceKey,
            pageInstanceID.isEmpty ? nil : pageInstanceID,
            .OBJC_ASSOCIATION_COPY_NONATOMIC
        )
    }

    /// Simple page loaded check
    var pageLoaded: Bool {
        return url != nil && !isLoading
    }

    /// Whether an element of the page fills the screen. WebKit then holds the view in a window of its
    /// own and puts it back by itself, so its container must leave it there.
    @MainActor
    var fillsScreen: Bool {
        guard #available(macOS 13.0, *) else { return false }
        return fullscreenState != .notInFullscreen
    }

    /// Ends that before the view goes elsewhere; its window would stay on screen, empty.
    @MainActor
    func leaveScreen() {
        guard fillsScreen else { return }
        closeAllMediaPresentations {}
    }

    /// Hide WebView
    @MainActor
    func pauseWebView() {
        isHidden = true
        #if os(iOS)
        NativeBridge.notifyPageInactive(for: self)
        #elseif os(macOS)
        MacNativeBridge.notifyPageInactive(for: self)
        #endif
    }

    /// Show WebView
    @MainActor
    func resumeWebView() {
        isHidden = false
        #if os(iOS)
        NativeBridge.notifyPageActive(for: self)
        #elseif os(macOS)
        MacNativeBridge.notifyPageActive(for: self)
        #endif
    }

    /// Setup WebView with app info
    @MainActor
    func setup(appId: String, path: String) {
        self.appId = appId
        self.currentPath = path
        LxAppAppearanceRegistry.register(self, appId: appId)
        #if os(macOS)
        // The page decides whether it can be pulled, so the answer is re-read
        // here rather than per scroll event.
        lxPullToRefreshController?.refreshEnabledFlag()
        #endif
    }

    /// Registration state
    var isRegistered: Bool {
        get {
            return objc_getAssociatedObject(self, &AssociatedKeys.isRegistered) as? Bool ?? false
        }
        set {
            objc_setAssociatedObject(self, &AssociatedKeys.isRegistered, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        }
    }

    /// Whether the canvas was configured transparent, so appearance changes
    /// leave it alone. Tracked here because the private key the transparency
    /// setter writes has no matching getter: reading it back throws
    /// NSUnknownKeyException.
    var drawsTransparentCanvas: Bool {
        get {
            return objc_getAssociatedObject(self, &AssociatedKeys.drawsTransparentCanvas) as? Bool ?? false
        }
        set {
            objc_setAssociatedObject(self, &AssociatedKeys.drawsTransparentCanvas, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        }
    }
}

/// Associated object keys
private struct AssociatedKeys {
    nonisolated(unsafe) static var isRegistered: UInt8 = 0
    nonisolated(unsafe) static var drawsTransparentCanvas: UInt8 = 0
}
#endif

/// Shared WebView manager
@MainActor
final class WebViewManager {
    private static let log = OSLog(subsystem: "LingXia", category: "WebView")
    private static var debuggingEnabled = false
    #if !LINGXIA_NO_WEBVIEW
    #if os(macOS)
    // Keep the Objective-C-visible browser subclass linked so Rust can instantiate it by name.
    private static let browserContextMenuWebViewClass: AnyClass = BrowserContextMenuWebView.self
    #endif
    #endif

    static func registerRuntimeClasses() {
        #if !LINGXIA_NO_WEBVIEW
        #if os(macOS)
        _ = browserContextMenuWebViewClass
        #endif
        #endif
    }

    private static var pageWaiters: [UInt64: @MainActor (Bool) -> Void] = [:]
    private static var nextPageWaiterId: UInt64 = 1

    /// Run `completion` once a page has its WebView ready, or with `false`
    /// when it never will (failed, or no longer there): the instance named,
    /// or the app's current page when `pageInstanceId` is nil. The page's
    /// WebView is created asynchronously, so a container asked to show it
    /// early waits for the runtime instead of polling.
    static func awaitPageWebView(
        appId: String,
        sessionId: UInt64,
        pageInstanceId: String?,
        completion: @escaping @MainActor (Bool) -> Void
    ) {
        guard sessionId > 0 else {
            completion(false)
            return
        }
        let id = nextPageWaiterId
        nextPageWaiterId += 1
        pageWaiters[id] = completion
        if lingxia.awaitPageWebView(appId, sessionId, pageInstanceId ?? "", id) {
            pageWaiters.removeValue(forKey: id)?(true)
        }
    }

    static func pageWebViewReady(callbackId: UInt64, ready: Bool) {
        pageWaiters.removeValue(forKey: callbackId)?(ready)
    }

    /// The page instance a webtag from the runtime names, with its route.
    static func page(
        appId: String,
        webtag: String
    ) -> (pageInstanceId: String, path: String)? {
        let binding = pageBindingForWebTag(appId, webtag)
        let pageInstanceId = binding.page_instance_id.toString()
        guard !pageInstanceId.isEmpty else { return nil }
        return (pageInstanceId, binding.path.toString())
    }

    /// The instance id of the app's current page.
    static func currentPageInstanceId(appId: String, sessionId: UInt64) -> String? {
        guard sessionId > 0 else { return nil }
        let pageInstanceId = pageBinding(appId, sessionId, "").page_instance_id.toString()
        return pageInstanceId.isEmpty ? nil : pageInstanceId
    }

    #if !LINGXIA_NO_WEBVIEW
    static func findWebView(pageInstanceId: String) -> WKWebView? {
        let trimmed = pageInstanceId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        return managedWebView(
            pointer: lingxia.findWebViewByPageInstanceId(trimmed),
            pageInstanceId: trimmed
        )
    }

    /// The WebView of a page an lxapp container presents: the instance named,
    /// or the app's current page when the caller has none in hand.
    static func pageWebView(
        appId: String,
        sessionId: UInt64,
        pageInstanceId: String?
    ) -> WKWebView? {
        guard sessionId > 0 else {
            LXLog.error("pageWebView rejected invalid session for \(appId)", category: "WebView")
            return nil
        }
        let binding = pageBinding(appId, sessionId, pageInstanceId ?? "")
        let webView = managedWebView(
            pointer: binding.webview_ptr,
            pageInstanceId: binding.page_instance_id.toString()
        )
        webView?.setup(appId: appId, path: binding.path.toString())
        return webView
    }

    /// Convenience resolve using stored runtime session for the app.
    static func pageWebView(appId: String, pageInstanceId: String?) -> WKWebView? {
        guard let sessionId = LxAppCore.sessionId(for: appId), sessionId > 0 else {
            LXLog.error("pageWebView missing session for \(appId)", category: "WebView")
            return nil
        }
        return pageWebView(appId: appId, sessionId: sessionId, pageInstanceId: pageInstanceId)
    }

    /// The WebView of a browser tab. A tab showing an internal page is bound
    /// to that page's instance; one showing an external document is not.
    static func browserTabWebView(tabId: String) -> WKWebView? {
        let binding = browserTabBinding(tabId)
        let webView = managedWebView(
            pointer: binding.webview_ptr,
            pageInstanceId: binding.page_instance_id.toString()
        )
        webView?.setup(
            appId: getBuiltinBrowserAppId().toString(),
            path: binding.path.toString()
        )
        return webView
    }

    private static func managedWebView(pointer: UInt, pageInstanceId: String) -> WKWebView? {
        guard pointer != 0 else { return nil }
        guard let rawPointer = UnsafeRawPointer(bitPattern: pointer) else {
            LXLog.error("Warning: Invalid WebView pointer received from Rust layer", category: "WebView")
            return nil
        }
        let webView = Unmanaged<WKWebView>.fromOpaque(rawPointer).takeUnretainedValue()
        webView.bindPageWebTag(pageInstanceId: pageInstanceId)
        webView.bindNativeComponentPageInstance(pageInstanceId)
        if debuggingEnabled {
            if #available(iOS 16.4, macOS 13.3, *) {
                webView.isInspectable = true
            }
        }
        #if os(iOS)
        NativeBridge.attachIfNeeded(to: webView)
        #endif
        return webView
    }

    /// Switch between WebViews
    static func switchWebView(from current: WKWebView?, to new: WKWebView?) {
        current?.pauseWebView()
        new?.resumeWebView()
    }

    /// Mount an lxapp page's web view: the view itself, the native-component
    /// bridge, and — on macOS — pull-to-refresh. One call, so every host that
    /// shows a page gets the same set instead of assembling it by hand.
    @MainActor
    static func attachLxAppWebView(_ webView: WKWebView, to container: PlatformView) {
        hideLxAppScrollIndicators(webView)
        #if os(macOS)
        // One page per container: a leftover sibling would keep its
        // companions (refresh bar, component overlay) alongside this page's.
        for subview in container.subviews {
            if let existing = subview as? WKWebView, existing !== webView {
                detachLxAppWebView(existing)
            }
        }
        // Pull-to-refresh owns the page's vertical constraints: a mobile
        // presentation (runner phone frame) slides the page over its spinner.
        let pullToRefresh = MacPullToRefreshController.attachIfNeeded(to: webView, in: container)
        attachWebViewToContainer(
            webView, container: container, constraints: pullToRefresh.pageConstraints(in: container))
        pullToRefresh.didAttachPage()
        MacNativeBridge.attachIfNeeded(to: webView, in: container)
        #else
        attachWebViewToContainer(webView, container: container)
        #endif
    }

    /// Remove an lxapp page and every container-owned companion installed for
    /// it.
    static func detachLxAppWebView(_ webView: WKWebView) {
        #if os(macOS)
        webView.lxPullToRefreshController?.unmount()
        #endif
        webView.pauseWebView()
        webView.removeFromSuperview()
    }

    /// Shared WebView attachment logic
    ///
    /// `reportsPageShow` drives the path-keyed show report. Pass false when the
    /// caller drives the page instance channel itself: that channel names the
    /// instance, and a bare route cannot name an isolated one.
    static func attachWebViewToContainer(
        _ webView: WKWebView,
        container: PlatformView,
        constraints: [NSLayoutConstraint]? = nil,
        reportsPageShow: Bool = true
    ) {
        // Remove from previous parent if any
        webView.leaveScreen()
        webView.removeFromSuperview()

        // Add to new container
        container.addSubview(webView)
        webView.translatesAutoresizingMaskIntoConstraints = false

        // Apply provided constraints or default full-container constraints
        if let customConstraints = constraints {
            NSLayoutConstraint.activate(customConstraints)
        } else {
            NSLayoutConstraint.activate([
                webView.leadingAnchor.constraint(equalTo: container.leadingAnchor),
                webView.trailingAnchor.constraint(equalTo: container.trailingAnchor),
                webView.topAnchor.constraint(equalTo: container.topAnchor),
                webView.bottomAnchor.constraint(equalTo: container.bottomAnchor)
            ])
        }

        // Force layout and show
        #if os(iOS)
        container.setNeedsLayout()
        container.layoutIfNeeded()
        #else
        container.needsLayout = true
        container.layoutSubtreeIfNeeded()
        #endif

        webView.resumeWebView()

        // Trigger onPageShow when WebView is attached and visible
        if reportsPageShow, let appId = webView.appId, let path = webView.currentPath {
            lingxia.onPageShow(appId, path)
        }
    }

    /// Configure WebView transparency - shared logic with platform-specific optimizations
    static func configureWebViewTransparency(_ webView: WKWebView, transparent: Bool) {
        webView.drawsTransparentCanvas = transparent
        #if os(iOS)
        // Resolve from the appearance registry, not the webview's traits: this
        // path runs before the webview joins the hierarchy, where its trait
        // collection still reports the ambient (light) style, and it re-runs
        // on page display, so an ambient cgColor would re-freeze light.
        let dark =
            webView.appId
            .flatMap { LxAppAppearanceRegistry.resolvedDark(appId: $0) } ?? false
        let floor = transparent ? nil : pageFloor(webView)
        let backgroundColor =
            transparent
            ? PlatformColor.clear
            : floor ?? PlatformColor.systemBackground.resolvedColor(
                with: UITraitCollection(userInterfaceStyle: dark ? .dark : .light))
        // An opaque web view draws white of its own where the page draws nothing.
        let isOpaque = !transparent && floor == nil

        // Configure WebView
        webView.backgroundColor = backgroundColor
        webView.isOpaque = isOpaque
        webView.layer.backgroundColor = backgroundColor.cgColor
        if !transparent {
            webView.underPageBackgroundColor = backgroundColor
        }

        // Configure ScrollView (iOS-specific)
        webView.scrollView.backgroundColor = backgroundColor
        webView.scrollView.isOpaque = isOpaque
        webView.scrollView.layer.backgroundColor = backgroundColor.cgColor
        webView.scrollView.layer.isOpaque = isOpaque

        // Configure scroll behavior
        webView.scrollView.contentInsetAdjustmentBehavior = .never
        webView.scrollView.indicatorStyle = .default
        #else
        let backgroundColor = transparent
            ? PlatformColor.clear
            : pageFloor(webView) ?? opaquePageStyle(appId: webView.appId).color
        webView.wantsLayer = true
        webView.layer?.backgroundColor = backgroundColor.cgColor
        // AppKit's WKWebView has no public switch for its own background; a
        // transparent page gets a clear layer and under-page color, and
        // WebKit's base background shows where the page paints nothing.
        webView.underPageBackgroundColor = backgroundColor
        #endif
    }

    /// LxApp pages are native surfaces: hide the WebView's overlay scroll
    /// indicators. Browser-profile WebViews must not call this.
    static func hideLxAppScrollIndicators(_ webView: WKWebView) {
        #if os(iOS)
        webView.scrollView.showsVerticalScrollIndicator = false
        webView.scrollView.showsHorizontalScrollIndicator = false
        func hide(_ view: UIView) {
            if let scroll = view as? UIScrollView {
                scroll.showsVerticalScrollIndicator = false
                scroll.showsHorizontalScrollIndicator = false
            }
            view.subviews.forEach(hide)
        }
        hide(webView)
        #endif
    }
    #endif

    #if os(macOS)
    private static let placeholders = NSMapTable<NSView, NSString>.weakToStrongObjects()

    static func clearPagePlaceholder(_ view: NSView) {
        placeholders.removeObject(forKey: view)
    }

    static func restylePagePlaceholders() {
        for view in placeholders.keyEnumerator().allObjects.compactMap({ $0 as? NSView }) {
            guard let appId = placeholders.object(forKey: view) else { continue }
            paintPlaceholder(view, appId: appId as String)
        }
    }

    static func configureOpaquePagePlaceholder(_ view: NSView, appId: String?) {
        placeholders.setObject(appId as NSString?, forKey: view)
        paintPlaceholder(view, appId: appId)
    }

    private static func paintPlaceholder(_ view: NSView, appId: String?) {
        let style = opaquePageStyle(appId: appId)
        view.appearance = style.appearance
        view.wantsLayer = true
        view.layer?.backgroundColor = style.color.cgColor
    }

    static func opaquePageStyle(appId: String?) -> (appearance: NSAppearance, color: NSColor) {
        let dark =
            appId.flatMap { LxAppAppearanceRegistry.resolvedDark(appId: $0) }
            ?? (NSApp?.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua)
        let appearance = NSAppearance(named: dark ? .darkAqua : .aqua)!

        // The host declares what the page actually paints, so prefer it over a
        // system colour that only happens to look plausible. `controlBackground`
        // is pure white, and a page on a tinted canvas — the showcase paints
        // #f2f2f7 — then flashes white before its own background arrives. iOS
        // already resolves the canvas this way; macOS was the one host reading
        // the declaration and never using it.
        if let declared = pageBackgroundHex(appId: appId, dark: dark) {
            return (appearance, declared)
        }

        var backgroundColor = NSColor.clear
        appearance.performAsCurrentDrawingAppearance {
            let color = NSColor.controlBackgroundColor
            backgroundColor = NSColor(cgColor: color.cgColor) ?? color
        }
        return (appearance, backgroundColor)
    }

    private static func pageBackgroundHex(appId: String?, dark: Bool) -> NSColor? {
        declaredPageColor(appId: appId, dark: dark).map { NSColor(cgColor: $0.cgColor) ?? $0 }
    }
    #endif

    /// What lies under what `shown` names (see `floorOf`), as the core answers now; `nil` once it
    /// is gone.
    static func floor(appId: String?, shown: String) -> PlatformColor? {
        NativeComponentColorStyle.parseColor(askFloor(appId ?? "", shown))
    }

    /// A test answers in the core's place.
    static var askFloor: (String, String) -> String = { floorOf($0, $1).toString() }

    #if !LINGXIA_NO_WEBVIEW
    /// The floor of the lxapp page in `webView`; `nil` for a browser's.
    static func pageFloor(_ webView: WKWebView) -> PlatformColor? {
        webView.pageWebTag.flatMap { floor(appId: webView.appId, shown: $0) }
    }
    #endif

    /// The page floor: `canvas` of the theme the lxapp renders with. Chrome that sits over the
    /// page (a load placeholder, an overflow panel, the ground behind a transition) paints it.
    /// `nil` without an lxapp and without a host theme.
    static func declaredPageColor(appId: String?, dark: Bool) -> PlatformColor? {
        NativeComponentColorStyle.parseColor(themeRole(appId ?? "", "canvas", dark).toString())
    }

    /// A role of the theme the lxapp renders with; `nil` before the runtime is up.
    static func declaredRoleColor(appId: String?, role: String, dark: Bool) -> PlatformColor? {
        NativeComponentColorStyle.parseColor(themeRole(appId ?? "", role, dark).toString())
    }

    /// The pull-to-refresh spinner: the theme's `accent`.
    static func declaredRefreshIndicatorColor(appId: String?, dark: Bool) -> PlatformColor? {
        NativeComponentColorStyle.parseColor(themeRole(appId ?? "", "accent", dark).toString())
    }

    /// Whether the lxapp is presenting dark, falling back to the system.
    static func resolvedDarkAppearance(appId: String?) -> Bool {
        if let appId, let resolved = LxAppAppearanceRegistry.resolvedDark(appId: appId) {
            return resolved
        }
        #if os(macOS)
        return NSApp?.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        #else
        return UITraitCollection.current.userInterfaceStyle == .dark
        #endif
    }

    /// The plate behind a tab bar overflow panel when the bar is transparent.
    ///
    /// The panel floats over the page, so the page's colour is what makes it
    /// read as part of the same surface. Only when the host declares nothing
    /// does a system colour make sense.
    static func overflowPanelColor(appId: String?) -> PlatformColor {
        let dark = resolvedDarkAppearance(appId: appId)
        if let declared = declaredPageColor(appId: appId, dark: dark) {
            return declared
        }
        #if os(macOS)
        return NSColor.windowBackgroundColor
        #else
        return UIColor.secondarySystemBackground
        #endif
    }

    /// Enable WebView debugging globally
    static func enableDebugging() {
        debuggingEnabled = true
    }
}

#if os(iOS)
typealias PlatformView = UIView
#else
typealias PlatformView = NSView
#endif
