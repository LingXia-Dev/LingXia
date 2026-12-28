import Foundation
import CLingXiaRustAPI
import CLingXiaSwiftAPI

/// What a surface shows.
enum LxAppSurfaceContent {
    /// One of the lxapp's own page instances, at the route it is on.
    case page(instanceId: String, path: String)
    /// An external document.
    case url(String)

    private static let kindPage: Int32 = 0
    private static let kindUrl: Int32 = 1

    /// Decodes the runtime's request, where `webtag` names the page instance
    /// of page content. Nil when it names no live page.
    @MainActor
    init?(kind: Int32, appId: String, webtag: String, url: String) {
        switch kind {
        case Self.kindPage:
            guard let page = WebViewManager.page(appId: appId, webtag: webtag) else { return nil }
            self = .page(instanceId: page.pageInstanceId, path: page.path)
        case Self.kindUrl:
            self = .url(url)
        default:
            return nil
        }
    }

    /// Route or URL, as log context.
    var logPath: String {
        switch self {
        case .page(_, let path): return path
        case .url(let url): return LXLog.loggableURL(url)
        }
    }
}

#if os(macOS)
import AppKit
import WebKit

@MainActor
enum LxAppSurface {
    /// View a controller-hosted host (the Runner's phone simulator) renders the
    /// lxapp into. It anchors surfaces to the device host when there is no desktop
    /// shell. Weak — owned by the host view tree.
    static weak var hostAnchorView: NSView?
    private static let kindWindow: Int32 = 0
    private static let kindPopup: Int32 = 1
    /// Mirrors `lingxia_platform::traits::ui::WindowChrome`.
    static let chromeSystem: Int32 = 0
    static let chromeFull: Int32 = 1
    /// Height of the native drag strip `chrome: 'full'` keeps above the page,
    /// matching the standard macOS title bar so the traffic lights land where
    /// the user expects them.
    static let fullChromeDragStripHeight: CGFloat = 28
    // Arbitrated role (mirrors lingxia_platform SurfaceRole): only an aside docks.
    private static let roleMain: Int32 = 0
    private static let roleAside: Int32 = 1
    private static let roleFloat: Int32 = 2
    private static let positionBottom: Int32 = 1
    private nonisolated static let positionLeft: Int32 = 2
    /// A float comes in without a frame of its page after this long, and turns a spinner.
    private static let pageWait: TimeInterval = 1
    private static let transientCornerRadius: CGFloat = 12
    private static var entries: [String: Entry] = [:]
    private static var runnerUserAgentOverride: String?
    private static let runnerWebSurfaces = NSHashTable<WKWebView>.weakObjects()

    static func configureRunnerUserAgentOverride(_ userAgent: String?, reloadExisting: Bool) {
        runnerUserAgentOverride = userAgent
        for webView in runnerWebSurfaces.allObjects {
            webView.customUserAgent = userAgent
            if reloadExisting {
                webView.reload()
            }
        }
    }

    private static func prepareRunnerWebSurface(_ webView: WKWebView) {
        webView.customUserAgent = runnerUserAgentOverride
        runnerWebSurfaces.add(webView)
    }

    private final class Entry {
        let id: String
        let appId: String
        let pageInstanceId: String
        let hostView: LxAppHostView?
        var webView: WKWebView?
        let navigationDelegate: WKNavigationDelegate?
        let browserTabId: String?
        let window: NSWindow?
        weak var parentWindow: NSWindow?
        let delegate: WindowDelegate
        /// Set when the surface is an edge-aside docked in-window via the shell's
        /// workspace panels (Adaptive Surface Layout split pane) rather than a
        /// standalone window. `nil` for window/float surfaces.
        let dockedPosition: PanelPosition?
        /// The container view handed to the shell's panel dock; held so close()
        /// can detach it from the panel slot.
        let dockedContainer: NSView?
        /// Set for float popups (popups above the layout). A float is created +
        /// registered hidden here; the reconciler is the single authority for
        /// its visibility, showing/dismissing it from `plan.floats`.
        let isFloat: Bool
        /// Set for a phone-simulator full-screen surface (the runner's iPhone
        /// shape): an aside/window drilled in over the device screen, mirroring
        /// the real iOS phone. The reconciler dismisses it when the core drops it.
        let isFullScreen: Bool
        /// Set when the docked aside hosts a browser (a `{ url } with placement: 'aside'`
        /// surface). Owns the browser tab + chrome; close() tears it down so the
        /// underlying Rust browser tab is destroyed with the aside.
        let dockedBrowser: DockedBrowser?
        /// A child of the Runner phone's side panel, which shows and hides it.
        let inAside: Bool
        let ephemeralWebData: Bool
        let urlCallback: Bool
        /// A float's sizing request, kept so it can be laid out again over a new host frame.
        var floatLayout: FloatLayout?
        /// In the layout, whether its lxapp is on screen or it waits for it.
        var isPlanned = false
        var isShown = false
        var hasComeUp = false
        /// Its page has been told that nobody sees it.
        var isAsleep = false
        /// It took the keyboard along when its lxapp left the screen.
        var hadKeyboard = false
        /// A float's card has not come in: beside its window until its page draws.
        var awaitsPage = false
        /// The host view a float is laid out against, and the observers that follow it.
        weak var floatAnchor: NSView?
        weak var floatAnchorWindow: NSWindow?
        var floatAnchorObservers: [NSObjectProtocol] = []

        init(
            id: String,
            appId: String,
            pageInstanceId: String,
            hostView: LxAppHostView?,
            webView: WKWebView?,
            navigationDelegate: WKNavigationDelegate?,
            window: NSWindow?,
            parentWindow: NSWindow?,
            delegate: WindowDelegate,
            dockedPosition: PanelPosition? = nil,
            dockedContainer: NSView? = nil,
            isFloat: Bool = false,
            isFullScreen: Bool = false,
            dockedBrowser: DockedBrowser? = nil,
            browserTabId: String? = nil,
            inAside: Bool = false,
            ephemeralWebData: Bool = false,
            urlCallback: Bool = false,
            floatLayout: FloatLayout? = nil
        ) {
            self.id = id
            self.appId = appId
            self.pageInstanceId = pageInstanceId
            self.hostView = hostView
            self.webView = webView
            self.navigationDelegate = navigationDelegate
            self.browserTabId = browserTabId
            self.window = window
            self.parentWindow = parentWindow
            self.delegate = delegate
            self.dockedPosition = dockedPosition
            self.dockedContainer = dockedContainer
            self.isFloat = isFloat
            self.isFullScreen = isFullScreen
            self.dockedBrowser = dockedBrowser
            self.inAside = inAside
            self.ephemeralWebData = ephemeralWebData
            self.urlCallback = urlCallback
            self.floatLayout = floatLayout
        }
    }

    private struct FloatLayout {
        let role: Int32
        let width: Double
        let height: Double
        let widthRatio: Double
        let heightRatio: Double
        let position: Int32
        /// Over the shell's whole window, its sidebar and title bar included, and so is what
        /// opens above it.
        let coversWindow: Bool
        let isModal: Bool
        /// From the layout, which comes before the float shows.
        var minSize = NSSize.zero
        var defaultSize: NSSize?
        weak var card: FloatCard?

        /// A cover is there at once, with nothing of its host to come in over.
        @MainActor var comesIn: Bool {
            LxAppActiveHost.activeShell != nil
                && !(coversWindow && position != LxAppSurface.positionLeft)
        }
    }

    private struct SurfaceContext {
        let frame: NSRect
        let anchorView: NSView?
        let parentWindow: NSWindow?
        /// The frame is all of `parentWindow`, title bar included.
        var isWholeWindow = false
    }

    private final class WindowDelegate: NSObject, NSWindowDelegate {
        let id: String
        let appId: String

        init(id: String, appId: String) {
            self.id = id
            self.appId = appId
        }

        func windowShouldClose(_ sender: NSWindow) -> Bool {
            _ = LxAppSurface.close(id: id, appId: appId, reason: "user")
            return false
        }
    }

    private final class BackdropView: NSView {
        let id: String
        let appId: String
        let dismissOnClick: Bool
        let capturesClicks: Bool

        init(id: String, appId: String, dismissOnClick: Bool, modal: Bool) {
            self.id = id
            self.appId = appId
            self.dismissOnClick = dismissOnClick
            self.capturesClicks = dismissOnClick || modal
            super.init(frame: .zero)
            wantsLayer = true
            layer?.backgroundColor = modal
                ? NSColor.black.withAlphaComponent(0.45).cgColor
                : NSColor.clear.cgColor
        }

        required init?(coder: NSCoder) {
            nil
        }

        override func hitTest(_ point: NSPoint) -> NSView? {
            capturesClicks ? super.hitTest(point) : nil
        }

        override func mouseDown(with event: NSEvent) {
            guard dismissOnClick else { return }
            _ = LxAppSurface.close(id: id, appId: appId, reason: "user")
        }
    }

    private final class SurfaceContentView: NSView {
        var passesBackgroundClicks = false

        override func hitTest(_ point: NSPoint) -> NSView? {
            let hit = super.hitTest(point)
            return passesBackgroundClicks && hit === self ? nil : hit
        }
    }

    /// Back button for a phone full-screen surface; closes the surface (the
    /// drill-in "return to the page beneath" affordance).
    private final class SurfaceActionButton: NSButton {
        let id: String
        let appId: String

        init(id: String, appId: String) {
            self.id = id
            self.appId = appId
            super.init(frame: .zero)
            title = ""
            isBordered = false
            focusRingType = .none
            target = self
            action = #selector(closeSurface)
        }

        required init?(coder: NSCoder) { nil }

        override func draw(_ dirtyRect: NSRect) {
            NSColor.black.withAlphaComponent(0.45).setFill()
            NSBezierPath(ovalIn: bounds).fill()

            let mark = NSBezierPath()
            mark.move(to: NSPoint(x: 10, y: 10))
            mark.line(to: NSPoint(x: 22, y: 22))
            mark.move(to: NSPoint(x: 22, y: 10))
            mark.line(to: NSPoint(x: 10, y: 22))
            mark.lineWidth = 2
            mark.lineCapStyle = .round
            NSColor.white.setStroke()
            mark.stroke()
        }

        @objc private func closeSurface() {
            _ = LxAppSurface.close(id: id, appId: appId, reason: "user")
        }
    }

