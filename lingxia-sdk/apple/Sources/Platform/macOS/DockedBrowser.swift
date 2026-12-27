#if os(macOS)
import AppKit
import WebKit
import OSLog
import CLingXiaRustAPI

/// A multi-tab browser docked beside the main content as an aside. Hosts one or
/// more external-content tabs (https/file) behind a Chrome-style title tab strip
/// — there is **no address input** (that is the only thing distinguishing the
/// aside from the self/main browser). Tabs are opened only through the API
/// (`lx.nav.go({ url }, { placement: 'aside' })`); ordinary tabs dedupe by URL, while
/// callback tabs stay isolated. Each tab is a real
/// LingXia browser webview (created via the Rust browser path) so it takes
/// native input and drives back/forward.
///
/// One panel per window: every web-aside surface node becomes a tab here. The
/// panel is owned by `BrowserTabCoordinator`; `LxAppSurface` routes each node to
/// `addOrFocusTab` / `removeTab`. Closing the last tab tears the panel down.
@MainActor
final class DockedBrowser: NSObject {
    private static let log = OSLog(subsystem: "LingXia", category: "DockedBrowser")
    private static let maxAttachRetry = 30
    private static let attachRetryDelay: TimeInterval = 0.1

    private enum Layout {
        // Tab geometry is shared with every aside slot strip (ChromeTabMetrics)
        // so the browser and lxapp slot headers read identical.
        static let toolbarHeight: CGFloat = ChromeTabMetrics.barHeight
        static let buttonSize: CGFloat = 28
        static let closeSize: CGFloat = 24
        static let iconSize: CGFloat = ChromeTabMetrics.iconSize
        static let edge: CGFloat = ChromeTabMetrics.edge
        static let tabHeight: CGFloat = ChromeTabMetrics.tabHeight
        static let tabIconSize: CGFloat = ChromeTabMetrics.iconSize
        static let minTabWidth: CGFloat = ChromeTabMetrics.minTabWidth
        static let maxTabWidth: CGFloat = ChromeTabMetrics.maxTabWidth
        static let tabTopInset: CGFloat = ChromeTabMetrics.tabTopInset
        static let tabFoot: CGFloat = ChromeTabMetrics.tabFoot
        static let tabCorner: CGFloat = ChromeTabMetrics.tabCorner
    }

    /// One open tab: a web-aside surface node backed by a Rust browser tab.
    @MainActor
    private final class Tab {
        let surfaceId: String
        let browserTabId: String
        let ephemeralWebData: Bool
        let urlCallback: Bool
        var url: String
        var title: String = ""
        /// The resolved favicon; nil while the globe placeholder shows.
        var favicon: NSImage?
        var webView: WKWebView?
        /// Chrome-style history intervention: until the user interacts with
        /// the page, auto-created history (SPA pushState redirects) must not
        /// light up back/forward.
        var userInteracted = false
        /// The browser tab moved to the main browser; teardown must leave it
        /// and its webview alive.
        var released = false
        let button = AsideTabTitleButton()
        let closeButton = NSButton()
        let iconView = NSImageView()
        let row = ChromeTabRowView()
        nonisolated(unsafe) var urlObs: NSKeyValueObservation?
        nonisolated(unsafe) var backObs: NSKeyValueObservation?
        nonisolated(unsafe) var forwardObs: NSKeyValueObservation?
        nonisolated(unsafe) var titleObs: NSKeyValueObservation?
        init(
            surfaceId: String,
            browserTabId: String,
            url: String,
            ephemeralWebData: Bool,
            urlCallback: Bool
        ) {
            self.surfaceId = surfaceId
            self.browserTabId = browserTabId
            self.url = url
            self.ephemeralWebData = ephemeralWebData
            self.urlCallback = urlCallback
        }
        func invalidate() {
            urlObs?.invalidate(); backObs?.invalidate()
            forwardObs?.invalidate(); titleObs?.invalidate()
            urlObs = nil; backObs = nil; forwardObs = nil; titleObs = nil
        }
    }

    /// Root view handed to the aside panel slot.
    let containerView = LxAppHostThemeLayerView(role: .surfaceBackground)

    private let owner: (appId: String, sessionId: UInt64)
    /// A tab's X was clicked: close that surface node (routes back through the
    /// core so the graph stays in sync).
    private let onCloseTab: (String) -> Void
    /// The close-aside affordance was clicked: close every tab/node.
    private let onCloseAside: () -> Void

