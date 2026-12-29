import Foundation
#if os(iOS)
import UIKit
import CLingXiaRustAPI

/// `CredentialField` of the core's credential model.
struct GpuCredentialField: Decodable {
    let id: String
    let kind: String
    /// Page logical points: x, y, width, height.
    let rect: [Float]
    let value: String
    let secure: Bool
}

/// The core's `fill` input request: values for several editors in one step.
struct GpuFill: Encodable {
    struct Field: Encodable {
        let identity: String
        let text: String
    }
    let op = "fill"
    let fields: [Field]
}

/// Password AutoFill reads and saves only real UIKit text fields, all of a form at once. Every
/// credential editor on the page has an invisible `UITextField` over it from the first frame
/// that shows it: the focused one owns the keyboard and mirrors its text into the core, and a
/// fill that writes the others reaches the core too. The page keeps drawing every field.
@MainActor
final class GpuCredentialFields: NSObject, UITextFieldDelegate {
    /// Takes no touches: the page's own gestures focus, place the caret and select.
    final class Field: UITextField {
        var identity = ""
        /// The editor's value as the core last presented it; a fill differs from it.
        var core = ""
        /// A password, current or new, and not a username.
        var secret = false
        /// Backspace with nothing before the caret, which changes no text here.
        var backspaceAtStart: (() -> Void)?
        /// The editor's undo, not this mirror's own.
        var history: UndoManager?
        override var undoManager: UndoManager? { history }
        override func deleteBackward() {
            if markedTextRange == nil, let range = selectedTextRange, range.isEmpty,
               offset(from: beginningOfDocument, to: range.start) == 0 {
                backspaceAtStart?()
            } else {
                super.deleteBackward()
            }
        }
        override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? { nil }
    }

    private unowned let page: GpuPageView
    private var fields: [String: Field] = [:]
    /// Fields whose editors left while the entry goes on in another step. UIKit offers to save a
    /// form when its filled fields leave the window, so they stay until the entry ends.
    private var left: [Field] = []
    /// The keyboard is moving between the page and a field: neither resign blurs the core.
    private(set) var handingOff = false
    /// The core moved the caret last, so the field takes its selection until it changes its own.
    private var followsCore = false

    init(page: GpuPageView) { self.page = page }

    /// The core connected `editor`. True: a field took the keyboard for it; false: the page keeps it.
    func connect(_ editor: GpuEditorMirror) -> Bool {
        place()
        guard let field = fields[editor.identity] else { return false }
        configure(field)
        if field.markedTextRange == nil, field.text != editor.text { field.text = editor.text }
        if !field.isFirstResponder { handOff { _ = field.becomeFirstResponder() } }
        return true
    }

    /// The core dropped its editor; `hide` takes the keyboard down.
    func disconnect(hide: Bool) {
        guard hide, let field = focused else { return }
        handOff { _ = field.resignFirstResponder() }
    }

    /// Runs `work` without either side's resign blurring the core.
    func handOff(_ work: () -> Void) {
        handingOff = true
        work()
        handingOff = false
    }

    var focused: Field? { fields.values.first { $0.isFirstResponder } }

    /// After a presented frame: fields follow their editors' rects and the core's text.
    func presented() {
        // AutoFill reads the whole form when a field focuses, so the fields exist beforehand.
        place()
        guard let field = focused, let editor = page.ime.editor, editor.identity == field.identity,
              field.markedTextRange == nil else { return }
        if field.text != editor.text { field.text = editor.text }
        let place = { field.position(from: field.beginningOfDocument, offset: $0) }
        if followsCore, !editor.awaitingCore,
           let start = place(min(editor.anchor, editor.focus)), let end = place(max(editor.anchor, editor.focus)) {
            field.selectedTextRange = field.textRange(from: start, to: end)
        }
    }

    func followCore() { followsCore = focused != nil }

    /// One field per credential editor in the presented frame, laid over its rect.
    private func place() {
        let json = gpuPageCredentialFields(page.token).toString()
        let list = (try? JSONDecoder().decode([GpuCredentialField].self, from: Data(json.utf8))) ?? []
        var seen = Set<String>()
        for credential in list where credential.rect.count == 4 {
            seen.insert(credential.id)
            let secret = credential.kind != "username"
            // The next step's field in the last one's place: that one left.
            let last = fields[credential.id].flatMap { $0.secret == secret ? nil : $0 }
            if last != nil { fields.removeValue(forKey: credential.id) }
            let field = fields[credential.id] ?? make(credential.id)
            if last?.isFirstResponder == true { configure(field) }
            field.isSecureTextEntry = credential.secure
            field.secret = secret
            field.textContentType = Self.contentType(credential.kind)
            field.frame = CGRect(x: CGFloat(credential.rect[0]), y: CGFloat(credential.rect[1]),
                                 width: CGFloat(credential.rect[2]), height: CGFloat(credential.rect[3]))
            if credential.value != field.core {
                field.core = credential.value
                if !field.isFirstResponder { field.text = credential.value }
            }
            guard let last else { continue }
            // The core's editor stays connected through the change, and so does the keyboard.
            if last.isFirstResponder { handOff { _ = field.becomeFirstResponder() } }
            leave(last)
        }
        for (identity, field) in fields where !seen.contains(identity) { leave(field) }
        // Another form took their place: what they held was not used. A step that asks for the
        // other kind, the password after the username, keeps them.
        let kinds = Set(fields.values.map(\.secret))
        if left.contains(where: { kinds.contains($0.secret) }) { drop(save: false) }
    }

