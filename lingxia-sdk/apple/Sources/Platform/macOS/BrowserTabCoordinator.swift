#if os(macOS)
import AppKit
#if !LINGXIA_NO_WEBVIEW
import WebKit
#endif
import os.log
import CLingXiaRustAPI

// MARK: - Host Protocol

@MainActor
protocol BrowserCoordinatorHost: AnyObject {
    /// Container view for browser content (workspaceManager.contentContainer).
    var browserContentContainer: NSView { get }
    /// The window.
    var hostWindow: NSWindow? { get }
    /// Whether the host has an lxapp tab to reveal after browser tabs close.
    var hasOpenTabs: Bool { get }
    /// Whether browser chrome remains usable when the last web tab closes.
    var keepsBrowserRootWithoutTabs: Bool { get }
    /// Whether closing the final browser tab closes the containing window.
    var closesWindowOnLastBrowserTab: Bool { get }
    /// Returns owner (appId, sessionId) for creating a new browser tab.
    func browserOwnerForNewTab() -> (appId: String, sessionId: UInt64)?
    /// Called before a browser tab becomes active. Host should pause current VC.
    func browserWillActivateTab()
    /// Reports the declared main surface that owns the activated tab.
    func browserDidActivateSurface(_ surfaceID: String)
    /// Reports that the last tab owned by a declared main surface closed.
    func browserDidCloseSurface(_ surfaceID: String)
    /// Whether the window's graph lists `tabId` as a main of its own.
    func browserTabHasWindowMain(_ tabId: String) -> Bool
    /// Tab titles, icons or URLs changed; the sidebar re-renders the rows the graph lists.
    func browserTabsDidChange()
    /// Whether the graph has a main besides the active one to show after a dismiss.
    func graphHasFallbackMain() -> Bool
    /// Show/hide the lxapp navigation toolbar.
    func forceHideNavigationToolbar(_ hidden: Bool)
    /// Distance from leading edge needed to clear traffic light buttons.
    func trafficLightClearance() -> CGFloat
    /// Whether sidebar is collapsed.
    func isSidebarCollapsed() -> Bool
    /// Current lxapp WKWebView (for DevTools).
    #if !LINGXIA_NO_WEBVIEW
    func currentLxAppWebView() -> WKWebView?
    #endif
}

// MARK: - BrowserTabCoordinator

@MainActor
final class BrowserTabCoordinator: NSObject {

    enum DeclaredInitialMode {
        case url(String)
        case emptyWorkspace
    }

    private static let log = OSLog(subsystem: "LingXia", category: "BrowserTabCoordinator")
    private static let attachMaxRetry = 5
    private static let attachRetryDelay: TimeInterval = 0.05
    /// 1.5 s at `attachRetryDelay` for a start page's first frame before the tab falls back.
    private static let startViewMaxWaits = 30

    struct Layout {
        static let toolbarHeight: CGFloat = 28
        static let toolbarCenterY: CGFloat = 14
        static let buttonSize: CGFloat = 28
        static let toolbarIconSize: CGFloat = 14
        static let addressBarHeight: CGFloat = 26
        static let buttonLeading: CGFloat = 8
    }

    weak var host: BrowserCoordinatorHost?

    // Tab state
    private(set) var activeTabId: String?
    private(set) var tabIds: [String] = []
    private var tabTitles: [String: String] = [:]
    private var tabFavicons: [String: NSImage] = [:]
    private var tabFaviconRequestOrigins: [String: String] = [:]
    private var lastObservedURLs: [String: String] = [:]
    private var stableTabIds: [String: String] = [:]
    private var declaredSurfaceIds: [String: String] = [:]
    private var retainedNewTabOwner: (appId: String, sessionId: UInt64)?

    /// Tabs whose WebView has been discarded to free memory (Chrome-style).
    /// Their sidebar entry stays; the WebView is recreated on reactivation.
    private var discardedTabs: Set<String> = []
    /// Activation order, least-recently-used first — drives discard ordering.
    private var tabRecency: [String] = []
    /// When each background tab last went inactive — its idle clock.
    private var backgroundedAt: [String: Date] = [:]

    /// Reactive: free background tabs when the system reports memory pressure.
    nonisolated(unsafe) private var memoryPressureSource: DispatchSourceMemoryPressure?
    /// Proactive: periodically free tabs idle longer than `idleDiscardThreshold`,
    /// so memory stays low without waiting for pressure.
    nonisolated(unsafe) private var idleSweepTimer: Timer?
    private var memoryManagementStarted = false
    /// Background-idle time after which a tab is discarded proactively.
    private static let idleDiscardThreshold: TimeInterval = 30 * 60
    /// How often the idle sweep runs.
    private static let idleSweepInterval: TimeInterval = 60
    /// Under a `.warning` pressure event, only discard tabs idle at least this
    /// long (avoid nuking a tab you just switched away from). `.critical`
    /// discards all background tabs.
    private static let warningPressureMinIdle: TimeInterval = 60

    // UI
    private var browserView: NSView?
    let toolbar = LxAppHostThemeLayerView(role: .surfaceBackground)
    private let backButton = NSButton()
    private let forwardButton = NSButton()
    private let refreshButton = NSButton()
    private let addressBarContainer = LxAppHostThemeLayerView(
        role: .foreground,
        alpha: 0.06
    )
    private let addressField = BrowserAddressField()
    /// The browser web UI's actions for the active tab's address (its bookmark button).
    private let actionStack = NSStackView()
    private var addressActions: [BrowserBarAction] = []
    /// Promote the current website to a persistent sidebar shortcut.
    private let pinButton = NSButton()
    /// Open the bookmarks manager without adding sidebar chrome.
    private let bookmarksButton = NSButton()
    /// Per-tab page menu (address-bar actions, pin, copy link, system pages).
    private let menuButton = NSButton()
    private var pageActionsVisible = true
    private let webContainer = NSView()
    /// The web UI's start page, shown over the active tab while it is at its start.
    private struct StartPage {
        let appId: String
        let sessionId: UInt64
        let pageInstanceId: String
        let icon: NSImage?
    }
    nonisolated(unsafe) private var startPage: StartPage?
    private var startPresented = false
    /// The entry page is not a GPU page, or making one failed: a tab at its start shows its blank WebView.
    private var startPageUnavailable = false
    private var startViewWaits = 0
    private var startViewWaitPending = false
    private var compactProjection = false
    private var compactBrowserBar: CompactBrowserBar?
    private var toolbarHeightConstraint: NSLayoutConstraint?
    private var compactBrowserBarHeightConstraint: NSLayoutConstraint?
    nonisolated(unsafe) private var shortcutMonitor: Any?
    #if !LINGXIA_NO_WEBVIEW
    private var activeWebView: WKWebView?
    #endif
    private var backButtonLeadingConstraint: NSLayoutConstraint?
    private var toolbarCenterYConstraints: [NSLayoutConstraint] = []
    /// Tabs the user has interacted with (page click or address navigation).
    private var interactedTabs: Set<String> = []
    nonisolated(unsafe) private var interactionMonitor: Any?

    // KVO
    nonisolated(unsafe) private var titleObservation: NSKeyValueObservation?
    nonisolated(unsafe) private var urlObservation: NSKeyValueObservation?
    nonisolated(unsafe) private var canGoBackObservation: NSKeyValueObservation?
    nonisolated(unsafe) private var canGoForwardObservation: NSKeyValueObservation?
    /// Per-tab title observations kept for *all* tabs, not just the active one.
    /// Only the active webview is attached, so without these a background tab
    /// whose title lands after it's switched away would keep the "New Tab"
    /// placeholder in the sidebar until it's clicked.
    nonisolated(unsafe) private var tabTitleObservations: [String: NSKeyValueObservation] = [:]


    var isActive: Bool { activeTabId != nil }

    /// The declared browser main whose tab is showing, if any.
    var activeDeclaredSurfaceID: String? { activeTabId.flatMap { declaredSurfaceIds[$0] } }

    // MARK: - Lifecycle

    nonisolated func cleanup() {
        // May run from a background-thread deinit. Capture the values, nil the
        // fields, then hop to main for the AppKit monitor removal and the
        // main-scheduled Timer invalidation — never capturing self.
        nonisolated(unsafe) let monitors = [shortcutMonitor, interactionMonitor].compactMap { $0 }
        shortcutMonitor = nil
        interactionMonitor = nil
        nonisolated(unsafe) let timer = idleSweepTimer
        idleSweepTimer = nil
        memoryPressureSource?.cancel()
        memoryPressureSource = nil
        titleObservation?.invalidate()
        urlObservation?.invalidate()
        canGoBackObservation?.invalidate()
        canGoForwardObservation?.invalidate()
        tabTitleObservations.values.forEach { $0.invalidate() }
        tabTitleObservations.removeAll()
        let startPageKey = startPage.map { ($0.appId, $0.sessionId, $0.pageInstanceId) }
        startPage = nil

        let finish = { @Sendable in
            monitors.forEach { NSEvent.removeMonitor($0) }
            timer?.invalidate()
            if let (appId, sessionId, pageInstanceId) = startPageKey {
                MainActor.assumeIsolated {
                    GpuPageMount.detach(GpuPageMount.view(appId: appId, sessionId: sessionId, pageInstanceId: pageInstanceId))
                }
                _ = disposePageInstance(pageInstanceId, "programmatic")
            }
        }
        if Thread.isMainThread {
            finish()
        } else {
            DispatchQueue.main.async(execute: finish)
        }
    }