    private let toolbar = LxAppHostThemeLayerView(role: .surfaceBackground)
    private let backButton = NSButton()
    private let forwardButton = NSButton()
    private let refreshButton = NSButton()
    private let closeAsideButton = NSButton()
    private let maximizeButton = NSButton()
    private var maximized = false
    /// Toggle the slot covering the main area (spec §4.6 Maximize), the same
    /// control the lxapp slot strip offers. Nil hides it (a compact overlay
    /// already covers the main).
    var onToggleMaximize: (() -> Void)?
    /// Fires when a tab's title or favicon changes, or tabs come and go, so
    /// the side panel's slot strip (which lists these tabs beside lxapps)
    /// can re-bind.
    var onTabsChanged: (() -> Void)?
    private let tabStrip = NSStackView()
    private let separator = LxAppHostThemeLayerView(role: .separator, alpha: nil)
    private let webContainer = NSView()
    private var compactProjection = false
    private var compactBrowserBar: CompactBrowserBar?
    private var toolbarHeightConstraint: NSLayoutConstraint?
    private var separatorHeightConstraint: NSLayoutConstraint?
    private var compactBrowserBarHeightConstraint: NSLayoutConstraint?

    private var tabs: [Tab] = []
    private var activeSurfaceId: String?
    private var torn = false
    private var interactionMonitor: Any?

    /// Create the panel with an initial tab for `surfaceId` → `url`. Returns nil
    /// if the first browser tab could not be created.
    init?(
        owner: (appId: String, sessionId: UInt64),
        surfaceId: String,
        url: String,
        adoptedBrowserTabId: String? = nil,
        ephemeralWebData: Bool,
        urlCallback: Bool,
        onCloseTab: @escaping (String) -> Void,
        onCloseAside: @escaping () -> Void
    ) {
        self.owner = owner
        self.onCloseTab = onCloseTab
        self.onCloseAside = onCloseAside
        super.init()
        buildChrome()
        guard addOrFocusTab(
            surfaceId: surfaceId,
            url: url,
            adoptedBrowserTabId: adoptedBrowserTabId,
            ephemeralWebData: ephemeralWebData,
            urlCallback: urlCallback) else { return nil }
        // First click inside the web area marks the active tab as interacted
        // (observe-only; the event passes through untouched).
        interactionMonitor = NSEvent.addLocalMonitorForEvents(matching: .leftMouseDown) { [weak self] event in
            MainActor.assumeIsolated {
                self?.noteInteractionIfInWebArea(event)
            }
            return event
        }
    }

    /// Mark the active tab as user-interacted when a click lands in its web
    /// content, then refresh back/forward (they stay dimmed until first
    /// interaction, mirroring Chrome's history-manipulation intervention).
    private func noteInteractionIfInWebArea(_ event: NSEvent) {
        guard !torn,
              let window = webContainer.window,
              event.window === window,
              let tab = activeTab(),
              !tab.userInteracted else { return }
        let point = webContainer.convert(event.locationInWindow, from: nil)
        guard webContainer.bounds.contains(point) else { return }
        tab.userInteracted = true
        updateBackForward()
    }

    /// The active tab's surface id, so the surface layer can re-anchor the shell
    /// panel to a survivor when the anchor node closes.
    var anchorSurfaceId: String? { tabs.first?.surfaceId }

    /// Surface ids of every open tab (front = anchor).
    var tabSurfaceIds: [String] { tabs.map { $0.surfaceId } }

    /// Title and favicon (nil until one lands) of the tab for `surfaceId`,
    /// for the side panel's slot strip.
    func tabInfo(surfaceId: String) -> (title: String, icon: NSImage?)? {
        guard let tab = tabs.first(where: { $0.surfaceId == surfaceId }) else { return nil }
        return (tab.title, tab.favicon)
    }

    /// Show the tab for `surfaceId` (the slot's active child), if it is one.
    func activateTab(surfaceId: String) {
        guard activeSurfaceId != surfaceId, contains(surfaceId: surfaceId) else { return }
        activate(surfaceId)
    }

    /// The tab's menu, for the slot strip's "···" and right-click.
    func menu(forSurfaceId surfaceId: String) -> NSMenu? {
        tabs.first(where: { $0.surfaceId == surfaceId }).map(tabMenu(for:))
    }

    /// Surface ids of the tabs whose Rust browser tab the core no longer
    /// has: the browser closed them (its chrome, automation, the owner's
    /// handle), and their surfaces must go with them.
    func surfaceIdsWhoseBrowserTabIsGone(tabExists: (String) -> Bool) -> [String] {
        tabs.filter { !tabExists($0.browserTabId) }.map { $0.surfaceId }
    }

    func setCompactProjection(_ compact: Bool) {
        compactProjection = compact
        guard let compactBrowserBar else { return }
        if !compact {
            compactBrowserBar.dismissTabSwitcher()
        }
        toolbar.isHidden = compact
        separator.isHidden = compact
        toolbarHeightConstraint?.constant = compact ? 0 : Layout.toolbarHeight
        separatorHeightConstraint?.constant = compact ? 0 : 1
        compactBrowserBar.isHidden = !compact
        compactBrowserBarHeightConstraint?.constant = compact
            ? CompactBrowserBar.asideHeight
            : 0
        refreshCompactBrowserBar()
        containerView.layoutSubtreeIfNeeded()
    }

    func contains(surfaceId: String) -> Bool {
        tabs.contains { $0.surfaceId == surfaceId }
    }

    // MARK: - Tab management

