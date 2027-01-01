import Foundation
#if os(macOS)
import AppKit
#if !LINGXIA_NO_WEBVIEW
import WebKit
#endif
import QuartzCore
import CLingXiaRustAPI

/// The middle press a page took, until its release, which a drag to another window can keep from here.
struct GpuMiddlePress {
    private(set) var down = false
    private var injected = false

    mutating func began(injected: Bool) { (down, self.injected) = (true, injected) }
    mutating func end() { down = false }

    /// True once when `buttons`, the ones the system says are held, no longer has it. The system
    /// never holds automation's button.
    mutating func lost(buttons: Int) -> Bool {
        guard down, !injected, buttons & 1 << 2 == 0 else { return false }
        down = false
        return true
    }

    /// True once when it was automation's, which may never release it: any new press ends it.
    mutating func yielded() -> Bool {
        guard down, injected else { return false }
        down = false
        return true
    }
}

/// A GPU page's view. Rust owns the page; this view reports its measurements
/// and shows the frames Rust presents.
@MainActor
final class GpuPageView: NSView {
    let token: Int64
    /// The Metal presenter is bound to this view's layer for the current window, or kept.
    private var attached = false
    /// The last frame over the layer while the page is away, until it presents at its size.
    private var cover: CALayer?
    private var coverArmed = false
    /// The page column's picture from before a scheme change, until the page shows the new one.
    var schemeFade: NSView?
    var schemeFadeStarted: CFTimeInterval = 0
    private lazy var semantics = MacGpuAccessibility(view: self)
    lazy var ime = GpuIme(host: self)
    /// The key press being acted on: a held one is no longer the current event.
    var pressing: NSEvent?
    var spaceTaken = false
    private var spaceMonitor: Any?
    private var spaceDown = false
    lazy var heldSpace: (UInt8, Bool, UInt8) -> Bool = { [token] in gpuPageHeldSpace(token, $0, $1, $2) }
    var inputReplies: [UInt64: (GpuFrameInputReply?) -> Void] = [:]
    var nextInputReply: UInt64 = 0
    /// The colours the page asks its host to paint around it; nil before its first frame.
    var chrome: GpuHostChrome? {
        didSet {
            layer?.backgroundColor = seeThrough ? nil : chrome?.canvas.cgColor
            paintCanvas()
            lxPullToRefreshController?.restyle()
            recolorRecovery()
            NotificationCenter.default.post(name: GpuHostChrome.changed, object: self)
        }
    }
    /// A window overlay: clear wherever the page draws nothing, never painted with its canvas.
    var seeThrough = false {
        didSet {
            layer?.isOpaque = !seeThrough
            layer?.backgroundColor = nil
            metalView.layer?.isOpaque = !seeThrough
            paintCanvas()
        }
    }
    /// Ordered out but kept (an idle window overlay): the presenter stays bound, paused, so the
    /// next item draws without a new surface.
    var keepsPresenterHidden = false
    lazy var watchFrame: (Bool) -> Bool = { [token] in gpuPageWatchFrame(token, $0) }
    private var panelFrame: (@MainActor () -> Void)?
    private var panelNeedsCover = false

    /// A kept panel can complete a frame while ordered out. Its drawable still shows
    /// the earlier frame until the first real present, even when the held frame is current.
    func parkPanel() {
        keepsPresenterHidden = true
        gpuPageSetVisible(token, false)
        panelFrame = { [weak self] in self?.panelNeedsCover = true }
        _ = watchFrame(true)
    }

    func panelFrameReady(wake: @escaping @MainActor () -> Void) -> Bool {
        keepsPresenterHidden = true
        report()
        gpuPageSetVisible(token, true)
        // The system may have taken the CPU frame. Its replacement is held until the panel is in
        // front, so the panel opens on the page's canvas.
        let reclaimed = cpuPresenter.setHidden(false)
        if reclaimed || cpuNeedsRedraw, !cpuFrameLost { loseCpuFrame() }
        let current = watchFrame(true)
        if cpuFrameLost { panelNeedsCover = true }
        panelFrame = wake
        if !current || panelNeedsCover || cover != nil {
            // A snapshot from before a resize or theme change cannot stand in for this frame.
            dropSchemeFade()
            if let surface = metalView.layer, let window {
                CATransaction.begin()
                CATransaction.setDisableActions(true)
                let floor = cover ?? CALayer()
                floor.contents = nil
                floor.frame = surface.bounds
                let canvas = current ? chrome?.canvas.cgColor : nil
                floor.backgroundColor = canvas ?? window.contentView?.layer?.backgroundColor ?? themeCGColor(.windowBackgroundColor)
                if cover == nil { surface.addSublayer(floor) }
                CATransaction.commit()
                cover = floor
                armCover()
            }
            panelNeedsCover = false
        }
        return current || recoveryCovers
    }

    func panelFrameCompleted() {
        let wake = panelFrame
        panelFrame = nil
        wake?()
    }

    func stopWatchingPanel() {
        guard panelFrame != nil else { return }
        panelFrame = nil
        _ = watchFrame(false)
    }

    /// Standalone desktop utility window (e.g. Runner Inspector): renders at native Mac DPI
    /// and ignores simulated mobile pixel ratio, text scale, high contrast, and fold hinge.
    var ignoresSimulation = false
    /// The text menu on screen, closed when the core takes it away.
    var textMenu: NSMenu?
    /// The cursor the page asks for; `nil` leaves it to AppKit and embedded web views.
    var pointerCursor: NSCursor?
    /// Recovery chrome after a failure, and whether it hides the page entirely.
    var recoveryPanel: NSView?
    var recoveryCovers = false
    #if !LINGXIA_NO_WEBVIEW
    let webContainer: GpuWebViewContainer
    private var hasWebViews: Bool { webContainer.hasActiveMounts }
    private var accessibleWebViews: [Any] { webContainer.accessibleWebViews }
    #else
    private var hasWebViews: Bool { false }
    private var accessibleWebViews: [Any] { [] }
    #endif
    let metalView = GpuMetalSurfaceView()
    private lazy var cpuPresenter = GpuCpuSurfacePresenter()
    /// Set when a hidden overlay releases its CPU surfaces so re-showing forces a redraw.
    private var cpuNeedsRedraw = false
    /// The layer's CPU frame is gone, and the next has not come yet.
    private var cpuFrameLost = false
    /// The layer shows a `CGImage` of a CPU frame `cpuPresenter` could not take.
    private var showsCpuImage = false

    /// A simulated phone (the Runner): its viewport, its system bars, the host bars over the
    /// page and its width, all in the phone's points; nil measures the window as a desktop
    /// page does. The page lays out in `viewport` whatever size the view is shown at.
    struct Simulation: Equatable {
        var viewport: CGSize
        var safeArea: NSEdgeInsets
        var chromeTop: CGFloat
        var chromeBottom: CGFloat

        static func == (a: Self, b: Self) -> Bool {
            a.viewport == b.viewport && NSEdgeInsetsEqual(a.safeArea, b.safeArea)
                && a.chromeTop == b.chromeTop && a.chromeBottom == b.chromeBottom
        }
    }
    var simulation: Simulation? {
        didSet {
            if simulation != oldValue {
                applyViewport()
                report()
            }
        }
    }

    /// The simulated phone's floating tab bar over this page; nil when its bar is a strip.
    struct TabCapsule: Equatable {
        var layout: PhoneTabCapsule
        /// The selection pill, in the capsule.
        var pill: CGRect?
    }
    var tabCapsule: TabCapsule? {
        didSet {
            // Under a dialog the page draws none; it is measured again as the dialog closes.
            guard tabCapsule != oldValue, !topLayerOpen else { return }
            if let pill = tabCapsule?.pill, oldValue?.pill != nil, oldValue?.layout == tabCapsule?.layout {
                gpuPageSelectionLens(
                    token, Float(pill.minX), Float(pill.minY), Float(pill.width), Float(pill.height))
            } else {
                report()
            }
        }
    }

    /// The view's coordinate system is the simulated viewport: AppKit scales it onto the frame,
    /// so the page, its input and every rect the core reports stay in the device's points.
    private func applyViewport() {
        let wanted = simulation?.viewport ?? frame.size
        guard wanted.width > 0, wanted.height > 0, frame.width > 0, frame.height > 0,
              bounds.size != wanted
        else { return }
        setBoundsSize(wanted)
        needsLayout = true
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        applyViewport()
        // A viewport shown at a new size draws at a new live scale.
        needsLayout = true
    }