    /// Observe a tab's title for as long as the tab exists (independent of which
    /// tab is currently attached), so the sidebar label follows background tabs.
    /// The tab's webview may not exist yet right after open, so retry briefly.
    private func ensureTitleObservation(for id: String, attempt: Int = 0) {
        #if !LINGXIA_NO_WEBVIEW
        guard tabIds.contains(id), tabTitleObservations[id] == nil else { return }
        guard let webView = findWebView(for: id) else {
            if attempt < Self.attachMaxRetry {
                DispatchQueue.main.asyncAfter(deadline: .now() + Self.attachRetryDelay) { [weak self] in
                    self?.ensureTitleObservation(for: id, attempt: attempt + 1)
                }
            }
            return
        }
        tabTitleObservations[id] = webView.observe(\.title, options: [.initial, .new]) { [weak self] webView, _ in
            Task { @MainActor in
                guard let self, self.tabIds.contains(id) else { return }
                let title = (webView.title ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                guard !title.isEmpty else { return }
                self.handleTitleChanged(id: id, title: title)
            }
        }
        #endif
    }

    /// Deactivate browser UI (called when switching to an lxapp tab). Idempotent.
    func deactivate() {
        let previous = activeTabId
        compactBrowserBar?.dismissTabSwitcher()
        clearWebViewAttachment()
        hideBrowserView()
        guard let previous else {
            host?.forceHideNavigationToolbar(false)
            return
        }
        // The browser is leaving the foreground — start the idle clock for the
        // tab that was active, so it isn't treated as infinitely idle and
        // discarded prematurely on the next pressure event / sweep.
        backgroundedAt[previous] = Date()
        // No browser tab is visible while an lxapp owns the foreground. Clear
        // core active state so critical pressure can reclaim this last tab too.
        browserTabDeactivate()
        activeTabId = nil
        host?.forceHideNavigationToolbar(false)
        refreshCompactBrowserBar()
    }

    func syncToolbarCenterY(_ centerY: CGFloat) {
        toolbarCenterYConstraints.forEach { $0.constant = centerY }
    }

    func syncToolbarLeading(collapsed: Bool, animated: Bool) {
        let targetLeading = Layout.buttonLeading
        if animated {
            backButtonLeadingConstraint?.animator().constant = targetLeading
        } else {
            backButtonLeadingConstraint?.constant = targetLeading
        }
    }

    /// Project browser chrome from the shared shell size class. Main Web tabs
    /// use the two-row compact browser bar; an aside uses its one-row variant.
    func setCompactProjection(_ compact: Bool) {
        compactProjection = compact
        dockedBrowser?.setCompactProjection(compact)
        applyCompactProjection()
    }

    // MARK: - Public Tab Operations

    @discardableResult
    func openDeclaredMain(surfaceID: String, mode: DeclaredInitialMode) -> Bool {
        let stableTabID = Self.declaredStableTabID(surfaceID)
        switch mode {
        case .url(let url):
            return addTabWithURL(
                url,
                stableTabId: stableTabID,
                declaredSurfaceID: surfaceID
            ) != nil
        case .emptyWorkspace:
            return addTabWithURL(
                "about:blank",
                stableTabId: stableTabID,
                declaredSurfaceID: surfaceID
            ) != nil
        }
    }

    /// The user's New Tab: the start page over it takes focus.
    func addTab() {
        addTabWithURL("about:blank", userNewTab: true)
    }

    func openBrowserLocalSettings() {
        openBrowserLocalNavigation(.settings)
    }

    /// Open the bookmarks manager page (the archive; pins are its subset).
    func openBookmarks() {
        openBrowserLocalNavigation(.bookmarks)
    }

    func openHistory() {
        openBrowserLocalNavigation(.history)
    }

    func openBrowserLocalClearSiteData(tabId: String) {
        let navigation = BrowserLocalNavigation.clearSiteData(tabID: tabIdString(tabId))
        openBrowserLocalNavigation(navigation)
    }

    /// Open a pinned site: focus an existing tab with the same URL (Arc pinned
    /// semantics — one entity, click activates) or open a fresh tab.
    func openSite(url: String) {
        let target = normalizedSiteURL(url)
        if let existing = tabIds.first(where: {
            normalizedSiteURL(lastObservedURLs[$0] ?? "") == target
        }) {
            selectTab(id: existing)
            return
        }
        addTabWithURL(url)
    }

    private func normalizedSiteURL(_ raw: String) -> String {
        SidebarSiteUrl.normalize(raw)
    }

    func selectTab(id: String) {
        switchToTab(id: id)
    }

    func closeTab(id: String, notifyDeclaredSurfaceClose: Bool = true) {
        guard tabIds.contains(id) else { return }
        defer { refreshCompactBrowserBar() }

        // A direct web Runner has no workspace once its target tab closes.
        // Window teardown owns the tab cleanup through the Runner close hook.
        if tabIds.count == 1,
           host?.hasOpenTabs == false,
           host?.keepsBrowserRootWithoutTabs != true,
           host?.closesWindowOnLastBrowserTab == true {
            host?.hostWindow?.close()
            return
        }

        guard let removed = removeTabState(id: id, closeCoreTab: true) else { return }
        let declaredSurfaceID = removed.declaredSurfaceID

        if let declaredSurfaceID,
           !declaredSurfaceIds.values.contains(declaredSurfaceID) {
            if activeTabId == nil && tabIds.isEmpty {
                hideBrowserView()
                host?.forceHideNavigationToolbar(false)
            }
            if notifyDeclaredSurfaceClose {
                host?.browserDidCloseSurface(declaredSurfaceID)
            }
            host?.browserTabsDidChange()
            return
        }

        presentNextTab(after: removed)
        host?.browserTabsDidChange()
    }

    /// The active tab left. A window main's successor is the graph's choice, which the layout
    /// pass already shows; a declared main shows its next tab; a tab without a main the last one.
    private func presentNextTab(after removed: RemovedTab) {
        guard removed.wasActive, activeTabId == nil, !removed.hadWindowMain else { return }
        if let next = tabIds.last(where: { declaredSurfaceIds[$0] == removed.declaredSurfaceID }) {
            switchToTab(id: next)
        } else {
            hideBrowserView()
            host?.forceHideNavigationToolbar(false)
        }
    }

    /// Move a main-area tab into the side panel without reloading it: the main
    /// browser lets go of the tab (a neighbour takes its place) before the
    /// side panel takes the same WebView over. A tab backing a declared main
    /// stays put. On refusal the tab is shown in the main browser again.
    @discardableResult
    func moveTabToSidePanel(id: String) -> Bool {
        guard tabIds.contains(id), declaredSurfaceIds[id] == nil else { return false }
        guard let removed = removeTabState(id: id, closeCoreTab: false) else { return false }
        presentNextTab(after: removed)
        // The core drops the tab's main as it docks it; the layout pass shows the successor.
        let moved = !moveBrowserTabToSidePanel(tabIdString(id)).toString().isEmpty
        if !moved {
            presentInternalBrowserTab(id: id)
        }
        host?.browserTabsDidChange()
        refreshCompactBrowserBar()
        return moved
    }

    /// Reconcile shell-owned browser chrome after the Rust tab registry changes
    /// through another control path (for example lxdev automation). Shell-originated
    /// mutations also emit this callback, but arrive after local state was updated
    /// and therefore collapse to a no-op.
    func synchronizeTabsFromCore() {
        applyStartPresentation()
        applyErrorPage()
        let data = Data(browserTabIdsJson().toString().utf8)
        guard let coreTabIDs = try? JSONDecoder().decode([String].self, from: data) else {
            return
        }
        let coreTabSet = Set(coreTabIDs)
        let removedTabIDs = tabIds.filter { !coreTabSet.contains($0) }
        guard !removedTabIDs.isEmpty else { return }

        var removedActive: RemovedTab?
        var removedSurfaceIDs = Set<String>()
        for id in removedTabIDs {
            guard let removed = removeTabState(id: id, closeCoreTab: false) else { continue }
            if let surfaceID = removed.declaredSurfaceID {
                removedSurfaceIDs.insert(surfaceID)
            }
            if removed.wasActive {
                removedActive = removed
            }
        }

        for surfaceID in removedSurfaceIDs
            where !declaredSurfaceIds.values.contains(surfaceID) {
            host?.browserDidCloseSurface(surfaceID)
        }

        if let removedActive {
            presentNextTab(after: removedActive)
        }

        host?.browserTabsDidChange()
        refreshCompactBrowserBar()
    }

    private struct RemovedTab {
        let declaredSurfaceID: String?
        let wasActive: Bool
        let hadWindowMain: Bool
    }

    /// Forget one tab from native projection. Core-owned close notifications use
    /// the same teardown as shell clicks but skip the already-completed Rust close.
    private func removeTabState(id: String, closeCoreTab: Bool) -> RemovedTab? {
        guard let index = tabIds.firstIndex(of: id) else { return nil }
        let wasActive = activeTabId == id
        let declaredSurfaceID = declaredSurfaceIds[id]
        let hadWindowMain = host?.browserTabHasWindowMain(id) ?? false

        // Detach before Rust destroys its WebView to avoid releasing an attached
        // AppKit view. Out-of-band closes have already destroyed core state, but
        // clearing the stale native reference is still required.
        if wasActive {
            clearWebViewAttachment()
        }
        tabTitleObservations.removeValue(forKey: id)?.invalidate()
        tabTitles.removeValue(forKey: id)
        tabFavicons.removeValue(forKey: id)
        tabFaviconRequestOrigins.removeValue(forKey: id)
        lastObservedURLs.removeValue(forKey: id)
        stableTabIds = stableTabIds.filter { $0.value != id }
        declaredSurfaceIds.removeValue(forKey: id)
        interactedTabs.remove(id)
        discardedTabs.remove(id)
        tabRecency.removeAll { $0 == id }
        backgroundedAt.removeValue(forKey: id)
        tabIds.remove(at: index)
        // Cleared first: the core close commits the graph, whose layout pass may show the
        // successor tab right away.
        if wasActive {
            activeTabId = nil
        }
        if closeCoreTab {
            _ = browserTabClose(tabIdString(id))
        }
        return RemovedTab(
            declaredSurfaceID: declaredSurfaceID,
            wasActive: wasActive,
            hadWindowMain: hadWindowMain
        )
    }

    func closeDeclaredSurface(_ surfaceID: String) {
        let ownedTabIDs = tabIds.filter { declaredSurfaceIds[$0] == surfaceID }
        for tabID in ownedTabIDs {
            closeTab(id: tabID, notifyDeclaredSurfaceClose: false)
        }
    }

    func closeOtherTabs(keeping id: String) {
        guard tabIds.contains(id) else { return }
        for tabId in tabIds.filter({ $0 != id }) {
            closeTab(id: tabId)
        }
    }

    func closeTabsBelow(id: String) {
        guard let index = tabIds.firstIndex(of: id),
              index < tabIds.index(before: tabIds.endIndex) else { return }
        for tabId in Array(tabIds[tabIds.index(after: index)...]) {
            closeTab(id: tabId)
        }
    }

    func closeAllTabs(notifyRust: Bool = true) {
        if notifyRust {
            for id in tabIds {
                _ = browserTabClose(tabIdString(id))
            }
        }
        clearWebViewAttachment()
        tabIds.removeAll()
        tabTitles.removeAll()
        tabFavicons.removeAll()
        tabFaviconRequestOrigins.removeAll()
        lastObservedURLs.removeAll()
        stableTabIds.removeAll()
        declaredSurfaceIds.removeAll()
        discardedTabs.removeAll()
        tabRecency.removeAll()
        backgroundedAt.removeAll()
        activeTabId = nil
        hideBrowserView()
        host?.browserTabsDidChange()
        refreshCompactBrowserBar()
    }

    func presentInternalBrowserTab(id: String) {
        if let owner = host?.browserOwnerForNewTab() {
            retainedNewTabOwner = owner
        }
        if !tabIds.contains(id) {
            tabIds.append(id)
        }
        ensureTitleObservation(for: id)
        switchToTab(id: id)
    }

    /// The single multi-tab browser aside panel for this window (nil when none is
    /// open). Every web-aside surface node is a tab in here — the panel is NOT
    /// entered into `tabIds` / the sidebar and never becomes a switchable main
    /// tab. Owned here so a second `openSurface({url,as:'aside'})` adds a tab
    /// rather than docking a second browser.
    private var dockedBrowser: DockedBrowser?

    /// Open `url` as a tab in the browser aside, creating the panel on first use.
    /// Returns the panel plus `isNew` (true only when it was just created, so the
    /// caller docks `panel.containerView`). `onCloseTab(surfaceId)` fires when a
    /// tab's X is clicked; `onCloseAside` when the whole aside is dismissed.
    /// Returns nil if there is no active session or the tab could not be created.
    func openDockedAsideTab(
        surfaceId: String,
        url: String,
        adoptedBrowserTabId: String? = nil,
        onCloseTab: @escaping (String) -> Void,
        onCloseAside: @escaping () -> Void
    ) -> (browser: DockedBrowser, isNew: Bool)? {
        if let existing = dockedBrowser {
            if existing.addOrFocusTab(
                surfaceId: surfaceId,
                url: url,
                adoptedBrowserTabId: adoptedBrowserTabId) {
                return (existing, false)
            }
            // Stale panel reference (e.g. torn down without clearing): drop it
            // and rebuild below instead of failing every future aside.
            LXLog.error("docked browser reference was stale; rebuilding", category: "BrowserTabCoordinator")
            existing.tearDown()
            dockedBrowser = nil
        }
        guard let owner = host?.browserOwnerForNewTab() else {
            LXLog.error("Cannot create docked browser without active lxapp session", category: "BrowserTabCoordinator")
            return nil
        }
        guard let browser = DockedBrowser(
            owner: owner,
            surfaceId: surfaceId,
            url: url,
            adoptedBrowserTabId: adoptedBrowserTabId,
            onCloseTab: onCloseTab,
            onCloseAside: onCloseAside
        ) else { return nil }
        browser.setCompactProjection(compactProjection)
        dockedBrowser = browser
        return (browser, true)
    }

    /// The live browser aside panel, if any (for tab removal / re-anchoring).
    var activeDockedBrowser: DockedBrowser? { dockedBrowser }

    /// Drop the panel reference after its last tab closed and it was torn down.
    func clearDockedBrowser() {
        dockedBrowser = nil
    }

    #if !LINGXIA_NO_WEBVIEW
    private func attachedWebViewForNativeInput(tabId: String) -> WKWebView? {
        let id = tabIdString(tabId)
        guard !id.isEmpty else { return nil }
        if activeTabId != id {
            presentInternalBrowserTab(id: id)
        }

        guard let webView = findWebView(for: id), let window = webView.window else {
            return nil
        }
        if webView.superview !== webContainer, !webView.fillsScreen {
            attachWebViewToContainer(webView)
            activeWebView = webView
            observeActiveWebView(webView)
        }
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(webView)
        return webView
    }
    #endif

    func prepareNativeInput(tabId: String) -> Bool {
        #if !LINGXIA_NO_WEBVIEW
        // A docked aside browser owns its webview in the aside panel. Focus it in
        // place rather than relocating the tab into the main browser area (which
        // would empty the aside).
        if let docked = dockedBrowser, docked.containsBrowserTab(tabIdString(tabId)) {
            return docked.focusForInput(browserTabId: tabIdString(tabId))
        }
        return attachedWebViewForNativeInput(tabId: tabId) != nil
        #else
        return false
        #endif
    }

    @MainActor
    func consumeSelfTargetNavigationInActiveBrowserTab(urlString: String) -> Bool {
        #if !LINGXIA_NO_WEBVIEW
        guard activeTabId != nil else { return false }
        guard let webView = activeWebView else { return false }
        let trimmed = urlString.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !displayableURL(trimmed).isEmpty else { return true }
        if webView.url?.absoluteString == trimmed { return true }
        return openAddressInActiveTab(trimmed)
        #else
        return false
        #endif
    }

    // MARK: - DevTools

    /// WebKit has no public API that opens the Web Inspector, and adds
    /// Inspect Element to the context menu only through private API. Every
    /// page is `isInspectable`, so Safari's Develop menu opens it; there is
    /// nothing to toggle.
    func toggleActiveDevTools() -> Bool {
        false
    }

    // MARK: - WebView Management

    #if !LINGXIA_NO_WEBVIEW
    private func findWebView(for id: String) -> WKWebView? {
        WebViewManager.browserTabWebView(tabId: tabIdString(id))
    }

    private func attachWebViewToContainer(_ webView: WKWebView) {
        guard !webView.fillsScreen else { return }
        let constraintsToDeactivate = webContainer.constraints.filter { constraint in
            constraint.firstItem as AnyObject === webView || constraint.secondItem as AnyObject === webView
        }
        if !constraintsToDeactivate.isEmpty {
            NSLayoutConstraint.deactivate(constraintsToDeactivate)
        }

        if webView.superview !== webContainer {
            webView.removeFromSuperview()
            webContainer.addSubview(webView)
        }

        // WebKit's attached inspector on macOS does not reliably handle Auto Layout-managed WKWebViews.
        webView.translatesAutoresizingMaskIntoConstraints = true
        webView.autoresizingMask = [.width, .height]
        webView.frame = webContainer.bounds
        webView.setFrameSize(webContainer.bounds.size)

        webContainer.needsLayout = true
        webContainer.layoutSubtreeIfNeeded()
        webView.needsLayout = true
        webView.layoutSubtreeIfNeeded()
        webView.resumeWebView()
    }

    private func observeActiveWebView(_ webView: WKWebView) {
        titleObservation?.invalidate()
        urlObservation?.invalidate()
        canGoBackObservation?.invalidate()
        canGoForwardObservation?.invalidate()

        // .initial: by attach time the page often already has a title/URL —
        // a change-only observation would leave the sidebar stuck on "New Tab".
        titleObservation = webView.observe(\.title, options: [.initial, .new]) { [weak self] webView, _ in
            Task { @MainActor in
                guard let self, let activeId = self.activeTabId else { return }
                let title = (webView.title ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                if !title.isEmpty {
                    self.handleTitleChanged(id: activeId, title: title)
                }
            }
        }

        urlObservation = webView.observe(\.url, options: [.initial, .new]) { [weak self] webView, _ in
            Task { @MainActor in
                guard let self, let activeId = self.activeTabId else { return }
                let rawURL = self.logicalURL(
                    for: activeId,
                    webViewURL: webView.url?.absoluteString
                )
                let previousURL = self.lastObservedURLs[activeId]
                self.syncAddressField(rawURL)
                self.updatePageSaveButtons(for: rawURL)
                self.lastObservedURLs[activeId] = rawURL
                self.applyStartPresentation()
                guard previousURL != rawURL else { return }
                if let origin = webView.url.flatMap({ self.faviconRequestOrigin(for: $0) }) {
                    if origin != self.tabFaviconRequestOrigins[activeId] {
                        self.tabFavicons.removeValue(forKey: activeId)
                        self.tabFaviconRequestOrigins[activeId] = origin
                    }
                    if self.tabFavicons[activeId] == nil {
                        self.fetchFavicon(for: origin, tabId: activeId, webView: webView)
                    }
                }
                self.host?.browserTabsDidChange()
            }
        }

        canGoBackObservation = webView.observe(\.canGoBack, options: [.new]) { [weak self] _, _ in
            Task { @MainActor in
                guard let self else { return }
                self.updateBackButtonState(canGoBack: self.hasPageBefore)
            }
        }

        canGoForwardObservation = webView.observe(\.canGoForward, options: [.new]) { [weak self] webView, _ in
            Task { @MainActor in
                self?.updateForwardButtonState(canGoForward: webView.canGoForward)
            }
        }
    }
    #endif

    private func clearWebViewAttachment() {
        titleObservation?.invalidate()
        urlObservation?.invalidate()
        canGoBackObservation?.invalidate()
        canGoForwardObservation?.invalidate()
        titleObservation = nil
        urlObservation = nil
        canGoBackObservation = nil
        canGoForwardObservation = nil
        #if !LINGXIA_NO_WEBVIEW
        activeWebView?.leaveScreen()
        activeWebView?.removeFromSuperview()
        activeWebView = nil
        #endif
        updateBackButtonState(canGoBack: false)
        updateForwardButtonState(canGoForward: false)
    }

    // MARK: - Internal Tab Operations

    private func openBrowserLocalNavigation(_ navigation: BrowserLocalNavigation) {
        if !openBrowserSystemPage(navigation.page, navigation.queryJSON) {
            LXLog.error(
                "Failed to open browser system page \(navigation.page)",
                category: "BrowserTabCoordinator"
            )
        }
    }

    @discardableResult
    private func addTabWithURL(
        _ url: String,
        stableTabId: String? = nil,
        declaredSurfaceID: String? = nil,
        userNewTab: Bool = false
    ) -> String? {
        let owner = host?.browserOwnerForNewTab()
            ?? (host?.keepsBrowserRootWithoutTabs == true ? retainedNewTabOwner : nil)
        guard let owner else {
            LXLog.error("Cannot create browser tab without active lxapp session", category: "BrowserTabCoordinator")
            return nil
        }
        retainedNewTabOwner = owner

        let normalizedStableTabId = stableTabId?
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let requestedStableTabId = normalizedStableTabId?.isEmpty == false ? normalizedStableTabId : nil
        let requestedURL = url.trimmingCharacters(in: .whitespacesAndNewlines)
        // A tab added inside a declared browser main's workspace is one of its tabs.
        let declared = declaredSurfaceID ?? activeTabId.flatMap { declaredSurfaceIds[$0] }

        if let requestedStableTabId,
           let existingTabId = stableTabIds[requestedStableTabId],
           tabIds.contains(existingTabId),
           lastObservedURLs[existingTabId] == requestedURL {
            if let declared {
                declaredSurfaceIds[existingTabId] = declared
            }
            presentInternalBrowserTab(id: existingTabId)
            return existingTabId
        }

        let openedTab = if declared != nil {
            openDeclaredBrowserMainTab(owner.appId, owner.sessionId, url, requestedStableTabId ?? "")
        } else if let requestedStableTabId {
            openBrowserTabWithId(owner.appId, owner.sessionId, url, requestedStableTabId)
        } else if userNewTab {
            openUserNewBrowserTab(owner.appId, owner.sessionId)
        } else {
            openBrowserTab(owner.appId, owner.sessionId, url)
        }

        guard let openedTab else {
            LXLog.error(
                "openBrowserTab failed for \(owner.appId)/\(owner.sessionId) url=\(LXLog.loggableURL(url)) stableTabId=\(requestedStableTabId ?? "")",
                category: "BrowserTabCoordinator"
            )
            return nil
        }

        let tabId = tabIdString(openedTab.toString())
        guard !tabId.isEmpty else {
            LXLog.error("openBrowserTab returned empty tab id", category: "BrowserTabCoordinator")
            return nil
        }

        if let requestedStableTabId {
            stableTabIds[requestedStableTabId] = tabId
        }
        if let declared {
            declaredSurfaceIds[tabId] = declared
        }
        if !requestedURL.isEmpty {
            lastObservedURLs[tabId] = requestedURL
        }
        presentInternalBrowserTab(id: tabId)
        return tabId
    }

    private func switchToTab(id: String) {
        guard tabIds.contains(id) else { return }
        if activeTabId == id {
            refreshCompactBrowserBar()
            return
        }

        startMemoryManagementIfNeeded()

        // If the tab was discarded to save memory, recreate its WebView and
        // reload the saved URL before attaching (reactivate also marks it
        // active in Rust); otherwise sync the Rust-side active tab so a
        // previously-active live tab can be discarded once it's in the
        // background.
        if discardedTabs.remove(id) != nil {
            guard browserTabReactivate(tabIdString(id)) else {
                discardedTabs.insert(id)
                // Keep the previous tab attached and active so another click
                // can retry recreation immediately instead of hitting the
                // active-tab early return above with no WebView to present.
                LXLog.error(
                    "Failed to reactivate discarded browser tab \(id)",
                    category: "BrowserTabCoordinator"
                )
                return
            }
        } else {
            // Selects the tab's main too; that layout pass presents this tab (re-entering
            // here), so stop when it already has.
            browserTabActivate(tabIdString(id))
        }
        guard activeTabId != id else { return }

        host?.browserWillActivateTab()
        clearWebViewAttachment()

        // The tab we're leaving starts its background idle clock now.
        if let previous = activeTabId {
            backgroundedAt[previous] = Date()
        }

        activeTabId = id
        if let surfaceID = declaredSurfaceIds[id] {
            host?.browserDidActivateSurface(surfaceID)
        }
        backgroundedAt.removeValue(forKey: id)
        touchRecency(id)

        host?.browserTabsDidChange()
        host?.forceHideNavigationToolbar(true)

        showBrowserView()
        addressField.stringValue = ""
        updatePageSaveButtons(for: nil)
        // An aside tab hides the address bar (self chrome otherwise unchanged).
        addressBarContainer.isHidden = browserTabIsAside(tabIdString(id))
        updateBackButtonState(canGoBack: false)

        attachWebView(for: id, attempt: 0)
        refreshCompactBrowserBar()
    }

    /// Move `id` to the most-recently-used position.
    private func touchRecency(_ id: String) {
        tabRecency.removeAll { $0 == id }
        tabRecency.append(id)
    }

    private static func declaredStableTabID(_ surfaceID: String) -> String {
        var hash: UInt64 = 0xcbf29ce484222325
        for byte in surfaceID.utf8 {
            hash ^= UInt64(byte)
            hash &*= 0x100000001b3
        }
        return String(format: "surface-%016llx", hash)
    }

    // MARK: - Adaptive memory management (no fixed tab cap)

    private func startMemoryManagementIfNeeded() {
        guard !memoryManagementStarted else { return }
        memoryManagementStarted = true

        // Reactive: discard background tabs when the system is under memory
        // pressure. `.critical` frees everything in the background; `.warning`
        // frees only tabs that have been idle for a bit.
        let source = DispatchSource.makeMemoryPressureSource(
            eventMask: [.warning, .critical], queue: .main)
        source.setEventHandler { [weak self] in
            guard let self else { return }
            let minIdle: TimeInterval =
                source.data.contains(.critical) ? 0 : Self.warningPressureMinIdle
            self.discardBackgroundTabs(minIdle: minIdle)
        }
        source.resume()
        memoryPressureSource = source

        // Proactive: sweep idle tabs so memory stays low before pressure hits.
        let idleDiscardThreshold = Self.idleDiscardThreshold
        let timer = Timer.scheduledTimer(
            withTimeInterval: Self.idleSweepInterval, repeats: true
        ) { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.discardBackgroundTabs(minIdle: idleDiscardThreshold)
            }
        }
        timer.tolerance = Self.idleSweepInterval / 2
        idleSweepTimer = timer
    }

    /// Discard every background tab idle at least `minIdle` seconds (LRU order),
    /// keeping its sidebar entry. The active tab and protected tabs are spared.
    private func discardBackgroundTabs(minIdle: TimeInterval) {
        let now = Date()
        let candidates = tabRecency.filter { id in
            id != activeTabId
                && tabIds.contains(id)
                && !discardedTabs.contains(id)
                && !isProtectedFromDiscard(id)
                && now.timeIntervalSince(backgroundedAt[id] ?? .distantPast) >= minIdle
        }
        var changed = false
        for id in candidates {
            if browserTabDiscard(tabIdString(id)) {
                discardedTabs.insert(id)
                changed = true
            }
        }
        if changed {
            host?.browserTabsDidChange()
        }
    }

    /// Tabs that must never be discarded. The active tab is already excluded by
    /// the callers; this is the hook for audio-playing / pinned tabs.
    private func isProtectedFromDiscard(_ id: String) -> Bool {
        false
    }

    /// Manually discard a specific background tab (e.g. from a context menu).
    func discardTab(id: String) {
        guard tabIds.contains(id), id != activeTabId, !discardedTabs.contains(id) else { return }
        if browserTabDiscard(tabIdString(id)) {
            discardedTabs.insert(id)
            host?.browserTabsDidChange()
        }
    }

    private func attachWebView(for tabId: String, attempt: Int) {
        #if !LINGXIA_NO_WEBVIEW
        guard activeTabId == tabId else { return }

        if let webView = findWebView(for: tabId) {
            if #available(macOS 13.3, *) {
                webView.isInspectable = true
            }
            showBrowserView()
            attachWebViewToContainer(webView)
            activeWebView = webView
            BrowserTabZoom.restore(webView)
            observeActiveWebView(webView)
            addressField.stringValue = displayableURL(
                logicalURL(for: tabId, webViewURL: webView.url?.absoluteString)
            )
            updateBackButtonState(canGoBack: hasPageBefore)
            applyStartPresentation()
            return
        }

        guard attempt < Self.attachMaxRetry else {
            LXLog.error("Failed to attach browser webview after \(attempt) retries for tab=\(tabIdString(tabId))",
                        category: "BrowserTabCoordinator")
            if activeTabId == tabId {
                clearWebViewAttachment()
                hideBrowserView()
                activeTabId = nil
                host?.forceHideNavigationToolbar(false)
                host?.browserTabsDidChange()
            }
            return
        }

        DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { [weak self] in
            self?.attachWebView(for: tabId, attempt: attempt + 1)
        }
        #endif
    }

