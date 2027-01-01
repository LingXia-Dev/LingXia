import Foundation
import OSLog

#if os(macOS)
import AppKit
import SwiftUI
#if !LINGXIA_NO_WEBVIEW
import WebKit
#endif
import Quartz
import CLingXiaRustAPI

private let lxShellTerminalOSLog = OSLog(subsystem: "LingXia", category: "TerminalShell")

private func lxShellStdoutLog(_ message: String, level: Int32 = 2) {
    let type: OSLogType = level >= 4 ? .error : .info
    let debugEnabled = ProcessInfo.processInfo.environment["LX_TERMINAL_DEBUG_LOGS"] == "1"
    if debugEnabled || type == .error || type == .fault {
        os_log("%{public}@", log: lxShellTerminalOSLog, type: type, message)
    }
    guard ProcessInfo.processInfo.environment["LX_TERMINAL_STDOUT_LOGS"] == "1" else {
        return
    }
    let line = "[LingXia][Shell] \(message)\n"
    FileHandle.standardOutput.write(Data(line.utf8))
    NSLog("%@", line.trimmingCharacters(in: .newlines))
}

private func lxShellFormatRect(_ rect: NSRect) -> String {
    String(
        format: "%.0f,%.0f %.0fx%.0f",
        rect.minX,
        rect.minY,
        rect.width,
        rect.height
    )
}

@MainActor
enum LxAppShellStartupBehavior {
    case automaticHome
    case managedByAppUI
    case manual
}

@MainActor
final class MacTitlebarActionStrip: NSView {
    private let stackView = NSStackView()
    private var buttons: [NSButton] = []
    private var widthConstraint: NSLayoutConstraint?

    var onAction: ((String) -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        translatesAutoresizingMaskIntoConstraints = false
        setupViews()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private func setupViews() {
        stackView.translatesAutoresizingMaskIntoConstraints = false
        stackView.orientation = .horizontal
        stackView.alignment = .centerY
        stackView.spacing = 2
        addSubview(stackView)

        NSLayoutConstraint.activate([
            stackView.centerYAnchor.constraint(equalTo: centerYAnchor),
            stackView.trailingAnchor.constraint(equalTo: trailingAnchor),
            stackView.leadingAnchor.constraint(greaterThanOrEqualTo: leadingAnchor),
            heightAnchor.constraint(equalToConstant: 22),
        ])
        let width = widthAnchor.constraint(equalToConstant: 0)
        width.isActive = true
        widthConstraint = width
    }

    func updateActions(_ items: [LxAppUIActionItem]) {
        buttons.forEach { button in
            stackView.removeArrangedSubview(button)
            button.removeFromSuperview()
        }
        buttons.removeAll()
        widthConstraint?.constant = CGFloat(items.count * 20 + max(0, items.count - 1) * 2)

        for item in items.reversed() {
            let button = NSButton()
            button.translatesAutoresizingMaskIntoConstraints = false
            button.isBordered = false
            button.bezelStyle = .regularSquare
            button.imagePosition = .imageOnly
            button.imageScaling = .scaleProportionallyDown
            button.toolTip = item.label
            button.setAccessibleName(item.label)
            button.identifier = NSUserInterfaceItemIdentifier(item.id)
            button.target = self
            button.action = #selector(actionClicked(_:))

            if let iconURL = item.iconURL,
               let image = NSImage(contentsOf: iconURL) {
                let template = TabBarHelper.isTemplateIcon(iconURL.path)
                button.image = TabBarHelper.appKitIcon(image, path: iconURL.path, size: 14)
                button.contentTintColor = template ? LxAppHostTheme.mutedForeground : nil
            } else {
                let fallback = NSImage(systemSymbolName: "square.grid.2x2", accessibilityDescription: item.label)
                fallback?.size = NSSize(width: 14, height: 14)
                button.image = fallback
                button.contentTintColor = LxAppHostTheme.mutedForeground
            }

            NSLayoutConstraint.activate([
                button.widthAnchor.constraint(equalToConstant: 20),
                button.heightAnchor.constraint(equalToConstant: 20),
            ])

            stackView.addArrangedSubview(button)
            buttons.append(button)
        }
    }

    @objc private func actionClicked(_ sender: NSButton) {
        guard let actionID = sender.identifier?.rawValue else { return }
        onAction?(actionID)
    }
}

/// The main integration point for macOS apps that want the default LingXia
/// chrome (sidebar + toolbar + floating content panel).
///
/// For fully custom hosts, use `LxAppController` + `LxAppHostView` directly.
///
/// ```swift
/// let runtime = try LxAppRuntime.shared.initialize()
/// let controller = LxAppController()
///
/// var config = LxAppShellConfiguration()
/// config.sidebar = .declarative(mySidebarTree)
///
/// let shell = LxAppShell(controller: controller, configuration: config)
/// shell.show()
/// ```
@MainActor
public final class LxAppShell: NSWindowController, NSWindowDelegate {
    private var hasShown = false
    // Registering the switcher can publish a layout before the first open returns.
    var pendingInitialMain: String?

    // MARK: - Layout Constants

    struct Layout {
        static let sidebarWidth: CGFloat = 148
        static let sidebarHiddenThreshold: CGFloat = 1
        static let mainWindowMinimumSize = CGSize(width: 480, height: 480)
        static let mainWindowDefaultSize = CGSize(width: 1200, height: 800)
        static let toolbarCenterY: CGFloat = 14
        /// Breathing room the rail leaves after the traffic lights.
        static let trafficLightTrailingGap: CGFloat = 6
        static let contentPanelPadding: CGFloat = 6
        static let contentPanelCornerRadius: CGFloat = 10
        static let sidebarRevealButtonSize = CGSize(width: 20, height: 28)
        static let sidebarRevealButtonLeadingInset: CGFloat = 0
        static let sidebarRevealButtonBottomInset: CGFloat = 4
    }

    // MARK: - Properties

    public let controller: LxAppController
    public private(set) var configuration: LxAppShellConfiguration
    public let hostView: LxAppHostView

    private static let log = OSLog(subsystem: "LingXia", category: "LxAppShell")

    private let tabManager = LxAppTabManager.shared
    let browserCoordinator = BrowserTabCoordinator()
    internal var sidebarView: SidebarView?
    /// Version + release notes for the staged update, set when the "ready"
    /// callout is shown so clicking it can open the notes card.
    private var pendingUpdateInfoJSON: String = "{}"
    /// The "ready to update" callout — pinned bottom-left within the sidebar
    /// column (above the footer dock), on the window's top layer so it stays
    /// visible above any dock panel.
    private var updateReadyCallout: UpdateReadyCallout?
    /// Border, capsule and Dock mark while an AI assistant drives the app.
    private var controlSessionIndicator: ControlSessionIndicator?
    private var navigationToolbar: MacNavigationToolbar?
    /// The committed sidebar width, held by `sidebarSlot`. A peek widens the
    /// sidebar view past it without moving anything laid out against the slot.
    private var sidebarWidthConstraint: NSLayoutConstraint?
    /// Invisible stand-in for the sidebar's committed footprint; docked panels
    /// and workspace geometry anchor to it.
    private let sidebarSlot = NSView()
    private var sidebarFollowsSlotConstraint: NSLayoutConstraint?
    private var sidebarPeekWidthConstraint: NSLayoutConstraint?
    private var sidebarPeek: SidebarPeekPresentation?
    private var contentLeadingConstraint: NSLayoutConstraint?
    /// Extra leading inset for an active left-edge dock panel. The content card's
    /// leading is `sidebar width + this`, so the card shrinks to make room for a
    /// left panel and the two never overlap. Kept separate from the sidebar base
    /// because sidebar reveal/hide also drives the leading constraint.
    private var cardLeadingPanelInset: CGFloat = 0
    private var cardTrailingConstraint: NSLayoutConstraint?
    private var cardBottomConstraint: NSLayoutConstraint?
    private var cardTopConstraint: NSLayoutConstraint?
    /// Optional full-width strip above all shell content (sidebar + card). Used by
    /// the runner to mount a device-selector toolbar like the iPhone simulator's;
    /// height 0 by default, so the shipping desktop product is unaffected.
    private let topAccessoryContainer = NSView()
    private var topAccessoryHeightConstraint: NSLayoutConstraint?
    private var lastExpandedSidebarWidth: CGFloat = Layout.sidebarWidth
    /// Blocks sidebar persistence until the saved state is applied, so the
    /// default-state refreshes during setup can't clobber the stored values.
    private var sidebarStateRestored = false
    /// The user's last chosen sidebar mode. The auto-hide reconciliation
    /// re-enables chrome through this, so a restored rail/hidden state isn't
    /// forced back to expanded when content arrives.
    private var userSidebarMode: LxAppShellPersistence.SidebarMode?
    private enum ShellSizeClass: String {
        case compact
        case regular
    }
    private var surfaceSizeClass: ShellSizeClass = .regular
    private var coreRequestsRail = false
    /// True only for a phone-framed Runner host. Desktop window resizing never
    /// opts into the mobile bottom-browser projection.
    private var deviceCompactProjectionEnabled = false
    private var isApplyingSurfaceSizeClass = false
    private var sidebarExpandedByUser = false
    private var lastSidebarBudgetRequiresRail = false
    private var panelFramePreservationGeneration: UInt = 0
    /// Our own `setFrame` also moves the window. That must not look like a drag.
    private var suppressFrameRestorationMove = false
    private let sidebarRevealButton = NSButton()
    private var currentViewController: macOSLxAppViewController? {
        didSet { macOSLxApp.syncFocus() }
    }
    private var viewControllers: [String: macOSLxAppViewController] = [:]
    /// Lxapps presented as an aside, each in its own controller inside its
    /// panel container. Separate from `viewControllers`, which are mains: an
    /// aside never becomes the active main, and its page stack navigates in
    /// place inside the panel.
    private var asideViewControllers: [String: macOSLxAppViewController] = [:] {
        didSet { macOSLxApp.syncFocus() }
    }
    /// The aside panel each aside lxapp is mounted in.
    private var asidePanelIdByAppId: [String: String] = [:]
    internal var appSessions: [String: UInt64] = [:]
    /// After a close, the shell reveals the runtime's next lxapp itself (and
    /// closes its window when none remain). A host that orchestrates closes
    /// externally (the runner) turns this off; tab switching via the tab
    /// manager still applies.
    internal var autoRevealOnClose = true
    internal let workspaceManager = WorkspaceManager()
    nonisolated(unsafe) private var sidebarRefreshObserver: NSObjectProtocol?
    nonisolated(unsafe) private var lxAppRegistryObserver: NSObjectProtocol?
    private var browserMainRows: (ids: [String], active: String?) = ([], nil)
    nonisolated(unsafe) private var tabBarStateObserver: NSObjectProtocol?
    nonisolated(unsafe) private var automationWindowMutationObserver: NSObjectProtocol?
    nonisolated(unsafe) private var appTerminationObserver: NSObjectProtocol?
    /// Off for hosts that size the window themselves (the runner's device frames).
    internal var persistsWindowFrame = true
    private var restoresZoomOnShow = false
    private var lastNormalWindowFrame: NSRect?
    private var lastSavedWindowFrame: (frame: NSRect, maximized: Bool)?
    private var windowFrameSave: DispatchWorkItem?
    private var controllerEventsTask: Task<Void, Never>?
    private let startupBehavior: LxAppShellStartupBehavior
    private var toolbarHostActionHandler: ((String) -> Void)?
    private var titlebarHostActionHandler: ((String) -> Void)?
    private var appUIRuntimeRef: AnyObject?
    private var titlebarActionStrip: MacTitlebarActionStrip?
    private var titlebarAccessoryController: NSTitlebarAccessoryViewController?
    private var usesPanelPresentation = false
    private var sidebarChromeEnabled = true
    /// When set, the sidebar chrome stays off regardless of content (a float
    /// root never shows the sidebar). Content-emptiness governs the rest.
    private var sidebarSuppressed = false
    /// Latest declared sidebar host actions, cached so the auto-hide recompute
    /// can read them without re-querying the runtime.
    private var lastSidebarHostActions: [LxAppUIActionItem] = []
    private var lastSidebarHeaderActions: [LxAppUIActionItem] = []
    /// The home lxapp's `lx.control.sidebarActions` declaration, as Rust resolved
    /// it. Owned here rather than by the AppUI runtime: the sidebar is the
    /// shell's, and a shell without an AppUI bundle (the Runner's) has one too.
    private var runtimeSidebarActions: [ResolvedRuntimeSidebarAction] = []
    /// Bootstrap-owned Settings chrome. This stores no destination/runtime
    /// target; every click resolves the sealed descriptor again in Rust.
    private var staticSettingsSource: LxAppStaticSettingsSource?
    /// Latest browser entries rendered in the sidebar. Browser tabs are sidebar
    /// content too, so the shell can auto-show when they exist and auto-hide
    /// again when they are gone.
    private var sidebarBrowserItemCount = 0
    private var sidebarBrowserRootVisible = false
    private var browserClosesWindowOnLastTab = false
    private var declaredBrowserOwnerAppId: String? {
        didSet { macOSLxApp.syncFocus() }
    }
    private var managedMainSurfaceIDs = Set<String>()
    private var managedMainSurfaceByLxappId: [String: String] = [:]
    private var managedMainLxappBySurfaceId: [String: String] = [:]
    private var managedMainActivateHandler: ((String) -> Void)?
    private var managedMainCloseHandler: ((String) -> Void)?
    /// Runs the closure if these mains may close, which the user may have to be asked.
    var askBeforeClosingMains: (([String], @escaping @MainActor () -> Void) -> Void)?
    private var managedMainAddHandler: (() -> Bool)?
    private var managedMainContextMenuHandler: ((String, NSEvent, NSView) -> Bool)?
    private var managedMainRenameHandler: ((String, String) -> Void)?
    /// Host-chrome refreshes requested this run-loop pass, by lxapp id. `true`
    /// marks a tabbar-state change (navbar + auto-hide + awaited callers too).
    private var pendingHostChromeSync: [String: Bool] = [:]
    private var hostChromeSyncScheduled = false
    private var declaredBrowserSurfaceActivateHandler: ((String) -> Void)?
    private var declaredBrowserSurfaceCloseHandler: ((String) -> Void)?
    private var declaredMainPresenter: ((String) -> Bool)?
    private weak var managedMainView: NSView?

    var onManagedWindowCloseRequested: (() -> Void)?
    private(set) var contentPanelView: LxAppPageCard?

    /// Report `appId`'s page viewport to the core now; false while its view is not on screen.
    /// For a host that swaps skins: the outgoing skin's last report can land after this
    /// shell's own.
    public func reportSurfaceViewport(appId: String) -> Bool {
        getViewController(for: appId)?.reportSurfaceViewport() ?? false
    }

    /// The viewport `appId`'s page has in this shell, or nil before it is laid out in a window.
    func surfaceViewportSize(appId: String) -> CGSize? {
        getViewController(for: appId)?.surfaceViewportSize()
    }

    func getViewController(for appId: String) -> macOSLxAppViewController? {
        // An lxapp occupies one region; when it is an aside its controller
        // is the panel's, never a main.
        if let viewController = asideViewControllers[appId] {
            return viewController
        }
        if let viewController = viewControllers[appId] {
            return viewController
        }
        // A torn-down main (restart, close) can outlive its dictionary entry
        // here; handing it back skips the present and leaves the card blank.
        if let currentViewController,
           currentViewController.appId == appId,
           currentViewController.isViewLoaded,
           currentViewController.view.superview != nil {
            return currentViewController
        }
        return nil
    }

    /// Single resolver for an app's session id: live shell dict → core →
    /// runtime FFI fallback. The one place this ladder lives.
    func resolvedSessionId(for appId: String) -> UInt64? {
        if let sessionId = appSessions[appId], sessionId > 0 { return sessionId }
        if let sessionId = LxAppCore.sessionId(for: appId), sessionId > 0 { return sessionId }
        let sessionId = getLxAppSessionId(appId)
        return sessionId > 0 ? sessionId : nil
    }

    /// Single writer: keep the shell's session map and the core in sync.
    func storeSession(_ sessionId: UInt64, for appId: String) {
        appSessions[appId] = sessionId
        LxAppCore.setSessionId(sessionId, for: appId)
    }

    /// The controller hosting `appId` when it is presented as an aside.
    func asideViewController(for appId: String) -> macOSLxAppViewController? {
        asideViewControllers[appId]
    }

    /// The view that bounds what `appId` presents: its aside panel while it
    /// is a visible aside, else the main content panel. Floats an lxapp opens
    /// anchor here, so a float from an aside lands over that aside.
    func presentationRegionView(for appId: String?) -> NSView? {
        if let appId,
           let panelId = asidePanelIdByAppId[appId],
           let container = workspaceManager.panelContainer(id: panelId),
           container.window != nil,
           !container.isHiddenOrHasHiddenAncestor,
           container.bounds.width > 0,
           container.bounds.height > 0 {
            return container
        }
        return contentPanelView ?? window?.contentView
    }

    func ensureViewController(
        for appId: String,
        path: String,
        pageInstanceId: String?
    ) -> macOSLxAppViewController? {
        if let viewController = getViewController(for: appId) {
            return viewController
        }
        guard let sessionId = resolvedSessionId(for: appId) else {
            return nil
        }

        storeSession(sessionId, for: appId)
        let viewController = macOSLxAppViewController(
            appId: appId,
            path: path,
            pageInstanceId: pageInstanceId,
            sessionId: sessionId
        )
        viewControllers[appId] = viewController
        presentMain(.lxapp(viewController))
        return viewController
    }

    // MARK: - Init

    public convenience init(
        controller: LxAppController = LxAppController(),
        configuration: LxAppShellConfiguration = LxAppShellConfiguration()
    ) {
        self.init(
            controller: controller,
            configuration: configuration,
            startupBehavior: .automaticHome
        )
    }