    /// Pixels per point the page lays out, reports and takes input in: the simulated device's
    /// ratio, else the window's. Frames draw at `liveScale`.
    var pixelScale: CGFloat {
        if ignoresSimulation { return window?.backingScaleFactor ?? 2 }
        return GpuPages.simulatedPixelRatio ?? window?.backingScaleFactor ?? 2
    }

    /// Pixels per page point on the display the view is on, whole pixels across: a simulated
    /// device shown smaller or on a 1x screen draws for those, not resampled from its own ratio.
    var liveScale: CGFloat {
        guard let window else { return pixelScale }
        guard bounds.size != frame.size, bounds.width > 0 else { return window.backingScaleFactor }
        let pixels = (convert(bounds, to: nil).width * window.backingScaleFactor).rounded()
        return pixels > 0 ? pixels / bounds.width : pixelScale
    }

    /// Points of the page per point of the window; above 1 when a simulated phone is shown
    /// smaller than it is.
    private var zoomOut: CGFloat {
        frame.width > 0 ? bounds.width / frame.width : 1
    }
    /// A host that draws phone bars over the page lifts it above them while a dialog is open.
    var topLayerChanged: (@MainActor (Bool) -> Void)?

    /// Whether a dialog covers the page, and the phone bars with it.
    fileprivate(set) var topLayerOpen = false {
        didSet {
            guard topLayerOpen != oldValue else { return }
            if tabCapsule != nil { report() }
            topLayerChanged?(topLayerOpen)
        }
    }

    override func isAccessibilityElement() -> Bool { false }

    override func accessibilityChildren() -> [Any]? {
        let base = semantics.list + accessibleWebViews
        guard let panel = recoveryPanel else { return base }
        return recoveryCovers ? [panel] : base + [panel]
    }

    /// The element under a screen point: an embedded web view's own, else the smallest
    /// semantic node there, so pointing at a control reaches it and not the page.
    private struct UncheckedAnyBox: @unchecked Sendable { let value: Any? }

    nonisolated override func accessibilityHitTest(_ point: NSPoint) -> Any? {
        let hitTest: @MainActor @Sendable () -> UncheckedAnyBox = {
            UncheckedAnyBox(value: self.accessibilityHitTestOnMain(point))
        }
        if Thread.isMainThread {
            return MainActor.assumeIsolated(hitTest).value
        }
        return DispatchQueue.main.sync { MainActor.assumeIsolated(hitTest) }.value
    }

    private func accessibilityHitTestOnMain(_ point: NSPoint) -> Any? {
        if let panel = recoveryPanel, !panel.isHidden, recoveryCovers {
            return panel.accessibilityHitTest(point)
        }
        for case let web as NSView in accessibleWebViews.reversed() {
            if web.accessibilityFrame().contains(point) { return web.accessibilityHitTest(point) }
        }
        let hit = semantics.list
            .filter { $0.accessibilityFrame().contains(point) }
            .min { $0.accessibilityFrame().width * $0.accessibilityFrame().height
                < $1.accessibilityFrame().width * $1.accessibilityFrame().height }
        return hit ?? super.accessibilityHitTest(point)
    }

    func accessibilityEvent(kind: UInt8, id: UInt32, text: String) {
        semantics.event(kind: kind, id: id, text: text)
    }
    /// Paused between requested frames; follows the display the view is on.
    private var vsyncLink: AnyObject?

    /// Whether the page's `useKeyCommand` binds a key now.
    lazy var bindsKey: (_ code: Int64) -> Bool = { [token] in gpuPageBindsKey(token, $0) }
    /// Offers the page a key of its focused editor; true when it took it.
    lazy var offerEditorKey: (_ code: Int64, _ repeats: Bool) -> Bool = { [token] in gpuPageEditorKey(token, $0, $1) }

    init(token: Int64) {
        self.token = token
        #if !LINGXIA_NO_WEBVIEW
        self.webContainer = GpuWebViewContainer(token: token)
        #endif
        super.init(frame: .zero)
        wantsLayer = true
        layerContentsRedrawPolicy = .never
        layer?.isOpaque = true
        #if !LINGXIA_NO_WEBVIEW
        addSubview(webContainer)
        #endif
        addSubview(metalView)
        registerFileDrops()
        NSWorkspace.shared.notificationCenter.addObserver(
            self, selector: #selector(accessibilityChanged),
            name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
    }

    @objc private func accessibilityChanged() {
        report()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is unavailable") }

    override var isFlipped: Bool { true }

    override func layout() {
        super.layout()
        applyViewport()
        #if !LINGXIA_NO_WEBVIEW
        webContainer.frame = bounds
        #endif
        metalView.frame = bounds
        if let cover, let surface = metalView.layer { cover.frame = surface.bounds }
        layoutRecovery()
        report()
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        // While it waits for its reveal the page on screen is the one beneath it.
        guard !isHiddenOrHasHiddenAncestor, onRevealed == nil else { return nil }
        let local = superview.map { convert(point, from: $0) } ?? point
        guard bounds.contains(local) else { return nil }
        if let panel = recoveryPanel, !panel.isHidden,
           let hit = panel.hitTest(convert(local, to: panel.superview)) {
            return hit
        }
        #if !LINGXIA_NO_WEBVIEW
        if hasWebViews, !gpuPageInputBlocked(token) {
            let webId = gpuPageWebViewAt(token, Float(local.x), Float(local.y)).toString()
            if !webId.isEmpty, let wv = webContainer.webView(for: webId) {
                let wvSuper = convert(local, to: wv.superview)
                return wv.hitTest(wvSuper) ?? wv
            }
        }
        #endif
        return self
    }

    func syncWebViews(_ json: String) {
        #if !LINGXIA_NO_WEBVIEW
        let hasWeb = webContainer.sync(json: json)
        #else
        let hasWeb = false
        #endif
        let opaque = !hasWeb && !seeThrough
        if metalView.layer?.isOpaque != opaque {
            metalView.layer?.isOpaque = opaque
        }
        paintCanvas()
    }

    /// The surface shows the page's canvas until its first frame, not black; with web views
    /// mounted it stays clear, since their holes must show through.
    private func paintCanvas() {
        let canvas = hasWebViews || seeThrough ? nil : chrome?.canvas.cgColor
        if metalView.layer?.backgroundColor != canvas {
            metalView.layer?.backgroundColor = canvas
        }
    }

    // A panel mounts its page hidden and shows it later; AppKit reports that only here.
    override func viewDidHide() {
        super.viewDidHide()
        middlePress.end()
        gpuPageSetVisible(token, false)
        cpuPresenter.setHidden(true)
    }

    override func viewDidUnhide() {
        super.viewDidUnhide()
        let visible = window != nil && !isHiddenOrHasHiddenAncestor
        gpuPageSetVisible(token, visible)
        if visible {
            let reclaimed = cpuPresenter.setHidden(false)
            if reclaimed || cpuNeedsRedraw { loseCpuFrame() }
        }
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        NotificationCenter.default.removeObserver(self)
        if let spaceMonitor {
            NSEvent.removeMonitor(spaceMonitor)
            self.spaceMonitor = nil
        }
        // A requested frame still comes, on the new window's display or none.
        var pending = false
        if #available(macOS 14.0, *), let link = vsyncLink as? CADisplayLink {
            pending = !link.isPaused
            link.invalidate()
        }
        vsyncLink = nil
        if pending, !requestVsync() { gpuPageVsync(token) }
        // Left the window: keep the surface, trimmed, under a snapshot of the last frame. The
        // retention policy releases it if the page is not kept.
        if window == nil {
            if keepsPresenterHidden {
                stopWatchingPanel()
                keepsPresenterHidden = false
            }
            middlePress.end()
            dropSchemeFade()
            cpuPresenter.setHidden(true)
        }
        if window == nil, attached {
            coverWithLastFrame()
            coverArmed = false
            gpuPageTrim(token)
        }
        if let window {
            let center = NotificationCenter.default
            let update = #selector(visibilityChanged)
            center.addObserver(self, selector: update, name: NSWindow.didChangeOcclusionStateNotification, object: window)
            center.addObserver(self, selector: update, name: NSWindow.didMiniaturizeNotification, object: window)
            center.addObserver(self, selector: update, name: NSWindow.didDeminiaturizeNotification, object: window)
            center.addObserver(self, selector: update, name: NSApplication.didHideNotification, object: nil)
            center.addObserver(self, selector: update, name: NSApplication.didUnhideNotification, object: nil)
            let focus = #selector(windowFocusChanged)
            center.addObserver(self, selector: focus, name: NSWindow.didBecomeKeyNotification, object: window)
            center.addObserver(self, selector: focus, name: NSWindow.didResignKeyNotification, object: window)
            let end = #selector(interruptSpace)
            center.addObserver(self, selector: end, name: NSMenu.didBeginTrackingNotification, object: nil)
            center.addObserver(self, selector: end, name: NSWindow.willBeginSheetNotification, object: window)
            // Cmd can keep keyUp from the responder, and focus can move during the hold.
            spaceMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyUp) { [weak self] event in
                if event.keyCode == 49 {
                    MainActor.assumeIsolated { self?.releaseSpace() }
                }
                return event
            }
            let region = #selector(regionChanged(_:))
            center.addObserver(self, selector: region, name: .NSSystemTimeZoneDidChange, object: nil)
            center.addObserver(self, selector: region, name: NSLocale.currentLocaleDidChangeNotification, object: nil)
        }
        report()
        gpuPageSetVisible(token, window != nil && !isHiddenOrHasHiddenAncestor)
        visibilityChanged()
        armCover()
        takeKeysIfUnclaimed()
    }