    static func present(
        id: String,
        appId: String,
        sessionId: UInt64,
        content: LxAppSurfaceContent,
        kind: Int32,
        width: Double,
        height: Double,
        widthRatio: Double,
        heightRatio: Double,
        position: Int32,
        role: Int32,
        closeButton: Bool,
        dismissOnOutside: Bool,
        modal: Bool,
        ephemeralWebData: Bool,
        urlCallback: Bool,
        browserTabId: String = "",
        chrome: Int32 = chromeSystem
    ) -> Bool {
        if let existing = entries[id] {
            if existing.dockedPosition != nil {
                // A docked aside's visibility is owned by the layout plan
                // reconciler; present only re-asserts that content exists.
            } else if existing.isFloat {
                // A float's visibility is owned by the layout plan reconciler;
                // present only re-asserts that content exists.
            } else if let window = existing.window {
                LxAppMacAppUIRuntime.dismissIndependentPanelsForSurfaceWindow()
                orderSurface(window, parent: window.parent)
            }
            return true
        }

        // Runner iPhone shape: a URL aside joins the side panel over the device screen, as
        // on a real iPhone.
        if LxAppActiveHost.activeShell == nil,
           role == roleAside,
           case .url(let urlString) = content,
           let screen = phoneDeviceScreenView() {
            return presentInPhoneAside(
                id: id,
                appId: appId,
                sessionId: sessionId,
                urlString: urlString,
                screen: screen,
                ephemeralWebData: ephemeralWebData,
                urlCallback: urlCallback
            )
        }

        // Runner iPhone shape (controller host, no shell): a phone has no
        // side-by-side room, so a page aside/window drills in full-screen over the
        // device screen, mirroring a real iOS phone.
        if LxAppActiveHost.activeShell == nil,
           case .page(let pageInstanceId, let path) = content,
           kind == kindWindow || (kind == kindPopup && role == roleAside),
           let context = phoneDeviceScreenContext() {
            return presentPhoneFullScreen(
                id: id,
                appId: appId,
                sessionId: sessionId,
                pageInstanceId: pageInstanceId,
                path: path,
                context: context,
                closeButton: closeButton
            )
        }

        // Adaptive Surface Layout: only an arbitrated aside (overlay on a
        // dockable edge) renders as an in-window split pane via the shell's
        // workspace dock — the same mechanism the terminal uses. Floats (and any
        // other overlay) stay on the positioned popup path below.
        if kind == kindPopup,
           role == roleAside,
           let panelPosition = panelPosition(for: position),
           let shell = LxAppActiveHost.activeShell {
            return presentDockedAside(
                id: id,
                appId: appId,
                sessionId: sessionId,
                content: content,
                panelPosition: panelPosition,
                width: width,
                height: height,
                widthRatio: widthRatio,
                heightRatio: heightRatio,
                closeButton: closeButton,
                ephemeralWebData: ephemeralWebData,
                urlCallback: urlCallback,
                browserTabId: browserTabId,
                shell: shell
            )
        }

        if kind != kindWindow && kind != kindPopup {
            LXLog.error("unsupported surface kind=\(kind) id=\(id) app=\(appId)", category: "Surface", appId: appId)
            return false
        }
        var floatLayout: FloatLayout? = kind == kindPopup
            ? FloatLayout(
                role: role,
                width: width,
                height: height,
                widthRatio: widthRatio,
                heightRatio: heightRatio,
                position: position,
                coversWindow: chrome == chromeFull,
                isModal: modal
            )
            : nil
        let context: SurfaceContext
        let surfaceFrame: NSRect
        if let floatLayout {
            (context, surfaceFrame) = floatFrames(floatLayout, appId: appId, window: nil)
        } else {
            context = surfaceContext(kind: kind, appId: appId, overWindow: false)
            surfaceFrame = windowFrame(
                kind: kind,
                width: width,
                height: height,
                widthRatio: widthRatio,
                heightRatio: heightRatio,
                position: position,
                containerFrame: context.frame,
                minSize: NSSize(width: 240, height: 160),
                defaultSize: NSSize(width: 960, height: 720)
            )
        }
        let windowFrame = kind == kindPopup ? context.frame : surfaceFrame
        let window: NSWindow? = makeWindow(kind: kind, frame: windowFrame, chrome: chrome)
        let windowContent = SurfaceContentView(frame: NSRect(origin: .zero, size: windowFrame.size))
        windowContent.passesBackgroundClicks = kind == kindPopup && !modal && !dismissOnOutside
        let contentHost: NSView
        if kind == kindPopup {
            windowContent.wantsLayer = true
            windowContent.layer?.backgroundColor = NSColor.clear.cgColor
            let backdrop = BackdropView(
                id: id,
                appId: appId,
                dismissOnClick: dismissOnOutside,
                modal: modal)
            backdrop.frame = windowContent.bounds
            backdrop.autoresizingMask = [.width, .height]
            windowContent.addSubview(backdrop)

            let cardFrame = NSRect(
                x: surfaceFrame.minX - windowFrame.minX,
                y: surfaceFrame.minY - windowFrame.minY,
                width: surfaceFrame.width,
                height: surfaceFrame.height
            )
            let card = FloatCard(
                appId: appId, surfaceId: id, frame: cardFrame, cornerRadius: transientCornerRadius,
                strip: urlCallback ? DocumentStrip.height : 0)
            windowContent.addSubview(card)
            contentHost = card.content
            floatLayout?.card = card
            roundCorners(of: windowContent, card: card, in: context, cardFrame: surfaceFrame)
        } else {
            contentHost = windowContent
        }

        let delegate = WindowDelegate(id: id, appId: appId)
        window?.contentView = windowContent
        window?.delegate = delegate
        if let window, let floatLayout {
            if let popup = window as? PopupWindow {
                popup.isCover = floatLayout.coversWindow
                popup.isModal = modal
                // The system passes a press on clear pixels to the window beneath unless this is set.
                if modal || dismissOnOutside { popup.ignoresMouseEvents = false }
                popup.pressed = { _ = focusSurface(appId, id) }
                let closeForUser: () -> Void = { _ = close(id: id, appId: appId, reason: "user") }
                popup.dismiss = dismissOnOutside ? closeForUser : nil
                popup.closeDocument = urlCallback ? closeForUser : nil
            }
            place(window, over: context, floatLayout)
        }

        let pageInstanceId: String
        let hostView: LxAppHostView?
        let webView: WKWebView?
        let navigationDelegate: WKNavigationDelegate?
        var browserTabId: String?

        switch content {
        case .page(let instanceId, let path):
            browserTabId = nil
            pageInstanceId = instanceId

            let controller = LxAppActiveHost.activeController ?? LxAppController()
            let lxHostView = LxAppHostView(controller: controller)
            lxHostView.translatesAutoresizingMaskIntoConstraints = false
            lxHostView.wantsLayer = true
            lxHostView.layer?.backgroundColor = NSColor.clear.cgColor
            contentHost.addSubview(lxHostView)
            pinToEdges(lxHostView, in: contentHost)

            let session = LxAppSession(
                id: LxAppSessionID(rawValue: sessionId),
                appId: appId,
                path: path,
                presentation: .normal,
                userInfo: [
                    "pageInstanceId": .string(pageInstanceId),
                    "dynamicSurfaceId": .string(id),
                ]
            )

            hostView = lxHostView
            webView = nil
            navigationDelegate = nil

            let comesIn = floatLayout?.comesIn == true
            let card = floatLayout?.card
            Task { @MainActor in
                do {
                    try await lxHostView.mount(session, notifyVisibleOnMount: true)
                    let isWebPage = card != nil && lxHostView.webView != nil
                    if isWebPage { card?.showsPage = false }
                    if comesIn || isWebPage { lxHostView.whenPageDraws { pageDrew(id) } }
                    if let entry = entries[id], entry.isAsleep { tellPage(entry, asleep: true) }
                } catch {
                    LXLog.error(
                        "mount failed id=\(id) app=\(appId) path=\(path) error=\(String(describing: error))",
                        category: "Surface",
                        appId: appId,
                        path: path
                    )
                    _ = close(id: id, appId: appId, reason: "failed")
                }
            }

        case .url(let urlString):
            guard let url = URL(string: urlString), supportsWebSurfaceURL(url, urlCallback: urlCallback) else {
                LXLog.error("invalid web surface url id=\(id)", category: "Surface", appId: appId, path: urlCallback ? "(a sign-in)" : LXLog.loggableURL(urlString))
                return false
            }
            pageInstanceId = ""
            hostView = nil
            floatLayout?.card?.showsPage = false
            if let opened = openStandaloneBrowserTab(
                appId,
                sessionId,
                url.absoluteString,
                ephemeralWebData,
                id
            ) {
                let tabId = opened.toString().trimmingCharacters(in: .whitespacesAndNewlines)
                guard !tabId.isEmpty else { return false }
                browserTabId = tabId
                webView = nil
                navigationDelegate = nil
            } else {
                browserTabId = nil
                let wkWebView = InputReportingWebView(
                    frame: contentHost.bounds,
                    configuration: webSurfaceConfiguration(ephemeral: ephemeralWebData))
                let delegate = WebNavigationDelegate(surfaceId: id, initialURL: url)
                wkWebView.navigationDelegate = delegate
                if urlCallback { wkWebView.uiDelegate = delegate }
                prepareRunnerWebSurface(wkWebView)
                wkWebView.translatesAutoresizingMaskIntoConstraints = false
                contentHost.addSubview(wkWebView)
                pinToEdges(wkWebView, in: contentHost)
                loadWebSurfaceURL(url, in: wkWebView)
                webView = wkWebView
                navigationDelegate = delegate
                if kind == kindPopup {
                    DispatchQueue.main.async { whenWebPageDraws(id, wkWebView) }
                }
            }
        }

        if kind == kindWindow && chrome == chromeFull {
            WindowDragStrip(frame: .zero).install(on: contentHost)
        }

        if closeButton {
            // Keep host chrome outside the WebView/card subtree. WKWebView can
            // attach its own compositing layers after presentation; placing the
            // button in the window overlay prevents those layers from covering
            // part of the circle.
            let card = floatLayout?.card
            addCloseButton(
                to: windowContent, anchoredTo: card ?? contentHost, margin: card?.closeButtonMargin ?? 12,
                id: id, appId: appId)
        }

        // A popup (kind == kindPopup, non-aside) is a float: created + registered
        // hidden here, then shown/positioned/dismissed by the reconciler from
        // plan.floats — the single authority for float visibility. A bare window
        // (kind == kindWindow) is shown immediately, as before.
        let isFloat = kind == kindPopup
        entries[id] = Entry(
            id: id,
            appId: appId,
            pageInstanceId: pageInstanceId,
            hostView: hostView,
            webView: webView,
            navigationDelegate: navigationDelegate,
            window: window,
            parentWindow: context.parentWindow,
            delegate: delegate,
            isFloat: isFloat,
            browserTabId: browserTabId,
            floatLayout: floatLayout
        )
        if let floatLayout, let entry = entries[id] {
            entry.awaitsPage = floatLayout.comesIn
            follow(entry, anchor: context.anchorView)
        }

        if let tabId = browserTabId {
            attachManagedBrowserTab(id: id, tabId: tabId, to: contentHost, attempt: 0)
        }

        if isFloat {
            // Do NOT order the popup front directly. Visibility is owned by the
            // layout plan commit that follows this content registration.
            return true
        }

        LxAppMacAppUIRuntime.dismissIndependentPanelsForSurfaceWindow()
        if let window {
            let parent = kind == kindWindow ? nil : context.parentWindow
            orderSurface(window, parent: parent)
        }
        return true
    }

    static func addCloseButton(
        to overlay: NSView,
        anchoredTo content: NSView? = nil,
        margin: CGFloat = 12,
        id: String,
        appId: String
    ) {
        let anchor = content ?? overlay
        let button = SurfaceActionButton(id: id, appId: appId)
        button.translatesAutoresizingMaskIntoConstraints = false
        button.identifier = NSUserInterfaceItemIdentifier("LingXiaSurfaceCloseButton")
        // Never drawn: the name a screen reader says.
        button.followLanguage { $0.title = L10n.string("lx_common_close") }
        overlay.addSubview(button, positioned: .above, relativeTo: nil)
        NSLayoutConstraint.activate([
            button.trailingAnchor.constraint(equalTo: anchor.trailingAnchor, constant: -margin),
            button.topAnchor.constraint(equalTo: anchor.topAnchor, constant: margin),
            button.widthAnchor.constraint(equalToConstant: DocumentStrip.button),
            button.heightAnchor.constraint(equalToConstant: DocumentStrip.button),
        ])
    }

    /// Drill a page aside/window in full-screen over the runner's phone-simulator
    /// device screen, mirroring how a real iOS phone presents it. The surface is a
    /// borderless child window pinned to the whole device frame, clipped to the
    /// device's rounded corners, with a back affordance so the user can return.
    /// Shown eagerly (like iOS); the reconciler is the sole authority for dismiss.
    /// URL asides degrade to the in-app browser upstream, so this is page-only.
    private static func presentPhoneFullScreen(
        id: String,
        appId: String,
        sessionId: UInt64,
        pageInstanceId: String,
        path: String,
        context: SurfaceContext,
        closeButton: Bool
    ) -> Bool {

        let window = makeWindow(kind: kindPopup, frame: context.frame, chrome: chromeSystem)
        let windowContent = NSView(frame: NSRect(origin: .zero, size: context.frame.size))
        windowContent.wantsLayer = true
        let ground = WebViewManager.floor(appId: appId, shown: pageInstanceId)
        windowContent.layer?.backgroundColor = (ground ?? .windowBackgroundColor).cgColor
        if let radius = phoneDeviceScreenView()?.layer?.cornerRadius {
            windowContent.layer?.cornerRadius = radius
            windowContent.layer?.masksToBounds = true
        }

        let controller = LxAppActiveHost.activeController ?? LxAppController()
        let lxHostView = LxAppHostView(controller: controller)
        lxHostView.translatesAutoresizingMaskIntoConstraints = false
        lxHostView.wantsLayer = true
        lxHostView.layer?.backgroundColor = NSColor.clear.cgColor
        windowContent.addSubview(lxHostView)
        pinToEdges(lxHostView, in: windowContent)

        let session = LxAppSession(
            id: LxAppSessionID(rawValue: sessionId),
            appId: appId,
            path: path,
            presentation: .normal,
            userInfo: [
                "pageInstanceId": .string(pageInstanceId),
                "dynamicSurfaceId": .string(id),
            ]
        )
        Task { @MainActor in
            do {
                try await lxHostView.mount(session, notifyVisibleOnMount: true)
            } catch {
                LXLog.error(
                    "fullscreen mount failed id=\(id) app=\(appId) path=\(path) error=\(String(describing: error))",
                    category: "Surface", appId: appId, path: path
                )
                _ = close(id: id, appId: appId, reason: "failed")
            }
        }

        addBackAffordance(to: windowContent, id: id, appId: appId)
        if closeButton {
            addCloseButton(to: windowContent, id: id, appId: appId)
        }

        let delegate = WindowDelegate(id: id, appId: appId)
        window.contentView = windowContent
        window.delegate = delegate
        entries[id] = Entry(
            id: id,
            appId: appId,
            pageInstanceId: pageInstanceId,
            hostView: lxHostView,
            webView: nil,
            navigationDelegate: nil,
            window: window,
            parentWindow: context.parentWindow,
            delegate: delegate,
            isFullScreen: true
        )
        orderSurface(window, parent: context.parentWindow)
        return true
    }

    private static func presentInPhoneAside(
        id: String,
        appId: String,
        sessionId: UInt64,
        urlString: String,
        screen: NSView,
        ephemeralWebData: Bool,
        urlCallback: Bool
    ) -> Bool {
        guard let url = URL(string: urlString), supportsWebSurfaceURL(url, urlCallback: urlCallback) else {
            LXLog.error("invalid web surface url id=\(id)", category: "Surface", appId: appId, path: urlCallback ? "(a sign-in)" : LXLog.loggableURL(urlString))
            return false
        }
        let container = NSView()
        container.wantsLayer = true
        container.layer?.backgroundColor = NSColor.windowBackgroundColor.cgColor
        let delegate = WindowDelegate(id: id, appId: appId)
        if let opened = openStandaloneBrowserTab(appId, sessionId, url.absoluteString, ephemeralWebData, id) {
            let tabId = opened.toString().trimmingCharacters(in: .whitespacesAndNewlines)
            guard !tabId.isEmpty else { return false }
            entries[id] = Entry(
                id: id,
                appId: appId,
                pageInstanceId: "",
                hostView: nil,
                webView: nil,
                navigationDelegate: nil,
                window: nil,
                parentWindow: nil,
                delegate: delegate,
                browserTabId: tabId,
                inAside: true,
                ephemeralWebData: ephemeralWebData,
                urlCallback: urlCallback
            )
            attachManagedBrowserTab(id: id, tabId: tabId, to: container, attempt: 0)
        } else {
            let webView = InputReportingWebView(
                frame: container.bounds,
                configuration: webSurfaceConfiguration(ephemeral: ephemeralWebData))
            let navigation = WebNavigationDelegate(surfaceId: id, initialURL: url)
            webView.navigationDelegate = navigation
            if urlCallback { webView.uiDelegate = navigation }
            prepareRunnerWebSurface(webView)
            webView.translatesAutoresizingMaskIntoConstraints = false
            container.addSubview(webView)
            pinToEdges(webView, in: container)
            loadWebSurfaceURL(url, in: webView)
            entries[id] = Entry(
                id: id,
                appId: appId,
                pageInstanceId: "",
                hostView: nil,
                webView: webView,
                navigationDelegate: navigation,
                window: nil,
                parentWindow: nil,
                delegate: delegate,
                inAside: true
            )
        }
        adoptInPhoneAside(id: id, appId: appId, container: container, url: url, screen: screen)
        return true
    }

    private static func phoneAsideContainer() -> NSView {
        let container = NSView()
        container.wantsLayer = true
        container.layer?.backgroundColor = NSColor.windowBackgroundColor.cgColor
        return container
    }