    // MARK: - Navigation Actions

    @objc private func backClicked() {
        #if !LINGXIA_NO_WEBVIEW
        guard let webView = activeWebView, let activeTabId else { return }
        webView.goBack(inTab: tabIdString(activeTabId))
        syncAddressFieldSoon(for: webView)
        #endif
    }

    @objc private func forwardClicked() {
        #if !LINGXIA_NO_WEBVIEW
        guard let webView = activeWebView, webView.canGoForward else { return }
        webView.goForward()
        syncAddressFieldSoon(for: webView)
        #endif
    }

    @objc private func refreshClicked() {
        #if !LINGXIA_NO_WEBVIEW
        guard activeWebView != nil, let activeTabId else { return }
        _ = browserTabReload(tabIdString(activeTabId))
        #endif
    }

    // MARK: - Page menu / bookmarks

    /// The active tab's real page URL (empty for hidden startup pages).
    private func activePageURL() -> String {
        #if !LINGXIA_NO_WEBVIEW
        guard let activeId = activeTabId else { return "" }
        let raw = logicalURL(for: activeId, webViewURL: activeWebView?.url?.absoluteString)
        return BrowserPageMenu.isPageActionable(raw) ? raw : ""
        #else
        return ""
        #endif
    }

    private func activePageTitle() -> String {
        #if !LINGXIA_NO_WEBVIEW
        guard let activeId = activeTabId else { return "" }
        let title = (activeWebView?.title ?? tabTitles[activeId] ?? "")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        return title
        #else
        return ""
        #endif
    }