    /// A page of CPU frames needs no copy: its layer keeps the last one.
    private func coverWithLastFrame() {
        guard cover == nil, !cpuPresenter.hasPresented, let surface = metalView.layer else { return }
        cover = makeCover(over: surface)
    }

    @objc private func regionChanged(_ note: Notification) {
        if note.name == .NSSystemTimeZoneDidChange {
            NSTimeZone.resetSystemTimeZone()
        }
        report()
    }

    /// Back on screen with a cover: the next frame at the current size takes its place.
    private func armCover() {
        guard cover != nil, !coverArmed, attached, window != nil else { return }
        coverArmed = true
        gpuPageCover(token)
    }

    func uncover() {
        Self.dropCover(cover)
        cover = nil
        coverArmed = false
        endSchemeFade()
    }

    /// Under the page it replaces until the core reveals it; then `then` retires that page.
    private var onRevealed: (@MainActor () -> Void)?
    private(set) var revealsBlank = true

    /// Render, covered by the page it replaces, until there is a frame to open on (on a first
    /// visit, one that is not a busy skeleton). Covered, not transparent: a layer at alpha 0
    /// is not composited, so its frames would never present. The core gives up on a page that
    /// takes too long and reveals it without a frame, which `orBlank` leaves out.
    func reveal(orBlank: Bool = true, then: @escaping @MainActor () -> Void) {
        onRevealed = then
        revealsBlank = orBlank
        // The core may answer at once, re-entering `revealed` from this call.
        gpuPageReveal(token, !cpuFrameLost)
    }

    func revealed(blank: Bool) {
        guard let then = onRevealed, revealsBlank || !blank else { return }
        onRevealed = nil
        // Off this call stack: the core is still inside its reveal.
        DispatchQueue.main.async { then() }
    }

    /// A page taken away before its reveal has nothing to retire.
    func cancelReveal() {
        onRevealed = nil
    }

    /// Keys reach the page without a click when nothing else in the key window holds them: a
    /// page shown where the last one was, or a window that comes forward. A focused sidebar,
    /// address field or terminal keeps them.
    private func takeKeysIfUnclaimed() {
        guard let window, window.isKeyWindow, !isHiddenOrHasHiddenAncestor,
              window.firstResponder === window
        else { return }
        window.makeFirstResponder(self)
    }

    /// Off screen and not kept: drop the layer's drawables; the next attach sizes the layer
    /// again. Setting `contents` on a CAMetalLayer stops it showing presented drawables.
    func releaseSurface() {
        guard window == nil, let layer = metalView.layer as? CAMetalLayer else { return }
        if attached {
            attached = false
            gpuPageSuspend(token)
        }
        uncover()
        cpuPresenter.release(layer: layer)
        layer.drawableSize = CGSize(width: 1, height: 1)
    }

    /// Drops the CPU frame of an overlay whose window was ordered out, and the pixels kept to
    /// draw the next. On the GPU the presenter keeps its surface for the next item.
    func trimHiddenOverlay() {
        guard cpuPresenter.hasPresented || showsCpuImage else { return }
        cpuNeedsRedraw = true
        cpuPresenter.release(layer: metalView.layer)
        gpuPageTrim(token)
    }

    private func loseCpuFrame() {
        cpuNeedsRedraw = false
        cpuFrameLost = true
        gpuPageFrameLost(token)
    }

    /// An overlay's window was ordered in, or its parent's occlusion changed.
    func overlayVisibilityChanged() {
        visibilityChanged()
    }

