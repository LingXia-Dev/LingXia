import Foundation
#if os(iOS)
import UIKit
import QuartzCore
import UniformTypeIdentifiers
import CLingXiaRustAPI

/// A GPU page's view. Rust owns the page; this view reports its measurements
/// and shows the frames Rust presents.
@MainActor
/// Lets the page's hand-off pan begin only for a web view that cannot scroll the drag, and
/// holds the web views' own scroll pans until it fails.
private final class GpuWebHandoffRule: NSObject, UIGestureRecognizerDelegate {
    weak var page: GpuPageView?

    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        guard let page else { return false }
        page.webHandoffStart = touch.location(in: page)
        return true
    }

    func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
        guard let page, let pan = recognizer as? UIPanGestureRecognizer,
              let start = page.webHandoffStart else { return false }
        return page.handsOff(at: start, translation: pan.translation(in: page))
    }

    func gestureRecognizer(
        _ recognizer: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer
    ) -> Bool {
        guard let page, let scroll = other.view as? UIScrollView else { return false }
        return other === scroll.panGestureRecognizer && scroll.isDescendant(of: page)
    }
}

/// Lets the iPad pointer's scroll, pinch and hover recognisers run beside every other
/// recogniser, so none of them holds back a touch gesture or a host scroll.
@MainActor
private final class GpuPointerRule: NSObject, UIGestureRecognizerDelegate {
    func gestureRecognizer(
        _ recognizer: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
    ) -> Bool { true }
}

final class GpuPageView: UIView {
    let token: Int64
    /// The Metal presenter is bound to this view's layer while it is on screen or kept.
    private var attached = false
    /// The last frame over the layer while the page is away, until it presents at its size.
    private var cover: CALayer?
    private var coverArmed = false
    /// The page column's picture from before a scheme change, until the page shows the new one.
    var schemeFade: UIView?
    var schemeFadeStarted: CFTimeInterval = 0
    /// Paused between requested frames.
    private var vsyncLink: CADisplayLink?
    private lazy var semantics = GpuAccessibility(view: self)
    lazy var ime = GpuIme(host: self)
    lazy var credentials = GpuCredentialFields(page: self)
    /// The caret key held down on a hardware keyboard; UIKit reports its press once.
    var keyRepeat: KeyRepeat?
    var spacePress: ObjectIdentifier?
    /// UIKit types what the page leaves of a key press.
    lazy var typing: () -> Bool = { [weak self] in
        guard let self else { return false }
        return self.textInput.isFirstResponder || self.credentials.focused != nil
    }
    lazy var heldSpace: (UInt8, Bool, UInt8) -> Bool = { [token] in gpuPageHeldSpace(token, $0, $1, $2) }
    struct KeyRepeat {
        let key: Int
        /// Pressed with a modifier.
        let modified: Bool
        let timer: Timer
    }
    var inputReplies: [UInt64: (GpuFrameInputReply?) -> Void] = [:]
    var nextInputReply: UInt64 = 0
    /// Takes the keyboard for the connected editor.
    private(set) lazy var textInput = GpuTextInputView(page: self)
    /// The edit menu the core's text menu shows through, and the menu it shows.
    var editMenu: UIEditMenuInteraction?
    var textMenu: GpuFrameTextMenu?
    var menuShown = 0
    /// Recovery chrome after a failure, and whether it hides the page entirely.
    var recoveryPanel: UIView?
    var recoveryCovers = false
    /// Set while the page declares `pullToRefresh`.
    var pullToRefresh: GpuPullToRefresh? {
        didSet { if oldValue !== pullToRefresh { oldValue?.detach() } }
    }
    /// The touch now belongs to a pull; the core had it cancelled.
    private var pulling = false
    // The core already cancelled the pulling finger, so it cannot hold the claim for it.
    private var interruptedPull = false
    var menuChosen = false
    /// A drop whose copies are still being made: its target keeps the drag-over look meanwhile.
    var fileDropPending = false
    /// Static-text selection handles and the one a finger holds (end, grab offset).
    var handleLayer: CAShapeLayer?
    var handleGrab: (which: Int32, dx: CGFloat, dy: CGFloat)?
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
    /// Set when a hidden overlay clears its CPU surfaces so re-showing forces a redraw.
    private var cpuNeedsRedraw = false
    /// The layer's CPU frame is gone, and the next has not come yet.
    private var cpuFrameLost = false
    /// The layer shows a `CGImage` of a CPU frame `cpuPresenter` could not take.
    private var showsCpuImage = false
    /// The colours the page asks its host to paint around it; nil before its first frame.
    var hostChrome: GpuHostChrome? {
        didSet {
            layer.backgroundColor = seeThrough ? nil : hostChrome?.canvas.cgColor
            recolorRecovery()
            pullToRefresh?.restyle()
            NotificationCenter.default.post(name: GpuHostChrome.changed, object: self)
            // The bars take the page's colours: the snapshots under a dialog follow.
            recaptureBars()
        }
    }

    /// A window overlay: clear wherever the page draws nothing, never painted with its canvas.
    var seeThrough = false {
        didSet {
            isOpaque = !seeThrough
            backgroundColor = seeThrough ? .clear : nil
            layer.backgroundColor = seeThrough ? nil : hostChrome?.canvas.cgColor
            syncOpacity(hasWeb: hasWebViews)
        }
    }

    override var isAccessibilityElement: Bool {
        get { false }
        set {}
    }

    override var accessibilityElements: [Any]? {
        get {
            let base = semantics.list + accessibleWebViews
            guard let panel = recoveryPanel else { return base }
            return recoveryCovers ? [panel] : base + [panel]
        }
        set {}
    }

    func accessibilityEvent(kind: UInt8, id: UInt32, text: String) {
        semantics.event(kind: kind, id: id, text: text)
    }