    /// Sync the address-bar actions and the sidebar pin button with the page shown.
    private func updatePageSaveButtons(for url: String?) {
        updateAddressActions(for: url)
        guard pageActionsVisible else {
            pinButton.isHidden = true
            return
        }
        let raw = url ?? ""
        guard BrowserPageMenu.isWebPage(raw) else {
            pinButton.isHidden = true
            return
        }
        pinButton.isHidden = false
        let pinned = browserSiteIsPinned(raw)
        pinButton.image = LxIcon.image(
            named: pinned ? "icon_pin_filled" : "icon_pin",
            size: CGSize(width: 16, height: 16)
        )
        pinButton.contentTintColor = pinned
            ? LxAppHostTheme.accent
            : LxAppHostTheme.mutedForeground
        pinButton.toolTip = L10n.string(pinned ? "lx_browser_unpin" : "lx_browser_pin_to_sidebar")
        pinButton.setAccessibleName(pinButton.toolTip ?? "")
    }

    /// Draws the actions the web UI set for the active tab while it shows `url`.
    private func updateAddressActions(for url: String?) {
        let raw = url ?? ""
        var actions: [BrowserBarAction] = []
        if pageActionsVisible, let activeId = activeTabId, BrowserPageMenu.isWebPage(raw) {
            actions = BrowserBarAction.decode(
                browserAddressBarActions(tabIdString(activeId), raw).toString()
            )
        }
        guard actions != addressActions || actionStack.arrangedSubviews.count != actions.count else {
            return
        }
        addressActions = actions
        for view in actionStack.arrangedSubviews {
            view.removeFromSuperview()
        }
        for (index, action) in actions.enumerated() {
            let button = NSButton()
            button.translatesAutoresizingMaskIntoConstraints = false
            button.title = ""
            button.isBordered = false
            button.bezelStyle = .regularSquare
            button.imagePosition = .imageOnly
            button.imageScaling = .scaleProportionallyDown
            button.image = LxIcon.menuImage(fromPath: action.icon)
            button.contentTintColor = action.selected
                ? LxAppHostTheme.accent
                : LxAppHostTheme.mutedForeground
            button.toolTip = action.label
            button.setAccessibleName(action.label)
            button.tag = index
            button.target = self
            button.action = #selector(addressActionClicked(_:))
            NSLayoutConstraint.activate([
                button.widthAnchor.constraint(equalToConstant: 20),
                button.heightAnchor.constraint(equalToConstant: 20),
            ])
            actionStack.addArrangedSubview(button)
        }
    }