    /// Add a tab for `url`, or focus an equivalent ordinary tab. Callback tabs
    /// never deduplicate because each one owns an isolated navigation channel.
    /// Returns false only if the underlying browser tab could not be created.
    @discardableResult
    /// `adoptedBrowserTabId` is a live main-area tab moved in: it becomes
    /// this tab as it is (same WebView, no load), never merged into an open
    /// tab of the same URL.
    func addOrFocusTab(
        surfaceId: String,
        url: String,
        adoptedBrowserTabId: String? = nil,
        ephemeralWebData: Bool,
        urlCallback: Bool
    ) -> Bool {
        if torn { return false }
        if let adoptedBrowserTabId {
            let tab = Tab(
                surfaceId: surfaceId,
                browserTabId: adoptedBrowserTabId,
                url: url,
                ephemeralWebData: ephemeralWebData,
                urlCallback: urlCallback)
            tab.title = Self.shortTitle(for: url)
            tabs.append(tab)
            buildTabRow(tab)
            attachWhenReady(tab: tab, attempt: 0)
            activate(surfaceId)
            return true
        }
        if !urlCallback, let existing = tabs.first(where: {
            !$0.urlCallback
                && Self.sameURL($0.url, url)
                && $0.ephemeralWebData == ephemeralWebData
        }) {
            activate(existing.surfaceId)
            return true
        }
        guard let opened = openStandaloneBrowserTab(
            owner.appId,
            owner.sessionId,
            url,
            ephemeralWebData,
            surfaceId) else {
            LXLog.error("openStandaloneBrowserTab failed url=\(urlCallback ? "(a sign-in)" : LXLog.loggableURL(url))", category: "DockedBrowser")
            return false
        }
        let browserTabId = opened.toString().trimmingCharacters(in: .whitespacesAndNewlines)
        guard !browserTabId.isEmpty else { return false }
        let tab = Tab(
            surfaceId: surfaceId,
            browserTabId: browserTabId,
            url: url,
            ephemeralWebData: ephemeralWebData,
            urlCallback: urlCallback)
        tab.title = Self.shortTitle(for: url)
        tabs.append(tab)
        buildTabRow(tab)
        attachWhenReady(tab: tab, attempt: 0)
        activate(surfaceId)
        return true
    }

    /// Remove the tab for `surfaceId`. Returns true if the panel is now empty
    /// (the caller should tear it down).
    @discardableResult
    func removeTab(surfaceId: String) -> Bool {
        guard let idx = tabs.firstIndex(where: { $0.surfaceId == surfaceId }) else {
            return tabs.isEmpty
        }
        let tab = tabs.remove(at: idx)
        teardownTab(tab)
        if activeSurfaceId == surfaceId {
            activeSurfaceId = nil
            if let next = tabs.first { activate(next.surfaceId) }
        }
        updateTabStripSelection()
        return tabs.isEmpty
    }

    func tearDown() {
        guard !torn else { return }
        torn = true
        compactBrowserBar?.dismissTabSwitcher()
        if let monitor = interactionMonitor {
            NSEvent.removeMonitor(monitor)
            interactionMonitor = nil
        }
        for tab in tabs { teardownTab(tab) }
        tabs.removeAll()
        activeSurfaceId = nil
    }

    /// Hand the browser tab behind `surfaceId` over to the main browser: the
    /// surface's later removal keeps the tab and its webview alive. Returns
    /// the browser tab id, or nil when the tab cannot leave the aside.
    func releaseTab(surfaceId: String) -> String? {
        guard let tab = tabs.first(where: { $0.surfaceId == surfaceId }),
              !tab.urlCallback, !tab.ephemeralWebData else { return nil }
        tab.released = true
        return tab.browserTabId
    }

    /// Let the tab behind `surfaceId` leave for another host: it is removed from this panel
    /// while the browser tab and its webview stay alive.
    func handOverTab(
        surfaceId: String
    ) -> (browserTabId: String, url: String, ephemeralWebData: Bool, urlCallback: Bool)? {
        guard let tab = tabs.first(where: { $0.surfaceId == surfaceId }) else { return nil }
        tab.released = true
        let handed = (tab.browserTabId, tab.webView?.url?.absoluteString ?? tab.url, tab.ephemeralWebData, tab.urlCallback)
        removeTab(surfaceId: surfaceId)
        return handed
    }

    /// Undo `releaseTab` when the handover failed.
    func unreleaseTab(surfaceId: String) {
        tabs.first { $0.surfaceId == surfaceId }?.released = false
    }

    func containsBrowserTab(_ browserTabId: String) -> Bool {
        tabs.contains { $0.browserTabId == browserTabId }
    }

    /// Activate the tab backing `browserTabId` and make its webview first
    /// responder in place (native input prep) — never relocates it out of the
    /// aside. Returns false until the webview has attached.
    func focusForInput(browserTabId: String) -> Bool {
        guard let tab = tabs.first(where: { $0.browserTabId == browserTabId }) else { return false }
        if tab.surfaceId != activeSurfaceId { activate(tab.surfaceId) }
        guard let webView = tab.webView, let window = webView.window else { return false }
        window.makeFirstResponder(webView)
        return true
    }

