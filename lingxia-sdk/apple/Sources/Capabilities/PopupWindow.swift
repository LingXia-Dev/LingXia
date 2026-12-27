#if os(macOS)
import AppKit

/// A float's window, a child of its host window.
final class PopupWindow: NSPanel {
    /// The host window this one covers whole, title bar and all; nil over a part of it. It then
    /// takes the host's corners, edges and window buttons, which act on the host.
    private(set) weak var spanned: NSWindow?
    /// Over the whole host, and nothing of the host is reached under it.
    var isCover = false
    /// Nothing under its ground is reached.
    var isModal = false
    /// The part of the host that lies under the ground, when that is not all of it.
    weak var region: NSView?
    var coversHost: Bool { isCover || isModal && spanned != nil }
    /// Closes the float for the user, who pressed beside its card or Escape; nil where only the
    /// page or its opener ends it.
    var dismiss: (() -> Void)?
    /// Closes a web document native code owns on an Escape, though a press beside it does not.
    var closeDocument: (() -> Void)?
    /// The user pressed on it, before its page hears of that.
    var pressed: (() -> Void)?
    private var isPlacingButtons = false
    private var dragStrip: WindowDragStrip?

    private static let buttons: [NSWindow.ButtonType] = [.closeButton, .miniaturizeButton, .zoomButton]

    override var canBecomeKey: Bool { !isOutOfReach }
    override var canBecomeMain: Bool { !isOutOfReach }

    override func accessibilityChildren() -> [Any]? {
        isOutOfReach ? [] : super.accessibilityChildren()
    }

    override func addChildWindow(_ childWin: NSWindow, ordered place: NSWindow.OrderingMode) {
        (parent as? LxAppWindow)?.shows(childWin)
        super.addChildWindow(childWin, ordered: place)
    }

    override func sendEvent(_ event: NSEvent) {
        if event.type == .leftMouseDown || event.type == .rightMouseDown { pressed?() }
        deliverKeepingPlace(event) { super.sendEvent($0) }
    }

    // Never AppKit's own answer: over the whole host, closing the panel closes the host.
    override func cancelOperation(_ sender: Any?) { closeFrontFloat() }

    override func keyDown(with event: NSEvent) {
        if event.isEscape { closeFrontFloat(event) } else { super.keyDown(with: event) }
    }

    /// Covers `host` whole, or a part of it again when nil. The strip that drags the host lies
    /// under `card`, or over everything without one, and is as wide as `width`.
    func span(_ host: NSWindow?, stripUnder card: NSView?, across width: NSView? = nil) {
        if spanned !== host {
            spanned = host
            guard host != nil else {
                let focused = firstResponder
                styleMask = [.borderless]
                if firstResponder !== focused { makeFirstResponder(focused) }
                dragStrip?.removeFromSuperview()
                dragStrip = nil
                return
            }
            // Its title bar would move it off the host: the strip moves the host instead.
            isMovable = false
            isExcludedFromWindowsMenu = true
            collectionBehavior.insert([.fullScreenAuxiliary, .fullScreenDisallowsTiling])
        }
        guard let host, let contentView else { return }
        takeShape(of: host)
        minSize = host.minSize
        maxSize = host.maxSize
        if dragStrip?.superview !== contentView {
            let strip = WindowDragStrip(frame: .zero)
            strip.install(on: contentView, under: card, across: width)
            dragStrip = strip
        }
        placeButtons()
    }