    /// The web UI changed the active tab's actions.
    func refreshAddressBarActions() {
        #if !LINGXIA_NO_WEBVIEW
        guard let activeId = activeTabId else { return }
        updateAddressActions(for: logicalURL(
            for: activeId,
            webViewURL: activeWebView?.url?.absoluteString
        ))
        #endif
    }

    /// Reports the press; the web UI answers by sending the actions again.
    private func pressAddressAction(_ id: String) {
        guard let activeId = activeTabId else { return }
        _ = browserPressAddressBarAction(tabIdString(activeId), id, activePageURL())
    }

    @objc private func addressActionClicked(_ sender: NSButton) {
        guard addressActions.indices.contains(sender.tag) else { return }
        pressAddressAction(addressActions[sender.tag].id)
    }

    /// Re-derive pin state after an external mutation (webui page, sidebar tile menu).
    func refreshPageSaveButtons() {
        #if !LINGXIA_NO_WEBVIEW
        guard let activeId = activeTabId else { return }
        updatePageSaveButtons(for: logicalURL(
            for: activeId,
            webViewURL: activeWebView?.url?.absoluteString
        ))
        #endif
    }

    func setPageActionsVisible(_ visible: Bool) {
        pageActionsVisible = visible
        actionStack.isHidden = !visible
        pinButton.isHidden = !visible
        bookmarksButton.isHidden = !visible || !showsBookmarksManager
        menuButton.isHidden = !visible
    }

    private func toggleActivePin() {
        let url = activePageURL()
        guard BrowserPageMenu.isWebPage(url) else { return }
        if browserSiteIsPinned(url) {
            _ = browserSiteUnpinUrl(url)
        } else {
            if browserSitePin(url, activePageTitle()) == -1 {
                showShellPinLimitAlert()
            }
        }
        updatePageSaveButtons(for: url)
    }

    @objc private func pinClicked() {
        toggleActivePin()
    }

    /// The toolbar's manager button opens the Bookmarks system page.
    private var showsBookmarksManager: Bool {
        browserSystemPagesEnabled()
    }

    @objc private func bookmarksClicked() {
        openBookmarks()
    }

    @objc private func menuClicked() {
        let url = activePageURL()
        var context = BrowserPageMenu.Context(
            url: url,
            title: activePageTitle(),
            toastHost: webContainer,
            addressActions: addressActions,
            onAddressAction: { [weak self] id in
                self?.pressAddressAction(id)
            },
            onPinChanged: { [weak self] in
                self?.updatePageSaveButtons(for: url)
            }
        )
        // Bookmarks, History, Settings and site data are the browser's system pages.
        if browserSystemPagesEnabled() {
            context.onOpenBookmarks = { [weak self] in
                self?.openBookmarks()
            }
            context.onOpenHistory = { [weak self] in
                self?.openHistory()
            }
            context.onOpenSettings = { [weak self] in
                self?.openBrowserLocalSettings()
            }
            context.onClearSiteData = { [weak self] in
                guard let self, let tabId = self.activeTabId else { return }
                self.openBrowserLocalClearSiteData(tabId: tabId)
            }
        }
        let menu = BrowserPageMenu.menu(for: context)
        menu.popUp(
            positioning: nil,
            at: NSPoint(x: menuButton.bounds.minX, y: menuButton.bounds.maxY + 6),
            in: menuButton
        )
    }

