import Foundation
#if os(macOS)
import AppKit
import CLingXiaRustAPI

/// AppKit text input for a GPU page's focused editor; the text lives in the core.
extension GpuPageView: GpuImeHost, @preconcurrency NSTextInputClient {
    // MARK: GpuImeHost

    func imeRequest(_ message: GpuFrameInputRequestMessage, reply: @escaping (GpuFrameInputReply?) -> Void) {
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
        inputContext?.discardMarkedText()
        if window?.firstResponder !== self { window?.makeFirstResponder(self) }
    }

    func imeDisconnected(hide: Bool) {
        inputContext?.discardMarkedText()
    }

    func imeInvalidated() { inputContext?.discardMarkedText() }

    func imeHideKeyboard() {}

    func imeCaret(eligible: Bool, editor: GpuEditorMirror?) {
        let shown = eligible && window?.isKeyWindow == true
        guard let editor else { return gpuPageCaret(token, shown, false, "", 0, 0, -1, -1) }
        gpuPageCaret(token, shown, true, editor.text, Int32(editor.anchor), Int32(editor.focus),
                     Int32(editor.composeStart), Int32(editor.composeEnd))
        inputContext?.invalidateCharacterCoordinates()
    }

    // MARK: Keys while an editor has focus

    /// Key codes an editor's `keys` map may list, as the core numbers them: arrows up and
    /// down, Home, End, Escape, Page Up and Page Down, Backspace.
    private static let pageKeys: [UInt16: Int64] = [126: 1, 125: 2, 115: 5, 119: 6, 53: 8, 116: 9, 121: 10, 51: 12]

    /// ⌘ or ⇧⌘ with a printable ASCII key, as the core numbers chords: 0x20_0000 (0x40_0000 with
    /// Shift) plus the key's unshifted character, so ⇧⌘/ is `Mod+Shift+/`, not `?`. Arrows and
    /// Home/End carry function-key characters and stay out.
    static func chordCode(_ event: NSEvent) -> Int64? {
        let flags = event.modifierFlags.intersection([.command, .control, .option, .shift])
        guard flags == .command || flags == [.command, .shift],
              let scalar = (event.characters(byApplyingModifiers: []) ?? event.charactersIgnoringModifiers)?
                  .uppercased().unicodeScalars.first,
              (0x21..<0x7F).contains(scalar.value)
        else { return nil }
        return (flags.contains(.shift) ? 0x40_0000 : 0x20_0000) + Int64(scalar.value)
    }

    /// ⇧⌘ or ⌥ with ↑ or ↓, as the core numbers them: 17 and 18 for ⇧⌘, 19 and 20 for ⌥.
    static func arrowChordCode(_ event: NSEvent) -> Int64? {
        let flags = event.modifierFlags.intersection([.command, .control, .option, .shift])
        let down: Int64 = switch event.keyCode {
        case 126: 0
        case 125: 1
        default: -1
        }
        guard down >= 0 else { return nil }
        if flags == [.command, .shift] { return 17 + down }
        return flags == .option ? 19 + down : nil
    }

    /// ⌘↩ and ⇧⌘↩, as the core numbers them: 22 and 23; in an editor ⇧↩ too, 21.
    static func returnChordCode(_ event: NSEvent, editing: Bool) -> Int64? {
        guard event.keyCode == 36 || event.keyCode == 76 else { return nil }
        switch event.modifierFlags.intersection([.command, .control, .option, .shift]) {
        case .shift: return editing ? 21 : nil
        case .command: return 22
        case [.command, .shift]: return 23
        default: return nil
        }
    }