    /// A covered window's page keeps building frames for captures; a minimized, ordered-out or
    /// hidden window releases its presenter.
    @objc private func visibilityChanged() {
        guard let window else { return }
        let shown = window.isVisible && !window.isMiniaturized && !NSApp.isHidden
        // An occluded window's page builds its frames and presents none. An overlay is a child
        // window above its parent: it is as covered as the parent is, and AppKit does not tell
        // it when that changes.
        let occluded = (seeThrough ? window.parent ?? window : window).occlusionState
        let visible = shown && occluded.contains(.visible)
        // A frame asked of a display link that has just stopped comes now instead.
        if !visible, #available(macOS 14.0, *), let link = vsyncLink as? CADisplayLink, !link.isPaused {
            link.isPaused = true
            gpuPageVsync(token)
        }
        gpuPageWindowVisible(token, visible)
        if !shown {
            cpuPresenter.setHidden(true)
        } else {
            let reclaimed = cpuPresenter.setOccluded(!visible)
            if reclaimed || cpuNeedsRedraw { loseCpuFrame() }
        }
        if !shown, attached, !keepsPresenterHidden {
            // Shown again, the page shows this until its new surface presents.
            coverWithLastFrame()
            coverArmed = false
            attached = false
            gpuPageSuspend(token)
        } else if shown, !attached {
            report()
        }
    }

    @objc private func windowFocusChanged() {
        let focused = window?.isKeyWindow ?? false
        if !focused {
            endWaitingSpace()
            middlePress.end()
        }
        gpuPageWindowFocus(token, focused)
        ime.updateCaret()
        takeKeysIfUnclaimed()
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        report()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        report()
    }

    /// The core refuses a page longer than this many pixels (`VIEW_VIEWPORT`).
    private static let longestSide: CGFloat = 8192

    fileprivate func report() {
        guard !GpuPages.changesDevice else { return }
        guard let window, bounds.width > 0, bounds.height > 0 else { return }
        let presentable = !window.isMiniaturized && !NSApp.isHidden
        let scale = pixelScale
        // A desktop window the Runner hid keeps its size while a phone's pixel ratio applies: too
        // large for a page. It is measured again on the way back, with the desktop's ratio.
        if !window.isVisible, max(bounds.width, bounds.height) * scale > Self.longestSide { return }
        let insets = simulation?.safeArea ?? safeAreaInsets
        // The lxapp's chosen scheme, as its WebView pages get it; a float's own window
        // does not carry the main window's appearance.
        let appId = gpuPageInfo(token).app_id.toString()
        let dark = appId.isEmpty
            ? effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
            : WebViewManager.resolvedDarkAppearance(appId: appId)
        let live = liveScale
        gpuPageRaster(token, live == scale ? 0 : Float(live))
        gpuPageSetSimulatedHinge(token, ignoresSimulation ? "" : localSimulatedHingeJSON(in: window))
        gpuPageSetSimulatedDevice(token, ignoresSimulation ? "" : GpuPages.simulatedHardware ?? "")
        gpuPageSetReduceTransparency(NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency)
        gpuPageMeasured(
            token,
            UInt32((bounds.width * scale).rounded()),
            UInt32((bounds.height * scale).rounded()),
            Float(scale),
            dark,
            Float(insets.top * scale),
            Float(insets.right * scale),
            Float(insets.bottom * scale),
            Float(insets.left * scale),
            Float((simulation?.chromeTop ?? 0) * scale),
            Float((simulation?.chromeBottom ?? 0) * scale),
            0,
            Locale.preferredLanguages.first ?? "en",
            NSWorkspace.shared.accessibilityDisplayShouldReduceMotion,
            (ignoresSimulation ? nil : GpuPages.simulatedHighContrast)
                ?? NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast,
            ignoresSimulation ? RustVec<Float>() : Self.textScale(),
            GpuPageView.hourCycle(),
            UInt8(Calendar.current.firstWeekday),
            TimeZone.autoupdatingCurrent.identifier,
            simulatedTabBar(scale: scale)
        )
        fitContents(width: (bounds.width * live).rounded())
        if !attached, presentable {
            attached = true
            gpuPageAttach(
                token,
                UInt(bitPattern: Unmanaged.passUnretained(metalView).toOpaque()),
                UInt32((bounds.width * live).rounded()),
                UInt32((bounds.height * live).rounded())
            )
        }
        armCover()
    }

    /// Project the Runner's screen-space hinge into this page's local logical coordinates.
    /// A zero-thickness crease still intersects the page it runs through.
    private func localSimulatedHingeJSON(in window: NSWindow) -> String {
        guard let hinge = GpuPages.parsedSimulatedHinge else { return "" }
        // A simulated phone page is the whole simulated screen, in the device's points.
        if simulation != nil {
            return GpuPages.simulatedHinge ?? ""
        }
        guard let contentView = window.contentView, bounds.width > 0, bounds.height > 0 else { return "" }
        let frame = convert(bounds, to: contentView)
        // Screen space starts below the Runner's top accessory; AppKit's content view is bottom-up.
        let top = (contentView.isFlipped ? frame.minY : contentView.bounds.height - frame.maxY)
            - GpuPages.simulatedScreenTopInset
        let left = frame.minX
        // Window points to page points (equal unless the view's bounds are scaled).
        let sx = Double(bounds.width / max(frame.width, 1))
        let sy = Double(bounds.height / max(frame.height, 1))
        let x0 = max(0, (hinge.x - Double(left)) * sx)
        let y0 = max(0, (hinge.y - Double(top)) * sy)
        let x1 = min(Double(bounds.width), (hinge.x + hinge.width - Double(left)) * sx)
        let y1 = min(Double(bounds.height), (hinge.y + hinge.height - Double(top)) * sy)
        let vertical = hinge.orientation == "vertical"
        // Strictly inside along the crease's thin axis; a thin crease on the page's edge is not across it.
        guard x1 >= x0, y1 >= y0,
              vertical ? (x0 < Double(bounds.width) && x1 > 0) : (y0 < Double(bounds.height) && y1 > 0),
              vertical ? y1 > y0 : x1 > x0
        else { return "" }
        let projected = GpuPages.SimulatedHinge(
            x: x0, y: y0, width: x1 - x0, height: y1 - y0,
            orientation: hinge.orientation, posture: hinge.posture)
        guard let data = try? JSONEncoder().encode(projected),
              let json = String(data: data, encoding: .utf8)
        else { return "" }
        return json
    }

    override func setFrameOrigin(_ newOrigin: NSPoint) {
        super.setFrameOrigin(newOrigin)
        // A page moved beside a resized sidebar or aside crosses the crease elsewhere.
        if GpuPages.parsedSimulatedHinge != nil { report() }
    }

    /// Shows a frame `width` pixels wide across the layer, whichever space AppKit keeps the
    /// layer of a view with scaled bounds in.
    private func fitContents(width: CGFloat) {
        guard let layer = metalView.layer, layer.bounds.width > 0 else { return }
        layer.contentsScale = width / layer.bounds.width
    }

    /// A simulated phone's bottom bar: its capsule, or the strip it covers; empty without one.
    private func simulatedTabBar(scale: CGFloat) -> RustVec<Float> {
        let shape = RustVec<Float>()
        let bottom = simulation?.chromeBottom ?? 0
        guard bottom > 0 else { return shape }
        var values = [0, bounds.height - bottom, bounds.width, bottom, 0]
        if let tabCapsule {
            let rects = [tabCapsule.layout.frame(in: bounds.size), tabCapsule.pill].compactMap { $0 }
                .map { [$0.minX, $0.minY, $0.width, $0.height] }
            values = rects[0] + [rects[0][3] / 2] + rects.dropFirst().joined()
            // Under a dialog the bar is off the screen: without a shape the page draws a strip.
            if topLayerOpen { values[1] = bounds.height * 2 }
        }
        for value in values { shape.push(value: Float(value * scale)) }
        return shape
    }

    /// The simulated device's text size as `[authored, shown]` rows; empty at the Mac's own,
    /// which has no system text size.
    private static func textScale() -> RustVec<Float> {
        let rows = RustVec<Float>()
        if let scale = GpuPages.simulatedTextScale, scale != 1 {
            for value in [0, 0, 16384, 16384 * Float(scale)] { rows.push(value: value) }
        }
        return rows
    }

    /// Calls `gpuPageVsync` on the next refresh of this view's display.
    func requestVsync() -> Bool {
        // An occluded window's display link stops; its frames still complete on the posted path.
        guard #available(macOS 14.0, *), let window, window.occlusionState.contains(.visible)
        else { return false }
        let link: CADisplayLink
        if let existing = vsyncLink as? CADisplayLink {
            link = existing
        } else {
            link = displayLink(target: GpuVsyncTarget(self), selector: #selector(GpuVsyncTarget.tick(_:)))
            link.add(to: .main, forMode: .common)
            vsyncLink = link
        }
        link.isPaused = false
        return true
    }

    @available(macOS 14.0, *)
    fileprivate func vsync(_ link: CADisplayLink) {
        link.isPaused = true
        // targetTimestamp shares CACurrentMediaTime's clock.
        let presentIn = (link.targetTimestamp - CACurrentMediaTime()) * 1_000_000
        let interval = max(0, link.targetTimestamp - link.timestamp) * 1_000_000
        gpuPageVsyncAt(token, Int64(presentIn.rounded()), UInt64(interval.rounded()))
    }

    // MARK: Mouse

    private var longPress: Timer?
    private var middlePress = GpuMiddlePress()
    private var middleDown: Bool { middlePress.down }
    /// The press in flight is a tablet's stylus: its later events may not say so.
    private var penDown = false
    /// AppKit's drag threshold, in points.
    private static let slopPoints: CGFloat = 3

    @discardableResult
    private func send(_ phase: UInt8, _ event: NSEvent, middle: Bool = false) -> Bool {
        gpuPageInputAge(token, Self.inputAge(event))
        let point = convert(event.locationInWindow, from: nil)
        let scale = pixelScale
        let pen = !middle && penDown
        // The middle button has its own id, so a pen cannot replace its drag.
        return gpuPagePointer(
            token, phase, middle ? 1 : 0, pen ? 1 : 2, middle, Float(point.x * scale), Float(point.y * scale),
            pen ? Float(event.pressure) : -1, Self.modifierBits(event.modifierFlags),
            Float(Self.slopPoints * zoomOut * scale), 0, 0, .greatestFiniteMagnitude,
            max(0, CACurrentMediaTime() - event.timestamp) * 1000)
    }

    /// The core's modifier bits: 1 shift, 2 option, 4 command, 8 control.
    static func modifierBits(_ flags: NSEvent.ModifierFlags) -> UInt8 {
        var bits: UInt8 = 0
        if flags.contains(.shift) { bits |= 1 }
        if flags.contains(.option) { bits |= 2 }
        if flags.contains(.command) { bits |= 4 }
        if flags.contains(.control) { bits |= 8 }
        return bits
    }

    /// NSEvent timestamps share CACurrentMediaTime's clock (time since boot).
    private static func inputAge(_ event: NSEvent) -> UInt64 {
        UInt64(max(0, CACurrentMediaTime() - event.timestamp) * 1_000_000)
    }

    private func pixels(_ event: NSEvent, clampedToBounds: Bool = false) -> (Float, Float) {
        var point = convert(event.locationInWindow, from: nil)
        if clampedToBounds {
            point.x = min(max(point.x, bounds.minX), bounds.maxX)
            point.y = min(max(point.y, bounds.minY), bounds.maxY)
        }
        let scale = pixelScale
        return (Float(point.x * scale), Float(point.y * scale))
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(
            rect: .zero,
            options: [.mouseMoved, .mouseEnteredAndExited, .cursorUpdate, .activeInKeyWindow, .inVisibleRect],
            owner: self))
    }

    override func cursorUpdate(with event: NSEvent) {
        if let pointerCursor { pointerCursor.set() } else { super.cursorUpdate(with: event) }
    }

    func showCursor(_ name: String) {
        pointerCursor = Self.cursor(named: name)
        pointerCursor?.set()
    }

    private static func cursor(named name: String) -> NSCursor? {
        switch name {
        case "default": return .arrow
        case "pointer": return .pointingHand
        case "text": return .iBeam
        case "grab": return .openHand
        case "grabbing": return .closedHand
        case "crosshair": return .crosshair
        case "col-resize":
            if #available(macOS 15.0, *) { return .columnResize }
            return .resizeLeftRight
        case "row-resize":
            if #available(macOS 15.0, *) { return .rowResize }
            return .resizeUpDown
        default: return nil
        }
    }

    private func endLostMiddle(_ event: NSEvent, press: Bool = false) {
        if (press && middlePress.yielded()) || middlePress.lost(buttons: NSEvent.pressedMouseButtons) {
            send(3, event, middle: true)
        }
    }

    override func mouseMoved(with event: NSEvent) {
        endLostMiddle(event)
        let (x, y) = pixels(event)
        gpuPageHover(token, true, x, y)
    }

    override func mouseExited(with event: NSEvent) {
        gpuPageHover(token, false, 0, 0)
    }

    override func scrollWheel(with event: NSEvent) {
        if gpuPageInputBlocked(token) { return super.scrollWheel(with: event) }
        if let refresh = lxPullToRefreshController {
            // Clamped into the page: one the pull strip above it passes on lies outside it,
            // where no scroller would say the page is scrolled.
            let (x, y) = pixels(event, clampedToBounds: true)
            refresh.setAtTop(!gpuPageCanScrollVertically(token, x, y, -1))
            refresh.refreshEnabledFlag()
            if refresh.handleScrollWheel(event) { return }
        }
        let (x, y) = pixels(event)
        // Deltas are window points.
        let scale = Float(pixelScale * zoomOut)
        let precise = event.hasPreciseScrollingDeltas
        let unit: Float = precise ? scale : 1
        let phase: UInt8
        if !event.momentumPhase.isEmpty {
            phase = event.momentumPhase.contains(.ended) ? 3 : 4
        } else if event.phase.contains(.began) || event.phase.contains(.mayBegin) {
            phase = 1
        } else if event.phase.contains(.changed) {
            phase = 2
        } else if event.phase.contains(.ended) || event.phase.contains(.cancelled) {
            phase = 3
        } else {
            phase = 0
        }
        gpuPageInputAge(token, Self.inputAge(event))
        if !gpuPageWheel(
            token, x, y, Float(event.scrollingDeltaX) * unit, Float(event.scrollingDeltaY) * unit,
            precise, phase, Self.modifierBits(event.modifierFlags))
        {
            super.scrollWheel(with: event)
        }
    }

    /// A trackpad pinch; smart magnify (two-finger double tap) is left to the system.
    override func magnify(with event: NSEvent) {
        if gpuPageInputBlocked(token) { return super.magnify(with: event) }
        let phase: UInt8
        if event.phase.contains(.began) || event.phase.contains(.mayBegin) {
            phase = 1
        } else if event.phase.contains(.ended) || event.phase.contains(.cancelled) {
            phase = 3
        } else {
            phase = 2
        }
        let (x, y) = pixels(event)
        gpuPageInputAge(token, Self.inputAge(event))
        if !gpuPageMagnify(token, x, y, Float(1 + event.magnification), phase) {
            super.magnify(with: event)
        }
    }

    /// A trackpad pinch from automation at a view point: AppKit has no public synthetic
    /// magnify event. Phase 1 began, 2 changed, 3 ended.
    @objc func automationMagnify(_ scale: Double, phase: Int, x: Double, y: Double) -> Bool {
        if gpuPageInputBlocked(token) { return false }
        let pixels = Double(pixelScale)
        _ = gpuPageMagnify(token, Float(x * pixels), Float(y * pixels), Float(scale), UInt8(phase))
        return true
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    /// The page takes every press; a drag on it never moves a window that moves by its background (the Runner's).
    override var mouseDownCanMoveWindow: Bool { false }
    /// Automation's press never raises the window, not even for the moment `deliverKeepingPlace`
    /// would take to put it back; a person's click does.
    override func shouldDelayWindowOrdering(for event: NSEvent) -> Bool {
        event.isInjected || super.shouldDelayWindowOrdering(for: event)
    }
    override func mouseDown(with event: NSEvent) {
        endLostMiddle(event, press: true)
        if middleDown && event.subtype != .tabletPoint { return }
        if event.isInjected {
            // This holds back the key status that comes with the press as well.
            NSApp.preventWindowOrdering()
            if let window, window.canBecomeKey { window.makeKey() }
        }
        if gpuPageInputBlocked(token) { return super.mouseDown(with: event) }
        penDown = event.subtype == .tabletPoint
        send(0, event)
    }

    // MARK: Keyboard

    override var acceptsFirstResponder: Bool { true }

    /// Focus that arrives by Tab walks into the page; a click only takes it.
    override func becomeFirstResponder() -> Bool {
        if let event = NSApp.currentEvent, event.type == .keyDown, event.keyCode == 48 {
            gpuPageFocus(token, true, event.modifierFlags.contains(.shift))
        }
        return true
    }

    override func resignFirstResponder() -> Bool {
        gpuPageFocus(token, false, false)
        if ime.isActive { ime.clear(blur: true) }
        ime.keyUp(nil)
        return true
    }

    @objc private func interruptSpace() {
        _ = heldSpace(2, false, 0)
        endWaitingSpace()
    }

    // A down still in the queue needs an end there too, even if the menu eats keyUp.
    private func endWaitingSpace() {
        guard spaceDown, ime.waits else { return }
        ime.keyUp(49) { [weak self] in _ = self?.heldSpace(2, false, 0) }
    }

    private func releaseSpace() {
        guard spaceDown else { return }
        spaceDown = false
        ime.keyUp(49) { [weak self] in
            guard let self, self.spaceTaken else { return }
            self.spaceTaken = false
            _ = self.heldSpace(1, false, 0)
        }
    }

    override func keyUp(with event: NSEvent) {
        if event.keyCode == 49 { releaseSpace() } else { ime.keyUp(Int(event.keyCode)) }
        super.keyUp(with: event)
    }

    override func keyDown(with event: NSEvent) {
        if gpuPageInputBlocked(token) { return super.keyDown(with: event) }
        if event.keyCode == 49 { spaceDown = true }
        let waits = ime.waits && ime.hold(key: Int(event.keyCode), repeats: event.isARepeat) { [weak self] in
            // Another view may have the keyboard by then.
            if let self, self.window?.firstResponder === self { self.press(event) }
        }
        if waits { return }
        press(event)
    }

    /// An editing command is an entry of the Edit menu too, which is asked after this view: a grayed
    /// one would swallow the key.
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard window?.firstResponder === self, let chord = Self.chordCode(event), !gpuPageInputBlocked(token) else {
            return super.performKeyEquivalent(with: event)
        }
        let history = chord == Self.historyChord(undo: true) || chord == Self.historyChord(undo: false)
        let copies = chord == Self.copyChord || chord == Self.cutChord
        guard history || copies, ime.waits || ime.editor != nil || (history && bindsKey(chord)) else {
            return super.performKeyEquivalent(with: event)
        }
        keyDown(with: event)
        return true
    }

    /// `offered`: the page heard the key in its editor and let it pass.
    func press(_ event: NSEvent, offered: Bool = false) {
        if event.keyCode == 49 {
            if !event.isARepeat { spaceTaken = false }
            if spaceTaken, !hasMarkedText(), heldSpace(0, true, Self.modifierBits(event.modifierFlags)) { return }
        }
        if editorKeyDown(event, offered: offered) { return }
        // A chord the page's `useKeyCommand` binds; menu key equivalents came first.
        if let chord = Self.chordCode(event) ?? Self.arrowChordCode(event) ?? Self.returnChordCode(event, editing: false) {
            if !gpuPageKey(token, chord, false, event.isARepeat) { super.keyDown(with: event) }
            return
        }
        let key: Int64? = switch event.keyCode {
        case 48: 0
        case 126: 1
        case 125: 2
        case 123: 3
        case 124: 4
        case 115: 5
        case 119: 6
        case 36, 76: 7
        case 53: 8
        case 116: 9
        case 121: 10
        case 49: 11
        // A PC keyboard's Menu key (kVK_ContextualMenu).
        case 110: 14
        // A printable character reaches the View's pickers (time digits, a select's type-ahead).
        default: event.charactersIgnoringModifiers?.unicodeScalars.first.map { 0x1_0000 + Int64($0.value) }
        }
        let plain = event.modifierFlags.isDisjoint(with: [.command, .control, .option])
        // Command or Control with Home or End reaches a grid's ends.
        let chord = (key == 5 || key == 6)
            && !event.modifierFlags.isDisjoint(with: [.command, .control])
            && !event.modifierFlags.contains(.option)
        guard let key, plain || chord, !gpuPageInputBlocked(token),
              gpuPageKey(token, chord ? key + 10 : key, event.modifierFlags.contains(.shift), event.isARepeat)
        else {
            // Backspace is Back: what lies over the page goes before the page does, and a key held
            // down goes one step.
            if event.keyCode == 51,
               event.modifierFlags.isDisjoint(with: [.shift, .command, .control, .option]),
               event.isARepeat || gpuPageCloseRequest(token) { return }
            return super.keyDown(with: event)
        }
    }

    override func otherMouseDown(with event: NSEvent) {
        endLostMiddle(event, press: true)
        if event.buttonNumber == 2 {
            // One button cannot go down twice: the first press was let go unheard.
            if middleDown {
                middlePress.end()
                send(3, event, middle: true)
            }
            if !gpuPageInputBlocked(token), send(0, event, middle: true) {
                return middlePress.began(injected: event.isInjected)
            }
        }
        if !middleDown { super.otherMouseDown(with: event) }
    }

    override func otherMouseDragged(with event: NSEvent) {
        guard middleDown else { return super.otherMouseDragged(with: event) }
        send(1, event, middle: true)
    }

    override func otherMouseUp(with event: NSEvent) {
        guard event.buttonNumber == 2, middleDown else { return super.otherMouseUp(with: event) }
        middlePress.end()
        send(2, event, middle: true)
    }

    override func mouseDragged(with event: NSEvent) {
        // Both buttons down: AppKit may report the middle drag's moves as the left one's.
        send(1, event, middle: middleDown && event.subtype != .tabletPoint)
    }
    override func mouseUp(with event: NSEvent) {
        if middleDown && !penDown { return }
        if event.clickCount == 2 {
            let (x, y) = pixels(event)
            gpuPageSelectWordAt(token, x, y)
        }
        send(2, event)
        penDown = false
    }

    override func rightMouseDown(with event: NSEvent) {
        endLostMiddle(event, press: true)
        if middleDown { return }
        let (x, y) = pixels(event)
        if gpuPageInputBlocked(token) || !gpuPageContextMenu(token, x, y) { super.rightMouseDown(with: event) }
    }

    func armLongPress() {
        longPress?.invalidate()
        longPress = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.longPress = nil
                gpuPageLongPress(self.token)
            }
        }
    }

    func cancelLongPress() {
        longPress?.invalidate()
        longPress = nil
    }

    // MARK: Feedback

    /// Press and focus-ring layers over the frame, made on first use.
    private var highlights: [GpuHighlightLayer] = []

    func feedback(ring: Bool, rects: UnsafeBufferPointer<Float>, argb: UInt32, width: Float) {
        if highlights.isEmpty {
            if rects.isEmpty { return }
            highlights = [GpuHighlightLayer(), GpuHighlightLayer()]
            highlights.forEach { metalView.layer!.addSublayer($0) }
        }
        let highlight = highlights[ring ? 1 : 0]
        highlight.frame = bounds
        highlight.contentsScale = liveScale
        highlight.update(rects: rects, argb: argb, ringWidth: width)
    }

    func drawFeedback(in context: CGContext) {
        for highlight in highlights where !highlight.isHidden { highlight.draw(in: context) }
    }

    /// `pixels` are `area` of a `width` × `height` frame, see `GpuCpuSurfacePresenter.present`.
    func show(
        pixels: UnsafeRawPointer, length: Int, area: GpuCpuSurfacePresenter.Area,
        width: Int, height: Int
    ) -> Bool {
        guard let layer = metalView.layer else { return false }
        fitContents(width: CGFloat(width))
        if cpuPresenter.present(
            pixels: pixels, length: length, area: area, width: width, height: height, on: layer)
        {
            cpuNeedsRedraw = false
            cpuFrameLost = false
            showsCpuImage = false
            // A page off screen still draws the frame it returns to.
            if window == nil || isHiddenOrHasHiddenAncestor { cpuPresenter.setHidden(true) }
            return true
        }
        // A partial frame is not a picture by itself.
        guard width > 0, height > 0, length == width * height * 4,
              let provider = CGDataProvider(data: Data(bytes: pixels, count: length) as CFData),
              let image = CGImage(
                  width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
                  bytesPerRow: width * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                  bitmapInfo: CGBitmapInfo(
                      rawValue: CGBitmapInfo.byteOrder32Little.rawValue
                          | CGImageAlphaInfo.premultipliedFirst.rawValue),
                  provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
        else { return false }
        layer.contents = image
        showsCpuImage = true
        cpuNeedsRedraw = false
        cpuFrameLost = false
        return true
    }
}