    internal init(
        controller: LxAppController = LxAppController(),
        configuration: LxAppShellConfiguration = LxAppShellConfiguration(),
        startupBehavior: LxAppShellStartupBehavior
    ) {
        self.controller = controller
        self.configuration = configuration
        self.hostView = LxAppHostView(controller: controller)
        self.startupBehavior = startupBehavior

        let (window, restoredMaximized) = Self.createWindow()
        super.init(window: window)
        lastNormalWindowFrame = window.frame
        restoresZoomOnShow = restoredMaximized
        LxAppActiveHost.activate(shell: self)
        browserCoordinator.host = self
        setupTabMode()
        observeControllerEvents()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    deinit {
        sidebarRefreshObserver.map(NotificationCenter.default.removeObserver)
        lxAppRegistryObserver.map(NotificationCenter.default.removeObserver)
        tabBarStateObserver.map(NotificationCenter.default.removeObserver)
        automationWindowMutationObserver.map(NotificationCenter.default.removeObserver)
        appTerminationObserver.map(NotificationCenter.default.removeObserver)
        controllerEventsTask?.cancel()
        browserCoordinator.cleanup()
    }

    // MARK: - Configuration

    public func updateConfiguration(_ newConfig: LxAppShellConfiguration) {
        let oldConfig = configuration
        configuration = newConfig

        if oldConfig.sidebar != newConfig.sidebar {
            applySidebarMode(newConfig.sidebar)
        }
        if oldConfig.toolbar != newConfig.toolbar {
            applyToolbarMode(newConfig.toolbar)
        }
        if oldConfig.chrome != newConfig.chrome {
            applyChromeStyle(newConfig.chrome)
        }

        os_log("Shell configuration updated", log: Self.log, type: .info)
    }

    // MARK: - Show / Hide

    public func show() {
        willComeUp()
        // The launch comes forward unless it was scripted; a later show never pulls a
        // dev-driven app over the user's front app.
        let forward = hasShown
            ? comesForward
            : ProcessInfo.processInfo.environment["LINGXIA_LAUNCH_INACTIVE"] != "1"
        if forward {
            showWindow(nil)
            NSApp.activate(ignoringOtherApps: true)
        } else if window?.isVisible != true {
            window?.orderBack(nil)
        }
        hasShown = true
        applyRestoredZoomIfNeeded()
        if startupBehavior == .automaticHome, !tabManager.hasTabs, getCurrentLxApp().appid.toString().isEmpty {
            pendingInitialMain = LxAppCore.getHomeLxAppId()
        }
        guard pendingInitialMain != nil else { return }
        // Let AppKit hand over a launch URL in this turn.
        DispatchQueue.main.async { [weak self] in
            guard let self, pendingInitialMain != nil else { return }
            if !LxAppActiveHost.requestHome(using: controller) {
                pendingInitialMain = nil
                setupInitialTab()
            }
        }
    }

    /// Something of the app is opened in the window: only the first one makes it come up as at the
    /// launch, a later one goes by `ActOutside.bringsForward`.
    func showForOpen(nothingNew: Bool = false) {
        if hasShown { orderFrontForOpen(nothingNew: nothingNew) } else { show() }
    }

    /// The same for what opens in the side panel. To be asked before the layout shows it there.
    func showForOpen(inSidePanel id: String) {
        showForOpen(nothingNew: workspaceManager.isPanelVisible(id: id))
    }

    public func hide() {
        // The user's act was to close it.
        _ = Self.actOutside.take()
        window?.orderOut(nil)
    }

    private func willComeUp() {
        (window as? LxAppWindow)?.waitForLaunch(home: pendingInitialMain != nil, cover: holdLaunchWindow())
    }

    func launchRevealed() {
        (window as? LxAppWindow)?.comeIntoSight(coverDrawn: true)
    }

    // MARK: - Window Creation

    private static func createWindow() -> (window: LxAppWindow, maximized: Bool) {
        let initialSize = LxAppShellPersistence.initialWindowSize(
            default: Layout.mainWindowDefaultSize
        )
        let window = LxAppWindow(
            contentRect: NSRect(origin: .zero, size: initialSize),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        window.contentMinSize = Layout.mainWindowMinimumSize
        window.minSize = Layout.mainWindowMinimumSize
        window.configureForTabStyle()
        window.center()
        var maximized = false
        if let restored = LxAppShellPersistence.restoredWindowFrame(
            minSize: Layout.mainWindowMinimumSize
        ) {
            window.setFrame(restored.frame, display: false)
            maximized = restored.maximized
        }
        window.isReleasedWhenClosed = false
        return (window, maximized)
    }

    /// Zoom must run on an on-screen window so AppKit records the restored
    /// frame as the one un-zoom returns to.
    private func applyRestoredZoomIfNeeded() {
        guard restoresZoomOnShow else { return }
        restoresZoomOnShow = false
        guard persistsWindowFrame, let window, window.isVisible, !window.isZoomed else { return }
        window.zoom(nil)
    }

    private func saveWindowFrame() {
        guard persistsWindowFrame, let window else { return }
        let fullScreen = window.styleMask.contains(.fullScreen)
        let maximized = !fullScreen && window.isZoomed
        if !fullScreen && !maximized {
            lastNormalWindowFrame = window.frame
        }
        // AppKit keeps the pre-zoom frame private, so the last unzoomed frame
        // seen here stands in for it; `maximized` restores the zoom itself.
        let frame = (fullScreen || maximized) ? (lastNormalWindowFrame ?? window.frame) : window.frame
        if let last = lastSavedWindowFrame, last.frame == frame, last.maximized == maximized {
            return
        }
        lastSavedWindowFrame = (frame, maximized)
        LxAppShellPersistence.setWindowFrame(frame, maximized: maximized)
    }

    private func setupTabMode() {
        self.window?.delegate = self

        if let window = self.window as? LxAppWindow {
            window.standardWindowButton(.zoomButton)?.isHidden = false
            window.trafficLightCenterYFromTop = Layout.contentPanelPadding + Layout.toolbarCenterY
        }

        tabManager.onTabChanged = { [weak self] tab in
            guard let self else { return }
            self.switchToTab(tab.appId)
            self.reconcileSidebarAutoHide()
        }

        tabManager.onTabsChanged = { [weak self] tabs in
            guard let self else { return }
            let unmanagedTabs = tabs.filter {
                self.managedMainSurfaceByLxappId[$0.appId] == nil
            }
            let activeTab = self.tabManager.activeTab.flatMap { active in
                self.managedMainSurfaceByLxappId[active.appId] == nil ? active : nil
            }
            self.sidebarView?.updateForTabs(unmanagedTabs, activeTab: activeTab)
            self.reconcileSidebarAutoHide()
        }

        setupSidebarInterface()
        setupNotificationObservers()
        applySidebarMode(configuration.sidebar)
        applyToolbarMode(configuration.toolbar)
        applyChromeStyle(configuration.chrome)
        if startupBehavior == .automaticHome, let home = LxAppCore.getHomeLxAppId() {
            let current = getCurrentLxApp().appid.toString()
            if current.isEmpty {
                pendingInitialMain = home
            } else if current == home {
                setupInitialTab()
            }
        }
    }

    // MARK: - NSWindowDelegate

    public func windowWillClose(_ notification: Notification) {
        saveWindowFrame()
        for (_, viewController) in viewControllers {
            viewController.destroyNativeComponents()
        }
        browserCoordinator.closeAllTabs(notifyRust: false)
        for tab in tabManager.tabs {
            if let sessionId = appSessions[tab.appId], sessionId > 0 {
                let accepted = onLxappClosed(tab.appId, sessionId)
                if !accepted {
                    os_log("Ignoring stale close callback during cleanup for %@ (session=%{public}llu)",
                           log: Self.log, type: .info, tab.appId, sessionId)
                }
            }
            LxAppCore.removeSessionId(for: tab.appId)
        }
        LxAppActiveHost.clear(shell: self)
    }

    public func windowShouldClose(_ sender: NSWindow) -> Bool {
        saveWindowFrame()
        guard startupBehavior == .managedByAppUI else { return true }
        onManagedWindowCloseRequested?()
        return false
    }

    public func windowDidResize(_ notification: Notification) {
        scheduleWindowFrameSave()
        syncSidebarHeaderButtonAlignment()
        workspaceManager.relayoutPanels()
        // The budget is the window's, so crossing it changes no core plan with one main;
        // re-project here, dropping a reveal made on the other side.
        let requiresRail = sidebarBudgetRequiresRail
        if requiresRail != lastSidebarBudgetRequiresRail {
            lastSidebarBudgetRequiresRail = requiresRail
            sidebarExpandedByUser = false
            applyEffectiveSidebarProjection()
        }
        reportSurfaceWidth()
    }

    public func windowWillMove(_ notification: Notification) {
        invalidateFrameRestorationAfterUserMove()
    }

    public func windowDidMove(_ notification: Notification) {
        scheduleWindowFrameSave()
    }

    /// A title-bar drag is not a live resize, so it never reached
    /// `windowWillStartLiveResize`. The panel-layout snapshot from the previous
    /// action would otherwise `setFrame` the window back on the next one. Only
    /// `windowWillMove` sees the drag event; `windowDidMove` does not.
    private func invalidateFrameRestorationAfterUserMove() {
        guard !suppressFrameRestorationMove else { return }
        guard NSApp.currentEvent?.type == .leftMouseDragged else { return }
        panelFramePreservationGeneration &+= 1
    }

    /// Move and resize fire for every step of a drag, and a programmatic
    /// resize (AX, a tiling tool) never ends a live resize: save once the
    /// window settles.
    private func scheduleWindowFrameSave() {
        windowFrameSave?.cancel()
        let save = DispatchWorkItem { [weak self] in self?.saveWindowFrame() }
        windowFrameSave = save
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3, execute: save)
    }

    public func windowWillStartLiveResize(_ notification: Notification) {
        // A real drag supersedes any delayed frame restoration queued by panel layout.
        panelFramePreservationGeneration &+= 1
    }

    /// Lxapps this window shows: its main and any asides.
    var presentedAppIds: Set<String> {
        var ids = Set(asideViewControllers.keys)
        if let main = currentViewController?.appId ?? declaredBrowserOwnerAppId {
            ids.insert(main)
        }
        return ids
    }

    /// Report the content width to the Adaptive Surface Layout core so it
    /// resolves the sizeClass (with hysteresis). This is what makes macOS
    /// drive the new shared-core model from real window geometry.
    func reportSurfaceWidth() {
        guard !isApplyingSurfaceSizeClass else { return }
        guard let appId = currentViewController?.appId ?? declaredBrowserOwnerAppId,
              let windowWidth = window?.contentView?.frame.width, windowWidth > 0,
              SurfaceViewportPresenter.admits(appId: appId, from: window) else { return }
        // Size class uses the complete client area; the live sidebar width is
        // reported separately so physical aside admission uses real workspace.
        let sidebarWidth = sidebarChromeEnabled
            ? max(0, sidebarWidthConstraint?.constant ?? Layout.sidebarWidth)
            : 0
        _ = setSurfaceLayoutMetrics(appId, Double(windowWidth), Double(sidebarWidth))
    }

    /// Apply the shared core's hysteresis-resolved shell size class (`compact` | `regular`)
    /// and width-budgeted switcher form (`sidebar` | `rail` | `none`).
    func applySurfaceLayoutProjection(_ rawValue: String, switcherForm: String? = nil) {
        guard let next = ShellSizeClass(rawValue: rawValue) else { return }
        browserCoordinator.setCompactProjection(
            deviceCompactProjectionEnabled && next == .compact
        )
        let nextCoreRail = switcherForm == "rail"
        let projectionChanged = next != surfaceSizeClass || nextCoreRail != coreRequestsRail
        if next != surfaceSizeClass {
            sidebarExpandedByUser = false
            surfaceSizeClass = next
        }
        coreRequestsRail = nextCoreRail
        isApplyingSurfaceSizeClass = true
        applyEffectiveSidebarProjection()
        isApplyingSurfaceSizeClass = false

        // Sidebar width participates in physical aside admission. Re-report
        // once after the adaptive projection changes it; the repeated plan has
        // the same size class and therefore terminates here without recursion.
        if projectionChanged {
            reportSurfaceWidth()
        }
    }

    /// Free horizontal budget (`windowWidth - visibleAsideWidth`) available for
    /// sidebar + main. Expanding the sidebar requires `>= 820 pt` (`220 + 600`)
    /// so the main pane stays `regular` (`>= 600 pt`).
    private var sidebarBudgetRequiresRail: Bool {
        if coreRequestsRail { return true }
        guard let windowWidth = window?.contentView?.frame.width, windowWidth > 0 else {
            return false
        }
        let dockedAsideWidth = max(0, cardLeadingPanelInset) + max(0, -(cardTrailingConstraint?.constant ?? 0))
        let freeWidth = max(0, windowWidth - dockedAsideWidth)
        return freeWidth < 820
    }

    // MARK: - Sidebar Interface Setup

    private func setupSidebarInterface() {
        guard let window = self.window, let contentView = window.contentView else { return }

        let sidebar = SidebarView()
        sidebar.translatesAutoresizingMaskIntoConstraints = false
        // Navigation from a peek also closes it; toggles below leave it open.
        // Every sidebar main entry is an intent to see main: a maximized aside
        // goes back to its dock first, the selected entry included.
        sidebar.onAppPageSelected = { [weak self] appId, itemIndex in
            self?.restoreMaximizedAsideForMainIntent()
            self?.handleSidebarPageSelection(appId: appId, itemIndex: itemIndex)
            self?.endSidebarPeek(animated: true)
        }
        sidebar.onAppSelected = { [weak self] appId in
            self?.restoreMaximizedAsideForMainIntent()
            self?.handleSidebarAppSelection(appId: appId)
            self?.endSidebarPeek(animated: true)
        }
        sidebar.onAppCloseRequested = { [weak self] appId in
            self?.closeTab(appId)
        }
        sidebar.onManagedMainContextMenuRequested = { [weak self] surfaceId, event, view in
            self?.managedMainContextMenuHandler?(surfaceId, event, view) ?? false
        }
        sidebar.onManagedMainRenameCommitted = { [weak self] surfaceId, title in
            self?.managedMainRenameHandler?(surfaceId, title)
        }
        sidebar.onHideRequested = { [weak self] in
            self?.hideSidebar()
        }
        sidebar.onShowRequested = { [weak self] in
            self?.showSidebar()
        }
        sidebar.onPeekRequested = { [weak self] in
            self?.beginSidebarPeek()
        }
        sidebar.onPeekDismissRequested = { [weak self] in
            self?.endSidebarPeek(animated: true)
        }
        sidebar.onWidthChanged = { [weak self] width, animated in
            self?.updateSidebarWidth(width, animated: animated)
        }
        sidebar.trafficLightClearanceProvider = { [weak self] in
            self?.trafficLightClearance() ?? SidebarView.Layout.railWidth
        }
        sidebar.onAddRequested = { [weak self] in
            guard let self else { return }
            if self.managedMainAddHandler?() != true {
                self.browserCoordinator.addTab()
            }
            self.endSidebarPeek(animated: true)
        }
        sidebar.onSiteOpen = { [weak self] url in
            self?.browserCoordinator.openSite(url: url)
            self?.endSidebarPeek(animated: true)
        }
        sidebar.onOpenBookmarks = { [weak self] in
            self?.browserCoordinator.openBookmarks()
            self?.endSidebarPeek(animated: true)
        }
        sidebar.reloadPins()
        sidebar.onActiveGroupHeaderClicked = { [weak self] in
            self?.restoreMaximizedAsideForMainIntent() ?? false
        }
        sidebar.onAsideTabDropped = { payload in
            switch payload.kind {
            case .lxapp:
                return promoteAsideLxappToMain(payload.surfaceId)
            case .browser:
                return LxAppSurface.promoteBrowserAsideTab(surfaceId: payload.surfaceId)
            }
        }
        sidebar.onBrowserTabSelected = { [weak self] id in
            self?.restoreMaximizedAsideForMainIntent()
            self?.browserCoordinator.selectTab(id: id)
            self?.endSidebarPeek(animated: true)
        }
        sidebar.onBrowserTabCloseRequested = { [weak self] id in
            self?.browserCoordinator.closeTab(id: id)
        }
        sidebar.onBrowserTabCloseOtherRequested = { [weak self] id in
            self?.closeMainAreaRows(around: id, below: false)
        }
        sidebar.onBrowserTabCloseTabsBelowRequested = { [weak self] id in
            self?.closeMainAreaRows(around: id, below: true)
        }
        sidebar.onBrowserTabMoveToSidePanelRequested = { [weak self] id in
            self?.browserCoordinator.moveTabToSidePanel(id: id)
        }
        sidebar.onPanelItemToggled = { [weak self] generation, actionID, source in
            switch source {
            case .runtime:
                // The runtime publishes the app event the declaring lxapp is
                // listening for; no host sits in between.
                _ = shellActivate(generation, actionID)
            case .staticSettings:
                guard let source = self?.staticSettingsSource else { return }
                if !source.activate(itemID: actionID, using: resolveSettingsDestination) {
                    LXLog.error(
                        "static Settings destination resolution failed",
                        category: "LxAppShell"
                    )
                }
            }
        }
        sidebar.onUpdateActionRequested = { [weak self] state in
            switch state {
            case .store:
                self?.applyPendingHostUpdate()
            case .ready:
                self?.presentUpdateReadyCard(infoJSON: self?.pendingUpdateInfoJSON ?? "{}")
            case .available:
                _ = onAppEvent(AppEvent.updateInstallClick, "")
            }
        }
        sidebarView = sidebar
        sidebarSlot.translatesAutoresizingMaskIntoConstraints = false
        sidebarSlot.isHidden = true
        contentView.addSubview(sidebarSlot)
        contentView.addSubview(sidebar)
        // A declaration that arrived before this view existed is held on the
        // shell, not lost; project it now that there is something to draw it.
        applyRuntimeSidebarActions()

        // A peek grows over the workspace. The permanent material stays in the committed slot.
        let backing = SidebarBackdrop(.docked)
        backing.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(backing, positioned: .below, relativeTo: sidebar)

        // Keep the gaps around the content cards opaque.
        let base = LxAppHostThemeLayerView(role: .shell)
        base.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(base, positioned: .below, relativeTo: backing)

        // Shadow wrapper — provides elevation shadow without clipping
        let shadowWrapper = NSView()
        shadowWrapper.translatesAutoresizingMaskIntoConstraints = false
        shadowWrapper.wantsLayer = true
        shadowWrapper.layer?.shadowColor = NSColor.black.cgColor
        shadowWrapper.layer?.shadowOpacity = 0.15
        shadowWrapper.layer?.shadowRadius = 8
        shadowWrapper.layer?.shadowOffset = CGSize(width: -2, height: 0)
        // Extend only the live card's leading edge. Its existing anchors still
        // own the viewport, including when a docked aside changes the card.
        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            let extensionView = LxAppPageExtension(frame: .zero)
            extensionView.translatesAutoresizingMaskIntoConstraints = false
            extensionView.automaticallyPlacesContentView = false
            extensionView.contentView = shadowWrapper
            contentView.addSubview(extensionView, positioned: .below, relativeTo: backing)
            NSLayoutConstraint.activate([
                extensionView.leadingAnchor.constraint(equalTo: contentView.leadingAnchor),
                extensionView.trailingAnchor.constraint(equalTo: shadowWrapper.trailingAnchor),
                extensionView.topAnchor.constraint(equalTo: shadowWrapper.topAnchor),
                extensionView.bottomAnchor.constraint(equalTo: shadowWrapper.bottomAnchor),
            ])
        } else {
            contentView.addSubview(shadowWrapper)
        }
        #else
        contentView.addSubview(shadowWrapper)
        #endif

        // Content container — floating panel with rounded corners, clips content
        // The native card is also the page's pre-first-paint placeholder.
        let right = LxAppPageCard(cornerRadius: Layout.contentPanelCornerRadius)
        right.translatesAutoresizingMaskIntoConstraints = false
        shadowWrapper.addSubview(right)
        contentPanelView = right

        // Navigation toolbar
        let toolbar = MacNavigationToolbar()
        toolbar.pageState = { [weak self] in self?.currentViewController?.pageNavigationState }
        toolbar.translatesAutoresizingMaskIntoConstraints = false
        toolbar.onNavigationAction = { [weak self] action in
            // The bar shows the state of the app that last published it; a
            // declared surface (e.g. the host's home) does not move the tab
            // manager, so its active tab can name another app.
            guard let appId = NavigationBarStateManager.shared.currentAppId
                ?? self?.tabManager.activeTab?.appId
            else { return }
            switch action {
            case "back":
                let _ = onLxappEvent(appId, LxAppEvent.navigationClick, LxAppEvent.navigationActionBack)
            case "home":
                let _ = onLxappEvent(appId, LxAppEvent.navigationClick, LxAppEvent.navigationActionHome)
            case "refresh":
                let _ = onLxappEvent(appId, LxAppEvent.navigationClick, LxAppEvent.navigationActionRefresh)
            default:
                break
            }
        }
        toolbar.onHostAction = { [weak self] actionID in
            self?.toolbarHostActionHandler?(actionID)
        }
        navigationToolbar = toolbar
        let workspace = workspaceManager.workspaceView
        workspace.addSubview(toolbar)
        workspaceManager.attachBelowToolbar(toolbar)

        installMainAsideDropZone(in: contentView)
        workspaceManager.configure(
            overlayParent: contentView,
            sidebar: sidebarSlot,
            padding: Layout.contentPanelPadding
        ) { [weak self] trailingInset, bottomInset, topInset, leadingInset in
            guard let self else { return }
            self.cardTrailingConstraint?.constant = -trailingInset
            self.cardBottomConstraint?.constant = -bottomInset
            self.cardTopConstraint?.constant = topInset
            self.cardLeadingPanelInset = leadingInset
            let sidebarBase = self.sidebarWidthConstraint?.constant ?? Layout.sidebarWidth
            self.contentLeadingConstraint?.constant = self.contentLeading(forSidebarWidth: sidebarBase)
            // The card width changed; re-report so the lxapp re-adapts its layout.
            self.reportSurfaceWidth()
        }

        configureSidebarRevealButton()
        contentView.addSubview(sidebarRevealButton, positioned: .above, relativeTo: sidebar)

        let workspaceRoot = workspaceManager.rootView
        workspaceRoot.translatesAutoresizingMaskIntoConstraints = false
        right.content.addSubview(workspaceRoot)

        // Layout constraints
        let sidebarWidth = sidebarSlot.widthAnchor.constraint(equalToConstant: Layout.sidebarWidth)
        sidebarWidthConstraint = sidebarWidth
        // The sidebar follows its slot; a peek swaps this for its own width.
        let followSlot = sidebar.widthAnchor.constraint(equalTo: sidebarSlot.widthAnchor)
        sidebarFollowsSlotConstraint = followSlot
        sidebarPeekWidthConstraint = sidebar.widthAnchor.constraint(equalToConstant: 0)

        let p = Layout.contentPanelPadding
        let contentLeading = shadowWrapper.leadingAnchor.constraint(equalTo: contentView.leadingAnchor, constant: Layout.sidebarWidth)
        contentLeadingConstraint = contentLeading
        let cardTrailing = shadowWrapper.trailingAnchor.constraint(equalTo: contentView.trailingAnchor, constant: -p)
        cardTrailingConstraint = cardTrailing
        let cardBottom = shadowWrapper.bottomAnchor.constraint(equalTo: contentView.bottomAnchor, constant: -p)
        cardBottomConstraint = cardBottom
        let cardTop = shadowWrapper.topAnchor.constraint(equalTo: topAccessoryContainer.bottomAnchor, constant: p)
        cardTopConstraint = cardTop
        let workspaceBottom = workspaceRoot.bottomAnchor.constraint(equalTo: right.content.bottomAnchor)

        // Full-width accessory strip above everything (height 0 unless a host sets
        // one). Added last so it sits on top in z-order.
        topAccessoryContainer.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(topAccessoryContainer)
        let topAccessoryHeight = topAccessoryContainer.heightAnchor.constraint(equalToConstant: 0)
        topAccessoryHeightConstraint = topAccessoryHeight

        NSLayoutConstraint.activate([
            topAccessoryContainer.topAnchor.constraint(equalTo: contentView.topAnchor),
            topAccessoryContainer.leadingAnchor.constraint(equalTo: contentView.leadingAnchor),
            topAccessoryContainer.trailingAnchor.constraint(equalTo: contentView.trailingAnchor),
            topAccessoryHeight,

            base.topAnchor.constraint(equalTo: topAccessoryContainer.bottomAnchor),
            backing.topAnchor.constraint(equalTo: sidebarSlot.topAnchor),
            backing.leadingAnchor.constraint(equalTo: sidebarSlot.leadingAnchor),
            backing.trailingAnchor.constraint(equalTo: sidebarSlot.trailingAnchor),
            backing.bottomAnchor.constraint(equalTo: sidebarSlot.bottomAnchor),
            base.leadingAnchor.constraint(equalTo: sidebarSlot.trailingAnchor),
            base.trailingAnchor.constraint(equalTo: contentView.trailingAnchor),
            base.bottomAnchor.constraint(equalTo: contentView.bottomAnchor),

            sidebar.topAnchor.constraint(equalTo: topAccessoryContainer.bottomAnchor),
            sidebar.leadingAnchor.constraint(equalTo: contentView.leadingAnchor),
            sidebar.bottomAnchor.constraint(equalTo: contentView.bottomAnchor),
            followSlot,
            sidebarSlot.topAnchor.constraint(equalTo: sidebar.topAnchor),
            sidebarSlot.leadingAnchor.constraint(equalTo: sidebar.leadingAnchor),
            sidebarSlot.bottomAnchor.constraint(equalTo: sidebar.bottomAnchor),
            sidebarWidth,

            cardTop,
            contentLeading,
            cardTrailing,
            cardBottom,

            right.topAnchor.constraint(equalTo: shadowWrapper.topAnchor),
            right.leadingAnchor.constraint(equalTo: shadowWrapper.leadingAnchor),
            right.trailingAnchor.constraint(equalTo: shadowWrapper.trailingAnchor),
            right.bottomAnchor.constraint(equalTo: shadowWrapper.bottomAnchor),

            toolbar.topAnchor.constraint(equalTo: workspace.topAnchor),
            toolbar.leadingAnchor.constraint(equalTo: workspace.leadingAnchor),
            toolbar.trailingAnchor.constraint(equalTo: workspace.trailingAnchor),

            workspaceRoot.topAnchor.constraint(equalTo: right.content.topAnchor),
            workspaceRoot.leadingAnchor.constraint(equalTo: right.content.leadingAnchor),
            workspaceRoot.trailingAnchor.constraint(equalTo: right.content.trailingAnchor),
            workspaceBottom,

            sidebarRevealButton.leadingAnchor.constraint(equalTo: contentView.leadingAnchor, constant: Layout.sidebarRevealButtonLeadingInset),
            sidebarRevealButton.bottomAnchor.constraint(equalTo: contentView.bottomAnchor, constant: -Layout.sidebarRevealButtonBottomInset),
            sidebarRevealButton.widthAnchor.constraint(equalToConstant: Layout.sidebarRevealButtonSize.width),
            sidebarRevealButton.heightAnchor.constraint(equalToConstant: Layout.sidebarRevealButtonSize.height),
        ])

        syncSidebarHeaderButtonAlignment()
        restoreSidebarState()
        refreshSidebarVisibilityUI()
    }

