#if os(macOS)
import SwiftUI
import Foundation
import CLingXiaRustAPI

/// NSWindow class for LxApp Tab mode
class LxAppWindow: PlacedWindow {
    /// The cluster is what the collapsed rail has to be wide enough to contain,
    /// so it is packed tighter than the system default (7pt inset, 20pt pitch)
    /// rather than aligned to the sidebar's text-icon axis — that alignment cost
    /// 9pt of rail width for a correspondence nobody reads. 14pt buttons at
    /// 5/23/41 end at 55pt, which is what sizes the rail.
    private static let trafficLightLeading: CGFloat = 5
    private static let trafficLightCenterSpacing: CGFloat = 18
    private static let trafficLightButtonWidth: CGFloat = 14
    /// Right edge of the cluster, from the window's leading edge. The rail is
    /// sized from this constant rather than from the live button frames: we set
    /// those frames ourselves, and reading them back races the pass that
    /// applies them — the rail would size itself against AppKit's defaults.
    static let trafficLightClusterWidth: CGFloat =
        trafficLightLeading + 2 * trafficLightCenterSpacing + trafficLightButtonWidth
    nonisolated(unsafe) private var titlebarObserver: Any?
    private var lastTrafficLightContainerHeight: CGFloat?
    var trafficLightsHidden: Bool = false {
        didSet {
            applyTrafficLightVisibility()
        }
    }
    var trafficLightCenterYFromTop: CGFloat = 14 {
        didSet {
            guard abs(oldValue - trafficLightCenterYFromTop) > 0.5 else { return }
            adjustTrafficLightPositions()
        }
    }

    func effectiveTrafficLightCenterYFromTop() -> CGFloat {
        guard let container = standardWindowButton(.closeButton)?.superview,
              let button = standardWindowButton(.closeButton),
              container.frame.height > 0,
              button.frame.height > 0 else {
            return trafficLightCenterYFromTop
        }
        let maxCenterYFromTop = container.frame.height - button.frame.height / 2
        return min(trafficLightCenterYFromTop, maxCenterYFromTop)
    }

    override init(contentRect: NSRect, styleMask style: NSWindow.StyleMask, backing backingStoreType: NSWindow.BackingStoreType, defer flag: Bool) {
        super.init(contentRect: contentRect, styleMask: style, backing: backingStoreType, defer: flag)
        Self.watchReturns
    }

    func setTrafficLightsHidden(_ hidden: Bool) {
        trafficLightsHidden = hidden
    }

    func configureForTabStyle() {
        styleMask.insert(.fullSizeContentView)
        titlebarAppearsTransparent = true
        titleVisibility = .hidden
        isMovableByWindowBackground = false
        backgroundColor = .clear

        if let observer = titlebarObserver {
            NotificationCenter.default.removeObserver(observer)
            titlebarObserver = nil
        }

        if let button = standardWindowButton(.closeButton), let container = button.superview {
            lastTrafficLightContainerHeight = nil
            container.postsFrameChangedNotifications = true
            titlebarObserver = NotificationCenter.default.addObserver(
                forName: NSView.frameDidChangeNotification, object: container, queue: .main
            ) { [weak self] _ in
                Task { @MainActor [weak self] in
                    self?.adjustTrafficLightPositionsIfTitlebarHeightChanged()
                }
            }
        }

        adjustTrafficLightPositions()
        applyTrafficLightVisibility()
        DispatchQueue.main.async { [weak self] in
            self?.adjustTrafficLightPositions()
            self?.applyTrafficLightVisibility()
        }
    }

    private func applyTrafficLightVisibility() {
        for type: NSWindow.ButtonType in [.closeButton, .miniaturizeButton, .zoomButton] {
            standardWindowButton(type)?.isHidden = trafficLightsHidden
        }
    }

    private func adjustTrafficLightPositionsIfTitlebarHeightChanged() {
        guard let container = standardWindowButton(.closeButton)?.superview,
              container.frame.height > 0 else { return }
        let height = container.frame.height
        guard lastTrafficLightContainerHeight == nil
            || abs((lastTrafficLightContainerHeight ?? 0) - height) > 0.5 else {
            return
        }
        adjustTrafficLightPositions()
    }