    /// Browser-scope keyboard shortcuts (active only while a browser tab is
    /// frontmost): ⌘ plus an address-bar action's key presses it, ⌘Y opens
    /// history, ⇧⌘C copies the link, ⌘+, ⌘- and ⌘0 zoom the page from the address bar too.
    private func handleShortcut(_ event: NSEvent) -> Bool {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        let key = event.charactersIgnoringModifiers?.lowercased()
        if flags == [.command, .shift], key == "t" {
            return !browserReopenClosedTab().toString().isEmpty
        }
        guard activeTabId != nil else { return false }
        if flags == [.command], let key,
           let action = addressActions.first(where: { $0.key == key })
        {
            pressAddressAction(action.id)
            return true
        }
        #if !LINGXIA_NO_WEBVIEW
        // In the page itself the key is the page's first.
        if !startPresented, let webView = activeWebView, let browserView, let zoom = BrowserZoom(event),
           let focused = webView.window?.firstResponder as? NSView,
           focused.isDescendant(of: browserView), !focused.isDescendant(of: webView)
        {
            BrowserTabZoom.apply(zoom, to: webView)
            return true
        }
        #endif
        if flags == [.command], key == "y", browserSystemPagesEnabled() {
            openHistory()
            return true
        }
        if flags == [.command, .shift], key == "c" {
            let url = activePageURL()
            guard !url.isEmpty else { return false }
            BrowserPageMenu.copyLink(url, toastHost: webContainer)
            return true
        }
        return false
    }

    @objc private func addressSubmitted(_ sender: NSTextField) {
        submitAddress(sender.stringValue)
    }

    private func submitAddress(_ rawInput: String) {
        #if !LINGXIA_NO_WEBVIEW
        switch handleBrowserAddressSubmission(
            rawInput: rawInput,
            currentURL: activeWebView?.url?.absoluteString,
            tabId: activeTabId
        ) {
        case let .navigate(url, _):
            _ = openAddressInActiveTab(url)
        case .search:
            // The words stay in the field until the results' address replaces them. Focus goes
            // to what the tab shows: the start page over it, else its WebView.
            if startPresented, let page = startPage, let view = startView(page) {
                addressField.window?.makeFirstResponder(view)
            } else if let webView = activeWebView {
                addressField.window?.makeFirstResponder(webView)
            }
            markActiveTabInteracted()
        case nil:
            return
        }
        #endif
    }

    private func openAddressInActiveTab(_ urlString: String) -> Bool {
        #if !LINGXIA_NO_WEBVIEW
        guard let webView = activeWebView,
              let url = URL(string: urlString) else { return false }
        addressField.stringValue = urlString
        addressField.window?.makeFirstResponder(webView)
        // An address-bar navigation is a user interaction.
        markActiveTabInteracted()
        // file:// needs loadFileURL (granting read access to its directory); a normal
        // request is refused by WKWebView.
        if url.isFileURL {
            webView.loadFileURL(url, allowingReadAccessTo: url.deletingLastPathComponent())
            return true
        }
        // Managed navigate: a raw WKWebView.load is ignored by the browser's
        // navigation policy. On success re-attach (a blank tab can swap in a
        // fresh webview). Fall back to raw load only if the managed path fails.
        if let activeId = activeTabId, browserTabNavigate(tabIdString(activeId), urlString) {
            attachWebView(for: activeId, attempt: 0)
        } else {
            webView.load(URLRequest(url: url))
        }
        return true
        #else
        return false
        #endif
    }

    // MARK: - Browser View Setup

    func setupBrowserViewIfNeeded() {
        guard browserView == nil else { return }

        // Browser keyboard shortcuts (⌘D bookmark, ⌘Y history, ⇧⌘C copy link). Swallowed
        // only while a browser tab is active, so lxapp views keep their keys.
        if shortcutMonitor == nil {
            shortcutMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
                var handled = false
                MainActor.assumeIsolated {
                    guard let self,
                          let window = self.webContainer.window,
                          event.window === window else { return }
                    handled = self.handleShortcut(event)
                }
                return handled ? nil : event
            }
        }

        // First click inside the web area marks the active tab as interacted
        // (observe-only; the event passes through untouched).
        if interactionMonitor == nil {
            interactionMonitor = NSEvent.addLocalMonitorForEvents(matching: .leftMouseDown) { [weak self] event in
                MainActor.assumeIsolated {
                    guard let self,
                          let window = self.webContainer.window,
                          event.window === window else { return }
                    let point = self.webContainer.convert(event.locationInWindow, from: nil)
                    if self.webContainer.bounds.contains(point) {
                        self.markActiveTabInteracted()
                    }
                }
                return event
            }
        }

        let bv = NSView()
        bv.translatesAutoresizingMaskIntoConstraints = false
        bv.wantsLayer = true

        toolbar.translatesAutoresizingMaskIntoConstraints = false
        toolbar.wantsLayer = true
        bv.addSubview(toolbar)