    /// Apply the persisted sidebar width/mode before the first visibility
    /// refresh. Runs once; unlocks persistSidebarState.
    private func restoreSidebarState() {
        defer { sidebarStateRestored = true }
        guard sidebarChromeEnabled, let sidebarView else { return }

        let persisted = LxAppShellPersistence.sidebarState
        if let width = persisted?.expandedWidth {
            lastExpandedSidebarWidth = min(
                max(width, SidebarView.Layout.expandedWidth), SidebarView.Layout.maxWidth)
        }
        userSidebarMode = persisted?.mode
        let targetWidth: CGFloat
        switch userSidebarMode {
        case .rail:
            sidebarView.setCompactMode(true)
            targetWidth = sidebarView.compactWidth
        case .expanded, nil:
            targetWidth = lastExpandedSidebarWidth
        }
        sidebarWidthConstraint?.constant = targetWidth
        contentLeadingConstraint?.constant = contentLeading(forSidebarWidth: targetWidth)
    }

    /// Store the settled sidebar mode + expanded width. Called from every
    /// visibility refresh; no-op until restore ran.
    private func persistSidebarState() {
        guard sidebarStateRestored, sidebarChromeEnabled, let sidebarView else { return }
        let width = sidebarWidthConstraint?.constant ?? 0
        // Fully hidden is an app/adaptive projection, not the user's sidebar
        // choice, so it must not overwrite the last expanded/rail state.
        guard width >= Layout.sidebarHiddenThreshold else { return }
        let mode: LxAppShellPersistence.SidebarMode
        if sidebarView.isCompact {
            mode = .rail
        } else {
            mode = .expanded
        }
        userSidebarMode = mode
        LxAppShellPersistence.setSidebarState(
            mode: mode,
            expandedWidth: lastExpandedSidebarWidth
        )
    }

