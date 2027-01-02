#if !LINGXIA_NO_WEBVIEW
#if os(macOS) || os(iOS)
import WebKit
#if os(iOS)
import UIKit
#else
import AppKit
#endif

/// What a web view's navigation delegate hears of the person's input.
@MainActor
@objc protocol PersonActDelegate {
    /// They tapped, clicked or hit a key in the document. A scroll is none.
    @objc(lingxiaPersonActed) optional func personActed()
}

/// Whether VoiceOver or Switch Control runs: they open a link without a touch or click any view
/// could see, and only the engine can say that the person asked.
@MainActor
func personActsAreHidden() -> Bool {
    #if os(macOS)
    NSWorkspace.shared.isVoiceOverEnabled
    #else
    UIAccessibility.isVoiceOverRunning || UIAccessibility.isSwitchControlRunning
    #endif
}

/// A web view that tells its navigation delegate, which may be one of Rust's, when the person acts.
class InputReportingWebView: WKWebView {
    static let movedToWindow = Notification.Name("LingXiaWebViewMovedToWindow")

    fileprivate func personActed() {
        let personActed = #selector(PersonActDelegate.personActed)
        guard let delegate = navigationDelegate as? NSObject, delegate.responds(to: personActed)
        else { return }
        delegate.perform(personActed)
    }

    #if os(macOS)
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        NotificationCenter.default.post(name: Self.movedToWindow, object: self)
    }

    /// AppKit drops the first press in a window that is not key. Automation's reaches the page
    /// without bringing the app in front.
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        event?.isInjected == true || super.acceptsFirstMouse(for: event)
    }

    override func mouseDown(with event: NSEvent) {
        personActed()
        super.mouseDown(with: event)
    }

    override func rightMouseDown(with event: NSEvent) {
        personActed()
        super.rightMouseDown(with: event)
    }

    override func otherMouseDown(with event: NSEvent) {
        personActed()
        super.otherMouseDown(with: event)
    }

    override func keyDown(with event: NSEvent) {
        personActed()
        super.keyDown(with: event)
    }

    /// Remove the default download entries for nonpersistent views.
    override func willOpenMenu(_ menu: NSMenu, with event: NSEvent) {
        if !configuration.websiteDataStore.isPersistent {
            for item in menu.items where item.identifier?.rawValue.contains("Download") == true {
                menu.removeItem(item)
            }
        }
        super.willOpenMenu(menu, with: event)
    }
    #else
    private lazy var tap: UITapGestureRecognizer = {
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped))
        tap.cancelsTouchesInView = false
        tap.delaysTouchesEnded = false
        tap.delegate = tapWitness
        return tap
    }()
    private let tapWitness = TapWitness()

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil, tap.view == nil { addGestureRecognizer(tap) }
        NotificationCenter.default.post(name: Self.movedToWindow, object: self)
    }

    @objc private func tapped() {
        personActed()
    }

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        personActed()
        super.pressesBegan(presses, with: event)
    }

    /// Sees a tap beside WebKit's own recognizers, and takes it from none of them.
    private final class TapWitness: NSObject, UIGestureRecognizerDelegate {
        func gestureRecognizer(
            _ gestureRecognizer: UIGestureRecognizer,
            shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
        ) -> Bool { true }
    }
    #endif
}
#endif
#endif
