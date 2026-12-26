#if os(macOS)
import AppKit
import CLingXiaRustAPI
import os.log

private let lxWorkspaceTerminalOSLog = OSLog(subsystem: "LingXia", category: "TerminalWorkspace")

private func lxWorkspaceStdoutLog(_ message: String) {
    if ProcessInfo.processInfo.environment["LX_TERMINAL_DEBUG_LOGS"] == "1" {
        os_log("%{public}@", log: lxWorkspaceTerminalOSLog, type: .info, message)
    }
    guard ProcessInfo.processInfo.environment["LX_TERMINAL_STDOUT_LOGS"] == "1" else {
        return
    }
    let line = "[LingXia][Workspace] \(message)\n"
    FileHandle.standardOutput.write(Data(line.utf8))
    NSLog("%@", line.trimmingCharacters(in: .newlines))
}

private func lxWorkspaceFormatRect(_ rect: NSRect) -> String {
    String(
        format: "%.0f,%.0f %.0fx%.0f",
        rect.minX,
        rect.minY,
        rect.width,
        rect.height
    )
}

/// A content container that spins on its own paper until content is attached.
///
/// The spinner is one-shot: the first attached content retires it for good, so a
/// later detach (the lxapp restart that applies an update) can never re-expose a
/// stale "loading" circle over the page area, and nothing keeps animating
/// invisibly behind the content.
@MainActor
final class LoadingContentView: NSView {
    private let spinner = NSProgressIndicator()

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        spinner.style = .spinning
        spinner.controlSize = .small
        spinner.isDisplayedWhenStopped = false
        spinner.translatesAutoresizingMaskIntoConstraints = false
        addSubview(spinner)
        NSLayoutConstraint.activate([
            spinner.centerXAnchor.constraint(equalTo: centerXAnchor),
            spinner.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
        spinner.startAnimation(nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    /// Attached content, excluding the container's own spinner — callers that
    /// move content between containers must not carry the spinner along.
    var contentSubviews: [NSView] { subviews.filter { $0 !== spinner } }

    override func accessibilityChildren() -> [Any]? {
        isHeldByModalFloat ? [] : super.accessibilityChildren()
    }

    override func didAddSubview(_ subview: NSView) {
        super.didAddSubview(subview)
        guard subview !== spinner, !spinner.isHidden else { return }
        spinner.stopAnimation(nil)
        spinner.isHidden = true
    }

    override func willRemoveSubview(_ subview: NSView) {
        super.willRemoveSubview(subview)
        // Callers that clear the container wholesale must not leave the spinner
        // animating off-tree.
        if subview === spinner { spinner.stopAnimation(nil) }
    }
}

enum PanelPosition: String {
    case left
    case right
    case top
    case bottom
}

struct PanelConfig {
    let id: String
    let position: PanelPosition
    let defaultSize: CGFloat

    init(id: String, position: PanelPosition, defaultSize: CGFloat = 320) {
        self.id = id
        self.position = position
        self.defaultSize = defaultSize
    }
}

// MARK: - PanelResizeHandle

/// Draggable edge handle placed as a sibling of the panel card in contentView.
/// Positioned in the gap between the WebView card and the panel card.
@MainActor
private class PanelResizeHandle: NSView {
    private let position: PanelPosition
    var onDrag: ((CGFloat) -> Void)?
    var onDragEnd: ((CGFloat) -> Void)?
    var currentSizeProvider: (() -> CGFloat)?

    private var initialPoint: CGPoint = .zero
    private var initialSize: CGFloat = 0

    init(position: PanelPosition) {
        self.position = position
        super.init(frame: .zero)
    }

    required init?(coder: NSCoder) { fatalError() }

    override var mouseDownCanMoveWindow: Bool { false }

    override func resetCursorRects() {
        addCursorRect(bounds, cursor: (position == .bottom || position == .top) ? .resizeUpDown : .resizeLeftRight)
    }

    override func mouseDown(with event: NSEvent) {
        initialPoint = event.locationInWindow
        initialSize = currentSizeProvider?() ?? 0
    }

    override func mouseDragged(with event: NSEvent) {
        onDrag?(newSize(for: event))
    }

    override func mouseUp(with event: NSEvent) {
        onDragEnd?(newSize(for: event))
    }

    private func newSize(for event: NSEvent) -> CGFloat {
        let loc = event.locationInWindow
        let delta: CGFloat
        switch position {
        case .right:  delta = initialPoint.x - loc.x   // drag left  → expand
        case .left:   delta = loc.x - initialPoint.x   // drag right → expand
        case .bottom: delta = loc.y - initialPoint.y   // drag up    → expand
        case .top:    delta = initialPoint.y - loc.y   // drag down  → expand
        }
        return initialSize + delta
    }
}

// MARK: - PanelSlot

/// One panel card — a floating sibling of the WebView card in the window background.
@MainActor
private class PanelSlot {
    let config: PanelConfig

    /// Shadow-casting wrapper (masksToBounds = false).
    let shadowWrapper: NSView
    /// Visual surface: NSVisualEffectView for blur + automatic dark/light handling.
    let blurView: NSVisualEffectView
    /// Content container where the panel's WebView is attached.
    let containerView: LoadingContentView
    /// Drag handle placed as a sibling of shadowWrapper in overlayParent.
    let resizeHandle: PanelResizeHandle
    /// Width (left/right panels) or height (bottom panel) constraint — updated on resize drag.
    var sizeConstraint: NSLayoutConstraint?
    /// Side panels: the anchor to the window edge (right: trailing, left:
    /// leading). Its constant shifts inward when siblings share the edge so
    /// panels sit side by side.
    var edgeConstraint: NSLayoutConstraint?
    /// Side panels: the docked top/bottom anchors, deactivated while
    /// fullscreen so the panel can cover the content pane exactly.
    var sideDockConstraints: [NSLayoutConstraint] = []
    /// Side panels: covers the content pane (flush against the sidebar, its
    /// vertical extent, out to the window edge) while fullscreen.
    var sideFullscreenConstraints: [NSLayoutConstraint] = []

    /// Aside-slot header tab strip. Mounted above `containerView`;
    /// zero-height only while the slot is empty.
    let slotTabStrip = AsideSlotTabStripView()
    private var slotStripHeight: NSLayoutConstraint?

    var isVisible: Bool = false
    var currentSize: CGFloat
    var isFullscreen: Bool = false
    /// A maximized aside covers the main but keeps reserving its docked room,
    /// so the main card (and every page webview in it) keeps its real frame
    /// underneath and restoring it relays out nothing in the main.
    var keepsDockRoom: Bool = false

    /// Whether the panel pushes the main card in (and takes room in its
    /// edge's chain): docked, or maximized over a main that keeps its frame.
    var occupiesDockRoom: Bool { !isFullscreen || keepsDockRoom }

    init(config: PanelConfig, cornerRadius: CGFloat) {
        self.config = config
        self.currentSize = config.defaultSize

        shadowWrapper = NSView()
        shadowWrapper.wantsLayer = true
        shadowWrapper.layer?.masksToBounds = false

        blurView = NSVisualEffectView()
        blurView.material = .contentBackground
        blurView.blendingMode = .behindWindow
        blurView.state = .active
        blurView.wantsLayer = true
        blurView.layer?.cornerRadius = cornerRadius
        blurView.layer?.masksToBounds = true
        blurView.translatesAutoresizingMaskIntoConstraints = false

        // Loading feedback for a cold first open: the panel docks on click,
        // and the container's spinner owns the paper until the content lands.
        containerView = LoadingContentView(frame: .zero)
        containerView.wantsLayer = true
        containerView.layer?.backgroundColor = NSColor.controlBackgroundColor.cgColor
        containerView.translatesAutoresizingMaskIntoConstraints = false

        resizeHandle = PanelResizeHandle(position: config.position)
        resizeHandle.translatesAutoresizingMaskIntoConstraints = false

        shadowWrapper.addSubview(blurView)
        slotTabStrip.translatesAutoresizingMaskIntoConstraints = false
        blurView.addSubview(slotTabStrip)
        blurView.addSubview(containerView)

        let stripHeight = slotTabStrip.heightAnchor.constraint(equalToConstant: 0)
        slotStripHeight = stripHeight
        NSLayoutConstraint.activate([
            blurView.topAnchor.constraint(equalTo: shadowWrapper.topAnchor),
            blurView.leadingAnchor.constraint(equalTo: shadowWrapper.leadingAnchor),
            blurView.trailingAnchor.constraint(equalTo: shadowWrapper.trailingAnchor),
            blurView.bottomAnchor.constraint(equalTo: shadowWrapper.bottomAnchor),
            slotTabStrip.topAnchor.constraint(equalTo: blurView.topAnchor),
            slotTabStrip.leadingAnchor.constraint(equalTo: blurView.leadingAnchor),
            slotTabStrip.trailingAnchor.constraint(equalTo: blurView.trailingAnchor),
            stripHeight,
            containerView.topAnchor.constraint(equalTo: slotTabStrip.bottomAnchor),
            containerView.leadingAnchor.constraint(equalTo: blurView.leadingAnchor),
            containerView.trailingAnchor.constraint(equalTo: blurView.trailingAnchor),
            containerView.bottomAnchor.constraint(equalTo: blurView.bottomAnchor),
        ])
    }

    /// Show the slot strip whenever the slot has content. A single child
    /// shows as a panel header rather than a lone chip (the strip is the
    /// slot's management surface: close, menu and drag-out live here, and
    /// the region doesn't reflow when a sibling arrives).
    func setSlotTabs(_ tabs: [AsideSlotTab], activeId: String?) {
        slotTabStrip.update(tabs: tabs, activeId: activeId)
        let wantsStrip = !tabs.isEmpty
        slotTabStrip.isHidden = !wantsStrip
        slotStripHeight?.constant = wantsStrip ? AsideSlotTabStripView.stripHeight : 0
    }

    func applyShadow(for position: PanelPosition) {
        shadowWrapper.layer?.shadowColor = NSColor.black.cgColor
        shadowWrapper.layer?.shadowOpacity = 0.15
        shadowWrapper.layer?.shadowRadius = 8
        switch position {
        case .right:  shadowWrapper.layer?.shadowOffset = CGSize(width: -3, height: 0)
        case .left:   shadowWrapper.layer?.shadowOffset = CGSize(width:  3, height: 0)
        case .bottom: shadowWrapper.layer?.shadowOffset = CGSize(width:  0, height: 3)
        case .top:    shadowWrapper.layer?.shadowOffset = CGSize(width:  0, height: -3)
        }
    }

    func setFullscreenAppearance(_ fullscreen: Bool) {
        shadowWrapper.layer?.shadowOpacity = fullscreen ? 0 : 0.15
    }
}

/// A collapsed aside slot that still holds content.
struct CollapsedAsideHandle {
    let kind: String
    let position: PanelPosition
    let title: String
    /// An lxapp whose window graph owns the slot, for the restore call.
    let graphAppId: String
    /// The slot's children; the tongue shows it from two.
    var count: Int = 1
}

/// The tongue a collapsed aside leaves at its edge: a slim shape flush with
/// the window edge, its top and bottom sloped, so it reads as a pull-out tab
/// of the edge itself — larger than a hairline, lighter than a card. No
/// icon: at this width nothing is legible, and the tooltip names the
/// content. It is a muted wash over whatever the host tints the base, one
/// step darker on hover and again on press, and the hover eases it 2pt out
/// toward the main — the drawer's "pull here". The hit area is larger than
/// the drawn shape. Clicking it brings the region back with everything in
/// it.
@MainActor
final class CollapsedAsideHandleView: NSView {
    /// Hit area; the tongue is drawn `tongueWidth` wide at the outer edge.
    static let width: CGFloat = 16
    static let height: CGFloat = 72
    /// Wider while it carries a count, so the digits fit inside the shape.
    static let countedWidth: CGFloat = 20
    private static let tongueWidth: CGFloat = 12
    private static let countedTongueWidth: CGFloat = 16
    private static let tongueHeight: CGFloat = 56
    private static let slope: CGFloat = 8
    private static let hoverReach: CGFloat = 2

    var handle: CollapsedAsideHandle {
        didSet {
            applyLabel()
            widthConstraint?.constant = Self.hitWidth(for: handle)
            needsDisplay = true
        }
    }
    var widthConstraint: NSLayoutConstraint?

    static func hitWidth(for handle: CollapsedAsideHandle) -> CGFloat {
        handle.count > 1 ? countedWidth : width
    }
    var onRestore: ((CollapsedAsideHandle) -> Void)?
    private var hovering = false { didSet { animateReach() } }
    private var pressing = false { didSet { needsDisplay = true } }
    /// Animated 0...1: how far the tongue has eased out toward the main.
    @objc private dynamic var reach: CGFloat = 0 { didSet { needsDisplay = true } }

    init(handle: CollapsedAsideHandle) {
        self.handle = handle
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        addTrackingArea(NSTrackingArea(
            rect: .zero,
            options: [.mouseEnteredAndExited, .activeInActiveApp, .inVisibleRect],
            owner: self
        ))
        setAccessibilityElement(true)
        setAccessibilityRole(.button)
        applyLabel()
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    override class func defaultAnimation(forKey key: NSAnimatablePropertyKey) -> Any? {
        key == "reach" ? CABasicAnimation() : super.defaultAnimation(forKey: key)
    }

    private func applyLabel() {
        let label = L10n.string("lx_aside_show_content", handle.title)
        toolTip = label
        setAccessibilityLabel(label)
    }

    private func animateReach() {
        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0.12
            context.timingFunction = CAMediaTimingFunction(name: .easeOut)
            animator().reach = hovering ? 1 : 0
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        let counted = handle.count > 1
        let width = (counted ? Self.countedTongueWidth : Self.tongueWidth) + Self.hoverReach * reach
        let slope = min(Self.slope, Self.tongueHeight / 2)
        let top = (bounds.height - Self.tongueHeight) / 2
        let bottom = top + Self.tongueHeight
        let path = NSBezierPath()
        if handle.position == .left {
            // Outer side is the leading edge; the slopes shorten the inner side.
            let outer = bounds.minX
            let inner = outer + width
            path.move(to: NSPoint(x: outer, y: top))
            path.line(to: NSPoint(x: inner, y: top + slope))
            path.line(to: NSPoint(x: inner, y: bottom - slope))
            path.line(to: NSPoint(x: outer, y: bottom))
        } else {
            let outer = bounds.maxX
            let inner = outer - width
            path.move(to: NSPoint(x: outer, y: top))
            path.line(to: NSPoint(x: inner, y: top + slope))
            path.line(to: NSPoint(x: inner, y: bottom - slope))
            path.line(to: NSPoint(x: outer, y: bottom))
        }
        path.close()
        let alpha: CGFloat = pressing ? 0.5 : (hovering ? 0.38 : 0.22)
        LxAppHostTheme.mutedForeground.withAlphaComponent(alpha).setFill()
        path.fill()
        guard counted else { return }
        let label = handle.count > 9 ? "9+" : String(handle.count)
        let text = NSAttributedString(string: label, attributes: [
            .font: NSFont.systemFont(ofSize: 10, weight: .semibold),
            .foregroundColor: LxAppHostTheme.mutedForeground,
        ])
        let size = text.size()
        let centerX = handle.position == .left ? bounds.minX + width / 2 : bounds.maxX - width / 2
        text.draw(at: NSPoint(x: centerX - size.width / 2, y: bounds.midY - size.height / 2))
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        needsDisplay = true
    }

    override func mouseEntered(with event: NSEvent) { hovering = true }
    override func mouseExited(with event: NSEvent) { hovering = false }
    override func mouseDown(with event: NSEvent) {
        pressing = true
        // Fire on release inside, like a button; a drag-off cancels.
        guard let window else { return }
        var inside = true
        while let next = window.nextEvent(matching: [.leftMouseDragged, .leftMouseUp]) {
            let point = convert(next.locationInWindow, from: nil)
            inside = bounds.contains(point)
            if next.type == .leftMouseUp { break }
        }
        pressing = false
        if inside { onRestore?(handle) }
    }
    override func accessibilityPerformPress() -> Bool {
        onRestore?(handle)
        return true
    }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .pointingHand) }
}

// MARK: - WorkspaceManager

/// Manages the content area (WebView card interior) and floating panel cards.
///
/// ## Layout model
///
/// ```
/// contentView (window background)
///   ├── base            — dark/light fill
///   ├── sidebar         — icon strip
///   ├── shadowWrapper   — WebView card (shrinks when panels open)
///   │     └── right     — corner-radius clip, contains rootView
///   ├── panel cards     — sibling cards at same depth as WebView card  ← this file
///   ├── panel handles   — sibling resize handles, one per panel, in the gap
///   └── sidebarRevealButton
/// ```
///
/// When a panel opens the WebView card shrinks to make room; both the panel slide-in
/// and the card resize animate together. Neither card ever overlaps the other.
///
/// ## Panel position constraints in contentView
///
/// | Position | Card anchored to           |
/// |----------|----------------------------|
/// | right    | contentView trailing edge  |
/// | left     | sidebar trailing edge      |
/// | bottom   | contentView bottom edge    |
///
/// ## Multi-panel
/// One active panel per position (mutual exclusion). Opening a second panel at the same
/// position closes the first with a simultaneous animation.
@MainActor
class WorkspaceManager: NSObject {

    private static let log = OSLog(subsystem: "LingXia", category: "Workspace")
    private static let animationDuration: TimeInterval = 0.22
    private static let cornerRadius: CGFloat = 10
    /// Spec §3.3 minimums: 240 for a left/right aside (the core admits a
    /// docked slot only when 240 fits), 180 for a top/bottom one.
    private static let sidePanelMinSize: CGFloat = 240
    private static let edgePanelMinSize: CGFloat = 180
    private static func panelMinSize(for position: PanelPosition) -> CGFloat {
        switch position {
        case .left, .right: return sidePanelMinSize
        case .top, .bottom: return edgePanelMinSize
        }
    }
    /// Fallback cap used only before the window geometry is known; once laid
    /// out, a panel may grow until the main region hits its minimum.
    private static let panelFallbackMaxSize: CGFloat = 700
    private static let handleSize: CGFloat = 5
    private static let minMainRegionWidth: CGFloat = 320
    private static let minMainRegionHeight: CGFloat = 240

    /// Main content view; active ViewController's view is placed here.
    /// Cold-boot feedback for the main card: it spins on the paper until the
    /// first content view attaches, then retires the spinner for good.
    let contentContainer = LoadingContentView(frame: .zero)

    /// Toolbar + contentContainer wrapper; placed inside the WebView card by WindowController.
    let workspaceView = NSView()

    var rootView: NSView { workspaceView }

    private weak var overlayParent: NSView?
    private weak var sidebarRef: NSView?
    private var collapsedHandleViews: [String: CollapsedAsideHandleView] = [:]
    private var padding: CGFloat = 6

    /// Called inside an animation block whenever panel state changes.
    /// WindowController updates its WebView card edge constraints in this callback.
    /// Parameters: (trailingInset, bottomInset, topInset, leadingInset)
    var onCardEdgesChanged: ((_ trailing: CGFloat, _ bottom: CGFloat, _ top: CGFloat, _ leading: CGFloat) -> Void)?

    private var panels: [String: PanelSlot] = [:]
    /// At most one active panel per position.
    /// Visible panels per edge, ordered outermost → innermost. Side edges
    /// (left/right) support several panels side by side; the frame-driven
    /// bottom/top edges keep a single visible panel.
    private var visibleOrder: [PanelPosition: [String]] = [:]
    /// The main content card's toolbar, used only to place the lxapp content
    /// below native navigation chrome inside the main card.
    private weak var toolbarRef: NSView?

    override init() {
        super.init()
        workspaceView.wantsLayer = true
        contentContainer.wantsLayer = true
        contentContainer.translatesAutoresizingMaskIntoConstraints = false
        workspaceView.addSubview(contentContainer)
    }

    /// Must be called once by WindowController after the sidebar is placed.
    func configure(
        overlayParent: NSView,
        sidebar: NSView,
        padding: CGFloat,
        onCardEdgesChanged: @escaping (_ trailing: CGFloat, _ bottom: CGFloat, _ top: CGFloat, _ leading: CGFloat) -> Void
    ) {
        self.overlayParent = overlayParent
        self.sidebarRef = sidebar
        self.padding = padding
        self.onCardEdgesChanged = onCardEdgesChanged
        lxWorkspaceStdoutLog(
            "configure parentBounds=\(lxWorkspaceFormatRect(overlayParent.bounds)) sidebarFrame=\(lxWorkspaceFormatRect(sidebar.frame)) padding=\(String(format: "%.1f", padding))"
        )
    }

    /// Constrains `contentContainer` to fill `workspaceView` below the toolbar.
    func attachBelowToolbar(_ toolbarView: NSView) {
        toolbarRef = toolbarView
        NSLayoutConstraint.activate([
            contentContainer.topAnchor.constraint(equalTo: toolbarView.bottomAnchor),
            contentContainer.leadingAnchor.constraint(equalTo: workspaceView.leadingAnchor),
            contentContainer.trailingAnchor.constraint(equalTo: workspaceView.trailingAnchor),
            contentContainer.bottomAnchor.constraint(equalTo: workspaceView.bottomAnchor),
        ])
    }

    func isPanelRegistered(id: String) -> Bool { panels[id] != nil }

    /// The view a visible panel presents its content in.
    func panelContentView(id: String) -> NSView? {
        guard let slot = panels[id], slot.isVisible else { return nil }
        return slot.containerView
    }

    /// Remove a panel provider after its surface has left the core graph.
    /// A destroyed provider must not remain in the registry because the layout
    /// reconciler treats that registry as the host's provider inventory.
    func unregisterPanel(id: String) {
        guard let slot = panels[id] else { return }
        if slot.isVisible {
            hidePanelInternal(id: id, duration: 0, updateCardEdges: true)
        }
        slot.containerView.subviews.forEach { $0.removeFromSuperview() }
        slot.shadowWrapper.removeFromSuperview()
        slot.resizeHandle.removeFromSuperview()
        panels.removeValue(forKey: id)
        visibleOrder[slot.config.position]?.removeAll { $0 == id }
        relayoutSideChain(slot.config.position)
    }

    /// Register a panel. Creates the card view and positions it off-screen.
    /// Returns the container view where WebViews should be attached.
    @discardableResult
    func registerPanel(_ config: PanelConfig) -> NSView {
        if let existing = panels[config.id] {
            lxWorkspaceStdoutLog(
                "registerPanel existing id=\(config.id) position=\(config.position.rawValue) visible=\(existing.isVisible) currentSize=\(String(format: "%.1f", existing.currentSize)) wrapperFrame=\(lxWorkspaceFormatRect(existing.shadowWrapper.frame))"
            )
            return existing.containerView
        }

        let slot = PanelSlot(config: config, cornerRadius: Self.cornerRadius)
        slot.applyShadow(for: config.position)
        // Asides restore geometry only (never content): a user-resized size
        // survives restarts, clamped against the current layout.
        if let saved = LxAppShellPersistence.asideSize(panelId: config.id) {
            slot.currentSize = clampedPanelSize(saved, for: config.position, excluding: config.id)
        }
        panels[config.id] = slot
        lxWorkspaceStdoutLog(
            "registerPanel new id=\(config.id) position=\(config.position.rawValue) defaultSize=\(String(format: "%.1f", config.defaultSize)) currentSize=\(String(format: "%.1f", slot.currentSize))"
        )

        let slotId = config.id
        slot.resizeHandle.currentSizeProvider = { [weak slot] in slot?.currentSize ?? config.defaultSize }
        let resizeHandler: (CGFloat) -> Void = { [weak self] newSize in self?.updatePanelSize(id: slotId, newSize: newSize) }
        slot.resizeHandle.onDrag = resizeHandler
        slot.resizeHandle.onDragEnd = resizeHandler

        guard let parent = overlayParent, let sidebar = sidebarRef else {
            LXLog.error("registerPanel: configure() not called yet — panel \(config.id) deferred", category: "Workspace")
            lxWorkspaceStdoutLog("registerPanel deferred id=\(config.id) missing parent/sidebar")
            return slot.containerView
        }

        lxWorkspaceStdoutLog(
            "registerPanel install id=\(config.id) parentBounds=\(lxWorkspaceFormatRect(parent.bounds)) sidebarFrame=\(lxWorkspaceFormatRect(sidebar.frame))"
        )
        installCard(slot, in: parent, sidebar: sidebar)
        lxWorkspaceStdoutLog(
            "registerPanel installed id=\(config.id) wrapperFrame=\(lxWorkspaceFormatRect(slot.shadowWrapper.frame)) handleFrame=\(lxWorkspaceFormatRect(slot.resizeHandle.frame)) containerBounds=\(lxWorkspaceFormatRect(slot.containerView.bounds))"
        )
        return slot.containerView
    }

    /// Bind an aside slot's header tabs onto the panel currently presenting
    /// that slot. `tabs` follow open order and remain visible for one child,
    /// because the strip owns the slot's close affordance.
    func setSlotTabs(
        panelId: String,
        tabs: [AsideSlotTab],
        activeId: String?,
        onSelect: @escaping (String) -> Void,
        onClose: @escaping (String) -> Void,
        onCollapse: @escaping () -> Void,
        maximized: Bool = false,
        onToggleMaximize: (() -> Void)? = nil,
        onMenu: ((String) -> NSMenu?)? = nil
    ) {
        guard let slot = panels[panelId] else { return }
        slot.slotTabStrip.onSelect = onSelect
        slot.slotTabStrip.onClose = onClose
        slot.slotTabStrip.onCollapse = onCollapse
        slot.slotTabStrip.onMenu = onMenu
        slot.slotTabStrip.onToggleMaximize = onToggleMaximize
        slot.slotTabStrip.setMaximized(maximized)
        slot.setSlotTabs(tabs, activeId: activeId)
    }

    /// Show a panel, animating it in and shrinking the WebView card.
    func showPanel(id: String, animated: Bool = true) {
        guard let slot = panels[id] else {
            lxWorkspaceStdoutLog("showPanel missing id=\(id)")
            return
        }
        guard !slot.isVisible else {
            lxWorkspaceStdoutLog(
                "showPanel already-visible id=\(id) position=\(slot.config.position.rawValue) currentSize=\(String(format: "%.1f", slot.currentSize)) wrapperFrame=\(lxWorkspaceFormatRect(slot.shadowWrapper.frame))"
            )
            return
        }
        lxWorkspaceStdoutLog(
            "showPanel start id=\(id) position=\(slot.config.position.rawValue) currentSize=\(String(format: "%.1f", slot.currentSize)) parentBounds=\(lxWorkspaceFormatRect(overlayParent?.bounds ?? .zero)) wrapperFrame=\(lxWorkspaceFormatRect(slot.shadowWrapper.frame))"
        )

        // Clamp against current window size so panel cannot consume the whole main region.
        let normalizedSize = clampedPanelSize(slot.currentSize, for: slot.config.position, excluding: id)
        if normalizedSize != slot.currentSize {
            lxWorkspaceStdoutLog(
                "showPanel normalized id=\(id) from=\(String(format: "%.1f", slot.currentSize)) to=\(String(format: "%.1f", normalizedSize))"
            )
            slot.currentSize = normalizedSize
            slot.sizeConstraint?.constant = normalizedSize
        }
        let position = slot.config.position
        if position == .bottom || position == .top {
            // Frame-driven edges hold a single panel; a newcomer replaces it.
            for currentId in visibleOrder[position] ?? [] where currentId != id {
                forceHide(id: currentId)
            }
            visibleOrder[position] = [id]
        } else {
            // Side edges stack panels side by side (newest innermost).
            var order = visibleOrder[position] ?? []
            if !order.contains(id) { order.append(id) }
            visibleOrder[position] = order
        }
        slot.isVisible = true
        relayoutSideChain(position)

        let offset = exitOffset(for: slot)
        slot.shadowWrapper.isHidden = false
        slot.resizeHandle.isHidden = slot.isFullscreen
        if slot.isFullscreen {
            bringPanelToFront(slot)
        }
        // Slide in only for a NEW dock; an intra-slot tab switch is instant.
        if animated {
            slot.shadowWrapper.layer?.transform = CATransform3DMakeTranslation(offset.x, offset.y, 0)
        }

        NSAnimationContext.runAnimationGroup { ctx in
            ctx.duration = animated ? Self.animationDuration : 0
            ctx.timingFunction = CAMediaTimingFunction(name: .easeOut)
            ctx.allowsImplicitAnimation = true
            slot.shadowWrapper.layer?.transform = CATransform3DIdentity
            lxWorkspaceStdoutLog(
                "showPanel animate id=\(id) trailingInset=\(String(format: "%.1f", cardTrailingInset())) bottomInset=\(String(format: "%.1f", cardBottomInset()))"
            )
            onCardEdgesChanged?(cardTrailingInset(), cardBottomInset(), cardTopInset(), cardLeadingInset())
            overlayParent?.layoutSubtreeIfNeeded()
            layoutFrameDrivenPanels()
        }
        os_log("Panel shown: %@ trailing=%.1f bottom=%.1f", log: Self.log, type: .info, id, cardTrailingInset(), cardBottomInset())
        DispatchQueue.main.async { [weak self, weak slot] in
            guard let self, let slot else { return }
            self.layoutFrameDrivenPanels()
            lxWorkspaceStdoutLog(
                "showPanel after-layout id=\(id) wrapperFrame=\(lxWorkspaceFormatRect(slot.shadowWrapper.frame)) handleFrame=\(lxWorkspaceFormatRect(slot.resizeHandle.frame)) parentBounds=\(lxWorkspaceFormatRect(self.overlayParent?.bounds ?? .zero)) trailingInset=\(String(format: "%.1f", self.cardTrailingInset())) bottomInset=\(String(format: "%.1f", self.cardBottomInset()))"
            )
        }
    }

    /// Hide a panel, animating it out and restoring the WebView card's space.
    /// `updateCardEdges: false` when a sibling takes the space in the same
    /// pass (intra-slot tab switch) — the card must not expand and re-shrink.
    func hidePanel(id: String, animated: Bool = true, updateCardEdges: Bool = true) {
        guard let slot = panels[id], slot.isVisible else {
            lxWorkspaceStdoutLog("hidePanel ignored id=\(id)")
            return
        }
        lxWorkspaceStdoutLog(
            "hidePanel start id=\(id) position=\(slot.config.position.rawValue) wrapperFrame=\(lxWorkspaceFormatRect(slot.shadowWrapper.frame))"
        )
        hidePanelInternal(
            id: id,
            duration: animated ? Self.animationDuration : 0,
            updateCardEdges: updateCardEdges)
        os_log("Panel hidden: %@", log: Self.log, type: .info, id)
    }

    func togglePanel(id: String) {
        guard let slot = panels[id] else {
            lxWorkspaceStdoutLog("togglePanel missing id=\(id)")
            return
        }
        lxWorkspaceStdoutLog("togglePanel id=\(id) visible=\(slot.isVisible) position=\(slot.config.position.rawValue)")
        slot.isVisible ? hidePanel(id: id) : showPanel(id: id)
    }

    func isPanelVisible(id: String) -> Bool { panels[id]?.isVisible ?? false }

    /// Ids of registered panels that are currently visible. Every registered
    /// panel is an aside under the aside-layout reconciler's authority (main
    /// content lives in `contentContainer`, not the panel registry), so this is
    /// the reconciler's "currently-placed asides" set — derived from the
    /// view-registry rather than a private mirror.
    func visiblePanelIds() -> Set<String> {
        Set(panels.compactMap { $0.value.isVisible ? $0.key : nil })
    }

    /// The edge a registered panel is currently docked to, or `nil` if unknown.
    /// The aside-layout reconciler reads this to decide whether a panel needs to
    /// be re-placed at the core tree's edge.
    func panelPosition(id: String) -> PanelPosition? { panels[id]?.config.position }

    /// Move a registered panel to a different edge, preserving its attached
    /// content view. No-op when the panel is already at `position`. Used by the
    /// aside-layout reconciler (the sole placement authority) when the core's
    /// tree edge differs from the edge the content path registered the panel at.
    /// The panel is left hidden after a move; the caller re-shows it.
    func repositionPanel(id: String, to position: PanelPosition) {
        guard let old = panels[id] else {
            lxWorkspaceStdoutLog("repositionPanel missing id=\(id)")
            return
        }
        guard old.config.position != position else { return }
        lxWorkspaceStdoutLog(
            "repositionPanel id=\(id) from=\(old.config.position.rawValue) to=\(position.rawValue)"
        )

        // Detach the panel's content view so it survives the slot swap.
        let content = old.containerView.contentSubviews
        for view in content { view.removeFromSuperview() }

        // Tear the old slot's cards out of the dock and forget it.
        if old.isVisible {
            hidePanelInternal(id: id, duration: 0, updateCardEdges: true)
        }
        old.shadowWrapper.removeFromSuperview()
        old.resizeHandle.removeFromSuperview()
        panels.removeValue(forKey: id)
        visibleOrder[old.config.position]?.removeAll { $0 == id }
        relayoutSideChain(old.config.position)

        // Re-register at the new edge, preserving the prior size, and re-attach
        // the content into the fresh container.
        let config = PanelConfig(id: id, position: position, defaultSize: old.config.defaultSize)
        let container = registerPanel(config)
        panels[id]?.currentSize = old.currentSize
        panels[id]?.sizeConstraint?.constant = old.currentSize
        for view in content {
            view.translatesAutoresizingMaskIntoConstraints = false
            container.addSubview(view)
            NSLayoutConstraint.activate([
                view.topAnchor.constraint(equalTo: container.topAnchor),
                view.leadingAnchor.constraint(equalTo: container.leadingAnchor),
                view.trailingAnchor.constraint(equalTo: container.trailingAnchor),
                view.bottomAnchor.constraint(equalTo: container.bottomAnchor),
            ])
        }
    }

    func panelContainer(id: String) -> NSView? {
        guard let slot = panels[id] else {
            lxWorkspaceStdoutLog("panelContainer missing id=\(id)")
            return nil
        }
        lxWorkspaceStdoutLog(
            "panelContainer id=\(id) wrapperFrame=\(lxWorkspaceFormatRect(slot.shadowWrapper.frame)) containerFrame=\(lxWorkspaceFormatRect(slot.containerView.frame)) containerBounds=\(lxWorkspaceFormatRect(slot.containerView.bounds)) visible=\(slot.isVisible)"
        )
        return slot.containerView
    }

    func relayoutPanels() {
        layoutFrameDrivenPanels()
    }

    /// Whether `id`'s panel is currently expanded fullscreen over the main area.
    func isPanelFullscreen(id: String) -> Bool {
        panels[id]?.isFullscreen ?? false
    }

    var hasVisibleFullscreenPanel: Bool {
        panels.values.contains { $0.isVisible && $0.isFullscreen }
    }

    /// Edge handles of collapsed aside slots: a slim tongue flush with the
    /// slot's edge that brings the region back.
    func setCollapsedAsideHandles(
        _ handles: [CollapsedAsideHandle],
        onRestore: @escaping (CollapsedAsideHandle) -> Void
    ) {
        guard let parent = overlayParent else { return }
        let wanted = Dictionary(uniqueKeysWithValues: handles.map { ($0.kind, $0) })
        for (kind, view) in collapsedHandleViews where wanted[kind]?.position != view.handle.position {
            view.removeFromSuperview()
            collapsedHandleViews[kind] = nil
        }
        for handle in handles {
            if let view = collapsedHandleViews[handle.kind] {
                view.handle = handle
                view.onRestore = onRestore
                continue
            }
            let view = CollapsedAsideHandleView(handle: handle)
            view.onRestore = onRestore
            parent.addSubview(view, positioned: .above, relativeTo: nil)
            let width = view.widthAnchor.constraint(equalToConstant: CollapsedAsideHandleView.hitWidth(for: handle))
            view.widthConstraint = width
            var constraints = [
                width,
                view.heightAnchor.constraint(equalToConstant: CollapsedAsideHandleView.height),
                view.centerYAnchor.constraint(equalTo: parent.centerYAnchor),
            ]
            // Flush with the outer edge; the gap is on the main's side.
            if handle.position == .left, let sidebar = sidebarRef {
                constraints.append(view.leadingAnchor.constraint(equalTo: sidebar.trailingAnchor))
            } else {
                constraints.append(view.trailingAnchor.constraint(equalTo: parent.trailingAnchor))
            }
            NSLayoutConstraint.activate(constraints)
            collapsedHandleViews[handle.kind] = view
        }
    }

    /// Cover the main area with `id`'s panel, or dock it again.
    ///
    /// `keepsDockRoom` is for a user maximize: the main card keeps the frame it
    /// has beside the docked panel, so nothing in the main relays out on either
    /// edge of the maximize. Resizing a page webview the main has hidden (an
    /// inactive tab) inside the animation can leave WebKit's content view at a
    /// zero width, which shows as a black main when that page comes back. A
    /// compact overlay never had a dock, so the main fills the area under it.
    func setPanelFullscreen(id: String, enabled: Bool, keepsDockRoom: Bool = false) {
        guard let slot = panels[id] else {
            lxWorkspaceStdoutLog("setPanelFullscreen missing id=\(id)")
            return
        }
        let keepsRoom = enabled && keepsDockRoom
        guard slot.isFullscreen != enabled || slot.keepsDockRoom != keepsRoom else {
            lxWorkspaceStdoutLog("setPanelFullscreen no-op id=\(id) enabled=\(enabled)")
            return
        }

        slot.isFullscreen = enabled
        slot.keepsDockRoom = keepsRoom
        slot.setFullscreenAppearance(enabled)
        lxWorkspaceStdoutLog("setPanelFullscreen id=\(id) enabled=\(enabled) visible=\(slot.isVisible)")
        if slot.config.position == .left || slot.config.position == .right {
            applySideFullscreen(slot, enabled: enabled)
        }
        if enabled {
            bringPanelToFront(slot)
        }

        if slot.isVisible {
            NSAnimationContext.runAnimationGroup { ctx in
                ctx.duration = Self.animationDuration
                ctx.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
                ctx.allowsImplicitAnimation = true
                relayoutSideChain(slot.config.position)
                onCardEdgesChanged?(cardTrailingInset(), cardBottomInset(), cardTopInset(), cardLeadingInset())
                overlayParent?.layoutSubtreeIfNeeded()
                layoutFrameDrivenPanels()
            }
        } else {
            relayoutSideChain(slot.config.position)
            onCardEdgesChanged?(cardTrailingInset(), cardBottomInset(), cardTopInset(), cardLeadingInset())
            layoutFrameDrivenPanels()
        }
    }

    /// Swap a side panel between its docked constraints and covering the
    /// content pane exactly (flush against the sidebar, its vertical extent,
    /// out to the window edge — no sliver), matching bottom/top expand.
    private func applySideFullscreen(_ slot: PanelSlot, enabled: Bool) {
        guard let parent = overlayParent, let sidebar = sidebarRef else { return }
        if enabled {
            if slot.sideFullscreenConstraints.isEmpty {
                let wrapper = slot.shadowWrapper
                slot.sideFullscreenConstraints = [
                    wrapper.leadingAnchor.constraint(equalTo: sidebar.trailingAnchor),
                    wrapper.trailingAnchor.constraint(equalTo: parent.trailingAnchor),
                    wrapper.topAnchor.constraint(equalTo: sidebar.topAnchor),
                    wrapper.bottomAnchor.constraint(equalTo: sidebar.bottomAnchor),
                ]
            }
            NSLayoutConstraint.deactivate(
                slot.sideDockConstraints + [slot.sizeConstraint, slot.edgeConstraint].compactMap { $0 })
            NSLayoutConstraint.activate(slot.sideFullscreenConstraints)
            slot.resizeHandle.isHidden = true
        } else {
            NSLayoutConstraint.deactivate(slot.sideFullscreenConstraints)
            NSLayoutConstraint.activate(
                slot.sideDockConstraints + [slot.sizeConstraint, slot.edgeConstraint].compactMap { $0 })
            slot.resizeHandle.isHidden = !slot.isVisible
        }
    }

    // MARK: - Resize

    /// Give panel `to` the size of panel `from`: two hosts of the one side
    /// panel slot (an lxapp's panel, the docked browser's) must present as a
    /// single region, so a tab switch never changes the region's width.
    func syncPanelSize(from: String, to: String) {
        guard from != to, let source = panels[from], let target = panels[to],
              source.config.position == target.config.position,
              abs(source.currentSize - target.currentSize) > 0.5 else { return }
        // The source is still on screen at this point and is about to give
        // way to the target, so it must not count against the target's room.
        let clamped = clampedPanelSize(source.currentSize, for: target.config.position, excluding: from)
        target.currentSize = clamped
        target.sizeConstraint?.constant = clamped
        LxAppShellPersistence.setAsideSize(clamped, panelId: to)
    }

    /// Update panel size in real-time during drag. No animation.
    private func updatePanelSize(id: String, newSize: CGFloat) {
        guard let slot = panels[id] else { return }
        let clamped = clampedPanelSize(newSize, for: slot.config.position, excluding: id)
        lxWorkspaceStdoutLog(
            "resizePanel id=\(id) requested=\(String(format: "%.1f", newSize)) clamped=\(String(format: "%.1f", clamped)) position=\(slot.config.position.rawValue)"
        )
        slot.currentSize = clamped
        slot.sizeConstraint?.constant = clamped
        LxAppShellPersistence.setAsideSize(clamped, panelId: id)
        relayoutSideChain(slot.config.position)
        onCardEdgesChanged?(cardTrailingInset(), cardBottomInset(), cardTopInset(), cardLeadingInset())
        overlayParent?.layoutSubtreeIfNeeded()
        layoutFrameDrivenPanels()
    }

    // MARK: - Private

    /// Place the panel card and its resize handle in `overlayParent`.
    /// The handle lives as a sibling of the card in the gap between card and WebView.
    private func installCard(_ slot: PanelSlot, in parent: NSView, sidebar: NSView) {
        let wrapper = slot.shadowWrapper
        wrapper.translatesAutoresizingMaskIntoConstraints = false
        wrapper.isHidden = true

        let handle = slot.resizeHandle
        handle.isHidden = true

        parent.addSubview(wrapper)
        parent.addSubview(handle)

        let p = padding
        let h = Self.handleSize
        let size = slot.currentSize
        // Side panels belong to the stable workspace shell, not to the main
        // card. Top/bottom panels shrink the main card; they must not move a
        // left/right aside by pulling on the main card's toolbar anchor.
        let sideTopAnchor = sidebar.topAnchor
        let sideTopInset = p

        switch slot.config.position {
        case .right:
            let wc = wrapper.widthAnchor.constraint(equalToConstant: size)
            slot.sizeConstraint = wc
            let edge = wrapper.trailingAnchor.constraint(equalTo: parent.trailingAnchor, constant: -p)
            slot.edgeConstraint = edge
            slot.sideDockConstraints = [
                wrapper.topAnchor.constraint(equalTo: sideTopAnchor, constant: sideTopInset),
                wrapper.bottomAnchor.constraint(equalTo: parent.bottomAnchor, constant: -p),
            ]
            NSLayoutConstraint.activate(slot.sideDockConstraints + [
                edge,
                wc,
                // Handle sits in the gap to the left of the panel card
                handle.topAnchor.constraint(equalTo: sideTopAnchor, constant: sideTopInset),
                handle.bottomAnchor.constraint(equalTo: parent.bottomAnchor, constant: -p),
                handle.trailingAnchor.constraint(equalTo: wrapper.leadingAnchor),
                handle.widthAnchor.constraint(equalToConstant: h),
            ])

        case .left:
            let wc = wrapper.widthAnchor.constraint(equalToConstant: size)
            slot.sizeConstraint = wc
            let edge = wrapper.leadingAnchor.constraint(equalTo: sidebar.trailingAnchor, constant: p)
            slot.edgeConstraint = edge
            slot.sideDockConstraints = [
                wrapper.topAnchor.constraint(equalTo: sideTopAnchor, constant: sideTopInset),
                wrapper.bottomAnchor.constraint(equalTo: parent.bottomAnchor, constant: -p),
            ]
            NSLayoutConstraint.activate(slot.sideDockConstraints + [
                edge,
                wc,
                // Handle sits in the gap to the right of the panel card
                handle.topAnchor.constraint(equalTo: sideTopAnchor, constant: sideTopInset),
                handle.bottomAnchor.constraint(equalTo: parent.bottomAnchor, constant: -p),
                handle.leadingAnchor.constraint(equalTo: wrapper.trailingAnchor),
                handle.widthAnchor.constraint(equalToConstant: h),
            ])

        case .bottom:
            slot.sizeConstraint = nil
            wrapper.translatesAutoresizingMaskIntoConstraints = true
            handle.translatesAutoresizingMaskIntoConstraints = true
            wrapper.autoresizingMask = []
            handle.autoresizingMask = []
            lxWorkspaceStdoutLog(
                "installCard bottom frameDriven id=\(slot.config.id) size=\(String(format: "%.1f", size)) parentBounds=\(lxWorkspaceFormatRect(parent.bounds)) sidebarFrame=\(lxWorkspaceFormatRect(sidebar.frame)) padding=\(String(format: "%.1f", p))"
            )
            layoutBottomPanel(slot, in: parent, sidebar: sidebar)

        case .top:
            slot.sizeConstraint = nil
            wrapper.translatesAutoresizingMaskIntoConstraints = true
            handle.translatesAutoresizingMaskIntoConstraints = true
            wrapper.autoresizingMask = []
            handle.autoresizingMask = []
            lxWorkspaceStdoutLog(
                "installCard top frameDriven id=\(slot.config.id) size=\(String(format: "%.1f", size)) parentBounds=\(lxWorkspaceFormatRect(parent.bounds)) sidebarFrame=\(lxWorkspaceFormatRect(sidebar.frame)) padding=\(String(format: "%.1f", p))"
            )
            layoutTopPanel(slot, in: parent, sidebar: sidebar)
        }

        parent.layoutSubtreeIfNeeded()
        lxWorkspaceStdoutLog(
            "installCard complete id=\(slot.config.id) position=\(slot.config.position.rawValue) wrapperFrame=\(lxWorkspaceFormatRect(slot.shadowWrapper.frame)) handleFrame=\(lxWorkspaceFormatRect(slot.resizeHandle.frame))"
        )
    }

    /// Visible slots on an edge, outermost first.
    private func visibleSlots(at position: PanelPosition) -> [PanelSlot] {
        (visibleOrder[position] ?? []).compactMap { panels[$0] }.filter(\.isVisible)
    }

    private func cardInset(for position: PanelPosition) -> CGFloat {
        let p = padding
        // A fullscreen panel overlays the card instead of pushing it, unless
        // it is a maximize that keeps the main's frame (`keepsDockRoom`).
        let slots = visibleSlots(at: position).filter(\.occupiesDockRoom)
        guard !slots.isEmpty else { return p }
        // Every visible panel on the edge pushes the card further in.
        return slots.reduce(p) { $0 + clampedPanelSize($1.currentSize, for: position, excluding: $1.config.id) + p }
    }

    private func cardTrailingInset() -> CGFloat { cardInset(for: .right) }
    private func cardBottomInset() -> CGFloat { cardInset(for: .bottom) }
    private func cardTopInset() -> CGFloat { cardInset(for: .top) }

    /// Leading inset is 0 when no left panel is open (the content card sits flush
    /// against the sidebar), and `padding + panels + padding` when some are, so
    /// the card shrinks to exactly clear them.
    private func cardLeadingInset() -> CGFloat {
        let slots = visibleSlots(at: .left).filter(\.occupiesDockRoom)
        guard !slots.isEmpty else { return 0 }
        return slots.reduce(padding) { $0 + clampedPanelSize($1.currentSize, for: .left, excluding: $1.config.id) + padding }
    }

    /// Re-chain a side edge: each visible panel's edge constraint shifts inward
    /// past the panels outside it, so they sit side by side.
    private func relayoutSideChain(_ position: PanelPosition) {
        guard position == .left || position == .right else { return }
        let p = padding
        var offset: CGFloat = p
        for slot in visibleSlots(at: position) {
            // A fullscreen panel covers the pane (its dock constraints are
            // swapped out); only a maximize that keeps the main's frame still
            // holds its place in the chain.
            if slot.isFullscreen {
                if slot.keepsDockRoom {
                    offset += clampedPanelSize(slot.currentSize, for: position, excluding: slot.config.id) + p
                }
                continue
            }
            slot.edgeConstraint?.constant = position == .right ? -offset : offset
            offset += clampedPanelSize(slot.currentSize, for: position, excluding: slot.config.id) + p
        }
    }

    private func bringPanelToFront(_ slot: PanelSlot) {
        guard let parent = overlayParent else { return }
        parent.addSubview(slot.shadowWrapper, positioned: .above, relativeTo: nil)
        parent.addSubview(slot.resizeHandle, positioned: .above, relativeTo: slot.shadowWrapper)
    }

    private func exitOffset(for slot: PanelSlot) -> (x: CGFloat, y: CGFloat) {
        let size = clampedPanelSize(slot.currentSize, for: slot.config.position) + padding
        switch slot.config.position {
        case .right:
            if slot.isFullscreen, let parent = overlayParent {
                return (x: parent.bounds.width + padding, y: 0)
            }
            return (x: size, y: 0)
        case .left:
            if slot.isFullscreen, let parent = overlayParent {
                return (x: -(parent.bounds.width + padding), y: 0)
            }
            return (x: -size, y: 0)
        case .bottom:
            if slot.isFullscreen, let parent = overlayParent {
                return (x: 0, y: -(parent.bounds.height + padding))
            }
            return (x: 0, y: -size)
        case .top:
            if slot.isFullscreen, let parent = overlayParent {
                return (x: 0, y: parent.bounds.height + padding)
            }
            return (x: 0, y: size)
        }
    }

    private func forceHide(id: String) {
        hidePanelInternal(id: id, duration: Self.animationDuration * 0.5, updateCardEdges: false)
    }

    private func hidePanelInternal(id: String, duration: TimeInterval, updateCardEdges: Bool) {
        guard let slot = panels[id] else { return }
        slot.isVisible = false
        visibleOrder[slot.config.position]?.removeAll { $0 == id }
        let offset = exitOffset(for: slot)
        NSAnimationContext.runAnimationGroup { ctx in
            ctx.duration = duration
            ctx.timingFunction = CAMediaTimingFunction(name: .easeIn)
            ctx.allowsImplicitAnimation = true
            slot.shadowWrapper.layer?.transform = CATransform3DMakeTranslation(offset.x, offset.y, 0)
            relayoutSideChain(slot.config.position)
            if updateCardEdges {
                onCardEdgesChanged?(cardTrailingInset(), cardBottomInset(), cardTopInset(), cardLeadingInset())
                overlayParent?.layoutSubtreeIfNeeded()
                layoutFrameDrivenPanels()
            }
        } completionHandler: { [weak slot] in
            Task { @MainActor in
                guard let slot, !slot.isVisible else { return }
                slot.shadowWrapper.isHidden = true
                slot.shadowWrapper.layer?.transform = CATransform3DIdentity
                slot.resizeHandle.isHidden = true
                lxWorkspaceStdoutLog(
                    "hidePanel complete id=\(slot.config.id) wrapperFrame=\(lxWorkspaceFormatRect(slot.shadowWrapper.frame)) handleFrame=\(lxWorkspaceFormatRect(slot.resizeHandle.frame))"
                )
            }
        }
    }

    private func layoutFrameDrivenPanels() {
        guard let parent = overlayParent, let sidebar = sidebarRef else { return }
        for slot in panels.values {
            switch slot.config.position {
            case .bottom:
                layoutBottomPanel(slot, in: parent, sidebar: sidebar)
            case .top:
                layoutTopPanel(slot, in: parent, sidebar: sidebar)
            case .left, .right:
                break
            }
        }
    }

    private func layoutBottomPanel(_ slot: PanelSlot, in parent: NSView, sidebar: NSView) {
        let p = padding
        if slot.isFullscreen {
            let leading = max(0, sidebar.frame.maxX)
            let bottom = sidebar.frame.minY + p
            slot.shadowWrapper.frame = NSRect(
                x: leading,
                y: bottom,
                width: max(0, parent.bounds.width - p - leading),
                height: max(0, sidebar.frame.maxY - p - bottom)
            )
            slot.resizeHandle.frame = .zero
            slot.resizeHandle.isHidden = true
        } else {
            // Bottom panel docks under the WebView card only — its trailing edge
            // aligns with the card's, so an active right panel sits next to the terminal rather than over it.
            let size = clampedPanelSize(slot.currentSize, for: .bottom)
            let leading = max(0, sidebar.frame.maxX + cardLeadingInset())
            let trailing = max(leading, parent.bounds.width - cardTrailingInset())
            let width = max(0, trailing - leading)
            let bottom = p
            slot.shadowWrapper.frame = NSRect(
                x: leading,
                y: bottom,
                width: width,
                height: size
            )
            slot.resizeHandle.frame = NSRect(
                x: leading,
                y: bottom + size,
                width: width,
                height: Self.handleSize
            )
            slot.resizeHandle.isHidden = !slot.isVisible
        }
        slot.shadowWrapper.layoutSubtreeIfNeeded()
        lxWorkspaceStdoutLog(
            "layoutBottomPanel id=\(slot.config.id) fullscreen=\(slot.isFullscreen) wrapperFrame=\(lxWorkspaceFormatRect(slot.shadowWrapper.frame)) handleFrame=\(lxWorkspaceFormatRect(slot.resizeHandle.frame)) parentBounds=\(lxWorkspaceFormatRect(parent.bounds)) sidebarFrame=\(lxWorkspaceFormatRect(sidebar.frame)) visible=\(slot.isVisible)"
        )
    }

    private func layoutTopPanel(_ slot: PanelSlot, in parent: NSView, sidebar: NSView) {
        let p = padding
        if slot.isFullscreen {
            let leading = max(0, sidebar.frame.maxX)
            let bottom = sidebar.frame.minY + p
            slot.shadowWrapper.frame = NSRect(
                x: leading,
                y: bottom,
                width: max(0, parent.bounds.width - p - leading),
                height: max(0, sidebar.frame.maxY - p - bottom)
            )
            slot.resizeHandle.frame = .zero
            slot.resizeHandle.isHidden = true
            slot.shadowWrapper.layoutSubtreeIfNeeded()
            lxWorkspaceStdoutLog(
                "layoutTopPanel fullscreen id=\(slot.config.id) wrapperFrame=\(lxWorkspaceFormatRect(slot.shadowWrapper.frame))"
            )
            return
        }
        // Top panel docks above the WebView card, spanning the same horizontal
        // band as the bottom panel (after the sidebar, before any right panel),
        // and its resize handle hangs just below its lower edge.
        let size = clampedPanelSize(slot.currentSize, for: .top)
        let leading = max(0, sidebar.frame.maxX + cardLeadingInset())
        let trailing = max(leading, parent.bounds.width - cardTrailingInset())
        let width = max(0, trailing - leading)
        let top = max(0, parent.bounds.height - p - size)
        slot.shadowWrapper.frame = NSRect(
            x: leading,
            y: top,
            width: width,
            height: size
        )
        slot.resizeHandle.frame = NSRect(
            x: leading,
            y: top - Self.handleSize,
            width: width,
            height: Self.handleSize
        )
        slot.resizeHandle.isHidden = !slot.isVisible
        slot.shadowWrapper.layoutSubtreeIfNeeded()
        lxWorkspaceStdoutLog(
            "layoutTopPanel id=\(slot.config.id) wrapperFrame=\(lxWorkspaceFormatRect(slot.shadowWrapper.frame)) handleFrame=\(lxWorkspaceFormatRect(slot.resizeHandle.frame)) parentBounds=\(lxWorkspaceFormatRect(parent.bounds)) sidebarFrame=\(lxWorkspaceFormatRect(sidebar.frame)) visible=\(slot.isVisible)"
        )
    }

    /// Clamp panel size by absolute bounds and current window space,
    /// so main webview region always keeps a minimum visible area.
    private func clampedPanelSize(
        _ requested: CGFloat,
        for position: PanelPosition,
        excluding excludedId: String? = nil
    ) -> CGFloat {
        let minSize = Self.panelMinSize(for: position)
        let base = max(requested, minSize)
        guard let parent = overlayParent else {
            return min(base, Self.panelFallbackMaxSize)
        }

        let p = padding
        let maxByWindow: CGFloat
        switch position {
        case .right, .left:
            // Siblings sharing either side edge also eat into the width budget.
            let siblings = (visibleSlots(at: .left) + visibleSlots(at: .right))
                .filter { $0.config.id != excludedId }
                .reduce(CGFloat(0)) { $0 + $1.currentSize + p }
            maxByWindow = parent.bounds.width - (sidebarRef?.frame.width ?? 0) - p * 3
                - Self.minMainRegionWidth - siblings
        case .bottom, .top:
            maxByWindow = parent.bounds.height - p * 3 - Self.minMainRegionHeight
        }

        let result = min(base, max(minSize, maxByWindow))
        lxWorkspaceStdoutLog(
            "clampPanel position=\(position.rawValue) requested=\(String(format: "%.1f", requested)) base=\(String(format: "%.1f", base)) maxByWindow=\(String(format: "%.1f", maxByWindow)) result=\(String(format: "%.1f", result)) parentBounds=\(lxWorkspaceFormatRect(parent.bounds))"
        )
        return result
    }
}

#endif
