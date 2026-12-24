import Foundation
#if os(iOS)
import CLingXiaRustAPI
import UIKit

/// Window overlays: a see-through GPU page in a view over the active scene's topmost LingXia
/// presentation (the lxapp, or a float surface's window), below the viewers that presentation
/// shows. Rust knows the scene as window 1. Rust calls these on the main thread.
public enum GpuOverlays {
    @MainActor private static var hosts: [Int64: GpuOverlayHost] = [:]
    @MainActor private static var observers: [NSObjectProtocol] = []
    static let window: UInt64 = 1

    /// Tell Rust the scene holds every lxapp, and follow windows coming and going; once.
    static func start() {
        MainActor.assumeIsolated {
            guard observers.isEmpty else { return }
            gpuOverlayPresents("", window, false)
            let center = NotificationCenter.default
            for name in [UIWindow.didBecomeVisibleNotification, UIWindow.didBecomeHiddenNotification] {
                observers.append(center.addObserver(forName: name, object: nil, queue: .main) { _ in
                    MainActor.assumeIsolated { restack() }
                })
            }
            // A kept overlay holds a surface; the app gives it back in the background.
            for name in [UIApplication.didEnterBackgroundNotification, UIApplication.didReceiveMemoryWarningNotification] {
                observers.append(center.addObserver(forName: name, object: nil, queue: .main) { _ in
                    gpuOverlayRelease()
                })
            }
            // Low memory: hidden pages give up what they rebuild when shown, as on Android.
            observers.append(center.addObserver(forName: UIApplication.didReceiveMemoryWarningNotification, object: nil, queue: .main) { _ in
                gpuMemoryPressure()
            })
        }
    }

    /// A LingXia presentation came or went: every overlay moves over the topmost one.
    @MainActor static func restack() {
        hosts.values.forEach { $0.restack() }
    }

    static func open(token: Int64, window: UInt64, whole: Bool) -> Bool {
        MainActor.assumeIsolated {
            guard window == Self.window, let host = GpuOverlayHost(token: token) else { return false }
            hosts[token] = host
            return true
        }
    }

    static func input(token: Int64, block: Bool) {
        MainActor.assumeIsolated { hosts[token]?.block(block) }
    }

    static func focus(token: Int64, focused: Bool) {
        MainActor.assumeIsolated { hosts[token]?.focus(focused) }
    }

    /// `page` moved or came on screen: the overlays that look at it follow.
    @MainActor static func pageMoved(_ page: GpuPageView) {
        hosts.values.forEach { $0.follow(page) }
    }

    static func beneath(token: Int64, page: Int64) {
        MainActor.assumeIsolated { hosts[token]?.look(at: GpuPages.existingView(for: page)) }
    }

    static func close(token: Int64) {
        MainActor.assumeIsolated { hosts.removeValue(forKey: token)?.close() }
    }

    static func hide(token: Int64) {
        MainActor.assumeIsolated { hosts[token]?.hide() }
    }

    static func show(token: Int64) {
        MainActor.assumeIsolated { hosts[token]?.show() }
    }

    /// The view the overlay sits on: the topmost LingXia controller in the active scene's top
    /// window that holds one. System viewers presented from it stay above.
    @MainActor static func presentation() -> UIViewController? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        guard let scene = scenes.first(where: { $0.activationState == .foregroundActive }) ?? scenes.first else {
            return nil
        }
        // Later windows of a level are above earlier ones; system windows (the keyboard's) are
        // skipped, and so are windows that take no touches, where a dialog could not be pressed.
        let windows = scene.windows.enumerated()
            .filter {
                !$0.element.isHidden && $0.element.isUserInteractionEnabled && !($0.element is TouchThroughWindow)
                    && $0.element.rootViewController != nil && isAppWindow($0.element)
            }
            .sorted { ($0.element.windowLevel.rawValue, $0.offset) < ($1.element.windowLevel.rawValue, $1.offset) }
            .map(\.element)
        guard var top = windows.last?.rootViewController else { return nil }
        while let presented = top.presentedViewController, !presented.isBeingDismissed, isLingXia(presented) {
            top = presented
        }
        return top
    }

    private static func isAppWindow(_ window: UIWindow) -> Bool {
        type(of: window) == UIWindow.self || !NSStringFromClass(type(of: window)).hasPrefix("UI")
    }

    /// An lxapp presented over the host; any other controller (a picker, a viewer) stays above.
    private static func isLingXia(_ controller: UIViewController) -> Bool {
        let shown = (controller as? UINavigationController)?.viewControllers.first ?? controller
        return shown is LxAppViewController
    }
}