    /// The host's title bar, buttons and round corners. In full screen it has square ones, which
    /// AppKit gives to no titled window but the host itself.
    private func takeShape(of host: NSWindow) {
        let square = host.styleMask.contains(.fullScreen)
        guard styleMask.contains(.titled) == square else { return }
        let focused = firstResponder
        if square {
            styleMask = [.borderless]
        } else {
            var style: NSWindow.StyleMask = [.titled, .closable, .miniaturizable, .fullSizeContentView]
            if host.styleMask.contains(.resizable) { style.insert(.resizable) }
            styleMask = style
            titlebarAppearsTransparent = true
            titleVisibility = .hidden
            let moved = NSView.frameDidChangeNotification
            NotificationCenter.default.removeObserver(self, name: moved, object: nil)
            for type in Self.buttons {
                guard let button = standardWindowButton(type) else { continue }
                button.postsFrameChangedNotifications = true
                NotificationCenter.default.addObserver(
                    self, selector: #selector(buttonMoved), name: moved, object: button)
                button.target = self
                button.action = switch type {
                case .closeButton: #selector(performClose(_:))
                case .miniaturizeButton: #selector(performMiniaturize(_:))
                default: #selector(pressZoom(_:))
                }
            }
        }
        if firstResponder !== focused { makeFirstResponder(focused) }
    }

    /// AppKit lays the buttons out again when it likes, also some time after the window came up,
    /// and moves none that is reporting its own move: the strip, which comes later in the same
    /// layout pass, puts them back.
    @objc private func buttonMoved() {
        if !isPlacingButtons { dragStrip?.needsLayout = true }
    }

    /// Puts the buttons where the host's are.
    func placeButtons() {
        guard let host = spanned else { return }
        isPlacingButtons = true
        defer { isPlacingButtons = false }
        for type in Self.buttons {
            guard let button = standardWindowButton(type), let area = button.superview,
                  let theirs = host.standardWindowButton(type) else { continue }
            button.isHidden = host.styleMask.contains(.fullScreen) || theirs.isHiddenOrHasHiddenAncestor
            button.isEnabled = theirs.isEnabled
            let place = area.convert(theirs.convert(theirs.bounds, to: nil), from: nil)
            if button.frame.origin != place.origin { button.setFrameOrigin(place.origin) }
        }
    }

    override func setFrame(_ frameRect: NSRect, display flag: Bool) {
        super.setFrame(frameRect, display: flag)
        placeButtons()
        // Dragged by its own edge: the host is what the user resizes.
        if inLiveResize, let host = spanned, host.frame != frame {
            host.setFrame(frame, display: flag)
        }
    }

    /// A window manager moves and sizes the window in front, and means the app's.
    override func setAccessibilityFrame(_ frame: NSRect) {
        super.setAccessibilityFrame(frame)
        guard let host = spanned, host.frame != frame else { return }
        host.setFrame(frame, display: true)
        // The host's move has carried this window along, by as much again.
        setFrame(host.frame, display: true)
    }

    override func constrainFrameRect(_ frameRect: NSRect, to screen: NSScreen?) -> NSRect {
        spanned == nil ? super.constrainFrameRect(frameRect, to: screen) : frameRect
    }

    override func becomeKey() {
        super.becomeKey()
        placeButtons()
    }

    override func performClose(_ sender: Any?) {
        if let host = spanned { host.performClose(sender) } else { super.performClose(sender) }
    }

    override func performMiniaturize(_ sender: Any?) {
        if let host = spanned { host.performMiniaturize(sender) } else { super.performMiniaturize(sender) }
    }

    override func performZoom(_ sender: Any?) {
        if let host = spanned { host.performZoom(sender) } else { super.performZoom(sender) }
    }

    // The Window menu sends these to the key window: alone, a cover would uncover the host.
    override func miniaturize(_ sender: Any?) {
        if let host = spanned { host.miniaturize(sender) } else { super.miniaturize(sender) }
    }

    override func zoom(_ sender: Any?) {
        if let host = spanned { host.zoom(sender) } else { super.zoom(sender) }
    }

    override func toggleFullScreen(_ sender: Any?) {
        if let host = spanned { host.toggleFullScreen(sender) } else { super.toggleFullScreen(sender) }
    }

    /// The green button. Whether it means full screen or zoom only the host's own knows: a window
    /// has full screen by default without `collectionBehavior` saying so.
    @objc private func pressZoom(_ sender: Any?) {
        guard let host = spanned else { return super.performZoom(sender) }
        if NSEvent.modifierFlags.contains(.option) {
            host.performZoom(sender)
        } else {
            host.standardWindowButton(.zoomButton)?.performClick(sender)
        }
    }
}

/// `chrome: 'full'`'s drag affordance: an invisible strip across the top of
/// the window that moves the window. The runtime owns it, so a page that
/// does nothing still cannot leave the user unable to move the window. Its
/// height is published to the page as a chrome inset, so content can lay out
/// beneath it the same way it already does for the capsule.
final class WindowDragStrip: NSView {
    override var mouseDownCanMoveWindow: Bool { true }
    override var isOpaque: Bool { false }

    /// Lies over all of `content`'s views, or under `card`. AppKit hit-tests the last-added
    /// sibling first, so a strip added before the page would never see a click.
    func install(on content: NSView, under card: NSView? = nil, across width: NSView? = nil) {
        translatesAutoresizingMaskIntoConstraints = false
        content.addSubview(self, positioned: card == nil ? .above : .below, relativeTo: card)
        NSLayoutConstraint.activate([
            leadingAnchor.constraint(equalTo: (width ?? content).leadingAnchor),
            trailingAnchor.constraint(equalTo: (width ?? content).trailingAnchor),
            topAnchor.constraint(equalTo: content.topAnchor),
            heightAnchor.constraint(equalToConstant: LxAppSurface.fullChromeDragStripHeight),
        ])
    }

    override func layout() {
        super.layout()
        (window as? PopupWindow)?.placeButtons()
    }

    override func mouseDown(with event: NSEvent) {
        let moved = (window as? PopupWindow)?.spanned ?? window
        if event.clickCount == 2 {
            switch UserDefaults.standard.string(forKey: "AppleActionOnDoubleClick") {
            case "None": break
            case "Minimize": moved?.performMiniaturize(nil)
            default: moved?.performZoom(nil)
            }
        } else {
            moved?.performDrag(with: event)
        }
    }

    // Only the strip itself drags; the traffic lights sit above it in the
    // window's own titlebar view and keep their own hit testing.
    override func hitTest(_ point: NSPoint) -> NSView? {
        let hit = super.hitTest(point)
        return hit === self ? self : hit
    }
}
#endif
