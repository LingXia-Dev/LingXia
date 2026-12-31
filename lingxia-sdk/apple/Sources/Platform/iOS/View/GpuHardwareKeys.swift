import Foundation
#if os(iOS)
import UIKit
import GameController
import CLingXiaRustAPI

/// A hardware keyboard (iPad, a paired keyboard) walks focus and activates controls
/// through the core while no editor has focus.
extension GpuPageView {
    /// True while a hardware keyboard is attached: the page then takes key presses.
    static var hardwareKeyboard: Bool { GCKeyboard.coalesced != nil }

    /// The core's key for a hardware key, as `gpuPageKey` numbers it; a printable character
    /// travels as 0x1_0000 plus its code point (time digits, a select's type-ahead).
    private static func key(_ code: UIKeyboardHIDUsage, _ characters: String) -> Int64? {
        switch code {
        case .keyboardTab: 0
        case .keyboardUpArrow: 1
        case .keyboardDownArrow: 2
        case .keyboardLeftArrow: 3
        case .keyboardRightArrow: 4
        case .keyboardHome: 5
        case .keyboardEnd: 6
        case .keyboardReturnOrEnter, .keypadEnter: 7
        case .keyboardEscape: 8
        case .keyboardPageUp: 9
        case .keyboardPageDown: 10
        case .keyboardSpacebar: 11
        // A PC keyboard's Menu key: the focused element's context menu, else the page's `ContextMenu`.
        case .keyboardApplication, .keyboardMenu: 14
        default: characters.unicodeScalars.first.map { 0x1_0000 + Int64($0.value) }
        }
    }

    /// ⌘ or ⇧⌘ with a printable ASCII key, as the core numbers chords: 0x20_0000 (0x40_0000 with
    /// Shift) plus the key's unshifted character.
    static func chordCode(_ pressed: UIKey) -> Int64? {
        let flags = pressed.modifierFlags.intersection([.command, .control, .alternate, .shift])
        guard flags == .command || flags == [.command, .shift],
              let scalar = unshifted(pressed.keyCode).map(Unicode.Scalar.init) ?? single(pressed),
              (0x21..<0x7F).contains(scalar.value)
        else { return nil }
        return (flags.contains(.shift) ? 0x40_0000 : 0x20_0000) + Int64(scalar.value)
    }

    /// The key's one character as the layout types it; under a non-Latin layout, the Latin letter
    /// of the key's position, so ⌘S still saves. UIKit names a non-character key
    /// (`UIKeyInputUpArrow`), which is never a chord.
    private static func single(_ pressed: UIKey) -> Unicode.Scalar? {
        let scalars = pressed.charactersIgnoringModifiers.uppercased().unicodeScalars
        guard scalars.count == 1, let scalar = scalars.first else { return nil }
        if scalar.isASCII { return scalar }
        let letter = pressed.keyCode.rawValue - UIKeyboardHIDUsage.keyboardA.rawValue
        return (0..<26).contains(letter) ? Unicode.Scalar(UInt8(0x41 + letter)) : nil
    }

    /// ⇧⌘ or ⌥ with ↑ or ↓, as the core numbers them: 17 and 18 for ⇧⌘, 19 and 20 for ⌥.
    static func arrowChordCode(_ pressed: UIKey) -> Int64? {
        let flags = pressed.modifierFlags.intersection([.command, .control, .alternate, .shift])
        let down: Int64
        switch pressed.keyCode {
        case .keyboardUpArrow: down = 0
        case .keyboardDownArrow: down = 1
        default: return nil
        }
        if flags == [.command, .shift] { return 17 + down }
        return flags == .alternate ? 19 + down : nil
    }