    /// Re-pack the buttons in the same pass that resizes the window. A live
    /// resize re-lays the titlebar on every tick; reacting to that from a
    /// notification lands a frame late, so the buttons visibly snap back to
    /// AppKit's defaults and out again while the user drags.
    override func setFrame(_ frameRect: NSRect, display flag: Bool) {
        super.setFrame(frameRect, display: flag)
        adjustTrafficLightPositions()
    }

    override func becomeKey() {
        super.becomeKey()
        holdFocus()
        adjustTrafficLightPositions()
    }

    private func adjustTrafficLightPositions() {
        guard !styleMask.contains(.fullScreen) else { return }
        guard let container = standardWindowButton(.closeButton)?.superview,
              container.frame.height > 0 else { return }

        let containerHeight = container.frame.height
        lastTrafficLightContainerHeight = containerHeight
        let targetCenterY = effectiveTrafficLightCenterYFromTop()
        for (index, type) in [
            NSWindow.ButtonType.closeButton,
            .miniaturizeButton,
            .zoomButton,
        ].enumerated() {
            guard let button = standardWindowButton(type), button.frame.height > 0 else { continue }
            let y = max(0, containerHeight - targetCenterY - button.frame.height / 2)
            let x = Self.trafficLightLeading + CGFloat(index) * Self.trafficLightCenterSpacing
            if abs(button.frame.origin.x - x) > 0.5 || abs(button.frame.origin.y - y) > 0.5 {
                button.setFrameOrigin(NSPoint(x: x, y: y))
            }
        }
        // A float over the whole window shows the same ones, and followed a resize before this.
        for case let float as PopupWindow in childWindows ?? [] { float.placeButtons() }
    }

    deinit {
        titlebarObserver.map(NotificationCenter.default.removeObserver)
    }

    /// A simulated device's window (the Runner) keeps its size on a screen too small for it:
    /// its top stays where AppKit allows and the rest runs off the screen.
    var keepsSizeOffScreen = false

    override func constrainFrameRect(_ frameRect: NSRect, to screen: NSScreen?) -> NSRect {
        let allowed = super.constrainFrameRect(frameRect, to: screen)
        guard keepsSizeOffScreen else { return allowed }
        return NSRect(
            x: allowed.minX, y: allowed.maxY - frameRect.height,
            width: frameRect.width, height: frameRect.height)
    }

    // MARK: - Under a cover

    /// The cover over this window, a page the user has to get past: nothing of this window, nor
    /// of the floats it had, is reached under it. What opens after it lies over it.
    private weak var cover: PopupWindow?
    /// The window that had the keyboard as the cover came, which gets it back.
    private weak var keyBeforeCover: NSWindow?

    override func addChildWindow(_ childWin: NSWindow, ordered place: NSWindow.OrderingMode) {
        shows(childWin)
        super.addChildWindow(childWin, ordered: place)
        reachChanged()
    }

    override func removeChildWindow(_ childWin: NSWindow) {
        super.removeChildWindow(childWin)
        reachChanged()
    }

    /// A float came, went, or lies over another part of this window.
    func reachChanged() {
        findCover()
        if isKeyWindow { holdFocus() }
        returnFocus()
    }

    /// Brings `floats`, the lowest first, back in that order, each with what lies over it.
    func stack(_ floats: [NSWindow]) {
        let shown = childWindows ?? []
        let wanted = floats.filter(shown.contains)
        guard shown.filter(wanted.contains) != wanted else { return }
        // Past this class: no float comes or goes, so the keyboard stays where it is.
        for float in wanted {
            super.removeChildWindow(float)
            super.addChildWindow(float, ordered: .above)
            float.orderFront(nil)
        }
        reachChanged()
    }

    private func findCover() {
        let before = cover
        cover = childWindows?.lazy.compactMap { $0 as? PopupWindow }
            .last { $0.coversHost && $0 !== undrawnCover }
        if before == nil, cover != nil {
            keyBeforeCover = NSApplication.shared.keyWindow
        } else if before != nil, cover == nil, let last = keyBeforeCover, last.isVisible {
            // AppKit would take this window, also with a dialog over it.
            let key = NSApplication.shared.keyWindow
            if key == nil || key === before { last.makeKey() }
        } else if let cover, let before, before !== cover, before.parent == nil {
            let key = NSApplication.shared.keyWindow
            if key == nil || key === before { cover.makeKey() }
        }
    }