    private static func adoptInPhoneAside(id: String, appId: String, container: NSView, url: URL?, screen: NSView) {
        let host = url?.host.map { $0.hasPrefix("www.") ? String($0.dropFirst(4)) : $0 }
        LxAppPhoneAsideRegion.shared.adopt(
            id: id,
            appId: appId,
            view: container,
            on: screen,
            isURL: true,
            title: {
                if let title = entries[id]?.webView?.title, !title.isEmpty, !title.hasPrefix("http") {
                    return title
                }
                return host ?? id
            },
            close: { reason in _ = close(id: id, appId: appId, reason: reason) }
        )
    }

    /// Where the Runner shows its lxapp: the desktop shell, or the phone frame.
    enum AsideHost {
        case shell
        case phone
    }

    /// Moves every live URL aside into `host` as it is: the same browser tab and webview, so
    /// the page keeps its scroll, input and history, and nothing is closed or presented again.
    /// The core's graph does not change; its plans place the children in their new host.
    /// Into the shell: call once it is active and before the lxapp opens there, so the open's
    /// plan finds the panel registered. Into the phone: the region shows its last plan on adopt.
    static func moveAsides(to host: AsideHost, shell: LxAppShell) {
        switch host {
        case .phone: moveAsidesToPhone(from: shell, attempt: 0)
        case .shell: moveAsidesToShell(shell)
        }
    }

    private static func moveAsidesToPhone(from shell: LxAppShell, attempt: Int) {
        guard let browser = shell.browserCoordinator.activeDockedBrowser,
              !browser.tabSurfaceIds.isEmpty else { return }
        // The phone's screen is found through its page, which attaches after the frame opens.
        guard let screen = phoneDeviceScreenView(), screen.window != nil else {
            guard attempt < 40 else {
                LXLog.error("phone screen never came up; asides stay in the shell", category: "Surface")
                return
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { [weak shell] in
                guard let shell, LxAppActiveHost.activeShell == nil else { return }
                moveAsidesToPhone(from: shell, attempt: attempt + 1)
            }
            return
        }
        let anchor = entries.values.first { $0.dockedBrowser === browser && $0.dockedContainer != nil }
        for id in browser.tabSurfaceIds {
            guard let entry = entries[id], let tab = browser.handOverTab(surfaceId: id) else { continue }
            let container = phoneAsideContainer()
            entries[id] = Entry(
                id: id,
                appId: entry.appId,
                pageInstanceId: "",
                hostView: nil,
                webView: nil,
                navigationDelegate: nil,
                window: nil,
                parentWindow: nil,
                delegate: entry.delegate,
                browserTabId: tab.browserTabId,
                inAside: true,
                ephemeralWebData: tab.ephemeralWebData,
                urlCallback: tab.urlCallback
            )
            attachManagedBrowserTab(id: id, tabId: tab.browserTabId, to: container, attempt: 0)
            adoptInPhoneAside(id: id, appId: entry.appId, container: container, url: URL(string: tab.url), screen: screen)
        }
        guard browser.tabSurfaceIds.isEmpty else { return }
        browser.tearDown()
        shell.browserCoordinator.clearDockedBrowser()
        if let anchor {
            shell.hidePanel(id: anchor.id)
            anchor.dockedContainer?.removeFromSuperview()
        }
    }

    private static func moveAsidesToShell(_ shell: LxAppShell) {
        let order = LxAppPhoneAsideRegion.shared.slot?.children ?? []
        let moving = entries.values
            .filter { $0.inAside && $0.browserTabId != nil }
            .sorted { (order.firstIndex(of: $0.id) ?? .max) < (order.firstIndex(of: $1.id) ?? .max) }
        for entry in moving {
            guard let tabId = entry.browserTabId else { continue }
            let url = entry.webView?.url?.absoluteString ?? ""
            LxAppPhoneAsideRegion.shared.release(id: entry.id)
            entry.webView?.removeFromSuperview()
            _ = dockBrowserAside(
                id: entry.id,
                appId: entry.appId,
                url: url,
                adoptedBrowserTabId: tabId,
                ephemeralWebData: entry.ephemeralWebData,
                urlCallback: entry.urlCallback,
                panelPosition: .right,
                defaultSize: 360,
                closeButton: false,
                shell: shell
            )
        }
    }

    /// A drill-in back chevron pinned top-left, the phone affordance to dismiss a
    /// full-screen surface and return to the page beneath it.
    private static func addBackAffordance(to content: NSView, id: String, appId: String) {
        let button = SurfaceActionButton(id: id, appId: appId)
        button.translatesAutoresizingMaskIntoConstraints = false
        button.bezelStyle = .circular
        button.isBordered = false
        button.wantsLayer = true
        button.layer?.backgroundColor = NSColor.black.withAlphaComponent(0.35).cgColor
        button.layer?.cornerRadius = 14
        button.followLanguage {
            $0.image = NSImage(systemSymbolName: "chevron.left", accessibilityDescription: L10n.string("lx_common_back"))
        }
        button.contentTintColor = .white
        button.imageScaling = .scaleProportionallyDown
        content.addSubview(button)
        NSLayoutConstraint.activate([
            button.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 12),
            button.topAnchor.constraint(equalTo: content.topAnchor, constant: 12),
            button.widthAnchor.constraint(equalToConstant: 28),
            button.heightAnchor.constraint(equalToConstant: 28),
        ])
    }

    /// Phone full-screen surfaces currently on-screen. The reconciler reads this
    /// to dismiss any the core dropped, mirroring the iOS full-screen contract.
    static func presentedFullScreenIds() -> Set<String> {
        Set(
            entries.values
                .filter { $0.isFullScreen && ($0.window?.isVisible ?? false) }
                .map { $0.id }
        )
    }

    @discardableResult
    static func dismissFullScreen(id: String) -> Bool {
        guard let entry = entries[id], entry.isFullScreen else { return false }
        return close(id: id, appId: entry.appId, reason: "programmatic")
    }

    /// Render an edge-aside as an in-window split pane docked into the shell's
    /// workspace. The aside's content (page host or web view) is mounted into a
    /// plain container that the shell pins inside a panel slot; the main content
    /// card shrinks to make room, producing a real split rather than a floating
    /// window.
    private static func presentDockedAside(
        id: String,
        appId: String,
        sessionId: UInt64,
        content: LxAppSurfaceContent,
        panelPosition: PanelPosition,
        width: Double,
        height: Double,
        widthRatio: Double,
        heightRatio: Double,
        closeButton: Bool,
        ephemeralWebData: Bool,
        urlCallback: Bool,
        browserTabId: String,
        shell: LxAppShell
    ) -> Bool {
        let defaultSize = dockDefaultSize(
            position: panelPosition,
            width: width,
            height: height,
            widthRatio: widthRatio,
            heightRatio: heightRatio
        )
        let pageInstanceId: String
        let path: String
        switch content {
        case .page(let instanceId, let pagePath):
            pageInstanceId = instanceId
            path = pagePath
        case .url(let urlString):
            guard let url = URL(string: urlString), supportsWebSurfaceURL(url, urlCallback: urlCallback) else {
                LXLog.error("invalid web aside url id=\(id)", category: "Surface", appId: appId, path: urlCallback ? "(a sign-in)" : LXLog.loggableURL(urlString))
                return false
            }
            return dockBrowserAside(
                id: id,
                appId: appId,
                url: url.absoluteString,
                adoptedBrowserTabId: browserTabId.isEmpty ? nil : browserTabId,
                ephemeralWebData: ephemeralWebData,
                urlCallback: urlCallback,
                panelPosition: panelPosition,
                defaultSize: defaultSize,
                closeButton: closeButton,
                shell: shell
            )
        }

        let container = NSView()
        container.wantsLayer = true
        container.layer?.backgroundColor = NSColor.clear.cgColor
        let controller = LxAppActiveHost.activeController ?? LxAppController()
        let lxHostView = LxAppHostView(controller: controller)
        lxHostView.translatesAutoresizingMaskIntoConstraints = false
        lxHostView.wantsLayer = true
        lxHostView.layer?.backgroundColor = NSColor.clear.cgColor
        container.addSubview(lxHostView)
        pinToEdges(lxHostView, in: container)

        let session = LxAppSession(
            id: LxAppSessionID(rawValue: sessionId),
            appId: appId,
            path: path,
            presentation: .normal,
            userInfo: [
                "pageInstanceId": .string(pageInstanceId),
                "dynamicSurfaceId": .string(id),
            ]
        )
        Task { @MainActor in
            do {
                try await lxHostView.mount(session, notifyVisibleOnMount: true)
            } catch {
                LXLog.error(
                    "aside mount failed id=\(id) app=\(appId) path=\(path) error=\(String(describing: error))",
                    category: "Surface", appId: appId, path: path
                )
                _ = close(id: id, appId: appId, reason: "failed")
            }
        }

        if closeButton {
            addCloseButton(to: container, id: id, appId: appId)
        }
        entries[id] = Entry(
            id: id,
            appId: appId,
            pageInstanceId: pageInstanceId,
            hostView: lxHostView,
            webView: nil,
            navigationDelegate: nil,
            window: nil,
            parentWindow: nil,
            delegate: WindowDelegate(id: id, appId: appId),
            dockedPosition: panelPosition,
            dockedContainer: container
        )
        // Only CREATE + REGISTER the aside content here (hidden). The Rust graph
        // commit that follows `present_surface` pushes the layout plan; the
        // reconciler is the sole authority for the aside's edge + visibility.
        shell.registerPanelWithNativeContent(
            id: id,
            position: panelPosition,
            contentView: container,
            defaultSize: defaultSize
        )
        return true
    }

    /// Every web-aside node is a tab in the single per-window browser panel. The FIRST node
    /// anchors the panel (docks its container + registers the shell slot); later nodes just add
    /// a tab (ordinary surfaces dedupe by URL), no second dock. `adoptedBrowserTabId` is a live
    /// tab moved in as it is.
    private static func dockBrowserAside(
        id: String,
        appId: String,
        url: String,
        adoptedBrowserTabId: String?,
        ephemeralWebData: Bool,
        urlCallback: Bool,
        panelPosition: PanelPosition,
        defaultSize: CGFloat,
        closeButton: Bool,
        shell: LxAppShell
    ) -> Bool {
        // onCloseTab(sid) closes that one tab/node; onCloseAside closes the anchor, which
        // cascades to every tab.
        let onCloseTab: (String) -> Void = { sid in
            _ = LxAppSurface.close(id: sid, appId: appId, reason: "user")
        }
        let onCloseAside: () -> Void = {
            // Close every tab node, non-anchor first; the last close tears the panel down.
            let ids = LxAppActiveHost.activeShell?.browserCoordinator
                .activeDockedBrowser?.tabSurfaceIds ?? [id]
            for sid in ids.reversed() {
                _ = LxAppSurface.close(id: sid, appId: appId, reason: "user")
            }
        }
        guard let opened = shell.browserCoordinator.openDockedAsideTab(
            surfaceId: id,
            url: url,
            adoptedBrowserTabId: adoptedBrowserTabId,
            ephemeralWebData: ephemeralWebData,
            urlCallback: urlCallback,
            onCloseTab: onCloseTab,
            onCloseAside: onCloseAside
        ) else {
            LXLog.error("failed to open docked aside tab id=\(id)", category: "Surface", appId: appId, path: urlCallback ? "(a sign-in)" : LXLog.loggableURL(url))
            return false
        }
        guard opened.isNew else {
            // Added as a tab to the existing panel: this node owns no dock of its own, so
            // close() removes just this tab.
            entries[id] = Entry(
                id: id,
                appId: appId,
                pageInstanceId: "",
                hostView: nil,
                webView: nil,
                navigationDelegate: nil,
                window: nil,
                parentWindow: nil,
                delegate: WindowDelegate(id: id, appId: appId),
                dockedBrowser: opened.browser
            )
            return true
        }
        let container = NSView()
        container.wantsLayer = true
        container.layer?.backgroundColor = NSColor.clear.cgColor
        container.addSubview(opened.browser.containerView)
        opened.browser.containerView.translatesAutoresizingMaskIntoConstraints = false
        pinToEdges(opened.browser.containerView, in: container)
        if closeButton {
            addCloseButton(to: container, id: id, appId: appId)
        }
        entries[id] = Entry(
            id: id,
            appId: appId,
            pageInstanceId: "",
            hostView: nil,
            webView: nil,
            navigationDelegate: nil,
            window: nil,
            parentWindow: nil,
            delegate: WindowDelegate(id: id, appId: appId),
            dockedPosition: panelPosition,
            dockedContainer: container,
            dockedBrowser: opened.browser
        )
        // Create + register only (hidden); the layout plan places and shows it.
        shell.registerPanelWithNativeContent(
            id: id,
            position: panelPosition,
            contentView: container,
            defaultSize: defaultSize
        )
        return true
    }

    /// Map a `SurfacePosition` integer to a dockable workspace edge. Center (0)
    /// is a float and has no dock slot — returns nil so the caller treats it as
    /// a popup.
    private static func panelPosition(for position: Int32) -> PanelPosition? {
        switch position {
        case 1: return .bottom
        case 2: return .left
        case 3: return .right
        case 4: return .top
        default: return nil
        }
    }

    private static func dockDefaultSize(
        position: PanelPosition,
        width: Double,
        height: Double,
        widthRatio: Double,
        heightRatio: Double
    ) -> CGFloat {
        switch position {
        case .left, .right:
            return finitePositive(width)
                ?? ratioSize(widthRatio, base: NSScreen.main?.visibleFrame.width ?? 1280)
                ?? 360
        case .bottom, .top:
            return finitePositive(height)
                ?? ratioSize(heightRatio, base: NSScreen.main?.visibleFrame.height ?? 800)
                ?? 320
        }
    }

    private static func attachManagedBrowserTab(
        id: String,
        tabId: String,
        to container: NSView,
        attempt: Int
    ) {
        guard let entry = entries[id], entry.browserTabId == tabId else { return }
        if let webView = WebViewManager.browserTabWebView(tabId: tabId) {
            WebViewManager.configureWebViewTransparency(webView, transparent: false)
            WebViewManager.attachWebViewToContainer(webView, container: container)
            if let close = container.subviews.first(where: {
                $0.identifier?.rawValue == "LingXiaSurfaceCloseButton"
            }) {
                container.addSubview(close, positioned: .above, relativeTo: nil)
            }
            entry.webView = webView
            if entry.isFloat { whenWebPageDraws(id, webView) }
            return
        }
        guard attempt < 40 else {
            _ = close(id: id, appId: entry.appId, reason: "failed")
            return
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) {
            attachManagedBrowserTab(id: id, tabId: tabId, to: container, attempt: attempt + 1)
        }
    }