    /// ⌘↩ and ⇧⌘↩, as the core numbers them: 22 and 23; in an editor ⇧↩ too, 21.
    static func returnChordCode(_ pressed: UIKey, editing: Bool) -> Int64? {
        guard pressed.keyCode == .keyboardReturnOrEnter || pressed.keyCode == .keypadEnter else { return nil }
        switch pressed.modifierFlags.intersection([.command, .control, .alternate, .shift]) {
        case .shift: return editing ? 21 : nil
        case .command: return 22
        case [.command, .shift]: return 23
        default: return nil
        }
    }

    /// The digit or punctuation a key carries without Shift: UIKit may report ⇧⌘1 as `!`.
    private static func unshifted(_ code: UIKeyboardHIDUsage) -> UInt8? {
        switch code {
        case .keyboard0: return 0x30
        case .keyboard1: return 0x31
        case .keyboard2: return 0x32
        case .keyboard3: return 0x33
        case .keyboard4: return 0x34
        case .keyboard5: return 0x35
        case .keyboard6: return 0x36
        case .keyboard7: return 0x37
        case .keyboard8: return 0x38
        case .keyboard9: return 0x39
        case .keyboardSlash: return 0x2F
        case .keyboardComma: return 0x2C
        case .keyboardPeriod: return 0x2E
        default: return nil
        }
    }

    /// A key an editor's `keys` map may list, or a chord the page binds, as the core numbers it.
    private static func editorKey(_ pressed: UIKey) -> Int64? {
        let flags = pressed.modifierFlags.intersection([.command, .control, .alternate, .shift])
        if pressed.keyCode == .keyboardTab { return flags.isSubset(of: .shift) ? (flags.isEmpty ? 0 : 13) : nil }
        guard flags.isEmpty else { return chordCode(pressed) ?? arrowChordCode(pressed) ?? returnChordCode(pressed, editing: true) }
        switch pressed.keyCode {
        case .keyboardUpArrow: return 1
        case .keyboardDownArrow: return 2
        case .keyboardHome: return 5
        case .keyboardEnd: return 6
        case .keyboardEscape: return 8
        case .keyboardPageUp: return 9
        case .keyboardPageDown: return 10
        case .keyboardDeleteOrBackspace: return 12
        default: return nil
        }
    }

    /// What a caret key does, as in the system's own fields.
    static func caretMoves(_ pressed: UIKey) -> [GpuEditorMirror.Edit]? {
        let flags = pressed.modifierFlags.intersection([.command, .control, .alternate, .shift])
        let held = flags.subtracting(.shift)
        guard held.isEmpty || held == .command || held == .alternate else { return nil }
        let (word, edge) = (held == .alternate, held == .command)
        let act = flags.contains(.shift) ? "extend" : "move"
        let go = { (unit: String, toward: String) in GpuEditorMirror.Edit.move(unit: unit, toward: toward, act: act) }
        let along = edge ? "lineEdge" : word ? "word" : "character"
        let down = { (toward: String) -> [GpuEditorMirror.Edit] in
            // From a paragraph's edge the key goes on to the next one's.
            word ? [go("character", toward), go("paragraph", toward)] : [go(edge ? "text" : "line", toward)]
        }
        switch pressed.keyCode {
        case .keyboardLeftArrow: return [go(along, "left")]
        case .keyboardRightArrow: return [go(along, "right")]
        case .keyboardUpArrow: return down("back")
        case .keyboardDownArrow: return down("forward")
        case .keyboardDeleteOrBackspace where !held.isEmpty: return [.move(unit: along, toward: "back", act: "delete")]
        case .keyboardDeleteForward: return [.move(unit: along, toward: "forward", act: "delete")]
        default: return nil
        }
    }

    /// The editing command a chord is.
    private static func command(_ chord: Int64) -> GpuFrameMenuAction? {
        switch chord {
        case 0x20_005A: .undo
        case 0x40_005A: .redo
        case 0x20_0043: .copy
        case 0x20_0058: .cut
        case 0x20_0056: .paste
        case 0x20_0041: .selectAll
        default: nil
        }
    }

