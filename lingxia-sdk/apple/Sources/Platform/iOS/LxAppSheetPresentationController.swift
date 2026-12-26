#if os(iOS)
import UIKit

/// Geometry and motion every host's lxapp sheet shares (Android `SheetRegion`, Harmony
/// `LxAppNavigation`, the Runner's sheet).
internal enum LxAppSheetMetrics {
    static let cornerRadius: CGFloat = 16
    static let grabberWidth: CGFloat = 36
    static let grabberHeight: CGFloat = 5
    static let grabberTop: CGFloat = 5
    /// Gap above an expanded sheet, below the status bar.
    static let expandedTopGap: CGFloat = 10
    static let minCompactHeight: CGFloat = 240
    /// Only this band at the sheet's top drags it, so page content keeps its own scrolling.
    static let dragBand: CGFloat = 48
    /// How far ahead a release's speed carries the sheet when it picks a detent.
    static let flingProjection: CGFloat = 0.2
    static let enterDuration: TimeInterval = 0.3
    static let maxExitDuration: TimeInterval = 0.22
    static let minExitDuration: TimeInterval = 0.08
    static let maxSettleDuration: TimeInterval = 0.26
    static let minSettleDuration: TimeInterval = 0.12

    static func rubberBand(_ distance: CGFloat) -> CGFloat {
        distance / (1 + distance / 120)
    }

    /// Slide-out time for `remaining` of `height`: shorter as less is left, and no slower
    /// than a release's downward `speed`.
    static func exitDuration(remaining: CGFloat, height: CGFloat, speed: CGFloat) -> TimeInterval {
        var duration = maxExitDuration * TimeInterval(remaining / max(height, 1))
        if speed > 0 { duration = min(duration, TimeInterval(remaining / speed)) }
        return min(max(duration, minExitDuration), maxExitDuration)
    }

    /// Settle time over `distance`: a release moving toward the detent arrives sooner,
    /// starting at about its own speed on a decelerating curve.
    static func settleDuration(distance: CGFloat, speedTowardTarget speed: CGFloat) -> TimeInterval {
        guard speed > 0, distance > 0 else { return maxSettleDuration }
        return min(max(TimeInterval(2 * distance / speed), minSettleDuration), maxSettleDuration)
    }
}

/// The area a sheet dims behind it; automation finds it by its class name, as it finds UIKit's.
final class LxSheetDimmingView: UIView {}