        configureButton(backButton, iconName: "icon_back", action: #selector(backClicked))
        NavButtonState.apply(backButton, enabled: false)
        toolbar.addSubview(backButton)

        configureButton(forwardButton, iconName: "icon_forward", action: #selector(forwardClicked))
        NavButtonState.apply(forwardButton, enabled: false)
        toolbar.addSubview(forwardButton)

        configureButton(refreshButton, iconName: "icon_browser_refresh", action: #selector(refreshClicked))
        toolbar.addSubview(refreshButton)
        backButton.followName("lx_common_back")
        forwardButton.followName("lx_common_forward")
        refreshButton.followName("lx_common_refresh")

        addressBarContainer.translatesAutoresizingMaskIntoConstraints = false
        addressBarContainer.layer?.cornerRadius = 6
        toolbar.addSubview(addressBarContainer)

        addressField.translatesAutoresizingMaskIntoConstraints = false
        addressField.font = NSFont.systemFont(ofSize: 13)
        addressField.followLanguage { $0.placeholderString = L10n.string("lx_browser_address_placeholder") }
        addressField.isBordered = false
        addressField.drawsBackground = false
        addressField.focusRingType = .none
        addressField.usesSingleLineMode = true
        addressField.cell?.wraps = false
        addressField.cell?.isScrollable = true
        addressField.cell?.lineBreakMode = .byTruncatingTail
        addressField.target = self
        addressField.action = #selector(addressSubmitted(_:))
        addressBarContainer.addSubview(addressField)

        actionStack.translatesAutoresizingMaskIntoConstraints = false
        actionStack.orientation = .horizontal
        actionStack.spacing = 2
        actionStack.setHuggingPriority(.required, for: .horizontal)
        addressBarContainer.addSubview(actionStack)

        pinButton.translatesAutoresizingMaskIntoConstraints = false
        pinButton.title = ""
        pinButton.isBordered = false
        pinButton.bezelStyle = .regularSquare
        pinButton.imagePosition = .imageOnly
        pinButton.imageScaling = .scaleProportionallyDown
        pinButton.target = self
        pinButton.action = #selector(pinClicked)
        pinButton.toolTip = L10n.string("lx_browser_pin_to_sidebar")
        pinButton.setAccessibleName(pinButton.toolTip ?? "")
        pinButton.isHidden = true
        addressBarContainer.addSubview(pinButton)

        configureButton(bookmarksButton, iconName: "icon_bookmarks", action: #selector(bookmarksClicked))
        bookmarksButton.followName("lx_browser_bookmarks", toolTip: true)
        toolbar.addSubview(bookmarksButton)
        bookmarksButton.isHidden = !pageActionsVisible || !showsBookmarksManager

        configureButton(menuButton, iconName: "icon_page_menu", action: #selector(menuClicked))
        menuButton.followName("lx_browser_page_menu", toolTip: true)
        toolbar.addSubview(menuButton)
        menuButton.isHidden = !pageActionsVisible

        webContainer.translatesAutoresizingMaskIntoConstraints = false
        webContainer.wantsLayer = true
        bv.addSubview(webContainer)

        let compactBar = CompactBrowserBar(
            mode: .main(dismissible: host?.graphHasFallbackMain() == true)
        )
        compactBar.onBack = { [weak self] in self?.backClicked() }
        compactBar.onForward = { [weak self] in self?.forwardClicked() }
        compactBar.onReload = { [weak self] in self?.refreshClicked() }
        compactBar.onNewTab = { [weak self] in self?.addTab() }
        compactBar.onSelectTab = { [weak self] id in self?.selectTab(id: id) }
        compactBar.onCloseTab = { [weak self] id in self?.closeTab(id: id) }
        compactBar.onDismiss = { [weak self] in self?.dismissCompactBrowser() }
        compactBar.onSubmitAddress = { [weak self] raw in self?.submitAddress(raw) }
        compactBar.isHidden = true
        bv.addSubview(compactBar)

        let backCenterY = backButton.centerYAnchor.constraint(equalTo: toolbar.topAnchor, constant: Layout.toolbarCenterY)
        let forwardCenterY = forwardButton.centerYAnchor.constraint(equalTo: toolbar.topAnchor, constant: Layout.toolbarCenterY)
        let refreshCenterY = refreshButton.centerYAnchor.constraint(equalTo: toolbar.topAnchor, constant: Layout.toolbarCenterY)
        let addressCenterY = addressBarContainer.centerYAnchor.constraint(equalTo: toolbar.topAnchor, constant: Layout.toolbarCenterY)
        let bookmarksCenterY = bookmarksButton.centerYAnchor.constraint(equalTo: toolbar.topAnchor, constant: Layout.toolbarCenterY)
        let menuCenterY = menuButton.centerYAnchor.constraint(equalTo: toolbar.topAnchor, constant: Layout.toolbarCenterY)
        toolbarCenterYConstraints = [
            backCenterY, forwardCenterY, refreshCenterY, addressCenterY,
            bookmarksCenterY, menuCenterY,
        ]

        let toolbarHeight = toolbar.heightAnchor.constraint(equalToConstant: Layout.toolbarHeight)
        toolbarHeightConstraint = toolbarHeight
        let compactBarHeight = compactBar.heightAnchor.constraint(equalToConstant: 0)
        compactBrowserBarHeightConstraint = compactBarHeight
        NSLayoutConstraint.activate([
            toolbar.topAnchor.constraint(equalTo: bv.topAnchor),
            toolbar.leadingAnchor.constraint(equalTo: bv.leadingAnchor),
            toolbar.trailingAnchor.constraint(equalTo: bv.trailingAnchor),
            toolbarHeight,

            {
                let c = backButton.leadingAnchor.constraint(equalTo: toolbar.leadingAnchor, constant: currentButtonLeading())
                backButtonLeadingConstraint = c
                return c
            }(),
            backCenterY,
            backButton.widthAnchor.constraint(equalToConstant: Layout.buttonSize),
            backButton.heightAnchor.constraint(equalToConstant: Layout.buttonSize),

            forwardButton.leadingAnchor.constraint(equalTo: backButton.trailingAnchor, constant: 4),
            forwardCenterY,
            forwardButton.widthAnchor.constraint(equalToConstant: Layout.buttonSize),
            forwardButton.heightAnchor.constraint(equalToConstant: Layout.buttonSize),

            refreshButton.leadingAnchor.constraint(equalTo: forwardButton.trailingAnchor, constant: 4),
            refreshCenterY,
            refreshButton.widthAnchor.constraint(equalToConstant: Layout.buttonSize),
            refreshButton.heightAnchor.constraint(equalToConstant: Layout.buttonSize),

            addressBarContainer.leadingAnchor.constraint(equalTo: refreshButton.trailingAnchor, constant: 8),
            addressBarContainer.trailingAnchor.constraint(
                equalTo: bookmarksButton.leadingAnchor,
                constant: pageActionsVisible ? -8 : 0
            ),
            addressCenterY,
            addressBarContainer.heightAnchor.constraint(equalToConstant: Layout.addressBarHeight),

            bookmarksButton.trailingAnchor.constraint(
                equalTo: menuButton.leadingAnchor,
                constant: pageActionsVisible && showsBookmarksManager ? -4 : 0
            ),
            bookmarksCenterY,
            bookmarksButton.widthAnchor.constraint(
                equalToConstant: pageActionsVisible && showsBookmarksManager ? Layout.buttonSize : 0
            ),
            bookmarksButton.heightAnchor.constraint(equalToConstant: Layout.buttonSize),

            menuButton.trailingAnchor.constraint(equalTo: toolbar.trailingAnchor, constant: -8),
            menuCenterY,
            menuButton.widthAnchor.constraint(
                equalToConstant: pageActionsVisible ? Layout.buttonSize : 0
            ),
            menuButton.heightAnchor.constraint(equalToConstant: Layout.buttonSize),

            addressField.leadingAnchor.constraint(equalTo: addressBarContainer.leadingAnchor, constant: 8),
            addressField.trailingAnchor.constraint(equalTo: actionStack.leadingAnchor, constant: -4),
            addressField.centerYAnchor.constraint(equalTo: addressBarContainer.centerYAnchor),

            actionStack.trailingAnchor.constraint(equalTo: pinButton.leadingAnchor, constant: -2),
            actionStack.centerYAnchor.constraint(equalTo: addressBarContainer.centerYAnchor),
            actionStack.heightAnchor.constraint(equalToConstant: 20),

            pinButton.trailingAnchor.constraint(equalTo: addressBarContainer.trailingAnchor, constant: -5),
            pinButton.centerYAnchor.constraint(equalTo: addressBarContainer.centerYAnchor),
            pinButton.widthAnchor.constraint(equalToConstant: pageActionsVisible ? 20 : 0),
            pinButton.heightAnchor.constraint(equalToConstant: 20),

            webContainer.topAnchor.constraint(equalTo: toolbar.bottomAnchor),
            webContainer.leadingAnchor.constraint(equalTo: bv.leadingAnchor),
            webContainer.trailingAnchor.constraint(equalTo: bv.trailingAnchor),
            webContainer.bottomAnchor.constraint(equalTo: compactBar.topAnchor),

            compactBar.leadingAnchor.constraint(equalTo: bv.leadingAnchor),
            compactBar.trailingAnchor.constraint(equalTo: bv.trailingAnchor),
            compactBar.bottomAnchor.constraint(equalTo: bv.bottomAnchor),
            compactBarHeight,
        ])

        browserView = bv
        compactBrowserBar = compactBar
        updateBackButtonState(canGoBack: false)
        applyCompactProjection()
    }

    private func showBrowserView() {
        setupBrowserViewIfNeeded()
        // Made before the first New Tab, so it opens drawn.
        _ = liveStartPage()
        guard let bv = browserView, let container = host?.browserContentContainer else { return }

        if bv.superview !== container {
            container.addSubview(bv)
            NSLayoutConstraint.activate([
                bv.topAnchor.constraint(equalTo: container.topAnchor),
                bv.leadingAnchor.constraint(equalTo: container.leadingAnchor),
                bv.trailingAnchor.constraint(equalTo: container.trailingAnchor),
                bv.bottomAnchor.constraint(equalTo: container.bottomAnchor),
            ])
        }

        host?.hostWindow?.contentView?.layoutSubtreeIfNeeded()
    }

    private func hideBrowserView() {
        compactBrowserBar?.dismissTabSwitcher()
        browserView?.removeFromSuperview()
    }

    // MARK: - UI Helpers

    private func applyCompactProjection() {
        guard let compactBrowserBar else { return }
        if !compactProjection {
            compactBrowserBar.dismissTabSwitcher()
        }
        toolbar.isHidden = compactProjection
        toolbarHeightConstraint?.constant = compactProjection ? 0 : Layout.toolbarHeight
        compactBrowserBar.setMode(.main(dismissible: host?.graphHasFallbackMain() == true))
        compactBrowserBar.isHidden = !compactProjection
        compactBrowserBarHeightConstraint?.constant = compactProjection
            ? compactBrowserBar.preferredHeight
            : 0
        refreshCompactBrowserBar()
        browserView?.layoutSubtreeIfNeeded()
    }

    private func refreshCompactBrowserBar() {
        #if !LINGXIA_NO_WEBVIEW
        guard let compactBrowserBar else { return }
        compactBrowserBar.setMode(.main(dismissible: host?.graphHasFallbackMain() == true))
        let interacted = activeTabInteracted()
        let rawURL = activeTabId.map { id in
            logicalURL(for: id, webViewURL: activeWebView?.url?.absoluteString)
        }
        compactBrowserBar.update(
            address: displayableURL(rawURL),
            canGoBack: interacted && hasPageBefore,
            canGoForward: interacted && (activeWebView?.canGoForward ?? false),
            canReload: activeWebView != nil,
            tabs: tabIds.map { id in
                CompactBrowserBar.TabItem(
                    id: id,
                    title: startPageLabel(for: id)?.title ?? tabTitles[id] ?? L10n.string("lx_browser_new_tab"),
                    active: id == activeTabId
                )
            }
        )
        #endif
    }

    /// The graph's mains changed: the compact bar's dismiss follows whether one is left to show.
    func graphMainsDidChange() {
        refreshCompactBrowserBar()
    }

    /// The compact bar's dismiss closes the shown tab; the graph picks what the main area shows next.
    private func dismissCompactBrowser() {
        guard let id = activeTabId else { return }
        closeTab(id: id)
    }

    private var hasPageBefore: Bool {
        #if !LINGXIA_NO_WEBVIEW
        guard let activeWebView, let activeTabId else { return false }
        return activeWebView.canGoBack(inTab: tabIdString(activeTabId))
        #else
        return false
        #endif
    }

    /// The error page has the address that failed, and another page before it.
    private func applyErrorPage() {
        #if !LINGXIA_NO_WEBVIEW
        guard let activeWebView, let activeTabId else { return }
        syncAddressField(logicalURL(for: activeTabId, webViewURL: activeWebView.url?.absoluteString))
        updateBackButtonState(canGoBack: hasPageBefore)
        #endif
    }

    private func updateBackButtonState(canGoBack: Bool) {
        NavButtonState.apply(backButton, enabled: canGoBack && activeTabInteracted())
        #if !LINGXIA_NO_WEBVIEW
        if let activeTabId {
            activeWebView?.swipesBetweenPages(true, inTab: tabIdString(activeTabId))
        }
        #endif
        refreshCompactBrowserBar()
    }

    private func updateForwardButtonState(canGoForward: Bool) {
        NavButtonState.apply(forwardButton, enabled: canGoForward && activeTabInteracted())
        refreshCompactBrowserBar()
    }

    /// Chrome-style history intervention: until the user interacts with a
    /// tab (click in its page or an address-bar navigation), auto-created
    /// history (SPA pushState redirects) must not light back/forward.
    private func activeTabInteracted() -> Bool {
        guard let id = activeTabId else { return false }
        return interactedTabs.contains(id)
    }

    func markActiveTabInteracted() {
        guard let id = activeTabId, !interactedTabs.contains(id) else { return }
        interactedTabs.insert(id)
        #if !LINGXIA_NO_WEBVIEW
        if let webView = activeWebView {
            updateBackButtonState(canGoBack: hasPageBefore)
            updateForwardButtonState(canGoForward: webView.canGoForward)
        }
        #endif
    }

    private func configureButton(_ button: NSButton, iconName: String, action: Selector) {
        button.translatesAutoresizingMaskIntoConstraints = false
        button.title = ""
        button.isBordered = false
        button.bezelStyle = .regularSquare
        button.imagePosition = .imageOnly
        button.imageScaling = .scaleProportionallyDown
        button.target = self
        button.action = action

        button.image = loadToolbarIcon(named: iconName, size: Layout.toolbarIconSize)
        button.contentTintColor = LxAppHostTheme.foreground.withAlphaComponent(0.8)
    }

    private func loadToolbarIcon(named iconName: String, size: CGFloat) -> NSImage? {
        return LxIcon.image(named: iconName, size: CGSize(width: size, height: size))
    }

    private func currentButtonLeading() -> CGFloat {
        Layout.buttonLeading
    }

    // MARK: - Data Helpers

    private func tabIdString(_ id: String) -> String {
        id.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func displayableURL(_ raw: String?) -> String {
        guard let raw else { return "" }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "" }
        return browserUrlIsHidden(trimmed) ? "" : trimmed
    }

    private func logicalURL(for tabId: String, webViewURL: String?) -> String {
        let raw = webViewURL?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        // The load-error document sits at about:blank; the core keeps the URL that failed.
        if raw.isEmpty || raw.caseInsensitiveCompare("about:blank") == .orderedSame {
            // At its start the tab has no address, whatever it showed before.
            if browserTabAtStart(tabIdString(tabId)) { return "" }
            return browserTabFailedUrl(tabIdString(tabId))?.toString() ?? lastObservedURLs[tabId] ?? ""
        }
        return raw
    }

    private func syncAddressField(_ rawURL: String?, force: Bool = false) {
        guard force || addressField.currentEditor() == nil else { return }
        addressField.stringValue = displayableURL(rawURL)
        refreshCompactBrowserBar()
    }

    #if !LINGXIA_NO_WEBVIEW
    private func syncAddressFieldSoon(for webView: WKWebView) {
        guard let activeId = activeTabId else { return }
        syncAddressField(logicalURL(for: activeId, webViewURL: webView.url?.absoluteString), force: true)
        DispatchQueue.main.async { [weak self, weak webView] in
            guard let self, let webView, webView === self.activeWebView else { return }
            guard let activeId = self.activeTabId else { return }
            self.syncAddressField(
                self.logicalURL(for: activeId, webViewURL: webView.url?.absoluteString),
                force: true
            )
        }
    }
    #endif

    /// What the sidebar row for main tab `id` shows. The graph decides which rows exist.
    func sidebarRow(id: String) -> (title: String, url: String, favicon: NSImage?) {
        #if !LINGXIA_NO_WEBVIEW
        if let start = startPageLabel(for: id) {
            return (start.title, "", start.icon)
        }
        // Favicons are normally kicked by the URL observation — which never
        // fires for tabs RESTORED across a restart. Kick an icon-less tab
        // here (idempotent: the request-origin map dedupes in-flight work).
        if tabFavicons[id] == nil,
           let raw = lastObservedURLs[id], let url = URL(string: raw),
           let origin = faviconRequestOrigin(for: url),
           tabFaviconRequestOrigins[id] != origin,
           let webView = findWebView(for: id) {
            tabFaviconRequestOrigins[id] = origin
            fetchFavicon(for: origin, tabId: id, webView: webView)
        }
        #endif
        return (tabTitles[id] ?? L10n.string("lx_browser_new_tab"), lastObservedURLs[id] ?? "", tabFavicons[id])
    }

    private func handleTitleChanged(id: String, title: String) {
        guard tabIds.contains(id) else { return }
        if tabTitles[id] == title {
            return
        }
        tabTitles[id] = title
        host?.browserTabsDidChange()
        refreshCompactBrowserBar()
    }

    private func faviconRequestOrigin(for url: URL) -> String? {
        guard let scheme = url.scheme?.lowercased(),
              let host = url.host?.lowercased() else {
            return nil
        }
        guard scheme == "http" || scheme == "https" else {
            return nil
        }
        let port: String
        if let rawPort = url.port, !((scheme == "http" && rawPort == 80) || (scheme == "https" && rawPort == 443)) {
            port = ":\(rawPort)"
        } else {
            port = ""
        }
        return "\(scheme)://\(host)\(port)"
    }

    #if !LINGXIA_NO_WEBVIEW
    private func fetchFavicon(for origin: String, tabId: String, webView: WKWebView) {
        // Page-declared icon first, /favicon.ico fallback (FaviconLoader waits
        // for the load to settle — the old fetch ran at navigation time and
        // only tried the default path, so most sites never got an icon).
        Task { @MainActor [weak self] in
            guard let image = await FaviconLoader.resolve(webView: webView) else { return }
            guard let self,
                  self.tabIds.contains(tabId),
                  self.tabFaviconRequestOrigins[tabId] == origin else { return }
            self.tabFavicons[tabId] = image
            self.host?.browserTabsDidChange()
        }
    }
    #endif
}

// MARK: - Start page

extension BrowserTabCoordinator {
    /// The live start page: made on first use, and again once the web UI's session restarted.
    private func liveStartPage() -> StartPage? {
        if let page = startPage {
            if browserStartPageAlive(page.appId, page.pageInstanceId) { return page }
            if let view = GpuPageMount.view(appId: page.appId, sessionId: page.sessionId, pageInstanceId: page.pageInstanceId) {
                GpuPageMount.detach(view)
            }
            _ = disposePageInstance(page.pageInstanceId, "programmatic")
            startPage = nil
            startPresented = false
            startViewWaits = 0
        }
        guard !startPageUnavailable else { return nil }
        let made = createBrowserStartPage()
        guard made.ok else {
            startPageUnavailable = true
            LXLog.info("No start page: a tab at its start shows a blank page", category: "BrowserTabCoordinator")
            return nil
        }
        let icon = NSImage(contentsOfFile: made.icon_path.toString())
        icon?.isTemplate = true
        let page = StartPage(
            appId: made.appid.toString(),
            sessionId: made.session_id,
            pageInstanceId: made.page_instance_id.toString(),
            icon: icon
        )
        startPage = page
        return page
    }

    private func startView(_ page: StartPage) -> GpuPageView? {
        GpuPageMount.view(appId: page.appId, sessionId: page.sessionId, pageInstanceId: page.pageInstanceId)
    }

    /// Level-triggered: each apply reads whether the active tab is at its start, so a stale or
    /// repeated signal is harmless.
    fileprivate func applyStartPresentation() {
        #if !LINGXIA_NO_WEBVIEW
        guard let id = activeTabId, let webView = activeWebView,
              browserTabAtStart(tabIdString(id)),
              let page = liveStartPage() else {
            parkStartPage()
            return
        }
        guard let view = startView(page) else {
            // Its view comes with its first frame; the blank WebView shows until then.
            guard !startViewWaitPending else { return }
            startViewWaits += 1
            guard startViewWaits <= Self.startViewMaxWaits else {
                // Given up for this instance: said once, until a new instance starts over.
                if startViewWaits == Self.startViewMaxWaits + 1 {
                    LXLog.error("Start page has no view after \(Self.startViewMaxWaits) tries", category: "BrowserTabCoordinator")
                }
                parkStartPage()
                return
            }
            startViewWaitPending = true
            DispatchQueue.main.asyncAfter(deadline: .now() + Self.attachRetryDelay) { [weak self] in
                self?.startViewWaitPending = false
                self?.applyStartPresentation()
            }
            return
        }
        startViewWaits = 0
        let window = webContainer.window
        let focusWasInWebView = (window?.firstResponder as? NSView)?.isDescendant(of: webView) == true
        webView.isHidden = true
        if view.superview !== webContainer {
            GpuPageMount.attach(view, to: webContainer)
            _ = notifyPageInstanceMounted(page.pageInstanceId)
        }
        view.isHidden = false
        if !startPresented {
            startPresented = true
            LXLog.debug("start page shown over tab \(id) in \(webContainer.bounds.size)", category: "BrowserTabCoordinator")
            _ = notifyPageInstanceVisible(page.pageInstanceId)
            host?.browserTabsDidChange()
            refreshCompactBrowserBar()
        }
        // A user's New Tab hands it focus; a hidden WebView must not keep it.
        if browserTakeStartFocus(tabIdString(id)) || focusWasInWebView {
            window?.makeFirstResponder(view)
        }
        #endif
    }

    private func parkStartPage() {
        #if !LINGXIA_NO_WEBVIEW
        activeWebView?.isHidden = false
        #endif
        guard startPresented, let page = startPage else { return }
        startPresented = false
        LXLog.debug("start page parked", category: "BrowserTabCoordinator")
        startView(page)?.isHidden = true
        _ = notifyPageInstanceHidden(page.pageInstanceId, "parked")
        host?.browserTabsDidChange()
        refreshCompactBrowserBar()
    }

    /// A tab at its start is named by the start page, with its icon.
    fileprivate func startPageLabel(for id: String) -> (title: String, icon: NSImage?)? {
        guard let page = startPage, browserTabAtStart(tabIdString(id)),
              case let title = browserStartPageTitle(page.appId, page.pageInstanceId).toString(),
              !title.isEmpty else { return nil }
        return (title, page.icon)
    }
}

/// The address field. Its focus refuses a start page's later claim on the field.
private final class BrowserAddressField: NSTextField {
    override func becomeFirstResponder() -> Bool {
        let became = super.becomeFirstResponder()
        if became { browserAddressBarFocused() }
        return became
    }
}

#endif