    private func activeTab() -> Tab? {
        guard let id = activeSurfaceId else { return nil }
        return tabs.first { $0.surfaceId == id }
    }

    private func activate(_ surfaceId: String) {
        guard let tab = tabs.first(where: { $0.surfaceId == surfaceId }) else { return }
        activeSurfaceId = surfaceId
        // Show only the active tab's webview.
        for other in tabs where other.surfaceId != surfaceId {
            other.webView?.leaveScreen()
            other.webView?.isHidden = true
        }
        if let webView = tab.webView {
            webView.isHidden = false
            if webView.superview !== webContainer, !webView.fillsScreen {
                WebViewManager.attachWebViewToContainer(webView, container: webContainer)
            }
            webView.window?.makeFirstResponder(webView)
        }
        updateBackForward()
        updateTabStripSelection()
    }

    private func teardownTab(_ tab: Tab) {
        tab.invalidate()
        if !tab.released { tab.webView?.stopLoading() }
        tab.webView?.leaveScreen()
        tab.webView?.removeFromSuperview()
        tab.webView = nil
        // removeArrangedSubview FIRST: removeFromSuperview already detaches
        // the view from the arranged list, and removing a no-longer-arranged
        // view raises an NSStackView assertion.
        tabStrip.removeArrangedSubview(tab.row)
        tab.row.removeFromSuperview()
        if !tab.released { _ = browserTabClose(tab.browserTabId) }
    }

    // MARK: - WebView wiring

    private func attachWhenReady(tab: Tab, attempt: Int) {
        guard !torn, tabs.contains(where: { $0 === tab }) else { return }
        if let webView = resolveWebView(browserTabId: tab.browserTabId) {
            attach(webView, to: tab)
            return
        }
        guard attempt < Self.maxAttachRetry else {
            LXLog.error("docked tab webview never ready tab=\(tab.browserTabId)", category: "DockedBrowser")
            onCloseTab(tab.surfaceId)
            return
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.attachRetryDelay) { [weak self, weak tab] in
            guard let self, let tab else { return }
            self.attachWhenReady(tab: tab, attempt: attempt + 1)
        }
    }

    private func resolveWebView(browserTabId: String) -> WKWebView? {
        WebViewManager.browserTabWebView(tabId: browserTabId)
    }

    private func attach(_ webView: WKWebView, to tab: Tab) {
        if #available(macOS 13.3, *) { webView.isInspectable = true }
        tab.webView = webView
        BrowserTabZoom.restore(webView)
        observe(webView, tab: tab)
        if tab.surfaceId == activeSurfaceId {
            activate(tab.surfaceId)
        } else {
            webView.isHidden = true
        }
    }

