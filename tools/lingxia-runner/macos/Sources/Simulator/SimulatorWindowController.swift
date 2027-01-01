import AppKit
import SwiftUI
import WebKit
import os.log
@_spi(Runner) import lingxia

// MARK: - Notification Names

extension Notification.Name {
    static let capsuleNavigationBarStateChanged = Notification.Name("CapsuleNavigationBarStateChanged")
}

/// Dimmed backdrop for the capsule sheet; a click dismisses it. Kept separate
/// from the sheet so the sheet's buttons receive their own clicks.
private final class CapsuleSheetDismissView: NSView {
    var onMouseDown: (() -> Void)?
    override func mouseDown(with event: NSEvent) { onMouseDown?() }
}

/// Window controller for Runner Simulator mode
/// Provides Xcode-like simulator interface with toolbar and device frame
@MainActor
public class SimulatorWindowController: NSWindowController, NSWindowDelegate {

    private static let log = OSLog(subsystem: "LingXiaRunner", category: "SimulatorWindowController")

    // MARK: - Layout Constants

    public struct Layout {
        @MainActor public static var currentNotchSpec: iPhoneNotchSpec = .iPhoneSE
        /// The selected device as laid out: oriented and shrunk to fit the screen.
        @MainActor public static var currentDevice: MobileDeviceSize?

        /// The strip above the navigation bar: the device's safe-area top, where its host puts
        /// the bar, drawn at the skin's fit.
        @MainActor public static var systemStatusBarHeight: CGFloat {
            guard let device = currentDevice else { return currentNotchSpec.statusBarHeight }
            return device.safeArea.top * device.fit
        }
        /// The row the clock and battery sit in: the device's own status bar, shorter than the
        /// safe-area top on Dynamic Island phones.
        @MainActor public static var statusRowHeight: CGFloat {
            let row = currentNotchSpec.statusBarHeight
            return row > 0 ? min(row, systemStatusBarHeight) : systemStatusBarHeight
        }
        /// The host's navigation bar at the skin's fit.
        @MainActor public static var navBarHeight: CGFloat {
            guard let device = currentDevice else { return DeviceChrome.iOSNavigationBar }
            return device.navigationBarHeight * device.fit
        }
        // Matches the iOS capsule (LxAppCapsuleButtons): 2 buttons, 32 tall.
        public static let capsuleContainerWidth: CGFloat = 84
        public static let capsuleContainerHeight: CGFloat = 32
        public static let capsuleTrailingMargin: CGFloat = 12
        public static let statusBarSideMargin: CGFloat = 12

        // Simulator layout - borderless window
        public static let toolbarToDeviceGap: CGFloat = 12  // Gap between toolbar and device

        // Chrome stacked above the device frame (toolbar + its gap). Both
        // `calculateWindowSize` (adds it) and `fitScale` (subtracts it) read from
        // here so the two never drift apart.
        public static var chromeHeight: CGFloat {
            SimulatorToolbar.Layout.height + toolbarToDeviceGap
        }
        // Breathing room kept around the device when fitting it to the screen.
        public static let screenFitMargin: CGFloat = 24
        // Never scale below this; a tiny frame stays usable even if it overflows.
        public static let minFitScale: CGFloat = 0.4
    }

    // MARK: - Device Configuration

    // Selected device (identity). `layoutDevice` shrinks it to fit a short screen.
    private static var currentDeviceSize: MobileDeviceSize = .defaultDevice

    // MARK: - UI Components - Simulator Shell

    private var toolbar: SimulatorToolbar?
    private var deviceFrame: DeviceFrame?
    private var deviceFrameWidthConstraint: NSLayoutConstraint?
    private var deviceFrameHeightConstraint: NSLayoutConstraint?
    private var phoneContentView: NSView?  // The view that contains the phone screen content

    // Scale currently applied to the device frame for the window's screen. Gates
    // `windowDidChangeScreen` so a spurious screen notification (or the resize
    // itself crossing a screen edge) doesn't re-fit when the scale is unchanged.
    private var appliedScale: CGFloat = 1
    /// Where the user dragged this window. A later refit must not aim at the
    /// frame AppKit still has from creation.
    private var placedOrigin: NSPoint?
    /// A title-bar drag is only visible in `windowWillMove`; the moves that follow
    /// carry no drag event, so they are attributed to it until the button is up.
    private var userDragging = false
    /// Set when automation is about to move a window; the following `windowDidMove` is that move.
    private var captureNextPlacement = false
    nonisolated(unsafe) private var automationMoveObserver: NSObjectProtocol?

    // MARK: - DevTools

    private var devToolsPanel: DevToolsPanel?
    private var isDevToolsVisible: Bool = false
    static let devToolsPanelWidth: CGFloat = DevToolsPanel.panelWidth

    // MARK: - UI Components - Phone Content

    private var viewController: SimulatorViewController?
    private var systemStatusBar: NSView?
    private var statusBarHeightConstraint: NSLayoutConstraint?
    private var statusRowHeightConstraint: NSLayoutConstraint?
    private var navigationBar: NSView?
    private var navigationBarHeightConstraint: NSLayoutConstraint?
    private var capsuleTopConstraint: NSLayoutConstraint?
    /// Our own window refits in flight: their animation steps are not a requested resize.
    private var refitting = 0
    /// A refit answering a requested resize lands at once, so the next request (an automation
    /// turn right after) finds no animation in flight.
    private var refitsImmediately = false
    private var floatingCapsuleContainer: NSView?
    private var floatingCapsuleMoreButton: NSButton?
    private var floatingCapsuleCloseButton: NSButton?
    private var floatingCapsuleDivider: NSView?
    private let phoneBrowserSurface = RunnerPhoneBrowserSurface()

    // Status bar components
    private var timeLabel: NSTextField?
    /// Last applied navigationBarTextStyle ("" = auto, follows the app theme).
    private var statusBarTextStyle: String = ""
    nonisolated(unsafe) private var appearanceObservation: NSKeyValueObservation?
    private var batteryView: NSView?
    private var signalView: NSView?
    private var notchView: NSView?
    // nonisolated(unsafe): invalidated from the nonisolated deinit, like the observer below.
    nonisolated(unsafe) private var clockTimer: Timer?

    // MARK: - State

    public private(set) var appId: String
    public private(set) var currentPath: String
    private let webTarget: (tabId: String, ownerAppId: String, ownerSessionId: UInt64)?
    private let headlessWebTarget: Bool
    private var preserveBrowserTabsOnClose = false

    var webTargetTabId: String? { webTarget?.tabId }
    var preservesWebTargetOnClose: Bool { preserveBrowserTabsOnClose }

    // Observers
    nonisolated(unsafe) private var navigationBarObserver: NSObjectProtocol?
    nonisolated(unsafe) private var navBarStateChangedObserver: NSObjectProtocol?
    private var suppressRuntimeCloseNotification = false
    private var preserveRuntimeSessionOnClose = false

    // MARK: - Sheet

    /// Set when this controller shows an lxapp as a bottom sheet over `sheetOpener`.
    private(set) var sheetOptions: RunnerSheetOptions?
    var isSheet: Bool { sheetOptions != nil }
    private(set) weak var sheetOpener: SimulatorWindowController?
    private var sheetSurface: RunnerSheetSurfaceView?
    private var sheetSurfaceHeight: NSLayoutConstraint?
    private var sheetExpanded = false
    private var sheetDragStartHeight: CGFloat?
    private var sheetClosing = false
    /// The downward speed of the drag that dismissed the sheet, for its slide-out.
    private var sheetReleaseVelocity: CGFloat = 0
    nonisolated(unsafe) private var sheetOpenerObservers: [NSObjectProtocol] = []
    /// The dim over this phone's screen while a sheet is up over it.
    private var sheetBackdrop: RunnerSheetBackdropView?
    
    // MARK: - Initialization
    
    public init(appId: String, path: String) {
        self.appId = appId
        self.currentPath = path
        self.webTarget = nil
        self.headlessWebTarget = false
        
        let window = Self.createSimulatorWindow()
        super.init(window: window)
        
        setupSimulatorMode()
        setupNotificationObservers()
    }

    /// A bottom sheet showing `sheetAppId` over `opener`'s simulated screen.
    init(
        sheetAppId: String,
        path: String,
        options: RunnerSheetOptions,
        opener: SimulatorWindowController
    ) {
        self.appId = sheetAppId
        self.currentPath = path
        self.webTarget = nil
        self.headlessWebTarget = false
        self.sheetOptions = options

        super.init(window: RunnerSheetWindow())

        sheetOpener = opener
        setupSheetMode()
        setupNotificationObservers()
    }