    init(token: Int64) {
        self.token = token
        #if !LINGXIA_NO_WEBVIEW
        self.webContainer = GpuWebViewContainer(token: token)
        #endif
        super.init(frame: .zero)
        isOpaque = true
        #if !LINGXIA_NO_WEBVIEW
        addSubview(webContainer)
        #endif
        addSubview(metalView)
        addSubview(textInput)
        let center = NotificationCenter.default
        // No GPU work in the background: iOS ends an app that submits it.
        center.addObserver(self, selector: #selector(suspend), name: UIApplication.didEnterBackgroundNotification, object: nil)
        center.addObserver(self, selector: #selector(resume), name: UIApplication.willEnterForegroundNotification, object: nil)
        center.addObserver(self, selector: #selector(resume), name: UIAccessibility.darkerSystemColorsStatusDidChangeNotification, object: nil)
        center.addObserver(self, selector: #selector(resume), name: UIAccessibility.reduceMotionStatusDidChangeNotification, object: nil)
        center.addObserver(self, selector: #selector(resume), name: UIAccessibility.reduceTransparencyStatusDidChangeNotification, object: nil)
        center.addObserver(self, selector: #selector(resume), name: UIContentSizeCategory.didChangeNotification, object: nil)
        center.addObserver(self, selector: #selector(keyboardChanged(_:)), name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
        center.addObserver(self, selector: #selector(windowFocusChanged(_:)), name: UIApplication.didBecomeActiveNotification, object: nil)
        center.addObserver(self, selector: #selector(windowFocusChanged(_:)), name: UIApplication.willResignActiveNotification, object: nil)
        center.addObserver(self, selector: #selector(windowKeyboardLost(_:)), name: UIWindow.didResignKeyNotification, object: nil)
        center.addObserver(self, selector: #selector(barChanged(_:)), name: GpuHostChrome.barChanged, object: nil)
        center.addObserver(self, selector: #selector(regionChanged(_:)), name: .NSSystemTimeZoneDidChange, object: nil)
        center.addObserver(self, selector: #selector(regionChanged(_:)), name: NSLocale.currentLocaleDidChangeNotification, object: nil)
        webHandoff.addTarget(self, action: #selector(webHandedOff(_:)))
        webHandoff.delegate = webHandoffRule
        webHandoffRule.page = self
        addGestureRecognizer(webHandoff)
        isMultipleTouchEnabled = true
        installPointerRecognizers()
        registerFileDrops()
    }

    /// A drag that starts on a web view whose page cannot scroll that way: the View page takes
    /// it from where the finger went down, and the web view's touches are cancelled.
    private let webHandoff = UIPanGestureRecognizer()
    private let webHandoffRule = GpuWebHandoffRule()
    fileprivate var webHandoffStart: CGPoint?

    /// The web view under `point` that would hand a drag of `translation` to the page.
    fileprivate func handsOff(at point: CGPoint, translation: CGPoint) -> Bool {
        #if !LINGXIA_NO_WEBVIEW
        guard hasWebViews, !gpuPageInputBlocked(token) else { return false }
        let webId = gpuPageWebViewAt(token, Float(point.x), Float(point.y)).toString()
        guard !webId.isEmpty, !webContainer.handlesDrags(webId),
              let scroll = webContainer.webView(for: webId)?.scrollView else { return false }
        let inset = scroll.adjustedContentInset
        let offset = scroll.contentOffset
        let size = scroll.contentSize
        let bounds = scroll.bounds.size
        // A finger moving down scrolls the content toward its top.
        if abs(translation.y) >= abs(translation.x) {
            let scrolls = translation.y > 0
                ? offset.y > -inset.top + 0.5
                : offset.y + bounds.height < size.height + inset.bottom - 0.5
            return !scrolls
        }
        let scrolls = translation.x > 0
            ? offset.x > -inset.left + 0.5
            : offset.x + bounds.width < size.width + inset.right - 0.5
        return !scrolls
        #else
        return false
        #endif
    }

    @objc private func webHandedOff(_ pan: UIPanGestureRecognizer) {
        let point = pan.location(in: self)
        switch pan.state {
        case .began:
            guard let start = webHandoffStart else { return }
            stopFlingNow()
            touchStart = convert(start, to: nil)
            send(0, track(.handoff, kind: 0, at: start, time: CACurrentMediaTime()))
            if let finger = record(.handoff, at: point, time: CACurrentMediaTime()) { send(1, finger) }
        case .changed:
            if let finger = record(.handoff, at: point, time: CACurrentMediaTime()) { send(1, finger) }
        case .ended:
            let scale = window?.screen.scale ?? UIScreen.main.scale
            let velocity = pan.velocity(in: self)
            if var finger = fingers.removeValue(forKey: .handoff) {
                finger.point = point
                finger.time = CACurrentMediaTime()
                send(2, finger, velocity: (velocity.x * scale, velocity.y * scale))
            }
            webHandoffStart = nil
        case .cancelled, .failed:
            if var finger = fingers.removeValue(forKey: .handoff) {
                finger.point = point
                send(3, finger)
            }
            webHandoffStart = nil
        default:
            break
        }
    }

    @objc private func suspend() {
        // Back from the background, the page shows this until its new surface presents.
        if attached, window != nil { coverWithLastFrame() }
        cpuPresenter.setHidden(true)
        guard attached else { return }
        coverArmed = false
        attached = false
        gpuPageSuspend(token)
    }

    /// Left the window: keep the surface, trimmed, under a snapshot of the last frame. The
    /// retention policy releases it if the page is not kept.
    private func park() {
        guard attached else {
            cpuPresenter.setHidden(true)
            return
        }
        coverWithLastFrame()
        coverArmed = false
        cpuPresenter.setHidden(true)
        gpuPageTrim(token)
    }

    /// A page of CPU frames needs no copy: its layer keeps the last one.
    private func coverWithLastFrame() {
        guard cover == nil, !cpuPresenter.hasPresented else { return }
        cover = makeCover(over: metalView.layer)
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

    /// Render, covered by the page it replaces (which keeps the touches), until there is a
    /// frame to open on (on a first visit, one that is not a busy skeleton). Covered, not
    /// transparent: a layer at alpha 0 is not composited, so its frames would never present.
    func reveal(then: @escaping @MainActor () -> Void) {
        onRevealed = then
        // The core may answer at once, re-entering `revealed` from this call.
        gpuPageReveal(token, !cpuFrameLost)
    }

    func revealed() {
        guard let then = onRevealed else { return }
        onRevealed = nil
        // Off this call stack: the core is still inside its reveal.
        DispatchQueue.main.async { then() }
    }

    /// A page taken away before its reveal has nothing to retire.
    func cancelReveal() {
        onRevealed = nil
    }

    /// Releases the CPU frame the layer shows; false when it shows none. A CAMetalLayer whose
    /// `contents` were set stops showing presented drawables, so on the GPU it is not touched.
    @discardableResult
    func clearCpuContents() -> Bool {
        guard cpuPresenter.hasPresented || showsCpuImage else { return false }
        cpuNeedsRedraw = true
        cpuPresenter.release(layer: metalView.layer)
        if showsCpuImage {
            showsCpuImage = false
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            metalView.layer.contents = nil
            CATransaction.commit()
        }
        return true
    }

    func redrawCpuIfNeeded() {
        guard cpuNeedsRedraw else { return }
        loseCpuFrame()
    }

    private func loseCpuFrame() {
        cpuNeedsRedraw = false
        cpuFrameLost = true
        gpuPageFrameLost(token)
    }

    /// Off screen and not kept: drop the layer's drawables (or CPU `CGImage`); the next attach
    /// sizes the layer again.
    func releaseSurface() {
        guard window == nil, let layer = metalView.layer as? CAMetalLayer else { return }
        suspend()
        uncover()
        clearCpuContents()
        layer.drawableSize = CGSize(width: 1, height: 1)
    }

    /// An inactive app (Control Center, an incoming call) ends the gesture in flight.
    @objc private func windowFocusChanged(_ note: Notification) {
        let active = note.name == UIApplication.didBecomeActiveNotification
        if !active {
            endWaitingSpace()
            spacePress = nil
            fingers = [:]
            primary = nil
            interruptedPull = false
            claimGesture(false)
        }
        gpuPageWindowFocus(token, active)
        ime.updateCaret()
    }

    /// Another window took the keyboard (split screen), under fingers that may go on here: ends a
    /// held Space and a mouse button's press.
    @objc private func windowKeyboardLost(_ note: Notification) {
        guard let owner = note.object as? UIWindow, owner === window else { return }
        endWaitingSpace()
        spacePress = nil
        _ = heldSpace(2, false, 0)
        var mouse = fingers.filter { $0.value.kind == 2 }.map(\.key)
        // A pull has the mouse where the core no longer does.
        if let primary, primaryKind == 2, fingers[primary] == nil { mouse.append(primary) }
        for key in mouse {
            let point = fingers[key]?.point ?? .zero
            if let lift = lifted(key, up: false, at: point, time: CACurrentMediaTime()) { send(3, lift.0) }
        }
    }

    @objc private func resume() {
        if window != nil, !isHidden, cpuPresenter.setHidden(false), cover == nil {
            loseCpuFrame()
        }
        report()
    }

    @objc private func regionChanged(_ note: Notification) {
        if note.name == .NSSystemTimeZoneDidChange {
            NSTimeZone.resetSystemTimeZone()
        }
        report()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is unavailable") }

    override func layoutSubviews() {
        super.layoutSubviews()
        #if !LINGXIA_NO_WEBVIEW
        webContainer.frame = bounds
        #endif
        metalView.frame = bounds
        cover?.frame = metalView.layer.bounds
        report()
        GpuOverlays.pageMoved(self)
        if raised != nil, bounds.size != capturedSize { recaptureBars() }
    }

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        guard !isHidden, isUserInteractionEnabled, alpha > 0.01, self.point(inside: point, with: event) else {
            return nil
        }
        if let panel = recoveryPanel, !panel.isHidden,
           let hit = panel.hitTest(convert(point, to: panel), with: event) {
            return hit
        }
        #if !LINGXIA_NO_WEBVIEW
        if hasWebViews, !gpuPageInputBlocked(token) {
            let webId = gpuPageWebViewAt(token, Float(point.x), Float(point.y)).toString()
            if !webId.isEmpty, let wv = webContainer.webView(for: webId) {
                let local = convert(point, to: wv)
                return wv.hitTest(local, with: event) ?? wv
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
        syncOpacity(hasWeb: hasWeb)
        // A frame with web views presents in the main thread's transaction, with their moves.
        (metalView.layer as? CAMetalLayer)?.presentsWithTransaction = hasWeb
    }

    private func syncOpacity(hasWeb: Bool) {
        let opaque = !hasWeb && !seeThrough
        if metalView.isOpaque != opaque {
            metalView.isOpaque = opaque
            (metalView.layer as? CAMetalLayer)?.isOpaque = opaque
            metalView.backgroundColor = opaque ? nil : .clear
        }
    }

    func closeRequest() -> Bool {
        gpuPageCloseRequest(token)
    }

    override func willMove(toSuperview newSuperview: UIView?) {
        super.willMove(toSuperview: newSuperview)
        // Removed with its dialog open: the bars it hid must not stay hidden for the next page.
        guard newSuperview !== superview, let raised else { return }
        self.raised = nil
        raiseFallback?.cancel()
        raiseFallback = nil
        barSnapshots.removeAll()
        raised.silenced.forEach { $0.accessibilityElementsHidden = false }
    }

    override func safeAreaInsetsDidChange() {
        super.safeAreaInsetsDidChange()
        report()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil { GpuOverlays.pageMoved(self) }
        // A page that leaves mid-gesture must not keep the back swipe switched off.
        if window == nil {
            interruptedPull = false
            claimGesture(false)
            cancelFingers()
            stopGlide()
            cancelLongPress()
            stopFlingNow()
            // Off screen it does not hear the keyboard close.
            keyboardHeight = 0
            dropSchemeFade()
            pulling = false
            pullToRefresh?.detach()
            // A requested frame still comes, without the display.
            let pending = vsyncLink.map { !$0.isPaused } ?? false
            vsyncLink?.invalidate()
            vsyncLink = nil
            park()
            if pending { gpuPageVsync(token) }
        }
        report()
        let visible = window != nil && !isHidden
        gpuPageSetVisible(token, visible)
        if visible, cpuPresenter.setHidden(false), cover == nil {
            loseCpuFrame()
        }
        armCover()
    }

    override func traitCollectionDidChange(_ previous: UITraitCollection?) {
        super.traitCollectionDidChange(previous)
        report()
        if traitCollection.userInterfaceStyle != previous?.userInterfaceStyle { recaptureBars() }
    }

    /// Dynamic Type as `[authored, shown]` pairs: every size through 256, then doubling sizes,
    /// so the curve holds wherever the system bends it.
    private static func textScale() -> RustVec<Float> {
        let metrics = UIFontMetrics(forTextStyle: .body)
        let points = RustVec<Float>()
        var sizes = Array(0...256)
        var large = 512
        while large <= 16384 { sizes.append(large); large *= 2 }
        for size in sizes {
            points.push(value: Float(size))
            points.push(value: Float(metrics.scaledValue(for: CGFloat(size))))
        }
        return points
    }

    /// Points of the keyboard over the bottom of this view.
    private(set) var keyboardHeight: CGFloat = 0

    @objc private func keyboardChanged(_ note: Notification) {
        guard let window,
              let end = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect
        else { return }
        let frame = convert(window.convert(end, from: nil), from: window)
        if let height = GpuKeyboard.height(of: frame, over: bounds, in: convert(window.bounds, from: window)) {
            keyboardHeight = height
        } else {
            keyboardHeight = 0
            _ = LXLog.info("keyboard frame \(end) refused over a page of \(bounds.size)", category: "GpuPageView")
        }
        report()
    }

    /// Host chrome drawn over this view's edges: bars above it among its siblings that span
    /// most of its width and cross its top or bottom (an immersive tab bar, a clear title bar).
    private var chrome: (top: CGFloat, bottom: CGFloat) {
        // Full screen, the page lies over every host bar: none is page chrome.
        if fullscreen { return (0, 0) }
        if let raised { return raised.chrome }
        guard let parent = superview, let index = parent.subviews.firstIndex(of: self) else { return (0, 0) }
        var top: CGFloat = 0
        var bottom: CGFloat = 0
        for bar in parent.subviews[(index + 1)...] where !bar.isHidden && bar.alpha > 0.01 {
            let rect = convert(bar.frame, from: parent).intersection(bounds)
            guard !rect.isNull, rect.width >= bounds.width / 2, rect.height < bounds.height / 2 else { continue }
            if rect.minY <= bounds.minY || (bar as? LingXiaTabBar)?.atTop == true {
                top = max(top, rect.maxY - bounds.minY)
            }
            if rect.maxY >= bounds.maxY { bottom = max(bottom, bounds.maxY - rect.minY) }
        }
        return (top, bottom)
    }

    /// The tab bar's shape over this view, `[x, y, width, height, radius]` in pixels:
    /// a phone's capsule as laid out, else the strip the bar covers; empty without one.
    private func tabBarShape(bottom: CGFloat, scale: CGFloat) -> RustVec<Float> {
        let shape = RustVec<Float>()
        for value in tabBarShapeValues(bottom: bottom, scale: scale) { shape.push(value: value) }
        return shape
    }

    private func tabBarShapeValues(bottom: CGFloat, scale: CGFloat) -> [Float] {
        let bar = superview?.subviews.lazy.compactMap { $0 as? LingXiaTabBar }.first { !$0.isHidden }
        guard bottom > 0 || (bar?.atTop == true && chrome.top > 0 && !fullscreen) else { return [] }
        if let bar, let shape = bar.capsuleShape {
            let rect = convert(shape.frame, from: bar)
            var values = [rect.minX, rect.minY, rect.width, rect.height, shape.radius]
            if let cell = bar.selectionFrame {
                values += [cell.minX, cell.minY, cell.width, cell.height]
            }
            return values.map { Float($0 * scale) }
        }
        return [0, bounds.height - bottom, bounds.width, bottom, 0].map { Float($0 * scale) }
    }

    /// Set while a top-layer dialog lifts this view above the bars: where it sat, and the
    /// chrome the page keeps padding by meanwhile.
    /// `silenced` are the covered views this page hid from VoiceOver.
    private var raised: (index: Int, chrome: (top: CGFloat, bottom: CGFloat), covered: [UIView], silenced: [UIView])?

    /// Recognizers standing down while the View holds a gesture, and where it began on screen.
    private var heldOff: [UIGestureRecognizer] = []
    private var touchStart: CGPoint?

    /// The View took the gesture under the finger (a drag, a scroll, a slider) or let it go.
    /// Enclosing scroll views and the back swipe stand down meanwhile; a touch that began at
    /// a screen edge keeps the back swipe, which owns that edge.
    func claimGesture(_ exclusive: Bool) {
        guard exclusive || interruptedPull else {
            heldOff.forEach { $0.isEnabled = true }
            heldOff = []
            return
        }
        guard heldOff.isEmpty, let window else { return }
        let edge: CGFloat = 24
        let atEdge = touchStart.map { $0.x < edge || $0.x > window.bounds.width - edge } ?? false
        var recognizers: [UIGestureRecognizer] = []
        var ancestor = superview
        while let view = ancestor {
            if let scroll = view as? UIScrollView { recognizers.append(scroll.panGestureRecognizer) }
            if !atEdge {
                recognizers += (view.gestureRecognizers ?? []).filter { $0 is UIScreenEdgePanGestureRecognizer }
            }
            ancestor = view.superview
        }
        // One already tracking keeps the gesture; disabling it now would cancel the user's.
        heldOff = recognizers.filter { $0.isEnabled && $0.state == .possible }
        heldOff.forEach { $0.isEnabled = false }
    }

    func topLayer(_ modal: Bool) {
        guard let parent = superview else { return }
        if modal, raised == nil, let index = parent.subviews.firstIndex(of: self) {
            // The bars it covers leave VoiceOver too, as under any modal.
            let covered = Array(parent.subviews[(index + 1)...])
            let silenced = covered.filter { !$0.accessibilityElementsHidden }
            silenced.forEach { $0.accessibilityElementsHidden = true }
            raised = (index, chrome, covered, silenced)
            // The page comes over the bars once a frame draws them under its dialog, so no
            // frame shows neither; a page that never does is raised anyway.
            if captureBars(afterUpdates: false) {
                let fallback = DispatchWorkItem { [weak self] in self?.raise() }
                raiseFallback = fallback
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.25, execute: fallback)
            } else {
                raise()
            }
        } else if !modal, let raised {
            raiseFallback?.cancel()
            raiseFallback = nil
            if !barSnapshots.isEmpty {
                barSnapshots.removeAll()
                gpuPageDeclineChromeSnapshot(token)
            }
            restoreHiddenCapsule()
            self.raised = nil
            raised.silenced.forEach { $0.accessibilityElementsHidden = false }
            parent.insertSubview(self, at: min(raised.index, parent.subviews.count - 1))
            report()
        }
        UIAccessibility.post(notification: .screenChanged, argument: nil)
    }

    private weak var hiddenCapsule: UIView?

    private func hideCapsuleUnderModal(_ capsule: UIView) {
        if hiddenCapsule == nil {
            hiddenCapsule = capsule
            capsule.alpha = 0
            capsule.accessibilityElementsHidden = true
        }
    }

    private func restoreHiddenCapsule() {
        if let capsule = hiddenCapsule {
            capsule.alpha = 1
            capsule.accessibilityElementsHidden = false
            hiddenCapsule = nil
        }
    }

    /// A video on this page is full screen: the screen's own bars hide while it is.
    private var fullscreen = false

    func videoFullscreen(_ on: Bool) {
        guard on != fullscreen else { return }
        fullscreen = on
        var responder = next
        while let current = responder, !(current is LxAppViewController) { responder = current.next }
        (responder as? LxAppViewController)?.setMediaFullscreen(on)
        report()
    }

    /// The host changed its bars; the page re-measures what covers it.
    func chromeChanged() {
        report()
        recaptureBars()
    }

    /// The generation of the bar snapshot handed to the page, by edge: 0 top, 1 bottom, 2 a tab
    /// bar floating under the top ones.
    private var barSnapshots: [UInt8: UInt64] = [:]
    /// Raises the page when no frame shows its bar snapshots in time.
    private var raiseFallback: DispatchWorkItem?
    private var recapturePending = false
    /// The size the bars were captured at.
    private var capturedSize: CGSize = .zero

    private func raise() {
        raiseFallback?.cancel()
        raiseFallback = nil
        guard raised != nil, let parent = superview, parent.subviews.last !== self else { return }
        parent.bringSubviewToFront(self)
    }

    /// The presented frame shows the bar snapshots up to `generation`; 0 when it shows none.
    func chromeSnapshot(_ generation: UInt64) {
        guard let raised, !barSnapshots.isEmpty else { return }
        if generation == 0 {
            // The page dropped them (its surface changed): the real bars show until it has new ones.
            barSnapshots.removeAll()
            if let parent = superview { parent.insertSubview(self, at: min(raised.index, parent.subviews.count - 1)) }
            recaptureBars()
        } else if let newest = barSnapshots.values.max(), generation >= newest {
            raise()
        }
    }

    @objc private func barChanged(_ note: Notification) {
        guard let changed = note.object as? UIView else { return }
        if raised == nil {
            // A bar over the page changed height (a phone turned): the inset follows once it is laid out.
            if changed.superview === superview {
                DispatchQueue.main.async { [weak self] in self?.report() }
            }
            return
        }
        guard raised?.covered.contains(where: { changed.isDescendant(of: $0) }) == true else { return }
        recaptureBars()
    }

    /// A bar under the dialog changed (selection, badge, appearance, size): hand the page a
    /// fresh copy once the change has drawn.
    private func recaptureBars() {
        guard raised != nil, !recapturePending else { return }
        recapturePending = true
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.recapturePending = false
            guard self.raised != nil, self.captureBars(afterUpdates: true) else { return }
            // Lowered after the page dropped the old ones: it rises again on the new frame.
            if self.raiseFallback == nil, self.superview?.subviews.last !== self {
                let fallback = DispatchWorkItem { [weak self] in self?.raise() }
                self.raiseFallback = fallback
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.25, execute: fallback)
            }
        }
    }

    /// Copies each covered bar on an edge into the page, to draw under its top layer.
    @discardableResult
    private func captureBars(afterUpdates: Bool) -> Bool {
        guard let raised, let window else { return false }
        let scale = window.screen.scale
        capturedSize = bounds.size
        var handed = false
        for bar in raised.covered where !bar.isHidden && bar.alpha > 0.01 {
            let full = convert(bar.bounds, from: bar)
            let rect = full.intersection(bounds)
            guard !rect.isNull, rect.width >= bounds.width / 2, rect.height < bounds.height / 2 else { continue }
            let edge: UInt8
            if rect.minY <= bounds.minY {
                edge = 0
            } else if rect.maxY >= bounds.maxY {
                edge = 1
            } else if (bar as? LingXiaTabBar)?.atTop == true {
                edge = 2
            } else {
                continue
            }
            let overlayCapsule: UIView? = (edge == 0)
                ? LxAppCapsuleButtons.capsuleButtonView.flatMap { (!$0.isHidden && $0.window != nil) ? $0 : nil }
                : nil
            guard let image = Self.pixels(of: bar, overlay: overlayCapsule, scale: scale, afterUpdates: afterUpdates) else { continue }
            if let capsule = overlayCapsule, capsule.alpha > 0.01 {
                hideCapsuleUnderModal(capsule)
            }
            let generation = image.data.withUnsafeBytes { raw in
                gpuPageChromeSnapshot(
                    token, edge, UInt(bitPattern: raw.baseAddress), UInt(raw.count),
                    UInt32(image.width), UInt32(image.height),
                    Float((full.minX - bounds.minX) * scale), Float((full.minY - bounds.minY) * scale),
                    Float(full.width * scale), Float(full.height * scale))
            }
            guard generation > 0 else { continue }
            barSnapshots[edge] = generation
            handed = true
        }
        return handed
    }

    /// `bar` drawn as premultiplied RGBA8 rows, top first, at `scale`.
    /// When `overlay` (the floating capsule) overlaps `bar`, it is composited on top so the modal scrim dims both together.
    private static func pixels(of bar: UIView, overlay: UIView?, scale: CGFloat, afterUpdates: Bool) -> (data: Data, width: Int, height: Int)? {
        let width = Int((bar.bounds.width * scale).rounded())
        let height = Int((bar.bounds.height * scale).rounded())
        guard width > 0, height > 0, let space = CGColorSpace(name: CGColorSpace.sRGB) else { return nil }
        var data = Data(count: width * height * 4)
        let drawn = data.withUnsafeMutableBytes { raw -> Bool in
            guard let context = CGContext(
                data: raw.baseAddress, width: width, height: height, bitsPerComponent: 8,
                bytesPerRow: width * 4, space: space,
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
            else { return false }
            // UIKit draws top-down.
            context.translateBy(x: 0, y: CGFloat(height))
            context.scaleBy(x: scale, y: -scale)
            UIGraphicsPushContext(context)
            defer { UIGraphicsPopContext() }
            guard bar.drawHierarchy(in: bar.bounds, afterScreenUpdates: afterUpdates) else { return false }
            if let overlay {
                let frameInBar = bar.convert(overlay.bounds, from: overlay)
                if frameInBar.intersects(bar.bounds) {
                    _ = overlay.drawHierarchy(in: frameInBar, afterScreenUpdates: afterUpdates)
                }
            }
            return true
        }
        return drawn ? (data, width, height) : nil
    }

    /// The bars' cover over the top edge, for the pull's strip.
    var chromeTop: CGFloat { chrome.top }

    /// The pull put the page back where it is laid out.
    func pullReleased() {
        report()
    }

    func reportLens(_ cell: CGRect) {
        guard raised == nil, attached else { return }
        gpuPageSelectionLens(token, Float(cell.minX), Float(cell.minY), Float(cell.width), Float(cell.height))
    }

    fileprivate func report() {
        // A pull moves the page down; it keeps the measurements of where it is laid out.
        if pullToRefresh?.holdsPage == true { return }
        guard let window, bounds.width > 0, bounds.height > 0 else { return }
        let scale = window.screen.scale
        // The lxapp's chosen scheme, as its WebView pages get it; else the view's own.
        let appId = gpuPageInfo(token).app_id.toString()
        let dark = LxAppAppearanceRegistry.resolvedDark(appId: appId)
            ?? (traitCollection.userInterfaceStyle == .dark)
        let insets: UIEdgeInsets = fullscreen ? .zero : safeAreaInsets
        let chrome = self.chrome
        gpuPageSetReduceTransparency(UIAccessibility.isReduceTransparencyEnabled)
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
            Float(chrome.top * scale),
            Float(chrome.bottom * scale),
            Float(keyboardHeight * scale),
            Locale.preferredLanguages.first ?? "en",
            UIAccessibility.isReduceMotionEnabled,
            UIAccessibility.isDarkerSystemColorsEnabled,
            Self.textScale(),
            GpuPageView.hourCycle(),
            UInt8(Calendar.current.firstWeekday),
            TimeZone.autoupdatingCurrent.identifier,
            tabBarShape(bottom: chrome.bottom, scale: scale)
        )
        metalView.layer.contentsScale = scale
        if !attached, UIApplication.shared.applicationState != .background {
            attached = true
            gpuPageAttach(
                token,
                UInt(bitPattern: Unmanaged.passUnretained(metalView).toOpaque()),
                UInt32((bounds.width * scale).rounded()),
                UInt32((bounds.height * scale).rounded())
            )
        }
        armCover()
    }

    /// Calls `gpuPageVsync` on the next display refresh.
    func requestVsync() -> Bool {
        guard window != nil else { return false }
        if vsyncLink == nil {
            let link = CADisplayLink(target: GpuVsyncTarget(self), selector: #selector(GpuVsyncTarget.tick(_:)))
            link.add(to: .main, forMode: .common)
            vsyncLink = link
        }
        vsyncLink?.isPaused = false
        return true
    }

    // MARK: Touch

    /// A pointer the page hears: a finger, a pen, an iPad pointer's press, an automated finger
    /// or a drag handed over by a web view.
    enum TouchKey: Hashable {
        case touch(ObjectIdentifier)
        case automated(UInt64)
        case handoff
    }

    private struct Finger {
        let id: UInt64
        let kind: UInt8
        let middle: Bool
        var point: CGPoint
        /// When the platform saw `point`, on the `CACurrentMediaTime` clock.
        var time: TimeInterval
        /// Recent positions (device px) with their timestamps, for the release velocity.
        var samples: [(time: TimeInterval, x: CGFloat, y: CGFloat)] = []
    }

    /// Every pointer down on the page; the core arbitrates between them.
    private var fingers: [TouchKey: Finger] = [:]
    /// The pointer that went down alone: only it can pull to refresh or drag a selection handle.
    private var primary: TouchKey?
    private var primaryKind: UInt8 = 0
    private var nextFingerId: UInt64 = 1
    private var longPress: Timer?
    private var flingLink: CADisplayLink?
    private var fling: (region: String, horizontal: Bool, velocity: Double, start: CFTimeInterval, travelled: Double)?

    /// UIKit's pan hysteresis and the slowest release that still flings, in points.
    private static let slopPoints: CGFloat = 10
    private static let minFlingPoints: CGFloat = 50

    private func pixels(_ point: CGPoint) -> (CGFloat, CGFloat) {
        let scale = window?.screen.scale ?? UIScreen.main.scale
        return (point.x * scale, point.y * scale)
    }

    @discardableResult
    private func send(
        _ phase: UInt8, _ finger: Finger, velocity: (CGFloat, CGFloat) = (0, 0),
        pressure: CGFloat? = nil, modifiers: UInt8 = 0
    ) -> Bool {
        let (x, y) = pixels(finger.point)
        let scale = window?.screen.scale ?? UIScreen.main.scale
        // A cancel is stamped on arrival: the finger's last time is not when it ended.
        let age = phase == 3 ? -1 : max(0, CACurrentMediaTime() - finger.time) * 1000
        return gpuPagePointer(
            token, phase, finger.id, finger.kind, finger.middle, Float(x), Float(y), pressure.map { Float($0) } ?? -1,
            modifiers, Float(Self.slopPoints * scale), Float(velocity.0), Float(velocity.1),
            Float(Self.minFlingPoints * scale), age)
    }

    private static func kind(_ touch: UITouch) -> UInt8 {
        switch touch.type {
        case .pencil: 1
        case .indirectPointer: 2
        default: 0
        }
    }

    /// A pen's pressure only: finger force does not compare across devices.
    private static func pressure(_ touch: UITouch) -> CGFloat? {
        guard touch.type == .pencil, touch.maximumPossibleForce > 0 else { return nil }
        return min(1, touch.force / touch.maximumPossibleForce)
    }

    /// The core's modifier bits: 1 shift, 2 option, 4 command, 8 control.
    static func modifierBits(_ flags: UIKeyModifierFlags?) -> UInt8 {
        guard let flags else { return 0 }
        var bits: UInt8 = 0
        if flags.contains(.shift) { bits |= 1 }
        if flags.contains(.alternate) { bits |= 2 }
        if flags.contains(.command) { bits |= 4 }
        if flags.contains(.control) { bits |= 8 }
        return bits
    }

    private func track(_ key: TouchKey, kind: UInt8, middle: Bool = false, at point: CGPoint, time: TimeInterval) -> Finger {
        let (x, y) = pixels(point)
        let finger = Finger(id: nextFingerId, kind: kind, middle: middle, point: point, time: time, samples: [(time, x, y)])
        nextFingerId &+= 1
        fingers[key] = finger
        return finger
    }

    private func record(_ key: TouchKey, at point: CGPoint, time: TimeInterval) -> Finger? {
        guard var finger = fingers[key] else { return nil }
        let (x, y) = pixels(point)
        finger.point = point
        finger.time = time
        finger.samples.append((time, x, y))
        // The last 100 ms decide the release velocity.
        finger.samples.removeAll { time - $0.time > 0.1 }
        fingers[key] = finger
        return finger
    }

    private static func releaseVelocity(_ finger: Finger) -> (CGFloat, CGFloat) {
        let samples = finger.samples
        guard let first = samples.first, let last = samples.last, last.time > first.time else { return (0, 0) }
        let dt = CGFloat(last.time - first.time)
        return ((last.x - first.x) / dt, (last.y - first.y) / dt)
    }

    /// Whether `key` is a pointer this view follows, held by the core or by host chrome.
    private func follows(_ key: TouchKey) -> Bool { fingers[key] != nil || primary == key }

    /// A pointer went down at view point `point` (`screen` in a frame that does not move with
    /// the page); true when the core hears it.
    func down(_ key: TouchKey, kind: UInt8, at point: CGPoint, screen: CGPoint, time: TimeInterval) -> Bool {
        if let stale = fingers.removeValue(forKey: key) { send(3, stale) }
        if fingers.isEmpty, primary == nil {
            primary = key
            primaryKind = kind
            touchStart = convert(point, to: nil)
            if handleTouch(0, at: point) { return false }
            stopFlingNow()
            pulling = false
            pullToRefresh?.began(screen)
        } else if kind == 1, (primary != nil && primaryKind == 0) || fingers.values.contains(where: { $0.kind == 0 }) {
            touchStart = nil
            if endsPull(up: false) {
                interruptedPull = true
                claimGesture(true)
            }
            _ = handleTouch(3, at: .zero)
            stopFlingNow()
        } else {
            // A pull or a handle drag keeps the page; later pointers are not heard meanwhile.
            if pulling || handleGrab != nil { return false }
            if kind == 0, fingers.values.contains(where: { $0.kind == 1 }) { touchStart = nil }
            // A second pointer never pulls to refresh.
            _ = pullToRefresh?.ended(up: false)
        }
        _ = track(key, kind: kind, at: point, time: time)
        return true
    }

    /// Whether a move belongs to a pull to refresh; on its first, the core lets the touch go.
    private func pulls(_ key: TouchKey, at point: CGPoint, from local: CGPoint) -> Bool {
        guard key == primary, let refresh = pullToRefresh else { return false }
        let pulls = refresh.moved(point) { [token] in
            let scale = self.window?.screen.scale ?? UIScreen.main.scale
            return !gpuPageCanScrollVertically(token, Float(local.x * scale), Float(local.y * scale), -1)
        }
        if pulls, !pulling {
            pulling = true
            cancelLongPress()
            if var finger = fingers.removeValue(forKey: key) {
                finger.point = local
                send(3, finger)
            }
        }
        return pulls
    }

    /// The touch ended (`up`) or was cancelled: true when it ended a pull the core no longer has.
    private func endsPull(up: Bool) -> Bool {
        let ended = pullToRefresh?.ended(up: up) ?? false
        defer { pulling = false }
        return ended || pulling
    }

    /// A pointer moved; the move that is the core's is returned for sending.
    private func moved(_ key: TouchKey, to point: CGPoint, screen: CGPoint, time: TimeInterval) -> Finger? {
        if key == primary {
            if handleTouch(1, at: point) { return nil }
            if pulls(key, at: screen, from: point) { return nil }
        }
        return record(key, at: point, time: time)
    }

    /// A pointer lifted (`up`) or was cancelled; the finger to send it for, with its velocity.
    private func lifted(_ key: TouchKey, up: Bool, at point: CGPoint, time: TimeInterval) -> (Finger, (CGFloat, CGFloat))? {
        defer {
            if interruptedPull, primary == nil, fingers.isEmpty {
                interruptedPull = false
                claimGesture(false)
            }
        }
        if key == primary {
            primary = nil
            if handleTouch(up ? 2 : 3, at: point) { return nil }
            if endsPull(up: up) {
                fingers[key] = nil
                return nil
            }
        }
        guard var finger = up ? record(key, at: point, time: time) : fingers[key] else { return nil }
        fingers[key] = nil
        finger.point = point
        return (finger, up ? Self.releaseVelocity(finger) : (0, 0))
    }

    /// Every pointer the core holds ends with `cancel`.
    private func cancelFingers() {
        let held = fingers.values
        fingers = [:]
        primary = nil
        held.forEach { send(3, $0) }
    }

    static func middlePress(_ kind: UITouch.TouchType, buttons: UIEvent.ButtonMask) -> Bool {
        kind == .indirectPointer && buttons.contains(.button(3))
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        if gpuPageInputBlocked(token) { return stopGlide() }
        let modifiers = Self.modifierBits(event?.modifierFlags)
        for touch in touches {
            let key = TouchKey.touch(ObjectIdentifier(touch))
            if touch.type == .indirectPointer {
                if (primary != nil && primaryKind == 2) || fingers.values.contains(where: { $0.kind == 2 }) { continue }
                if Self.middlePress(touch.type, buttons: event?.buttonMask ?? []) {
                    let finger = track(key, kind: 2, middle: true, at: touch.location(in: self), time: touch.timestamp)
                    gpuPageInputAge(token, gpuInputAge(touch.timestamp))
                    if !send(0, finger, modifiers: modifiers) { fingers[key] = nil }
                    continue
                }
            }
            stopGlide()
            // A hardware keyboard's keys reach the page once it is touched.
            if Self.hardwareKeyboard, !holdsKeyboard { becomeFirstResponder() }
            guard down(key, kind: Self.kind(touch), at: touch.location(in: self),
                       screen: touch.location(in: nil), time: touch.timestamp),
                  let finger = fingers[key] else { continue }
            gpuPageInputAge(token, gpuInputAge(touch.timestamp))
            send(0, finger, pressure: Self.pressure(touch), modifiers: modifiers)
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        let modifiers = Self.modifierBits(event?.modifierFlags)
        for touch in touches {
            let key = TouchKey.touch(ObjectIdentifier(touch))
            guard follows(key) else { continue }
            gpuPageInputAge(token, gpuInputAge(touch.timestamp))
            // Every sample since the last event, oldest first: the core keeps them for ink.
            for sample in event?.coalescedTouches(for: touch) ?? [touch] {
                guard let finger = moved(
                    key, to: sample.location(in: self), screen: sample.location(in: nil), time: sample.timestamp)
                else { continue }
                send(1, finger, pressure: Self.pressure(sample), modifiers: modifiers)
            }
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        let modifiers = Self.modifierBits(event?.modifierFlags)
        for touch in touches {
            let key = TouchKey.touch(ObjectIdentifier(touch))
            guard follows(key),
                  let lift = lifted(key, up: true, at: touch.location(in: self), time: touch.timestamp)
            else { continue }
            gpuPageInputAge(token, gpuInputAge(touch.timestamp))
            send(2, lift.0, velocity: lift.1, pressure: Self.pressure(touch), modifiers: modifiers)
        }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            let key = TouchKey.touch(ObjectIdentifier(touch))
            guard follows(key),
                  let lift = lifted(key, up: false, at: touch.location(in: self), time: touch.timestamp)
            else { continue }
            send(3, lift.0)
        }
    }

    /// Whether this view shows the page `webtag` of `appId`; automation aims a gesture by it.
    @objc func automationShows(_ appId: String, webtag: String) -> Bool {
        let info = gpuPageInfo(token)
        return info.app_id.toString() == appId && info.webtag.toString() == webtag
    }

    /// The app and page instance this view shows, for automation's receiver answer; empty for
    /// a window overlay's page.
    @objc var automationAppId: String { gpuPageInfo(token).app_id.toString() }
    @objc var automationPageInstanceId: String { gpuPageInfo(token).page_instance_id.toString() }

    /// A touch phase from automation (0 down, 1 move, 2 up, 3 cancel) of automated finger
    /// `finger` at a view point. It takes the path a finger's touches take once UIKit has
    /// delivered them here; false when the page takes no input now.
    @objc func automationTouch(_ phase: Int, finger: UInt64, x: Double, y: Double) -> Bool {
        let point = CGPoint(x: x, y: y)
        let now = CACurrentMediaTime()
        let key = TouchKey.automated(finger)
        switch phase {
        case 0:
            if gpuPageInputBlocked(token) { return false }
            // Automation's points do not move with the page, as a finger on the glass does not.
            if down(key, kind: 0, at: point, screen: point, time: now), let finger = fingers[key] {
                send(0, finger)
            }
            return true
        case 1:
            guard follows(key) else { return false }
            if let finger = moved(key, to: point, screen: point, time: now) { send(1, finger) }
            return true
        default:
            guard follows(key) else { return false }
            let up = phase == 2
            if let lift = lifted(key, up: up, at: point, time: now) {
                send(up ? 2 : 3, lift.0, velocity: lift.1)
            }
            return true
        }
    }

    /// A wheel from automation at a view point: `dx`/`dy` in points, as AppKit's scrolling
    /// deltas (positive toward the start); phase as `gpuPageWheel`'s, 0 counting notches.
    @objc func automationWheel(_ dx: Double, dy: Double, x: Double, y: Double, phase: Int, ctrl: Bool) -> Bool {
        if gpuPageInputBlocked(token) { return false }
        let (px, py) = pixels(CGPoint(x: x, y: y))
        let precise = phase != 0
        let unit: CGFloat = precise ? (window?.screen.scale ?? UIScreen.main.scale) : 1
        _ = gpuPageWheel(
            token, Float(px), Float(py), Float(CGFloat(dx) * unit), Float(CGFloat(dy) * unit),
            precise, UInt8(phase), ctrl ? 8 : 0)
        return true
    }

    // MARK: iPad pointer

    /// A trackpad's or mouse's scroll; it takes no touches.
    private let pointerScroll = UIPanGestureRecognizer()
    /// A trackpad pinch; finger pinches reach the core as touches.
    private let pointerPinch = UIPinchGestureRecognizer()
    private let pointerHover = UIHoverGestureRecognizer()
    private let pointerRule = GpuPointerRule()
    /// The page's cursor name; the iPad pointer takes a text beam for `text`, the system look otherwise.
    private var pointerCursor = ""
    private var pointerLook: UIPointerInteraction?
    private var scrollTravel: CGPoint = .zero
    private var pinchScale: CGFloat = 1
    /// UIKit gives a scroll pan no momentum events: the glide after the fingers lift, sent as
    /// momentum-phase wheels from the pan's end velocity (points/s).
    private var glideLink: CADisplayLink?
    private var glide: (at: CGPoint, velocity: CGPoint, start: CFTimeInterval, travelled: CGPoint, modifiers: UInt8)?

    private func installPointerRecognizers() {
        pointerScroll.allowedScrollTypesMask = .all
        pointerScroll.allowedTouchTypes = []
        pointerScroll.addTarget(self, action: #selector(pointerScrolled(_:)))
        pointerPinch.allowedTouchTypes = [UITouch.TouchType.indirectPointer.rawValue as NSNumber]
        pointerPinch.addTarget(self, action: #selector(pointerPinched(_:)))
        pointerHover.addTarget(self, action: #selector(pointerHovered(_:)))
        for recognizer in [pointerScroll, pointerPinch, pointerHover] as [UIGestureRecognizer] {
            // Observers beside the touch path: they never hold, delay or cancel its touches.
            recognizer.cancelsTouchesInView = false
            recognizer.delaysTouchesBegan = false
            recognizer.delaysTouchesEnded = false
            recognizer.delegate = pointerRule
            addGestureRecognizer(recognizer)
        }
        let look = UIPointerInteraction(delegate: self)
        addInteraction(look)
        pointerLook = look
    }

    func showCursor(_ name: String) {
        guard name != pointerCursor else { return }
        pointerCursor = name
        pointerLook?.invalidate()
    }

    @objc private func pointerScrolled(_ pan: UIPanGestureRecognizer) {
        let phase: UInt8
        switch pan.state {
        case .began: phase = 1
        case .changed: phase = 2
        case .ended, .cancelled, .failed: phase = 3
        default: return
        }
        if phase == 1 { stopGlide() }
        let translation = pan.translation(in: self)
        let delta = CGPoint(x: translation.x - scrollTravel.x, y: translation.y - scrollTravel.y)
        scrollTravel = phase == 3 ? .zero : translation
        if gpuPageInputBlocked(token) { return }
        // The translation follows the content, as AppKit's scrolling deltas do.
        let at = pan.location(in: self)
        let (x, y) = pixels(at)
        let (dx, dy) = pixels(delta)
        let modifiers = Self.modifierBits(pan.modifierFlags)
        _ = gpuPageWheel(token, Float(x), Float(y), Float(dx), Float(dy), true, phase, modifiers)
        let velocity = pan.velocity(in: self)
        if pan.state == .ended, hypot(velocity.x, velocity.y) >= Self.minFlingPoints {
            glide = (at, velocity, CACurrentMediaTime(), CGPoint.zero, modifiers)
            let link = CADisplayLink(target: GpuFlingTarget(self), selector: #selector(GpuFlingTarget.glide))
            link.add(to: .main, forMode: .common)
            glideLink = link
        }
    }

    fileprivate func glideFrame() {
        guard var current = glide else { return stopGlide() }
        let ms = (CACurrentMediaTime() - current.start) * 1000
        let rate = Self.deceleration
        // Distance in seconds of the initial speed after `ms` of decay, as `flingFrame`.
        let decayed = CGFloat((pow(rate, ms) - 1) / log(rate) / 1000)
        let travelled = CGPoint(x: current.velocity.x * decayed, y: current.velocity.y * decayed)
        let step = CGPoint(x: travelled.x - current.travelled.x, y: travelled.y - current.travelled.y)
        current.travelled = travelled
        glide = current
        let (x, y) = pixels(current.at)
        let (dx, dy) = pixels(step)
        let moved = gpuPageWheel(token, Float(x), Float(y), Float(dx), Float(dy), true, 4, current.modifiers)
        let speed = hypot(current.velocity.x, current.velocity.y) * CGFloat(pow(rate, ms))
        if !moved || speed < 20 { stopGlide() }
    }

    /// Ends a running glide; the core hears the wheel gesture end.
    private func stopGlide() {
        glideLink?.invalidate()
        glideLink = nil
        guard let current = glide else { return }
        glide = nil
        let (x, y) = pixels(current.at)
        _ = gpuPageWheel(token, Float(x), Float(y), 0, 0, true, 3, current.modifiers)
    }

    @objc private func pointerPinched(_ pinch: UIPinchGestureRecognizer) {
        let phase: UInt8
        switch pinch.state {
        case .began: phase = 1
        case .changed: phase = 2
        case .ended, .cancelled, .failed: phase = 3
        default: return
        }
        // The core takes the factor since the previous event; UIKit's is since the start.
        let factor = phase == 3 || pinchScale <= 0 ? 1 : pinch.scale / pinchScale
        pinchScale = phase == 3 ? 1 : pinch.scale
        if gpuPageInputBlocked(token) { return }
        let (x, y) = pixels(pinch.location(in: self))
        _ = gpuPageMagnify(token, Float(x), Float(y), Float(factor), phase)
    }

    @objc private func pointerHovered(_ hover: UIHoverGestureRecognizer) {
        switch hover.state {
        case .began, .changed:
            let (x, y) = pixels(hover.location(in: self))
            gpuPageHover(token, true, Float(x), Float(y))
        default:
            gpuPageHover(token, false, 0, 0)
        }
    }

    func armLongPress() {
        longPress?.invalidate()
        // UIKit's long-press duration.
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

    /// UIScrollView's deceleration: velocity falls by this factor every millisecond.
    private static let deceleration = Double(UIScrollView.DecelerationRate.normal.rawValue)

    func startFling(region: String, horizontal: Bool, velocity: Float) {
        stopFlingNow()
        fling = (region, horizontal, Double(velocity), CACurrentMediaTime(), 0)
        let link = CADisplayLink(target: GpuFlingTarget(self), selector: #selector(GpuFlingTarget.tick))
        link.add(to: .main, forMode: .common)
        flingLink = link
    }

    func stopFlingNow() {
        flingLink?.invalidate()
        flingLink = nil
        fling = nil
    }

    fileprivate func flingFrame() {
        guard var current = fling else { return stopFlingNow() }
        let ms = (CACurrentMediaTime() - current.start) * 1000
        let rate = Self.deceleration
        // Distance after `ms` of exponential decay from the release velocity (px/s).
        let distance = current.velocity / 1000 * (pow(rate, ms) - 1) / log(rate)
        let speed = abs(current.velocity * pow(rate, ms))
        let step = distance - current.travelled
        current.travelled = distance
        fling = current
        let moved = gpuPageScrollBy(token, current.region, Float(step))
        if !moved || speed < 20 {
            stopFlingNow()
        }
    }

    fileprivate func vsync(_ link: CADisplayLink) {
        vsyncLink?.isPaused = true
        let (presentIn, interval) = gpuDisplayTiming(link)
        gpuPageVsyncAt(token, presentIn, interval)
    }

    // MARK: Feedback

    /// Press and focus-ring layers over the frame, made on first use.
    private var highlights: [GpuHighlightLayer] = []

    func feedback(ring: Bool, rects: UnsafeBufferPointer<Float>, argb: UInt32, width: Float) {
        if highlights.isEmpty {
            if rects.isEmpty { return }
            highlights = [GpuHighlightLayer(), GpuHighlightLayer()]
            highlights.forEach { metalView.layer.addSublayer($0) }
        }
        let highlight = highlights[ring ? 1 : 0]
        highlight.frame = bounds
        highlight.contentsScale = window?.screen.scale ?? UIScreen.main.scale
        highlight.update(rects: rects, argb: argb, ringWidth: width)
    }

    /// `pixels` are `area` of a `width` × `height` frame, see `GpuCpuSurfacePresenter.present`.
    func show(
        pixels: UnsafeRawPointer, length: Int, area: GpuCpuSurfacePresenter.Area,
        width: Int, height: Int
    ) -> Bool {
        let layer = metalView.layer
        layer.contentsScale = window?.screen.scale ?? UIScreen.main.scale
        if cpuPresenter.present(
            pixels: pixels, length: length, area: area, width: width, height: height, on: layer)
        {
            cpuNeedsRedraw = false
            cpuFrameLost = false
            showsCpuImage = false
            // A page off screen still draws the frame it returns to.
            if window == nil || isHidden { cpuPresenter.setHidden(true) }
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
struct GpuHostChrome: Equatable {
    /// Posted on the main thread with the page view as object.
    static let changed = Notification.Name("LingXiaGpuHostChromeChanged")
    /// A host bar posts it, as object, after it changed what it draws.
    static let barChanged = Notification.Name("LingXiaHostBarChanged")
    let canvas: UIColor
    let bar: UIColor
    let barLine: UIColor
    let content: UIColor
    let contentMuted: UIColor
    let accent: UIColor
    let dark: Bool
}

/// A fling's display link target that does not retain the view.
@MainActor
private final class GpuFlingTarget: NSObject {
    weak var view: GpuPageView?
    init(_ view: GpuPageView) { self.view = view }
    @objc func tick() { view?.flingFrame() }
    @objc func glide() { view?.glideFrame() }
}

/// A display link retains its target; this keeps it from retaining the view.
@MainActor
private final class GpuVsyncTarget: NSObject {
    weak var view: GpuPageView?
    init(_ view: GpuPageView) { self.view = view }
    @objc func tick(_ link: CADisplayLink) { view?.vsync(link) }
}

/// The refresh a display link frame shows on, from now, and the refresh interval, in µs.
/// `targetTimestamp` shares `CACurrentMediaTime`'s clock.
func gpuDisplayTiming(_ link: CADisplayLink) -> (Int64, UInt64) {
    let presentIn = (link.targetTimestamp - CACurrentMediaTime()) * 1_000_000
    let interval = max(0, link.targetTimestamp - link.timestamp) * 1_000_000
    return (Int64(presentIn.rounded()), UInt64(interval.rounded()))
}

/// How long ago an event stamped on the system uptime clock happened, in µs.
func gpuInputAge(_ timestamp: TimeInterval) -> UInt64 {
    UInt64(max(0, CACurrentMediaTime() - timestamp) * 1_000_000)
}

/// GPU page views by token; Rust calls these on the main thread.
public enum GpuPages {
    @MainActor private static var views: [Int64: GpuPageView] = [:]

    /// The view already made for a page token; never creates one.
    @MainActor static func existingView(for token: Int64) -> GpuPageView? { views[token] }

    /// The view for a page token, created on first use.
    @MainActor static func view(for token: Int64) -> GpuPageView {
        if let view = views[token] { return view }
        let view = GpuPageView(token: token)
        views[token] = view
        return view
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

    static func armLongPress(token: Int64) {
        MainActor.assumeIsolated { views[token]?.armLongPress() }
    }

    static func cancelLongPress(token: Int64) {
        MainActor.assumeIsolated { views[token]?.cancelLongPress() }
    }

    static func fling(token: Int64, region: RustStr, horizontal: Bool, velocity: Float) {
        let region = region.toString()
        MainActor.assumeIsolated { views[token]?.startFling(region: region, horizontal: horizontal, velocity: velocity) }
    }

    static func accessibilityEvent(token: Int64, kind: UInt8, id: UInt32, text: RustStr) {
        let text = text.toString()
        MainActor.assumeIsolated { views[token]?.accessibilityEvent(kind: kind, id: id, text: text) }
    }

    static func feedback(token: Int64, ring: Bool, shape: UInt, count: UInt, color: UInt32, width: Float) {
        MainActor.assumeIsolated {
            let rects = UnsafeBufferPointer(start: UnsafePointer<Float>(bitPattern: shape), count: Int(count))
            views[token]?.feedback(ring: ring, rects: rects, argb: color, width: width)
        }
    }

    static func topLayer(token: Int64, modal: Bool) {
        MainActor.assumeIsolated { views[token]?.topLayer(modal) }
    }

    static func videoFullscreen(token: Int64, on: Bool) {
        MainActor.assumeIsolated { views[token]?.videoFullscreen(on) }
    }

    static func uncover(token: Int64) {
        MainActor.assumeIsolated { views[token]?.uncover() }
    }

    /// A phone's window takes no keys of its own.
    static func windowKey(token: Int64, key: RustStr) -> Bool { false }

    static func revealed(token: Int64, hold: Bool) {
        MainActor.assumeIsolated { views[token]?.revealed() }
    }

    static func chromeSnapshot(token: Int64, generation: UInt64) {
        MainActor.assumeIsolated { views[token]?.chromeSnapshot(generation) }
    }

    static func recovery(token: Int64, message: Int32, action: Int32, covers: Bool, back: Bool, detail: RustStr) {
        let detail = detail.toString()
        MainActor.assumeIsolated { views[token]?.showRecovery(message: message, action: action, covers: covers, back: back, detail: detail) }
    }

    static func claim(token: Int64, exclusive: Bool) {
        MainActor.assumeIsolated { views[token]?.claimGesture(exclusive) }
    }

    static func haptic(token: Int64) {
        MainActor.assumeIsolated { UIImpactFeedbackGenerator(style: .medium).impactOccurred() }
    }

    static func copy(text: RustStr, html: RustStr) -> Bool {
        let (text, html) = (text.toString(), html.toString())
        return MainActor.assumeIsolated {
            var item: [String: Any] = [UTType.utf8PlainText.identifier: text]
            if !html.isEmpty { item[UTType.html.identifier] = Data(GpuClipboardHtml.written(html).utf8) }
            let board = UIPasteboard.general
            // UIKit says nothing of a write that did not happen, but counts those that did.
            let count = board.changeCount
            board.setItems([item])
            return board.changeCount != count
        }
    }

    static func imePresented(token: Int64, generation: UInt64, node: RustStr) {
        let node = node.toString()
        MainActor.assumeIsolated {
            guard let view = views[token] else { return }
            view.ime.presented(GpuPageView.decodeNode(node), ticket: view.ime.capture())
            view.credentials.presented()
            view.updateSelectionHandles()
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

    static func autofillEnded(token: Int64) {
        MainActor.assumeIsolated { views[token]?.credentials.ended() }
    }

    static func imeActivation(token: Int64) {
        MainActor.assumeIsolated {
            if let ime = views[token]?.ime, ime.isActive { ime.clear(blur: true, reason: "a non-editor activation") }
        }
    }
    /// These two ask nothing of the person, unlike reading what is there.
    static func canPaste() -> Bool {
        UIPasteboard.general.hasStrings || UIPasteboard.general.hasImages
    }
    static func textMenu(token: Int64, menu: RustStr) {
        let menu = menu.toString()
        MainActor.assumeIsolated { views[token]?.showTextMenu(menu) }
    }
    static func cursor(token: Int64, cursor: RustStr) {
        let name = cursor.toString()
        MainActor.assumeIsolated { views[token]?.showCursor(name) }
    }
    static func hostChrome(token: Int64, canvas: UInt32, bar: UInt32, bar_line barLine: UInt32, content: UInt32, content_muted contentMuted: UInt32, accent: UInt32, dark: Bool) {
        MainActor.assumeIsolated {
            guard let view = views[token] else { return }
            let color = { (argb: UInt32) in
                UIColor(red: CGFloat((argb >> 16) & 0xff) / 255, green: CGFloat((argb >> 8) & 0xff) / 255,
                        blue: CGFloat(argb & 0xff) / 255, alpha: CGFloat(argb >> 24) / 255)
            }
            view.hostChrome = GpuHostChrome(
                canvas: color(canvas), bar: color(bar), barLine: color(barLine), content: color(content),
                contentMuted: color(contentMuted), accent: color(accent), dark: dark)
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

    static func stopFling(token: Int64) {
        MainActor.assumeIsolated { views[token]?.stopFlingNow() }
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
            view.webContainer.picture(ids, scale: CGFloat(scale), backing: view.window?.screen.scale ?? UIScreen.main.scale)
            #endif
        }
    }

    static func dispose(token: Int64) {
        MainActor.assumeIsolated {
            guard let view = views.removeValue(forKey: token) else { return }
            #if !LINGXIA_NO_WEBVIEW
            view.webContainer.clearAll()
            #endif
            view.pullToRefresh = nil
            view.removeFromSuperview()
            view.releaseSurface()
        }
    }

    /// The lxapp pinned or released its scheme: its pages measure again under a picture of the
    /// old scheme, which fades once each shows the new one.
    @MainActor static func schemeChanged(appId: String) {
        for view in views.values where gpuPageInfo(view.token).app_id.toString() == appId {
            view.beginSchemeFade()
            view.report()
        }
    }

    /// The GPU view showing the page `webtag` of `appId`.
    @MainActor static func view(appId: String, webtag: String) -> GpuPageView? {
        views.values.first {
            let info = gpuPageInfo($0.token)
            return info.app_id.toString() == appId && info.webtag.toString() == webtag
        }
    }

    /// Whether `window` shows a GPU page, whose Metal frames layer rendering cannot see.
    @MainActor static func shows(in window: UIWindow) -> Bool {
        views.values.contains { $0.window === window && !$0.isHidden }
    }

    /// The GPU page token of a page of the app, or 0 when it is not a GPU page.
    static func token(appId: String, sessionId: UInt64, pageInstanceId: String?) -> Int64 {
        pageBinding(appId, sessionId, pageInstanceId ?? "").gpu_token
    }
}

extension GpuPageView: UIPointerInteractionDelegate {
    func pointerInteraction(_ interaction: UIPointerInteraction, regionFor request: UIPointerRegionRequest, defaultRegion: UIPointerRegion) -> UIPointerRegion? {
        UIPointerRegion(rect: bounds, identifier: pointerCursor as NSString)
    }

    func pointerInteraction(_ interaction: UIPointerInteraction, styleFor region: UIPointerRegion) -> UIPointerStyle? {
        pointerCursor == "text" ? UIPointerStyle(shape: .verticalBeam(length: 20), constrainedAxes: []) : .system()
    }
}
#endif