    private func observe(_ webView: WKWebView, tab: Tab) {
        tab.urlObs = webView.observe(\.url, options: [.initial, .new]) { [weak self, weak tab] webView, _ in
            Task { @MainActor in
                guard let self, let tab, !self.torn else { return }
                tab.url = webView.url?.absoluteString ?? tab.url
                self.refreshFavicon(tab: tab, webView: webView)
            }
        }
        tab.titleObs = webView.observe(\.title, options: [.initial, .new]) { [weak self, weak tab] webView, _ in
            Task { @MainActor in
                guard let self, let tab, !self.torn else { return }
                let t = (webView.title ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                tab.title = t.isEmpty ? Self.shortTitle(for: tab.url) : t
                self.updateTabButtonTitle(tab)
            }
        }
        tab.backObs = webView.observe(\.canGoBack, options: [.initial, .new]) { [weak self, weak tab] _, _ in
            Task { @MainActor in
                guard let self, let tab, !self.torn, tab.surfaceId == self.activeSurfaceId else { return }
                self.updateBackForward()
            }
        }
        tab.forwardObs = webView.observe(\.canGoForward, options: [.initial, .new]) { [weak self, weak tab] _, _ in
            Task { @MainActor in
                guard let self, let tab, !self.torn, tab.surfaceId == self.activeSurfaceId else { return }
                self.updateBackForward()
            }
        }
    }

    /// Resolve and apply the tab's favicon (page-declared link first,
    /// /favicon.ico fallback); the globe placeholder stays until one lands.
    private func refreshFavicon(tab: Tab, webView: WKWebView) {
        let requestURL = webView.url
        Task { @MainActor [weak self, weak tab] in
            guard let image = await FaviconLoader.resolve(webView: webView) else { return }
            guard let self, let tab, !self.torn,
                  tab.webView?.url == requestURL else { return }
            image.size = NSSize(width: Layout.tabIconSize, height: Layout.tabIconSize)
            tab.favicon = image
            tab.iconView.image = image
            tab.iconView.contentTintColor = nil
            self.onTabsChanged?()
        }
    }

    /// The error page has another page before it than WebKit says; see `WKWebView.goBack(inTab:)`.
    func updateBackForward() {
        let tab = activeTab()
        // Pre-interaction history is auto-created (redirects/pushState) and
        // must not light the affordances.
        let interacted = tab?.userInteracted ?? false
        NavButtonState.apply(backButton, enabled: hasPageBefore && interacted)
        NavButtonState.apply(forwardButton, enabled: (tab?.webView?.canGoForward ?? false) && interacted)
        if let tab { tab.webView?.swipesBetweenPages(true, inTab: tab.browserTabId) }
        refreshCompactBrowserBar()
    }

    private var hasPageBefore: Bool {
        guard let tab = activeTab(), let webView = tab.webView else { return false }
        return webView.canGoBack(inTab: tab.browserTabId)
    }

    private func refreshCompactBrowserBar() {
        guard let compactBrowserBar else { return }
        let webView = activeTab()?.webView
        let interacted = activeTab()?.userInteracted ?? false
        compactBrowserBar.update(
            address: "",
            canGoBack: interacted && hasPageBefore,
            canGoForward: interacted && (webView?.canGoForward ?? false),
            canReload: webView != nil,
            tabs: tabs.map { tab in
                CompactBrowserBar.TabItem(
                    id: tab.surfaceId,
                    title: tab.title,
                    active: tab.surfaceId == activeSurfaceId
                )
            }
        )
    }

    // MARK: - Chrome

    private func buildChrome() {
        containerView.wantsLayer = true
        toolbar.translatesAutoresizingMaskIntoConstraints = false
        toolbar.wantsLayer = true
        containerView.addSubview(toolbar)

        configureToolButton(backButton, iconName: "icon_back", action: #selector(backClicked))
        configureToolButton(forwardButton, iconName: "icon_forward", action: #selector(forwardClicked))
        configureToolButton(refreshButton, iconName: "icon_browser_refresh", action: #selector(refreshClicked))
        backButton.followName("lx_common_back")
        forwardButton.followName("lx_common_forward")
        refreshButton.followName("lx_common_refresh")
        toolbar.addSubview(backButton)
        toolbar.addSubview(forwardButton)
        toolbar.addSubview(refreshButton)

        closeAsideButton.translatesAutoresizingMaskIntoConstraints = false
        closeAsideButton.isBordered = false
        closeAsideButton.imagePosition = .imageOnly
        closeAsideButton.image = LxIcon.image(
            named: "icon_close_x", size: CGSize(width: 14, height: 14))
        closeAsideButton.contentTintColor = LxAppHostTheme.mutedForeground
        closeAsideButton.followName("lx_common_close", toolTip: true)
        closeAsideButton.target = self
        closeAsideButton.action = #selector(closeAsideClicked)
        // Collapse, maximize and close live on the slot strip above; the
        // bar keeps only navigation. The buttons stay as layout anchors.
        closeAsideButton.isHidden = true
        toolbar.addSubview(closeAsideButton)

        maximizeButton.translatesAutoresizingMaskIntoConstraints = false
        maximizeButton.isBordered = false
        maximizeButton.imagePosition = .imageOnly
        maximizeButton.contentTintColor = LxAppHostTheme.mutedForeground
        maximizeButton.target = self
        maximizeButton.action = #selector(maximizeClicked)
        maximizeButton.isHidden = true
        applyMaximizeState()
        maximizeButton.onLanguageChange { [weak self] _ in self?.applyMaximizeState() }
        toolbar.addSubview(maximizeButton)

        // Title tab strip in the SAME bar. Tabs sit adjacent, leading-packed:
        // equal widths capped at maxTabWidth, shrinking evenly when crowded
        // (the strip grows with its tabs instead of filling the whole bar).
        tabStrip.orientation = .horizontal
        // Negative spacing overlaps the flared feet so neighbouring tabs
        // interlock like Chrome (foot width is Layout.tabFoot).
        tabStrip.spacing = -Layout.tabFoot
        tabStrip.alignment = .bottom
        tabStrip.distribution = .fill
        tabStrip.translatesAutoresizingMaskIntoConstraints = false
        toolbar.addSubview(tabStrip)

        separator.translatesAutoresizingMaskIntoConstraints = false
        separator.wantsLayer = true
        containerView.addSubview(separator)

        webContainer.translatesAutoresizingMaskIntoConstraints = false
        webContainer.wantsLayer = true
        containerView.addSubview(webContainer)

        let compactBar = CompactBrowserBar(mode: .aside)
        compactBar.onBack = { [weak self] in self?.backClicked() }
        compactBar.onForward = { [weak self] in self?.forwardClicked() }
        compactBar.onReload = { [weak self] in self?.refreshClicked() }
        compactBar.onSelectTab = { [weak self] id in self?.activate(id) }
        compactBar.onCloseTab = { [weak self] id in self?.onCloseTab(id) }
        compactBar.onDismiss = { [weak self] in self?.onCloseAside() }
        compactBar.isHidden = true
        containerView.addSubview(compactBar)

        let toolbarHeight = toolbar.heightAnchor.constraint(equalToConstant: Layout.toolbarHeight)
        toolbarHeightConstraint = toolbarHeight
        let separatorHeight = separator.heightAnchor.constraint(equalToConstant: 1)
        separatorHeightConstraint = separatorHeight
        let compactBarHeight = compactBar.heightAnchor.constraint(equalToConstant: 0)
        compactBrowserBarHeightConstraint = compactBarHeight
        NSLayoutConstraint.activate([
            toolbar.topAnchor.constraint(equalTo: containerView.topAnchor),
            toolbar.leadingAnchor.constraint(equalTo: containerView.leadingAnchor),
            toolbar.trailingAnchor.constraint(equalTo: containerView.trailingAnchor),
            toolbarHeight,

            backButton.leadingAnchor.constraint(equalTo: toolbar.leadingAnchor, constant: Layout.edge),
            backButton.centerYAnchor.constraint(equalTo: toolbar.centerYAnchor),
            backButton.widthAnchor.constraint(equalToConstant: Layout.buttonSize),
            backButton.heightAnchor.constraint(equalToConstant: Layout.buttonSize),

            forwardButton.leadingAnchor.constraint(equalTo: backButton.trailingAnchor, constant: 4),
            forwardButton.centerYAnchor.constraint(equalTo: toolbar.centerYAnchor),
            forwardButton.widthAnchor.constraint(equalToConstant: Layout.buttonSize),
            forwardButton.heightAnchor.constraint(equalToConstant: Layout.buttonSize),

            refreshButton.leadingAnchor.constraint(equalTo: forwardButton.trailingAnchor, constant: 4),
            refreshButton.centerYAnchor.constraint(equalTo: toolbar.centerYAnchor),
            refreshButton.widthAnchor.constraint(equalToConstant: Layout.buttonSize),
            refreshButton.heightAnchor.constraint(equalToConstant: Layout.buttonSize),

            closeAsideButton.trailingAnchor.constraint(equalTo: toolbar.trailingAnchor, constant: -Layout.edge),
            closeAsideButton.centerYAnchor.constraint(equalTo: toolbar.centerYAnchor),
            closeAsideButton.widthAnchor.constraint(equalToConstant: Layout.closeSize),
            closeAsideButton.heightAnchor.constraint(equalToConstant: Layout.closeSize),

            maximizeButton.trailingAnchor.constraint(equalTo: closeAsideButton.leadingAnchor, constant: -4),
            maximizeButton.centerYAnchor.constraint(equalTo: toolbar.centerYAnchor),
            maximizeButton.widthAnchor.constraint(equalToConstant: Layout.closeSize),
            maximizeButton.heightAnchor.constraint(equalToConstant: Layout.closeSize),

            // Tabs live in the SAME bar as back/forward/refresh (one row),
            // leading-packed; the strip may grow up to the maximize button.
            tabStrip.leadingAnchor.constraint(equalTo: refreshButton.trailingAnchor, constant: Layout.edge),
            tabStrip.trailingAnchor.constraint(lessThanOrEqualTo: maximizeButton.leadingAnchor, constant: -Layout.edge),
            tabStrip.bottomAnchor.constraint(equalTo: toolbar.bottomAnchor),
            tabStrip.heightAnchor.constraint(equalToConstant: Layout.tabHeight),

            separator.topAnchor.constraint(equalTo: toolbar.bottomAnchor),
            separator.leadingAnchor.constraint(equalTo: containerView.leadingAnchor),
            separator.trailingAnchor.constraint(equalTo: containerView.trailingAnchor),
            separatorHeight,

            webContainer.topAnchor.constraint(equalTo: separator.bottomAnchor),
            webContainer.leadingAnchor.constraint(equalTo: containerView.leadingAnchor),
            webContainer.trailingAnchor.constraint(equalTo: containerView.trailingAnchor),
            webContainer.bottomAnchor.constraint(equalTo: compactBar.topAnchor),

            compactBar.leadingAnchor.constraint(equalTo: containerView.leadingAnchor),
            compactBar.trailingAnchor.constraint(equalTo: containerView.trailingAnchor),
            compactBar.bottomAnchor.constraint(equalTo: containerView.bottomAnchor),
            compactBarHeight,
        ])

        compactBrowserBar = compactBar
        updateBackForward()
        setCompactProjection(compactProjection)
    }

    private func configureToolButton(_ button: NSButton, iconName: String, action: Selector) {
        button.translatesAutoresizingMaskIntoConstraints = false
        button.isBordered = false
        button.bezelStyle = .regularSquare
        button.imagePosition = .imageOnly
        button.imageScaling = .scaleProportionallyDown
        button.target = self
        button.action = action
        button.image = LxIcon.image(named: iconName, size: CGSize(width: Layout.iconSize, height: Layout.iconSize))
        button.contentTintColor = LxAppHostTheme.foreground.withAlphaComponent(0.8)
    }

    /// A tab chip: a title button (activates) + a small close button.
    private func buildTabRow(_ tab: Tab) {
        let title = tab.button
        title.translatesAutoresizingMaskIntoConstraints = false
        title.isBordered = false
        title.bezelStyle = .regularSquare
        title.font = .systemFont(ofSize: 12, weight: .medium)
        title.alignment = .left
        title.lineBreakMode = .byTruncatingTail
        title.title = tab.title
        title.contentTintColor = LxAppHostTheme.foreground
        title.target = self
        title.action = #selector(tabButtonClicked(_:))
        objc_setAssociatedObject(title, &AssociatedKeys.surfaceId, tab.surfaceId, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        // Dragging the chip onto the sidebar moves the page into the main
        // browser. Callback and ephemeral tabs belong to their opener.
        if !tab.urlCallback && !tab.ephemeralWebData {
            title.dragPayload = AsideTabDragPayload(kind: .browser, surfaceId: tab.surfaceId)
            title.dragImageSource = tab.row
        }

        let icon = tab.iconView
        icon.translatesAutoresizingMaskIntoConstraints = false
        icon.image = LxIcon.image(
            named: "icon_globe", size: CGSize(width: Layout.tabIconSize, height: Layout.tabIconSize))
        icon.imageScaling = .scaleProportionallyDown
        icon.contentTintColor = LxAppHostTheme.mutedForeground

        let close = tab.closeButton
        close.followName("lx_common_close")
        close.translatesAutoresizingMaskIntoConstraints = false
        close.isBordered = false
        close.imagePosition = .imageOnly
        close.image = LxIcon.image(
            named: "icon_close_x", size: CGSize(width: 12, height: 12))
        close.contentTintColor = LxAppHostTheme.mutedForeground
        close.target = self
        close.action = #selector(tabCloseClicked(_:))
        objc_setAssociatedObject(close, &AssociatedKeys.surfaceId, tab.surfaceId, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)

        let row = tab.row
        row.orientation = .horizontal
        row.spacing = 5
        row.alignment = .centerY
        // Content clears the flared foot on the leading edge and the tab's
        // top inset, so the icon/title sit centred in the tab body.
        row.edgeInsets = NSEdgeInsets(
            top: Layout.tabTopInset + 3,
            left: Layout.tabFoot + 6,
            bottom: 3,
            right: Layout.tabFoot
        )
        row.addArrangedSubview(icon)
        row.addArrangedSubview(title)
        row.addArrangedSubview(close)

        // Right-click page menu on the tab chip; items are rebuilt on open so
        // the bookmark state is always current.
        let rowMenu = NSMenu()
        rowMenu.delegate = self
        objc_setAssociatedObject(rowMenu, &AssociatedKeys.surfaceId, tab.surfaceId, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        row.menu = rowMenu
        row.translatesAutoresizingMaskIntoConstraints = false
        // Chrome-like tabs keep a stable readable minimum and cap their growth.
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        title.setContentHuggingPriority(.defaultLow, for: .horizontal)
        icon.widthAnchor.constraint(equalToConstant: Layout.tabIconSize).isActive = true
        icon.heightAnchor.constraint(equalToConstant: Layout.tabIconSize).isActive = true
        row.heightAnchor.constraint(equalToConstant: Layout.tabHeight).isActive = true
        let minWidth = row.widthAnchor.constraint(greaterThanOrEqualToConstant: Layout.minTabWidth)
        minWidth.priority = .defaultLow
        minWidth.isActive = true
        row.widthAnchor.constraint(lessThanOrEqualToConstant: Layout.maxTabWidth).isActive = true
        close.widthAnchor.constraint(equalToConstant: 16).isActive = true
        tabStrip.addArrangedSubview(row)
        updateTabStripSelection()
    }

    private func updateTabButtonTitle(_ tab: Tab) {
        tab.button.title = tab.title
        refreshCompactBrowserBar()
        onTabsChanged?()
    }

    private func updateTabStripSelection() {
        for (index, tab) in tabs.enumerated() {
            let selected = tab.surfaceId == activeSurfaceId
            tab.row.isActiveTab = selected
            // The active tab overlaps its neighbours' feet, so lift it above.
            tab.row.layer?.zPosition = selected ? 2 : 0
            tab.button.contentTintColor = selected
                ? LxAppHostTheme.foreground
                : LxAppHostTheme.mutedForeground
            // Inactive favicon sits a touch brighter than the title for legibility.
            tab.iconView.contentTintColor = selected
                ? LxAppHostTheme.accent
                : LxAppHostTheme.foreground.withAlphaComponent(0.65)
            tab.closeButton.contentTintColor = selected
                ? LxAppHostTheme.mutedForeground
                : LxAppHostTheme.mutedForeground
            tab.closeButton.alphaValue = selected ? 1 : 0.65
            // Hide the divider on the seam shared with the active tab.
            let nextSelected = index + 1 < tabs.count && tabs[index + 1].surfaceId == activeSurfaceId
            tab.row.suppressTrailingSeparator = selected || nextSelected
        }
        // The slot strip above the panel lists these tabs beside the lxapp
        // ones; the bar keeps only navigation.
        tabStrip.isHidden = true
        refreshCompactBrowserBar()
        onTabsChanged?()
    }

    private enum AssociatedKeys { nonisolated(unsafe) static var surfaceId = 0 }

    // MARK: - Actions

    @objc private func backClicked() {
        guard let tab = activeTab() else { return }
        tab.webView?.goBack(inTab: tab.browserTabId)
    }

    @objc private func forwardClicked() {
        guard let webView = activeTab()?.webView, webView.canGoForward else { return }
        webView.goForward()
    }

    @objc private func refreshClicked() {
        guard let tab = activeTab(), tab.webView != nil else { return }
        _ = browserTabReload(tab.browserTabId)
    }

    func setMaximized(_ maximized: Bool) {
        guard self.maximized != maximized else { return }
        self.maximized = maximized
        applyMaximizeState()
    }

    private func applyMaximizeState() {
        let symbol = maximized
            ? "arrow.down.right.and.arrow.up.left"
            : "arrow.up.left.and.arrow.down.right"
        let label = L10n.string(maximized ? "lx_aside_restore" : "lx_aside_maximize")
        maximizeButton.image = NSImage(systemSymbolName: symbol, accessibilityDescription: label)?
            .withSymbolConfiguration(.init(pointSize: 11, weight: .medium))
        maximizeButton.toolTip = label
        maximizeButton.setAccessibleName(label)
    }

    @objc private func maximizeClicked() { onToggleMaximize?() }

    @objc private func closeAsideClicked() {
        onCloseAside()
    }

    private func pageMenuContext(for tab: Tab) -> BrowserPageMenu.Context {
        BrowserPageMenu.Context(
            url: tab.webView?.url?.absoluteString ?? tab.url,
            title: tab.title,
            toastHost: webContainer,
            onOpenBookmarks: nil,
            onOpenHistory: nil,
            onOpenSettings: nil,
            onClearSiteData: nil
        )
    }

    @objc private func tabButtonClicked(_ sender: NSButton) {
        guard let id = objc_getAssociatedObject(sender, &AssociatedKeys.surfaceId) as? String else { return }
        activate(id)
    }

    @objc private func tabCloseClicked(_ sender: NSButton) {
        guard let id = objc_getAssociatedObject(sender, &AssociatedKeys.surfaceId) as? String else { return }
        onCloseTab(id)
    }

    /// The tab's menu: the page actions (bookmark, pin, copy link, open
    /// externally), the move into the main browser (what dropping the tab
    /// on the sidebar does; callback and ephemeral tabs stay with their
    /// opener), and Close. Collapse and Maximize stay out: they are slot
    /// controls, already on the bar.
    private func tabMenu(for tab: Tab) -> NSMenu {
        let menu = BrowserPageMenu.menu(for: pageMenuContext(for: tab))
        if !tab.urlCallback && !tab.ephemeralWebData {
            menu.addItem(.separator())
            let surfaceId = tab.surfaceId
            let openInMain = MenuActionItem(title: L10n.string("lx_aside_open_in_main")) {
                _ = LxAppSurface.promoteBrowserAsideTab(surfaceId: surfaceId)
            }
            openInMain.image = NSImage(
                systemSymbolName: "macwindow", accessibilityDescription: nil)?
                .withSymbolConfiguration(.init(pointSize: 13, weight: .regular))
            menu.addItem(openInMain)
        }
        menu.addItem(.separator())
        let surfaceId = tab.surfaceId
        let close = MenuActionItem(title: L10n.string("lx_common_close")) { [weak self] in
            self?.onCloseTab(surfaceId)
        }
        close.image = LxIcon.menuSymbol("icon_close_x")
        menu.addItem(close)
        return menu
    }

    // MARK: - Helpers

    /// Dedup key: compare normalized URLs (ignore trailing slash + fragment).
    static func sameURL(_ a: String, _ b: String) -> Bool {
        normalizeURL(a) == normalizeURL(b)
    }

    private static func normalizeURL(_ raw: String) -> String {
        var s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if let hash = s.firstIndex(of: "#") { s = String(s[..<hash]) }
        if s.hasSuffix("/") { s.removeLast() }
        return s.lowercased()
    }

    private static func shortTitle(for url: String) -> String {
        if let host = URL(string: url)?.host { return host }
        if let u = URL(string: url), u.isFileURL { return u.lastPathComponent }
        return url
    }
}

extension DockedBrowser: NSMenuDelegate {
    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        guard let surfaceId = objc_getAssociatedObject(menu, &AssociatedKeys.surfaceId) as? String,
              let tab = tabs.first(where: { $0.surfaceId == surfaceId }) else { return }
        let built = tabMenu(for: tab)
        for item in built.items {
            built.removeItem(item)
            menu.addItem(item)
        }
    }
}
#endif
