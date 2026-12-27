import Foundation
#if os(iOS)
import UIKit
import CLingXiaRustAPI

/// A UTF-16 offset into the connected editor's text.
final class GpuTextPosition: UITextPosition {
    let offset: Int
    init(_ offset: Int) { self.offset = offset }
}

final class GpuTextRange: UITextRange {
    let range: NSRange
    init(_ range: NSRange) { self.range = range }
    override var start: UITextPosition { GpuTextPosition(range.location) }
    override var end: UITextPosition { GpuTextPosition(range.location + range.length) }
    override var isEmpty: Bool { range.length == 0 }
}

/// A GPU page's editors in UIKit: the focused one takes the keyboard through `textInput`, or
/// through its own field in `credentials`.
extension GpuPageView: GpuImeHost {
    // MARK: GpuImeHost

    func imeRequest(_ message: GpuFrameInputRequestMessage, reply: @escaping (GpuFrameInputReply?) -> Void) {
        imeSend(message, reply: reply)
    }

    func imeSend(_ message: some Encodable, reply: @escaping (GpuFrameInputReply?) -> Void) {
        guard let data = try? JSONEncoder().encode(message), let request = String(data: data, encoding: .utf8)
        else { return reply(nil) }
        nextInputReply += 1
        inputReplies[nextInputReply] = reply
        gpuPageInput(token, request, nextInputReply)
    }

    func inputReply(_ id: UInt64, value: String?) {
        guard let reply = inputReplies.removeValue(forKey: id) else { return }
        reply(value.flatMap { try? JSONDecoder().decode(GpuFrameInputReply.self, from: Data($0.utf8)) })
    }

    func imeRender(rebuild: Bool) { gpuPageRender(token, rebuild) }

    func imeNode(_ identity: String) -> GpuFrameNode? { Self.decodeNode(gpuPageNode(token, identity).toString()) }

    static func decodeNode(_ json: String) -> GpuFrameNode? {
        json.isEmpty ? nil : try? JSONDecoder().decode(GpuFrameNode.self, from: Data(json.utf8))
    }

    func imeConnected(_ editor: GpuEditorMirror) {
        textInput.invalidated()
        // A date or time editor takes its value from the View's own picker, never a keyboard.
        if ime.ime?.picker != nil {
            credentials.handOff { releaseKeyboard() }
            return
        }
        if credentials.connect(editor) { return }
        credentials.handOff {
            if textInput.isFirstResponder {
                textInput.reloadInputViews()
            } else {
                _ = textInput.becomeFirstResponder()
            }
        }
    }

    func imeDisconnected(hide: Bool) {
        textInput.invalidated()
        credentials.disconnect(hide: hide)
        if hide { releaseKeyboard() }
    }

    func imeInvalidated() { textInput.invalidated() }

    func imeHideKeyboard() { releaseKeyboard() }

    func imeCaret(eligible: Bool, editor: GpuEditorMirror?) {
        let shown = eligible && UIApplication.shared.applicationState == .active
        guard let editor else { return gpuPageCaret(token, shown, false, "", 0, 0, -1, -1) }
        gpuPageCaret(token, shown, true, editor.text, Int32(editor.anchor), Int32(editor.focus),
                     Int32(editor.composeStart), Int32(editor.composeEnd))
    }

    /// Undo or redo asked for in the focused editor.
    func askHistory(undo: Bool) {
        if ime.waits, ime.hold({ [weak self] in self?.askHistory(undo: undo) }) { return }
        ime.editor?.history(undo: undo)
    }

    // MARK: Responder

    /// With a hardware keyboard the page takes key presses while no editor does.
    override var canBecomeFirstResponder: Bool { Self.hardwareKeyboard }

    /// The page, its text input or one of its credential fields is the first responder.
    var holdsKeyboard: Bool { isFirstResponder || textInput.isFirstResponder || credentials.focused != nil }

    /// Whichever of them is the first responder stops being it; an editor's view blurs the editor.
    func releaseKeyboard() {
        _ = credentials.focused?.resignFirstResponder()
        if textInput.isFirstResponder { _ = textInput.resignFirstResponder() }
        if isFirstResponder { _ = resignFirstResponder() }
    }

    /// Presses the text input or a credential field leaves come here up the responder chain.
    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let rest = pressesToPage(presses)
        if !rest.isEmpty { super.pressesBegan(rest, with: event) }
    }

    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        keysUp(presses)
        super.pressesEnded(presses, with: event)
    }

    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        keysUp(presses)
        super.pressesCancelled(presses, with: event)
    }
}

/// The system's undo gestures on a GPU page's focused editor, whose steps the core or the page keeps.
final class GpuUndoManager: UndoManager {
    private nonisolated(unsafe) weak var page: GpuPageView?