/// Colours for the host chrome around a GPU page, chosen by the core from its palette.
struct GpuHostChrome {
    /// Posted on the main thread with the page view as object.
    static let changed = Notification.Name("LingXiaGpuHostChromeChanged")
    let canvas: NSColor
    let bar: NSColor
    let barLine: NSColor
    let content: NSColor
    let contentMuted: NSColor
    let accent: NSColor
    let dark: Bool
}

/// Host screenshots reach this through the Objective-C runtime, so the capture code needs
/// no link-time dependency on the SDK.
@MainActor
@objc(LingXiaGpuCapture)
public final class GpuCapture: NSObject {
    @objc(overlayContentView:into:)
    public static func overlay(_ contentView: NSView, into rep: NSBitmapImageRep) -> String? {
        GpuPages.overlay(contentView, into: rep)
    }
}

/// A display link retains its target; this keeps it from retaining the view.
@MainActor
private final class GpuVsyncTarget: NSObject {
    weak var view: GpuPageView?
    init(_ view: GpuPageView) { self.view = view }
    @available(macOS 14.0, *)
    @objc func tick(_ link: CADisplayLink) { view?.vsync(link) }
}

extension GpuPageView: PullRefreshPage {
    private var info: GpuPageInfo { gpuPageInfo(token) }
    var refreshAppId: String? { info.app_id.toString().nilIfEmpty }
    var refreshPath: String? { info.path.toString().nilIfEmpty }
    var refreshWebTag: String? { info.webtag.toString().nilIfEmpty }
    var refreshBackground: NSColor? { chrome?.canvas }
    @objc var automationAppId: String { info.app_id.toString() }
    @objc var automationPageInstanceId: String { info.page_instance_id.toString() }
    /// Whether this view shows the page `webtag` of `appId` on screen.
    @objc func automationShows(_ appId: String, webtag: String) -> Bool {
        window != nil && !isHiddenOrHasHiddenAncestor
            && refreshAppId == appId && refreshWebTag == webtag
    }
}

