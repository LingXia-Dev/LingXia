import WebKit
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// An `alert`, `confirm` or `prompt` of a web document, titled with the host that asked. The
/// WebView runtime finds this class by name.
@MainActor
@objc(LingXiaWebDialog)
final class WebDialog: NSObject {
    /// Numbered as the runtime sends them.
    enum Kind: Int {
        case alert, confirm, prompt
    }

    /// Goes out once. An alert UIKit or AppKit throws away unanswered counts as Cancel.
    private final class Answer {
        private var send: (@MainActor (Bool, String?) -> Void)?

        init(_ send: @escaping @MainActor (Bool, String?) -> Void) { self.send = send }

        @MainActor func callAsFunction(_ accepted: Bool, _ text: String? = nil) {
            send?(accepted, text)
            send = nil
        }

        deinit {
            guard let send else { return }
            DispatchQueue.main.async { send(false, nil) }
        }
    }

    #if os(macOS)
    let alert: NSAlert
    private weak var parent: NSWindow?

    private init(_ alert: NSAlert, on parent: NSWindow) {
        self.alert = alert
        self.parent = parent
    }
    #else
    /// UIKit holds it while it shows. Held here too, one it refused would never be answered.
    private weak var alert: UIAlertController?
    /// UIKit ignores a dismissal while an alert is still coming up.
    private var isUp = false
    private var isLeaving = false

    private init(_ alert: UIAlertController) { self.alert = alert }
    #endif

    /// Nil when the web view is on no screen: the caller answers Cancel.
    @objc(showOver:kind:title:message:defaultText:answer:)
    static func show(over webView: WKWebView, kind: Int, title: String, message: String,
                     defaultText: String?,
                     answer: @escaping @MainActor (Bool, String?) -> Void) -> WebDialog? {
        guard let kind = Kind(rawValue: kind) else { return nil }
        return present(over: webView, kind: kind, title: title, message: message,
                       defaultText: defaultText ?? "", answer: Answer(answer))
    }

    #if os(macOS)
    private static func present(over webView: WKWebView, kind: Kind, title: String,
                                message: String, defaultText: String,
                                answer: Answer) -> WebDialog? {
        guard let window = webView.window, window.isVisible else { return nil }
        let alert = NSAlert()
        alert.messageText = title
        alert.informativeText = shortened(message)
        alert.addButton(withTitle: "").followLanguage { $0.title = L10n.string("lx_common_ok") }
        if kind != .alert {
            let cancel = alert.addButton(withTitle: "")
            cancel.followLanguage { $0.title = L10n.string("lx_common_cancel") }
            cancel.keyEquivalent = "\u{1b}"
        }
        var field: NSTextField?
        if kind == .prompt {
            let input = NSTextField(string: defaultText)
            input.frame.size.width = 240
            alert.accessoryView = input
            alert.window.initialFirstResponder = input
            field = input
        }
        alert.beginSheetModal(for: window) { response in
            answer(response == .alertFirstButtonReturn, field?.stringValue)
        }
        return WebDialog(alert, on: window)
    }

    /// An `NSAlert` grows with its text, and a page may send enough to push the buttons off the
    /// screen.
    static func shortened(_ message: String) -> String {
        let lines = message.split(separator: "\n", maxSplits: 24, omittingEmptySubsequences: false)
        let text = lines.prefix(24).joined(separator: "\n").prefix(1500)
        return text.count < message.count ? text + "…" : message
    }

    @objc func dismiss() {
        // `sheets` also holds one that waits behind another sheet, which has no `sheetParent` yet.
        guard let parent, parent.sheets.contains(alert.window) else { return }
        parent.endSheet(alert.window, returnCode: .cancel)
    }
    #else
    private static func present(over webView: WKWebView, kind: Kind, title: String,
                                message: String, defaultText: String,
                                answer: Answer) -> WebDialog? {
        guard var top = webView.window?.rootViewController else { return nil }
        while let presented = top.presentedViewController, !presented.isBeingDismissed {
            top = presented
        }
        let alert = UIAlertController(title: title, message: message, preferredStyle: .alert)
        if kind == .prompt {
            alert.addTextField { $0.text = defaultText }
        }
        if kind != .alert {
            alert.addAction(HostChrome.alertAction(
                title: L10n.string("lx_common_cancel"), style: .cancel) { answer(false) })
        }
        let ok = HostChrome.alertAction(title: L10n.string("lx_common_ok"), style: .default) {
            [weak alert] in answer(true, alert?.textFields?.first?.text)
        }
        alert.addAction(ok)
        alert.preferredAction = ok
        let dialog = WebDialog(alert)
        top.present(alert, animated: true) {
            dialog.isUp = true
            if dialog.isLeaving { dialog.dismiss() }
        }
        return dialog
    }

    /// Takes down this alert and no other: UIKit dismisses what an alert has presented instead of
    /// the alert itself.
    @objc func dismiss() {
        isLeaving = true
        guard let alert else { return }
        alert.view.isHidden = true
        guard isUp else { return }
        guard alert.presentedViewController == nil else {
            // It may be the app's own, so it stays until it is answered. No event tells when.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { self.dismiss() }
            return
        }
        alert.dismiss(animated: false)
    }
    #endif
}
