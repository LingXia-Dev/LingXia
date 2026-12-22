#if os(iOS)
import UIKit

/// The one system picker or sheet this host shows at a time, across every lxapp. It is open while
/// its controller is on screen and not leaving, so it frees itself however that controller goes.
/// The lxapp's own gate waits for the answer instead: a host dismissal that takes the picker down
/// tells no delegate, so it calls `abandon(presentedBy:)` to answer canceled.
@MainActor
enum SystemPickerGate {
    private static weak var holder: UIViewController?
    private static var abandoned: (() -> Void)?
    /// Reserved while a present waits for the previous picker's dismissal to finish.
    private static var waiting = false
    /// Between `present` and its completion: UIKit may present a remote picker asynchronously.
    private static var presenting = false

    /// The business code a refused picker answers with: `E_INVALID_STATE` `pickerOpen`.
    static let pickerOpenCode = "4005"

    static var isOpen: Bool {
        if waiting { return true }
        guard let holder else { return false }
        if presenting { return true }
        return holder.presentingViewController != nil && !holder.isBeingDismissed
    }

    /// Presents `controller`, once a controller leaving the presenter is gone. `configure` gets the
    /// controller it is presented from, just before. Nothing is shown and `refused` runs when
    /// another picker is up (`busy`), or when nothing can present now: off-window, already
    /// presenting, or the presentation did not take. `abandoned` answers a host dismissal.
    static func present(
        _ controller: UIViewController,
        from presenter: UIViewController,
        configure: @escaping (UIViewController) -> Void = { _ in },
        abandoned: @escaping () -> Void,
        refused: @escaping (_ busy: Bool) -> Void
    ) {
        guard !isOpen else {
            refused(true)
            return
        }
        // Mid-dismissal the topmost controller is the one leaving: present from what it uncovers.
        var target = presenter
        var leaving = presenter.presentedViewController
        if presenter.isBeingDismissed, let parent = presenter.presentingViewController {
            target = parent
            leaving = presenter
        }
        let show = {
            SystemPickerGate.waiting = false
            // A cancelled swipe-down leaves the old controller up: busy if it is a picker.
            guard target.viewIfLoaded?.window != nil, !target.isBeingDismissed,
                  target.presentedViewController == nil else {
                refused(SystemPickerGate.isOpen)
                return
            }
            configure(target)
            SystemPickerGate.holder = controller
            SystemPickerGate.abandoned = abandoned
            SystemPickerGate.presenting = true
            target.present(controller, animated: true) {
                if SystemPickerGate.holder === controller { SystemPickerGate.presenting = false }
            }
            // A refused presentation never completes; one that took is on a window by now.
            DispatchQueue.main.asyncAfter(deadline: .now() + 2) {
                guard SystemPickerGate.holder === controller, SystemPickerGate.presenting,
                      controller.viewIfLoaded?.window == nil else { return }
                SystemPickerGate.holder = nil
                SystemPickerGate.abandoned = nil
                SystemPickerGate.presenting = false
                refused(false)
            }
        }
        if let leaving, leaving.isBeingDismissed, let transition = leaving.transitionCoordinator {
            waiting = true
            let queued = transition.animate(alongsideTransition: nil) { _ in
                MainActor.assumeIsolated { show() }
            }
            if !queued { show() }
        } else {
            show()
        }
    }

    /// Answers the open picker as canceled when dismissing `host` takes it down too.
    static func abandon(presentedBy host: UIViewController) {
        guard isOpen, let holder, let answer = abandoned else { return }
        var presenting = holder.presentingViewController
        while let current = presenting, !isWithin(current, host) {
            presenting = current.presentingViewController
        }
        guard presenting != nil else { return }
        SystemPickerGate.holder = nil
        abandoned = nil
        SystemPickerGate.presenting = false
        answer()
    }

    private static func isWithin(_ controller: UIViewController, _ host: UIViewController) -> Bool {
        var node: UIViewController? = controller
        while let current = node {
            if current === host { return true }
            node = current.parent
        }
        return false
    }
}
#endif
