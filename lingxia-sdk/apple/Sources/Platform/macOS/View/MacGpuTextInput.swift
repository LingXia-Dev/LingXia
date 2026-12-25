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
    /// down, Home, End, Return and keypad Enter, Escape, Page Up and Page Down, Backspace.
    private static let pageKeys: [UInt16: Int64] = [126: 1, 125: 2, 115: 5, 119: 6, 36: 7, 76: 7, 53: 8, 116: 9, 121: 10, 51: 12]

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

    /// True when the focused editor took the key.
    func editorKeyDown(_ event: NSEvent) -> Bool {
        guard let editor = ime.editor else {
            return ime.deferDuringHandoff { [weak self] in
                _ = self?.editorKeyDown(event)
            }
        }
        let flags = event.modifierFlags.intersection([.command, .control, .option, .shift])
        // Tab and ⇧Tab go to the page when its `keys` list them; otherwise Tab leaves the editor
        // for focus traversal.
        if event.keyCode == 48 {
            if flags.isSubset(of: .shift), !hasMarkedText(), gpuPageEditorKey(token, flags.isEmpty ? 0 : 13, event.isARepeat) {
                return true
            }
            ime.clear(blur: true)
            return false
        }
        // Keys the page's `keys` map lists go to the page while nothing is being composed, then a
        // chord the page's `useKeyCommand` binds; an Escape neither takes closes an open overlay.
        // The rest stay with the editor.
        if flags.isEmpty, !hasMarkedText(), let key = Self.pageKeys[event.keyCode], gpuPageEditorKey(token, key, event.isARepeat) {
            return true
        }
        if !hasMarkedText(), let chord = Self.chordCode(event) ?? Self.arrowChordCode(event) ?? Self.returnChordCode(event, editing: true),
           gpuPageEditorKey(token, chord, event.isARepeat) {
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
            default: return false
            }
        }
        return inputContext?.handleEvent(event) ?? false
    }

    private func copyEditor(cut: Bool) -> Bool {
        guard let editor = ime.editor, !editor.secure, editor.anchor != editor.focus else { return false }
        let selected = editor.substring(editor.selection)
        let copy = {
            NSPasteboard.general.clearContents()
            return NSPasteboard.general.setString(selected, forType: .string)
        }
        return cut ? editor.replace("", composing: false, key: true, before: copy) : copy()
    }

    private func pasteEditor(plain: Bool = false) -> Bool {
        let board = NSPasteboard.general
        guard let editor = ime.editor else { return false }
        let value = board.string(forType: .string).flatMap { GpuEditorMirror.valid($0) ? $0 : nil }
        let html = ime.hearsPaste && !plain ? board.string(forType: .html) : nil
        let sources = ime.hearsPaste && !plain && !editor.secure ? Self.pastedFiles(board) : []
        guard !sources.isEmpty else {
            guard let value else { return false }
            return ime.paste(value, html: html, plain: plain) || editor.replace(value, composing: false, key: true)
        }
        // The copies are made off the main thread; the page hears the paste once they exist.
        GpuFileTransfer.copy(token, sources) { [weak self] files, omitted in
            guard let self, self.ime.editor === editor else { return }
            if !self.ime.paste(value ?? "", html: html, plain: false, files: files, filesOmitted: omitted),
               let value {
                _ = editor.replace(value, composing: false, key: true)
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
        if let editor = ime.editor { _ = editor.selectAll() } else { _ = gpuPageSelectAllText(token) }
    }

    // MARK: NSTextInputClient

    private static func string(_ value: Any) -> String {
        (value as? NSAttributedString)?.string ?? (value as? String) ?? ""
    }

    func insertText(_ string: Any, replacementRange: NSRange) {
        guard let editor = ime.editor, editor.beginBatch() else { return }
        defer { editor.endBatch() }
        if replacementRange.location != NSNotFound, editor.marked == nil {
            editor.setSelection(replacementRange.location, replacementRange.location + replacementRange.length)
        }
        editor.replace(Self.string(string), composing: false)
    }

    func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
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

    func unmarkText() { ime.editor?.finishComposition() }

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

    override func doCommand(by selector: Selector) {
        // A web page inside this one hands up what it has no use for, an Escape among it.
        if window?.firstResponder !== self { return super.doCommand(by: selector) }
        guard let editor = ime.editor else { return }
        let length = editor.length
        let shift = NSApp.currentEvent?.modifierFlags.contains(.shift) == true
        switch selector {
        case #selector(deleteBackward(_:)), #selector(deleteBackwardByDecomposingPreviousCharacter(_:)):
            if let range = editor.deletionRange(forward: false) { editor.delete(range) }
        case #selector(deleteForward(_:)):
            if let range = editor.deletionRange(forward: true) { editor.delete(range) }
        case #selector(insertNewline(_:)), #selector(insertLineBreak(_:)):
            if editor.returnInsertsNewline || (editor.multiline && shift) {
                editor.replace("\n", composing: false, key: true)
            } else if editor.multiline, editor.marked != nil {
                editor.finishComposition()
            } else {
                editor.submit()
            }
        case #selector(cancelOperation(_:)):
            let composing = editor.marked != nil
            ime.clear(blur: true)
            // Nothing in the field to cancel: Escape goes on, as from any other focus.
            if !composing { window?.closeFrontFloat() }
        case #selector(moveLeft(_:)), #selector(moveRight(_:)):
            let left = selector == #selector(moveLeft(_:))
            let range = editor.selection
            let caret: Int
            if range.length > 0 {
                caret = left ? range.location : range.location + range.length
            } else if left {
                caret = editor.deletionRange(forward: false)?.location ?? 0
            } else {
                caret = editor.deletionRange(forward: true).map { $0.location + $0.length } ?? length
            }
            editor.select(caret, caret)
        case #selector(moveLeftAndModifySelection(_:)), #selector(moveRightAndModifySelection(_:)):
            let ns = editor.text as NSString
            let left = selector == #selector(moveLeftAndModifySelection(_:))
            var focus = editor.focus
            if left, focus > 0 { focus = ns.rangeOfComposedCharacterSequence(at: focus - 1).location }
            if !left, focus < length {
                let range = ns.rangeOfComposedCharacterSequence(at: focus)
                focus = range.location + range.length
            }
            editor.select(editor.anchor, focus)
        case #selector(moveToBeginningOfLine(_:)), #selector(moveToBeginningOfDocument(_:)),
             #selector(moveToBeginningOfParagraph(_:)), #selector(moveUp(_:)):
            editor.select(0, 0)
        case #selector(moveToEndOfLine(_:)), #selector(moveToEndOfDocument(_:)),
             #selector(moveToEndOfParagraph(_:)), #selector(moveDown(_:)):
            editor.select(length, length)
        case #selector(moveToBeginningOfLineAndModifySelection(_:)), #selector(moveToBeginningOfDocumentAndModifySelection(_:)),
             #selector(moveUpAndModifySelection(_:)):
            editor.select(editor.anchor, 0)
        case #selector(moveToEndOfLineAndModifySelection(_:)), #selector(moveToEndOfDocumentAndModifySelection(_:)),
             #selector(moveDownAndModifySelection(_:)):
            editor.select(editor.anchor, length)
        case #selector(selectAll(_:)):
            _ = editor.selectAll()
        default:
            break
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