private extension String {
    var nilIfEmpty: String? { isEmpty ? nil : self }
}

/// GPU page views by token; Rust calls these on the main thread.
public enum GpuPages {
    @MainActor private static var views: [Int64: GpuPageView] = [:]

    @MainActor fileprivate static var changesDevice = false

    /// Changes the simulated device. Pages hear of it once, with the new pixel ratio and the new
    /// bounds: one of them with the old other can be larger than a page may be.
    @MainActor static func changeDevice(_ change: () -> Void) {
        guard !changesDevice else { return change() }
        changesDevice = true
        change()
        for view in views.values { view.window?.contentView?.layoutSubtreeIfNeeded() }
        changesDevice = false
        for view in views.values { view.report() }
    }

    /// The simulated device's pixels per point (the Runner): every page reports it and renders
    /// at it, so a page's pixels do not depend on the screen its window is on. Nil follows
    /// the window.
    @MainActor static var simulatedPixelRatio: CGFloat? {
        didSet {
            guard simulatedPixelRatio != oldValue else { return }
            for view in views.values { view.report() }
        }
    }

    /// What the simulated device's hardware is, as JSON: pages show glass when it would. Nil
    /// goes by the Mac's own.
    @MainActor static var simulatedHardware: String? {
        didSet {
            guard simulatedHardware != oldValue else { return }
            for view in views.values { view.report() }
        }
    }