    /// A URL aside's tab can be closed by the browser itself (its chrome,
    /// `lxdev browser close`, the owner's handle). The surface that showed it
    /// closes with the tab, so the layout does not keep an aside with nothing
    /// in it. Called whenever the core's tab set changes. Mirrors the Windows
    /// `close_windows_url_surface_for_browser_tab`.
    static func closeSurfacesWhoseBrowserTabIsGone() {
        // `browserTabIdsJson` is the shell strip's listing and leaves aside
        // and standalone tabs out; ask the core per tab instead.
        let tabExists: (String) -> Bool = { browserTabExists($0) }
        var closing: [(id: String, appId: String, reason: String)] = []
        var seenBrowsers: [ObjectIdentifier] = []
        for (id, entry) in entries {
            // A standalone URL surface (window, float) holds its tab itself.
            if let tabId = entry.browserTabId, !tabExists(tabId) {
                // A tab that went before its web view came could not be made.
                closing.append((id, entry.appId, entry.webView == nil ? "failed" : "user"))
            }
            // A docked aside's tabs belong to its DockedBrowser; ask it once.
            if let browser = entry.dockedBrowser, !seenBrowsers.contains(ObjectIdentifier(browser)) {
                seenBrowsers.append(ObjectIdentifier(browser))
                browser.updateBackForward()
                for surfaceId in browser.surfaceIdsWhoseBrowserTabIsGone(tabExists: tabExists) {
                    if let owner = entries[surfaceId] {
                        closing.append((surfaceId, owner.appId, "user"))
                    }
                }
            }
        }
        for (id, appId, reason) in closing where entries[id] != nil {
            _ = close(id: id, appId: appId, reason: reason)
        }
    }

    /// Move a URL aside's tab into the main browser without reloading it: the
    /// docked panel lets go of the tab, its surface closes, and the main
    /// browser presents the same tab and webview.
    static func promoteBrowserAsideTab(surfaceId: String) -> Bool {
        guard let entry = entries[surfaceId],
              entry.dockedBrowser != nil,
              let shell = LxAppActiveHost.activeShell,
              let tabId = entry.dockedBrowser?.releaseTab(surfaceId: surfaceId) else { return false }
        // The aside and the main share the tab's surface id: the aside leaves the
        // graph before the promotion lists the main, or its close would take the main.
        _ = close(id: surfaceId, appId: entry.appId, reason: "user")
        guard promoteDockedBrowserTab(tabId) else {
            _ = browserTabClose(tabId)
            return false
        }
        shell.browserCoordinator.presentInternalBrowserTab(id: tabId)
        return true
    }

    /// Whether `surfaceId` is a browser tab of the side panel.
    static func isBrowserAside(surfaceId: String) -> Bool {
        entries[surfaceId]?.dockedBrowser != nil
    }

    /// Close one side-panel browser tab from the slot strip.
    static func closeAsideTab(surfaceId: String) -> Bool {
        guard let entry = entries[surfaceId] else { return false }
        return close(id: surfaceId, appId: entry.appId, reason: "user")
    }

    static func close(id: String, appId: String, reason: String) -> Bool {
        guard let entry = entries.removeValue(forKey: id) else {
            _ = onSurfaceClosed(appId, id, closeReason(reason))
            return true
        }
        guard entry.appId == appId else {
            entries[id] = entry
            return false
        }

        entry.hostView?.unmount(reason: closeReason(reason))
        entry.floatAnchorObservers.forEach(NotificationCenter.default.removeObserver)
        if entry.inAside {
            LxAppPhoneAsideRegion.shared.release(id: id)
        }
        if let tabId = entry.browserTabId {
            entry.webView?.removeFromSuperview()
            _ = browserTabClose(tabId)
        } else {
            entry.webView?.stopLoading()
            entry.webView?.navigationDelegate = nil
            (entry.navigationDelegate as? WebNavigationDelegate)?.dismissDialogs()
        }
        // Multi-tab browser aside: a tab close removes just that tab. When the
        // closed node is the anchor (dockedContainer set) and other tabs
        // survive, the panel re-anchors to a survivor node; the LAST tab
        // closing tears the panel down.
        var reanchored = false
        if let browser = entry.dockedBrowser {
            if entry.dockedContainer != nil {
                _ = browser.removeTab(surfaceId: id)
                if let survivorId = browser.anchorSurfaceId, let survivor = entries[survivorId] {
                    entries[survivorId] = Entry(
                        id: survivorId,
                        appId: survivor.appId,
                        pageInstanceId: survivor.pageInstanceId,
                        hostView: nil,
                        webView: nil,
                        navigationDelegate: nil,
                        window: nil,
                        parentWindow: nil,
                        delegate: survivor.delegate,
                        dockedPosition: entry.dockedPosition,
                        dockedContainer: entry.dockedContainer,
                        dockedBrowser: browser
                    )
                    if let container = entry.dockedContainer,
                       let position = entry.dockedPosition,
                       let shell = LxAppActiveHost.activeShell {
                        shell.hidePanel(id: id)
                        shell.registerPanelWithNativeContent(
                            id: survivorId,
                            position: position,
                            contentView: container
                        )
                    }
                    reanchored = true
                } else {
                    browser.tearDown()
                    LxAppActiveHost.activeShell?.browserCoordinator.clearDockedBrowser()
                }
            } else if browser.removeTab(surfaceId: id) {
                // Last tab closed through a non-anchor node (anchor entry
                // missing): tear the panel down so no empty dock slot stays.
                browser.tearDown()
                LxAppActiveHost.activeShell?.browserCoordinator.clearDockedBrowser()
                if let (anchorId, anchor) = entries.first(where: {
                    $0.value.dockedBrowser === browser && $0.value.dockedContainer != nil
                }) {
                    entries.removeValue(forKey: anchorId)
                    LxAppActiveHost.activeShell?.hidePanel(id: anchorId)
                    anchor.dockedContainer?.removeFromSuperview()
                    _ = onSurfaceClosed(anchor.appId, anchorId, closeReason(reason))
                }
            }
        }
        if entry.dockedPosition != nil && !reanchored {
            // In-window aside: hide the panel slot and detach its content.
            LxAppActiveHost.activeShell?.hidePanel(id: id)
            entry.dockedContainer?.removeFromSuperview()
        }
        entry.window?.delegate = nil
        if let window = entry.window {
            entry.parentWindow?.removeChildWindow(window)
            window.contentView = nil
            GpuOverlays.closed(window)
            window.orderOut(nil)
            // A float that waited for its lxapp was nowhere the user looks.
            if entry.isShown || !entry.isFloat { touchNext(after: entry) }
        }
        // What opened above a cover goes back to its lxapp's region.
        if entry.floatLayout?.coversWindow == true { relayoutFloats() }
        _ = onSurfaceClosed(appId, id, closeReason(reason))
        return true
    }

    static func show(id: String, appId: String) -> Bool {
        guard let entry = entries[id], entry.appId == appId else {
            LXLog.error("show: surface not found id=\(id) app=\(appId)", category: "Surface", appId: appId)
            return false
        }
        // A side panel child shows with its slot, a float with the layout.
        if entry.inAside || entry.isFloat { return true }
        if entry.dockedPosition != nil {
            LxAppActiveHost.activeShell?.showPanel(id: id)
            if let webView = entry.hostView?.webView {
                MacNativeBridge.notifyPageActive(for: webView)
            }
            if !entry.pageInstanceId.isEmpty {
                _ = notifyPageInstanceVisible(entry.pageInstanceId)
            }
            return true
        }
        guard let window = entry.window else {
            LXLog.error("show: surface has no window id=\(id) app=\(appId)", category: "Surface", appId: appId)
            return false
        }
        LxAppMacAppUIRuntime.dismissIndependentPanelsForSurfaceWindow()
        // Defense in depth — JS-side already short-circuits on no-op.
        if window.isVisible { return true }
        orderSurface(window, parent: entry.parentWindow)
        tellPage(entry, asleep: false)
        return true
    }

    static func hide(id: String, appId: String) -> Bool {
        guard let entry = entries[id], entry.appId == appId else {
            LXLog.error("hide: surface not found id=\(id) app=\(appId)", category: "Surface", appId: appId)
            return false
        }
        if entry.inAside { return true }
        if entry.dockedPosition != nil {
            LxAppActiveHost.activeShell?.hidePanel(id: id)
            if let webView = entry.hostView?.webView {
                MacNativeBridge.notifyPageInactive(for: webView)
            }
            if !entry.pageInstanceId.isEmpty {
                _ = notifyPageInstanceHidden(entry.pageInstanceId, "hidden")
            }
            return true
        }
        guard let window = entry.window else {
            LXLog.error("hide: surface has no window id=\(id) app=\(appId)", category: "Surface", appId: appId)
            return false
        }
        // Its opener hides it, and the layout lists it no more: hidden is not closed.
        entry.isPlanned = false
        if !window.isVisible && !entry.isShown { return true }
        takeOffScreen(entry, window)
        return true
    }

    private static func takeOffScreen(_ entry: Entry, _ window: NSWindow) {
        entry.isShown = false
        // orderOut keeps the window's contentView/web view/page mount intact;
        // showing it again simply reorders it back to the front. We still
        // fire the page-side onHide lifecycle so JS can pause timers etc.
        entry.parentWindow?.removeChildWindow(window)
        window.orderOut(nil)
        touchNext(after: entry)
        tellPage(entry, asleep: true)
    }

    /// Pauses, or resumes, the page and any native overlay components on it. The
    /// NativeComponentManager records playback intent, so what was playing goes on.
    private static func tellPage(_ entry: Entry, asleep: Bool) {
        entry.isAsleep = asleep
        if let webView = entry.hostView?.webView {
            if asleep {
                MacNativeBridge.notifyPageInactive(for: webView)
            } else {
                MacNativeBridge.notifyPageActive(for: webView)
            }
        }
        guard !entry.pageInstanceId.isEmpty else { return }
        if asleep {
            _ = notifyPageInstanceHidden(entry.pageInstanceId, "hidden")
        } else {
            _ = notifyPageInstanceVisible(entry.pageInstanceId)
        }
    }

    /// The lxapp's front-most float left, else the host window, takes its next dialog or toast: no
    /// window becomes key by itself while the app is in the background.
    private static func touchNext(after entry: Entry) {
        let floats = entries.values.filter { $0.appId == entry.appId && $0.isFloat && $0.id != entry.id }
            .compactMap(\.window).filter(\.isVisible)
        let front = (NSWindow.windowNumbers(options: []) ?? []).lazy
            .compactMap { number in floats.first { $0.windowNumber == number.intValue } }.first
        if let next = front ?? entry.parentWindow { GpuOverlays.presents(next, touched: true) }
    }

    /// Bring a surface window forward, then put the dev mark above it.
    /// A float is an `NSPanel` with `isFloatingPanel`, which would paint over
    /// the host's normal-level chip. A child surface stays at the host's
    /// level, and the chip is ordered after this window.
    static func orderSurface(_ window: NSWindow, parent: NSWindow?, takesKeyboard: Bool = true) {
        defer { GpuOverlays.presents(window, touched: true) }
        if let parent {
            if let panel = window as? NSPanel {
                panel.isFloatingPanel = false
            }
            window.level = .normal
            if window.parent == nil {
                parent.addChildWindow(window, ordered: .above)
            }
        }
        // In front of the app's windows, it would lift its host over those of other programs.
        if !NSApp.isActive, let parent, parent.isVisible {
            if !window.isVisible { window.order(.above, relativeTo: parent.windowNumber) }
            if takesKeyboard { window.makeKey() }
        } else if takesKeyboard {
            window.makeKeyAndOrderFront(nil)
        } else {
            window.orderFront(nil)
        }
        DevServiceMarkWindow.noteChildWindow(of: parent ?? window)
    }

    /// The lxapp a window or float surface shows, for the feedback layer's placement.
    static func appId(of window: NSWindow) -> String? {
        entries.values.first { $0.window === window }?.appId
    }

    /// The floats the layout has listed, shown or waiting for their lxapp. One that is only
    /// registered yet is not among them, nor is one its opener hid.
    static func presentedFloatIds() -> Set<String> {
        Set(entries.values.filter { $0.isFloat && $0.isPlanned }.map(\.id))
    }

    static func sizeFloat(id: String, min: NSSize, default size: NSSize) {
        guard let entry = entries[id], entry.isFloat else { return }
        entry.isPlanned = true
        entry.floatLayout?.minSize = min
        entry.floatLayout?.defaultSize = size
    }

    /// Takes a float off the screen with its lxapp. Its page stays as it is, for the return.
    static func keepBackFloat(id: String) {
        guard let entry = entries[id], entry.isFloat, let window = entry.window else { return }
        guard entry.isShown else {
            if !entry.isAsleep { tellPage(entry, asleep: true) }
            return
        }
        entry.hadKeyboard = window.isKeyWindow
        takeOffScreen(entry, window)
    }

    /// The floats the layout shows, the lowest first.
    private static var layoutShows: [String] = []

    static func showFloats(_ ids: [String]) {
        layoutShows = ids
        for id in ids { _ = showFloat(id: id) }
        stackFloats(ids)
    }

    /// The user sees `host` again, and with it the floats that opened meanwhile.
    static func hostCameBack(_ host: LxAppWindow) {
        let over = layoutShows.filter { entries[$0]?.isPlanned == true && entries[$0]?.parentWindow === host }
        for id in over { _ = showFloat(id: id) }
        stackFloats(over)
    }

