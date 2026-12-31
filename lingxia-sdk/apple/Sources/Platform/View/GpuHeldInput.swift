import Foundation

/// What a hardware keyboard's keys are, by what UIKit says of them.
enum GpuKeyRules {
    /// Whether a key's `characters` are text. Backspace, Delete, Return, Tab and Escape come with a
    /// control character, and UIKit names the others (`UIKeyInputF1`).
    static func types(_ characters: String) -> Bool {
        guard !characters.hasPrefix("UIKeyInput"), let first = characters.unicodeScalars.first else { return false }
        return first.properties.generalCategory != .control
    }

    /// Shift, Control, Option, Command, by HID usage.
    static func modifies(_ code: Int) -> Bool { (0xE0...0xE7).contains(code) }

    /// Whether letting go of `released` ends the repeat of `repeating`: the key itself, or a
    /// modifier, without which it would mean another move.
    static func ends(repeat repeating: Int, modified: Bool, released: Int) -> Bool {
        released == repeating || (modified && modifies(released))
    }
}

/// Keyboard input that waits, in the order it came: whole key events, so an input method starts
/// no composition in an editor that is about to lose the focus.
@MainActor
struct GpuHeldInput {
    private struct Event {
        let key: Key?
        let composing: Bool
        let run: () -> Void
    }
    private struct Key: Equatable {
        let code: Int
        let repeats: Bool
    }
    private var events: [Event] = []

    var isEmpty: Bool { events.isEmpty }

    /// One repeat of a held key waits at a time: a slow page is not handed a backlog of it.
    mutating func key(_ code: Int, repeats: Bool, _ run: @escaping () -> Void) {
        let key = Key(code: code, repeats: repeats)
        if repeats, events.last(where: { $0.key != nil })?.key == key { return }
        events.append(Event(key: key, composing: false, run: run))
    }

    /// What came without a key, at `index` or behind all that waits.
    mutating func command(at index: Int? = nil, _ run: @escaping () -> Void) {
        events.insert(Event(key: nil, composing: false, run: run), at: min(index ?? events.count, events.count))
    }

    /// As `command`, for an input method's text. It replaces what was being composed just before it.
    mutating func text(at index: Int? = nil, composing: Bool, _ run: @escaping () -> Void) {
        let at = min(index ?? events.count, events.count)
        let text = Event(key: nil, composing: composing, run: run)
        if at > 0, events[at - 1].composing { events[at - 1] = text } else { events.insert(text, at: at) }
    }

    /// A key closure includes its text. Standalone text belongs to the input method.
    mutating func keyUp(_ code: Int?, release: (() -> Void)? = nil) {
        events.removeAll { $0.key?.repeats == true && (code == nil || $0.key?.code == code) }
        if let release { command(release) }
    }

    mutating func clear() { events = [] }

    /// Without an `editor` a repeat is dropped: a key held in the field must not press what has
    /// the focus now.
    mutating func next(editor: Bool) -> (() -> Void)? {
        while !events.isEmpty {
            let event = events.removeFirst()
            if editor || event.key?.repeats != true { return event.run }
        }
        return nil
    }
}