    /// The simulated device's system text size, a factor of the default; nil is the Mac's.
    @MainActor static var simulatedTextScale: CGFloat? {
        didSet {
            guard simulatedTextScale != oldValue else { return }
            for view in views.values { view.report() }
        }
    }

    /// The simulated device's increased-contrast setting; nil follows the Mac's.
    @MainActor static var simulatedHighContrast: Bool? {
        didSet {
            guard simulatedHighContrast != oldValue else { return }
            for view in views.values { view.report() }
        }
    }

    /// The view already made for a page token; never creates one.
    @MainActor static func existingView(for token: Int64) -> GpuPageView? { views[token] }

    struct SimulatedHinge: Codable, Equatable {
        let x: Double
        let y: Double
        let width: Double
        let height: Double
        let orientation: String
        let posture: String
    }

    @MainActor fileprivate static var parsedSimulatedHinge: SimulatedHinge?

    /// Window points above the simulated screen in a Runner shell window (its device toolbar).
    @MainActor static var simulatedScreenTopInset: CGFloat = 0 {
        didSet {
            guard simulatedScreenTopInset != oldValue, parsedSimulatedHinge != nil else { return }
            for view in views.values { view.report() }
        }
    }

    /// The simulated foldable device's hinge JSON (Runner only); nil when flat/unfolded without crease.
    @MainActor static var simulatedHinge: String? {
        didSet {
            guard simulatedHinge != oldValue else { return }
            if let json = simulatedHinge,
               let data = json.data(using: .utf8),
               let parsed = try? JSONDecoder().decode(SimulatedHinge.self, from: data)
            {
                parsedSimulatedHinge = parsed
            } else {
                parsedSimulatedHinge = nil
            }
            for view in views.values { view.report() }
        }
    }

    /// The view for a page token, created on first use.
    @MainActor static func view(for token: Int64) -> GpuPageView {
        if let view = views[token] { return view }
        let view = GpuPageView(token: token)
        views[token] = view
        return view
    }

    /// Standalone native desktop GPU page view (e.g. Runner Inspector), unaffected by mobile simulation.
    @_spi(Runner) @MainActor public static func makeStandaloneView(token: Int64) -> NSView {
        let pageView = view(for: token)
        pageView.ignoresSimulation = true
        return pageView
    }

    /// Open a standalone Runner Inspector GPU page and return its token (0 if unavailable).
    @_spi(Runner) @MainActor public static func openInspectorToken() -> Int64 {
        gpuInspectorOpen()
    }

    /// Close a standalone Runner Inspector GPU page.
    @_spi(Runner) @MainActor public static func closeInspector(token: Int64) {
        gpuInspectorClose(token)
    }

    static func presentPixels(
        token: Int64, pixels: UInt, length: UInt,
        x0: UInt32, y0: UInt32, x1: UInt32, y1: UInt32, width: UInt32, height: UInt32
    ) -> Bool {
        MainActor.assumeIsolated {
            guard let view = views[token], let pointer = UnsafeRawPointer(bitPattern: pixels) else {
                return false
            }
            return view.show(
                pixels: pointer, length: Int(length),
                area: .init(x0: Int(x0), y0: Int(y0), x1: Int(x1), y1: Int(y1)),
                width: Int(width), height: Int(height))
        }
    }

    /// The lxapp's scheme changed: its pages measure again under a picture of the old scheme,
    /// which fades once each shows the new one. AppKit's own appearance change
    /// reaches a view before the runtime has resolved the scheme it should take.
    @MainActor static func schemeChanged(appId: String) {
        for view in views.values where view.refreshAppId == appId {
            if view.window?.isVisible == true { view.beginSchemeFade() }
            view.report()
        }
    }

    /// The GPU view showing the page `webtag` of `appId`.
    @MainActor static func view(appId: String, webtag: String) -> GpuPageView? {
        views.values.first { $0.refreshAppId == appId && $0.refreshWebTag == webtag }
    }

    static func armLongPress(token: Int64) {
        MainActor.assumeIsolated { views[token]?.armLongPress() }
    }

    static func cancelLongPress(token: Int64) {
        MainActor.assumeIsolated { views[token]?.cancelLongPress() }
    }

    /// A mouse release carries no velocity, so the page never asks a desktop view to fling.
    static func fling(token: Int64, region: RustStr, horizontal: Bool, velocity: Float) {}

    static func feedback(token: Int64, ring: Bool, shape: UInt, count: UInt, color: UInt32, width: Float) {
        MainActor.assumeIsolated {
            let rects = UnsafeBufferPointer(start: UnsafePointer<Float>(bitPattern: shape), count: Int(count))
            views[token]?.feedback(ring: ring, rects: rects, argb: color, width: width)
        }
    }

    /// A desktop window's sidebar and title bar are not page chrome: a dialog covers the page's
    /// own box. A simulated phone lifts its page above its bars.
    static func topLayer(token: Int64, modal: Bool) {
        MainActor.assumeIsolated { views[token]?.topLayerOpen = modal }
    }

    /// A desktop window has no system bars to hide; the full-screen layer covers the page's box.
    static func videoFullscreen(token: Int64, on: Bool) {}

    static func uncover(token: Int64) {
        MainActor.assumeIsolated { views[token]?.uncover() }
    }

    static func windowKey(token: Int64, key: RustStr) -> Bool {
        let key = key.toString()
        return MainActor.assumeIsolated { key == "Escape" && views[token]?.window?.closeFrontFloat(nil) == true }
    }

    static func revealed(token: Int64, hold: Bool) {
        MainActor.assumeIsolated { views[token]?.revealed(blank: hold) }
    }

    /// The desktop shell keeps its bars beside the page, never under its dialogs.
    static func chromeSnapshot(token: Int64, generation: UInt64) {}

    /// A desktop window has no back swipe or enclosing scroll view competing for the pointer.
    static func claim(token: Int64, exclusive: Bool) {}

    static func haptic(token: Int64) {
        MainActor.assumeIsolated { NSHapticFeedbackManager.defaultPerformer.perform(.generic, performanceTime: .now) }
    }

    static func copy(text: RustStr, html: RustStr) -> Bool {
        let (text, html) = (text.toString(), html.toString())
        return MainActor.assumeIsolated {
            let board = NSPasteboard.general
            board.clearContents()
            let written = board.setString(text, forType: .string)
            return html.isEmpty ? written : board.setString(GpuClipboardHtml.written(html), forType: .html) && written
        }
    }

    static func stopFling(token: Int64) {}

    static func imePresented(token: Int64, generation: UInt64, node: RustStr) {
        let node = node.toString()
        MainActor.assumeIsolated {
            guard let view = views[token] else { return }
            view.ime.presented(GpuPageView.decodeNode(node), ticket: view.ime.capture())
        }
    }

    static func imeFocus(token: Int64, generation: UInt64, node: RustStr, touch: Bool, x: Float, y: Float, word: Bool) {
        let node = node.toString()
        MainActor.assumeIsolated {
            guard let view = views[token], let node = GpuPageView.decodeNode(node) else { return }
            if touch {
                view.ime.touch(node, generation: generation, x: x, y: y, word: word)
            } else {
                view.ime.focus(node, generation: generation)
            }
        }
    }