    /// Whether `window`, this one or a float of it, lies under the cover or is out of sight.
    fileprivate func hides(_ window: NSWindow) -> Bool {
        if unseen.contains(where: { $0.window === window }) { return true }
        guard let cover, window !== cover else { return false }
        let floats = childWindows ?? []
        guard let own = floats.firstIndex(of: window), let above = floats.firstIndex(of: cover) else {
            return window === self
        }
        return own < above
    }

    override var canBecomeKey: Bool { !isOutOfReach }
    override var canBecomeMain: Bool { !isOutOfReach }

    /// Whatever brings this window forward leaves the keyboard with the cover, or with what
    /// lies over it.
    override func makeKey() {
        guard cover != nil else { return super.makeKey() }
        let front = front
        if !front.isKeyWindow { front.makeKey() }
    }

    /// The topmost float that takes the keyboard, else the cover, else this window.
    fileprivate var front: NSWindow {
        var top: NSWindow = cover ?? self
        var floats = childWindows
        while let over = floats?.last(where: {
            ($0 is PopupWindow || $0 is GpuOverlayWindow || $0 is UpdateCardPanel)
                && $0.isVisible && $0.canBecomeKey
        }) {
            top = over
            floats = over.childWindows
        }
        return top
    }

    override func makeKeyAndOrderFront(_ sender: Any?) {
        guard cover == nil else {
            orderFront(sender)
            makeKey()
            return
        }
        comesUp { super.makeKeyAndOrderFront(sender) }
    }

    override func orderFront(_ sender: Any?) { comesUp { super.orderFront(sender) } }

    override func orderBack(_ sender: Any?) { comesUp { super.orderBack(sender) } }

    // MARK: - Put away

    private var hasBeenUp = false

    /// In the Dock, closed, or hidden with the app: what the app opens over it waits for its return.
    var isPutAway: Bool {
        isMiniaturized || NSApplication.shared.isHidden || hasBeenUp && !isVisible
    }

    private func comesUp(_ order: () -> Void) {
        let returns = isPutAway
        order()
        hasBeenUp = true
        if returns { bringsFloatsBack() }
    }

    private func bringsFloatsBack() {
        if !isPutAway { LxAppSurface.hostCameBack(self) }
    }

    override func accessibilityChildren() -> [Any]? {
        isOutOfReach ? [] : super.accessibilityChildren()
    }

    // MARK: - Under a modal float

    /// Had the keyboard in a part of this window that a modal float keeps from the user.
    private weak var heldFocus: NSView?

    /// Whether `view` lies under the ground of a modal float.
    func holds(_ view: NSView) -> Bool {
        childWindows?.contains { float in
            guard let float = float as? PopupWindow, float.isModal, let region = float.region else { return false }
            return view.isDescendant(of: region)
        } ?? false
    }

    override func makeFirstResponder(_ responder: NSResponder?) -> Bool {
        if let view = responder as? NSView, holds(view) {
            heldFocus = view
            return false
        }
        return super.makeFirstResponder(responder)
    }

    /// Only once the keyboard comes here: until then the page keeps its caret for the return.
    private func holdFocus() {
        guard let view = firstResponder as? NSView, holds(view) else { return }
        heldFocus = (view as? NSText)?.delegate as? NSView ?? view
        _ = super.makeFirstResponder(nil)
    }

    private func returnFocus() {
        guard let view = heldFocus, !holds(view), !view.isHiddenOrHasHiddenAncestor else { return }
        heldFocus = nil
        if view.window === self, firstResponder === self { _ = super.makeFirstResponder(view) }
    }

    // MARK: - Coming back