    init(page: GpuPageView?) {
        self.page = page
        super.init()
    }

    override var canUndo: Bool { MainActor.assumeIsolated { page?.ime.editor?.canUndo ?? false } }
    override var canRedo: Bool { MainActor.assumeIsolated { page?.ime.editor?.canRedo ?? false } }
    override func undo() { MainActor.assumeIsolated { page?.askHistory(undo: true) } }
    override func redo() { MainActor.assumeIsolated { page?.askHistory(undo: false) } }
}

/// UIKit text input for a GPU page's focused editor; the text lives in the core. It lies over the
/// page, in the page's coordinates, and draws nothing.
///
/// A view of its own rather than the page: password AutoFill writes only the focused field of a
/// form that lies inside a text input, and the credential fields lie inside the page.
final class GpuTextInputView: UIView, UITextInput {
    /// Gone when the page is: UIKit may hold the last text input for a while after it left.
    private(set) weak var page: GpuPageView?
    weak var inputDelegate: UITextInputDelegate?
    private var textTokenizer: UITextInputTokenizer?
    private lazy var history = GpuUndoManager(page: page)
    /// What a shake, a three-finger gesture and the keyboard's undo buttons ask.
    override var undoManager: UndoManager? { history }

    init(page: GpuPageView) {
        self.page = page
        super.init(frame: page.bounds)
        autoresizingMask = [.flexibleWidth, .flexibleHeight]
        backgroundColor = .clear
        isOpaque = false
        isAccessibilityElement = false
        accessibilityElementsHidden = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is unavailable") }

    /// Takes no touches: the page's own gestures focus, place the caret and select.
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? { nil }

    /// The text changed behind the keyboard's back: it re-reads everything.
    func invalidated() {
        inputDelegate?.textWillChange(self)
        inputDelegate?.textDidChange(self)
    }

    // MARK: Responder

    /// What the system's gestures and the keyboard's own buttons ask.
    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        guard let page, let editor = page.ime.editor else { return super.canPerformAction(action, withSender: sender) }
        let writable = page.ime.input?.readOnly != true
        switch action {
        case #selector(UIResponderStandardEditActions.copy(_:)): return editor.canCopy
        case #selector(UIResponderStandardEditActions.cut(_:)): return editor.canCut && writable
        case #selector(UIResponderStandardEditActions.paste(_:)): return writable && UIPasteboard.general.numberOfItems > 0
        case #selector(UIResponderStandardEditActions.selectAll(_:)): return editor.length > 0
        default: return super.canPerformAction(action, withSender: sender)
        }
    }

    override func copy(_ sender: Any?) { page?.runEditorAction(.copy) }
    override func cut(_ sender: Any?) { page?.runEditorAction(.cut) }
    override func paste(_ sender: Any?) { page?.runEditorAction(.paste) }
    override func selectAll(_ sender: Any?) { page?.runEditorAction(.selectAll) }

    override var canBecomeFirstResponder: Bool { page?.ime.editor != nil }

    @discardableResult
    override func resignFirstResponder() -> Bool {
        let held = isFirstResponder
        let resigned = super.resignFirstResponder()
        if held, resigned, let page, page.ime.isActive, !page.credentials.handingOff {
            page.ime.clear(blur: true, reason: "the text input resigned first responder")
        }
        return resigned
    }

    // MARK: UITextInputTraits, from the core's keyboard configuration

    var keyboardType: UIKeyboardType {
        get {
            switch page?.ime.ime.flatMap({ GpuFrameKeyboard(rawValue: $0.keyboard) }) {
            case .number: .numberPad
            case .decimal: .decimalPad
            case .phone: .phonePad
            case .email: .emailAddress
            case .search: .webSearch
            default: .default
            }
        }
        set {}
    }

    private static var accessoryKey: UInt8 = 0