    /// Order a registered (hidden) float popup on-screen. Idempotent: a float
    /// already visible is left exactly as is (no flicker). Driven solely by the
    /// reconciler from `plan.floats`.
    private static func showFloat(id: String) -> Bool {
        guard let entry = entries[id], entry.isFloat, let window = entry.window else {
            return false
        }
        if window.isVisible { return true }
        // Over a window the user put away it would stand alone on the screen: it waits as one
        // whose lxapp is not in front, and `hostCameBack` shows it. A cover has to have drawn by then.
        if (entry.parentWindow as? LxAppWindow)?.isPutAway == true {
            if entry.floatLayout?.comesIn == true, !entry.isShown, !entry.isAsleep {
                tellPage(entry, asleep: true)
            }
            return true
        }
        let returns = entry.hasComeUp
        entry.isShown = true
        entry.hasComeUp = true
        // The host it was laid out over may have closed since (a device switch moves the
        // lxapp to another window), and adding it to that window would reopen it; or a cover
        // came or went.
        relayout(entry)
        // Before it shows, or its first moment is without the movement.
        if !returns, let layout = entry.floatLayout {
            if layout.comesIn {
                come(layout.card?.superview?.subviews.first { $0 is BackdropView }, "opacity", from: 0)
                if !entry.awaitsPage { enter(layout) }
            }
            let isWaiting = { (entry: Entry) in entry.awaitsPage || entry.floatLayout?.card?.showsPage == false }
            if isWaiting(entry) {
                DispatchQueue.main.asyncAfter(deadline: .now() + pageWait) {
                    guard let entry = entries[id], isWaiting(entry) else { return }
                    entry.floatLayout?.card?.spin()
                    comeIn(id)
                }
            }
        }
        // Back with its lxapp, it takes the keyboard only from the host, and where it had it.
        let key = NSApp.keyWindow
        let takesKeyboard = !returns
            || (entry.floatLayout?.isModal == true || entry.hadKeyboard) && (key == nil || key === entry.parentWindow)
        orderSurface(window, parent: entry.parentWindow, takesKeyboard: takesKeyboard)
        entry.hadKeyboard = false
        if entry.isAsleep { tellPage(entry, asleep: false) }
        return true
    }

    /// The layout has the order, the lowest first: one that came back takes its place in it.
    private static func stackFloats(_ ids: [String]) {
        let shown = ids.compactMap { entries[$0] }.filter(\.isShown)
        for host in Set(shown.compactMap { $0.parentWindow as? LxAppWindow }) {
            host.stack(shown.filter { $0.parentWindow === host }.compactMap(\.window))
        }
    }

    private static func pageDrew(_ id: String) {
        entries[id]?.floatLayout?.card?.pageDrew()
        comeIn(id)
    }

    /// The float's page has a frame, or has had its time.
    private static func comeIn(_ id: String) {
        guard let entry = entries[id], entry.awaitsPage else { return }
        entry.awaitsPage = false
        relayout(entry)
        if let layout = entry.floatLayout, entry.isShown { enter(layout) }
    }

    /// From the edge its card lies at, or out of nothing in the middle.
    private static func enter(_ layout: FloatLayout) {
        guard let card = layout.card, let region = card.superview else { return }
        // The close button lies beside the card, over whatever the page shows.
        let button = region.subviews.first { $0.identifier?.rawValue == "LingXiaSurfaceCloseButton" }
        for view in [card, button].compactMap({ $0 }) {
            view.wantsLayer = true
            switch FloatEntrance(position: layout.position, card: card.frame, region: region.bounds.size) {
            case .fade: come(view, "opacity", from: 0)
            case .sideways(let way): come(view, "transform.translation.x", from: way)
            case .upright(let way): come(view, "transform.translation.y", from: way)
            }
        }
    }

    /// Asked of the page itself: how far a load has come says nothing about a slow page whose
    /// upper part is there, and WebKit can hold a page back that has its layout.
    private static let webPageShows = """
        location.href !== "about:blank" && (document.readyState === "complete"
            || performance.getEntriesByType("paint").length > 0)
        """

    private static func whenWebPageDraws(_ id: String, _ webView: WKWebView) {
        webView.evaluateJavaScript(webPageShows) { shows, _ in
            guard entries[id]?.webView === webView else { return }
            if shows as? Bool == true { return pageDrew(id) }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { whenWebPageDraws(id, webView) }
        }
    }

    /// From `value` to where `view` is laid out; at once for who asked for less motion.
    private static func come(_ view: NSView?, _ keyPath: String, from value: CGFloat) {
        guard !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        let animation = CABasicAnimation(keyPath: keyPath)
        animation.fromValue = value
        animation.duration = 0.2
        animation.timingFunction = CAMediaTimingFunction(name: .easeOut)
        // It starts a moment after the view is in place, which would show there for a frame.
        animation.fillMode = .backwards
        view?.layer?.add(animation, forKey: "come")
    }

    /// The scheme of `appId` changed.
    static func schemeChanged(appId: String) {
        for entry in entries.values where entry.appId == appId {
            entry.floatLayout?.card?.updateGround()
        }
    }

    /// The theme or the contrast changed.
    static func updateGrounds() {
        for entry in entries.values { entry.floatLayout?.card?.updateGround() }
    }

    /// Lay every float out again over its lxapp's current host frame, in the host window
    /// that now shows that lxapp. The host calls this after a device, posture or
    /// orientation change, which resizes the host window or moves the lxapp to another, and
    /// the shell when its page card changes shape.
    static func relayoutFloats() {
        for entry in entries.values where entry.floatLayout != nil {
            relayout(entry)
        }
    }

    /// A float follows the host view it is laid out against: its own resizes, and its window's
    /// moves and resizes, which a device switch animates without touching the view's frame.
    private static func follow(_ entry: Entry, anchor: NSView?) {
        guard anchor !== entry.floatAnchor || anchor?.window !== entry.floatAnchorWindow else { return }
        entry.floatAnchorObservers.forEach(NotificationCenter.default.removeObserver)
        entry.floatAnchorObservers = []
        entry.floatAnchor = anchor
        entry.floatAnchorWindow = anchor?.window
        guard let anchor else { return }
        anchor.postsFrameChangedNotifications = true
        let id = entry.id
        let center = NotificationCenter.default
        let observe = { (name: Notification.Name, object: AnyObject?) in
            center.addObserver(forName: name, object: object, queue: .main) { _ in
                MainActor.assumeIsolated {
                    if let entry = entries[id] { relayout(entry) }
                }
            }
        }
        entry.floatAnchorObservers = [observe(NSView.frameDidChangeNotification, anchor)]
        if let window = anchor.window {
            entry.floatAnchorObservers += [
                observe(NSWindow.didResizeNotification, window),
                observe(NSWindow.didMoveNotification, window),
                observe(NSWindow.didChangeBackingPropertiesNotification, window),
            ]
        }
    }

    private static func relayout(_ entry: Entry) {
        guard let layout = entry.floatLayout, let window = entry.window else { return }
        let (context, surfaceFrame) = floatFrames(layout, appId: entry.appId, window: window)
        place(window, over: context, layout)
        if let popup = window as? PopupWindow {
            popup.region = LxAppActiveHost.activeShell == nil ? nil : context.anchorView
            (window.parent as? LxAppWindow)?.reachChanged()
        }
        var cardFrame = surfaceFrame.offsetBy(dx: -context.frame.minX, dy: -context.frame.minY)
        // Beside the window, not hidden: a hidden page draws nothing.
        if entry.awaitsPage { cardFrame.origin.x = -cardFrame.width - FloatCard.shadowReach }
        layout.card?.frame = cardFrame
        roundCorners(of: window.contentView, card: layout.card, in: context, cardFrame: surfaceFrame)
        follow(entry, anchor: context.anchorView)
        guard let parent = context.parentWindow, parent !== entry.parentWindow else { return }
        let visible = window.isVisible
        window.parent?.removeChildWindow(window)
        entry.parentWindow = parent
        if visible {
            orderSurface(window, parent: parent)
        }
    }

    /// The region a float is laid out against, and its card within it. A bottom sheet only
    /// gains reach, not size: it is measured against the page's own frame, then its lower
    /// edge drops onto the device screen so the card and its backdrop cover the tab bar.
    private static func floatFrames(
        _ layout: FloatLayout, appId: String, window: NSWindow?
    ) -> (SurfaceContext, NSRect) {
        let overWindow = layout.coversWindow || opensOverCover(window)
        let contentContext = surfaceContext(kind: kindPopup, appId: appId, overWindow: overWindow)
        let bottomBleed = bottomFloatContext(kind: kindPopup, role: layout.role, position: layout.position)
        var surfaceFrame = windowFrame(
            kind: kindPopup,
            width: layout.width,
            height: layout.height,
            widthRatio: layout.widthRatio,
            heightRatio: layout.heightRatio,
            position: layout.position,
            containerFrame: contentContext.frame,
            minSize: layout.minSize,
            defaultSize: layout.defaultSize ?? contentContext.frame.size
        )
        if let bottomBleed, bottomBleed.frame.minY < surfaceFrame.minY {
            surfaceFrame = NSRect(
                x: surfaceFrame.minX,
                y: bottomBleed.frame.minY,
                width: surfaceFrame.width,
                height: surfaceFrame.maxY - bottomBleed.frame.minY
            )
        }
        let context = bottomBleed ?? contentContext
        let scale = context.parentWindow?.backingScaleFactor ?? window?.backingScaleFactor
            ?? NSScreen.main?.backingScaleFactor ?? 1
        return (context, alignedFloat(surfaceFrame, in: context.frame, scale: scale))
    }

    static func alignedFloat(_ frame: NSRect, in region: NSRect, scale: CGFloat) -> NSRect {
        func pixel(_ value: CGFloat, from origin: CGFloat) -> CGFloat {
            origin + ((value - origin) * scale).rounded() / scale
        }
        let x = pixel(frame.minX, from: region.minX)
        let y = pixel(frame.minY, from: region.minY)
        return NSRect(x: x, y: y, width: pixel(frame.maxX, from: region.minX) - x,
                      height: pixel(frame.maxY, from: region.minY) - y)
    }

    /// Whether a float, not shown yet or `window`, lies above one that covers the whole window.
    private static func opensOverCover(_ window: NSWindow?) -> Bool {
        let covers = entries.values.filter { $0.floatLayout?.coversWindow == true }
            .compactMap(\.window).filter { $0 !== window && $0.parent != nil }
        guard let window, let shown = window.parent?.childWindows, let own = shown.firstIndex(of: window)
        else { return !covers.isEmpty }
        return covers.contains { shown[..<own].contains($0) }
    }

    /// Dismiss a float popup the core no longer lists in `plan.floats`. This is
    /// the existing popup teardown (close), which unmounts the page, detaches the
    /// child window, and fires the close observer so the modal-focus stack pops.
    @discardableResult
    static func dismissFloat(id: String) -> Bool {
        guard let entry = entries[id], entry.isFloat else { return false }
        return close(id: id, appId: entry.appId, reason: "programmatic")
    }

    private static func pinToEdges(_ child: NSView, in parent: NSView) {
        NSLayoutConstraint.activate([
            child.leadingAnchor.constraint(equalTo: parent.leadingAnchor),
            child.trailingAnchor.constraint(equalTo: parent.trailingAnchor),
            child.topAnchor.constraint(equalTo: parent.topAnchor),
            child.bottomAnchor.constraint(equalTo: parent.bottomAnchor),
        ])
    }

    private static func makeWindow(kind: Int32, frame: NSRect, chrome: Int32) -> NSWindow {
        var style: NSWindow.StyleMask
        switch kind {
        case kindWindow:
            style = [.titled, .closable, .miniaturizable, .resizable]
        default:
            style = [.borderless]
        }
        let wantsFullChrome = kind == kindWindow && chrome == chromeFull
        if wantsFullChrome {
            style.insert(.fullSizeContentView)
        }

        let window: NSWindow
        if kind == kindPopup {
            let popupWindow = PopupWindow(contentRect: frame, styleMask: style, backing: .buffered, defer: false)
            popupWindow.isFloatingPanel = true
            popupWindow.hidesOnDeactivate = false
            popupWindow.becomesKeyOnlyIfNeeded = false
            window = popupWindow
        } else {
            window = PlacedWindow(contentRect: frame, styleMask: style, backing: .buffered, defer: false)
        }
        window.title = ""
        window.isReleasedWhenClosed = false
        if kind == kindWindow {
            // `chrome: 'system'` keeps the standard title bar. Edge-to-edge was
            // tried once before and reverted, because the WebView covers the
            // content view and swallows the mouse events that would reach an
            // invisible titlebar — leaving no way to drag or resize. So
            // `chrome: 'full'` is only edge-to-edge in appearance: the runtime
            // keeps a real, transparent drag strip above the WebView and tells
            // the page how tall it is. Still deliberately NOT setting
            // `isMovableByWindowBackground` — that would steal text selection,
            // scroll, and drag-and-drop from the page.
            window.titlebarAppearsTransparent = wantsFullChrome
            window.titleVisibility = wantsFullChrome ? .hidden : .visible
            window.backgroundColor = .windowBackgroundColor
        } else if kind == kindPopup {
            window.backgroundColor = .clear
            window.isOpaque = false
            window.hasShadow = false
        } else {
            window.backgroundColor = .windowBackgroundColor
        }
        return window
    }

    /// Lays a float's window over its region, which may have become all of the host window or
    /// stopped being it.
    private static func place(_ window: NSWindow, over context: SurfaceContext, _ layout: FloatLayout) {
        (window as? PopupWindow)?.span(
            context.isWholeWindow ? context.parentWindow : nil,
            stripUnder: layout.coversWindow ? nil : layout.card,
            across: layout.coversWindow ? layout.card : nil)
        // After the style, which changes how AppKit reads the frame.
        window.setFrame(context.frame, display: window.isVisible)
    }

    /// Cuts a float's window to the rounded shape its region lies in: the shell's page card or
    /// aside panel, or the Runner phone's screen.
    private static func roundCorners(
        of content: NSView?,
        card: FloatCard?,
        in context: SurfaceContext,
        cardFrame: NSRect
    ) {
        let clip = roundedClip(from: context.anchorView)
        let clipFrame = clip.flatMap { view in
            view.window?.convertToScreen(view.convert(view.bounds, to: nil))
        }
        let corners = FloatCorners(region: context.frame, card: cardFrame, clip: clipFrame)
        content?.layer?.cornerRadius = clip?.layer?.cornerRadius ?? 0
        content?.layer?.maskedCorners = corners.window
        content?.layer?.masksToBounds = !corners.window.isEmpty
        card?.take(corners)
    }

    /// The nearest view at or above `view` that clips to rounded corners.
    private static func roundedClip(from view: NSView?) -> NSView? {
        var view = view
        while let current = view {
            if let layer = current.layer, layer.masksToBounds, layer.cornerRadius > 0 {
                return current
            }
            view = current.superview
        }
        return nil
    }

    /// Frame of the runner's whole device screen — the rounded screen container,
    /// the nearest masks-to-bounds rounded ancestor of the lxapp render view — so a
    /// phone full-screen surface covers the ENTIRE device frame (under the status /
    /// nav bars), not just the inset render view. Falls back to the render view.
    private static func phoneDeviceScreenContext() -> SurfaceContext? {
        contextFrame(for: phoneDeviceScreenView() ?? hostAnchorView)
    }