    /// Once for the app: a window back from the Dock, the app back in front, another Space.
    private static let watchReturns: Void = {
        for (center, name) in [
            (NotificationCenter.default, NSWindow.didDeminiaturizeNotification),
            (NotificationCenter.default, NSApplication.didBecomeActiveNotification),
            (NSWorkspace.shared.notificationCenter, NSWorkspace.activeSpaceDidChangeNotification),
        ] { center.addObserver(LxAppWindow.self, selector: #selector(cameBack), name: name, object: nil) }
        for name in [NSWindow.didDeminiaturizeNotification, NSApplication.didUnhideNotification] {
            NotificationCenter.default.addObserver(
                LxAppWindow.self, selector: #selector(isSeenAgain), name: name, object: nil)
        }
    }()

    @objc private static func isSeenAgain(_ note: Notification) {
        let back = (note.object as? NSWindow).map { [$0] } ?? NSApplication.shared.windows
        for case let host as LxAppWindow in back { host.bringsFloatsBack() }
    }

    /// AppKit has its choice first. It offers the keyboard to the window that came back and,
    /// refused under a cover, to no other one.
    @objc private static func cameBack(_ note: Notification) {
        let back = note.object as? LxAppWindow
        DispatchQueue.main.async {
            let app = NSApplication.shared
            guard app.modalWindow == nil else { return }
            keyboardTaker(
                active: app.isActive, key: app.keyWindow, back: back, ordered: app.orderedWindows
            )?.makeKey()
        }
    }

    /// The window that gets the keyboard AppKit gave to none, or left with another window than the
    /// one `back` from the Dock. `ordered` is front to back.
    static func keyboardTaker(
        active: Bool, key: NSWindow?, back: LxAppWindow?, ordered: [NSWindow]
    ) -> NSWindow? {
        guard active, key == nil || back?.isOutOfReach == true else { return nil }
        let hosts = [back].compactMap { $0 } + ordered.compactMap { $0 as? LxAppWindow }
        let front = hosts.first { $0.isVisible && $0.isOnActiveSpace }?.front
        return front !== key && front?.canBecomeKey == true ? front : nil
    }

    // MARK: - Out of sight

    private var launchDecided = false

    func waitForLaunch(home: Bool, cover: @autoclosure () -> Bool, timeout: TimeInterval = 6) {
        guard !launchDecided else { return }
        launchDecided = true
        guard !LingXiaSplashOverlay.homeReadySeen, cover() || home else { return }
        keepOutOfSight()
        DispatchQueue.main.asyncAfter(deadline: .now() + timeout) { [weak self] in
            self?.comeIntoSight(coverDrawn: false)
        }
    }

    /// This window and those over it while they wait for content, as each was before. They are on
    /// screen all the while, so that their pages draw.
    private var unseen: [(window: NSWindow, alpha: CGFloat, ignoredMouse: Bool)] = []
    /// The cover the wait ended without.
    private weak var undrawnCover: PopupWindow?

    func keepOutOfSight() {
        keepOutOfSight(self)
        childWindows?.forEach(keepOutOfSight)
    }

    /// `window` comes up over this one, or over a float of it.
    func shows(_ window: NSWindow) {
        if unseen.contains(where: { $0.window === self }) { keepOutOfSight(window) }
    }

    private func keepOutOfSight(_ window: NSWindow) {
        guard !unseen.contains(where: { $0.window === window }) else { return }
        unseen.append((window, window.alphaValue, window.ignoresMouseEvents))
        window.alphaValue = 0
        // A transparent window still takes presses. A dialog's window sets this by itself.
        if !(window is GpuOverlayWindow) { window.ignoresMouseEvents = true }
    }

    /// Shows them, the topmost first, so that nothing is seen before what covers it. A cover that
    /// has not drawn stays out of sight, and in nobody's way, until it has. Nobody waits for a
    /// float the user may dismiss.
    func comeIntoSight(coverDrawn: Bool) {
        launchDecided = true
        guard !unseen.isEmpty else { return }
        undrawnCover = coverDrawn ? nil : childWindows?.lazy.compactMap { $0 as? PopupWindow }
            .last { $0.isCover && $0.dismiss == nil }
        for (window, alpha, ignoredMouse) in unseen.reversed() where window !== undrawnCover {
            window.alphaValue = alpha
            if !(window is GpuOverlayWindow) { window.ignoresMouseEvents = ignoredMouse }
        }
        unseen.removeAll { $0.window !== undrawnCover }
        findCover()
        if NSApp.isActive && isVisible && !isMiniaturized { front.makeKey() }
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let modifiers = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        let isDevtoolsShortcut = modifiers == [.command, .option]
            && (event.keyCode == 34 || event.charactersIgnoringModifiers?.lowercased() == "i")
        if isDevtoolsShortcut {
            if let controller = windowController as? LxAppShell,
               controller.toggleActiveDevTools() {
                return true
            }
        }

        // Match the typed character so layouts that move the backslash key still work.
        if modifiers == [.command], event.charactersIgnoringModifiers == "\\",
           let controller = windowController as? LxAppShell,
           controller.toggleSidebarFromKeyboard() {
            return true
        }

        // Cmd+Option+\ collapses the lxapp aside or brings it back.
        if modifiers == [.command, .option], event.charactersIgnoringModifiers == "\\" || event.keyCode == 42,
           let controller = windowController as? LxAppShell,
           controller.toggleLxappAsideFromKeyboard() {
            return true
        }

        return super.performKeyEquivalent(with: event)
    }

    /// Backspace that no view consumed is Back for the main. It arrives here
    /// from native chrome (the sidebar, a toolbar): a page WebView gets the
    /// key first, and its view controller takes an unhandled one before the
    /// chain reaches the window (see `macOSLxAppViewController.keyDown`), so
    /// typing into a web text field never reaches this. The window toolbar
    /// state belongs to the main.
    override func keyDown(with event: NSEvent) {
        if event.isEscape, closeFrontFloat(event) { return }
        if event.keyCode == 51,
           event.modifierFlags.intersection([.shift, .control, .option, .command]).isEmpty,
           !(firstResponder is NSText),
           (windowController as? LxAppShell)?.contentPanelView.map(holds) != true,
           asideLxAppController(containing: firstResponder) == nil,
           Self.navigateMainBackFromKeyboard() {
            return
        }
        super.keyDown(with: event)
    }

    override func cancelOperation(_ sender: Any?) {
        if !closeFrontFloat() { super.cancelOperation(sender) }
    }

    /// Keyboard Back for the main page: pops its stack when its page offers
    /// Back. Returns whether it navigated.
    static func navigateMainBackFromKeyboard() -> Bool {
        guard let state = NavigationBarStateManager.shared.currentState, state.show_back_button,
              let appId = LxAppTabManager.shared.activeTab?.appId else { return false }
        _ = onLxappEvent(appId, LxAppEvent.navigationClick, LxAppEvent.navigationActionBack)
        return true
    }

    /// The aside lxapp controller whose view holds `responder`, found through
    /// the responder chain (a view controller follows its view in it).
    private func asideLxAppController(containing responder: NSResponder?) -> macOSLxAppViewController? {
        var current = responder
        while let next = current {
            if let controller = next as? macOSLxAppViewController {
                return controller.hostsAside ? controller : nil
            }
            current = next.nextResponder
        }
        return nil
    }
}

extension NSView {
    /// VoiceOver gets no further than here.
    var isHeldByModalFloat: Bool { (window as? LxAppWindow)?.holds(self) == true }
}

extension NSWindow {
    /// Under a cover, or waiting out of sight for one: neither keyboard nor VoiceOver gets here.
    var isOutOfReach: Bool {
        if let host = self as? LxAppWindow { return host.hides(host) }
        guard let parent else { return false }
        return (parent as? LxAppWindow)?.hides(self) ?? parent.isOutOfReach
    }

    /// Escape that nothing in this window took closes the float in front, when a press beside it
    /// would or native code owns the document in it. A key held down closes one float, not the
    /// next as well.
    @discardableResult
    func closeFrontFloat(_ event: NSEvent? = NSApplication.shared.currentEvent) -> Bool {
        if let event, event.type == .keyDown, event.isARepeat { return false }
        let front = (self as? LxAppWindow)?.front ?? self
        guard let float = front as? PopupWindow, let close = float.dismiss ?? float.closeDocument
        else { return false }
        close()
        return true
    }
}

extension NSEvent {
    /// Escape by itself.
    var isEscape: Bool {
        keyCode == 53 && modifierFlags.isDisjoint(with: [.shift, .control, .option, .command])
    }
}

#endif
