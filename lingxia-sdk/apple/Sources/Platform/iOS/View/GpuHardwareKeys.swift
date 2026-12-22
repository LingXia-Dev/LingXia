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
        case .keyboardReturnOrEnter, .keypadEnter: return 7
        case .keyboardEscape: return 8
        case .keyboardPageUp: return 9
        case .keyboardPageDown: return 10
        case .keyboardDeleteOrBackspace: return 12
        default: return nil
        }
    }

    /// Unhandled presses go on to UIKit (the editor, the responder chain).
    func pressesToPage(_ presses: Set<UIPress>) -> Set<UIPress> {
        guard !gpuPageInputBlocked(token) else { return presses }
        var rest = presses
        for press in presses {
            guard let pressed = press.key else { continue }
            // An editor keeps its keys unless its `keys` list them or the page binds the chord;
            // Tab otherwise leaves it for focus traversal.
            if ime.editor != nil, let code = Self.editorKey(pressed), gpuPageEditorKey(token, code, false) {
                rest.remove(press)
                continue
            }
            if ime.editor == nil, let chord = Self.chordCode(pressed) ?? Self.arrowChordCode(pressed) ?? Self.returnChordCode(pressed, editing: false) {
                if gpuPageKey(token, chord, false, false) { rest.remove(press) }
                continue
            }
            guard let key = Self.key(pressed.keyCode, pressed.charactersIgnoringModifiers) else { continue }
            let plain = pressed.modifierFlags.isDisjoint(with: [.command, .control, .alternate])
            if ime.editor != nil {
                guard key == 0 else { continue }
                ime.clear(blur: true)
            }
            // Command or Control with Home or End reaches a grid's ends.
            let chord = (key == 5 || key == 6)
                && !pressed.modifierFlags.isDisjoint(with: [.command, .control])
                && !pressed.modifierFlags.contains(.alternate)
            if plain || chord, gpuPageKey(token, chord ? key + 10 : key, pressed.modifierFlags.contains(.shift), false) {
                rest.remove(press)
            }
        }
        return rest
    }
}
#endif