    /// True when the focused editor took the key. A key the page was `offered` before is not
    /// offered to it again.
    func editorKeyDown(_ event: NSEvent, offered: Bool = false) -> Bool {
        guard let editor = ime.editor else { return false }
        pressing = event.keyCode == 49 && hasMarkedText() ? nil : event
        defer { pressing = nil }
        let offer = { (code: Int64) in
            guard !offered, !self.hasMarkedText(), self.offerEditorKey(code, event.isARepeat) else { return false }
            self.ime.offered { [weak self] in self?.press(event, offered: true) }
            return true
        }
        let flags = event.modifierFlags.intersection([.command, .control, .option, .shift])
        // Tab and ⇧Tab go to the page when its `keys` list them; otherwise Tab leaves the editor
        // for focus traversal.
        if event.keyCode == 48 {
            if flags.isSubset(of: .shift), offer(flags.isEmpty ? 0 : 13) { return true }
            ime.clear(blur: true)
            return false
        }
        // Keys the page's `keys` map lists go to the page while nothing is being composed, then a
        // chord the page's `useKeyCommand` binds; an Escape neither takes closes an open overlay.
        // The rest stay with the editor.
        if flags.isEmpty, let key = Self.pageKeys[event.keyCode], offer(key) { return true }
        if let chord = Self.chordCode(event) ?? Self.arrowChordCode(event) ?? Self.returnChordCode(event, editing: true),
           offer(chord) {
            return true
        }
        if flags.contains(.command), let key = event.charactersIgnoringModifiers?.lowercased() {
            switch key {
            case "a": return editor.selectAll()
            case "c": return copyEditor(cut: false)
            case "x": return copyEditor(cut: true)
            // ⌥⇧⌘V pastes and matches style: the page hears it as plain.
            case "v": return pasteEditor(plain: flags.contains(.option))
            case "z": return editor.history(undo: !flags.contains(.shift))
            // Command with an arrow or Delete is a caret key, which the text system names.
            default: if !Self.caretKeys.contains(event.keyCode) { return false }
            }
        }
        return inputContext?.handleEvent(event) ?? false
    }

    /// The arrows, Backspace and Delete.
    private static let caretKeys: Set<UInt16> = [123, 124, 125, 126, 51, 117]

    private func copyEditor(cut: Bool) -> Bool {
        if ime.waits, ime.hold({ [weak self] in _ = self?.copyEditor(cut: cut) }) { return true }
        return ime.editor?.copy(cut: cut) ?? false
    }

    private func pasteEditor(plain: Bool = false) -> Bool {
        if ime.waits, ime.hold({ [weak self] in _ = self?.pasteEditor(plain: plain) }) { return true }
        let board = NSPasteboard.general
        guard let editor = ime.editor else { return false }
        let value = board.string(forType: .string)
        let html = ime.hearsPaste && !plain ? board.string(forType: .html).map(GpuClipboardHtml.read) : nil
        let sources = ime.hearsPaste && !plain && !editor.secure ? Self.pastedFiles(board) : []
        guard !sources.isEmpty else {
            if value != nil || html != nil, ime.paste(value ?? "", html: html, plain: plain) { return true }
            return editor.paste(value)
        }
        // The copies are made off the main thread; the page hears the paste once they exist.
        GpuFileTransfer.copy(token, sources) { [weak self] files, omitted in
            guard let self, self.ime.editor === editor else { return }
            if !self.ime.paste(value ?? "", html: html, plain: false, files: files, filesOmitted: omitted) {
                editor.paste(value)
            }
        }
        return true
    }

    /// Copied files, else a copied picture: what a paste hands the page as `files`.
    static func pastedFiles(_ board: NSPasteboard) -> [GpuFileSource] {
        let urls = board.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        if !urls.isEmpty { return urls.map { .file($0) } }
        // Text that comes with a picture of itself (cells, a chart) is pasted as text.
        if board.string(forType: .string) != nil { return [] }
        if let png = board.data(forType: .png) {
            return [.data(png, name: "image.png", mime: "image/png")]
        }
        if let tiff = board.data(forType: .tiff),
           let png = NSBitmapImageRep(data: tiff)?.representation(using: .png, properties: [:]) {
            return [.data(png, name: "image.png", mime: "image/png")]
        }
        return []
    }

    /// Copy from the focused editor, or else the page's static-text selection.
    @objc func copy(_ sender: Any?) {
        if ime.editor == nil { return gpuPageCopySelection(token) }
        _ = copyEditor(cut: false)
    }
    @objc func cut(_ sender: Any?) { _ = copyEditor(cut: true) }
    @objc func paste(_ sender: Any?) { _ = pasteEditor() }
    @objc func pasteAsPlainText(_ sender: Any?) { _ = pasteEditor(plain: true) }
    override func selectAll(_ sender: Any?) {
        if ime.waits, ime.hold({ [weak self] in self?.selectAll(sender) }) { return }
        if let editor = ime.editor { _ = editor.selectAll() } else { _ = gpuPageSelectAllText(token) }
    }