/// Holds the overlay's page: touches pass through unless it blocks.
@MainActor
final class GpuOverlayView: UIView {
    var blocking = false
    weak var host: GpuOverlayHost?

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        guard blocking else { return nil }
        return super.hitTest(point, with: event) ?? self
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        host?.place()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        // The presentation it sat on went away: it moves to the one now on top.
        if window == nil, let host {
            DispatchQueue.main.async { [weak host] in host?.restack() }
        }
    }
}

@MainActor
final class GpuOverlayHost: NSObject {
    let token: Int64
    let page: GpuPageView
    let view = GpuOverlayView()
    /// The responder a dialog took focus from, given it back when the dialog goes.
    private weak var previous: UIResponder?
    private var closed = false
    /// The page the overlay's glass looks at.
    private weak var beneath: GpuPageView?

    init?(token: Int64) {
        guard GpuOverlays.presentation() != nil else { return nil }
        self.token = token
        page = GpuPages.view(for: token)
        page.seeThrough = true
        super.init()
        view.host = self
        view.backgroundColor = .clear
        view.isOpaque = false
        page.frame = view.bounds
        page.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(page)
        restack()
    }

    func restack() {
        guard !closed, let parent = GpuOverlays.presentation()?.view else { return }
        if view.superview !== parent {
            view.removeFromSuperview()
            view.frame = parent.bounds
            view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            parent.addSubview(view)
        } else {
            parent.bringSubviewToFront(view)
        }
    }

    func look(at page: GpuPageView?) {
        beneath = page
        place()
    }

    func follow(_ page: GpuPageView) {
        if beneath === page { place() }
    }

    /// Tells the renderer where the page lies on the overlay: it can sit in a pane.
    func place() {
        guard let beneath, beneath.window != nil, beneath.window === view.window,
              view.bounds.width > 0, view.bounds.height > 0 else { return }
        let box = beneath.convert(beneath.bounds, to: view)
        gpuOverlayPlace(
            token, Float(box.minX / view.bounds.width), Float(box.minY / view.bounds.height),
            Float(box.width / view.bounds.width), Float(box.height / view.bounds.height))
    }

    func block(_ block: Bool) {
        view.blocking = block
        // A dialog hides what is under it from VoiceOver, as any modal does.
        view.accessibilityViewIsModal = block
        restack()
        UIAccessibility.post(notification: .screenChanged, argument: nil)
    }

    func focus(_ focused: Bool) {
        if focused {
            let current = UIResponder.lxCurrentFirstResponder()
            // A page's text input has no editor to come back to: the page itself takes the keys.
            previous = (current as? GpuTextInputView)?.page ?? (current as? GpuCredentialFields.Field)?.superview ?? current
            // Taking focus hides the soft keyboard; a hardware keyboard's Escape reaches the page.
            current?.resignFirstResponder()
            _ = page.becomeFirstResponder()
        } else {
            page.releaseKeyboard()
            previous?.becomeFirstResponder()
            previous = nil
        }
    }

    /// Kept out of sight, so the next item shows without a new page.
    func hide() {
        if view.blocking { block(false) }
        if page.holdsKeyboard { focus(false) }
        view.isHidden = true
        // On the GPU the presenter keeps its surface for the next item.
        if page.clearCpuContents() { gpuPageTrim(token) }
    }

    func show() {
        view.isHidden = false
        restack()
        page.redrawCpuIfNeeded()
    }

    func close() {
        closed = true
        if page.holdsKeyboard { focus(false) }
        view.host = nil
        view.removeFromSuperview()
        GpuPages.dispose(token: token)
    }
}

extension UIResponder {
    private static weak var lxFound: UIResponder?

    /// The window's first responder: the one that answers an action sent to nobody.
    @MainActor static func lxCurrentFirstResponder() -> UIResponder? {
        lxFound = nil
        UIApplication.shared.sendAction(#selector(lxReportFirstResponder), to: nil, from: nil, for: nil)
        return lxFound
    }

    @objc private func lxReportFirstResponder() {
        UIResponder.lxFound = self
    }
}
#endif