    // Number, decimal and phone pads have no Return key: a bar above them carries it.
    override var inputAccessoryView: UIView? {
        guard [.numberPad, .decimalPad, .phonePad].contains(keyboardType) else { return nil }
        let bar: UIToolbar
        if let cached = objc_getAssociatedObject(self, &Self.accessoryKey) as? UIToolbar {
            bar = cached
        } else {
            let key = UIBarButtonItem(
                title: Self.returnKeyTitle(returnKeyType), style: .done, target: self, action: #selector(returnKeyTapped))
            bar = UIToolbar(frame: CGRect(x: 0, y: 0, width: bounds.width, height: 44))
            bar.items = [UIBarButtonItem(barButtonSystemItem: .flexibleSpace, target: nil, action: nil), key]
            bar.sizeToFit()
            objc_setAssociatedObject(self, &Self.accessoryKey, bar, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        }
        bar.items?.last?.title = Self.returnKeyTitle(returnKeyType)
        return bar
    }

    @objc private func returnKeyTapped() {
        insertText("\n")
    }

    private static func returnKeyTitle(_ key: UIReturnKeyType) -> String {
        switch key {
        case .go: L10n.string("lx_gpu_key_go")
        case .next: L10n.string("lx_gpu_key_next")
        case .search: L10n.string("lx_gpu_key_search")
        case .send: L10n.string("lx_gpu_key_send")
        default: L10n.string("lx_common_done")
        }
    }

    var returnKeyType: UIReturnKeyType {
        get {
            switch page?.ime.ime.flatMap({ GpuFrameReturnKey(rawValue: $0.returnKey) }) {
            case .done: .done
            case .go: .go
            case .next: .next
            case .search: .search
            case .send: .send
            default: .default
            }
        }
        set {}
    }

    var autocapitalizationType: UITextAutocapitalizationType {
        get {
            switch page?.ime.ime.flatMap({ GpuFrameCapitalize(rawValue: $0.capitalize) }) {
            case .sentences: .sentences
            case .words: .words
            case .characters: .allCharacters
            default: .none
            }
        }
        set {}
    }

    var autocorrectionType: UITextAutocorrectionType {
        get { page?.ime.ime?.suggestions == false ? .no : .default }
        set {}
    }

    var spellCheckingType: UITextSpellCheckingType {
        get { page?.ime.ime?.suggestions == false ? .no : .default }
        set {}
    }

    var isSecureTextEntry: Bool {
        get { page?.ime.ime?.secure == true }
        set {}
    }

    /// The editor's `autoComplete`, so AutoFill offers saved passwords, codes and contact fields.
    var textContentType: UITextContentType! {
        get { page?.ime.ime?.autoComplete.flatMap(Self.contentType) }
        set {}
    }

    static func contentType(_ token: String) -> UITextContentType? {
        switch token {
        case "username": .username
        case "current-password": .password
        case "new-password": .newPassword
        case "one-time-code": .oneTimeCode
        case "email": .emailAddress
        case "tel": .telephoneNumber
        case "name": .name
        case "given-name": .givenName
        case "family-name": .familyName
        case "street-address": .fullStreetAddress
        case "postal-code": .postalCode
        case "country": .countryName
        case "cc-number": .creditCardNumber
        case "cc-exp": .creditCardExpiration
        case "cc-csc": .creditCardSecurityCode
        case "bday": .birthdate
        default: nil
        }
    }

    // MARK: UIKeyInput

    /// A keyboard is silent about its delete key without text, and the page may want it there.
    var hasText: Bool { page?.ime.editor != nil }

    func insertText(_ text: String) {
        if let ime = page?.ime, ime.waits, ime.hold(text: { [weak self] in self?.insertText(text) }) { return }
        guard let editor = page?.ime.editor else { return }
        // UIKit sends Return as a newline.
        if text == "\n" {
            if editor.returnInsertsNewline {
                editor.replace("\n", composing: false, key: true)
            } else if editor.multiline, editor.marked != nil {
                editor.finishComposition()
            } else {
                editor.submit()
            }
            return
        }
        editor.replace(text, composing: false)
    }

    func deleteBackward() {
        if let ime = page?.ime, ime.waits, ime.hold({ [weak self] in self?.deleteBackward() }) { return }
        guard let editor = page?.ime.editor else { return }
        if editor.marked != nil {
            editor.replace("", composing: false)
        } else {
            editor.deleteKey(forward: false)
        }
    }

    // MARK: UITextInput

    private func range(_ range: UITextRange) -> NSRange? { (range as? GpuTextRange)?.range }
    private func offset(_ position: UITextPosition) -> Int? { (position as? GpuTextPosition)?.offset }

    func text(in range: UITextRange) -> String? {
        guard let editor = page?.ime.editor, let range = self.range(range) else { return nil }
        return editor.substring(range)
    }

    func replace(_ range: UITextRange, withText text: String) {
        if let ime = page?.ime, ime.waits, ime.hold(own: true, { [weak self] in self?.replace(range, withText: text) }) { return }
        guard let editor = page?.ime.editor, let range = self.range(range), editor.beginBatch() else { return }
        defer { editor.endBatch() }
        editor.select(range.location, range.location + range.length)
        editor.replace(text, composing: false, key: true)
    }

    var selectedTextRange: UITextRange? {
        get { page?.ime.editor.map { GpuTextRange($0.selection) } }
        set {
            if let ime = page?.ime, ime.waits, ime.hold(own: true, { [weak self] in self?.selectedTextRange = newValue }) { return }
            guard let editor = page?.ime.editor, let newValue, let range = self.range(newValue) else { return }
            editor.setSelection(range.location, range.location + range.length)
        }
    }

    var markedTextRange: UITextRange? { page?.ime.editor?.marked.map(GpuTextRange.init) }

    var markedTextStyle: [NSAttributedString.Key: Any]? {
        get { nil }
        set {}
    }

    func setMarkedText(_ markedText: String?, selectedRange: NSRange) {
        if let ime = page?.ime, ime.waits, ime.hold(text: { [weak self] in
            self?.setMarkedText(markedText, selectedRange: selectedRange)
        }, composing: true, elsewhere: { [weak self] in
            self?.insertText(markedText ?? "")
        }) { return }
        guard let editor = page?.ime.editor, editor.beginBatch() else { return }
        defer { editor.endBatch() }
        let text = markedText ?? ""
        let start = editor.marked?.location ?? editor.selection.location
        guard editor.replace(text, composing: true) else { return }
        let length = (text as NSString).length
        guard selectedRange.location != NSNotFound, selectedRange.location < length || selectedRange.length > 0
        else { return }
        let caret = start + min(selectedRange.location, length)
        editor.setSelection(caret, min(start + length, caret + selectedRange.length))
    }

    func unmarkText() {
        if let ime = page?.ime, ime.waits, ime.hold(own: true, { [weak self] in self?.unmarkText() }) { return }
        page?.ime.editor?.finishComposition()
    }

    var beginningOfDocument: UITextPosition { GpuTextPosition(0) }
    var endOfDocument: UITextPosition { GpuTextPosition(page?.ime.editor?.length ?? 0) }

    func textRange(from fromPosition: UITextPosition, to toPosition: UITextPosition) -> UITextRange? {
        guard let a = offset(fromPosition), let b = offset(toPosition) else { return nil }
        return GpuTextRange(NSRange(location: min(a, b), length: abs(a - b)))
    }

    func position(from position: UITextPosition, offset: Int) -> UITextPosition? {
        guard let start = self.offset(position) else { return nil }
        let next = start + offset
        guard next >= 0, next <= (page?.ime.editor?.length ?? 0) else { return nil }
        return GpuTextPosition(next)
    }

    func position(from position: UITextPosition, in direction: UITextLayoutDirection, offset: Int) -> UITextPosition? {
        switch direction {
        case .left, .up: return self.position(from: position, offset: -offset)
        default: return self.position(from: position, offset: offset)
        }
    }

    func compare(_ position: UITextPosition, to other: UITextPosition) -> ComparisonResult {
        guard let a = offset(position), let b = offset(other) else { return .orderedSame }
        return a < b ? .orderedAscending : a > b ? .orderedDescending : .orderedSame
    }

    func offset(from: UITextPosition, to toPosition: UITextPosition) -> Int {
        (offset(toPosition) ?? 0) - (offset(from) ?? 0)
    }

    var tokenizer: UITextInputTokenizer {
        if let existing = textTokenizer { return existing }
        let made = UITextInputStringTokenizer(textInput: self)
        textTokenizer = made
        return made
    }

    func position(within range: UITextRange, farthestIn direction: UITextLayoutDirection) -> UITextPosition? {
        switch direction {
        case .left, .up: return range.start
        default: return range.end
        }
    }

    func characterRange(byExtending position: UITextPosition, in direction: UITextLayoutDirection) -> UITextRange? {
        guard let at = offset(position) else { return nil }
        switch direction {
        case .left, .up: return GpuTextRange(NSRange(location: 0, length: at))
        default: return GpuTextRange(NSRange(location: at, length: (page?.ime.editor?.length ?? at) - at))
        }
    }

    func baseWritingDirection(for position: UITextPosition, in direction: UITextStorageDirection) -> NSWritingDirection {
        .natural
    }

    func setBaseWritingDirection(_ writingDirection: NSWritingDirection, for range: UITextRange) {}

    /// The caret the core drew, in this view's points.
    private var caretRect: CGRect {
        guard let caret = page?.ime.node?.input?.geometry?.caret, caret.count == 4 else { return .zero }
        return CGRect(x: CGFloat(caret[0]), y: CGFloat(caret[1]), width: CGFloat(caret[2]), height: CGFloat(caret[3]))
    }

    func firstRect(for range: UITextRange) -> CGRect { caretRect }

    func caretRect(for position: UITextPosition) -> CGRect { caretRect }

    func selectionRects(for range: UITextRange) -> [UITextSelectionRect] { [] }

    func closestPosition(to point: CGPoint) -> UITextPosition? { page?.ime.editor.map { GpuTextPosition($0.focus) } }

    func closestPosition(to point: CGPoint, within range: UITextRange) -> UITextPosition? { range.end }

    func characterRange(at point: CGPoint) -> UITextRange? { nil }
}
#endif