    private func setupNotificationObservers() {
        // Automation is about to mutate a window frame directly. Like a user
        // drag, that supersedes any delayed panel-layout frame restoration —
        // restoring the pre-panel frame afterwards would fight the requested
        // geometry. The notice is posted on the main queue ahead of the frame
        // write, so the bump has to be synchronous with delivery: hopping
        // through a Task would let a restoration already due run first and
        // still read the stale generation.
        automationWindowMutationObserver = NotificationCenter.default.addObserver(
            forName: Notification.Name("LingXiaAutomationWindowMutation"),
            object: nil,
            queue: nil
        ) { [weak self] _ in
            if Thread.isMainThread {
                MainActor.assumeIsolated {
                    self?.panelFramePreservationGeneration &+= 1
                }
            } else {
                Task { @MainActor in
                    self?.panelFramePreservationGeneration &+= 1
                }
            }
        }
        appTerminationObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.willTerminateNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.saveWindowFrame()
            }
        }
        sidebarRefreshObserver = NotificationCenter.default.addObserver(
            forName: .sidebarNeedsRefresh,
            object: nil,
            queue: .main
        ) { [weak self] notification in
            let appId = notification.object as? String
            MainActor.assumeIsolated {
                guard let self, let appId else { return }
                self.scheduleHostChromeSync(appId: appId, tabBarChanged: false)
            }
        }
        // A registry answer landed after the paint that asked for it: rebuild
        // the rows so a renamed app or a new icon appears without waiting for
        // some unrelated event to trigger the next relayout.
        lxAppRegistryObserver = NotificationCenter.default.addObserver(
            forName: Lingxia.lxAppRegistryDidChangeNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                self?.sidebarView?.reloadLxAppPresentation()
                LxAppLayoutReconciler.refreshVisibleSlotTabs()
            }
        }
        onLanguageChange { $0.relabelSidebar() }
        tabBarStateObserver = NotificationCenter.default.addObserver(
            forName: .tabBarStateChanged,
            object: nil,
            queue: .main
        ) { [weak self] notification in
            let appId = notification.object as? String
            MainActor.assumeIsolated {
                guard let self, let appId else {
                    // No shell to apply to: resolve awaited callers anyway.
                    if let appId { TabBarUpdateWaiters.complete(appId) }
                    return
                }
                self.scheduleHostChromeSync(appId: appId, tabBarChanged: true)
            }
        }
    }

    /// One tab click makes the runtime sync host chrome several times (before
    /// and after the navigate, after the click, on page show). Applying each
    /// one rebuilt the sidebar four to five times on the main queue *before*
    /// Core Animation committed the page swap, which is what held the new page
    /// off screen for ~100ms. Collect them and apply once, on a later pass.
    private func scheduleHostChromeSync(appId: String, tabBarChanged: Bool) {
        pendingHostChromeSync[appId] = (pendingHostChromeSync[appId] ?? false) || tabBarChanged
        guard !hostChromeSyncScheduled else { return }
        hostChromeSyncScheduled = true
        // A plain `main.async` still runs inside this run-loop pass, ahead of
        // the CA commit; a timer fires on the next pass, after it.
        DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(1)) { [weak self] in
            self?.flushHostChromeSync()
        }
    }

    private func flushHostChromeSync() {
        hostChromeSyncScheduled = false
        // Take the batch first: a sync posted during this pass re-arms a new one.
        let pending = pendingHostChromeSync
        pendingHostChromeSync = [:]
        for (appId, tabBarChanged) in pending {
            sidebarView?.refreshAppGroup(appId: appId)
            if tabBarChanged {
                refreshNavigationBar(for: appId)
            }
            // Only the mounted main re-asserts the selection. Any app with a
            // managed surface used to pass here, so a tab click in app B also
            // re-selected app A for a moment and the accordion collapsed and
            // re-expanded B on every click.
            if attachedMainAppId == appId {
                sidebarView?.setActiveHighlight(appId: managedMainSurfaceByLxappId[appId] ?? appId)
            }
            if tabBarChanged {
                reconcileSidebarAutoHide()
                // Applied: resolve awaited `lx.app.tabBar.update()` callers.
                TabBarUpdateWaiters.complete(appId)
            }
        }
    }

    // MARK: - Sidebar Actions

    /// Activate (show/focus) a companion (aside) lxapp's surface — its sidebar
    /// entry must not switch the main, and must not close the aside. Wired by the
    /// AppUI runtime to show the managed surface. Closing stays the sidebar action's job.
    var onAsideActivateRequested: ((String) -> Void)?

    /// Fired right before the active main changes (lxapp/browser switch), so the
    /// AppUI runtime can collapse any fullscreen-expanded aside back to docked.
    var onMainWillSwitch: (() -> Void)?

    /// Take a maximized aside back to its dock; returns whether one was
    /// maximized. Wired by the AppUI runtime to the core slot state.
    var onRestoreMaximizedAside: (() -> Bool)?

    /// An lxapp shown in side panel `id` was closed by the runtime (not by
    /// the panel), so the panel holds nothing. Wired by the AppUI runtime to
    /// release the panel as the panel's own close does.
    var onAsideLxAppClosed: ((String) -> Void)?

    /// A user intent to see main (draft §3.3): restore a maximized aside before
    /// the switch, also when the target is the main already showing. The aside
    /// keeps its size and its page.
    @discardableResult
    func restoreMaximizedAsideForMainIntent() -> Bool {
        onRestoreMaximizedAside?() ?? false
    }

    /// Whether `id`'s aside panel is currently expanded fullscreen.
    func isPanelFullscreen(id: String) -> Bool {
        workspaceManager.isPanelFullscreen(id: id)
    }

    /// Companion (aside) lxapps never enter the sidebar — sidebar tabs
    /// represent mains only. Switching between aside lxapps lives in the lxapp
    /// slot's header tab strip, exactly like the browser slot's title tabs.
    func registerAsideLxApp(appId: String, surfaceId: String) {
        // Intentionally no sidebar entry; the slot strip is fed by the layout
        // reconciler from the plan's asideSlots.
    }

    func unregisterAsideLxApp(appId: String) {
        // No sidebar entry to remove (see registerAsideLxApp). Clear any
        // companion row that predates this rule.
        if tabManager.tabs.contains(where: { $0.appId == appId && $0.asideSurfaceId != nil }) {
            tabManager.closeTab(appId: appId)
        }
    }

    /// Switch the main to an lxapp from its sidebar group header — no specific
    /// page, so an lxapp with no tabBar items is still switchable. A companion
    /// (aside) lxapp instead toggles its surface and never takes the main.
    func handleSidebarAppSelection(appId: String) {
        if managedMainSurfaceIDs.contains(appId) {
            managedMainActivateHandler?(appId)
            sidebarView?.setActiveHighlight(appId: appId)
            return
        }
        if let tab = tabManager.tabs.first(where: { $0.appId == appId }),
           let surfaceId = tab.asideSurfaceId {
            onAsideActivateRequested?(surfaceId)
            return
        }
        if browserCoordinator.isActive {
            switchToTab(appId)
        } else if tabManager.activeTab?.appId != appId {
            tabManager.selectTab(appId: appId)
        }
        sidebarView?.setActiveHighlight(appId: appId)
    }

    func handleSidebarPageSelection(appId: String, itemIndex: Int) {
        let providerAppId = managedMainLxappBySurfaceId[appId] ?? appId
        if managedMainSurfaceIDs.contains(appId) {
            // Already showing this lxapp: skip activate. Re-entering
            // setActiveMainSurface remounts the current page and races
            // SwitchTab, which is the "tab click does nothing" report.
            if attachedMainAppId != providerAppId {
                managedMainActivateHandler?(appId)
            }
        } else if browserCoordinator.isActive {
            switchToTab(providerAppId)
        } else if tabManager.activeTab?.appId != providerAppId {
            tabManager.selectTab(appId: providerAppId)
        }

        // The runtime event owns page creation and committed navigation. Its
        // Apple callback attaches the target WebView; navigating optimistically
        // here would deliver the same switch again through the controller event.
        sidebarView?.setActiveHighlight(appId: appId, pageIndex: itemIndex)
        let _ = onLxappEvent(providerAppId, LxAppEvent.tabBarClick, String(itemIndex))
    }

    /// How far the sidebar must reach to hold the window controls: the cluster
    /// we lay out ourselves, plus a fixed gap after it.
    private func currentTrafficLightClearance() -> CGFloat {
        guard let window = self.window as? LxAppWindow, !window.trafficLightsHidden else {
            return SidebarView.Layout.railWidth
        }
        return LxAppWindow.trafficLightClusterWidth + Layout.trafficLightTrailingGap
    }

    /// Leading inset for the content card: the sidebar width, or — when the
    /// sidebar is collapsed — the same edge margin the card keeps on its other
    /// three sides, so it never butts against the window edge. Plus any left
    /// dock-panel inset. Single source for every site that positions the card.
    private func contentLeading(forSidebarWidth width: CGFloat) -> CGFloat {
        let base = width < Layout.sidebarHiddenThreshold ? Layout.contentPanelPadding : width
        return base + cardLeadingPanelInset
    }

    private func applyEffectiveSidebarProjection() {
        endSidebarPeek(animated: false)
        guard let constraint = sidebarWidthConstraint else {
            refreshSidebarVisibilityUI()
            return
        }

        let targetWidth: CGFloat
        let iconRail: Bool
        if !sidebarChromeEnabled {
            targetWidth = 0
            iconRail = false
        } else if surfaceSizeClass == .compact
                    || (sidebarBudgetRequiresRail && !sidebarExpandedByUser) {
            targetWidth = sidebarView?.compactWidth ?? Layout.sidebarWidth
            iconRail = true
        } else if userSidebarMode == .rail && !sidebarExpandedByUser {
            targetWidth = sidebarView?.compactWidth ?? Layout.sidebarWidth
            iconRail = true
        } else {
            targetWidth = lastExpandedSidebarWidth
            iconRail = false
        }

        sidebarView?.setCompactMode(iconRail)
        sidebarView?.railExpandEnabled = surfaceSizeClass != .compact
        constraint.constant = targetWidth
        contentLeadingConstraint?.constant = contentLeading(forSidebarWidth: targetWidth)
        browserCoordinator.syncToolbarLeading(
            collapsed: targetWidth < Layout.sidebarHiddenThreshold,
            animated: false
        )
        refreshSidebarVisibilityUI()
    }

    // MARK: - Sidebar peek

    private func beginSidebarPeek() {
        // A peek still sliding shut is finished now, so asking again opens it rather than being ignored.
        if sidebarPeek?.isDismissing == true { endSidebarPeek(animated: false) }
        guard sidebarPeek == nil, sidebarChromeEnabled, let sidebar = sidebarView, sidebar.isCompact,
              let window, let contentView = window.contentView,
              let widthConstraint = sidebarPeekWidthConstraint,
              let followsSlot = sidebarFollowsSlotConstraint,
              let committedWidth = sidebarWidthConstraint?.constant,
              committedWidth >= Layout.sidebarHiddenThreshold
        else { return }
        let peek = SidebarPeekPresentation(
            window: window, container: contentView, sidebar: sidebar,
            widthConstraint: widthConstraint, followsSlot: followsSlot)
        peek.onDismissRequested = { [weak self] in
            self?.endSidebarPeek(animated: true)
        }
        sidebarPeek = peek
        peek.present(
            from: committedWidth,
            to: max(lastExpandedSidebarWidth, SidebarView.Layout.expandedWidth))
    }

    private func endSidebarPeek(animated: Bool) {
        guard let peek = sidebarPeek else { return }
        // An animated close already under way finishes on its own.
        guard !peek.isDismissing || !animated else { return }
        peek.dismiss(to: sidebarWidthConstraint?.constant ?? 0, animated: animated) { [weak self] in
            guard let self, self.sidebarPeek === peek else { return }
            self.sidebarPeek = nil
        }
    }

    /// Cmd+Option+\: collapse the side panel slot or bring it back. Focus
    /// follows: into the aside page when it returns, back to the main when it
    /// goes away.
    func toggleLxappAsideFromKeyboard() -> Bool {
        // Any live lxapp reaches the window's graph; a collapsed slot's child
        // is one when no lxapp main is attached (a native or browser main).
        guard let appId = attachedMainAppId ?? LxAppTabManager.shared.activeTab?.appId
            ?? LxAppLayoutReconciler.lxappAsideChildId() else { return false }
        switch toggleAsideSlotCollapsed(appId, "panel") {
        case 1:
            if let target = Self.mainFocusTarget(in: workspaceManager.rootView) {
                window?.makeFirstResponder(target)
            }
        case 2:
            // The reconciler shows the panel on this pass; focus once it is in.
            DispatchQueue.main.async { [weak self] in
                guard let self,
                      let id = LxAppLayoutReconciler.activeLxappAsideId(),
                      let panel = self.workspaceManager.panelContentView(id: id),
                      let webView = Self.firstWebView(in: panel) else { return }
                self.window?.makeFirstResponder(webView)
            }
        default:
            return false
        }
        return true
    }

    /// Focus follows a slot maximize (spec §4.6): into the covering aside's
    /// page, so Escape and Backspace act on it at once, and back to the main
    /// page when the slot restores, whichever way it did. The reconciler
    /// shows the panel on this pass; focus once it is in.
    func asideSlotMaximizeDidChange(maximized: Bool, panelId: String?) {
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            let target: NSView?
            if maximized {
                target = panelId.flatMap { self.workspaceManager.panelContentView(id: $0) }
            } else {
                target = self.currentViewController?.view ?? self.workspaceManager.contentContainer
            }
            let responder: NSView? = maximized
                ? target.flatMap { Self.firstWebView(in: $0) }
                : target.flatMap { Self.mainFocusTarget(in: $0) }
            guard let responder else { return }
            self.window?.makeFirstResponder(responder)
        }
    }

    /// The main's page: its web view, or a GPU page, which draws without one.
    private static func mainFocusTarget(in view: NSView) -> NSView? {
        if let webView = firstWebView(in: view) { return webView }
        return firstGpuPage(in: view)
    }

    private static func firstGpuPage(in view: NSView) -> NSView? {
        if view is GpuPageView, !view.isHidden { return view }
        for subview in view.subviews where !subview.isHidden {
            if let page = firstGpuPage(in: subview) { return page }
        }
        return nil
    }

    private static func firstWebView(in view: NSView) -> NSView? {
        #if !LINGXIA_NO_WEBVIEW
        if let webView = view as? WKWebView, !webView.isHidden { return webView }
        for subview in view.subviews where !subview.isHidden {
            if let webView = firstWebView(in: subview) { return webView }
        }
        #endif
        return nil
    }

    /// Cmd+\: pin or collapse the sidebar, or toggle the peek where pinning
    /// is unavailable.
    func toggleSidebarFromKeyboard() -> Bool {
        guard sidebarChromeEnabled, let sidebar = sidebarView else { return false }
        if surfaceSizeClass == .compact {
            if sidebarPeek != nil {
                endSidebarPeek(animated: true)
            } else {
                beginSidebarPeek()
            }
        } else if (sidebarWidthConstraint?.constant ?? 0) < Layout.sidebarHiddenThreshold {
            setSidebarVisible(true, animated: true)
        } else if sidebar.isCompact {
            showSidebar()
        } else {
            hideSidebar()
        }
        return true
    }

    private func hideSidebar() {
        guard surfaceSizeClass != .compact else { return }
        endSidebarPeek(animated: false)
        sidebarExpandedByUser = false
        collapseSidebarToRail(animated: true)
    }

    private func showSidebar() {
        guard surfaceSizeClass != .compact else { return }
        userSidebarMode = .expanded
        if sidebarBudgetRequiresRail {
            sidebarExpandedByUser = true
        }
        sidebarView?.setCompactMode(false)
        // Pinning a peek: the sidebar is already drawn expanded, so it holds
        // its width while the workspace slides over to make room.
        let pinningPeek = sidebarPeek.map { !$0.isDismissing } ?? false
        if pinningPeek { sidebarPeek?.finishAsPin() }
        updateSidebarWidth(lastExpandedSidebarWidth, animated: true)
        if pinningPeek {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.22) { [weak self] in
                MainActor.assumeIsolated { self?.endSidebarPeek(animated: false) }
            }
        }
    }

    private func collapseSidebarToRail(animated: Bool) {
        guard surfaceSizeClass != .compact else {
            applyEffectiveSidebarProjection()
            return
        }
        sidebarExpandedByUser = false
        guard sidebarChromeEnabled, let sidebarView else {
            setSidebarVisible(false, animated: animated)
            return
        }

        if let width = sidebarWidthConstraint?.constant,
           width > Layout.sidebarHiddenThreshold,
           !sidebarView.isCompact {
            lastExpandedSidebarWidth = width
        }

        sidebarView.setCompactMode(true)
        updateSidebarWidth(sidebarView.compactWidth, animated: animated)
    }

    private func setSidebarVisible(_ visible: Bool, animated: Bool) {
        endSidebarPeek(animated: false)
        guard let constraint = sidebarWidthConstraint else { return }
        guard sidebarChromeEnabled else {
            sidebarView?.setCompactMode(false)
            constraint.constant = 0
            contentLeadingConstraint?.constant = cardLeadingPanelInset
            refreshSidebarVisibilityUI()
            return
        }

        let isVisible = constraint.constant >= Layout.sidebarHiddenThreshold
        if isVisible == visible {
            // Expanding an already-visible rail is a user reveal gesture only;
            // configuration passes (applySidebarMode at startup) must leave a
            // user-chosen rail alone.
            if visible,
               surfaceSizeClass == .regular,
               !sidebarBudgetRequiresRail,
               sidebarView?.isCompact == true,
               userSidebarMode != .rail {
                sidebarView?.setCompactMode(false)
                updateSidebarWidth(lastExpandedSidebarWidth, animated: animated)
            } else {
                refreshSidebarVisibilityUI()
            }
            return
        }

        if isVisible && constraint.constant > Layout.sidebarHiddenThreshold
            && !(sidebarView?.isCompact ?? false) {
            lastExpandedSidebarWidth = constraint.constant
        }

        // Revealing always returns to the expanded layout. Reset while still
        // hidden (width 0) so the switch is invisible.
        if visible {
            sidebarView?.setCompactMode(sidebarBudgetRequiresRail)
        }

        let targetWidth: CGFloat = visible
            ? (sidebarBudgetRequiresRail
                ? sidebarView?.compactWidth ?? Layout.sidebarWidth
                : lastExpandedSidebarWidth)
            : 0
        let sidebarHidden = !visible
        let targetContentLeading = contentLeading(forSidebarWidth: targetWidth)

        if animated {
            NSAnimationContext.runAnimationGroup({ context in
                context.duration = 0.25
                context.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
                constraint.animator().constant = targetWidth
                contentLeadingConstraint?.animator().constant = targetContentLeading
                browserCoordinator.syncToolbarLeading(collapsed: sidebarHidden, animated: true)
            }, completionHandler: {
                MainActor.assumeIsolated { [weak self] in
                    self?.refreshSidebarVisibilityUI()
                }
            })
        } else {
            constraint.constant = targetWidth
            contentLeadingConstraint?.constant = targetContentLeading
            browserCoordinator.syncToolbarLeading(collapsed: sidebarHidden, animated: false)
            refreshSidebarVisibilityUI()
        }
    }

    func updateSidebarWidth(_ width: CGFloat, animated: Bool) {
        guard let constraint = sidebarWidthConstraint else { return }

        if sidebarBudgetRequiresRail,
           animated,
           width >= SidebarView.Layout.expandedWidth,
           sidebarView?.isCompact == false {
            sidebarExpandedByUser = true
        }

        // Remember only settled, genuinely-expanded widths — never the icon
        // rail or transient live-drag widths — so expanding always restores the
        // pre-collapse width.
        if animated && width > Layout.sidebarHiddenThreshold && !(sidebarView?.isCompact ?? false) {
            lastExpandedSidebarWidth = width
        }

        let sidebarHidden = width < Layout.sidebarHiddenThreshold
        let targetContentLeading = contentLeading(forSidebarWidth: width)

        if animated {
            NSAnimationContext.runAnimationGroup({ context in
                context.duration = 0.2
                context.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
                constraint.animator().constant = width
                contentLeadingConstraint?.animator().constant = targetContentLeading
                browserCoordinator.syncToolbarLeading(collapsed: sidebarHidden, animated: true)
            }, completionHandler: {
                MainActor.assumeIsolated { [weak self] in
                    self?.refreshSidebarVisibilityUI()
                }
            })
        } else {
            constraint.constant = width
            contentLeadingConstraint?.constant = targetContentLeading
            browserCoordinator.syncToolbarLeading(collapsed: sidebarHidden, animated: false)
            refreshSidebarVisibilityUI()
        }
    }

    private func refreshSidebarVisibilityUI() {
        sidebarView?.updateVisibilityState()
        let sidebarHidden = (sidebarWidthConstraint?.constant ?? 0) < Layout.sidebarHiddenThreshold
        // When the chrome is off (auto-hidden / suppressed), the content keeps the
        // same edge margin on the left as it does on the other three sides, so a
        // fully collapsed sidebar leaves a symmetric inset rather than butting the
        // window edge.
        contentLeadingConstraint?.constant = sidebarChromeEnabled
            ? contentLeading(forSidebarWidth: max(0, sidebarWidthConstraint?.constant ?? Layout.sidebarWidth))
            : contentLeading(forSidebarWidth: 0)
        sidebarRevealButton.isHidden = surfaceSizeClass == .compact
            || !sidebarChromeEnabled
            || !sidebarHidden
        browserCoordinator.syncToolbarLeading(collapsed: sidebarHidden, animated: false)
        syncSidebarHeaderButtonAlignment()
        window?.contentView?.layoutSubtreeIfNeeded()
        workspaceManager.relayoutPanels()
        if surfaceSizeClass == .regular && !sidebarBudgetRequiresRail && !isApplyingSurfaceSizeClass {
            persistSidebarState()
        }
        reportSurfaceWidth()
    }

    // MARK: - Tab Lifecycle

    private func setupInitialTab() {
        guard let homeLxAppId = LxAppCore.getHomeLxAppId() else { return }
        let currentLxApp = getCurrentLxApp()
        let currentAppId = currentLxApp.appid.toString()
        let sessionId: UInt64 = (currentAppId == homeLxAppId)
            ? currentLxApp.session_id
            : getLxAppSessionId(homeLxAppId)
        guard sessionId > 0 else {
            LXLog.error("setupInitialTab missing home session for \(homeLxAppId)", category: "LxAppShell")
            return
        }

        let created = createPageInstance(homeLxAppId, "", sessionId, 0, "", false, false)
        let resolvedPath = created.resolved_path.toString()
        let createError = created.error.toString()
        guard created.ok, !resolvedPath.isEmpty else {
            os_log(
                "setupInitialTab rejected by Rust for %@ error=%{public}@",
                log: Self.log,
                type: .info,
                homeLxAppId,
                createError
            )
            return
        }
        storeSession(sessionId, for: homeLxAppId)
        LxAppCore.setCurrentApp(
            appId: homeLxAppId,
            path: resolvedPath,
            pageInstanceId: created.page_instance_id.toString()
        )
        tabManager.addTab(appId: homeLxAppId)
    }

    /// `pageInstanceId` names the page at `path`; nil means the app's current page.
    func openLxApp(appId: String, path: String, pageInstanceId: String?, sessionId: UInt64) {
        pendingInitialMain = nil
        // Opening as a main moves the lxapp out of any aside it was in; its
        // navigation must then reach the main controller.
        detachAsideLxApp(appId: appId)
        storeSession(sessionId, for: appId)
        LxAppCore.setCurrentApp(appId: appId, path: path, pageInstanceId: pageInstanceId)
        tabManager.addTab(appId: appId)
        // A managed main reopened by the runtime (an update restart) has no
        // switcher click behind it: its surface stayed active while its
        // controller was torn down, so nothing mounts the rebuilt one. A native
        // main or browser cover owns the area otherwise; leave it in place.
        if managedMainSurfaceByLxappId[appId] != nil,
           attachedMainAppId == nil,
           managedMainView == nil,
           !browserCoordinator.isActive {
            mountLxAppMainProvider(appId: appId)
        }
        macOSLxApp.navigate(
            appId: appId,
            path: path,
            pageInstanceId: pageInstanceId,
            animationType: .none
        )
    }

    private func switchToTab(_ appId: String) {
        guard let sessionId = resolvedSessionId(for: appId) else {
            LXLog.error("switchToTab missing session for \(appId)", category: "LxAppShell")
            return
        }

        let isNewViewController = viewControllers[appId] == nil

        // Pin the VC before creating pages so a synchronous layout commit can
        // find it. Do not call `resolveMainProviderPath` here: that mints a
        // page while `viewControllers[appId]` is still nil and can nest a
        // second VC. Peek this app's stack-top, else let Rust resolve "".
        let existing = peekExistingPage(for: appId)
        let pathForOpen = existing.path
        let viewController = viewControllers[appId] ?? {
            let vc = macOSLxAppViewController(
                appId: appId,
                path: pathForOpen,
                pageInstanceId: existing.pageInstanceId,
                sessionId: sessionId
            )
            viewControllers[appId] = vc
            return vc
        }()
        viewController.updateSessionId(sessionId)

        if isNewViewController {
            let created = createPageInstance(appId, pathForOpen, sessionId, 0, "", false, true)
            let resolvedPath = created.resolved_path.toString()
            let createError = created.error.toString()
            if !created.ok || resolvedPath.isEmpty {
                os_log(
                    "switchToTab rejected by Rust for %@ error=%{public}@",
                    log: Self.log,
                    type: .info,
                    appId,
                    createError
                )
                // Unpin the VC made for this open: left in place, the next open of this app
                // finds it, skips creating a page and keeps a view with nothing to present.
                if viewControllers[appId] === viewController {
                    viewControllers.removeValue(forKey: appId)
                }
                return
            }
            if viewController.currentPath.isEmpty || viewController.currentPath != resolvedPath {
                viewController.navigate(
                    appId: appId,
                    to: resolvedPath,
                    pageInstanceId: created.page_instance_id.toString(),
                    with: .none
                )
            }
        }

        // The VC + page instance are ready; drive the actual main attach through
        // the surface graph: setActiveMain makes this lxapp's Surface active, then
        // commits a present_layout carrying that Surface id. That fires
        // the layout reconciler synchronously, which calls presentActiveMain to
        // attach this VC. We no longer call presentMain(.lxapp:) here — the graph
        // is the single source of truth for the active-main switch. The reconcile
        // is idempotent, so a redundant plan never re-attaches.
        if managedMainSurfaceByLxappId[appId] == nil {
            // This selection is an explicit activation: publish the one-shot
            // intent so the reconciler highlights it.
            // Managed switcher rows are activated by the runtime before it
            // calls back into this attach primitive; re-entering the runtime
            // here would recurse.
            LxAppLayoutReconciler.requestLxappMainActivation(appId: appId, raiseHost: false)
            // An unchanged plan is not presented again: an app reopened while it is still the
            // active main (a restart, a data profile switch) gets no reconcile, and its rebuilt
            // controller would stay off screen with its page never presenting.
            if setActiveMain(appId), attachedMainAppId != appId {
                mountLxAppMainProvider(appId: appId)
            }
        }
        // The sidebar highlight stays imperative: it is not part of the surface
        // graph, and the selection that originated this switch is the source of
        // truth for what to highlight.
        sidebarView?.setActiveHighlight(appId: managedMainSurfaceByLxappId[appId] ?? appId)
    }

    /// Attach `appId`'s lxapp as the active main, driven by the layout
    /// reconciler from the core's `activeMainId`. Reuses the same
    /// `ensureViewController` / `attachLxAppToMain` machinery `switchToTab` uses,
    /// but never calls back into `tabManager` — the tab/sidebar selection that
    /// originated the switch already ran; routing through the tab manager here
    /// would loop. Idempotent: a no-op when this lxapp is already the attached
    /// main and no other provider occupies the content area (mirrors the aside
    /// reconciler's idempotent fast path — no detach/re-attach, no flicker).
    /// The lxapp id currently attached to the primary content area, or `nil`
    /// when another provider owns it. The reconciler resolves the active
    /// Surface's provider identity before comparing it with this value.
    var attachedMainAppId: String? {
        // "Attached" = the current VC's view is actually mounted, not just same app
        // id — after a restart the rebuilt VC shares the id but the old view is gone.
        guard !browserCoordinator.isActive,
              let currentViewController,
              currentViewController.isViewLoaded,
              currentViewController.view.superview === workspaceManager.contentContainer
        else {
            return nil
        }
        return currentViewController.appId
    }

    /// The core's surface id for main browser tab `tabId` (`browser_main_surface_id`).
    static func browserMainSurfaceId(_ tabId: String) -> String {
        browserMainSurfacePrefix + tabId
    }

    /// The tab behind main browser surface `surfaceId`; nil for any other surface.
    static func browserMainTabId(_ surfaceId: String) -> String? {
        guard surfaceId.hasPrefix(browserMainSurfacePrefix) else { return nil }
        return String(surfaceId.dropFirst(browserMainSurfacePrefix.count))
    }

    private static let browserMainSurfacePrefix = "browser-tab:"

    /// Show the graph's active main in the main area; true when it was not shown yet.
    /// Declared YAML mains other than lxapps are the runtime's to present.
    @discardableResult
    func presentActiveMain(surfaceId: String, kind: String, appId: String?) -> Bool {
        if kind == "lxapp", let appId {
            guard attachedMainAppId != appId else { return false }
            mountLxAppMainProvider(appId: appId)
            return true
        }
        if let tabId = Self.browserMainTabId(surfaceId) {
            guard browserCoordinator.activeTabId != tabId else { return false }
            browserCoordinator.presentInternalBrowserTab(id: tabId)
            return true
        }
        return declaredMainPresenter?(surfaceId) ?? false
    }

    /// Whether native main `view` is what the main area shows.
    func isPresentingManagedMainView(_ view: NSView) -> Bool {
        managedMainView === view && view.superview === workspaceManager.contentContainer
    }

    /// The graph's main order for the sidebar; the next row update renders it.
    func setSidebarMainOrder(_ order: [SidebarMainRow]) {
        sidebarView?.setMainOrder(order)
    }

    /// The rows are built from finished texts: hand them over again in the language now in effect.
    private func relabelSidebar() {
        applyRuntimeSidebarActions()
        updateBrowserMainRows(browserMainRows.ids, activeTabId: browserMainRows.active)
        sidebarView?.reloadLxAppPresentation()
        browserCoordinator.refreshPageSaveButtons()
    }

    /// The sidebar's browser rows: the graph's main browser tabs, in graph order.
    func updateBrowserMainRows(_ tabIds: [String], activeTabId: String?) {
        browserMainRows = (tabIds, activeTabId)
        let rows = tabIds.map { id in
            let row = browserCoordinator.sidebarRow(id: id)
            return (id: id, title: row.title, url: row.url, favicon: row.favicon)
        }
        sidebarBrowserItemCount = rows.count
        sidebarView?.updateBrowserItems(rows, activeId: activeTabId)
        reconcileSidebarAutoHide()
        browserCoordinator.graphMainsDidChange()
    }

    /// The app asks to be in front, wherever the user put its window.
    func comeForward() {
        guard Self.actOutside.take() || comesForward else { return }
        raise()
    }

    /// The app opened something in the window, which stays where the user put it. `nothingNew`:
    /// the main area or the side panel shows it already.
    func orderFrontForOpen(nothingNew: Bool = false, float: Bool = false) {
        guard Self.actOutside.bringsForward(
            putAway: isPutAway,
            appActive: NSApp.isActive,
            driven: DevSession.attached,
            nothingNew: nothingNew,
            float: float
        ) else { return }
        raise()
    }

    /// A float opened over the window. Over one that stays put away it waits, see
    /// `LxAppSurface.hostCameBack`.
    func orderFrontForFloat() {
        if hasShown { orderFrontForOpen(float: true) }
    }

    var isPutAway: Bool { (window as? LxAppWindow)?.isPutAway == true }

    /// Raise this host above other apps. `makeKeyAndOrderFront` only orders
    /// windows of an already-active app. macOS 14+ may still refuse a
    /// background app's self-activation; nothing stronger exists.
    private func raise() {
        willComeUp()
        if window?.isMiniaturized == true { window?.deminiaturize(nil) }
        window?.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    /// The user's last act on the app outside its windows.
    static var actOutside = ActOutside()

    /// Whether this app may put itself over others: it is in front already (the user clicked
    /// it), or no dev session drives it.
    private var comesForward: Bool {
        NSApp.isActive || !DevSession.attached
    }

    /// Orders the window front only while this app is active: an inactive app's window would
    /// rise over other apps' background windows (a `--background` dev session over the user's).
    /// What the user asked for outside the app's windows comes in front.
    func orderFrontIfActive() {
        if Self.actOutside.take() { return raise() }
        guard NSApp.isActive else { return }
        willComeUp()
        window?.makeKeyAndOrderFront(nil)
    }

    /// Select the switcher row for an lxapp opened from JS. Managed rows are
    /// keyed by Surface id; a dynamic open's surface id is the app id.
    func selectSidebarLxApp(appId: String, surfaceId: String) {
        sidebarView?.setActiveHighlight(
            appId: managedMainSurfaceByLxappId[appId] ?? surfaceId
        )
    }

    /// Mount the selected lxapp provider after the Surface graph has accepted
    /// it. Unlike reconciliation this intentionally reattaches an existing VC:
    /// initial declaration registration can publish the active root before its
    /// first page WebView is ready, so provider mount must converge again after
    /// `openSync` completes.
    func mountLxAppMainProvider(appId: String) {
        guard appId != pendingInitialMain else { return }
        LxAppMacAppUIRuntime.active?.detachIndependentPanel(for: appId)
        // Attach via the shared presentMain machinery. switchToTab created the VC
        // (and its page instance) before driving setActiveMain, so the common
        // case finds it ready; fall back to ensureViewController for any
        // reconcile that reaches an appId whose VC was not yet created.
        if let viewController = viewControllers[appId] ?? adoptPromotedAsideLxApp(appId: appId) {
            presentMain(.lxapp(viewController))
        } else if let page = resolveMainProviderPage(for: appId) {
            _ = ensureViewController(
                for: appId, path: page.path, pageInstanceId: page.pageInstanceId)
        }
    }

    /// This app's stack-top page when it is already current; otherwise an
    /// empty path. Empty lets `createPageInstance` resolve the initial route
    /// instead of pinning another lxapp's global current page onto a new VC.
    private func peekExistingPage(for appId: String) -> (path: String, pageInstanceId: String?) {
        let current = getCurrentLxApp()
        guard current.appid.toString() == appId else { return ("", nil) }
        let pageInstanceId = current.page_instance_id.toString()
        return (current.path.toString(), pageInstanceId.isEmpty ? nil : pageInstanceId)
    }

    /// Resolve the page to pin a freshly-created main VC to. A dynamic
    /// open commits its layout before the runtime finishes pushing the target
    /// app onto the navigation stack, so the global current page can still
    /// belong to the previous app at reconcile time; a VC pinned to another
    /// app's page never finds its WebView and stays blank. Resolve within the
    /// target app instead: its own stack-top page when it already leads the
    /// stack, else Rust's page-instance resolution for its current route.
    private func resolveMainProviderPage(
        for appId: String
    ) -> (path: String, pageInstanceId: String?)? {
        let existing = peekExistingPage(for: appId)
        if !existing.path.isEmpty { return existing }
        guard let sessionId = resolvedSessionId(for: appId) else { return nil }
        let created = createPageInstance(appId, "", sessionId, 0, "", false, false)
        let resolvedPath = created.resolved_path.toString()
        guard created.ok, !resolvedPath.isEmpty else {
            os_log(
                "mountLxAppMainProvider could not resolve a page for %@ error=%{public}@",
                log: Self.log,
                type: .info,
                appId,
                created.error.toString()
            )
            return nil
        }
        storeSession(sessionId, for: appId)
        return (resolvedPath, created.page_instance_id.toString())
    }

    /// What can fill the single main content area (`workspaceManager.contentContainer`).
    private enum MainContent {
        case lxapp(macOSLxAppViewController)
        case browser
        case native(NSView)
    }

    /// The single entry point for what occupies the main content area. It
    /// detaches the *other* content type, attaches the target, and applies the
    /// matching chrome — so lxapp and browser activation no longer each
    /// hand-roll their own detach/attach against the shared container.
    private func presentMain(_ content: MainContent) {
        // Switching the active main collapses any fullscreen-expanded aside back
        // to its docked edge — an expanded aside is a temporary maximize, not a
        // new main, so it must not float over the newly-shown main.
        onMainWillSwitch?()
        switch content {
        case .lxapp(let viewController):
            browserCoordinator.deactivate()
            detachManagedMain()
            attachLxAppToMain(viewController)
        case .browser:
            // The browser view is attached by BrowserTabCoordinator.showBrowserView;
            // here we only detach the lxapp and drop its nav toolbar so the
            // toolbar can't sit on top of the browser view.
            LxAppLayoutReconciler.clearLxappMainActivation()
            detachCurrentLxApp()
            detachManagedMain()
            navigationToolbar?.forceHide(true)
            navigationToolbar?.isHidden = true
        case .native(let view):
            browserCoordinator.deactivate()
            detachCurrentLxApp()
            detachManagedMain()
            navigationToolbar?.forceHide(true)
            navigationToolbar?.isHidden = true
            managedMainView = view
            view.translatesAutoresizingMaskIntoConstraints = false
            workspaceManager.contentContainer.addSubview(view)
            NSLayoutConstraint.activate([
                view.topAnchor.constraint(equalTo: workspaceManager.contentContainer.topAnchor),
                view.leadingAnchor.constraint(equalTo: workspaceManager.contentContainer.leadingAnchor),
                view.trailingAnchor.constraint(equalTo: workspaceManager.contentContainer.trailingAnchor),
                view.bottomAnchor.constraint(equalTo: workspaceManager.contentContainer.bottomAnchor),
            ])
        }
    }

    private func detachManagedMain() {
        managedMainView?.removeFromSuperview()
        managedMainView = nil
    }

    func presentManagedMainView(_ view: NSView) {
        presentMain(.native(view))
    }

    func updateManagedMainSurfaces(
        _ items: [LxAppUIActionItem],
        activeId: String?,
        onActivate: @escaping (String) -> Void,
        onClose: @escaping (String) -> Void,
        onAdd: @escaping () -> Bool,
        onContextMenu: @escaping (String, NSEvent, NSView) -> Bool,
        onRename: @escaping (String, String) -> Void
    ) {
        managedMainSurfaceIDs = Set(items.map(\.id))
        managedMainSurfaceByLxappId.removeAll(keepingCapacity: true)
        managedMainLxappBySurfaceId.removeAll(keepingCapacity: true)
        for item in items {
            guard let appId = item.contentAppId else { continue }
            managedMainSurfaceByLxappId[appId] = item.id
            managedMainLxappBySurfaceId[item.id] = appId
        }
        managedMainActivateHandler = onActivate
        managedMainCloseHandler = onClose
        managedMainAddHandler = onAdd
        managedMainContextMenuHandler = onContextMenu
        managedMainRenameHandler = onRename
        let unmanagedTabs = tabManager.tabs.filter {
            managedMainSurfaceByLxappId[$0.appId] == nil
        }
        let activeTab = tabManager.activeTab.flatMap { active in
            managedMainSurfaceByLxappId[active.appId] == nil ? active : nil
        }
        sidebarView?.updateForTabs(unmanagedTabs, activeTab: activeTab)
        sidebarView?.updateManagedMainItems(items, activeId: activeId)
        reconcileSidebarAutoHide()
    }

    /// The sidebar's main-area rows, in order.
    func mainAreaRows() -> [MainAreaRow] {
        sidebarView?.mainAreaRows() ?? []
    }

    /// "Close Others" (`below == false`) or "Close Tabs Below" on the
    /// main-area row `id`: every closable row it names, managed mains and
    /// browser tabs alike, closes through its own provider.
    func closeMainAreaRows(around id: String, below: Bool) {
        let rows = mainAreaRows()
        guard let index = rows.firstIndex(where: { $0.id == id }) else { return }
        let targets = (below ? Array(rows[(index + 1)...]) : rows.filter { $0.id != id })
            .filter(\.closable)
            .map(\.id)
        guard !targets.isEmpty else { return }
        guard let ask = askBeforeClosingMains else {
            closeRows(targets, around: id)
            return
        }
        ask(targets.filter(managedMainSurfaceIDs.contains)) { [weak self] in
            self?.closeRows(targets, around: id)
        }
    }

    private func closeRows(_ targets: [String], around id: String) {
        let shown = sidebarView?.selectedMainAreaRowId()
        let browserTabs = Set(browserCoordinator.tabIds)
        for target in targets {
            if browserTabs.contains(target) {
                browserCoordinator.closeTab(id: target)
            } else if managedMainSurfaceIDs.contains(target) {
                managedMainCloseHandler?(target)
            }
        }
        // A closed main presents its provider's successor (home), even under
        // a browser tab that stays. Show the row that was showing if it
        // stays, else the row the menu was opened on.
        let keep = shown.flatMap { targets.contains($0) ? nil : $0 } ?? id
        if browserTabs.contains(keep) {
            browserCoordinator.selectTab(id: keep)
        } else if managedMainSurfaceIDs.contains(keep) {
            managedMainActivateHandler?(keep)
        }
    }

    func beginManagedMainRename(surfaceId: String) {
        sidebarView?.beginManagedMainRename(surfaceId: surfaceId)
    }

    /// Remove the current lxapp view controller from the main area (pause + detach).
    /// The single place this teardown lives.
    private func detachCurrentLxApp() {
        currentViewController?.pauseNativeComponents()
        currentViewController?.view.removeFromSuperview()
        currentViewController = nil
    }

    private func attachLxAppToMain(_ viewController: macOSLxAppViewController) {
        detachCurrentLxApp()
        currentViewController = viewController
        navigationToolbar?.forceHide(false)

        let container = workspaceManager.contentContainer

        viewController.view.translatesAutoresizingMaskIntoConstraints = false
        container.addSubview(viewController.view)

        NSLayoutConstraint.activate([
            viewController.view.topAnchor.constraint(equalTo: container.topAnchor),
            viewController.view.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            viewController.view.trailingAnchor.constraint(equalTo: container.trailingAnchor),
            viewController.view.bottomAnchor.constraint(equalTo: container.bottomAnchor)
        ])

        container.layoutSubtreeIfNeeded()
        viewController.updateNavigationBar(appId: viewController.appId, path: viewController.currentPath)
        navigationToolbar?.isHidden = false
        navigationToolbar?.forceHide(false)
        navigationToolbar?.refreshCurrentState()
        applyToolbarMode(configuration.toolbar)
        syncSidebarHeaderButtonAlignment()
        viewController.resumeNativeComponents()
        // Now that an lxapp is current and laid out, seed the Adaptive Surface
        // Layout core with the real container width (windowDidResize may have
        // fired before any lxapp was current).
        reportSurfaceWidth()
    }

    func refreshNavigationBar(for appId: String) {
        if let viewController = asideViewControllers[appId] {
            viewController.updateNavigationBar(appId: appId, path: viewController.currentPath)
            return
        }
        guard currentViewController?.appId == appId,
              let viewController = getViewController(for: appId) else {
            return
        }

        viewController.updateNavigationBar(appId: appId, path: viewController.currentPath)
        navigationToolbar?.refreshCurrentState()
        applyToolbarMode(configuration.toolbar)

        workspaceManager.rootView.needsLayout = true
        workspaceManager.rootView.layoutSubtreeIfNeeded()
        contentPanelView?.needsLayout = true
        contentPanelView?.layoutSubtreeIfNeeded()
        window?.contentView?.needsLayout = true
        window?.contentView?.layoutSubtreeIfNeeded()
    }

    private func syncSidebarHeaderButtonAlignment() {
        guard let contentView = window?.contentView else { return }
        contentView.layoutSubtreeIfNeeded()
        let toolbarCenterY: CGFloat
        if let window = window as? LxAppWindow {
            let effectiveCenterY = window.effectiveTrafficLightCenterYFromTop()
            sidebarView?.windowControlsCenterYFromTop = effectiveCenterY
            toolbarCenterY = max(0, effectiveCenterY - Layout.contentPanelPadding)
        } else {
            sidebarView?.windowControlsCenterYFromTop = Layout.toolbarCenterY
            toolbarCenterY = Layout.toolbarCenterY
        }
        browserCoordinator.syncToolbarCenterY(toolbarCenterY)
        browserCoordinator.syncToolbarLeading(collapsed: isSidebarCollapsed(), animated: false)
    }

    private func configureSidebarRevealButton() {
        sidebarRevealButton.translatesAutoresizingMaskIntoConstraints = false
        sidebarRevealButton.isBordered = false
        sidebarRevealButton.bezelStyle = .regularSquare
        sidebarRevealButton.imagePosition = .imageOnly
        sidebarRevealButton.imageScaling = .scaleProportionallyDown
        sidebarRevealButton.image = NSImage(systemSymbolName: "chevron.right", accessibilityDescription: nil)
        sidebarRevealButton.contentTintColor = LxAppHostTheme.mutedForeground
        sidebarRevealButton.followName("lx_sidebar_expand", toolTip: true)
        sidebarRevealButton.target = self
        sidebarRevealButton.action = #selector(sidebarRevealButtonClicked)
        sidebarRevealButton.isHidden = true
    }

    @objc private func sidebarRevealButtonClicked() {
        showSidebar()
    }

    // MARK: - QLPreviewPanel

    override public func acceptsPreviewPanelControl(_ panel: QLPreviewPanel!) -> Bool {
        MainActor.assumeIsolated {
            LxAppFile.qlController != nil
        }
    }

    override public func beginPreviewPanelControl(_ panel: QLPreviewPanel!) {
        MainActor.assumeIsolated {
            guard let panel else { return }
            LxAppFile.qlController?.attach(to: panel)
        }
    }

    override public func endPreviewPanelControl(_ panel: QLPreviewPanel!) {
        MainActor.assumeIsolated {
            LxAppFile.clearQLController()
        }
    }

    // MARK: - Tab Close

    private func closeTab(_ appId: String) {
        if managedMainSurfaceIDs.contains(appId) {
            guard let ask = askBeforeClosingMains else {
                managedMainCloseHandler?(appId)
                return
            }
            ask([appId]) { [weak self] in
                self?.managedMainCloseHandler?(appId)
            }
            return
        }
        closeSession(appId: appId, notifyRuntime: true)
    }

    /// Close an lxapp child from its aside-slot header. This is a real close,
    /// not a panel hide: native acknowledges the session to Rust so the app's
    /// one-region claim is released and a later open may choose another role.
    func closeAsideLxApp(appId: String) {
        closeSession(
            appId: appId,
            notifyRuntime: true,
            closeWindowWhenEmpty: false,
            revealNext: false
        )
    }

    /// Tear down the lxapp provider after its managed main has already been
    /// removed from the surface graph.
    func closeManagedMainLxApp(appId: String) {
        closeSession(
            appId: appId,
            notifyRuntime: true,
            closeWindowWhenEmpty: false,
            revealNext: false
        )
    }

    /// Align an ordinary lxapp tab with the main selected by the surface graph.
    func activateMainLxAppProvider(appId: String) {
        if tabManager.hasTab(for: appId) {
            tabManager.selectTab(appId: appId)
        } else {
            mountLxAppMainProvider(appId: appId)
        }
    }

    /// Runtime-driven close on production macOS (active shell, no controller to emit
    /// `.didClose`). Routes through the shared close path.
    func handleRuntimeClose(appId: String, sessionId: UInt64) {
        guard appSessions[appId] == sessionId else { return }
        closeSession(appId: appId, notifyRuntime: false)
    }

    private func closeSession(
        appId: String,
        notifyRuntime: Bool,
        closeWindowWhenEmpty: Bool = true,
        revealNext: Bool = true
    ) {
        guard let sessionId = appSessions[appId], sessionId > 0 else {
            LXLog.error("closeSession missing session for \(appId)", category: "LxAppShell")
            return
        }

        // A restart drives its own reopen; suppress ours only for it (any other
        // runtime close still reveals the previous app).
        let suppressAutoReopen = !notifyRuntime && isLxappRestartClosing(appId, sessionId)

        if notifyRuntime {
            // User close: ack, honor a stale reject, discard the controller session.
            let accepted = onLxappClosed(appId, sessionId)
            guard accepted else {
                os_log("Ignoring stale close callback for %@ (session=%{public}llu)", log: Self.log, type: .info, appId, sessionId)
                return
            }
            _ = controller.discardSession(appId: appId, sessionId: sessionId)
        } else {
            // Runtime-driven close (e.g. restart): ack so the close-wait completes.
            _ = onLxappClosed(appId, sessionId)
        }

        if !suppressAutoReopen {
            LxAppMacAppUIRuntime.active?.detachIndependentPanel(for: appId)
        }

        // Clear the main ref too, else the rebuilt VC after a restart is treated
        // as already-attached and never re-mounted → blank content.
        if currentViewController?.appId == appId {
            currentViewController = nil
        }
        if let viewController = viewControllers[appId] {
            viewController.destroyNativeComponents()
            viewController.view.removeFromSuperview()
            viewControllers.removeValue(forKey: appId)
        }
        if let viewController = asideViewControllers[appId] {
            viewController.destroyNativeComponents()
        }
        let asidePanelId = asidePanelIdByAppId[appId]
        detachAsideLxApp(appId: appId)

        tabManager.closeTab(appId: appId)
        appSessions.removeValue(forKey: appId)
        LxAppCore.removeSessionId(for: appId)

        // A runtime close (not a restart, which reopens in place) leaves the
        // app's side panel tab with nothing to show; let the runtime release it.
        if !notifyRuntime, !suppressAutoReopen, let asidePanelId {
            onAsideLxAppClosed?(asidePanelId)
        }

        // A restart drives its own reopen; everything else reveals the next app.
        guard revealNext, !suppressAutoReopen, autoRevealOnClose else { return }

        let currentLxApp = getCurrentLxApp()
        let appidStr = currentLxApp.appid.toString()
        let pathStr = currentLxApp.path.toString()
        let pageInstanceId = currentLxApp.page_instance_id.toString()
        let nextSessionId = currentLxApp.session_id
        if !appidStr.isEmpty && nextSessionId > 0 {
            os_log("Opening next LxApp from stack as tab: %@:%@", log: Self.log, type: .info, appidStr, pathStr)
            macOSLxApp.openLxApp(
                appId: appidStr,
                path: pathStr,
                pageInstanceId: pageInstanceId.isEmpty ? nil : pageInstanceId,
                sessionId: nextSessionId
            )
        } else if startupBehavior == .automaticHome && closeWindowWhenEmpty && !tabManager.hasTabs {
            // App UI owns its window across lxapp session changes. Closing it would
            // unregister the managed shell and reopen the next session in a second shell.
            window?.close()
        }
    }

    private func observeControllerEvents() {
        controllerEventsTask = Task { [weak self, controller] in
            for await event in controller.events {
                guard let self else { return }
                // Only the active shell reacts. A pad shell hidden behind the phone
                // simulator must not tear down the session the phone now owns.
                guard LxAppActiveHost.activeShell === self else { continue }
                switch event {
                case .didClose(let session):
                    closeSession(appId: session.appId, notifyRuntime: false)
                default:
                    continue
                }
            }
        }
    }

    // MARK: - Apply Configuration

    private func applySidebarMode(_ mode: LxAppSidebarMode) {
        switch mode {
        case .hidden:
            setSidebarVisible(false, animated: true)
        case .declarative:
            setSidebarVisible(true, animated: true)
        case .swiftNative(let handle):
            _ = LxAppSidebarRegistry.shared.resolve(handle)
            setSidebarVisible(true, animated: true)
        }
    }

    private func applyToolbarMode(_ mode: LxAppToolbarMode) {
        switch mode {
        case .hidden:
            navigationToolbar?.isHidden = true
        case .declarative:
            navigationToolbar?.isHidden = false
        case .swiftNative(let handle):
            _ = LxAppToolbarRegistry.shared.resolve(handle)
            navigationToolbar?.isHidden = false
        }
    }

    private func applyChromeStyle(_ style: LxAppChromeStyle) {
        contentPanelView?.cornerRadius = style.cornerRadius
        LxAppSurface.relayoutFloats()
        updateContentPanelFullscreenAppearance(style: style)
    }

    private func updateContentPanelFullscreenAppearance(style: LxAppChromeStyle? = nil) {
        let chrome = style ?? configuration.chrome
        let fullscreen = workspaceManager.hasVisibleFullscreenPanel
        contentPanelView?.isHidden = fullscreen
        contentPanelView?.superview?.layer?.shadowOpacity =
            chrome.hasShadow && !fullscreen ? 0.15 : 0
    }

    func setTrafficLightsVisible(_ visible: Bool) {
        if let lxWindow = window as? LxAppWindow {
            lxWindow.setTrafficLightsHidden(!visible)
        } else {
            for type: NSWindow.ButtonType in [.closeButton, .miniaturizeButton, .zoomButton] {
                window?.standardWindowButton(type)?.isHidden = !visible
            }
        }
        // Frameless hosts start with the sidebar control row in either mode.
        sidebarView?.setControlsAlignedToTop(!visible)
        syncSidebarHeaderButtonAlignment()
        sidebarView?.updateVisibilityState()
    }

    /// Mount (or clear) a full-width strip above all shell content. The runner
    /// uses this for a device-selector toolbar like the iPhone simulator's; the
    /// content lays out beneath it, so it never overlaps the app UI. Pass `nil` to
    /// remove it.
    func setTopAccessory(_ view: NSView?, height: CGFloat) {
        topAccessoryContainer.subviews.forEach { $0.removeFromSuperview() }
        if let view, height > 0 {
            view.translatesAutoresizingMaskIntoConstraints = false
            topAccessoryContainer.addSubview(view)
            NSLayoutConstraint.activate([
                view.topAnchor.constraint(equalTo: topAccessoryContainer.topAnchor),
                view.leadingAnchor.constraint(equalTo: topAccessoryContainer.leadingAnchor),
                view.trailingAnchor.constraint(equalTo: topAccessoryContainer.trailingAnchor),
                view.bottomAnchor.constraint(equalTo: topAccessoryContainer.bottomAnchor),
            ])
            topAccessoryHeightConstraint?.constant = height
        } else {
            topAccessoryHeightConstraint?.constant = 0
        }
        window?.contentView?.layoutSubtreeIfNeeded()
    }

    /// What `setTopAccessory` takes from the top of the window; 0 without one.
    var topAccessoryHeight: CGFloat { topAccessoryHeightConstraint?.constant ?? 0 }

    func setDeviceCompactProjectionEnabled(_ enabled: Bool) {
        guard deviceCompactProjectionEnabled != enabled else { return }
        deviceCompactProjectionEnabled = enabled
        browserCoordinator.setCompactProjection(enabled && surfaceSizeClass == .compact)
    }

    func setToolbarHostActionHandler(_ handler: @escaping (String) -> Void) {
        toolbarHostActionHandler = handler
    }

    func setTitlebarHostActionHandler(_ handler: @escaping (String) -> Void) {
        titlebarHostActionHandler = handler
    }

    /// A sidebar action as Rust resolved it: icons are already absolute paths
    /// (`resolve_declared_icon`), so nothing here needs an app bundle to read.
    struct ResolvedRuntimeSidebarAction: Codable, Equatable {
        let generation: UInt64
        let id: String
        let placement: String
        let label: String
        let value: String?
        let iconPath: String?
        let disabled: Bool
    }

    /// Take the home lxapp's declaration and project it into the sidebar.
    ///
    /// The shell is the only thing that can render these, so it is the only
    /// thing that should hold them: routing through the AppUI runtime instead
    /// meant a host that never built one -- the Runner -- dropped every
    /// declaration while showing the sidebar they belong in.
    func setRuntimeSidebarActions(_ json: String) {
        guard let data = json.data(using: .utf8),
              let items = try? JSONDecoder().decode([ResolvedRuntimeSidebarAction].self, from: data)
        else {
            LXLog.error("setSidebarActions: bad payload", category: "LxAppShell")
            return
        }
        // A host re-activates its shell on every open, and each one replays the
        // declaration; rebuilding an identical header would re-decode its icons
        // for nothing.
        guard items != runtimeSidebarActions else { return }
        runtimeSidebarActions = items
        applyRuntimeSidebarActions()
    }

    func configureStaticSettingsSource(_ source: LxAppStaticSettingsSource?) {
        guard source != staticSettingsSource else { return }
        staticSettingsSource = source
        applyRuntimeSidebarActions()
    }

    private func applyRuntimeSidebarActions() {
        // Before the sidebar exists there is nothing to project into, and the
        // recompute this drives would run against a half-built shell. The
        // declaration is held; `setupSidebarInterface` projects it.
        guard sidebarView != nil else { return }
        let header = LxAppStaticSettingsSource.mergeHeader(
            runtimeItems: runtimeSidebarActionItems(placement: "header"),
            source: staticSettingsSource
        )
        updateSidebarHeaderActions(header)
        updateSidebarHostActions(runtimeSidebarActionItems(placement: "footer"))
    }

    private func runtimeSidebarActionItems(placement: String) -> [LxAppUIActionItem] {
        runtimeSidebarActions
            .filter { $0.placement == placement }
            .filter {
                LxAppStaticSettingsSource.acceptsRuntimeSidebarAction(
                    id: $0.id
                )
            }
            .map { item in
                LxAppUIActionItem(
                    generation: item.generation,
                    id: item.id,
                    label: item.label,
                    iconURL: item.iconPath.flatMap { icon in
                        icon.isEmpty ? nil : URL(fileURLWithPath: icon)
                    },
                    disabled: item.disabled,
                    value: item.value
                )
            }
    }

    func updateSidebarHostActions(_ items: [LxAppUIActionItem]) {
        lastSidebarHostActions = items
        let sidebarItems = items.map { item in
            PanelIconItem(
                generation: item.generation,
                id: item.id,
                iconURL: item.iconURL,
                label: item.label,
                value: item.value,
                active: item.active,
                disabled: item.disabled,
                source: item.sidebarActionSource,
                systemImageName: item.builtInIcon
            )
        }
        sidebarView?.updatePanelItems(sidebarItems)
        reconcileSidebarAutoHide()
    }

    func updateSidebarHeaderActions(_ items: [LxAppUIActionItem]) {
        lastSidebarHeaderActions = items
        let sidebarItems = items.map { item in
            PanelIconItem(
                generation: item.generation,
                id: item.id,
                iconURL: item.iconURL,
                label: item.label,
                active: item.active,
                disabled: item.disabled,
                source: item.sidebarActionSource,
                systemImageName: item.builtInIcon
            )
        }
        sidebarView?.updateHeaderActionItems(sidebarItems)
        reconcileSidebarAutoHide()
    }

    func updateShellPins(_ json: String) {
        sidebarView?.updateShellPins(json)
        reconcileSidebarAutoHide()
    }

    /// Show the update callout pinned to the window's bottom-left corner on the
    /// top layer, independent of the sidebar. `.ready` → click restarts to apply;
    /// `.available` → click re-opens the install flow.
    func presentUpdateReadyCallout(appName: String, state: UpdateCalloutState) {
        guard let contentView = window?.contentView else { return }
        updateReadyCallout?.removeFromSuperview()

        let callout = UpdateReadyCallout(appName: appName, state: state) { [weak self] in
            guard let self else { return }
            switch state {
            case .store:
                self.applyPendingHostUpdate()
            case .ready:
                self.presentUpdateReadyCard(infoJSON: self.pendingUpdateInfoJSON)
            case .available:
                _ = onAppEvent(AppEvent.updateInstallClick, "")
            }
        }
        callout.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(callout, positioned: .above, relativeTo: nil)
        updateReadyCallout = callout

        // Float over the bottom-left, above the sidebar footer so it never
        // covers an action row (the footer grows with the row count), kept
        // within the sidebar column so it never spills into the webview region,
        // and on the top layer so it floats above any dock panel.
        let p = Layout.contentPanelPadding
        let bottom: NSLayoutConstraint
        if let sidebarView, sidebarView.isDescendant(of: contentView) {
            bottom = callout.bottomAnchor.constraint(
                equalTo: sidebarView.footerTopAnchor, constant: -6)
        } else {
            bottom = callout.bottomAnchor.constraint(
                equalTo: contentView.bottomAnchor, constant: -(48 + 6))
        }
        NSLayoutConstraint.activate([
            callout.leadingAnchor.constraint(equalTo: contentView.leadingAnchor, constant: p + 6),
            callout.trailingAnchor.constraint(
                lessThanOrEqualTo: contentView.leadingAnchor, constant: Layout.sidebarWidth - p),
            bottom,
        ])
    }

    func dismissUpdateReadyCallout() {
        updateReadyCallout?.removeFromSuperview()
        updateReadyCallout = nil
    }

    func presentControlSessionIndicator() {
        guard controlSessionIndicator == nil, let window else { return }
        let indicator = ControlSessionIndicator {
            _ = onAppEvent(AppEvent.controlSessionStopClick, "")
        }
        indicator.show(in: window, content: workspaceManager.contentContainer)
        controlSessionIndicator = indicator
    }

    func dismissControlSessionIndicator() {
        controlSessionIndicator?.dismiss()
        controlSessionIndicator = nil
    }

    /// Present the "ready to update" card with release notes. Clicking Restart
    /// Now applies the staged update; Later dismisses. Reached by clicking the
    /// bottom-left "ready" sidebar callout.
    func presentUpdateReadyCard(infoJSON: String) {
        UpdateAvailableCard.presentReady(
            info: UpdateReadyInfo(json: infoJSON),
            over: window,
            onRestart: {
                self.applyPendingHostUpdate()
            },
            onLater: {})
    }

    /// Exclusive-tray store prompt: open the listing without a window card.
    func applyPendingHostUpdate() {
        _ = onAppEvent(AppEvent.updateRestartClick, "")
    }

    /// Remember the version + release notes for the staged update so clicking
    /// the "ready" callout can open the notes card.
    func setPendingUpdateInfo(_ infoJSON: String) {
        pendingUpdateInfoJSON = infoJSON
    }

    func updateToolbarHostActions(_ items: [LxAppUIActionItem]) {
        navigationToolbar?.updateHostActions(items)
    }

    func updateTitlebarHostActions(_ items: [LxAppUIActionItem]) {
        updateTitlebarAccessoryActions(items)
    }

    func setManagedNavigationToolbarVisible(_ visible: Bool) {
        guard startupBehavior == .managedByAppUI else { return }
        if visible {
            navigationToolbar?.isHidden = false
            navigationToolbar?.forceHide(false)
        } else {
            navigationToolbar?.isHidden = true
            navigationToolbar?.forceHide(true)
        }
    }

    func applyManagedWindowPresentation(
        title: String?,
        size: CGSize?,
        resizable: Bool,
        role: LxAppUIConfig.Role,
        showTrafficLights: Bool
    ) {
        guard let window else { return }

        if let title, !title.isEmpty {
            window.title = title
        }

        usesPanelPresentation = role == .float

        if let size {
            window.setContentSize(size)
            if !resizable {
                window.minSize = size
                window.maxSize = size
            }
        }

        if resizable && role == .main {
            window.styleMask.insert(.resizable)
            let minSize = minimumManagedWindowSize(for: size)
            window.contentMinSize = minSize
            window.minSize = minSize
            window.maxSize = NSSize(
                width: CGFloat.greatestFiniteMagnitude,
                height: CGFloat.greatestFiniteMagnitude
            )
        } else {
            window.styleMask.remove(.resizable)
        }

        if let lxWindow = window as? LxAppWindow {
            lxWindow.setTrafficLightsHidden(!showTrafficLights)
        } else {
            for type: NSWindow.ButtonType in [.closeButton, .miniaturizeButton, .zoomButton] {
                window.standardWindowButton(type)?.isHidden = !showTrafficLights
            }
        }

        if role == .float {
            window.level = .floating
            window.isMovableByWindowBackground = true
            window.collectionBehavior.insert(.transient)
        } else {
            window.level = .normal
            window.collectionBehavior.remove(.transient)
            window.isMovableByWindowBackground = false
        }
    }

    private func minimumManagedWindowSize(for requestedSize: CGSize?) -> CGSize {
        let defaultMinimum = Layout.mainWindowMinimumSize
        guard let requestedSize else {
            return defaultMinimum
        }
        return CGSize(
            width: min(defaultMinimum.width, requestedSize.width),
            height: min(defaultMinimum.height, requestedSize.height)
        )
    }

    func retainAppUIRuntime(_ runtime: AnyObject) {
        appUIRuntimeRef = runtime
    }

    /// When `true`, the sidebar chrome stays off no matter what content exists
    /// (a float root never shows the sidebar). Content-emptiness governs the
    /// rest. Recomputes immediately so the new rule takes effect.
    func setSidebarSuppressed(_ suppressed: Bool) {
        sidebarSuppressed = suppressed
        reconcileSidebarAutoHide()
    }

    /// Show the sidebar chrome only when it has something to show. Content comes
    /// from five sources: an open-lxapp switcher (more than one open main), the
    /// active lxapp's own tabBar, pinned websites, browser tabs, and declared
    /// sidebar host actions. When all five are empty the chrome hides; when any
    /// has content it returns, and the enable path restores the user's last
    /// expanded width.
    /// A suppressed root (e.g. a float window) keeps the chrome off regardless
    /// of content.
    func reconcileSidebarAutoHide() {
        if sidebarSuppressed {
            setSidebarChromeEnabled(false)
            return
        }

        let mainIDs = Set(
            tabManager.tabs
                .filter { $0.isMain && managedMainSurfaceByLxappId[$0.appId] == nil }
                .map(\.appId)
        )
            .union(managedMainSurfaceIDs)
        let hasSwitcher = mainIDs.count > 1

        var activeLxAppTabBarHasItems = false
        if let activeAppId = tabManager.activeTab?.appId,
           let tabBar = getTabBar(activeAppId) {
            activeLxAppTabBarHasItems = tabBar.items_count > 0
        }

        let hasDeclaredSidebarEntries =
            !lastSidebarHostActions.isEmpty || !lastSidebarHeaderActions.isEmpty
        let hasPinnedWebsites = sidebarView?.hasPinnedWebsites == true
        let hasBrowserEntries = sidebarBrowserRootVisible || sidebarBrowserItemCount > 0

        let hasContent = hasSwitcher
            || activeLxAppTabBarHasItems
            || hasPinnedWebsites
            || hasBrowserEntries
            || hasDeclaredSidebarEntries
        setSidebarChromeEnabled(hasContent)
    }

    func setSidebarChromeEnabled(_ enabled: Bool) {
        sidebarChromeEnabled = enabled
        applyEffectiveSidebarProjection()
    }

    private func updateTitlebarAccessoryActions(_ items: [LxAppUIActionItem]) {
        guard let window else { return }

        if items.isEmpty {
            if let controller = titlebarAccessoryController,
               let index = window.titlebarAccessoryViewControllers.firstIndex(of: controller) {
                window.removeTitlebarAccessoryViewController(at: index)
            }
            titlebarAccessoryController = nil
            titlebarActionStrip = nil
            return
        }

        let strip: MacTitlebarActionStrip
        let controller: NSTitlebarAccessoryViewController

        if let existingStrip = titlebarActionStrip,
           let existingController = titlebarAccessoryController {
            strip = existingStrip
            controller = existingController
        } else {
            strip = MacTitlebarActionStrip()
            strip.onAction = { [weak self] actionID in
                self?.titlebarHostActionHandler?(actionID)
            }

            let accessoryController = NSTitlebarAccessoryViewController()
            accessoryController.view = strip
            accessoryController.layoutAttribute = .right
            window.addTitlebarAccessoryViewController(accessoryController)

            titlebarActionStrip = strip
            titlebarAccessoryController = accessoryController
            controller = accessoryController
        }

        strip.updateActions(items)
        controller.isHidden = false
    }
}