    /// Left, Right or Delete at an end of the text, and Shift with Up or Down.
    private static func leaves(_ editor: GpuEditorMirror, _ pressed: UIKey) -> Bool {
        let flags = pressed.modifierFlags.intersection([.command, .control, .alternate, .shift])
        let caret = editor.anchor == editor.focus
        let (start, end) = (caret && editor.focus == 0, caret && editor.focus == editor.length)
        switch pressed.keyCode {
        case .keyboardLeftArrow, .keyboardRightArrow: return flags.isEmpty && (start || end)
        case .keyboardDeleteForward: return end
        case .keyboardUpArrow, .keyboardDownArrow: return flags == .shift
        default: return false
        }
    }

    private static func types(_ pressed: UIKey) -> Bool {
        pressed.modifierFlags.isDisjoint(with: [.command, .control]) && GpuKeyRules.types(pressed.characters)
    }

    static func physicalSpace(_ code: UIKeyboardHIDUsage, characters: String, marked: Bool) -> Bool {
        code == .keyboardSpacebar && characters == " " && !marked
    }

    private var composing: Bool {
        ime.editor?.marked != nil || credentials.focused?.markedTextRange != nil
    }

    /// Unhandled presses go on to UIKit (the editor, the responder chain).
    func pressesToPage(_ presses: Set<UIPress>) -> Set<UIPress> {
        guard !gpuPageInputBlocked(token) else { return presses }
        var rest = presses
        for press in presses {
            guard let pressed = press.key else { continue }
            if !GpuKeyRules.modifies(pressed.keyCode.rawValue) { stopRepeat() }
            if pressed.keyCode == .keyboardSpacebar {
                guard Self.physicalSpace(pressed.keyCode, characters: pressed.characters, marked: composing)
                else { continue }
                let repeats = spacePress == ObjectIdentifier(press)
                // Letters that wait compose nothing yet, so this Space may belong to their word.
                if !repeats, typing(), ime.waits, !heldSpace(3, false, 0) { continue }
                spacePress = ObjectIdentifier(press)
                if pressKey(pressed, repeats: repeats) { rest.remove(press) }
                continue
            }
            // What UIKit types waits as text, so an input method still composes with it.
            if Self.types(pressed), typing() { continue }
            guard pressKey(pressed, repeats: false) else { continue }
            rest.remove(press)
            if ime.editor != nil, Self.caretMoves(pressed) != nil { repeatKey(pressed) }
        }
        return rest
    }

    /// At once, or in its turn; true when UIKit has no part in it.
    private func pressKey(_ pressed: UIKey, repeats: Bool) -> Bool {
        let waits = ime.waits && ime.hold(key: pressed.keyCode.rawValue, repeats: repeats) { [weak self] in
            // Another view may have the keyboard by then.
            if let self, self.holdsKeyboard { _ = self.act(on: pressed, repeats: repeats, ours: true) }
        }
        return waits || act(on: pressed, repeats: repeats, ours: false)
    }

