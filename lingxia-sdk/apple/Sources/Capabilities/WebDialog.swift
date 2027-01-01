#if !LINGXIA_NO_WEBVIEW
import WebKit
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// An `alert`, `confirm` or `prompt` of a web document, or the login a server asks for, titled
/// with the host that asked. The WebView runtime finds this class by name.
@MainActor
@objc(LingXiaWebDialog)
final class WebDialog: NSObject {
    /// Numbered as the runtime sends them.
    enum Kind: Int {
        case alert, confirm, prompt, login, sendAgain

        /// The browser's own question, not a page's: it comes as keys and can wait for its view.
        var isOurs: Bool { self == .login || self == .sendAgain }
    }

    /// Goes out once. An alert UIKit or AppKit throws away unanswered counts as Cancel, so there is
    /// one only for a dialog that comes up.
    private final class Answer {
        private var send: (@MainActor (Bool, String?, String?) -> Void)?

        init(_ send: @escaping @MainActor (Bool, String?, String?) -> Void) { self.send = send }

        @MainActor func callAsFunction(_ accepted: Bool, _ text: String? = nil, _ password: String? = nil) {
            send?(accepted, text, password)
            send = nil
        }

        deinit {
            guard let send else { return }
            DispatchQueue.main.async { send(false, nil, nil) }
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

    /// Nil when the web view is on no screen: the caller answers Cancel. A question of ours waits for it
    /// instead, and every dialog for the end of full screen, which has a window of its own.
    @objc(showOver:kind:title:message:defaultText:answer:)
    static func ask(over webView: WKWebView, kind: Int, title: String, message: String,
                    defaultText: String?,
                    answer: @escaping @MainActor (Bool, String?, String?) -> Void) -> NSObject? {
        let show: @MainActor () -> WebDialog? = { [weak webView] in
            webView.flatMap {
                Self.show(over: $0, kind: kind, title: title, message: message,
                          defaultText: defaultText, answer: answer)
            }
        }
        let isOurs = Kind(rawValue: kind)?.isOurs == true
        if !webView.fillsScreen {
            if let dialog = show() { return dialog }
            guard isOurs else { return nil }
        }
        return WaitingWebDialog(over: webView, waitsForScreen: isOurs, show: show) {
            answer(false, nil, nil)
        }
    }

    static func show(over webView: WKWebView, kind: Int, title: String, message: String,
                     defaultText: String?,
                     answer: @escaping @MainActor (Bool, String?, String?) -> Void) -> WebDialog? {
        guard let kind = Kind(rawValue: kind) else { return nil }
        return present(over: webView, kind: kind, title: title,
                       message: kind.isOurs ? sentences(message) : message,
                       defaultText: defaultText ?? "", answer: answer)
    }

    /// The keys of our own sentences, one a line.
    private static func sentences(_ keys: String) -> String {
        keys.split(separator: "\n").map { L10n.string(String($0)) }.joined(separator: "\n\n")
    }

    private static func acceptTitle(_ kind: Kind) -> String {
        switch kind {
        case .login: L10n.string("lx_browser_sign_in")
        case .sendAgain: L10n.string("lx_browser_send_again")
        case .alert, .confirm, .prompt: L10n.string("lx_common_ok")
        }
    }

    #if os(macOS)
    private static func present(over webView: WKWebView, kind: Kind, title: String,
                                message: String, defaultText: String,
                                answer: @escaping @MainActor (Bool, String?, String?) -> Void) -> WebDialog? {
        guard let window = webView.window, window.isVisible else { return nil }
        let answer = Answer(answer)
        let alert = NSAlert()
        alert.messageText = title
        alert.informativeText = shortened(message)
        alert.addButton(withTitle: "").followLanguage { $0.title = acceptTitle(kind) }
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
        var password: NSTextField?
        if kind == .login {
            let user = NSTextField(string: "")
            let secret = NSSecureTextField(string: "")
            user.placeholderString = L10n.string("lx_browser_user_name")
            secret.placeholderString = L10n.string("lx_browser_password")
            for input in [user, secret] {
                input.setAccessibilityLabel(input.placeholderString)
                input.widthAnchor.constraint(equalToConstant: 240).isActive = true
            }
            let fields = NSStackView(views: [user, secret])
            fields.orientation = .vertical
            fields.frame.size = fields.fittingSize
            user.nextKeyView = secret
            alert.accessoryView = fields
            alert.window.initialFirstResponder = user
            field = user
            password = secret
        }
        alert.beginSheetModal(for: window) { response in
            answer(response == .alertFirstButtonReturn, field?.stringValue, password?.stringValue)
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
                                answer: @escaping @MainActor (Bool, String?, String?) -> Void) -> WebDialog? {
        guard var top = webView.window?.rootViewController else { return nil }
        while let presented = top.presentedViewController, !presented.isBeingDismissed {
            top = presented
        }
        let answer = Answer(answer)
        let alert = UIAlertController(title: title, message: message, preferredStyle: .alert)
        if kind == .prompt {
            alert.addTextField { $0.text = defaultText }
        }
        if kind == .login {
            alert.addTextField {
                $0.placeholder = L10n.string("lx_browser_user_name")
                $0.textContentType = .username
                $0.autocapitalizationType = .none
                $0.autocorrectionType = .no
            }
            alert.addTextField {
                $0.placeholder = L10n.string("lx_browser_password")
                $0.textContentType = .password
                $0.isSecureTextEntry = true
            }
        }
        if kind != .alert {
            alert.addAction(HostChrome.alertAction(
                title: L10n.string("lx_common_cancel"), style: .cancel) { answer(false) })
        }
        let ok = HostChrome.alertAction(title: acceptTitle(kind), style: .default) { [weak alert] in
            let typed = alert?.textFields
            answer(true, typed?.first?.text, kind == .login ? typed?.last?.text : nil)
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

/// A dialog whose web view is not where it could show. The runtime takes it down like one that does.
@MainActor
private final class WaitingWebDialog: NSObject {
    private weak var webView: WKWebView?
    private let waitsForScreen: Bool
    private let show: @MainActor () -> WebDialog?
    private let cancel: @MainActor () -> Void
    private var dialog: WebDialog?
    private var isWaiting = true
    private var fullScreen: NSKeyValueObservation?

    init(over webView: WKWebView, waitsForScreen: Bool,
         show: @escaping @MainActor () -> WebDialog?, cancel: @escaping @MainActor () -> Void) {
        self.webView = webView
        self.waitsForScreen = waitsForScreen
        self.show = show
        self.cancel = cancel
        super.init()
        if #available(macOS 13.0, *) {
            fullScreen = webView.observe(\.fullscreenState) { [weak self] _, _ in
                // The view is back in its own window only after this.
                Task { @MainActor in self?.tryAgain() }
            }
        }
        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(tryAgain),
                           name: InputReportingWebView.movedToWindow, object: webView)
        #if os(macOS)
        // A window that was closed or in the Dock comes up again.
        center.addObserver(self, selector: #selector(tryAgain),
                           name: NSWindow.didChangeOcclusionStateNotification, object: nil)
        #endif
    }

    @objc private func tryAgain() {
        guard isWaiting, let webView, !webView.fillsScreen else { return }
        dialog = show()
        if dialog == nil, waitsForScreen { return }
        stopWaiting()
        if dialog == nil { cancel() }
    }

    private func stopWaiting() {
        isWaiting = false
        fullScreen = nil
        NotificationCenter.default.removeObserver(self)
    }

    @objc func dismiss() {
        stopWaiting()
        dialog?.dismiss()
    }
}
#endif