// MARK: - Browser Coordinator Forwarding

extension LxAppShell {
    func setBrowserRootVisible(_ visible: Bool) {
        sidebarBrowserRootVisible = visible
        sidebarView?.setBrowserRootVisible(visible)
        reconcileSidebarAutoHide()
    }

    func setBrowserClosesWindowOnLastTab(_ enabled: Bool) {
        browserClosesWindowOnLastTab = enabled
    }

    func configureDeclaredBrowser(
        ownerAppId: String?,
        onSurfaceActivate: @escaping (String) -> Void,
        onSurfaceClose: @escaping (String) -> Void
    ) {
        declaredBrowserOwnerAppId = ownerAppId
        declaredBrowserSurfaceActivateHandler = onSurfaceActivate
        declaredBrowserSurfaceCloseHandler = onSurfaceClose
    }

    /// Presents a declared main the graph made active; true when the main area changed.
    func setDeclaredMainPresenter(_ presenter: @escaping (String) -> Bool) {
        declaredMainPresenter = presenter
    }

    @discardableResult
    func presentDeclaredBrowserMain(
        surfaceID: String,
        mode: BrowserTabCoordinator.DeclaredInitialMode
    ) -> Bool {
        browserCoordinator.openDeclaredMain(surfaceID: surfaceID, mode: mode)
    }