    /// `ours`: UIKit no longer has the key, so what it does with it is done here. A key the page was
    /// `offered` before is not offered to it again.
    private func act(on pressed: UIKey, repeats: Bool, ours: Bool, offered: Bool = false) -> Bool {
        if pressed.keyCode == .keyboardSpacebar, !composing,
           heldSpace(0, repeats, Self.modifierBits(pressed.modifierFlags)) { return true }
        if let editor = ime.editor {
            // An editor keeps its keys unless its `keys` list them or the page binds the chord;
            // Tab otherwise leaves it for focus traversal.
            if !offered, editor.marked == nil, let code = Self.editorKey(pressed), gpuPageEditorKey(token, code, repeats) {
                credentials.followCore()
                ime.offered { [weak self] in
                    _ = self?.act(on: pressed, repeats: repeats, ours: true, offered: true)
                }
                return true
            }
            if let chord = Self.chordCode(pressed), let command = Self.command(chord),
               // A credential field takes the paste itself, as it does what the system fills in.
               command != .paste || credentials.focused == nil {
                credentials.followCore()
                runEditorAction(command)
                return true
            }
            // A credential field keeps its caret keys, except where an editor's `keys` may hear them.
            if editor.marked == nil, let moves = Self.caretMoves(pressed),
               credentials.focused == nil || Self.leaves(editor, pressed) {
                credentials.followCore()
                editor.move(moves)
                return true
            }
            if pressed.keyCode == .keyboardReturnOrEnter || pressed.keyCode == .keypadEnter {
                // Return may only end the word that is composed: the input method decides.
                if editor.marked != nil {
                    if ours { editor.finishComposition() }
                    return ours
                }
                let shift = pressed.modifierFlags.contains(.shift)
                if !ours, !shift, credentials.focused != nil { return false }
                ime.returnKey(shift: shift)
                return true
            }
            guard pressed.keyCode == .keyboardTab else { return ours && type(pressed) }
            ime.clear(blur: true)
        } else if let chord = Self.chordCode(pressed) ?? Self.arrowChordCode(pressed) ?? Self.returnChordCode(pressed, editing: false) {
            return gpuPageKey(token, chord, false, false)
        }
        guard let key = Self.key(pressed.keyCode, pressed.charactersIgnoringModifiers) else { return false }
        let plain = pressed.modifierFlags.isDisjoint(with: [.command, .control, .alternate])
        // Command or Control with Home or End reaches a grid's ends.
        let chord = (key == 5 || key == 6)
            && !pressed.modifierFlags.isDisjoint(with: [.command, .control])
            && !pressed.modifierFlags.contains(.alternate)
        return (plain || chord)
            && gpuPageKey(token, chord ? key + 10 : key, pressed.modifierFlags.contains(.shift), repeats)
    }

    /// What UIKit would have typed.
    private func type(_ pressed: UIKey) -> Bool {
        switch pressed.keyCode {
        case .keyboardDeleteOrBackspace: textInput.deleteBackward()
        default:
            guard Self.types(pressed) else { return false }
            textInput.insertText(pressed.characters)
        }
        return true
    }

    /// The system's own delay and pace.
    private func repeatKey(_ pressed: UIKey) {
        let timer = Timer(fire: Date(timeIntervalSinceNow: 0.4), interval: 0.1, repeats: true) { [weak self] timer in
            guard let self else { return timer.invalidate() }
            MainActor.assumeIsolated {
                if self.ime.isActive { _ = self.pressKey(pressed, repeats: true) } else { self.stopRepeat() }
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        let modified = !pressed.modifierFlags.isDisjoint(with: [.command, .alternate, .shift])
        keyRepeat = KeyRepeat(key: pressed.keyCode.rawValue, modified: modified, timer: timer)
    }

    private func stopRepeat() {
        keyRepeat?.timer.invalidate()
        keyRepeat = nil
    }

    func endWaitingSpace() {
        guard spacePress != nil, ime.waits else { return }
        ime.keyUp(UIKeyboardHIDUsage.keyboardSpacebar.rawValue) { [weak self] in
            _ = self?.heldSpace(2, false, 0)
        }
    }

    func keysUp(_ presses: Set<UIPress>) {
        for press in presses {
            if spacePress == ObjectIdentifier(press) || press.key?.keyCode == .keyboardSpacebar {
                guard spacePress != nil else { continue }
                spacePress = nil
                ime.keyUp(UIKeyboardHIDUsage.keyboardSpacebar.rawValue) { [weak self] in
                    _ = self?.heldSpace(1, false, 0)
                }
                continue
            }
            guard let code = press.key?.keyCode.rawValue else { continue }
            ime.keyUp(code)
            if let held = keyRepeat, GpuKeyRules.ends(repeat: held.key, modified: held.modified, released: code) { stopRepeat() }
        }
    }
}
#endif