    private func leave(_ field: Field) {
        if field.isFirstResponder { handOff { _ = field.resignFirstResponder() } }
        if fields[field.identity] === field { fields.removeValue(forKey: field.identity) }
        field.isUserInteractionEnabled = false
        left.append(field)
    }

    /// The page's last autofillable field left: UIKit may offer to save what was entered.
    func ended() {
        place()
        drop(save: true)
    }

    private func drop(save: Bool) {
        for field in left {
            if !save { field.text = nil }
            field.removeFromSuperview()
        }
        left = []
    }

    private static func contentType(_ kind: String) -> UITextContentType? {
        switch kind {
        case "username": .username
        case "password": .password
        case "newPassword": .newPassword
        default: nil
        }
    }

    private func make(_ identity: String) -> Field {
        let field = Field()
        field.identity = identity
        field.delegate = self
        field.borderStyle = .none
        // Full alpha and never hidden, so AutoFill counts them; nothing of them shows.
        field.backgroundColor = .clear
        field.textColor = .clear
        field.tintColor = .clear
        field.isAccessibilityElement = false
        field.accessibilityElementsHidden = true
        field.addTarget(self, action: #selector(changed(_:)), for: .editingChanged)
        field.history = page.textInput.undoManager
        field.backspaceAtStart = { [weak page] in page?.textInput.deleteBackward() }
        page.addSubview(field)
        fields[identity] = field
        return field
    }

    /// The focused field takes the connected editor's keyboard as the page would.
    private func configure(_ field: Field) {
        field.keyboardType = page.textInput.keyboardType
        field.returnKeyType = page.textInput.returnKeyType
        field.autocapitalizationType = page.textInput.autocapitalizationType
        field.autocorrectionType = page.textInput.autocorrectionType
        field.spellCheckingType = page.textInput.spellCheckingType
        field.isSecureTextEntry = page.textInput.isSecureTextEntry
        field.textContentType = page.textInput.textContentType
    }

    /// The user typed in the connected field, or a fill wrote any of them. UIKit fills a form one
    /// field after another, so the others may change after the connected one did.
    @objc private func changed(_ field: Field) {
        guard fields[field.identity] === field else { return }
        let connected = page.ime.editor
        if let connected, connected.identity == field.identity {
            let text = field.text ?? ""
            if text != connected.text, connected.replaceAll(text) { page.imeInvalidated() }
        }
        // What a fill wrote in the fields without the keyboard reaches the core with no focus move.
        let filled = fields.values.compactMap { other -> GpuFill.Field? in
            guard other.identity != connected?.identity, let value = other.text, value != other.core
            else { return nil }
            return GpuFill.Field(identity: other.identity, text: value)
        }
        guard !filled.isEmpty else { return }
        page.imeSend(GpuFill(fields: filled)) { [weak page] reply in
            page?.imeRender(rebuild: reply?.needsViewRender == true)
        }
    }

    func textFieldDidChangeSelection(_ textField: UITextField) {
        guard let field = textField as? Field, field.markedTextRange == nil,
              let editor = page.ime.editor, editor.identity == field.identity,
              let range = field.selectedTextRange else { return }
        let start = field.offset(from: field.beginningOfDocument, to: range.start)
        let end = field.offset(from: field.beginningOfDocument, to: range.end)
        if (start, end) != (min(editor.anchor, editor.focus), max(editor.anchor, editor.focus)), !editor.awaitingCore {
            followsCore = false
            _ = editor.select(start, end)
        }
    }

    /// Typing behind a key goes to the field that has the focus afterwards, not to this one.
    func textField(_ textField: UITextField, shouldChangeCharactersIn range: NSRange,
                   replacementString string: String) -> Bool {
        guard textField.isFirstResponder else { return true }
        return !page.ime.hold(text: { [weak page] in
            if string.isEmpty { page?.textInput.deleteBackward() } else { page?.textInput.insertText(string) }
        })
    }

    func textFieldShouldReturn(_ textField: UITextField) -> Bool {
        if page.ime.hold({ [weak page] in page?.textInput.insertText("\n") }) { return false }
        guard let field = textField as? Field, let editor = page.ime.editor,
              editor.identity == field.identity else { return false }
        // The page may refuse what was entered: the fields stay until it takes its own away, and
        // `ended` is what offers to save.
        page.ime.returnKey()
        return false
    }

    func textFieldDidEndEditing(_ textField: UITextField) {
        guard !handingOff, page.ime.isActive else { return }
        page.ime.clear(blur: true, reason: "the credential field resigned first responder")
    }
}
#endif
