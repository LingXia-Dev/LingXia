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
        override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? { nil }
    }

    private unowned let page: GpuPageView
    private var fields: [String: Field] = [:]
    private var generation: UInt64 = 0
    /// The keyboard is moving between the page and a field: neither resign blurs the core.
    private(set) var handingOff = false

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
    func presented(generation: UInt64) {
        self.generation = generation
        // AutoFill reads the whole form when a field focuses, so the fields exist beforehand.
        place()
        if let field = focused, let editor = page.ime.editor, editor.identity == field.identity,
           field.markedTextRange == nil, field.text != editor.text {
            field.text = editor.text
        }
    }

    /// One field per credential editor in the presented frame, laid over its rect.
    private func place() {
        let json = gpuPageCredentialFields(page.token).toString()
        let list = (try? JSONDecoder().decode([GpuCredentialField].self, from: Data(json.utf8))) ?? []
        var seen = Set<String>()
        for credential in list where credential.rect.count == 4 {
            seen.insert(credential.id)
            let field = fields[credential.id] ?? make(credential.id)
            field.isSecureTextEntry = credential.secure
            field.textContentType = Self.contentType(credential.kind)
            field.frame = CGRect(x: CGFloat(credential.rect[0]), y: CGFloat(credential.rect[1]),
                                 width: CGFloat(credential.rect[2]), height: CGFloat(credential.rect[3]))
            if credential.value != field.core {
                field.core = credential.value
                if !field.isFirstResponder { field.text = credential.value }
            }
        }
        for (identity, field) in fields where !seen.contains(identity) {
            if field.isFirstResponder { handOff { _ = field.resignFirstResponder() } }
            field.removeFromSuperview()
            fields.removeValue(forKey: identity)
        }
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
        page.addSubview(field)
        fields[identity] = field
        return field
    }

    /// The focused field takes the connected editor's keyboard as the page would.
    private func configure(_ field: Field) {
        field.keyboardType = page.keyboardType
        field.returnKeyType = page.returnKeyType
        field.autocapitalizationType = page.autocapitalizationType
        field.autocorrectionType = page.autocorrectionType
        field.spellCheckingType = page.spellCheckingType
        field.isSecureTextEntry = page.isSecureTextEntry
        field.textContentType = page.textContentType
    }

    @objc private func changed(_ field: Field) {
        guard let editor = page.ime.editor, editor.identity == field.identity else { return }
        let text = field.text ?? ""
        if text != editor.text, editor.replaceAll(text) { page.imeInvalidated() }
        // A fill writes the other fields too; each reaches its own editor.
        for other in fields.values where other !== field {
            guard let value = other.text, value != other.core,
                  let node = page.imeNode(other.identity) else { continue }
            _ = page.ime.edit(node, generation: generation, text: value, start: -1, end: -1)
        }
    }

    func textFieldDidChangeSelection(_ textField: UITextField) {
        guard let field = textField as? Field, field.markedTextRange == nil,
              let editor = page.ime.editor, editor.identity == field.identity,
              let range = field.selectedTextRange else { return }
        let start = field.offset(from: field.beginningOfDocument, to: range.start)
        let end = field.offset(from: field.beginningOfDocument, to: range.end)
        if (start, end) != (editor.anchor, editor.focus) { _ = editor.select(start, end) }
    }

    func textFieldShouldReturn(_ textField: UITextField) -> Bool {
        guard let field = textField as? Field, let editor = page.ime.editor,
              editor.identity == field.identity else { return false }
        _ = editor.submit()
        // A submitted password ends the form: taking its fields away is what offers to save it.
        if field.isSecureTextEntry { release() }
        return false
    }

    func textFieldDidEndEditing(_ textField: UITextField) {
        guard !handingOff, page.ime.isActive else { return }
        page.ime.clear(blur: true, reason: "the credential field resigned first responder")
    }

    /// Removes every field; with text in them, UIKit offers to save the login.
    func release() {
        for field in fields.values {
            if field.isFirstResponder { handOff { _ = field.resignFirstResponder() } }
            field.removeFromSuperview()
        }
        fields.removeAll()
        page.ime.clear(blur: true, reason: "the credential form was submitted")
    }
}
#endif