    static func hostChrome(token: Int64, canvas: UInt32, bar: UInt32, bar_line barLine: UInt32, content: UInt32, content_muted contentMuted: UInt32, accent: UInt32, dark: Bool) {
        MainActor.assumeIsolated {
            guard let view = views[token] else { return }
            let color = { (argb: UInt32) in
                NSColor(srgbRed: CGFloat((argb >> 16) & 0xff) / 255, green: CGFloat((argb >> 8) & 0xff) / 255,
                        blue: CGFloat(argb & 0xff) / 255, alpha: CGFloat(argb >> 24) / 255)
            }
            view.chrome = GpuHostChrome(
                canvas: color(canvas), bar: color(bar), barLine: color(barLine), content: color(content),
                contentMuted: color(contentMuted), accent: color(accent), dark: dark)
        }
    }

    static func canPaste() -> Bool { true }

    static func textMenu(token: Int64, menu: RustStr) {
        let menu = menu.toString()
        MainActor.assumeIsolated { views[token]?.showTextMenu(menu) }
    }

    static func cursor(token: Int64, cursor: RustStr) {
        let name = cursor.toString()
        MainActor.assumeIsolated { views[token]?.showCursor(name) }
    }

    /// AppKit has no fields to save from: the page's editors are the core's own.
    static func autofillEnded(token: Int64) {}

    static func imeActivation(token: Int64) {
        MainActor.assumeIsolated {
            if let ime = views[token]?.ime, ime.isActive { ime.clear(blur: true) }
        }
    }

    static func imeHold(token: Int64, state: UInt8) {
        MainActor.assumeIsolated { views[token]?.ime.hold(state) }
    }

    static func imeKeyLeft(token: Int64) {
        MainActor.assumeIsolated { views[token]?.ime.keyLeft() }
    }

    static func imeReset(token: Int64) {
        MainActor.assumeIsolated { views[token]?.ime.reset() }
    }

    static func imeEdit(token: Int64, generation: UInt64, node: RustStr, replace: Bool, text: RustStr, start: Int32, end: Int32) -> UInt8 {
        let (node, text) = (node.toString(), text.toString())
        return MainActor.assumeIsolated {
            guard let view = views[token], let node = GpuPageView.decodeNode(node) else { return GpuIme.failed }
            return view.ime.edit(node, generation: generation, text: replace ? text : nil, start: Int(start), end: Int(end))
        }
    }

    static func inputReply(token: Int64, reply: UInt64, present: Bool, value: RustStr) {
        let value = value.toString()
        MainActor.assumeIsolated { views[token]?.inputReply(reply, value: present ? value : nil) }
    }

    static func accessibilityEvent(token: Int64, kind: UInt8, id: UInt32, text: RustStr) {
        let text = text.toString()
        MainActor.assumeIsolated { views[token]?.accessibilityEvent(kind: kind, id: id, text: text) }
    }

    static func recovery(token: Int64, message: Int32, action: Int32, covers: Bool, back: Bool, detail: RustStr) {
        let detail = detail.toString()
        MainActor.assumeIsolated { views[token]?.showRecovery(message: message, action: action, covers: covers, back: back, detail: detail) }
    }

    static func requestVsync(token: Int64) -> Bool {
        guard Thread.isMainThread else { return false }
        return MainActor.assumeIsolated { views[token]?.requestVsync() ?? false }
    }

    static func releaseSurface(token: Int64) {
        MainActor.assumeIsolated { views[token]?.releaseSurface() }
    }

    static func syncWebViews(token: Int64, mounts: RustStr) {
        let json = mounts.toString()
        MainActor.assumeIsolated { views[token]?.syncWebViews(json) }
    }

    static func pictureWebViews(token: Int64, web_ids: RustStr, scale: Float) {
        let ids = (try? JSONDecoder().decode([String].self, from: Data(web_ids.toString().utf8))) ?? []
        MainActor.assumeIsolated {
            guard let view = views[token] else { return }
            #if !LINGXIA_NO_WEBVIEW
            view.webContainer.picture(ids, scale: CGFloat(scale), backing: view.window?.backingScaleFactor ?? 1)
            #endif
        }
    }

    static func dispose(token: Int64) {
        MainActor.assumeIsolated {
            guard let view = views.removeValue(forKey: token) else { return }
            #if !LINGXIA_NO_WEBVIEW
            view.webContainer.clearAll()
            #endif
            view.removeFromSuperview()
            // Whatever still references the view must not keep its drawables alive with it.
            view.releaseSurface()
        }
    }

    /// Draw each GPU page of `contentView`'s window over its cached bitmap, at the page's frame.
    @MainActor static func overlay(_ contentView: NSView, into rep: NSBitmapImageRep) -> String? {
        #if !LINGXIA_NO_WEBVIEW
        // The view cache cannot read the web process's layers, even when it draws the chrome.
        @MainActor func showsWebContent(_ view: NSView) -> Bool {
            guard !view.isHidden, view.alphaValue > 0, !view.bounds.isEmpty else { return false }
            return view is WKWebView || view.subviews.contains { showsWebContent($0) }
        }
        if showsWebContent(contentView) { return "the view cache cannot capture web content" }
        #endif
        guard let context = NSGraphicsContext(bitmapImageRep: rep) else {
            return "the view cache has no drawing context"
        }
        NSGraphicsContext.saveGraphicsState()
        defer { NSGraphicsContext.restoreGraphicsState() }
        NSGraphicsContext.current = context
        for view in pagesBackToFront(in: contentView) {
            // Recovery chrome over the page is part of the window's own bitmap.
            guard !view.recoveryCovers, !view.bounds.isEmpty else { continue }
            guard let image = view.lastFrame() else { return "a visible GPU page has no frame" }
            let frame = view.convert(view.bounds, to: contentView)
            let rect = contentView.isFlipped
                ? CGRect(x: frame.minX, y: contentView.bounds.height - frame.maxY, width: frame.width, height: frame.height)
                : frame
            context.cgContext.draw(image, in: rect)
            // Press and focus feedback sit over the frame on screen, so in the capture too.
            let cg = context.cgContext
            cg.saveGState()
            cg.translateBy(x: rect.minX, y: rect.maxY)
            // Feedback is drawn in the page's points, which a simulated phone shows smaller.
            cg.scaleBy(x: rect.width / view.bounds.width, y: -rect.height / view.bounds.height)
            view.drawFeedback(in: cg)
            cg.restoreGState()
            drawViewsAbove(view, upTo: contentView)
        }
        guard GpuOverlays.capture(over: contentView, into: context.cgContext) else {
            return "a visible GPU overlay has no frame"
        }
        context.flushGraphics()
        return nil
    }

    /// The visible GPU pages under `view`, back to front: chrome redrawn over a page would
    /// erase a page in front of it that was drawn earlier.
    @MainActor static func pagesBackToFront(in view: NSView) -> [GpuPageView] {
        guard !view.isHidden else { return [] }
        return ((view as? GpuPageView).map { [$0] } ?? []) + view.subviews.flatMap { pagesBackToFront(in: $0) }
    }

    /// Chrome stacked over a page (a simulated device's bars) covers its frame on screen too.
    @MainActor private static func drawViewsAbove(_ view: NSView, upTo contentView: NSView) {
        var branch = view
        while branch !== contentView, let parent = branch.superview {
            for sibling in parent.subviews.drop(while: { $0 !== branch }).dropFirst()
            where !sibling.isHidden && sibling.alphaValue > 0 {
                guard let rep = sibling.bitmapImageRepForCachingDisplay(in: sibling.bounds) else { continue }
                sibling.cacheDisplay(in: sibling.bounds, to: rep)
                let frame = sibling.convert(sibling.bounds, to: contentView)
                let rect = contentView.isFlipped
                    ? CGRect(x: frame.minX, y: contentView.bounds.height - frame.maxY, width: frame.width, height: frame.height)
                    : frame
                rep.draw(in: rect, from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: false, hints: nil)
            }
            branch = parent
        }
    }

    /// The GPU page token of a page of the app, or 0 when it is not a GPU page.
    static func token(appId: String, sessionId: UInt64, pageInstanceId: String?) -> Int64 {
        pageBinding(appId, sessionId, pageInstanceId ?? "").gpu_token
    }
}
#endif