    func closeDeclaredBrowserMain(surfaceID: String) {
        browserCoordinator.closeDeclaredSurface(surfaceID)
    }

    func setBrowserPageActionsVisible(_ visible: Bool) {
        browserCoordinator.setPageActionsVisible(visible)
    }

    func toggleActiveDevTools() -> Bool {
        browserCoordinator.toggleActiveDevTools()
    }

    /// Site pins changed (address-bar pin, sidebar menu, a web UI page): re-render the
    /// sidebar and resync the address bar, or a stale pin button would pin again on click.
    func refreshSidebarPins() {
        sidebarView?.reloadPins()
        reconcileSidebarAutoHide()
        browserCoordinator.refreshPageSaveButtons()
    }

    func refreshAddressBarActions() {
        browserCoordinator.refreshAddressBarActions()
    }

    func synchronizeBrowserTabsFromCore() {
        browserCoordinator.synchronizeTabsFromCore()
    }

    func presentInternalBrowserTab(id: String) {
        browserCoordinator.presentInternalBrowserTab(id: id)
    }

    @MainActor
    func prepareInternalBrowserTabForInput(id: String) -> Bool {
        browserCoordinator.prepareNativeInput(tabId: id)
    }

    @MainActor
    func consumeSelfTargetNavigationInActiveBrowserTab(urlString: String) -> Bool {
        browserCoordinator.consumeSelfTargetNavigationInActiveBrowserTab(urlString: urlString)
    }
}