    init(webTarget: RunnerWebTarget, headless: Bool = false) {
        self.appId = webTarget.ownerAppId
        self.currentPath = webTarget.url.absoluteString
        self.headlessWebTarget = headless
        self.webTarget = (
            webTarget.tabId,
            webTarget.ownerAppId,
            webTarget.ownerSessionId
        )

        let window = Self.createSimulatorWindow()
        super.init(window: window)

        setupSimulatorMode()
    }
    
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }
    
    deinit {
        navigationBarObserver.map(NotificationCenter.default.removeObserver)
        navBarStateChangedObserver.map(NotificationCenter.default.removeObserver)
        automationMoveObserver.map(NotificationCenter.default.removeObserver)
        sheetOpenerObservers.forEach(NotificationCenter.default.removeObserver)
        clockTimer?.invalidate()
        appearanceObservation?.invalidate()
    }
    
    private func setupNotificationObservers() {
        navigationBarObserver = NotificationCenter.default.addObserver(
            forName: .capsuleNavigationBarStateChanged,
            object: nil,
            queue: .main
        ) { [weak self] notification in
            guard let appId = notification.userInfo?["appId"] as? String,
                  let path = notification.userInfo?["path"] as? String else { return }

            Task { @MainActor [weak self] in
                guard let self = self, appId == self.appId else { return }
                let navState = RunnerSupport.Navigation.state(appId: appId, path: path)
                self.updateNavigationBar(with: navState)
            }
        }

        // Rust drives navbar updates (page mount, lx.navigationBar.update(), …)
        // through updateNavBarUI, which posts this. The initial navbar is applied
        // before the page instance exists, so without this the title never lands.
        navBarStateChangedObserver = NotificationCenter.default.addObserver(
            forName: RunnerSupport.Navigation.stateChangedNotification,
            object: nil,
            queue: .main
        ) { [weak self] notification in
            let changedAppId = notification.object as? String
            Task { @MainActor [weak self] in
                guard let self = self else { return }
                if let changedAppId, changedAppId != self.appId { return }
                let navState = RunnerSupport.Navigation.state(appId: self.appId, path: self.currentPath)
                self.updateNavigationBar(with: navState)
            }
        }
    }
    
    // MARK: - Configuration
    
    public static func setWindowSize(_ deviceSize: MobileDeviceSize) {
        currentDeviceSize = deviceSize
        Layout.currentNotchSpec = layoutDevice().notchSpec
        Layout.currentDevice = layoutDevice()
    }

    /// The selected device shrunk to fit the screen; everything lays out 1:1 at
    /// this size, so taps stay correct (no view transform).
    private static func layoutDevice(screen: NSScreen? = nil) -> MobileDeviceSize {
        currentDeviceSize.scaled(by: fitScale(for: currentDeviceSize, screen: screen))
    }

    // MARK: - Window Creation

    private static func createSimulatorWindow() -> SimulatorWindow {
        let windowSize = calculateWindowSize(for: layoutDevice())

        let window = SimulatorWindow(
            contentRect: NSRect(x: 0, y: 0, width: windowSize.width, height: windowSize.height),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        window.center()
        // A window opened again (the app reopened) comes back where the last
        // one was left, not on the centre.
        RunnerWindowPlacement.restore(window)
        window.isReleasedWhenClosed = false
        window.title = "LingXia Simulator"
        return window
    }
    
    /// Toolbar + device frame + optional DevTools panel.
    private static func calculateWindowSize(for device: MobileDeviceSize, devToolsWidth: CGFloat = 0) -> CGSize {
        let frameSize = DeviceFrame.frameSize(for: device)
        let width = frameSize.width + devToolsWidth
        let height = Layout.chromeHeight + frameSize.height
        return CGSize(width: width, height: height)
    }

    /// Largest scale (≤1) that fits the full-size device frame inside the screen
    /// height, so a tall phone doesn't overflow a short laptop display. Fits
    /// height only — width (e.g. an open DevTools panel) is not constrained here.
    static func fitScale(for device: MobileDeviceSize, screen: NSScreen? = nil) -> CGFloat {
        guard let visible = (screen ?? NSScreen.main)?.visibleFrame else { return 1 }

        let frameSize = DeviceFrame.frameSize(for: device)
        let available = visible.height - Layout.chromeHeight - Layout.screenFitMargin
        let scale = available / frameSize.height
        return min(1.0, max(Layout.minFitScale, scale))  // never upscale; floor keeps a tiny screen usable
    }
    
    // MARK: - Setup
    
    private func setupSimulatorMode() {
        self.window?.delegate = self
        automationMoveObserver = NotificationCenter.default.addObserver(
            forName: Notification.Name("LingXiaAutomationWindowMutation"),
            object: nil,
            queue: nil
        ) { [weak self] _ in
            if Thread.isMainThread {
                MainActor.assumeIsolated {
                    self?.captureNextPlacement = true
                }
            } else {
                Task { @MainActor in
                    self?.captureNextPlacement = true
                }
            }
        }

        guard let window = self.window, let contentView = window.contentView else { return }

        // Transparent background - borderless window
        contentView.wantsLayer = true
        contentView.layer?.backgroundColor = NSColor.clear.cgColor

        // Setup simulator UI structure
        setupToolbar(in: contentView)
        setupDeviceFrame(in: contentView)
        setupDevToolsPanel(in: contentView)
        setupPhoneContent(appId: appId, path: currentPath)

        // Apply initial navigation configuration
        applyInitialNavigationConfiguration()

        DevToolsLogger.shared.log("Opened \(appId) → \(currentPath)", level: .nav)
    }
    
    // MARK: - Toolbar Setup
    
    private func setupToolbar(in contentView: NSView) {
        let toolbar = SimulatorToolbar()
        toolbar.translatesAutoresizingMaskIntoConstraints = false
        toolbar.setCurrentDevice(Self.currentDeviceSize)
        
        toolbar.onDeviceSelected = { device in
            RunnerApp.shared.setDeviceSize(device)
        }

        toolbar.onPostureSelected = { posture in
            RunnerApp.shared.setDevicePosture(posture)
        }

        toolbar.onRotateClicked = {
            RunnerApp.shared.toggleDeviceOrientation()
        }
        
        contentView.addSubview(toolbar)
        
        // Toolbar spans full width, same as device
        NSLayoutConstraint.activate([
            toolbar.topAnchor.constraint(equalTo: contentView.topAnchor),
            toolbar.leadingAnchor.constraint(equalTo: contentView.leadingAnchor),
            toolbar.trailingAnchor.constraint(equalTo: contentView.trailingAnchor),
            toolbar.heightAnchor.constraint(equalToConstant: SimulatorToolbar.Layout.height)
        ])
        
        self.toolbar = toolbar
    }
    
    // MARK: - Device Frame Setup

    private func setupDeviceFrame(in contentView: NSView) {
        // Seed `appliedScale` from the initial fit so the first screen change
        // only re-fits if it actually differs.
        appliedScale = Self.fitScale(for: Self.currentDeviceSize, screen: window?.screen)
        let device = Self.currentDeviceSize.scaled(by: appliedScale)
        let frame = DeviceFrame()
        frame.translatesAutoresizingMaskIntoConstraints = false
        frame.setDeviceSize(device)
        contentView.addSubview(frame)

        let frameSize = DeviceFrame.frameSize(for: device)
        let widthConstraint = frame.widthAnchor.constraint(equalToConstant: frameSize.width)
        let heightConstraint = frame.heightAnchor.constraint(equalToConstant: frameSize.height)

        // Left-aligned so devtools panel can appear on the right without shifting the phone
        NSLayoutConstraint.activate([
            frame.topAnchor.constraint(equalTo: toolbar!.bottomAnchor, constant: Layout.toolbarToDeviceGap),
            frame.leadingAnchor.constraint(equalTo: contentView.leadingAnchor),
            widthConstraint,
            heightConstraint,
        ])

        self.deviceFrame = frame
        self.deviceFrameWidthConstraint = widthConstraint
        self.deviceFrameHeightConstraint = heightConstraint
    }

    // MARK: - DevTools Panel Setup

    private func setupDevToolsPanel(in contentView: NSView) {
        guard let toolbar = toolbar, let deviceFrame = deviceFrame else { return }

        let panel = DevToolsPanel()
        panel.translatesAutoresizingMaskIntoConstraints = false
        panel.isHidden = true
        contentView.addSubview(panel)

        NSLayoutConstraint.activate([
            panel.topAnchor.constraint(equalTo: toolbar.bottomAnchor),
            panel.leadingAnchor.constraint(equalTo: deviceFrame.trailingAnchor),
            panel.widthAnchor.constraint(equalToConstant: Self.devToolsPanelWidth),
            panel.bottomAnchor.constraint(equalTo: contentView.bottomAnchor),
        ])

        self.devToolsPanel = panel
        panel.updateInfo(device: Self.currentDeviceSize, path: currentPath)
    }

    // MARK: - DevTools Toggle

    private func toggleDevTools(show: Bool) {
        isDevToolsVisible = show
        devToolsPanel?.isHidden = !show

        let devToolsWidth = show ? Self.devToolsPanelWidth : 0
        let newSize = Self.calculateWindowSize(
            for: Self.layoutDevice(screen: window?.screen),
            devToolsWidth: devToolsWidth
        )
        guard let window = self.window else { return }

        let newOrigin = centeredOrigin(for: newSize, around: anchorFrame(of: window))
        let newFrame = NSRect(origin: newOrigin, size: newSize)

        placeWindow(at: newFrame.origin)
        refitting += 1
        NSAnimationContext.runAnimationGroup({ ctx in
            ctx.duration = 0.25
            ctx.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
            window.animator().setFrame(newFrame, display: true)
        }, completionHandler: { [weak self] in self?.refitting -= 1 })

        if show {
            devToolsPanel?.updateInfo(device: Self.currentDeviceSize, path: currentPath)
            DevToolsLogger.shared.log("DevTools opened", level: .debug)
        }
    }

    // MARK: - Phone Content Setup
    
    private func setupPhoneContent(appId: String, path: String, in container: NSView? = nil) {
        guard let screenContainer = container ?? deviceFrame?.contentView else { return }
        
        // Create phone content view
        let phoneContent = NSView()
        phoneContent.wantsLayer = true
        phoneContent.layer?.backgroundColor = NSColor.windowBackgroundColor.cgColor
        phoneContent.translatesAutoresizingMaskIntoConstraints = false
        screenContainer.addSubview(phoneContent)
        
        NSLayoutConstraint.activate([
            phoneContent.topAnchor.constraint(equalTo: screenContainer.topAnchor),
            phoneContent.leadingAnchor.constraint(equalTo: screenContainer.leadingAnchor),
            phoneContent.trailingAnchor.constraint(equalTo: screenContainer.trailingAnchor),
            phoneContent.bottomAnchor.constraint(equalTo: screenContainer.bottomAnchor)
        ])
        
        self.phoneContentView = phoneContent
        
        if let webTarget {
            phoneBrowserSurface.onDismiss = { [weak self] in
                self?.window?.performClose(nil)
            }
            phoneBrowserSurface.present(
                tabId: webTarget.tabId,
                ownerAppId: webTarget.ownerAppId,
                ownerSessionId: webTarget.ownerSessionId,
                in: phoneContent,
                window: window,
                dismissible: false,
                topInset: Self.currentDeviceSize.usesPhoneChrome
                    ? Layout.systemStatusBarHeight
                    : 0
            )
            if Self.currentDeviceSize.usesPhoneChrome {
                setupWebStatusBar()
            }
            return
        }

        // Create view controller for WebView content
        let vc = SimulatorViewController(appId: appId, path: path, displayScale: appliedScale)
        vc.onTopLayer = { [weak self] modal in self?.applyTopLayer(modal) }
        if isSheet { vc.sheetTopInset = Self.sheetGrabberHeight }
        viewController = vc
        
        // Add view controller's view to phone content
        vc.view.translatesAutoresizingMaskIntoConstraints = false
        phoneContent.addSubview(vc.view)
        
        NSLayoutConstraint.activate([
            vc.view.topAnchor.constraint(equalTo: phoneContent.topAnchor),
            vc.view.leadingAnchor.constraint(equalTo: phoneContent.leadingAnchor),
            vc.view.trailingAnchor.constraint(equalTo: phoneContent.trailingAnchor),
            vc.view.bottomAnchor.constraint(equalTo: phoneContent.bottomAnchor)
        ])
        vc.presentSurface(in: window)
        
        // Phone UI overlay (status bar, nav bar, floating buttons) — phone only
        if Self.currentDeviceSize.usesPhoneChrome {
            Task { @MainActor [weak self] in
                self?.setupPhoneUIOverlay()
            }
        }
    }
    
    // MARK: - Phone UI Overlay (Status Bar, Nav Bar, Floating Buttons)
    
    private func setupPhoneUIOverlay() {
        guard let phoneContent = phoneContentView else { return }
        
        // Create system status bar (a sheet's grabber strip) and navigation bar
        let statusBar = isSheet ? createSheetGrabber() : createSystemStatusBar()
        let navBar = createNavigationBar()

        if isSheet {
            (navBar as? SimulatorNavigationBarView)?.onDrag = { [weak self] drag in
                self?.handleSheetDrag(drag)
            }
        } else {
            setupDragBehavior(statusBar)
        }
        
        phoneContent.addSubview(statusBar)
        phoneContent.addSubview(navBar)
        
        // Setup constraints
        let statusBarHeight = statusBar.heightAnchor.constraint(equalToConstant: topBarHeight)
        let navBarHeight = navBar.heightAnchor.constraint(equalToConstant: Layout.navBarHeight)
        NSLayoutConstraint.activate([
            statusBar.topAnchor.constraint(equalTo: phoneContent.topAnchor),
            statusBar.leadingAnchor.constraint(equalTo: phoneContent.leadingAnchor),
            statusBar.trailingAnchor.constraint(equalTo: phoneContent.trailingAnchor),
            statusBarHeight,

            navBar.topAnchor.constraint(equalTo: statusBar.bottomAnchor),
            navBar.leadingAnchor.constraint(equalTo: phoneContent.leadingAnchor),
            navBar.trailingAnchor.constraint(equalTo: phoneContent.trailingAnchor),
            navBarHeight
        ])

        self.systemStatusBar = statusBar
        self.statusBarHeightConstraint = statusBarHeight
        self.navigationBar = navBar
        self.navigationBarHeightConstraint = navBarHeight
        
        // Setup floating capsule buttons
        setupFloatingCapsuleButtons(in: phoneContent)

        // The initial sync in setupSimulatorMode can run before this overlay
        // exists. Apply the current page config now that the navbar view is
        // available, so the first screen does not wait for a later notification.
        applyInitialNavigationConfiguration()
    }

    /// How much of `container`'s top edge the simulated status bar covers, in
    /// the container's own points: zero below a navigation bar, the status bar
    /// height for a page drawn under it.
    func statusBarOverlap(of container: NSView) -> CGFloat {
        guard let statusBar = systemStatusBar, !statusBar.isHidden,
              statusBar.window != nil, statusBar.window === container.window
        else { return 0 }
        let bar = container.convert(statusBar.bounds, from: statusBar)
        let overlap = container.isFlipped
            ? bar.maxY - container.bounds.minY
            : container.bounds.maxY - bar.minY
        return min(max(0, overlap), container.bounds.height)
    }

    private func setupWebStatusBar() {
        guard let phoneContent = phoneContentView, systemStatusBar == nil else { return }
        let statusBar = createSystemStatusBar()
        statusBar.layer?.backgroundColor = NSColor.white.cgColor
        setupDragBehavior(statusBar)
        phoneContent.addSubview(statusBar)
        let height = statusBar.heightAnchor.constraint(equalToConstant: Layout.systemStatusBarHeight)
        NSLayoutConstraint.activate([
            statusBar.topAnchor.constraint(equalTo: phoneContent.topAnchor),
            statusBar.leadingAnchor.constraint(equalTo: phoneContent.leadingAnchor),
            statusBar.trailingAnchor.constraint(equalTo: phoneContent.trailingAnchor),
            height,
        ])
        systemStatusBar = statusBar
        statusBarHeightConstraint = height
        updateStatusBarTextColors(textStyle: "black")
    }
    
    private func createSystemStatusBar() -> NSView {
        let statusBar = NSView()
        statusBar.wantsLayer = true
        statusBar.layer?.backgroundColor = NSColor.clear.cgColor
        statusBar.translatesAutoresizingMaskIntoConstraints = false
        
        // Time label
        let time = createTimeLabel()
        statusBar.addSubview(time)
        self.timeLabel = time
        startClock()

        // Auto glyphs ("" textStyle) track the app theme; re-resolve on flips.
        appearanceObservation?.invalidate()
        appearanceObservation = NSApp.observe(\.effectiveAppearance) { [weak self] _, _ in
            Task { @MainActor [weak self] in
                guard let self else { return }
                self.updateStatusBarTextColors(textStyle: self.statusBarTextStyle)
                self.applyCapsuleChrome(from: RunnerSupport.Navigation.currentState())
                self.applyCapsuleSheetPalette(CapsuleOverlayPalette.current())
            }
        }
        
        // Battery view
        let battery = createBatteryView()
        statusBar.addSubview(battery)
        self.batteryView = battery

        // Signal bars (leading the battery, matching a real iOS status bar)
        let signal = createSignalView()
        statusBar.addSubview(signal)
        self.signalView = signal

        // Notch view
        let notch = createNotchView()
        statusBar.addSubview(notch)
        self.notchView = notch

        let row = NSLayoutGuide()
        statusBar.addLayoutGuide(row)
        let rowHeight = row.heightAnchor.constraint(equalToConstant: Layout.statusRowHeight)
        statusRowHeightConstraint = rowHeight

        NSLayoutConstraint.activate([
            row.topAnchor.constraint(equalTo: statusBar.topAnchor),
            rowHeight,

            time.leadingAnchor.constraint(equalTo: statusBar.leadingAnchor, constant: Layout.statusBarSideMargin),
            time.centerYAnchor.constraint(equalTo: row.centerYAnchor),

            battery.trailingAnchor.constraint(equalTo: statusBar.trailingAnchor, constant: -Layout.statusBarSideMargin),
            battery.centerYAnchor.constraint(equalTo: row.centerYAnchor),

            signal.trailingAnchor.constraint(equalTo: battery.leadingAnchor, constant: -8),
            signal.centerYAnchor.constraint(equalTo: row.centerYAnchor),

            notch.leadingAnchor.constraint(equalTo: statusBar.leadingAnchor),
            notch.trailingAnchor.constraint(equalTo: statusBar.trailingAnchor),
            notch.topAnchor.constraint(equalTo: statusBar.topAnchor),
            notch.bottomAnchor.constraint(equalTo: statusBar.bottomAnchor)
        ])
        
        return statusBar
    }
    
    private func createNavigationBar() -> NSView {
        let navBar = SimulatorNavigationBarView()
        navBar.wantsLayer = true
        navBar.layer?.backgroundColor = NSColor.clear.cgColor
        navBar.translatesAutoresizingMaskIntoConstraints = false
        return navBar
    }
    
    private func createTimeLabel() -> NSTextField {
        let label = NSTextField()
        label.isEditable = false
        label.isBordered = false
        label.backgroundColor = NSColor.clear
        label.font = NSFont.systemFont(ofSize: 11, weight: .medium)
        // Simulated iOS glyphs must not follow the macOS system appearance
        // (labelColor is white in dark mode → invisible on a white status bar).
        // Default to black; the page's textStyle overrides to white when needed.
        label.textColor = NSColor.black
        label.alignment = .left
        label.translatesAutoresizingMaskIntoConstraints = false
        label.stringValue = Self.clockString()
        return label
    }

    /// iPhone-style clock, honoring the system 12/24-hour setting (no AM/PM).
    private static func clockString() -> String {
        let is24h = (DateFormatter.dateFormat(fromTemplate: "j", options: 0, locale: .current) ?? "")
            .contains("H")
        let formatter = DateFormatter()
        formatter.locale = .current
        formatter.dateFormat = is24h ? "H:mm" : "h:mm"
        return formatter.string(from: Date())
    }

    private func startClock() {
        clockTimer?.invalidate()
        updateClock()
        // Tick each second; the label only re-renders when the minute rolls over.
        clockTimer = Timer.scheduledTimer(withTimeInterval: 1.0, repeats: true) { [weak self] _ in
            Task { @MainActor [weak self] in self?.updateClock() }
        }
    }

    private func updateClock() {
        let now = Self.clockString()
        if timeLabel?.stringValue != now {
            timeLabel?.stringValue = now
        }
    }
    
    private func createBatteryView() -> NSView {
        let container = NSView()
        container.translatesAutoresizingMaskIntoConstraints = false
        
        let outline = NSView()
        outline.wantsLayer = true
        outline.layer?.borderWidth = 1.0
        outline.layer?.borderColor = NSColor.black.cgColor
        outline.layer?.cornerRadius = 2.0
        outline.translatesAutoresizingMaskIntoConstraints = false
        
        let fill = NSView()
        fill.wantsLayer = true
        fill.layer?.backgroundColor = NSColor.systemGreen.cgColor
        fill.layer?.cornerRadius = 1.0
        fill.translatesAutoresizingMaskIntoConstraints = false
        
        let tip = NSView()
        tip.wantsLayer = true
        tip.layer?.backgroundColor = NSColor.black.cgColor
        tip.layer?.cornerRadius = 1.0
        tip.translatesAutoresizingMaskIntoConstraints = false
        
        container.addSubview(outline)
        container.addSubview(fill)
        container.addSubview(tip)
        
        NSLayoutConstraint.activate([
            outline.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            outline.centerYAnchor.constraint(equalTo: container.centerYAnchor),
            outline.widthAnchor.constraint(equalToConstant: 22),
            outline.heightAnchor.constraint(equalToConstant: 11),
            
            fill.leadingAnchor.constraint(equalTo: outline.leadingAnchor, constant: 1),
            fill.trailingAnchor.constraint(equalTo: outline.trailingAnchor, constant: -1),
            fill.topAnchor.constraint(equalTo: outline.topAnchor, constant: 1),
            fill.bottomAnchor.constraint(equalTo: outline.bottomAnchor, constant: -1),
            
            tip.leadingAnchor.constraint(equalTo: outline.trailingAnchor, constant: 1),
            tip.centerYAnchor.constraint(equalTo: outline.centerYAnchor),
            tip.widthAnchor.constraint(equalToConstant: 2),
            tip.heightAnchor.constraint(equalToConstant: 6),
            
            container.widthAnchor.constraint(equalToConstant: 26),
            container.heightAnchor.constraint(equalToConstant: 11)
        ])
        
        return container
    }
    
    /// Signal indicator: four bottom-aligned bars of increasing height, mirroring
    /// the Windows runner's `draw_indicators`. Uses `labelColor` so it recolors
    /// with the status-bar text style like the battery outline.
    private func createSignalView() -> NSView {
        let container = NSView()
        container.translatesAutoresizingMaskIntoConstraints = false

        let bars = 4
        let barWidth: CGFloat = 3
        let barGap: CGFloat = 2
        let maxHeight: CGFloat = 10
        let totalWidth = CGFloat(bars) * barWidth + CGFloat(bars - 1) * barGap

        for index in 0..<bars {
            let bar = NSView()
            bar.wantsLayer = true
            bar.layer?.backgroundColor = NSColor.black.cgColor
            bar.layer?.cornerRadius = 1
            bar.translatesAutoresizingMaskIntoConstraints = false
            container.addSubview(bar)

            let barHeight = 3 + CGFloat(index) * (maxHeight - 3) / CGFloat(bars - 1)
            NSLayoutConstraint.activate([
                bar.leadingAnchor.constraint(
                    equalTo: container.leadingAnchor,
                    constant: CGFloat(index) * (barWidth + barGap)),
                bar.bottomAnchor.constraint(equalTo: container.bottomAnchor),
                bar.widthAnchor.constraint(equalToConstant: barWidth),
                bar.heightAnchor.constraint(equalToConstant: barHeight)
            ])
        }

        NSLayoutConstraint.activate([
            container.widthAnchor.constraint(equalToConstant: totalWidth),
            container.heightAnchor.constraint(equalToConstant: maxHeight)
        ])

        return container
    }

    private func createNotchView() -> NSView {
        let container = NSView()
        container.wantsLayer = true
        container.translatesAutoresizingMaskIntoConstraints = false

        let spec = Layout.currentNotchSpec
        if spec.width > 0 && spec.height > 0 {
            let notch = NSView()
            notch.wantsLayer = true
            notch.layer?.backgroundColor = NSColor.black.cgColor
            notch.layer?.cornerRadius = spec.cornerRadius
            notch.translatesAutoresizingMaskIntoConstraints = false

            container.addSubview(notch)
            // Float the cutout below the top edge like the real Dynamic Island
            // (and the Windows runner's `CUTOUT_TOP_INSET`), scaled to match the
            // fitted device. A flush-to-edge pill reads as neither notch nor island.
            let topInset = (8 * appliedScale).rounded()
            NSLayoutConstraint.activate([
                notch.centerXAnchor.constraint(equalTo: container.centerXAnchor),
                notch.topAnchor.constraint(equalTo: container.topAnchor, constant: topInset),
                notch.widthAnchor.constraint(equalToConstant: spec.width),
                notch.heightAnchor.constraint(equalToConstant: spec.height)
            ])
        }

        return container
    }
    
    private func setupDragBehavior(_ statusBar: NSView) {
        let dragView = DraggableView()
        dragView.targetWindow = self.window
        dragView.frame = statusBar.bounds
        dragView.autoresizingMask = [.width, .height]
        statusBar.addSubview(dragView, positioned: .below, relativeTo: nil)
        
        [timeLabel, batteryView, signalView, notchView].compactMap { $0 }.forEach {
            statusBar.addSubview($0, positioned: .above, relativeTo: dragView)
        }
    }
    
    private func setupFloatingCapsuleButtons(in contentView: NSView) {
        guard floatingCapsuleContainer == nil else { return }
        
        // Mirrors the iOS LxAppUnifiedCapsuleView: rounded pill, hairline stroke,
        // a 0.5pt divider between the two buttons (··· and close). Fill/icon
        // colors follow the simulated host scheme.
        let capsuleContainer = NSView()
        capsuleContainer.wantsLayer = true
        capsuleContainer.layer?.cornerRadius = Layout.capsuleContainerHeight / 2
        capsuleContainer.layer?.borderWidth = 0.5
        capsuleContainer.translatesAutoresizingMaskIntoConstraints = false
        capsuleContainer.shadow = NSShadow()
        capsuleContainer.layer?.shadowColor = NSColor.black.cgColor
        capsuleContainer.layer?.shadowOpacity = 0.1
        capsuleContainer.layer?.shadowOffset = CGSize(width: 0, height: 1)
        capsuleContainer.layer?.shadowRadius = 2

        contentView.addSubview(capsuleContainer)

        let moreButton = makeButton(image: CapsuleButtonImages.createThreeDotsImage(), action: #selector(moreButtonClicked))
        let closeButton = makeButton(image: CapsuleButtonImages.createCloseButtonImage(), action: #selector(closeButtonClicked))
        let divider = NSView()
        divider.wantsLayer = true
        capsuleContainer.addSubview(moreButton)
        capsuleContainer.addSubview(divider)
        capsuleContainer.addSubview(closeButton)

        let capsuleTop = capsuleContainer.topAnchor.constraint(
            equalTo: contentView.topAnchor, constant: capsuleTop())
        capsuleTopConstraint = capsuleTop
        NSLayoutConstraint.activate([
            capsuleTop,
            capsuleContainer.trailingAnchor.constraint(equalTo: contentView.trailingAnchor, constant: -Layout.capsuleTrailingMargin),
            capsuleContainer.widthAnchor.constraint(equalToConstant: Layout.capsuleContainerWidth),
            capsuleContainer.heightAnchor.constraint(equalToConstant: Layout.capsuleContainerHeight)
        ])

        // iOS metrics: 38pt buttons, 4pt edge padding, 0.5×20 divider between them.
        let buttonWidth: CGFloat = 38
        let edge: CGFloat = 4
        let h = Layout.capsuleContainerHeight
        moreButton.frame = NSRect(x: edge, y: 0, width: buttonWidth, height: h)
        divider.frame = NSRect(x: edge + buttonWidth, y: (h - 20) / 2, width: 0.5, height: 20)
        closeButton.frame = NSRect(x: edge + buttonWidth + 0.5, y: 0, width: buttonWidth, height: h)

        self.floatingCapsuleContainer = capsuleContainer
        self.floatingCapsuleMoreButton = moreButton
        self.floatingCapsuleCloseButton = closeButton
        self.floatingCapsuleDivider = divider
        applyCapsuleChrome(from: RunnerSupport.Navigation.currentState())
        applyCapsuleVisibility()
        RunnerApp.shared.capsuleDidBecomeReady(self)
    }

    /// Fill, stroke, and icon tint for the floating pill. Prefers the rust
    /// resolved capsule style (same as iOS); falls back to the simulated
    /// host scheme when no page chrome has landed yet.
    private func applyCapsuleChrome(from config: NavigationBarState?) {
        guard let capsule = floatingCapsuleContainer else { return }
        let dark = NSApp.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        let background: NSColor
        let foreground: NSColor
        let divider: NSColor
        if let config {
            background = Self.colorFromARGB(config.capsule_background_color)
            foreground = Self.colorFromARGB(config.capsule_foreground_color)
            divider = Self.colorFromARGB(config.capsule_divider_color)
        } else if dark {
            background = NSColor(srgbRed: 0x1C / 255, green: 0x1C / 255, blue: 0x1E / 255, alpha: 0.95)
            foreground = NSColor(srgbRed: 0xE5 / 255, green: 0xE5 / 255, blue: 0xEA / 255, alpha: 1)
            divider = NSColor.white.withAlphaComponent(0.18)
        } else {
            background = NSColor.white.withAlphaComponent(0.9)
            foreground = NSColor(srgbRed: 0x3C / 255, green: 0x3C / 255, blue: 0x43 / 255, alpha: 1)
            divider = NSColor.gray.withAlphaComponent(0.3)
        }
        capsule.layer?.backgroundColor = background.cgColor
        capsule.layer?.borderColor = divider.cgColor
        floatingCapsuleDivider?.layer?.backgroundColor = divider.cgColor
        floatingCapsuleMoreButton?.contentTintColor = foreground
        floatingCapsuleCloseButton?.contentTintColor = foreground
    }

    /// Show the pill unless this is the host's home lxapp or the preset has no phone chrome.
    func applyCapsuleVisibility() {
        let phoneChrome = Self.currentDeviceSize.usesPhoneChrome && webTarget == nil
        floatingCapsuleContainer?.isHidden = !phoneChrome || !RunnerApp.shared.capsuleShown(for: appId)
    }

    /// Answer the runtime's capsule measurement with the floating pill's frame
    /// in the lxapp page's CSS pixel space. WKWebView view points are CSS
    /// pixels (no page zoom is applied), so a plain view-space conversion is
    /// the whole mapping. Nil while the pill is hidden — a desktop-preset
    /// device draws no phone chrome and must keep reporting "no capsule".
    func capsuleRect(for requestedAppId: String) -> [String: Double]? {
        guard requestedAppId == appId,
              let capsule = floatingCapsuleContainer,
              !capsule.isHidden,
              capsule.window != nil else { return nil }
        // The SDK's current page is the sheet's while one is up; the opener measures its own.
        let current = RunnerSupport.PageChrome.currentPageView()
        guard let page = current?.window === capsule.window ? current : viewController?.pageView,
              page.window === capsule.window else { return nil }
        let rect = capsule.convert(capsule.bounds, to: page)
        guard rect.width > 0, rect.height > 0 else { return nil }
        return [
            "width": Double(rect.width),
            "height": Double(rect.height),
            "top": Double(rect.minY),
            "left": Double(rect.minX),
            "right": Double(rect.maxX),
            "bottom": Double(rect.maxY),
        ]
    }
    
    func floatingTabBarInset(for requestedAppId: String) -> Double? {
        viewController?.floatingTabBarInset(for: requestedAppId)
    }

    private func makeButton(image: NSImage?, action: Selector) -> NSButton {
        let button = NSButton()
        button.image = image
        button.imageScaling = .scaleProportionallyDown
        button.isBordered = false
        button.bezelStyle = .regularSquare
        button.target = self
        button.action = action
        button.wantsLayer = true
        button.layer?.backgroundColor = NSColor.clear.cgColor
        return button
    }
    
    // MARK: - Device Change Handling
    
    func applyDeviceChange(_ newDevice: MobileDeviceSize) {
        Self.currentDeviceSize = newDevice
        toolbar?.setCurrentDevice(newDevice)
        DevToolsLogger.shared.log("Device → \(newDevice.displayName) (\(newDevice.sizeDescription))", level: .debug)
        refitToCurrentScreen()
        // A switch back from the desktop shell lands here too: the phone presents again.
        viewController?.presentSurface(in: window)
    }

    /// Re-fit the selected device to the window's current screen and resize. Runs
    /// on a device switch and when the window moves to another display (a shorter
    /// screen needs a smaller scale). The device identity is unchanged; only the
    /// scaled layout differs.
    private func refitToCurrentScreen() {
        // A sheet follows its opener's screen instead.
        guard !isSheet else { return }
        let scale = Self.fitScale(for: Self.currentDeviceSize, screen: window?.screen)
        appliedScale = scale
        let layout = Self.currentDeviceSize.scaled(by: scale)
        Layout.currentNotchSpec = layout.notchSpec
        Layout.currentDevice = layout

        // Resize window (preserve devtools panel if open).
        let devToolsWidth = isDevToolsVisible ? Self.devToolsPanelWidth : 0
        let newWindowSize = Self.calculateWindowSize(for: layout, devToolsWidth: devToolsWidth)

        guard let window = self.window else { return }

        // Centered on where the window actually is, or where the user left it
        // when a later pass has already snapped the frame back.
        let newOrigin = centeredOrigin(for: newWindowSize, around: anchorFrame(of: window))
        let newFrame = NSRect(origin: newOrigin, size: newWindowSize)
        placeWindow(at: newFrame.origin)
        if refitsImmediately {
            window.setFrame(newFrame, display: true)
        } else {
            refitting += 1
            NSAnimationContext.runAnimationGroup({ context in
                context.duration = 0.3
                context.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
                window.animator().setFrame(newFrame, display: true)
            }, completionHandler: { [weak self] in self?.refitting -= 1 })
        }

        updateDeviceFrameSize(for: layout)
        viewController?.setDisplayScale(scale)
        updateNotchView()
        updateStatusBarConstraints()
    }

    private func updateDeviceFrameSize(for device: MobileDeviceSize) {
        guard let deviceFrame = deviceFrame else { return }

        deviceFrame.setDeviceSize(device)
        let frameSize = DeviceFrame.frameSize(for: device)
        deviceFrameWidthConstraint?.constant = frameSize.width
        deviceFrameHeightConstraint?.constant = frameSize.height
        deviceFrame.needsLayout = true

        // Refresh devtools info panel (selected device identity, not the scaled size)
        devToolsPanel?.updateInfo(device: Self.currentDeviceSize, path: currentPath)

        // Phone UI overlay: show for phones, hide for larger shell-backed shapes.
        if webTarget != nil {
            navigationBar?.isHidden = true
            floatingCapsuleContainer?.isHidden = true
            systemStatusBar?.isHidden = !device.usesPhoneChrome
            phoneBrowserSurface.setTopInset(
                device.usesPhoneChrome ? Layout.systemStatusBarHeight : 0
            )
            if device.usesPhoneChrome {
                setupWebStatusBar()
            }
        } else if !device.usesPhoneChrome {
            systemStatusBar?.isHidden = true
            navigationBar?.isHidden   = true
            floatingCapsuleContainer?.isHidden = true
        } else {
            systemStatusBar?.isHidden = false
            // navigationBar visibility is managed by updateNavigationBar
            floatingCapsuleContainer?.isHidden = !RunnerApp.shared.capsuleShown(for: appId)
            if systemStatusBar == nil, phoneContentView != nil {
                setupPhoneUIOverlay()
            } else {
                applyInitialNavigationConfiguration()
            }
        }
    }

    private func updateNotchView() {
        guard let systemStatusBar = systemStatusBar else { return }
        
        // Remove old notch view
        notchView?.removeFromSuperview()
        
        // Create new notch view with updated spec
        let newNotch = createNotchView()
        systemStatusBar.addSubview(newNotch)
        
        NSLayoutConstraint.activate([
            newNotch.leadingAnchor.constraint(equalTo: systemStatusBar.leadingAnchor),
            newNotch.trailingAnchor.constraint(equalTo: systemStatusBar.trailingAnchor),
            newNotch.topAnchor.constraint(equalTo: systemStatusBar.topAnchor),
            newNotch.bottomAnchor.constraint(equalTo: systemStatusBar.bottomAnchor)
        ])
        
        self.notchView = newNotch
    }
    
    private func updateStatusBarConstraints() {
        statusBarHeightConstraint?.constant = topBarHeight
        statusRowHeightConstraint?.constant = Layout.statusRowHeight
        navigationBarHeightConstraint?.constant = Layout.navBarHeight
        capsuleTopConstraint?.constant = capsuleTop()
        systemStatusBar?.needsLayout = true
    }

    /// The capsule centred on the navigation bar, as the iOS host places it.
    private func capsuleTop() -> CGFloat {
        topBarHeight + (Layout.navBarHeight - Layout.capsuleContainerHeight) / 2
    }

    /// The strip above the navigation bar: the status bar, or a sheet's grabber.
    private var topBarHeight: CGFloat {
        isSheet ? Self.sheetGrabberHeight * appliedScale : Layout.systemStatusBarHeight
    }
    
    private func applyInitialNavigationConfiguration() {
        guard let navBar = navigationBar else { return }

        if !appId.isEmpty, !currentPath.isEmpty {
            let navState = RunnerSupport.Navigation.state(appId: appId, path: currentPath)
            updateNavigationBar(with: navState)
        } else {
            navBar.layer?.backgroundColor = NSColor.systemBlue.cgColor
        }
    }
    
    /// A GPU page's open dialog covers the navigation bar, which takes no clicks meanwhile;
    /// the status bar keeps its text over the dialog's scrim.
    private func applyTopLayer(_ modal: Bool) {
        if modal {
            navigationBar?.isHidden = true
            systemStatusBar?.layer?.backgroundColor = NSColor.clear.cgColor
        } else if !appId.isEmpty, !currentPath.isEmpty {
            updateNavigationBar(with: RunnerSupport.Navigation.state(appId: appId, path: currentPath))
        }
    }

    // MARK: - Navigation Bar Update
    
    public func updateNavigationBar(with config: NavigationBarState?) {
        guard let navBar = navigationBar else { return }
        
        navBar.wantsLayer = true
        
        if let config = config {
            let bgColor = Self.colorFromARGB(config.background_color)
            let isTransparent = RunnerSupport.TabBar.isTransparent(config.background_color)
            // Explicit navigationBarTextStyle wins; otherwise an opaque navbar
            // contrasts against its background color, and a transparent/hidden
            // bar resolves against the app theme ("" → auto).
            var textStyle = config.text_style.toString()
            if textStyle.isEmpty, config.show_navbar, !isTransparent {
                textStyle = Self.isColorDark(config.background_color) ? "white" : "black"
            }

            if config.show_navbar {
                if isTransparent {
                    navBar.layer?.backgroundColor = NSColor.clear.cgColor
                    systemStatusBar?.layer?.backgroundColor = NSColor.clear.cgColor
                    viewController?.updateTopMargin(0)
                } else {
                    navBar.layer?.backgroundColor = bgColor.cgColor
                    systemStatusBar?.layer?.backgroundColor = bgColor.cgColor
                    viewController?.updateTopMargin(topBarHeight + Layout.navBarHeight)
                }

                updateStatusBarTextColors(textStyle: textStyle)
                setupNavigationBarTitle(in: navBar, title: config.title_text.toString(), textStyle: textStyle)
                updateNavigationButtons(config, textStyle: textStyle)
                navBar.isHidden = false
            } else {
                navBar.layer?.backgroundColor = NSColor.clear.cgColor
                systemStatusBar?.layer?.backgroundColor = NSColor.clear.cgColor
                updateStatusBarTextColors(textStyle: textStyle)
                navBar.subviews.forEach { $0.removeFromSuperview() }
                // Hidden, not just clear: a clear bar still takes the page's clicks.
                navBar.isHidden = true
                viewController?.updateTopMargin(0)
            }
        } else {
            navBar.layer?.backgroundColor = NSColor.clear.cgColor
            systemStatusBar?.layer?.backgroundColor = NSColor.clear.cgColor
            updateStatusBarTextColors(textStyle: "")
            navBar.subviews.forEach { $0.removeFromSuperview() }
            navBar.isHidden = true
            viewController?.updateTopMargin(0)
        }
        applyCapsuleChrome(from: config)
    }
    
    private static func colorFromARGB(_ argb: UInt32) -> NSColor {
        let alpha = CGFloat((argb >> 24) & 0xFF) / 255.0
        let red = CGFloat((argb >> 16) & 0xFF) / 255.0
        let green = CGFloat((argb >> 8) & 0xFF) / 255.0
        let blue = CGFloat(argb & 0xFF) / 255.0
        return NSColor(red: red, green: green, blue: blue, alpha: alpha)
    }
    
    private func setupNavigationBarTitle(in navBar: NSView, title: String, textStyle: String) {
        navBar.subviews.filter { $0 is NSTextField }.forEach { $0.removeFromSuperview() }
        
        let titleLabel = NSTextField(labelWithString: title)
        titleLabel.font = NSFont.systemFont(ofSize: 16, weight: .medium)
        titleLabel.textColor = textStyle == "white" ? NSColor.white : NSColor.black
        titleLabel.alignment = .center
        titleLabel.translatesAutoresizingMaskIntoConstraints = false
        
        navBar.addSubview(titleLabel)
        
        NSLayoutConstraint.activate([
            titleLabel.centerXAnchor.constraint(equalTo: navBar.centerXAnchor),
            titleLabel.centerYAnchor.constraint(equalTo: navBar.centerYAnchor)
        ])
    }
    
    private func updateNavigationButtons(_ config: NavigationBarState, textStyle: String) {
        guard let navBar = navigationBar else { return }
        
        navBar.subviews.filter { !($0 is NSTextField) }.forEach { $0.removeFromSuperview() }
        
        let buttonSize: CGFloat = 24
        let buttonY: CGFloat = (Layout.navBarHeight - buttonSize) / 2
        let buttonX: CGFloat = 16
        let iconColor = textStyle == "white" ? NSColor.white : NSColor.black
        
        if config.show_back_button, let image = CapsuleButtonImages.createBackButtonImage(color: iconColor) {
            let backButton = makeButton(image: image, action: #selector(backButtonClicked))
            backButton.setAccessibilityLabel("Back")
            backButton.frame = NSRect(x: buttonX, y: buttonY, width: buttonSize, height: buttonSize)
            navBar.addSubview(backButton)
        } else if config.show_home_button, let image = CapsuleButtonImages.createHomeButtonImage(color: iconColor) {
            let homeButton = makeButton(image: image, action: #selector(homeButtonClicked))
            homeButton.setAccessibilityLabel("Home")
            homeButton.frame = NSRect(x: buttonX, y: buttonY, width: buttonSize, height: buttonSize)
            navBar.addSubview(homeButton)
        }
    }
    
    private func updateStatusBarTextColors(textStyle: String) {
        statusBarTextStyle = textStyle
        let textColor: NSColor
        switch textStyle {
        case "white":
            textColor = .white
        case "black":
            textColor = .black
        default:
            // Unset / "auto": follow the app theme, matching pages whose
            // background adapts via prefers-color-scheme.
            let dark = NSApp.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
            textColor = dark ? .white : .black
        }

        timeLabel?.textColor = textColor

        batteryView?.subviews.forEach { subview in
            if subview.layer?.borderColor != nil {
                subview.layer?.borderColor = textColor.cgColor
            }
        }

        // Signal bars are solid fills, not outlines — recolor their backgrounds.
        signalView?.subviews.forEach { $0.layer?.backgroundColor = textColor.cgColor }
    }

    /// Same luminance rule as the Android/iOS hosts use for navbar contrast.
    private static func isColorDark(_ argb: UInt32) -> Bool {
        let red = Double((argb >> 16) & 0xFF)
        let green = Double((argb >> 8) & 0xFF)
        let blue = Double(argb & 0xFF)
        return 0.299 * red + 0.587 * green + 0.114 * blue < 128
    }
    
    // MARK: - Button Actions
    
    @objc private func backButtonClicked() {
        let _ = onLxappEvent(appId, LxAppUiEventType.NavigationClick, "back")
    }

    @objc private func homeButtonClicked() {
        let _ = onLxappEvent(appId, LxAppUiEventType.NavigationClick, "home")
    }

    private var capsuleSheetOverlay: NSView?
    private var capsuleSheetDimmed: NSView?
    private var capsuleSheetSurface: NSView?
    private var capsuleSheetTitle: NSTextField?
    private var capsuleSheetDot: NSTextField?
    private var capsuleSheetVersion: NSTextField?
    private var capsuleSheetBadge: NSView?
    private var capsuleSheetBadgeLabel: NSTextField?
    private var capsuleSheetSeparator: NSView?
    private var capsuleSheetActionButtons: [NSButton] = []

    @objc private func moreButtonClicked() {
        // Match iOS's "···" sheet: a dimmed backdrop with a rounded bottom
        // sheet — name + version header, then a clean/restart action row.
        guard let phoneContent = phoneContentView, capsuleSheetOverlay == nil else { return }
        // Mirror iOS: show the lxapp's own name, version, and channel badge from
        // release_type (a `lingxia dev` bundle pins itself to the draft
        // channel) — not the Runner's own Bundle.main version.
        let info = getLxAppInfo(appId)
        let appName = info.app_name.toString()
        let displayName = appName.isEmpty ? appId : appName
        let appVersion = info.version.toString()
        let versionText = appVersion.isEmpty ? "—" : appVersion
        let releaseType = info.release_type.toString().lowercased()

        let palette = CapsuleOverlayPalette.current()
        let overlay = NSView(frame: phoneContent.bounds)
        overlay.autoresizingMask = [.width, .height]
        phoneContent.addSubview(overlay)

        // Dimmed backdrop behind the sheet — a click on it (outside the sheet)
        // dismisses; clicks on the sheet's buttons are not intercepted.
        let dimmed = CapsuleSheetDismissView(frame: overlay.bounds)
        dimmed.autoresizingMask = [.width, .height]
        dimmed.wantsLayer = true
        dimmed.onMouseDown = { [weak self] in self?.dismissCapsuleSheet() }
        overlay.addSubview(dimmed)

        let sheet = NSView()
        sheet.translatesAutoresizingMaskIntoConstraints = false
        sheet.wantsLayer = true
        sheet.layer?.cornerRadius = 16
        sheet.layer?.maskedCorners = [.layerMinXMaxYCorner, .layerMaxXMaxYCorner]
        overlay.addSubview(sheet)

        let name = NSTextField(labelWithString: displayName)
        name.font = .boldSystemFont(ofSize: 16)
        name.lineBreakMode = .byTruncatingTail
        name.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        name.translatesAutoresizingMaskIntoConstraints = false
        let dot = NSTextField(labelWithString: " · ")
        dot.font = .systemFont(ofSize: 16)
        dot.setContentCompressionResistancePriority(.required, for: .horizontal)
        dot.translatesAutoresizingMaskIntoConstraints = false
        let ver = NSTextField(labelWithString: versionText)
        ver.font = .systemFont(ofSize: 14)
        ver.setContentCompressionResistancePriority(.required, for: .horizontal)
        ver.translatesAutoresizingMaskIntoConstraints = false

        let separator = NSView()
        separator.translatesAutoresizingMaskIntoConstraints = false
        separator.wantsLayer = true

        let clean = makeCapsuleSheetButton(symbol: "trash", title: "Clear cache", action: #selector(capsuleCleanTapped), palette: palette)
        let restart = makeCapsuleSheetButton(symbol: "arrow.clockwise", title: "Restart", action: #selector(capsuleRestartTapped), palette: palette)
        let snapshot = RunnerSupport.MoreActions.load(appId: appId)
        let customButtons = snapshot.items.enumerated().map { index, item -> NSButton in
            let button = makeCapsuleSheetButton(
                imagePath: item.iconPath,
                title: item.label,
                action: #selector(capsuleMoreTapped(_:)),
                palette: palette
            )
            button.identifier = NSUserInterfaceItemIdentifier(snapshot.token(at: index))
            return button
        }
        let actionButtons: [NSButton] = [clean, restart] + customButtons
        let actions = NSStackView()
        actions.orientation = .vertical
        actions.distribution = .fill
        actions.spacing = 8
        actions.translatesAutoresizingMaskIntoConstraints = false
        for rowStart in stride(from: 0, to: actionButtons.count, by: 5) {
            let row = NSStackView(views: Array(actionButtons[rowStart..<min(rowStart + 5, actionButtons.count)]))
            row.distribution = .fillEqually
            row.spacing = 0
            row.heightAnchor.constraint(equalToConstant: 88).isActive = true
            actions.addArrangedSubview(row)
        }

        sheet.addSubview(name)
        sheet.addSubview(dot)
        sheet.addSubview(ver)
        sheet.addSubview(separator)
        sheet.addSubview(actions)

        NSLayoutConstraint.activate([
            sheet.leadingAnchor.constraint(equalTo: overlay.leadingAnchor),
            sheet.trailingAnchor.constraint(equalTo: overlay.trailingAnchor),
            sheet.bottomAnchor.constraint(equalTo: overlay.bottomAnchor),

            name.topAnchor.constraint(equalTo: sheet.topAnchor, constant: 16),
            name.leadingAnchor.constraint(equalTo: sheet.leadingAnchor, constant: 20),
            dot.firstBaselineAnchor.constraint(equalTo: name.firstBaselineAnchor),
            dot.leadingAnchor.constraint(equalTo: name.trailingAnchor),
            ver.firstBaselineAnchor.constraint(equalTo: name.firstBaselineAnchor),
            ver.leadingAnchor.constraint(equalTo: dot.trailingAnchor),
            ver.trailingAnchor.constraint(lessThanOrEqualTo: sheet.trailingAnchor, constant: -20),

            separator.topAnchor.constraint(equalTo: name.bottomAnchor, constant: 12),
            separator.leadingAnchor.constraint(equalTo: sheet.leadingAnchor),
            separator.trailingAnchor.constraint(equalTo: sheet.trailingAnchor),
            separator.heightAnchor.constraint(equalToConstant: 1),

            actions.topAnchor.constraint(equalTo: separator.bottomAnchor, constant: 14),
            actions.leadingAnchor.constraint(equalTo: sheet.leadingAnchor, constant: 20),
            actions.trailingAnchor.constraint(equalTo: sheet.trailingAnchor, constant: -20),
            actions.bottomAnchor.constraint(equalTo: sheet.bottomAnchor, constant: -20),
        ])

        if let badge = Self.makeReleaseBadge(releaseType) {
            sheet.addSubview(badge.pill)
            NSLayoutConstraint.activate([
                badge.pill.leadingAnchor.constraint(equalTo: ver.trailingAnchor, constant: 4),
                badge.pill.centerYAnchor.constraint(equalTo: ver.centerYAnchor),
                badge.pill.trailingAnchor.constraint(lessThanOrEqualTo: sheet.trailingAnchor, constant: -20),
            ])
            capsuleSheetBadge = badge.pill
            capsuleSheetBadgeLabel = badge.label
        }

        capsuleSheetOverlay = overlay
        capsuleSheetDimmed = dimmed
        capsuleSheetSurface = sheet
        capsuleSheetTitle = name
        capsuleSheetDot = dot
        capsuleSheetVersion = ver
        capsuleSheetSeparator = separator
        capsuleSheetActionButtons = actionButtons
        applyCapsuleSheetPalette(palette)
    }

    private func applyCapsuleSheetPalette(_ palette: CapsuleOverlayPalette) {
        guard capsuleSheetOverlay != nil else { return }
        capsuleSheetDimmed?.layer?.backgroundColor = palette.scrim.cgColor
        capsuleSheetSurface?.layer?.backgroundColor = palette.surface.cgColor
        capsuleSheetTitle?.textColor = palette.title
        capsuleSheetDot?.textColor = palette.secondary
        capsuleSheetVersion?.textColor = palette.secondary
        let dark = NSApp.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        capsuleSheetBadgeLabel?.textColor = dark
            ? NSColor(srgbRed: 0.58, green: 0.77, blue: 0.99, alpha: 1)
            : NSColor(srgbRed: 0.11, green: 0.31, blue: 0.85, alpha: 1)
        capsuleSheetBadge?.layer?.backgroundColor = (dark
            ? NSColor(srgbRed: 0.12, green: 0.23, blue: 0.37, alpha: 1)
            : NSColor(srgbRed: 0.86, green: 0.92, blue: 0.99, alpha: 1)).cgColor
        capsuleSheetSeparator?.layer?.backgroundColor = palette.separator.cgColor
        for button in capsuleSheetActionButtons {
            styleCapsuleSheetButton(button, palette: palette)
        }
    }

    /// A DFT channel pill for the capsule sheet, mirroring iOS's release
    /// badge (colors match LxAppCapsuleMenu.releaseBadge). Nil for Release.
    private static func makeReleaseBadge(_ releaseType: String) -> (pill: NSView, label: NSTextField)? {
        guard releaseType == "draft" else { return nil }

        let label = NSTextField(labelWithString: "DFT")
        label.font = .systemFont(ofSize: 10, weight: .semibold)
        label.alignment = .center
        label.translatesAutoresizingMaskIntoConstraints = false

        let pill = NSView()
        pill.translatesAutoresizingMaskIntoConstraints = false
        pill.wantsLayer = true
        pill.layer?.cornerRadius = 8
        pill.addSubview(label)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: pill.leadingAnchor, constant: 5),
            label.trailingAnchor.constraint(equalTo: pill.trailingAnchor, constant: -5),
            label.topAnchor.constraint(equalTo: pill.topAnchor, constant: 2),
            label.bottomAnchor.constraint(equalTo: pill.bottomAnchor, constant: -2),
        ])
        return (pill, label)
    }

    private func makeCapsuleSheetButton(
        symbol: String,
        title: String,
        action: Selector,
        palette: CapsuleOverlayPalette
    ) -> NSButton {
        let button = NSButton()
        button.translatesAutoresizingMaskIntoConstraints = false
        button.isBordered = false
        button.imagePosition = .imageAbove
        button.image = NSImage(systemSymbolName: symbol, accessibilityDescription: title)?
            .withSymbolConfiguration(
                NSImage.SymbolConfiguration(pointSize: Self.capsuleActionIconSize, weight: .regular)
            )
        button.title = title
        button.font = .systemFont(ofSize: 11)
        button.cell?.wraps = true
        button.cell?.usesSingleLineMode = false
        button.target = self
        button.action = action
        styleCapsuleSheetButton(button, palette: palette)
        return button
    }

    private func makeCapsuleSheetButton(
        imagePath: String,
        title: String,
        action: Selector,
        palette: CapsuleOverlayPalette
    ) -> NSButton {
        let button = NSButton()
        button.translatesAutoresizingMaskIntoConstraints = false
        button.isBordered = false
        button.imagePosition = .imageAbove
        button.image = Self.capsuleActionIcon(contentsOfFile: imagePath)
        button.imageScaling = .scaleProportionallyUpOrDown
        button.title = title
        button.font = .systemFont(ofSize: 11)
        button.cell?.wraps = true
        button.cell?.usesSingleLineMode = false
        button.target = self
        button.action = action
        styleCapsuleSheetButton(button, palette: palette)
        return button
    }

    private func styleCapsuleSheetButton(_ button: NSButton, palette: CapsuleOverlayPalette) {
        let title = button.attributedTitle.string.isEmpty ? button.title : button.attributedTitle.string
        button.contentTintColor = palette.icon
        button.attributedTitle = NSAttributedString(
            string: title,
            attributes: [
                .foregroundColor: palette.icon,
                .font: NSFont.systemFont(ofSize: 11),
            ]
        )
    }

    /// One size for every capsule action, built-in or lxapp-supplied.
    private static let capsuleActionIconSize: CGFloat = 20

    /// Fit an lxapp's own icon into the box the built-in actions occupy.
    ///
    /// Those are SF Symbols created at an explicit 20pt. An lxapp's icon is a
    /// file, and `NSImage(contentsOfFile:)` reports the artwork's own pixel
    /// size, which `NSButton` then draws at — so a 512px source rendered
    /// twenty-five times larger than the symbols beside it. Scale to fit rather
    /// than forcing a square, so a non-square icon is not stretched.
    private static func capsuleActionIcon(contentsOfFile path: String) -> NSImage? {
        guard let image = NSImage(contentsOfFile: path) else { return nil }
        let box = capsuleActionIconSize
        let size = image.size
        guard size.width > 0, size.height > 0 else {
            image.size = NSSize(width: box, height: box)
            return image
        }
        let scale = min(box / size.width, box / size.height)
        image.size = NSSize(width: size.width * scale, height: size.height * scale)
        image.isTemplate = true
        return image
    }

    @objc private func capsuleCleanTapped() {
        dismissCapsuleSheet()
        if isSheet {
            RunnerApp.shared.sheetCapsuleAction("clean_cache_restart", from: self)
        } else {
            RunnerApp.shared.cleanCacheAndRestartCurrentLxApp()
        }
    }

    @objc private func capsuleRestartTapped() {
        dismissCapsuleSheet()
        if isSheet {
            RunnerApp.shared.sheetCapsuleAction("restart", from: self)
        } else {
            RunnerApp.shared.restartCurrentLxApp()
        }
    }

    @objc private func capsuleMoreTapped(_ sender: NSButton) {
        guard let token = sender.identifier?.rawValue else { return }
        dismissCapsuleSheet()
        DispatchQueue.main.async { [appId] in
            _ = onLxappEvent(appId, LxAppUiEventType.CapsuleClick, token)
        }
    }

    @objc private func dismissCapsuleSheet() {
        capsuleSheetOverlay?.removeFromSuperview()
        capsuleSheetOverlay = nil
        capsuleSheetDimmed = nil
        capsuleSheetSurface = nil
        capsuleSheetTitle = nil
        capsuleSheetDot = nil
        capsuleSheetVersion = nil
        capsuleSheetBadge = nil
        capsuleSheetBadgeLabel = nil
        capsuleSheetSeparator = nil
        capsuleSheetActionButtons = []
    }

    @objc private func closeButtonClicked() {
        if isSheet {
            RunnerApp.shared.dismissSheetByUser(self)
            return
        }
        // Match iOS: the close circle exits the lxapp (runner quit stays on the red dot).
        RunnerApp.shared.closeCurrentLxAppFromCapsule()
    }
    
    // MARK: - NSWindowDelegate

    /// A window given the other aspect, by automation or a script, turns the device as a user
    /// would: device frame, bars and page then all relayout; the refit settles the window size.
    public func windowDidResize(_ notification: Notification) {
        guard !isSheet, let window, !window.inLiveResize, refitting == 0 else { return }
        let app = RunnerApp.shared
        let device = app.selectedDeviceSize
        guard device.supportsOrientation, !device.isResizableDesktop else { return }
        let size = window.contentLayoutRect.size
        let wide = size.width > size.height
        guard wide != (app.deviceOrientation == .landscape) else { return }
        refitsImmediately = true
        defer { refitsImmediately = false }
        app.setDeviceOrientation(wide ? .landscape : .portrait)
    }
    
    public func windowWillMove(_ notification: Notification) {
        if NSApp.currentEvent?.type == .leftMouseDragged {
            userDragging = true
        }
    }

    public func windowDidMove(_ notification: Notification) {
        guard userDragging || captureNextPlacement else { return }
        captureNextPlacement = false
        placedOrigin = window?.frame.origin
        // The last move of a drag arrives with the button already released.
        if NSEvent.pressedMouseButtons & 1 == 0 {
            userDragging = false
        }
    }

    /// Our own refit decides the placement; its animation steps must not be
    /// taken for a user or automation move.
    private func placeWindow(at origin: NSPoint) {
        userDragging = false
        captureNextPlacement = false
        placedOrigin = origin
    }

    /// Frame to keep in place. Prefers the user's drag when the live frame has
    /// been put back at the pre-move origin.
    private func anchorFrame(of window: NSWindow) -> NSRect {
        let live = window.frame
        guard let placed = placedOrigin else { return live }
        let drifted = abs(live.origin.x - placed.x) > 0.5 || abs(live.origin.y - placed.y) > 0.5
        guard drifted else { return live }
        return NSRect(origin: placed, size: live.size)
    }

    private func centeredOrigin(for size: NSSize, around frame: NSRect) -> NSPoint {
        NSPoint(x: frame.midX - size.width / 2, y: frame.midY - size.height / 2)
    }

    public func windowWillClose(_ notification: Notification) {
        if isSheet {
            phoneBrowserSurface.dismiss(closeTab: true)
            // `closeSheet` already took the dim away; it may be a newer sheet's by now.
            guard !sheetClosing else { return }
            sheetClosing = true
            stopFollowingOpener()
            sheetOpener?.hideSheetBackdrop(duration: nil)
            RunnerApp.shared.sheetWindowClosed(self)
            return
        }
        RunnerApp.shared.phoneWindowWillClose(self)
        if let window { RunnerWindowPlacement.remember(window) }
        phoneBrowserSurface.dismiss(closeTab: !preserveBrowserTabsOnClose)
        if webTarget != nil {
            RunnerApp.shared.handleWindowClosed(self)
            return
        }
        if let sessionId = RunnerSupport.Runtime.sessionId(for: appId), sessionId > 0 {
            if !suppressRuntimeCloseNotification {
                let _ = onLxappClosed(appId, sessionId)
                RunnerApp.shared.discardSession(appId: appId, sessionId: sessionId)
            }
            if !preserveRuntimeSessionOnClose {
                RunnerSupport.Runtime.removeSessionId(for: appId)
            }
        }
        RunnerApp.shared.handleWindowClosed(self)
    }

    public func windowDidChangeScreen(_ notification: Notification) {
        // Moving to a shorter display needs a smaller scale (a taller one frees it
        // back up). Only re-fit when the scale actually changes — skips the notch
        // backing-scale notifications and avoids feedback from our own resize.
        guard !isSheet else { return }
        let scale = Self.fitScale(for: Self.currentDeviceSize, screen: window?.screen)
        guard abs(scale - appliedScale) > 0.001 else { return }
        refitToCurrentScreen()
    }

    /// Hide while another lxapp's window covers this one; that window opens where this one stands.
    func suspend() {
        guard let window else { return }
        RunnerWindowPlacement.remember(window)
        LingxiaRunnerSPI.GpuPage.hideForAnotherWindow(window)
    }

    /// Stand where the window this one replaces stood. Lxapp windows take turns in
    /// one place, as apps do on a phone; a later refit keeps this spot, not the old drag.
    func takeLastPlacement() {
        guard let window, RunnerWindowPlacement.restore(window) else { return }
        placeWindow(at: window.frame.origin)
    }

    func closeFromRuntime() {
        suppressRuntimeCloseNotification = true
        window?.close()
    }

    /// Swap in a fresh webview for the restarted session while keeping the device
    /// frame on screen (no disappear/reappear), below the phone UI overlay.
    func reloadContentForRestart(path: String) {
        currentPath = path
        viewController?.view.removeFromSuperview()
        viewController = nil

        guard let phoneContent = phoneContentView else { return }
        let vc = SimulatorViewController(appId: appId, path: path, displayScale: appliedScale)
        vc.onTopLayer = { [weak self] modal in self?.applyTopLayer(modal) }
        viewController = vc
        vc.view.translatesAutoresizingMaskIntoConstraints = false
        phoneContent.addSubview(vc.view, positioned: .below, relativeTo: nil)
        NSLayoutConstraint.activate([
            vc.view.topAnchor.constraint(equalTo: phoneContent.topAnchor),
            vc.view.leadingAnchor.constraint(equalTo: phoneContent.leadingAnchor),
            vc.view.trailingAnchor.constraint(equalTo: phoneContent.trailingAnchor),
            vc.view.bottomAnchor.constraint(equalTo: phoneContent.bottomAnchor),
        ])
        vc.presentSurface(in: window)
        // Restart drops back to the entry page, so re-sync the navbar to it —
        // otherwise the previous page's nav state lingers (stale title/buttons).
        updateNavigationBar(with: RunnerSupport.Navigation.state(appId: appId, path: path))
        RunnerFront.show(window)
    }

    func detachForHostSwitch() {
        suppressRuntimeCloseNotification = true
        preserveRuntimeSessionOnClose = true
        preserveBrowserTabsOnClose = true
        window?.close()
    }

    /// Whether the in-app browser overlay is currently presented in this phone.
    var isPresentingBrowser: Bool {
        phoneBrowserSurface.isPresenting
    }

    func presentBrowserTab(id tabId: String, ownerAppId: String, ownerSessionId: UInt64) {
        guard let phoneContentView else { return }
        phoneBrowserSurface.present(
            tabId: tabId,
            ownerAppId: ownerAppId,
            ownerSessionId: ownerSessionId,
            in: phoneContentView,
            window: window,
            dismissible: webTarget == nil,
            topInset: webTarget != nil && Self.currentDeviceSize.usesPhoneChrome
                ? Layout.systemStatusBarHeight
                : 0
        )
        if !headlessWebTarget {
            RunnerFront.show(window)
        }
    }
    
    // MARK: - Navigation
    
    public func navigate(to path: String) {
        navigate(to: path, pageInstanceId: nil, animationType: .none)
    }
    
    /// `pageInstanceId` names the page to present; nil presents the app's
    /// current page.
    public func navigate(to path: String, pageInstanceId: String?, animationType: LxAppAnimation) {
        self.currentPath = path

        DevToolsLogger.shared.log("Navigate → \(path)", level: .nav)
        devToolsPanel?.updateInfo(device: Self.currentDeviceSize, path: path)

        let navState = RunnerSupport.Navigation.state(appId: appId, path: path)
        updateNavigationBar(with: navState)

        viewController?.navigate(
            to: path, pageInstanceId: pageInstanceId, animationType: animationType)
    }
}

/// The simulated navigation bar: its class name places its buttons in host chrome's
/// navigation-bar area for accessibility and automation.
final class SimulatorNavigationBarView: NSView {
    /// In a sheet, a drag on the bar's background moves the sheet.
    var onDrag: ((RunnerSheetDrag) -> Void)?
    private var tracker = RunnerSheetDragTracker()

    // In a sheet, the title and background take the drag; buttons keep their clicks.
    override func hitTest(_ point: NSPoint) -> NSView? {
        let hit = super.hitTest(point)
        guard onDrag != nil, let hit, !(hit is NSButton) else { return hit }
        return self
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        onDrag != nil || super.acceptsFirstMouse(for: event)
    }

    override func mouseDown(with event: NSEvent) {
        guard let onDrag else { return super.mouseDown(with: event) }
        onDrag(tracker.began(event))
    }

    override func mouseDragged(with event: NSEvent) {
        guard let onDrag else { return super.mouseDragged(with: event) }
        onDrag(tracker.changed(event))
    }

    override func mouseUp(with event: NSEvent) {
        guard let onDrag else { return super.mouseUp(with: event) }
        onDrag(tracker.ended(event))
    }
}

// MARK: - Bottom sheet

extension SimulatorWindowController {
    /// The grabber strip's height, in device points.
    static let sheetGrabberHeight: CGFloat = 20

    private func setupSheetMode() {
        guard let window, let contentView = window.contentView else { return }
        window.delegate = self
        contentView.wantsLayer = true
        contentView.layer?.backgroundColor = NSColor.clear.cgColor
        appliedScale = sheetOpener?.appliedScale ?? 1

        // Pinned to the window's top at a fixed height: shrinking the window from the top
        // slides the sheet down past the screen's bottom edge instead of squeezing the page.
        let surface = RunnerSheetSurfaceView()
        surface.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(surface)
        let height = surface.heightAnchor.constraint(equalToConstant: 1)
        NSLayoutConstraint.activate([
            surface.topAnchor.constraint(equalTo: contentView.topAnchor),
            surface.leadingAnchor.constraint(equalTo: contentView.leadingAnchor),
            surface.trailingAnchor.constraint(equalTo: contentView.trailingAnchor),
            height,
        ])
        sheetSurface = surface
        sheetSurfaceHeight = height

        setupPhoneContent(appId: appId, path: currentPath, in: surface)
        applyInitialNavigationConfiguration()
        DevToolsLogger.shared.log("Opened \(appId) → \(currentPath) as a sheet", level: .nav)
    }

    private func createSheetGrabber() -> NSView {
        let grabber = RunnerSheetGrabberView()
        grabber.translatesAutoresizingMaskIntoConstraints = false
        grabber.layer?.backgroundColor = NSColor.clear.cgColor
        grabber.onDrag = { [weak self] drag in self?.handleSheetDrag(drag) }
        return grabber
    }

    // MARK: Opener side

    /// This phone's simulated screen, in screen coordinates.
    func simulatedScreenRect() -> NSRect? {
        guard let view = phoneContentView, let window = view.window else { return nil }
        return window.convertToScreen(view.convert(view.bounds, to: nil))
    }

    func showSheetBackdrop(duration: TimeInterval, onTap: @escaping () -> Void) {
        guard let phoneContent = phoneContentView else { return }
        let backdrop = sheetBackdrop ?? RunnerSheetBackdropView(frame: phoneContent.bounds)
        backdrop.frame = phoneContent.bounds
        backdrop.autoresizingMask = [.width, .height]
        backdrop.onTap = onTap
        let appearing = backdrop.superview == nil
        phoneContent.addSubview(backdrop, positioned: .above, relativeTo: nil)
        sheetBackdrop = backdrop
        guard appearing else { return }
        backdrop.alphaValue = 0
        setSheetBackdropAlpha(1, duration: duration)
    }

    /// The dim follows how much of the sheet is up.
    func setSheetBackdropAlpha(_ alpha: CGFloat, duration: TimeInterval = 0) {
        guard let backdrop = sheetBackdrop else { return }
        guard duration > 0 else {
            backdrop.alphaValue = alpha
            return
        }
        NSAnimationContext.runAnimationGroup { context in
            context.duration = duration
            context.timingFunction = RunnerSheetMetrics.decelerate
            backdrop.animator().alphaValue = alpha
        }
    }

    /// `duration` nil: at once.
    func hideSheetBackdrop(duration: TimeInterval?) {
        guard let backdrop = sheetBackdrop else { return }
        sheetBackdrop = nil
        backdrop.onTap = nil
        guard let duration else {
            backdrop.removeFromSuperview()
            return
        }
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = duration
            backdrop.animator().alphaValue = 0
        }, completionHandler: {
            backdrop.removeFromSuperview()
        })
    }

    // MARK: Sheet side

    private var openerScreen: NSRect? { sheetOpener?.simulatedScreenRect() }

    /// Device points to screen points at this skin's fit.
    private var sheetScale: CGFloat { sheetOpener?.appliedScale ?? appliedScale }

    /// Expanded, the sheet leaves the status bar and a gap above it showing.
    private func sheetExpandedHeight(in screen: NSRect) -> CGFloat {
        max(screen.height - Layout.systemStatusBarHeight - RunnerSheetMetrics.expandedTopGap * sheetScale, 1)
    }

    private func sheetNormalHeight(in screen: NSRect) -> CGFloat {
        let maxHeight = sheetExpandedHeight(in: screen)
        let ratio = sheetOptions?.heightRatio ?? RunnerSheetOptions.defaultHeightRatio
        return min(max((maxHeight * ratio).rounded(), RunnerSheetMetrics.minCompactHeight * sheetScale), maxHeight)
    }

    private func sheetRestingHeight(in screen: NSRect) -> CGFloat {
        sheetExpanded ? sheetExpandedHeight(in: screen) : sheetNormalHeight(in: screen)
    }

    private func sheetFrame(height: CGFloat, in screen: NSRect) -> NSRect {
        NSRect(x: screen.minX, y: screen.minY, width: screen.width, height: max(1, height))
    }

    /// Rise over the opener's screen and dim it.
    func presentSheet() {
        guard let opener = sheetOpener, let openerWindow = opener.window, let window,
              let screen = openerScreen else { return }
        let height = sheetRestingHeight(in: screen)
        sheetSurfaceHeight?.constant = height
        sheetSurface?.bottomRadius = Layout.currentDevice?.screenRadius ?? 0
        window.appearance = openerWindow.appearance
        window.setFrame(sheetFrame(height: 1, in: screen), display: false)
        openerWindow.addChildWindow(window, ordered: .above)
        if !window.isVisible { window.orderFront(nil) }
        opener.showSheetBackdrop(duration: RunnerSheetMetrics.enterDuration) { [weak self] in
            self?.sheetBackdropTapped()
        }
        followOpener(openerWindow)
        animateSheet(to: sheetFrame(height: height, in: screen), duration: RunnerSheetMetrics.enterDuration,
                     timing: RunnerSheetMetrics.decelerate)
    }

    /// The same lxapp opened as a sheet again moves to the new call's options, keeping
    /// its detent where they still allow it.
    func updateSheetOptions(_ options: RunnerSheetOptions) {
        guard isSheet, !sheetClosing else { return }
        sheetDragStartHeight = nil
        sheetOptions = options
        if !options.expandable { sheetExpanded = false }
        settleSheet(velocity: 0)
    }

    /// Slide down and go; the caller has already settled the runtime side.
    func closeSheet(animated: Bool) {
        guard isSheet, !sheetClosing else { return }
        sheetClosing = true
        sheetDragStartHeight = nil
        stopFollowingOpener()
        let velocity = sheetReleaseVelocity
        sheetReleaseVelocity = 0
        guard animated, let window, window.isVisible, let screen = openerScreen else {
            sheetOpener?.hideSheetBackdrop(duration: nil)
            removeSheetWindow()
            return
        }
        let height = max(sheetSurfaceHeight?.constant ?? window.frame.height, 1)
        let duration = RunnerSheetMetrics.exitDuration(
            remaining: window.frame.height, height: height, speed: velocity)
        sheetOpener?.hideSheetBackdrop(duration: duration)
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = duration
            // A flung sheet keeps the pointer's pace; one let go of or closed accelerates out.
            context.timingFunction = velocity > 0 ? CAMediaTimingFunction(name: .linear) : RunnerSheetMetrics.accelerate
            window.animator().setFrame(sheetFrame(height: 1, in: screen), display: true)
        }, completionHandler: {
            // Strong: nothing else holds a closing sheet's controller.
            MainActor.assumeIsolated { self.removeSheetWindow() }
        })
    }

    private func removeSheetWindow() {
        guard let window else { return }
        window.parent?.removeChildWindow(window)
        window.close()
    }

    private func sheetBackdropTapped() {
        guard sheetOptions?.dismissible == true, !sheetClosing else { return }
        RunnerApp.shared.dismissSheetByUser(self)
    }

    private func animateSheet(to frame: NSRect, duration: TimeInterval, timing: CAMediaTimingFunction,
                              completion: (@MainActor @Sendable () -> Void)? = nil) {
        guard let window else { return }
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = duration
            context.timingFunction = timing
            context.allowsImplicitAnimation = true
            window.animator().setFrame(frame, display: true)
        }, completionHandler: {
            MainActor.assumeIsolated { completion?() }
        })
    }

    /// Keep to the opener's screen when it is refitted (device, rotation, display).
    private func followOpener(_ openerWindow: NSWindow) {
        stopFollowingOpener()
        let center = NotificationCenter.default
        sheetOpenerObservers = [NSWindow.didResizeNotification, NSWindow.didMoveNotification].map { name in
            center.addObserver(forName: name, object: openerWindow, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.relayoutSheet() }
            }
        }
    }

    private func stopFollowingOpener() {
        sheetOpenerObservers.forEach(NotificationCenter.default.removeObserver)
        sheetOpenerObservers = []
    }

    private func relayoutSheet() {
        guard isSheet, !sheetClosing, sheetDragStartHeight == nil,
              let window, let screen = openerScreen else { return }
        let scale = sheetOpener?.appliedScale ?? appliedScale
        if abs(scale - appliedScale) > 0.001 {
            appliedScale = scale
            viewController?.setDisplayScale(scale)
            updateStatusBarConstraints()
        }
        sheetSurface?.bottomRadius = Layout.currentDevice?.screenRadius ?? 0
        let height = sheetRestingHeight(in: screen)
        sheetSurfaceHeight?.constant = height
        window.setFrame(sheetFrame(height: height, in: screen), display: true)
        sheetOpener?.setSheetBackdropAlpha(1)
    }

    /// Moves the sheet from where it is to its detent; a release toward it arrives at its speed.
    private func settleSheet(velocity: CGFloat) {
        guard let window, let screen = openerScreen else { return }
        let rest = sheetRestingHeight(in: screen)
        let current = window.frame.height
        let distance = abs(rest - current)
        // Positive velocity is up, which grows the sheet.
        let towardTarget = rest > current ? velocity : -velocity
        let duration = RunnerSheetMetrics.settleDuration(distance: distance, speedTowardTarget: towardTarget)
        // Growing resizes the page once, up front; shrinking keeps it until it rests.
        sheetSurfaceHeight?.constant = max(rest, current)
        sheetOpener?.setSheetBackdropAlpha(1, duration: duration)
        animateSheet(to: sheetFrame(height: rest, in: screen), duration: duration,
                     timing: RunnerSheetMetrics.decelerate) { [weak self] in
            guard let self, !self.sheetClosing, self.sheetDragStartHeight == nil else { return }
            self.sheetSurfaceHeight?.constant = rest
        }
    }

    /// Drag the grabber or the navigation bar: the sheet follows the pointer and settles
    /// on the detent nearest where the release would carry it, as on a phone.
    private func handleSheetDrag(_ drag: RunnerSheetDrag) {
        guard let options = sheetOptions, !sheetClosing, let window, let screen = openerScreen else { return }
        let normal = sheetNormalHeight(in: screen)
        let ceiling = options.expandable ? sheetExpandedHeight(in: screen) : normal
        let band = { (distance: CGFloat) in RunnerSheetMetrics.rubberBand(distance, scale: self.sheetScale) }
        switch drag {
        case .began:
            // Catch a settle in flight where it is on screen.
            let current = window.frame
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0
                window.animator().setFrame(current, display: false)
            }
            sheetDragStartHeight = current.height
        case .changed(let travel):
            guard let start = sheetDragStartHeight else { return }
            var height = start + travel
            if height > ceiling { height = ceiling + band(height - ceiling) }
            if !options.dismissible, height < normal { height = normal - band(normal - height) }
            height = min(max(height, 1), screen.height)
            // Growing past compact resizes the page; shrinking below it only slides it down.
            sheetSurfaceHeight?.constant = max(height, normal)
            window.setFrame(sheetFrame(height: height, in: screen), display: true)
            sheetOpener?.setSheetBackdropAlpha(min(1, max(0, height / normal)))
        case .ended(_, let velocity):
            guard sheetDragStartHeight != nil else { return }
            sheetDragStartHeight = nil
            let projected = window.frame.height + velocity * RunnerSheetMetrics.flingProjection
            var stops: [(height: CGFloat, target: Int)] = [(normal, 0)]
            if options.expandable { stops.append((sheetExpandedHeight(in: screen), 1)) }
            if options.dismissible { stops.append((0, -1)) }
            let target = stops.min { abs($0.height - projected) < abs($1.height - projected) }?.target ?? 0
            if target == -1 {
                sheetReleaseVelocity = max(-velocity, 0)
                RunnerApp.shared.dismissSheetByUser(self)
                sheetReleaseVelocity = 0
                return
            }
            sheetExpanded = target == 1
            settleSheet(velocity: velocity)
        }
    }
}