    /// ⌘Z or ⇧⌘Z as `chordCode` numbers them.
    static func historyChord(undo: Bool) -> Int64 { (undo ? 0x20_0000 : 0x40_0000) + 0x5A }
    /// ⌘C and ⌘X.
    static let copyChord: Int64 = 0x20_0000 + 0x43
    static let cutChord: Int64 = 0x20_0000 + 0x58

    @objc func undo(_ sender: Any?) { askHistory(undo: true) }
    @objc func redo(_ sender: Any?) { askHistory(undo: false) }

    /// Undo or redo from a menu: the editor's, or else the page's command.
    private func askHistory(undo: Bool) {
        if ime.waits, ime.hold({ [weak self] in self?.askHistory(undo: undo) }) { return }
        let chord = Self.historyChord(undo: undo)
        guard let editor = ime.editor else {
            _ = gpuPageKey(token, chord, false, false)
            return
        }
        if !offerEditorKey(chord, false) { editor.history(undo: undo) }
    }

    // MARK: NSTextInputClient

    private static func string(_ value: Any) -> String {
        (value as? NSAttributedString)?.string ?? (value as? String) ?? ""
    }

    func insertText(_ string: Any, replacementRange: NSRange) {
        let text = Self.string(string)
        // Only a plain insertion synchronously returned by the input context is a physical Space.
        if let event = pressing, event.keyCode == 49, text == " ", !hasMarkedText(),
           replacementRange.location == NSNotFound,
           heldSpace(0, event.isARepeat, Self.modifierBits(event.modifierFlags)) {
            spaceTaken = true
            return
        }
        if text == "\n", replacementRange.location == NSNotFound {
            ime.returnKey()
            return
        }
        if ime.waits, ime.hold(text: { [weak self] in
            self?.insertText(string, replacementRange: replacementRange)
        }, elsewhere: { [weak self] in
            self?.ime.editor?.replace(text, composing: false)
        }) { return }
        guard let editor = ime.editor, editor.beginBatch() else { return }
        defer { editor.endBatch() }
        if replacementRange.location != NSNotFound, editor.marked == nil {
            editor.setSelection(replacementRange.location, replacementRange.location + replacementRange.length)
        }
        editor.replace(text, composing: false)
    }