    /// The Runner phone's rounded screen, the nearest masked ancestor of the lxapp's view.
    private static func phoneDeviceScreenView() -> NSView? {
        roundedClip(from: hostAnchorView)
    }

    /// How far a bottom sheet may reach in the phone Runner: down to the device
    /// screen's lower edge, so the sheet and its modal backdrop cover the bottom
    /// tab bar. Card sizing still measures against the content frame.
    private static func bottomFloatContext(
        kind: Int32,
        role: Int32,
        position: Int32
    ) -> SurfaceContext? {
        guard LxAppActiveHost.activeShell == nil,
              kind == kindPopup,
              role == roleFloat,
              position == positionBottom,
              let content = contextFrame(for: hostAnchorView),
              let device = phoneDeviceScreenContext()
        else {
            return nil
        }

        let bottom = min(content.frame.minY, device.frame.minY)
        guard bottom < content.frame.maxY else { return content }
        return SurfaceContext(
            frame: NSRect(
                x: content.frame.minX,
                y: bottom,
                width: content.frame.width,
                height: content.frame.maxY - bottom
            ),
            anchorView: device.anchorView,
            parentWindow: content.parentWindow
        )
    }

    /// The frame a popup of `appId` is laid out against: the region that
    /// lxapp occupies (its aside panel when it is an aside, else the main
    /// content panel), so an aside's float stays over that aside. `overWindow` is the shell's
    /// whole window instead.
    private static func surfaceContext(kind: Int32, appId: String, overWindow: Bool) -> SurfaceContext {
        let screenFrame = NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1280, height: 800)
        guard kind != kindWindow else {
            return SurfaceContext(frame: screenFrame, anchorView: nil, parentWindow: nil)
        }

        if let shell = LxAppActiveHost.activeShell {
            if overWindow, let window = shell.window, let content = window.contentView {
                // A strip the host keeps above its content stays in view, window buttons and all.
                let strip = shell.topAccessoryHeight
                var frame = window.frame
                frame.size.height -= strip
                return SurfaceContext(
                    frame: frame, anchorView: content, parentWindow: window, isWholeWindow: strip == 0)
            }
            if let context = contextFrame(for: shell.presentationRegionView(for: appId)) {
                return context
            }
        }

        // Controller-hosted host (e.g. the Runner's phone simulator): bound floats
        // to the lxapp render view so they stay within the device frame.
        if let context = contextFrame(for: hostAnchorView) {
            return context
        }

        if let context = contextFrame(for: NSApp.keyWindow?.contentView ?? NSApp.mainWindow?.contentView) {
            return context
        }

        return SurfaceContext(frame: screenFrame, anchorView: nil, parentWindow: nil)
    }

    private static func contextFrame(for view: NSView?) -> SurfaceContext? {
        guard let view, let window = view.window else { return nil }
        // From the root: the view's own frame may be pending after the window resized.
        (window.contentView ?? view).layoutSubtreeIfNeeded()
        let rectInWindow = view.convert(view.bounds, to: nil)
        var frame = window.convertToScreen(rectInWindow)
        if let screenFrame = window.screen?.visibleFrame ?? NSScreen.main?.visibleFrame {
            let visible = frame.intersection(screenFrame)
            // A region dragged off the screen keeps its float; without a frame here it would
            // cover the whole screen.
            if !visible.isEmpty { frame = visible }
        }
        guard frame.width > 0, frame.height > 0 else { return nil }
        return SurfaceContext(frame: frame, anchorView: view, parentWindow: window)
    }

    private static func windowFrame(
        kind: Int32,
        width: Double,
        height: Double,
        widthRatio: Double,
        heightRatio: Double,
        position: Int32,
        containerFrame: NSRect,
        minSize: NSSize,
        defaultSize: NSSize
    ) -> NSRect {
        let resolvedWidth = finitePositive(width)
            ?? ratioSize(widthRatio, base: containerFrame.width)
            ?? defaultSize.width
        let resolvedHeight = finitePositive(height)
            ?? ratioSize(heightRatio, base: containerFrame.height)
            ?? defaultSize.height
        let size = NSSize(
            width: min(max(resolvedWidth, minSize.width), containerFrame.width),
            height: min(max(resolvedHeight, minSize.height), containerFrame.height)
        )

        let origin = kind == kindWindow
            ? NSPoint(x: containerFrame.midX - size.width / 2, y: containerFrame.midY - size.height / 2)
            : positionedOrigin(position: position, size: size, containerFrame: containerFrame)

        return NSRect(origin: origin, size: size)
    }

    private static func positionedOrigin(position: Int32, size: NSSize, containerFrame: NSRect) -> NSPoint {
        switch position {
        case 1:
            return NSPoint(x: containerFrame.midX - size.width / 2, y: containerFrame.minY)
        case 2:
            return NSPoint(x: containerFrame.minX, y: containerFrame.midY - size.height / 2)
        case 3:
            return NSPoint(x: containerFrame.maxX - size.width, y: containerFrame.midY - size.height / 2)
        case 4:
            return NSPoint(x: containerFrame.midX - size.width / 2, y: containerFrame.maxY - size.height)
        default:
            return NSPoint(x: containerFrame.midX - size.width / 2, y: containerFrame.midY - size.height / 2)
        }
    }

    private static func finitePositive(_ value: Double) -> CGFloat? {
        guard value.isFinite, value > 0 else { return nil }
        return CGFloat(value)
    }

    private static func ratioSize(_ value: Double, base: CGFloat) -> CGFloat? {
        guard value.isFinite, value > 0 else { return nil }
        return CGFloat(min(value, 1.0)) * base
    }

    private static func closeReason(_ reason: String) -> String {
        switch reason {
        case "user", "programmatic", "owner_closed", "app_closed", "reclaimed", "failed", "unknown":
            return reason
        default:
            return "unknown"
        }
    }
}

#elseif os(iOS)
import UIKit
import WebKit

@MainActor
enum LxAppSurface {
    private static let kindWindow: Int32 = 0
    private static let kindPopup: Int32 = 1
    // Arbitrated role (mirrors lingxia_platform SurfaceRole). On a phone there is
    // no docking: an aside has no side-by-side room, so the core promotes it to a
    // main (kind Window) and an aside that survives as such (kind Overlay) is
    // still shown full-screen — the same way the primary lxapp page is shown. A
    // float keeps the positioned-popup treatment.
    private static let roleMain: Int32 = 0
    private static let roleAside: Int32 = 1
    private static let roleFloat: Int32 = 2
    private static let transientCornerRadius: CGFloat = 12
    private static var entries: [String: Entry] = [:]

    private final class Entry {
        let id: String
        let appId: String
        let pageInstanceId: String
        /// True when the surface presents full-screen (an aside, or a main the
        /// core promoted from an aside) rather than a positioned float popup.
        /// The layout reconciler tracks the full-screen set to dismiss asides the
        /// core dropped from the plan.
        let isFullScreenSurface: Bool
        /// A float popup (role Float). Floats are lxapp-owned overlays, never
        /// layout-plan members, so the full-screen reconciler must skip them even
        /// when a float fills the screen (size 100%) and so reads as full-screen.
        let isFloat: Bool
        let hostView: LxAppHostView?
        var webView: WKWebView?
        let navigationDelegate: WKNavigationDelegate?
        let browserTabId: String?
        /// Nil for a side panel child, which the region shows and hides.
        let window: UIWindow?
        let inAside: Bool

        init(
            id: String,
            appId: String,
            pageInstanceId: String,
            isFullScreenSurface: Bool,
            isFloat: Bool,
            hostView: LxAppHostView?,
            webView: WKWebView?,
            navigationDelegate: WKNavigationDelegate?,
            browserTabId: String? = nil,
            window: UIWindow?,
            inAside: Bool = false
        ) {
            self.id = id
            self.appId = appId
            self.pageInstanceId = pageInstanceId
            self.isFullScreenSurface = isFullScreenSurface
            self.isFloat = isFloat
            self.hostView = hostView
            self.webView = webView
            self.navigationDelegate = navigationDelegate
            self.browserTabId = browserTabId
            self.window = window
            self.inAside = inAside
        }
    }

    private final class SurfaceWindow: UIWindow {
        var passesBackgroundTouches = false