/// Edge-attached bottom sheet for `LxAppSheetViewController`. UIKit's sheet floats inset
/// from the screen edges at partial detents since iOS 26, with no opt-out.
@MainActor
internal final class LxAppSheetPresentationController: UIPresentationController,
    UIGestureRecognizerDelegate
{
    private typealias M = LxAppSheetMetrics

    private let dimmingView = LxSheetDimmingView()
    private let grabber = LxAppSheetGrabber()
    private var pan: UIPanGestureRecognizer?
    private(set) var isExpanded = false
    private var dragStartY: CGFloat?
    /// The downward speed of the drag that dismissed the sheet, for its slide-out.
    private(set) var releaseVelocity: CGFloat = 0
    private var settleGeneration = 0

    private var sheet: LxAppSheetViewController? {
        presentedViewController as? LxAppSheetViewController
    }

    private var expandable: Bool { sheet?.sheetOptions.expandable ?? false }

    override init(presentedViewController: UIViewController, presenting: UIViewController?) {
        super.init(presentedViewController: presentedViewController, presenting: presenting)
        dimmingView.backgroundColor = HostRole.color(
            "scrim", light: .black.withAlphaComponent(0.4), dark: .black.withAlphaComponent(0.6))
        dimmingView.addGestureRecognizer(
            UITapGestureRecognizer(target: self, action: #selector(dimmingTapped)))
        grabber.onActivate = { [weak self] in self?.toggleExpanded() ?? false }
        NotificationCenter.default.addObserver(
            self, selector: #selector(keyboardWillShow(_:)),
            name: UIResponder.keyboardWillShowNotification, object: nil)
    }

    private func heights(in container: UIView) -> (compact: CGFloat, expanded: CGFloat) {
        let maxHeight = container.bounds.height - container.safeAreaInsets.top - M.expandedTopGap
        let ratio = sheet?.sheetOptions.heightRatio ?? LxAppSheetOptions.defaultHeightRatio
        let compact = min(max((maxHeight * ratio).rounded(), M.minCompactHeight), maxHeight)
        return (compact, maxHeight)
    }

    private func sheetFrame(expanded: Bool) -> CGRect {
        guard let container = containerView else { return .zero }
        let sizes = heights(in: container)
        let height = expanded ? sizes.expanded : sizes.compact
        return CGRect(x: 0, y: container.bounds.maxY - height,
                      width: container.bounds.width, height: height)
    }

    override var frameOfPresentedViewInContainerView: CGRect {
        sheetFrame(expanded: isExpanded)
    }

    override func presentationTransitionWillBegin() {
        guard let container = containerView, let presented = presentedView else { return }
        dimmingView.frame = container.bounds
        dimmingView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        dimmingView.alpha = 0
        container.insertSubview(dimmingView, at: 0)

        presented.layer.cornerRadius = M.cornerRadius
        presented.layer.cornerCurve = .continuous
        presented.layer.maskedCorners = [.layerMinXMinYCorner, .layerMaxXMinYCorner]
        presented.clipsToBounds = true

        // The content controller is in place since viewDidLoad: the grabber rises with it.
        grabber.translatesAutoresizingMaskIntoConstraints = false
        presented.addSubview(grabber)
        NSLayoutConstraint.activate([
            grabber.centerXAnchor.constraint(equalTo: presented.centerXAnchor),
            grabber.topAnchor.constraint(equalTo: presented.topAnchor, constant: M.grabberTop),
            grabber.widthAnchor.constraint(equalToConstant: M.grabberWidth),
            grabber.heightAnchor.constraint(equalToConstant: M.grabberHeight),
        ])
        updateGrabber()

        let pan = UIPanGestureRecognizer(target: self, action: #selector(handlePan(_:)))
        pan.delegate = self
        presented.addGestureRecognizer(pan)
        self.pan = pan

        animateAlongside { self.dimmingView.alpha = 1 }
    }

    override func presentationTransitionDidEnd(_ completed: Bool) {
        if !completed { dimmingView.removeFromSuperview() }
    }

    override func dismissalTransitionWillBegin() {
        dragStartY = nil
        settleGeneration += 1
        holdSurfaceReports(false)
        animateAlongside { self.dimmingView.alpha = 0 }
    }

    override func dismissalTransitionDidEnd(_ completed: Bool) {
        if completed {
            dimmingView.removeFromSuperview()
            NotificationCenter.default.removeObserver(self)
        }
    }

    override func containerViewWillLayoutSubviews() {
        super.containerViewWillLayoutSubviews()
        guard dragStartY == nil, !presentedViewController.isBeingDismissed,
              !presentedViewController.isBeingPresented else { return }
        presentedView?.frame = frameOfPresentedViewInContainerView
        presentedView?.bringSubviewToFront(grabber)
    }

    /// The sheet's options changed while it shows: a drag in progress ends where it is.
    func optionsDidChange() {
        cancelDrag()
        if !expandable { isExpanded = false }
        updateGrabber()
        // Still rising: the transition lands it on the new frame.
        guard isSettledOnScreen else { return }
        settle(velocity: 0, notifyDetent: true)
    }

    private func holdSurfaceReports(_ hold: Bool) {
        sheet?.contentController.holdsSurfaceReports = hold
    }

    private func updateGrabber() {
        grabber.isAccessibilityElement = expandable
        grabber.accessibilityLabel = L10n.string(isExpanded ? "lx_sheet_collapse" : "lx_sheet_expand")
    }

    private func animateAlongside(_ animation: @escaping () -> Void) {
        if let coordinator = presentedViewController.transitionCoordinator {
            coordinator.animate(alongsideTransition: { _ in animation() })
        } else {
            animation()
        }
    }

    private var canDismissByUser: Bool { !presentedViewController.isModalInPresentation }

    private var isSettledOnScreen: Bool {
        !presentedViewController.isBeingPresented && !presentedViewController.isBeingDismissed
            && sheet?.isDismissing == false
    }

    @objc private func dimmingTapped() {
        _ = sheet?.dismissByUser()
    }

    /// The grabber's accessibility activation: the other detent.
    private func toggleExpanded() -> Bool {
        guard expandable, isSettledOnScreen else { return false }
        cancelDrag()
        isExpanded.toggle()
        settle(velocity: 0, notifyDetent: true)
        return true
    }

    /// A field focused in a compact sheet leaves little room above the keyboard.
    @objc private func keyboardWillShow(_ note: Notification) {
        guard expandable, !isExpanded, dragStartY == nil, isSettledOnScreen,
              let presented = presentedView, presented.window != nil,
              let end = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect,
              presented.convert(end, from: nil).minY < presented.bounds.maxY
        else { return }
        isExpanded = true
        settle(velocity: 0, notifyDetent: true)
    }

    // MARK: - Dragging

    func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
        guard let pan = recognizer as? UIPanGestureRecognizer, let presented = presentedView,
              isSettledOnScreen
        else { return false }
        // Judged where the finger went down: it has moved past the slop by now.
        let translation = pan.translation(in: presented)
        let downY = pan.location(in: presented).y - translation.y
        return downY <= M.dragBand && abs(translation.y) > abs(translation.x)
    }

    private func cancelDrag() {
        guard dragStartY != nil, let pan else { return }
        dragStartY = nil
        pan.isEnabled = false
        pan.isEnabled = true
    }

    @objc private func handlePan(_ pan: UIPanGestureRecognizer) {
        guard let container = containerView, let presented = presentedView, let sheet else { return }
        let sizes = heights(in: container)
        let compactTop = container.bounds.maxY - sizes.compact
        let highest = container.bounds.maxY - (expandable ? sizes.expanded : sizes.compact)

        switch pan.state {
        case .began:
            // Catch a settle in flight where it is on screen, not at its target.
            let current = presented.layer.presentation()?.frame ?? presented.frame
            let dim = CGFloat(dimmingView.layer.presentation()?.opacity ?? Float(dimmingView.alpha))
            presented.layer.removeAllAnimations()
            dimmingView.layer.removeAllAnimations()
            presented.frame = current
            dimmingView.alpha = dim
            dragStartY = current.minY
            settleGeneration += 1
            holdSurfaceReports(true)
        case .changed:
            guard let start = dragStartY else { return }
            var y = start + pan.translation(in: container).y
            if y < highest { y = highest - M.rubberBand(highest - y) }
            if !canDismissByUser, y > compactTop { y = compactTop + M.rubberBand(y - compactTop) }
            // Growing fills down to the bottom edge; shrinking past compact slides it out.
            let height = max(container.bounds.maxY - y, sizes.compact)
            presented.frame = CGRect(x: 0, y: y, width: container.bounds.width, height: height)
            dimmingView.alpha = 1 - min(1, max(0, y - compactTop) / sizes.compact)
        case .ended, .cancelled, .failed:
            guard dragStartY != nil else { return }
            dragStartY = nil
            // A drag the system took away carries no intent.
            let velocity = pan.state == .ended ? pan.velocity(in: container).y : 0
            let top = presented.frame.minY
            let projected = top + velocity * M.flingProjection
            var stops: [(y: CGFloat, target: Int)] = [(compactTop, 0)]
            if expandable { stops.append((highest, 1)) }
            if canDismissByUser { stops.append((container.bounds.maxY, -1)) }
            let target = stops.min { abs($0.y - projected) < abs($1.y - projected) }?.target ?? 0
            if target == -1 {
                releaseVelocity = max(velocity, 0)
                if sheet.dismissByUser() { return }
                releaseVelocity = 0
            }
            let expand = target == 1
            let changed = expand != isExpanded
            isExpanded = expand
            settle(velocity: velocity, notifyDetent: changed)
        default:
            break
        }
    }

    private func settle(velocity: CGFloat, notifyDetent: Bool) {
        guard let presented = presentedView else { return }
        let target = frameOfPresentedViewInContainerView
        let distance = target.minY - presented.frame.minY
        let towardTarget = distance == 0 ? 0 : velocity * (distance > 0 ? 1 : -1)
        let duration = M.settleDuration(distance: abs(distance), speedTowardTarget: towardTarget)
        let springVelocity = abs(distance) > 1 ? max(towardTarget, 0) / abs(distance) : 0
        settleGeneration += 1
        let generation = settleGeneration
        holdSurfaceReports(true)
        UIView.animate(withDuration: duration, delay: 0, usingSpringWithDamping: 1,
                       initialSpringVelocity: springVelocity,
                       options: [.allowUserInteraction, .beginFromCurrentState]) {
            presented.frame = target
            self.dimmingView.alpha = 1
        } completion: { _ in
            guard generation == self.settleGeneration, self.dragStartY == nil else { return }
            self.holdSurfaceReports(false)
        }
        updateGrabber()
        if notifyDetent { sheet?.detentDidChange() }
    }
}

/// The sheet's drag handle: drawing only for touch; for VoiceOver a button that changes
/// the detent.
private final class LxAppSheetGrabber: UIView {
    var onActivate: (() -> Bool)?

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = HostRole.color("line-strong-on-overlay", .tertiaryLabel)
        layer.cornerRadius = LxAppSheetMetrics.grabberHeight / 2
        isUserInteractionEnabled = false
        accessibilityTraits = .button
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    override func accessibilityActivate() -> Bool {
        onActivate?() ?? false
    }
}

/// Slides the sheet up from, and back down past, the bottom edge.
@MainActor
internal final class LxAppSheetTransition: NSObject, UIViewControllerAnimatedTransitioning {
    private let presenting: Bool

    init(presenting: Bool) {
        self.presenting = presenting
    }

    func transitionDuration(using context: UIViewControllerContextTransitioning?) -> TimeInterval {
        guard !presenting, let view = context?.view(forKey: .from),
              let container = context?.containerView else {
            return LxAppSheetMetrics.enterDuration
        }
        let controller = context?.viewController(forKey: .from)?.presentationController
        let speed = (controller as? LxAppSheetPresentationController)?.releaseVelocity ?? 0
        return LxAppSheetMetrics.exitDuration(
            remaining: max(container.bounds.maxY - view.frame.minY, 0),
            height: view.frame.height, speed: speed)
    }

    func animateTransition(using context: UIViewControllerContextTransitioning) {
        let container = context.containerView
        let key: UITransitionContextViewControllerKey = presenting ? .to : .from
        guard let controller = context.viewController(forKey: key),
              let view = context.view(forKey: presenting ? .to : .from) else {
            context.completeTransition(!context.transitionWasCancelled)
            return
        }
        let duration = transitionDuration(using: context)
        var target: CGRect
        if presenting {
            target = context.finalFrame(for: controller)
            container.addSubview(view)
            view.frame = target.offsetBy(dx: 0, dy: container.bounds.maxY - target.minY)
            UIView.animate(withDuration: duration, delay: 0, usingSpringWithDamping: 1,
                           initialSpringVelocity: 0, options: []) {
                view.frame = target
            } completion: { _ in
                context.completeTransition(!context.transitionWasCancelled)
            }
            return
        }
        target = view.frame
        target.origin.y = container.bounds.maxY
        let flung = ((controller.presentationController as? LxAppSheetPresentationController)?
            .releaseVelocity ?? 0) > 0
        // A flung sheet keeps the finger's pace; one let go of or tapped away accelerates out.
        UIView.animate(withDuration: duration, delay: 0,
                       options: flung ? [.curveLinear] : [.curveEaseIn]) {
            view.frame = target
        } completion: { _ in
            context.completeTransition(!context.transitionWasCancelled)
        }
    }
}
#endif