    func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
        if ime.waits, ime.hold(text: { [weak self] in
            self?.setMarkedText(string, selectedRange: selectedRange, replacementRange: replacementRange)
        }, composing: true, elsewhere: { [weak self] in
            self?.ime.editor?.replace(Self.string(string), composing: false)
        }) { return }
        guard let editor = ime.editor, editor.beginBatch() else { return }
        defer { editor.endBatch() }
        if replacementRange.location != NSNotFound, editor.marked == nil {
            editor.setSelection(replacementRange.location, replacementRange.location + replacementRange.length)
        }
        let text = Self.string(string)
        let start = editor.marked?.location ?? editor.selection.location
        guard editor.replace(text, composing: true) else { return }
        // The caret inside the marked text: the replace put it past the end.
        let length = (text as NSString).length
        guard selectedRange.location != NSNotFound, selectedRange.location < length || selectedRange.length > 0
        else { return }
        let caret = start + min(selectedRange.location, length)
        editor.setSelection(caret, min(start + length, caret + selectedRange.length))
    }

    func unmarkText() {
        if ime.waits, ime.hold(own: true, { [weak self] in self?.unmarkText() }) { return }
        ime.editor?.finishComposition()
    }

    func selectedRange() -> NSRange { ime.editor?.selection ?? NSRange(location: NSNotFound, length: 0) }

    func markedRange() -> NSRange { ime.editor?.marked ?? NSRange(location: NSNotFound, length: 0) }

    func hasMarkedText() -> Bool { ime.editor?.marked != nil }

    func attributedSubstring(forProposedRange range: NSRange, actualRange: NSRangePointer?) -> NSAttributedString? {
        guard let editor = ime.editor, !editor.secure else { return nil }
        let clamped = NSIntersectionRange(range, NSRange(location: 0, length: editor.length))
        actualRange?.pointee = clamped
        return NSAttributedString(string: editor.substring(clamped))
    }

    /// Clause segments and underlines tell input methods the page shows marked text
    /// inline; without them some compose in a window of their own.
    func validAttributesForMarkedText() -> [NSAttributedString.Key] {
        [.underlineStyle, .underlineColor, .markedClauseSegment]
    }

    /// The candidate window sits under the caret the core drew.
    func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect {
        actualRange?.pointee = range
        guard let caret = ime.node?.input?.geometry?.caret, caret.count == 4, let window else { return .zero }
        let local = NSRect(x: CGFloat(caret[0]), y: CGFloat(caret[1]), width: CGFloat(caret[2]), height: CGFloat(caret[3]))
        return window.convertToScreen(convert(local, to: nil))
    }

    func characterIndex(for point: NSPoint) -> Int { NSNotFound }

    /// The caret keys by the names the text system gives them.
    static let moves: [Selector: [GpuEditorMirror.Edit]] = {
        let to = { (unit: String, toward: String) in GpuEditorMirror.Edit.move(unit: unit, toward: toward, act: "move") }
        let over = { (unit: String, toward: String) in GpuEditorMirror.Edit.move(unit: unit, toward: toward, act: "extend") }
        let cut = { (unit: String, toward: String) in GpuEditorMirror.Edit.move(unit: unit, toward: toward, act: "delete") }
        return [
            #selector(moveLeft(_:)): [to("character", "left")],
            #selector(moveRight(_:)): [to("character", "right")],
            #selector(moveBackward(_:)): [to("character", "back")],
            #selector(moveForward(_:)): [to("character", "forward")],
            #selector(moveUp(_:)): [to("line", "back")],
            #selector(moveDown(_:)): [to("line", "forward")],
            #selector(moveWordLeft(_:)): [to("word", "left")],
            #selector(moveWordRight(_:)): [to("word", "right")],
            #selector(moveWordBackward(_:)): [to("word", "back")],
            #selector(moveWordForward(_:)): [to("word", "forward")],
            #selector(moveToLeftEndOfLine(_:)): [to("lineEdge", "left")],
            #selector(moveToRightEndOfLine(_:)): [to("lineEdge", "right")],
            #selector(moveToBeginningOfLine(_:)): [to("lineEdge", "back")],
            #selector(moveToEndOfLine(_:)): [to("lineEdge", "forward")],
            #selector(moveToBeginningOfParagraph(_:)): [to("paragraph", "back")],
            #selector(moveToEndOfParagraph(_:)): [to("paragraph", "forward")],
            #selector(moveToBeginningOfDocument(_:)): [to("text", "back")],
            #selector(moveToEndOfDocument(_:)): [to("text", "forward")],
            #selector(moveLeftAndModifySelection(_:)): [over("character", "left")],
            #selector(moveRightAndModifySelection(_:)): [over("character", "right")],
            #selector(moveBackwardAndModifySelection(_:)): [over("character", "back")],
            #selector(moveForwardAndModifySelection(_:)): [over("character", "forward")],
            #selector(moveUpAndModifySelection(_:)): [over("line", "back")],
            #selector(moveDownAndModifySelection(_:)): [over("line", "forward")],
            #selector(moveWordLeftAndModifySelection(_:)): [over("word", "left")],
            #selector(moveWordRightAndModifySelection(_:)): [over("word", "right")],
            #selector(moveWordBackwardAndModifySelection(_:)): [over("word", "back")],
            #selector(moveWordForwardAndModifySelection(_:)): [over("word", "forward")],
            #selector(moveToLeftEndOfLineAndModifySelection(_:)): [over("lineEdge", "left")],
            #selector(moveToRightEndOfLineAndModifySelection(_:)): [over("lineEdge", "right")],
            #selector(moveToBeginningOfLineAndModifySelection(_:)): [over("lineEdge", "back")],
            #selector(moveToEndOfLineAndModifySelection(_:)): [over("lineEdge", "forward")],
            #selector(moveToBeginningOfParagraphAndModifySelection(_:)): [over("paragraph", "back")],
            #selector(moveToEndOfParagraphAndModifySelection(_:)): [over("paragraph", "forward")],
            // From a paragraph's edge these go on to the next one's.
            #selector(moveParagraphBackwardAndModifySelection(_:)): [over("character", "back"), over("paragraph", "back")],
            #selector(moveParagraphForwardAndModifySelection(_:)): [over("character", "forward"), over("paragraph", "forward")],
            #selector(moveToBeginningOfDocumentAndModifySelection(_:)): [over("text", "back")],
            #selector(moveToEndOfDocumentAndModifySelection(_:)): [over("text", "forward")],
            #selector(deleteWordBackward(_:)): [cut("word", "back")],
            #selector(deleteWordForward(_:)): [cut("word", "forward")],
            #selector(deleteToBeginningOfLine(_:)): [cut("lineEdge", "back")],
            #selector(deleteToEndOfLine(_:)): [cut("lineEdge", "forward")],
            #selector(deleteToBeginningOfParagraph(_:)): [cut("paragraph", "back")],
            #selector(deleteToEndOfParagraph(_:)): [cut("paragraph", "forward")],
        ]
    }()

    override func doCommand(by selector: Selector) {
        // A web page inside this one hands up what it has no use for, an Escape among it.
        if window?.firstResponder !== self { return super.doCommand(by: selector) }
        guard let editor = ime.editor else { return }
        if let moves = Self.moves[selector] {
            editor.move(moves)
            return
        }
        switch selector {
        case #selector(deleteBackward(_:)), #selector(deleteBackwardByDecomposingPreviousCharacter(_:)):
            editor.deleteKey(forward: false)
        case #selector(deleteForward(_:)):
            editor.deleteKey(forward: true)
        case #selector(insertNewline(_:)), #selector(insertLineBreak(_:)):
            // An input method that used Return to end its word does not ask for a newline.
            ime.returnKey(shift: (pressing ?? NSApp.currentEvent)?.modifierFlags.contains(.shift) == true)
        case #selector(cancelOperation(_:)):
            let composing = editor.marked != nil
            ime.clear(blur: true)
            // Nothing in the field to cancel: Escape goes on, as from any other focus.
            if !composing { window?.closeFrontFloat() }
        case #selector(selectAll(_:)):
            _ = editor.selectAll()
        default:
            break
        }
    }
}