        override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
            let hit = super.hitTest(point, with: event)
            return passesBackgroundTouches && hit === rootViewController?.view ? nil : hit
        }
    }

    final class PopupViewController: UIViewController, UIGestureRecognizerDelegate {
        let id: String
        let appId: String
        let contentView = UIView()
        private let shadow = CALayer()
        private let line = CALayer()
        /// Where the content goes: all of `contentView`, or what the strip leaves of it.
        let contentHost: UIView
        private let placement: FloatPlacement
        /// True when the surface fills the whole window. This can be an adaptive
        /// aside/main drill-in or an explicitly full-screen float.
        private let fillsScreen: Bool
        /// True for adaptive asides (including asides promoted to mains on
        /// compact width). These should feel like an iOS drill-in page, not an
        /// immersive popup.
        private let usesDrillInChrome: Bool
        private let closeButtonVisible: Bool
        private let dismissOnOutside: Bool
        private let modal: Bool
        /// The strip above a web document native code owns, which the close button lies in.
        private let hasStrip: Bool
        /// The lxapp page shown here; nil for a web document.
        private let page: LxAppHostView?

        init(
            id: String,
            appId: String,
            page: LxAppHostView?,
            placement: FloatPlacement,
            fillsScreen: Bool,
            usesDrillInChrome: Bool,
            closeButtonVisible: Bool,
            dismissOnOutside: Bool,
            modal: Bool,
            hasStrip: Bool
        ) {
            self.id = id
            self.appId = appId
            self.page = page
            self.placement = placement
            self.fillsScreen = fillsScreen
            self.usesDrillInChrome = usesDrillInChrome
            self.closeButtonVisible = closeButtonVisible
            self.dismissOnOutside = dismissOnOutside
            self.modal = modal
            self.hasStrip = hasStrip
            contentHost = hasStrip ? UIView() : contentView
            super.init(nibName: nil, bundle: nil)
            modalPresentationStyle = .overFullScreen
        }

        required init?(coder: NSCoder) {
            nil
        }

        // Adaptive asides are page-like drill-ins, so keep system chrome visible.
        // Only explicitly immersive full-screen floats hide/deflect system UI.
        override var prefersStatusBarHidden: Bool { fillsScreen && !usesDrillInChrome }
        override var prefersHomeIndicatorAutoHidden: Bool { fillsScreen && !usesDrillInChrome }
        override var preferredScreenEdgesDeferringSystemGestures: UIRectEdge {
            fillsScreen && !usesDrillInChrome ? .all : []
        }

        override func viewDidLoad() {
            super.viewDidLoad()
            view.backgroundColor = fillsScreen
                ? (usesDrillInChrome ? UIColor.systemBackground : UIColor.clear)
                : (modal ? UIColor.black.withAlphaComponent(0.45) : UIColor.clear)
            if dismissOnOutside || modal {
                let tap = UITapGestureRecognizer(target: self, action: #selector(closeFromBackdrop))
                tap.delegate = self
                view.addGestureRecognizer(tap)
            }

            // The edge swipe is Back: a page is asked first, wherever it floats.
            if fillsScreen || page != nil {
                let edge = UIScreenEdgePanGestureRecognizer(target: self, action: #selector(backFromEdgeSwipe(_:)))
                edge.edges = .left
                edge.delegate = self
                view.addGestureRecognizer(edge)
            }

            contentView.layer.cornerRadius = fillsScreen ? 0 : LxAppSurface.transientCornerRadius
            contentView.layer.masksToBounds = true
            shadow.shadowRadius = 16
            shadow.shadowOffset = CGSize(width: 0, height: 4)
            view.layer.addSublayer(shadow)
            placeContent()
            updateFloor()
            NotificationCenter.default.addObserver(
                self, selector: #selector(updateFloor), name: .tabBarStateChanged, object: nil)
            registerForTraitChanges([UITraitUserInterfaceStyle.self, HostRolesTrait.self]) {
                (controller: PopupViewController, _) in controller.updateFloor()
            }
            contentView.isUserInteractionEnabled = true
            view.addSubview(contentView)
            if hasStrip { layOutStrip() }

            if closeButtonVisible {
                let close = UIButton(type: .system)
                close.translatesAutoresizingMaskIntoConstraints = false
                close.setImage(UIImage(systemName: "xmark"), for: .normal)
                close.tintColor = .white
                close.backgroundColor = UIColor.black.withAlphaComponent(0.45)
                close.layer.cornerRadius = 16
                close.followLanguage { $0.accessibilityLabel = L10n.string("lx_common_close") }
                close.addTarget(self, action: #selector(closeFullScreen), for: .touchUpInside)
                view.addSubview(close)
                NSLayoutConstraint.activate([
                    close.trailingAnchor.constraint(
                        equalTo: contentView.trailingAnchor,
                        constant: hasStrip ? -DocumentStrip.buttonMargin : -12),
                    hasStrip
                        ? close.bottomAnchor.constraint(
                            equalTo: contentHost.topAnchor, constant: -DocumentStrip.buttonMargin)
                        : close.topAnchor.constraint(equalTo: contentView.topAnchor, constant: 12),
                    close.widthAnchor.constraint(equalToConstant: 32),
                    close.heightAnchor.constraint(equalToConstant: 32),
                ])
            }

            // Full-screen surfaces have no host chrome. Adaptive asides get a
            // page-like Back affordance; immersive floats have the edge swipe.
            if usesDrillInChrome {
                let action = UIButton(type: .system)
                action.translatesAutoresizingMaskIntoConstraints = false
                action.setImage(UIImage(systemName: "chevron.left"), for: .normal)
                action.tintColor = UIColor.label
                action.backgroundColor = UIColor.systemBackground.withAlphaComponent(0.86)
                action.layer.cornerRadius = 18
                action.layer.shadowColor = UIColor.black.cgColor
                action.layer.shadowOpacity = 0.12
                action.layer.shadowRadius = 8
                action.layer.shadowOffset = CGSize(width: 0, height: 2)
                action.followLanguage { $0.accessibilityLabel = L10n.string("lx_common_back") }
                action.addTarget(self, action: #selector(goBack), for: .touchUpInside)
                view.addSubview(action)
                NSLayoutConstraint.activate([
                    action.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 10),
                    action.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor, constant: 12),
                    action.widthAnchor.constraint(equalToConstant: 36),
                    action.heightAnchor.constraint(equalToConstant: 36),
                ])
            }
        }

        override func viewWillLayoutSubviews() {
            super.viewWillLayoutSubviews()
            placeContent()
        }

        /// The window follows a turn of the device and the size of its scene; the float follows the window.
        private func placeContent() {
            let frame = fillsScreen ? view.bounds : placement.frame(in: view.bounds)
            if contentView.frame != frame { contentView.frame = frame }
            let corners = FloatCorners(region: view.bounds, card: frame, clip: nil)
            contentView.layer.maskedCorners = corners.card
            corners.placeLine(line, on: contentView.layer, scale: traitCollection.displayScale)
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            shadow.frame = frame
            shadow.shadowOpacity = corners.room > 0 ? 0.18 : 0
            shadow.shadowPath = UIBezierPath(
                roundedRect: shadow.bounds, cornerRadius: contentView.layer.cornerRadius).cgPath
            CATransaction.commit()
        }

        /// The document starts below the strip, and the strip below the status bar and the notch.
        private func layOutStrip() {
            contentHost.translatesAutoresizingMaskIntoConstraints = false
            contentHost.backgroundColor = .systemBackground
            contentView.addSubview(contentHost)
            let atTheTop = contentHost.topAnchor.constraint(
                equalTo: contentView.topAnchor, constant: DocumentStrip.height)
            atTheTop.priority = .defaultHigh
            NSLayoutConstraint.activate([
                atTheTop,
                contentHost.topAnchor.constraint(
                    greaterThanOrEqualTo: contentView.topAnchor, constant: DocumentStrip.height),
                contentHost.topAnchor.constraint(
                    greaterThanOrEqualTo: view.safeAreaLayoutGuide.topAnchor, constant: DocumentStrip.height),
                contentHost.leadingAnchor.constraint(equalTo: contentView.leadingAnchor),
                contentHost.trailingAnchor.constraint(equalTo: contentView.trailingAnchor),
                contentHost.bottomAnchor.constraint(equalTo: contentView.bottomAnchor),
            ])
        }

        /// The card is the floor of what it holds, seen until that draws, and in the strip. A web
        /// address expects the browser's.
        @objc private func updateFloor() {
            line.borderColor = LxAppAppearanceRegistry.surfaceLine(appId: appId)
            guard page != nil || hasStrip else {
                contentView.backgroundColor = .systemBackground
                return
            }
            contentView.backgroundColor = WebViewManager.floor(appId: appId, shown: id)
                ?? LxAppAppearanceRegistry.overlayColors.surface
        }

        @objc private func closeFullScreen() {
            _ = LxAppSurface.close(id: id, appId: appId, reason: "user")
        }

        @objc private func closeFromBackdrop() {
            // Full-screen surfaces have no exposed backdrop — disable the
            // tap-to-close affordance so users don't accidentally dismiss by
            // tapping anywhere on the page.
            if fillsScreen || !dismissOnOutside { return }
            _ = LxAppSurface.close(id: id, appId: appId, reason: "user")
        }

        /// The page's open dialog takes it, then the page; the runtime closes what does not stay.
        @objc private func goBack() {
            guard let page else { return closeFullScreen() }
            if !page.closeRequest() {
                _ = onLxappEvent(appId, LxAppEvent.backPress, id)
            }
        }

        @objc private func backFromEdgeSwipe(_ gesture: UIScreenEdgePanGestureRecognizer) {
            guard gesture.state == .ended else { return }
            let translation = gesture.translation(in: view).x
            let velocity = gesture.velocity(in: view).x
            if translation > max(view.bounds.width * 0.2, 80) || velocity > 700 {
                goBack()
            }
        }

        func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            guard gestureRecognizer is UITapGestureRecognizer, let touchedView = touch.view else { return true }
            return !touchedView.isDescendant(of: contentView)
        }

        /// A web document's own scrolling would take the edge swipe; it waits until that has failed.
        func gestureRecognizer(
            _ gestureRecognizer: UIGestureRecognizer,
            shouldBeRequiredToFailBy other: UIGestureRecognizer
        ) -> Bool {
            gestureRecognizer is UIScreenEdgePanGestureRecognizer && other is UIPanGestureRecognizer
                && other.view?.isDescendant(of: contentView) == true
        }
    }

    static func present(
        id: String,
        appId: String,
        sessionId: UInt64,
        content: LxAppSurfaceContent,
        kind: Int32,
        width: Double,
        height: Double,
        widthRatio: Double,
        heightRatio: Double,
        position: Int32,
        role: Int32,
        closeButton: Bool,
        dismissOnOutside: Bool,
        modal: Bool,
        ephemeralWebData: Bool,
        urlCallback: Bool,
        browserTabId: String = "",
        chrome: Int32
    ) -> Bool {
        let logPath = urlCallback ? "(a sign-in)" : content.logPath
        // Mobile surfaces have no configurable desktop window decoration or
        // main-area browser tabs to take over.
        _ = chrome
        _ = browserTabId
        // A phone has no side-by-side room, so the core promotes an aside to a
        // main and presents it as a window (kind Window); an aside that survives
        // the arbitration (kind Overlay, role Aside) is likewise shown
        // full-screen — the same way the primary lxapp page is shown. A float
        // (kind Overlay, role Float) keeps the positioned-popup treatment below.
        guard kind == kindPopup || kind == kindWindow else {
            LXLog.error("unsupported mobile surface kind=\(kind) id=\(id) app=\(appId)", category: "Surface", appId: appId, path: logPath)
            return false
        }
        guard let windowScene = activeWindowScene() else {
            LXLog.error("no active window scene for surface id=\(id) app=\(appId)", category: "Surface", appId: appId, path: logPath)
            return false
        }

        if entries[id] != nil {
            entries[id]?.window?.makeKeyAndVisible()
            return true
        }

        // A URL aside becomes a child of the side panel, which docks or covers the main by
        // the window's size.
        if role == roleAside, case .url(let urlString) = content, let region = LxAppAsideRegion.current {
            return presentInAside(
                region: region,
                id: id,
                appId: appId,
                sessionId: sessionId,
                urlString: urlString,
                ephemeralWebData: ephemeralWebData,
                urlCallback: urlCallback
            )
        }

        // An aside (or an aside the core promoted to a main) covers the whole
        // screen, pushed over the primary page like any other full-screen
        // surface. A float popup keeps its requested size/position, and still
        // fills the screen when both ratios reach ~1.0 (matching Android).
        let usesDrillInChrome = kind == kindWindow || role == roleAside
        let isFullScreenSurface = kind == kindWindow
            || role == roleAside
            || (widthRatio.isFinite
                && heightRatio.isFinite
                && widthRatio >= 0.999
                && heightRatio >= 0.999)

        var hostView: LxAppHostView?
        if case .page = content {
            hostView = LxAppHostView(controller: LxAppActiveHost.activeController ?? LxAppController())
        }
        let controller = PopupViewController(
            id: id,
            appId: appId,
            page: hostView,
            placement: FloatPlacement(
                width: width,
                height: height,
                widthRatio: widthRatio,
                heightRatio: heightRatio,
                position: position,
                closesOnlyByPressBeside: dismissOnOutside && !closeButton
            ),
            fillsScreen: isFullScreenSurface,
            usesDrillInChrome: usesDrillInChrome,
            closeButtonVisible: closeButton,
            dismissOnOutside: dismissOnOutside,
            modal: modal,
            hasStrip: urlCallback
        )
        let window = SurfaceWindow(windowScene: windowScene)
        window.passesBackgroundTouches = !modal && !dismissOnOutside
        window.windowLevel = .alert + 1
        window.backgroundColor = .clear
        window.rootViewController = controller

        let pageInstanceId: String
        let webView: WKWebView?
        let navigationDelegate: WKNavigationDelegate?
        var browserTabId: String?

        switch content {
        case .page(let instanceId, let path):
            guard let lxHostView = hostView else { return false }
            browserTabId = nil
            pageInstanceId = instanceId

            lxHostView.translatesAutoresizingMaskIntoConstraints = false
            controller.contentView.addSubview(lxHostView)
            pinToEdges(lxHostView, in: controller.contentView)

            let session = LxAppSession(
                id: LxAppSessionID(rawValue: sessionId),
                appId: appId,
                path: path,
                presentation: .normal,
                userInfo: [
                    "pageInstanceId": .string(pageInstanceId),
                    "dynamicSurfaceId": .string(id),
                ]
            )
            webView = nil
            navigationDelegate = nil
            Task { @MainActor in
                do {
                    try await lxHostView.mount(session, notifyVisibleOnMount: true)
                } catch {
                    LXLog.error("mount failed id=\(id) app=\(appId) path=\(path) error=\(String(describing: error))", category: "Surface", appId: appId, path: path)
                    _ = close(id: id, appId: appId, reason: "failed")
                }
            }

        case .url(let urlString):
            pageInstanceId = ""
            guard let opened = makeURLContent(
                id: id,
                appId: appId,
                sessionId: sessionId,
                urlString: urlString,
                ephemeralWebData: ephemeralWebData,
                urlCallback: urlCallback,
                in: controller.contentHost
            ) else { return false }
            browserTabId = opened.browserTabId
            webView = opened.webView
            navigationDelegate = opened.delegate
        }

        entries[id] = Entry(
            id: id,
            appId: appId,
            pageInstanceId: pageInstanceId,
            isFullScreenSurface: isFullScreenSurface,
            isFloat: role == roleFloat,
            hostView: hostView,
            webView: webView,
            navigationDelegate: navigationDelegate,
            browserTabId: browserTabId,
            window: window
        )
        if let tabId = browserTabId {
            attachManagedBrowserTab(id: id, tabId: tabId, to: controller.contentHost, attempt: 0)
        }
        window.makeKeyAndVisible()
        return true
    }

    /// A URL surface's content in [container]: a managed browser tab when the host has one
    /// (attached once its webview exists), else a plain webview.
    private static func makeURLContent(
        id: String,
        appId: String,
        sessionId: UInt64,
        urlString: String,
        ephemeralWebData: Bool,
        urlCallback: Bool,
        in container: UIView
    ) -> (browserTabId: String?, webView: WKWebView?, delegate: WKNavigationDelegate?)? {
        guard let url = URL(string: urlString), supportsWebSurfaceURL(url, urlCallback: urlCallback) else {
            LXLog.error("invalid web surface url id=\(id)", category: "Surface", appId: appId, path: urlCallback ? "(a sign-in)" : LXLog.loggableURL(urlString))
            return nil
        }
        if let opened = openStandaloneBrowserTab(
            appId,
            sessionId,
            url.absoluteString,
            ephemeralWebData,
            id
        ) {
            let tabId = opened.toString().trimmingCharacters(in: .whitespacesAndNewlines)
            guard !tabId.isEmpty else { return nil }
            // The ground is in the tab's looks, not the system's, or a dark one opens on white.
            let dark = LxAppAppearanceRegistry.resolvedDark(appId: getBuiltinBrowserAppId().toString())
                ?? LxAppAppearanceRegistry.hostIsDark()
            container.overrideUserInterfaceStyle = dark ? .dark : .light
            return (tabId, nil, nil)
        }
        let wkWebView = InputReportingWebView(
            frame: container.bounds,
            configuration: webSurfaceConfiguration(ephemeral: ephemeralWebData))
        let delegate = WebNavigationDelegate(surfaceId: id, initialURL: url)
        wkWebView.navigationDelegate = delegate
        if urlCallback { wkWebView.uiDelegate = delegate }
        wkWebView.translatesAutoresizingMaskIntoConstraints = false
        wkWebView.scrollView.contentInsetAdjustmentBehavior = .never
        wkWebView.isOpaque = false
        wkWebView.backgroundColor = .clear
        wkWebView.scrollView.backgroundColor = .clear
        if #available(iOS 15.0, *) {
            wkWebView.underPageBackgroundColor = .clear
        }
        container.addSubview(wkWebView)
        pinToEdges(wkWebView, in: container)
        layOnWhiteOncePainted(wkWebView)
        loadWebSurfaceURL(url, in: wkWebView)
        return (nil, wkWebView, delegate)
    }

    /// The card's ground shows until the first document has painted, so that a dark one does not
    /// flash. From then on what a document leaves unpainted is white, or WebKit's dark canvas where
    /// it declares `color-scheme: dark`: both only in an opaque view.
    private static func layOnWhiteOncePainted(_ webView: WKWebView) {
        webView.whenDocumentHasPainted {
            WebViewManager.configureWebViewTransparency($0, transparent: false)
        }
    }

    private static func presentInAside(
        region: LxAppAsideRegion,
        id: String,
        appId: String,
        sessionId: UInt64,
        urlString: String,
        ephemeralWebData: Bool,
        urlCallback: Bool
    ) -> Bool {
        let container = UIView()
        container.backgroundColor = .systemBackground
        guard let opened = makeURLContent(
            id: id,
            appId: appId,
            sessionId: sessionId,
            urlString: urlString,
            ephemeralWebData: ephemeralWebData,
            urlCallback: urlCallback,
            in: container
        ) else { return false }
        entries[id] = Entry(
            id: id,
            appId: appId,
            pageInstanceId: "",
            isFullScreenSurface: false,
            isFloat: false,
            hostView: nil,
            webView: opened.webView,
            navigationDelegate: opened.delegate,
            browserTabId: opened.browserTabId,
            window: nil,
            inAside: true
        )
        if let tabId = opened.browserTabId {
            attachManagedBrowserTab(id: id, tabId: tabId, to: container, attempt: 0)
        }
        let host = URL(string: urlString)?.host.map {
            $0.hasPrefix("www.") ? String($0.dropFirst(4)) : $0
        }
        region.adopt(
            id: id,
            view: container,
            isURL: true,
            title: {
                if let title = entries[id]?.webView?.title, !title.isEmpty, !title.hasPrefix("http") {
                    return title
                }
                return host ?? id
            },
            close: { reason in _ = close(id: id, appId: appId, reason: reason) }
        )
        return true
    }

    /// Surfaces presented full-screen (asides, and asides the core promoted to a
    /// main) that are currently on-screen. The layout reconciler reads this to
    /// dismiss any full-screen surface the core dropped from the plan — mirroring
    /// the macOS reconciler's desired-set vs presented-set contract.
    static func presentedFullScreenIds() -> Set<String> {
        Set(
            entries.values
                .filter { $0.isFullScreenSurface && !$0.isFloat && $0.window?.isHidden == false }
                .map { $0.id }
        )
    }

    @discardableResult
    static func dismissFullScreen(id: String) -> Bool {
        guard let entry = entries[id], entry.isFullScreenSurface else { return false }
        return close(id: id, appId: entry.appId, reason: "programmatic")
    }

    private static func attachManagedBrowserTab(
        id: String,
        tabId: String,
        to container: UIView,
        attempt: Int
    ) {
        guard let entry = entries[id], entry.browserTabId == tabId else { return }
        if let webView = WebViewManager.browserTabWebView(tabId: tabId) {
            // Preserve the pre-managed URL-surface presentation: the document
            // extends through the sheet safe area without an opaque WebKit band.
            webView.scrollView.contentInsetAdjustmentBehavior = .never
            WebViewManager.configureWebViewTransparency(webView, transparent: true)
            if #available(iOS 15.0, *) {
                webView.underPageBackgroundColor = .clear
            }
            layOnWhiteOncePainted(webView)
            WebViewManager.attachWebViewToContainer(webView, container: container)
            entry.webView = webView
            return
        }
        guard attempt < 40 else {
            _ = close(id: id, appId: entry.appId, reason: "failed")
            return
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) {
            attachManagedBrowserTab(id: id, tabId: tabId, to: container, attempt: attempt + 1)
        }
    }

    static func close(id: String, appId: String, reason: String) -> Bool {
        guard let entry = entries.removeValue(forKey: id) else {
            _ = onSurfaceClosed(appId, id, closeReason(reason))
            return true
        }
        guard entry.appId == appId else {
            entries[id] = entry
            return false
        }
        entry.hostView?.unmount(reason: closeReason(reason))
        if let tabId = entry.browserTabId {
            entry.webView?.removeFromSuperview()
            _ = browserTabClose(tabId)
        } else {
            entry.webView?.stopLoading()
            entry.webView?.navigationDelegate = nil
            (entry.navigationDelegate as? WebNavigationDelegate)?.dismissDialogs()
        }
        if entry.inAside {
            entry.webView?.removeFromSuperview()
            LxAppAsideRegion.current?.release(id: id)
        }
        entry.window?.rootViewController = nil
        entry.window?.isHidden = true
        _ = onSurfaceClosed(appId, id, closeReason(reason))
        return true
    }

    static func show(id: String, appId: String) -> Bool {
        guard let entry = entries[id], entry.appId == appId else {
            LXLog.error("show: surface not found id=\(id) app=\(appId)", category: "Surface", appId: appId)
            return false
        }
        // Defense in depth — the Rust JS-side closure already short-circuits
        // on no-op show/hide so this is currently unreachable from JS callers,
        // but guard here so future SDK-internal callers don't double-fire the
        // page lifecycle.
        // A side panel child shows with its slot.
        guard let window = entry.window else { return true }
        if !window.isHidden { return true }
        window.isHidden = false
        window.makeKeyAndVisible()
        // Wake any native overlay components on this page (video player,
        // media swiper, ...) — their views were hidden and playback paused
        // when hide() ran; this routes the active lifecycle so they re-show
        // and components that were playing auto-resume.
        if let webView = entry.hostView?.webView {
            NativeBridge.notifyPageActive(for: webView)
        }
        // Fire the page-side onShow lifecycle so JS observes the visibility
        // transition. Skipped for URL surfaces (no page instance).
        if !entry.pageInstanceId.isEmpty {
            _ = notifyPageInstanceVisible(entry.pageInstanceId)
        }
        return true
    }

    static func hide(id: String, appId: String) -> Bool {
        guard let entry = entries[id], entry.appId == appId else {
            LXLog.error("hide: surface not found id=\(id) app=\(appId)", category: "Surface", appId: appId)
            return false
        }
        guard let window = entry.window else { return true }
        if window.isHidden { return true }
        // isHidden=true keeps the rootViewController/page mount alive so a
        // subsequent show() restores the same state instead of remounting.
        // We still fire onHide so JS can pause timers / save state, and route
        // an inactive page lifecycle to NativeBridge so video / swiper / etc.
        // overlay components pause and hide their views.
        window.isHidden = true
        if let webView = entry.hostView?.webView {
            NativeBridge.notifyPageInactive(for: webView)
        }
        if !entry.pageInstanceId.isEmpty {
            _ = notifyPageInstanceHidden(entry.pageInstanceId, "hidden")
        }
        return true
    }

    private static func activeWindowScene() -> UIWindowScene? {
        UIApplication.shared.connectedScenes
            .compactMap { $0 as? UIWindowScene }
            .first { $0.activationState == .foregroundActive }
            ?? UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
    }

    private static func pinToEdges(_ child: UIView, in parent: UIView) {
        NSLayoutConstraint.activate([
            child.leadingAnchor.constraint(equalTo: parent.leadingAnchor),
            child.trailingAnchor.constraint(equalTo: parent.trailingAnchor),
            child.topAnchor.constraint(equalTo: parent.topAnchor),
            child.bottomAnchor.constraint(equalTo: parent.bottomAnchor),
        ])
    }

    private static func closeReason(_ reason: String) -> String {
        switch reason {
        case "user", "programmatic", "owner_closed", "app_closed", "reclaimed", "failed", "unknown":
            return reason
        default:
            return "unknown"
        }
    }
}