// MARK: - BrowserCoordinatorHost

extension LxAppShell: BrowserCoordinatorHost {
    var browserContentContainer: NSView { workspaceManager.contentContainer }
    var hostWindow: NSWindow? { window }
    var hasOpenTabs: Bool { tabManager.hasTabs }
    var keepsBrowserRootWithoutTabs: Bool { sidebarBrowserRootVisible }
    var closesWindowOnLastBrowserTab: Bool { browserClosesWindowOnLastTab }

    func browserOwnerForNewTab() -> (appId: String, sessionId: UInt64)? {
        if let appId = tabManager.activeTab?.appId {
            if let sessionId = resolvedSessionId(for: appId) {
                return (appId, sessionId)
            }
        }
        if browserCoordinator.activeTabId != nil, !tabManager.hasTabs {
            let browserAppId = getBuiltinBrowserAppId().toString()
            let browserSessionId = getLxAppSessionId(browserAppId)
            if !browserAppId.isEmpty && browserSessionId > 0 {
                return (browserAppId, browserSessionId)
            }
        }
        if let appId = declaredBrowserOwnerAppId,
           let sessionId = resolvedSessionId(for: appId) {
            return (appId, sessionId)
        }
        let current = getCurrentLxApp()
        let appId = current.appid.toString()
        if !appId.isEmpty && current.session_id > 0 {
            return (appId, current.session_id)
        }
        return nil
    }

    func browserWillActivateTab() {
        // A browser tab is taking the main area: detach the lxapp + hide its nav
        // toolbar (the browser has its own address bar). The browser view itself
        // is attached by BrowserTabCoordinator after this returns.
        presentMain(.browser)
    }

    func browserDidActivateSurface(_ surfaceID: String) {
        declaredBrowserSurfaceActivateHandler?(surfaceID)
    }

    func browserDidCloseSurface(_ surfaceID: String) {
        declaredBrowserSurfaceCloseHandler?(surfaceID)
    }

    func browserTabHasWindowMain(_ tabId: String) -> Bool {
        LxAppMacAppUIRuntime.listsMain(surfaceId: Self.browserMainSurfaceId(tabId))
    }

    func browserTabsDidChange() {
        LxAppMacAppUIRuntime.refreshSurfaceSwitcherProjection()
    }

    func graphHasFallbackMain() -> Bool {
        LxAppMacAppUIRuntime.hasInactiveMain()
    }

    func forceHideNavigationToolbar(_ hidden: Bool) {
        navigationToolbar?.forceHide(hidden)
    }

    func trafficLightClearance() -> CGFloat {
        currentTrafficLightClearance()
    }

    func isSidebarCollapsed() -> Bool {
        (sidebarWidthConstraint?.constant ?? Layout.sidebarWidth) < Layout.sidebarHiddenThreshold
    }

    #if !LINGXIA_NO_WEBVIEW
    func currentLxAppWebView() -> WKWebView? {
        currentViewController?.currentWebView() ?? LxAppCore.getCurrentWebView()
    }
    #endif
}

// MARK: - Panel Methods

extension LxAppShell {
    func showPanelWithContent(
        id: String,
        position: PanelPosition,
        appId: String,
        path: String,
        pageInstanceId: String?
    ) {
        let wasRegistered = workspaceManager.isPanelRegistered(id: id)
        lxShellStdoutLog(
            "showPanelWithContent start id=\(id) position=\(position.rawValue) registered=\(wasRegistered) appId=\(appId) path=\(path) windowFrame=\(lxShellFormatRect(window?.frame ?? .zero))"
        )
        if !wasRegistered {
            let config = PanelConfig(id: id, position: position)
            workspaceManager.registerPanel(config)
        }

        if let container = workspaceManager.panelContainer(id: id) {
            WebViewManager.configureOpaquePagePlaceholder(container, appId: appId)
        }

        preserveWindowFrameDuringPanelLayout(reason: "showPanelWithContent:\(id)") {
            workspaceManager.showPanel(id: id)
        }
        lxShellStdoutLog(
            "showPanelWithContent afterShow id=\(id) containerFrame=\(lxShellFormatRect(workspaceManager.panelContainer(id: id)?.frame ?? .zero)) windowFrame=\(lxShellFormatRect(window?.frame ?? .zero))"
        )
        mountAsideLxApp(panelId: id, appId: appId, path: path, pageInstanceId: pageInstanceId)
    }

    func showPanelWithNativeContent(
        id: String,
        position: PanelPosition,
        contentView: NSView,
        defaultSize: CGFloat = 320
    ) {
        let wasRegistered = workspaceManager.isPanelRegistered(id: id)
        lxShellStdoutLog(
            "showPanelWithNativeContent start id=\(id) position=\(position.rawValue) registered=\(wasRegistered) defaultSize=\(String(format: "%.1f", defaultSize)) contentType=\(String(describing: type(of: contentView))) contentFrame=\(lxShellFormatRect(contentView.frame)) contentBounds=\(lxShellFormatRect(contentView.bounds)) windowFrame=\(lxShellFormatRect(window?.frame ?? .zero)) contentViewBounds=\(lxShellFormatRect(window?.contentView?.bounds ?? .zero))"
        )
        if !wasRegistered {
            let config = PanelConfig(
                id: id,
                position: position,
                defaultSize: defaultSize
            )
            workspaceManager.registerPanel(config)
        }

        preserveWindowFrameDuringPanelLayout(reason: "showPanelWithNativeContent:\(id)") {
            workspaceManager.showPanel(id: id)
        }
        guard let container = workspaceManager.panelContainer(id: id) else {
            lxShellStdoutLog("showPanelWithNativeContent missingContainer id=\(id)")
            return
        }
        lxShellStdoutLog(
            "showPanelWithNativeContent container id=\(id) containerFrame=\(lxShellFormatRect(container.frame)) containerBounds=\(lxShellFormatRect(container.bounds)) windowFrame=\(lxShellFormatRect(window?.frame ?? .zero)) contentViewBounds=\(lxShellFormatRect(window?.contentView?.bounds ?? .zero))"
        )
        attachPanelContentView(contentView, container: container)
        DispatchQueue.main.async { [weak self, weak contentView, weak container] in
            lxShellStdoutLog(
                "showPanelWithNativeContent afterAttachAsync id=\(id) containerFrame=\(lxShellFormatRect(container?.frame ?? .zero)) containerBounds=\(lxShellFormatRect(container?.bounds ?? .zero)) contentFrame=\(lxShellFormatRect(contentView?.frame ?? .zero)) contentBounds=\(lxShellFormatRect(contentView?.bounds ?? .zero)) windowFrame=\(lxShellFormatRect(self?.window?.frame ?? .zero)) contentViewBounds=\(lxShellFormatRect(self?.window?.contentView?.bounds ?? .zero))"
            )
        }
    }