extension GpuPageView: NSMenuItemValidation {
    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        let writable = ime.input?.readOnly != true
        switch item.action {
        case #selector(copy(_:)): return ime.editor?.canCopy ?? true
        case #selector(cut(_:)): return ime.editor.map { $0.canCut && writable } ?? false
        case #selector(undo(_:)), #selector(redo(_:)):
            let undo = item.action == #selector(undo(_:))
            let own = ime.editor.map { undo ? $0.canUndo : $0.canRedo } ?? false
            return own || (ime.editor == nil || !writable) && bindsKey(Self.historyChord(undo: undo))
        default: return true
        }
    }
}

/// The focused editor's `autoComplete`, so AutoFill offers saved passwords and codes.
extension GpuPageView: @preconcurrency NSTextContent {
    var contentType: NSTextContentType? {
        get { ime.ime?.autoComplete.flatMap(Self.autofillContentType) }
        set {}
    }

    static func autofillContentType(_ token: String) -> NSTextContentType? {
        switch token {
        case "username": return .username
        case "current-password": return .password
        case "one-time-code": return .oneTimeCode
        default: break
        }
        guard #available(macOS 14.0, *) else { return token == "new-password" ? .password : nil }
        switch token {
        case "new-password": return .newPassword
        case "email": return .emailAddress
        case "tel": return .telephoneNumber
        case "name": return .name
        case "given-name": return .givenName
        case "family-name": return .familyName
        case "street-address": return .fullStreetAddress
        case "postal-code": return .postalCode
        case "country": return .countryName
        case "cc-number": return .creditCardNumber
        case "cc-exp": return .creditCardExpiration
        case "cc-csc": return .creditCardSecurityCode
        case "bday": return .birthdate
        default: return nil
        }
    }
}
#endif