#else

@MainActor
enum LxAppSurface {
    static func present(
        id: String,
        appId: String,
        sessionId: UInt64,
        content: LxAppSurfaceContent,
        kind: Int32,
        width: Double,
        height: Double,
        widthRatio: Double,
        heightRatio: Double,
        position: Int32,
        role: Int32,
        ephemeralWebData: Bool,
        urlCallback: Bool
    ) -> Bool {
        _ = id
        _ = appId
        _ = sessionId
        _ = content
        _ = kind
        _ = width
        _ = height
        _ = widthRatio
        _ = heightRatio
        _ = position
        _ = role
        _ = ephemeralWebData
        _ = urlCallback
        return false
    }

    static func close(id: String, appId: String, reason: String) -> Bool {
        _ = id
        _ = appId
        _ = reason
        return false
    }

    static func show(id: String, appId: String) -> Bool {
        _ = id
        _ = appId
        return false
    }

    static func hide(id: String, appId: String) -> Bool {
        _ = id
        _ = appId
        return false
    }
}

#endif

// Web-surface helpers shared by the macOS and iOS `LxAppSurface` enums (both
// carry a WebKit-backed URL/auth surface). Kept in one place — not duplicated
// per platform, not stranded inside a single `#if` branch — so both compile.
#if os(macOS) || os(iOS)
import WebKit

extension LxAppSurface {
    /// The delegate of a URL surface's own web view. The runtime answers for every navigation,
    /// so nothing here knows a scheme or a callback.
    final class WebNavigationDelegate: NSObject, WKNavigationDelegate, WKUIDelegate, PersonActDelegate {
        private let surfaceId: String
        private let initialURL: URL
        private var dialogs: [UUID: WebDialog] = [:]

        init(surfaceId: String, initialURL: URL) {
            self.surfaceId = surfaceId
            self.initialURL = initialURL
        }

        func webView(_ webView: WKWebView, decidePolicyFor navigationAction: WKNavigationAction, decisionHandler: @escaping @MainActor @Sendable (WKNavigationActionPolicy) -> Void) {
            guard let url = navigationAction.request.url else {
                decisionHandler(.cancel)
                return
            }
            // `target=_blank` has no target frame.
            let frame = navigationAction.targetFrame
            if navigationAction.navigationType == .linkActivated, personActsAreHidden() {
                urlSurfacePersonActed(surfaceId, true)
            }
            let loads = urlSurfaceLoads(
                surfaceId, url.absoluteString, frame?.isMainFrame ?? false, frame == nil)
            decisionHandler(loads ? .allow : .cancel)
        }

        /// `window.open` comes here alone, without the policy question before it.
        func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for navigationAction: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
            if let url = navigationAction.request.url {
                _ = urlSurfaceLoads(surfaceId, url.absoluteString, false, true)
            }
            return nil
        }

        func webView(_ webView: WKWebView, runJavaScriptAlertPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping @MainActor @Sendable () -> Void) {
            ask(over: webView, .alert, message, by: Self.asker(frame)) { _, _, _ in completionHandler() }
        }

        func webView(_ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping @MainActor @Sendable (Bool) -> Void) {
            ask(over: webView, .confirm, message, by: Self.asker(frame)) { accepted, _, _ in completionHandler(accepted) }
        }

        func webView(_ webView: WKWebView, runJavaScriptTextInputPanelWithPrompt prompt: String, defaultText: String?, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping @MainActor @Sendable (String?) -> Void) {
            ask(over: webView, .prompt, prompt, defaultText: defaultText, by: Self.asker(frame)) { accepted, text, _ in
                completionHandler(accepted ? text ?? "" : nil)
            }
        }

        /// A server's user name and password; certificates are WebKit's to judge. Refused, the page
        /// the server has for that shows.
        func webView(_ webView: WKWebView, didReceive challenge: URLAuthenticationChallenge, completionHandler: @escaping @MainActor @Sendable (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
            let space = challenge.protectionSpace
            let logins = [
                NSURLAuthenticationMethodDefault, NSURLAuthenticationMethodHTTPBasic,
                NSURLAuthenticationMethodHTTPDigest, NSURLAuthenticationMethodNTLM,
            ]
            guard !space.isProxy(), logins.contains(space.authenticationMethod) else {
                return completionHandler(.performDefaultHandling, nil)
            }
            let page = webView.url?.absoluteString ?? ""
            let question = loginQuestion(space.protocol ?? "", space.host, space.port, page)
            ask(
                over: webView, .login, question.message.toString(), by: page,
                title: question.title.toString()
            ) { accepted, user, password in
                guard accepted, let user, let password else {
                    return completionHandler(.performDefaultHandling, nil)
                }
                completionHandler(
                    .useCredential, URLCredential(user: user, password: password, persistence: .forSession))
            }
        }

        private static func asker(_ frame: WKFrameInfo) -> String {
            let origin = frame.securityOrigin
            return origin.host.isEmpty
                ? frame.request.url?.absoluteString ?? ""
                : "\(origin.protocol)://\(origin.host)"
        }

        private func ask(
            over webView: WKWebView, _ kind: WebDialog.Kind, _ message: String,
            defaultText: String? = nil, by asker: String, title: String? = nil,
            answer: @escaping @MainActor (Bool, String?, String?) -> Void
        ) {
            let host = urlSurfaceDialogTitle(surfaceId, asker).toString()
            guard !host.isEmpty else { return answer(false, nil, nil) }
            let key = UUID()
            let surfaceId = surfaceId
            let dialog = WebDialog.show(
                over: webView, kind: kind.rawValue, title: title ?? host, message: message,
                defaultText: defaultText
            ) { [weak self] accepted, text, password in
                self?.dialogs[key] = nil
                urlSurfaceDialogClosed(surfaceId)
                answer(accepted, text, password)
            }
            // The answer comes by itself when nothing could be shown.
            dialogs[key] = dialog
        }

        /// The surface goes, and what it asked goes with it, answered as Cancel.
        func dismissDialogs() {
            dialogs.values.forEach { $0.dismiss() }
        }

        func webView(_ webView: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin, initiatedByFrame frame: WKFrameInfo, type: WKMediaCaptureType, decisionHandler: @escaping @MainActor @Sendable (WKPermissionDecision) -> Void) {
            decisionHandler(.deny)
        }

        /// A sign-in takes no files. Before 18.4 iOS shows a picker of its own and asks nobody.
        @available(iOS 18.4, *)
        func webView(_ webView: WKWebView, runOpenPanelWith parameters: WKOpenPanelParameters, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping @MainActor @Sendable ([URL]?) -> Void) {
            completionHandler(nil)
        }

        func personActed() {
            urlSurfacePersonActed(surfaceId, false)
        }

        func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
            urlSurfaceCrashed(surfaceId)
        }

        func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
            LxAppSurface.loadWebSurfaceError(in: webView, url: initialURL, error: error)
        }

        func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
            LxAppSurface.loadWebSurfaceError(in: webView, url: initialURL, error: error)
        }
    }

    static func supportsWebSurfaceURL(_ url: URL, urlCallback: Bool) -> Bool {
        guard let scheme = url.scheme?.lowercased() else { return false }
        if urlCallback {
            return scheme == "https" || scheme == "http"
        }
        return scheme == "https" || scheme == "http" || scheme == "file"
    }

    /// An ephemeral surface (the runtime requests it for auth handoffs) gets an
    /// in-memory data store so each interactive login starts with a clean IdP
    /// session — logout is real and `lx.auth.add()` can pick a different
    /// account instead of silently reusing the last SSO cookie.
    static func webSurfaceConfiguration(ephemeral: Bool) -> WKWebViewConfiguration {
        let configuration = WKWebViewConfiguration()
        if ephemeral {
            configuration.websiteDataStore = .nonPersistent()
            // Only a tap or a key opens a window: an advertisement in the page may not.
            configuration.preferences.javaScriptCanOpenWindowsAutomatically = false
        }
        return configuration
    }

    static func loadWebSurfaceURL(_ url: URL, in webView: WKWebView) {
        if url.isFileURL {
            webView.loadFileURL(url, allowingReadAccessTo: url.deletingLastPathComponent())
        } else {
            webView.load(URLRequest(url: url))
        }
    }

    static func loadWebSurfaceError(in webView: WKWebView, url: URL, error: Error) {
        let nsError = error as NSError
        if nsError.domain == NSURLErrorDomain && nsError.code == NSURLErrorCancelled { return }
        if nsError.domain == "WebKitErrorDomain" && nsError.code == 102 { return }
        let failingURL = (nsError.userInfo[NSURLErrorFailingURLErrorKey] as? URL) ?? url
        let html = webviewLoadErrorDocument(failingURL.absoluteString).toString()
        // The failing URL as base keeps the document's URL/history on the
        // failed site (matching Android/Harmony) and lets the retry button
        // re-navigate without a policy carve-out for about:/data:.
        webView.loadHTMLString(html, baseURL: failingURL)
    }
}
#endif