    /// Register an aside panel and attach its native content WITHOUT showing or
    /// placing it. The aside-layout reconciler
    /// (driven by the core's `present_layout`) is the sole authority for an
    /// aside's edge + visibility, so the per-surface / host-aside content paths
    /// only build + register content here; the reconciler shows and places it.
    func registerPanelWithNativeContent(
        id: String,
        position: PanelPosition,
        contentView: NSView,
        defaultSize: CGFloat = 320
    ) {
        if managedMainView === contentView {
            // Transfer ownership before the core commit activates the successor
            // main. Otherwise that activation would detach this view from the
            // aside container it has just moved into.
            managedMainView = nil
            contentView.removeFromSuperview()
        }
        if !workspaceManager.isPanelRegistered(id: id) {
            let config = PanelConfig(id: id, position: position, defaultSize: defaultSize)
            workspaceManager.registerPanel(config)
        }
        guard let container = workspaceManager.panelContainer(id: id) else {
            lxShellStdoutLog("registerPanelWithNativeContent missingContainer id=\(id)")
            return
        }
        attachPanelContentView(contentView, container: container)
    }

    /// Register an aside panel and attach an lxapp webview WITHOUT showing or
    /// placing it (placement is owned by the reconciler).
    func registerPanelWithContent(
        id: String,
        position: PanelPosition,
        appId: String,
        path: String,
        pageInstanceId: String?
    ) {
        if !workspaceManager.isPanelRegistered(id: id) {
            let config = PanelConfig(id: id, position: position)
            workspaceManager.registerPanel(config)
        }
        mountAsideLxApp(panelId: id, appId: appId, path: path, pageInstanceId: pageInstanceId)
    }

    /// Host the aside lxapp in its own controller inside the panel, so its
    /// page stack (navigateTo / navigateBack / redirectTo) presents in the
    /// panel with page transitions instead of building a main for the app.
    /// `pageInstanceId` names the page to show; nil means the app's current page.
    private func mountAsideLxApp(
        panelId: String,
        appId: String,
        path: String,
        pageInstanceId: String?
    ) {
        guard let sessionId = resolvedSessionId(for: appId),
              let container = workspaceManager.panelContainer(id: panelId) else {
            lxShellStdoutLog("mountAsideLxApp missingSessionOrContainer id=\(panelId) appId=\(appId)")
            return
        }
        if let previousPanelId = asidePanelIdByAppId[appId], previousPanelId != panelId,
           let viewController = asideViewControllers[appId] {
            viewController.view.removeFromSuperview()
        }
        asidePanelIdByAppId[appId] = panelId

        if let viewController = asideViewControllers[appId] {
            // One lxapp, one region — a re-open names the page to show now.
            viewController.updateSessionId(sessionId)
            attachPanelContentView(viewController.view, container: container)
            viewController.navigate(
                appId: appId, to: path, pageInstanceId: pageInstanceId, with: .none)
            return
        }

        let viewController = macOSLxAppViewController(
            appId: appId,
            path: path,
            pageInstanceId: pageInstanceId,
            sessionId: sessionId
        )
        viewController.hostsAside = true
        asideViewControllers[appId] = viewController
        // Loading the view mounts the page, waiting for its WebView when a
        // cold Logic worker has not created it yet.
        attachPanelContentView(viewController.view, container: container)
    }

    /// The core made `appId` a main while its aside controller still exists:
    /// the aside was promoted. Re-host its current page in a main controller
    /// and drop the panel. The page's WebView moves without reloading.
    private func adoptPromotedAsideLxApp(appId: String) -> macOSLxAppViewController? {
        let liveSessionId = getLxAppSessionId(appId)
        guard let aside = asideViewControllers[appId],
              let sessionId = liveSessionId > 0 ? liveSessionId : resolvedSessionId(for: appId)
        else { return nil }
        let page = aside.presentedPage
        let panelId = asidePanelIdByAppId[appId]
        aside.pauseNativeComponents()
        detachAsideLxApp(appId: appId)
        if let panelId {
            LxAppMacAppUIRuntime.asideLxAppDidPromote(surfaceId: panelId)
            unregisterPanel(id: panelId)
        }
        let viewController = macOSLxAppViewController(
            appId: appId,
            path: page.path,
            pageInstanceId: page.pageInstanceId,
            sessionId: sessionId
        )
        viewControllers[appId] = viewController
        // Closing the main acks this session to the core; without it the close
        // is dropped and the lxapp stays alive.
        storeSession(sessionId, for: appId)
        LxAppCore.setCurrentApp(appId: appId, path: page.path, pageInstanceId: page.pageInstanceId)
        // Main chrome (Back, Home, keyboard Back) acts on the active tab. Select
        // it without `onTabChanged`: the graph already made this app the main,
        // and switching again from inside its reconcile would re-enter the core.
        tabManager.addTab(appId: appId, activate: false)
        tabManager.activeTab = tabManager.tabs.first { $0.appId == appId }
        return viewController
    }

    /// The band along the content area's inline end that takes a dragged
    /// sidebar group: the live lxapp main moves into the side panel there.
    private func installMainAsideDropZone(in parent: NSView) {
        let zone = MainAsideDropZoneView(edge: "end")
        zone.onDrop = { payload, edge in demoteMainLxappToAside(payload.appId, edge) }
        parent.addSubview(zone, positioned: .above, relativeTo: nil)
        NSLayoutConstraint.activate([
            zone.topAnchor.constraint(equalTo: parent.topAnchor),
            zone.bottomAnchor.constraint(equalTo: parent.bottomAnchor),
            zone.widthAnchor.constraint(equalToConstant: 96),
        ])
        zone.pinToInlineEnd()
    }

    /// The core made `appId` an aside while its main controller still exists:
    /// the main was demoted. Drop the main controller and its switcher row
    /// without ending the session, and hand back the page it was showing so
    /// a panel can re-host it (the WebView moves without reloading). The
    /// successor main is attached by the plan's `activeMainId`, not here.
    func detachMainLxAppForAside(appId: String) -> (path: String, pageInstanceId: String?)? {
        guard let viewController = viewControllers[appId] else { return nil }
        let page = viewController.presentedPage
        viewController.pauseNativeComponents()
        if currentViewController === viewController {
            currentViewController = nil
        }
        viewController.view.removeFromSuperview()
        viewControllers.removeValue(forKey: appId)
        // Remove the row without `onTabChanged`: the graph already picked
        // the successor main, which the caller presents; selecting from here
        // would re-enter the core.
        tabManager.tabs.removeAll { $0.appId == appId }
        if tabManager.activeTab?.appId == appId {
            tabManager.activeTab = nil
        }
        return page
    }

    /// Take `appId` out of its aside panel without ending the session.
    private func detachAsideLxApp(appId: String) {
        asidePanelIdByAppId.removeValue(forKey: appId)
        guard let viewController = asideViewControllers.removeValue(forKey: appId) else { return }
        viewController.view.removeFromSuperview()
    }

    func unregisterPanel(id: String) {
        for (appId, panelId) in asidePanelIdByAppId where panelId == id {
            detachAsideLxApp(appId: appId)
        }
        preserveWindowFrameDuringPanelLayout(reason: "unregisterPanel:\(id)") {
            workspaceManager.unregisterPanel(id: id)
        }
    }

    /// The lxapp aside controller presenting in panel `id`, if any.
    private func asideViewController(inPanel id: String) -> macOSLxAppViewController? {
        asidePanelIdByAppId.first { $0.value == id }.flatMap { asideViewControllers[$0.key] }
    }

    func hidePanel(id: String, animated: Bool = true, updateCardEdges: Bool = true) {
        lxShellStdoutLog("hidePanel start id=\(id) windowFrame=\(lxShellFormatRect(window?.frame ?? .zero))")
        // A page that leaves the screen (its slot collapsed, a sibling tab
        // chosen) pauses its native components, as the main's does on hide.
        asideViewController(inPanel: id)?.pauseNativeComponents()
        preserveWindowFrameDuringPanelLayout(reason: "hidePanel:\(id)") {
            workspaceManager.hidePanel(id: id, animated: animated, updateCardEdges: updateCardEdges)
        }
        lxShellStdoutLog("hidePanel end id=\(id) windowFrame=\(lxShellFormatRect(window?.frame ?? .zero))")
    }

    func showPanel(id: String, animated: Bool = true) {
        lxShellStdoutLog("showPanel start id=\(id) windowFrame=\(lxShellFormatRect(window?.frame ?? .zero))")
        preserveWindowFrameDuringPanelLayout(reason: "showPanel:\(id)") {
            workspaceManager.showPanel(id: id, animated: animated)
        }
        asideViewController(inPanel: id)?.resumeNativeComponents()
        lxShellStdoutLog("showPanel end id=\(id) windowFrame=\(lxShellFormatRect(window?.frame ?? .zero))")
    }

    func togglePanel(id: String) {
        lxShellStdoutLog("togglePanel start id=\(id) windowFrame=\(lxShellFormatRect(window?.frame ?? .zero))")
        preserveWindowFrameDuringPanelLayout(reason: "togglePanel:\(id)") {
            workspaceManager.togglePanel(id: id)
        }
        lxShellStdoutLog("togglePanel end id=\(id) windowFrame=\(lxShellFormatRect(window?.frame ?? .zero))")
    }

    func setPanelFullscreen(id: String, enabled: Bool) {
        lxShellStdoutLog("setPanelFullscreen start id=\(id) enabled=\(enabled)")
        preserveWindowFrameDuringPanelLayout(reason: "setPanelFullscreen:\(id):\(enabled)") {
            workspaceManager.setPanelFullscreen(id: id, enabled: enabled)
            updateContentPanelFullscreenAppearance()
        }
        lxShellStdoutLog("setPanelFullscreen end id=\(id) enabled=\(enabled)")
    }

    private func sameFrame(_ lhs: NSRect, _ rhs: NSRect) -> Bool {
        abs(lhs.minX - rhs.minX) <= 0.5
            && abs(lhs.minY - rhs.minY) <= 0.5
            && abs(lhs.width - rhs.width) <= 0.5
            && abs(lhs.height - rhs.height) <= 0.5
    }

    private func formatFrame(_ frame: NSRect) -> String {
        String(
            format: "%.0f,%.0f %.0fx%.0f",
            frame.minX,
            frame.minY,
            frame.width,
            frame.height
        )
    }

    private func preserveWindowFrameDuringPanelLayout(reason: String, _ operation: () -> Void) {
        guard let window else {
            lxShellStdoutLog("preserveFrame noWindow reason=\(reason)")
            operation()
            return
        }

        let frameBefore = window.frame
        let minSizeBefore = window.minSize
        let contentMinSizeBefore = window.contentMinSize
        let contentSizeBefore = window.contentView?.bounds.size ?? frameBefore.size
        panelFramePreservationGeneration &+= 1
        let generation = panelFramePreservationGeneration
        window.minSize = NSSize(
            width: max(minSizeBefore.width, frameBefore.width),
            height: max(minSizeBefore.height, frameBefore.height)
        )
        window.contentMinSize = NSSize(
            width: max(contentMinSizeBefore.width, contentSizeBefore.width),
            height: max(contentMinSizeBefore.height, contentSizeBefore.height)
        )
        lxShellStdoutLog("preserveFrame begin reason=\(reason) frame=\(formatFrame(frameBefore))")
        operation()
        lxShellStdoutLog("preserveFrame afterOperation reason=\(reason) frame=\(formatFrame(window.frame)) changed=\(!sameFrame(frameBefore, window.frame))")
        restoreWindowFrameIfNeeded(frameBefore, reason: reason)
        // The enlarged minima only protect the synchronous constraint pass. Leaving
        // them installed until the animation settles can permanently capture this
        // window size when panel operations overlap and blocks live resizing.
        // Putting the original minima back snaps the origin to the frame AppKit
        // stashed when they were first applied — the position before a user drag —
        // without changing the size, which the size-only check used to ignore.
        window.minSize = minSizeBefore
        window.contentMinSize = contentMinSizeBefore
        restoreWindowFrameIfNeeded(frameBefore, reason: "\(reason):minSize")

        // Panel animations and AppKit constraint passes may settle on the next ticks.
        DispatchQueue.main.async { [weak self, weak window] in
            guard let self, let window else { return }
            guard self.panelFramePreservationGeneration == generation,
                  !window.inLiveResize else { return }
            lxShellStdoutLog("preserveFrame asyncCheck reason=\(reason) frame=\(self.formatFrame(window.frame)) changed=\(!self.sameFrame(frameBefore, window.frame))")
            self.restoreWindowFrameIfNeeded(frameBefore, reason: "\(reason):async")
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.28) { [weak self, weak window] in
                guard let self, let window else { return }
                guard self.panelFramePreservationGeneration == generation,
                      !window.inLiveResize else { return }
                lxShellStdoutLog("preserveFrame settledCheck reason=\(reason) frame=\(self.formatFrame(window.frame)) changed=\(!self.sameFrame(frameBefore, window.frame))")
                self.restoreWindowFrameIfNeeded(frameBefore, reason: "\(reason):settled")
            }
        }
    }

    private func restoreWindowFrameIfNeeded(_ frameBefore: NSRect, reason: String) {
        guard let window else { return }
        let current = window.frame
        guard !sameFrame(current, frameBefore) else { return }
        let sizeChanged = abs(current.width - frameBefore.width) > 0.5
            || abs(current.height - frameBefore.height) > 0.5
        if sizeChanged {
            let message = "Panel layout changed window frame; restoring reason=\(reason) before=\(formatFrame(frameBefore)) current=\(formatFrame(current))"
            lxShellStdoutLog(message, level: 4)
            LXLog.error(message, category: "LxAppShell")
        } else {
            lxShellStdoutLog(
                "preserveFrame pinOrigin reason=\(reason) before=\(formatFrame(frameBefore)) current=\(formatFrame(current))"
            )
        }
        suppressFrameRestorationMove = true
        window.setFrame(frameBefore, display: true)
        suppressFrameRestorationMove = false
    }

    private func attachPanelContentView(_ view: NSView, container: NSView) {
        if view.superview === container {
            lxShellStdoutLog(
                "attachPanelContentView alreadyAttached contentType=\(String(describing: type(of: view))) containerFrame=\(lxShellFormatRect(container.frame)) contentFrame=\(lxShellFormatRect(view.frame))"
            )
            return
        }
        lxShellStdoutLog(
            "attachPanelContentView start contentType=\(String(describing: type(of: view))) oldSuperview=\(String(describing: view.superview.map { type(of: $0) })) containerFrame=\(lxShellFormatRect(container.frame)) containerBounds=\(lxShellFormatRect(container.bounds))"
        )
        container.subviews.forEach { $0.removeFromSuperview() }
        view.setContentHuggingPriority(.defaultLow, for: .horizontal)
        view.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        view.translatesAutoresizingMaskIntoConstraints = false
        container.addSubview(view)
        NSLayoutConstraint.activate([
            view.topAnchor.constraint(equalTo: container.topAnchor),
            view.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            view.trailingAnchor.constraint(equalTo: container.trailingAnchor),
            view.bottomAnchor.constraint(equalTo: container.bottomAnchor),
        ])
        container.layoutSubtreeIfNeeded()
        lxShellStdoutLog(
            "attachPanelContentView complete contentType=\(String(describing: type(of: view))) containerFrame=\(lxShellFormatRect(container.frame)) containerBounds=\(lxShellFormatRect(container.bounds)) contentFrame=\(lxShellFormatRect(view.frame)) contentBounds=\(lxShellFormatRect(view.bounds))"
        )
    }
}

// MARK: - Equatable for sidebar/toolbar modes (needed for diff check)

extension LxAppSidebarMode: Equatable {
    public static func == (lhs: LxAppSidebarMode, rhs: LxAppSidebarMode) -> Bool {
        switch (lhs, rhs) {
        case (.hidden, .hidden):
            return true
        case (.declarative(let a), .declarative(let b)):
            return a == b
        case (.swiftNative(let a), .swiftNative(let b)):
            return a == b
        default:
            return false
        }
    }
}

extension LxAppToolbarMode: Equatable {
    public static func == (lhs: LxAppToolbarMode, rhs: LxAppToolbarMode) -> Bool {
        switch (lhs, rhs) {
        case (.hidden, .hidden):
            return true
        case (.declarative(let a), .declarative(let b)):
            return a == b
        case (.swiftNative(let a), .swiftNative(let b)):
            return a == b
        default:
            return false
        }
    }
}

#else

/// iOS placeholder — shell functionality is handled differently on iOS.
@MainActor
public final class LxAppShell {

    public let controller: LxAppController
    public private(set) var configuration: LxAppShellConfiguration
    public let hostView: LxAppHostView
    private var controllerEventsTask: Task<Void, Never>?

    public init(
        controller: LxAppController = LxAppController(),
        configuration: LxAppShellConfiguration = LxAppShellConfiguration()
    ) {
        self.controller = controller
        self.configuration = configuration
        self.hostView = LxAppHostView(controller: controller)
        observeControllerEvents()
    }

    deinit {
        controllerEventsTask?.cancel()
    }

    public func updateConfiguration(_ newConfig: LxAppShellConfiguration) {
        configuration = newConfig
    }

    public func show() {
        iOSLxApp.initialize(autoOpenHome: false)
        LaunchLink.shellReady { [weak controller] in
            LxAppActiveHost.requestHome(using: controller)
        }
    }
    public func hide() {}

    private func observeControllerEvents() {
        controllerEventsTask = Task { [controller] in
            for await event in controller.events {
                switch event {
                case .didClose(let session):
                    iOSLxApp.closeLxApp(
                        appId: session.appId,
                        sessionId: session.id.rawValue,
                        notifyRuntime: false
                    )
                default:
                    continue
                }
            }
        }
    }
}

#endif
