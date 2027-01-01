#if os(macOS)
import AppKit
import Carbon.HIToolbox
import CLingXiaRustAPI
import CoreText
import OSLog

/// Chrome colors for a terminal surface, from the scheme in effect.
///
/// The tab rail belongs to the terminal, not to the app — its `+` opens
/// another PTY — so it is tinted from the scheme rather than fixed. The rule
/// lives in the shared configuration layer, which the Windows host reads too;
/// fixed colors here meant a theme change moved the grid and left a dark rail
/// bolted to a light terminal.
enum LingXiaTerminalChrome {
    private struct Palette: Decodable {
        var surface: String
        var header: String
        var separator: String
        var text: String
        var textMuted: String
        var cursor: String
        var selectionBackground: String
        var selectionForeground: String
    }

    nonisolated(unsafe) private(set) static var surface = NSColor(
        red: 0.157, green: 0.173, blue: 0.204, alpha: 1)
    nonisolated(unsafe) private(set) static var header = NSColor(
        red: 0.129, green: 0.145, blue: 0.169, alpha: 1)
    nonisolated(unsafe) private(set) static var separator = NSColor(
        red: 0.243, green: 0.267, blue: 0.318, alpha: 1)
    nonisolated(unsafe) private(set) static var text = NSColor.white
    nonisolated(unsafe) private(set) static var textMuted = NSColor.white.withAlphaComponent(0.66)
    nonisolated(unsafe) private(set) static var cursor = NSColor.white
    nonisolated(unsafe) private(set) static var selectionBackground = NSColor.white
    nonisolated(unsafe) private(set) static var selectionForeground = NSColor.black

    /// Posted when the scheme moved, so views holding a chrome color re-apply it.
    static let didChangeNotification = Notification.Name("LingXiaTerminalChromeDidChange")

    /// Re-read after the configuration generation moves. Cheap enough to call
    /// on every change; the values only move at human speed.
    static func reload() {
        let json = terminalSurfaceChrome().toString()
        guard let data = json.data(using: .utf8),
            let palette = try? JSONDecoder().decode(Palette.self, from: data),
            let surface = NSColor(lxHex: palette.surface),
            let header = NSColor(lxHex: palette.header),
            let separator = NSColor(lxHex: palette.separator),
            let text = NSColor(lxHex: palette.text),
            let textMuted = NSColor(lxHex: palette.textMuted),
            let cursor = NSColor(lxHex: palette.cursor),
            let selectionBackground = NSColor(lxHex: palette.selectionBackground),
            let selectionForeground = NSColor(lxHex: palette.selectionForeground)
        else { return }
        guard surface != Self.surface
            || header != Self.header
            || text != Self.text
            || cursor != Self.cursor
            || selectionBackground != Self.selectionBackground
            || selectionForeground != Self.selectionForeground
        else { return }
        Self.surface = surface
        Self.header = header
        Self.separator = separator
        Self.text = text
        Self.textMuted = textMuted
        Self.cursor = cursor
        Self.selectionBackground = selectionBackground
        Self.selectionForeground = selectionForeground
        NotificationCenter.default.post(name: Self.didChangeNotification, object: nil)
    }
}

extension NSColor {
    /// `#rrggbb`, which is how the shared layer spells a color.
    convenience init?(lxHex: String) {
        let hex = lxHex.hasPrefix("#") ? String(lxHex.dropFirst()) : lxHex
        guard hex.count == 6, let value = UInt32(hex, radix: 16) else { return nil }
        self.init(
            srgbRed: CGFloat((value >> 16) & 0xff) / 255,
            green: CGFloat((value >> 8) & 0xff) / 255,
            blue: CGFloat(value & 0xff) / 255,
            alpha: 1)
    }

    static var lxTerminalBackground: NSColor { LingXiaTerminalChrome.surface }
    static var lxTerminalForeground: NSColor { LingXiaTerminalChrome.text }
    static var lxTerminalChrome: NSColor { LingXiaTerminalChrome.header }
    /// One step off the rail, for a control that has to sit on it.
    static var lxTerminalChromeRaised: NSColor {
        LingXiaTerminalChrome.header.blended(
            withFraction: 0.08, of: LingXiaTerminalChrome.text) ?? LingXiaTerminalChrome.header
    }
    static var lxTerminalBorder: NSColor { LingXiaTerminalChrome.separator }
    static var lxTerminalCursor: NSColor { LingXiaTerminalChrome.cursor }
    static var lxTerminalSelectionBackground: NSColor {
        LingXiaTerminalChrome.selectionBackground
    }
    static var lxTerminalSelectionForeground: NSColor {
        LingXiaTerminalChrome.selectionForeground
    }
    static let lxTerminalAccent = NSColor(red: 0.773, green: 0.784, blue: 0.776, alpha: 1)
    /// Split divider — deliberately further from the pane background than the
    /// rail's separator, so it reads clearly between two panes of the same color.
    static var lxTerminalDivider: NSColor {
        LingXiaTerminalChrome.surface.blended(
            withFraction: 0.30, of: LingXiaTerminalChrome.text) ?? LingXiaTerminalChrome.separator
    }
}

/// The tabs and panes of a terminal, as the shared layer stores them.
struct LingXiaTerminalLayout: Codable {
    struct Tab: Codable {
        let title: String?
        let focused: UInt64
        let root: Node
    }

    indirect enum Node: Codable {
        case pane(UInt64)
        case split(vertical: Bool, ratio: Double, first: Node, second: Node)

        private enum Key: CodingKey {
            case pane, vertical, ratio, first, second
        }

        init(from decoder: any Decoder) throws {
            let values = try decoder.container(keyedBy: Key.self)
            if let pane = try values.decodeIfPresent(UInt64.self, forKey: .pane) {
                self = .pane(pane)
            } else {
                self = .split(
                    vertical: try values.decode(Bool.self, forKey: .vertical),
                    ratio: try values.decode(Double.self, forKey: .ratio),
                    first: try values.decode(Node.self, forKey: .first),
                    second: try values.decode(Node.self, forKey: .second)
                )
            }
        }

        func encode(to encoder: any Encoder) throws {
            var values = encoder.container(keyedBy: Key.self)
            switch self {
            case .pane(let pane):
                try values.encode(pane, forKey: .pane)
            case .split(let vertical, let ratio, let first, let second):
                try values.encode(vertical, forKey: .vertical)
                try values.encode(ratio, forKey: .ratio)
                try values.encode(first, forKey: .first)
                try values.encode(second, forKey: .second)
            }
        }

        var firstPane: UInt64 {
            switch self {
            case .pane(let pane): pane
            case .split(_, _, let first, _): first.firstPane
            }
        }
    }

    let tabs: [Tab]
    let active: Int
}

/// Container for a terminal pane split: a visible, draggable divider between the
/// two panes. (The previous NSStackView had neither — no rendered divider line
/// and no drag-to-resize.) Panes start at an even 50/50 and the divider can be
/// dragged to rebalance them.
@MainActor
final class LingXiaTerminalSplitView: NSSplitView {
    private var didEqualize = false

    /// A roomy grab zone for comfortable dragging, but only a thin hairline is
    /// painted — the rest blends into the pane background, so the divider reads
    /// as a subtle 1pt line rather than a heavy bar.
    override var dividerThickness: CGFloat { 5 }
    private static let lineThickness: CGFloat = 1

    override func drawDivider(in rect: NSRect) {
        NSColor.lxTerminalBackground.setFill()
        rect.fill()
        var line = rect
        let t = Self.lineThickness
        if isVertical {
            line.origin.x += (rect.width - t) / 2
            line.size.width = t
        } else {
            line.origin.y += (rect.height - t) / 2
            line.size.height = t
        }
        NSColor.lxTerminalDivider.setFill()
        line.fill()
    }

    override func layout() {
        super.layout()
        equalizeIfReady()
    }

    /// The first pane's part of a split just made.
    private var firstPart: CGFloat = 0.5

    /// Of the space both panes share.
    var ratio: CGFloat {
        guard arrangedSubviews.count == 2 else { return firstPart }
        let size = { (view: NSView) in self.isVertical ? view.frame.width : view.frame.height }
        let (first, second) = (size(arrangedSubviews[0]), size(arrangedSubviews[1]))
        return didEqualize && first + second > 1 ? first / (first + second) : firstPart
    }

    func placeDivider(at part: CGFloat) {
        firstPart = min(max(part, 0.05), 0.95)
        didEqualize = false
        needsLayout = true
    }

    func equalizeAfterInsertion() {
        didEqualize = false
        needsLayout = true
        layoutSubtreeIfNeeded()
        if !didEqualize {
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                self.needsLayout = true
                self.layoutSubtreeIfNeeded()
            }
        }
    }

    /// Replace one leaf without letting the remaining sibling consume the
    /// removed leaf's entire extent. NSSplitView eagerly expands its sole
    /// child between remove/insert, so the nested replacement otherwise lands
    /// at zero width or height until another structural change occurs.
    func replaceArrangedSubviewPreservingDivider(
        _ target: NSView,
        with replacement: NSView
    ) -> Bool {
        guard arrangedSubviews.count == 2,
              let index = arrangedSubviews.firstIndex(of: target) else {
            return false
        }
        let firstExtent = isVertical
            ? arrangedSubviews[0].frame.width
            : arrangedSubviews[0].frame.height

        removeArrangedSubview(target)
        target.removeFromSuperview()
        replacement.translatesAutoresizingMaskIntoConstraints = true
        insertArrangedSubview(replacement, at: index)
        needsLayout = true
        layoutSubtreeIfNeeded()

        let total = isVertical ? bounds.width : bounds.height
        let position = min(max(firstExtent, 0), max(total - dividerThickness, 0))
        setPosition(position, ofDividerAt: 0)
        return true
    }

    func moveDivider(by step: CGFloat) {
        guard arrangedSubviews.count == 2 else { return }
        let first = arrangedSubviews[0].frame
        let total = isVertical ? bounds.width : bounds.height
        let position = (isVertical ? first.width : first.height) + step
        setPosition(min(max(position, 40), max(total - dividerThickness - 40, 40)), ofDividerAt: 0)
    }

    private func equalizeIfReady() {
        guard !didEqualize,
              arrangedSubviews.count == 2,
              bounds.width > 1, bounds.height > 1 else { return }
        didEqualize = true
        let total = isVertical ? bounds.width : bounds.height
        setPosition((total - dividerThickness) * firstPart, ofDividerAt: 0)
    }
}

enum LingXiaTerminalFont {
    static let defaultSize: CGFloat = 13
    private static let cascadeNames = [
        "Apple Color Emoji",
        "Symbols Nerd Font Mono",
        "Symbols Nerd Font",
        "MesloLGS NF",
        "MesloLGS NF Regular",
        "Hack Nerd Font Mono",
        "JetBrainsMono Nerd Font",
        "FiraCode Nerd Font Mono",
        "CaskaydiaCove Nerd Font Mono",
        "Noto Color Emoji",
        "Menlo",
        "SF Mono",
        "Monaco",
    ]

    // JetBrains Mono first, for its programming ligatures and its wider
    // coverage of the symbols shells actually print; Menlo, which ships with
    // macOS, is the guaranteed fallback. Once the font is bundled with the
    // SDK the default stops depending on what the machine happens to have.
    static func regular(size: CGFloat = defaultSize) -> NSFont {
        withCascade(NSFont(name: "JetBrainsMono-Regular", size: size)
            ?? NSFont(name: "Menlo-Regular", size: size)
            ?? NSFont(name: "Menlo", size: size)
            ?? NSFont(name: "SFMono-Regular", size: size)
            ?? NSFont(name: "Monaco", size: size)
            ?? NSFont.monospacedSystemFont(ofSize: size, weight: .regular))
    }

    /// A bold/italic face of the same family. A missing weight stays regular and a missing
    /// italic is slanted: switching family mid-line would change metrics and look.
    static func variant(of base: NSFont, traits: NSFontTraitMask) -> NSFont {
        var face = base
        if traits.contains(.boldFontMask) {
            face = NSFontManager.shared.convert(face, toHaveTrait: .boldFontMask)
        }
        guard traits.contains(.italicFontMask) else { return withCascade(face) }
        let italic = NSFontManager.shared.convert(face, toHaveTrait: .italicFontMask)
        if italic.fontName != face.fontName { return withCascade(italic) }
        var slant = CGAffineTransform(a: 1, b: 0, c: 0.21, d: 1, tx: 0, ty: 0)
        return CTFontCreateCopyWithAttributes(withCascade(face) as CTFont, face.pointSize, &slant, nil) as NSFont
    }

    static let systemMonoFamily = "SF Mono"

    /// A face by family name. Stock macOS carries SF Mono only as the system monospaced font,
    /// which no name lookup finds.
    static func named(_ family: String, size: CGFloat) -> NSFont? {
        if let font = NSFont(name: family, size: size) { return font }
        guard family.caseInsensitiveCompare(systemMonoFamily) == .orderedSame else { return nil }
        return NSFont.monospacedSystemFont(ofSize: size, weight: .regular)
    }

    static func bestFont(for text: String, base: NSFont) -> NSFont {
        guard !text.isEmpty else { return base }
        let cfText = text as CFString
        let range = CFRange(location: 0, length: CFStringGetLength(cfText))
        guard let fallback = CTFontCreateForString(base as CTFont, cfText, range) as NSFont? else {
            return base
        }
        return withCascade(fallback)
    }

    /// Attach the symbol/emoji fallback chain to a face.
    static func withCascade(_ font: NSFont) -> NSFont {
        let cascade = cascadeNames.compactMap { NSFontDescriptor(name: $0, size: font.pointSize) }
        guard !cascade.isEmpty else { return font }
        let descriptor = font.fontDescriptor.addingAttributes([
            NSFontDescriptor.AttributeName.cascadeList: cascade
        ])
        return NSFont(descriptor: descriptor, size: font.pointSize) ?? font
    }
}

enum LingXiaTerminalSplitDirection: Equatable {
    case left
    case right
    case up
    case down
}

/// A key, for the engine to encode as the program asked.
struct LingXiaTerminalKeyInput: Sendable {
    enum Kind: UInt8, Sendable {
        case press, again, release
    }

    /// A Windows virtual-key code, or 0 for a key that types a character.
    var vk: UInt32 = 0
    var character: UnicodeScalar = "\0"
    /// What the key types without modifiers.
    var base: UnicodeScalar = "\0"
    /// What it types without modifiers on a US keyboard.
    var us: UnicodeScalar = "\0"
    var modifiers: NSEvent.ModifierFlags = []
    var kind = Kind.press
    /// What to send instead, unless the program asked for exact keys.
    var text: String?
}

enum LingXiaTerminalKeyMapper {
    static func input(for event: NSEvent, alternateScreen: Bool) -> LingXiaTerminalKeyInput? {
        let modifiers = event.modifierFlags.intersection([.command, .option, .control, .shift])
        if modifiers.contains(.command) {
            return nil
        }
        var key = namedKey(event.keyCode) ?? LingXiaTerminalKeyInput()
        key.modifiers = modifiers
        key.kind = event.isARepeat ? .again : .press
        key.base = event.characters(byApplyingModifiers: [])?.unicodeScalars.first ?? "\0"
        key.us = usCharacter(event.keyCode) ?? "\0"
        // Shells bind words to Meta-b and Meta-f, and not to the arrows a full-screen program reads.
        if modifiers == .option, !alternateScreen {
            switch Int(event.keyCode) {
            case 123: key.text = "\u{1B}b"
            case 124: key.text = "\u{1B}f"
            default: break
            }
        }
        if namedKey(event.keyCode) != nil {
            return key
        }
        if modifiers.contains(.control), let control = controlSequence(for: event) {
            key.character = control.unicodeScalars.first ?? "\0"
            key.text = modifiers.contains(.option) ? "\u{1B}" + control : control
            return key
        }
        guard let text = event.characters, !text.isEmpty,
              // AppKit's codes for keys that type nothing.
              !text.unicodeScalars.contains(where: { (0xF700...0xF8FF).contains($0.value) }) else {
            return nil
        }
        return typed(text, by: event)
    }

    /// A key that typed `text`, in which Option has done its part.
    static func typed(_ text: String, by event: NSEvent) -> LingXiaTerminalKeyInput {
        LingXiaTerminalKeyInput(
            character: text.unicodeScalars.first ?? "\0",
            base: event.characters(byApplyingModifiers: [])?.unicodeScalars.first ?? "\0",
            us: usCharacter(event.keyCode) ?? "\0",
            modifiers: event.modifierFlags.intersection([.control, .shift]),
            kind: event.isARepeat ? .again : .press,
            text: text
        )
    }

    /// Alt with a character key; nil without Option, or for a named key.
    static func altInput(for event: NSEvent) -> LingXiaTerminalKeyInput? {
        let modifiers = event.modifierFlags
        guard modifiers.contains(.option), !modifiers.contains(.command), !modifiers.contains(.control),
              namedKey(event.keyCode) == nil,
              let text = event.characters(byApplyingModifiers: modifiers.intersection([.shift, .capsLock])),
              !text.isEmpty, !text.unicodeScalars.contains(where: { (0xF700...0xF8FF).contains($0.value) })
        else { return nil }
        var key = typed(text, by: event)
        key.modifiers.insert(.option)
        key.text = "\u{1B}" + text
        return key
    }

    /// Shift, Control, Option or Command going down or up on its own.
    static func modifierInput(for event: NSEvent) -> LingXiaTerminalKeyInput? {
        // Left and right have a bit each, which AppKit does not name.
        let (vk, bit): (UInt32, UInt) = switch Int(event.keyCode) {
        case 56: (0xA0, 0x02)
        case 60: (0xA1, 0x04)
        case 59: (0xA2, 0x01)
        case 62: (0xA3, 0x2000)
        case 58: (0xA4, 0x20)
        case 61: (0xA5, 0x40)
        case 55: (0x5B, 0x08)
        case 54: (0x5C, 0x10)
        default: (0, 0)
        }
        guard vk != 0 else { return nil }
        return LingXiaTerminalKeyInput(
            vk: vk,
            modifiers: event.modifierFlags,
            kind: event.modifierFlags.rawValue & bit == 0 ? .release : .press
        )
    }

    /// For the shortcuts, which also name keys that type something.
    static func virtualKey(for event: NSEvent) -> UInt32 {
        switch Int(event.keyCode) {
        case 48: return 0x09
        case 36, 76: return 0x0D
        case 49: return 0x20
        default: return namedKey(event.keyCode)?.vk ?? 0
        }
    }

    /// Shows keys as the engine names them, such as `Cmd+Shift+C`, on a menu item.
    static func show(_ keys: String, on item: NSMenuItem) {
        var parts = keys.split(separator: "+", omittingEmptySubsequences: false).map(String.init)
        guard var key = parts.popLast(), !keys.isEmpty else { return }
        if key.isEmpty {
            // The key is a plus.
            key = "+"
            parts.removeLast()
        }
        let named: [String: Int] = [
            "Up": NSUpArrowFunctionKey, "Down": NSDownArrowFunctionKey,
            "Left": NSLeftArrowFunctionKey, "Right": NSRightArrowFunctionKey,
            "Pageup": NSPageUpFunctionKey, "Pagedown": NSPageDownFunctionKey,
            "Home": NSHomeFunctionKey, "End": NSEndFunctionKey,
            "Enter": 0x0D, "Tab": 0x09, "Space": 0x20,
        ]
        let function = key.first == "F" ? Int(key.dropFirst()).map { NSF1FunctionKey + $0 - 1 } : nil
        if let code = named[key] ?? function, let scalar = UnicodeScalar(code) {
            item.keyEquivalent = String(Character(scalar))
        } else {
            item.keyEquivalent = key.lowercased()
        }
        let modifiers: [String: NSEvent.ModifierFlags] = [
            "Cmd": .command, "Ctrl": .control, "Alt": .option, "Shift": .shift,
        ]
        item.keyEquivalentModifierMask = parts.reduce(into: []) { mask, part in
            mask.formUnion(modifiers[part] ?? [])
        }
    }

    /// The character a shortcut names the key by. A keyboard of another script has none of its own.
    static func shortcutCharacter(for event: NSEvent) -> String {
        let own = event.characters(byApplyingModifiers: []) ?? ""
        guard !own.isEmpty, !own.allSatisfy(\.isASCII) else { return own }
        // What the menus go by.
        if let latin = event.characters(byApplyingModifiers: .command), !latin.isEmpty,
           latin.allSatisfy(\.isASCII) {
            return latin
        }
        return usCharacter(event.keyCode).map { String($0) } ?? own
    }

    private static let usCharacters: [UInt16: UnicodeScalar] = [
        0: "a", 1: "s", 2: "d", 3: "f", 4: "h", 5: "g", 6: "z", 7: "x", 8: "c", 9: "v", 11: "b",
        12: "q", 13: "w", 14: "e", 15: "r", 16: "y", 17: "t", 18: "1", 19: "2", 20: "3", 21: "4",
        22: "6", 23: "5", 24: "=", 25: "9", 26: "7", 27: "-", 28: "8", 29: "0", 30: "]", 31: "o",
        32: "u", 33: "[", 34: "i", 35: "p", 37: "l", 38: "j", 39: "'", 40: "k", 41: ";", 42: "\\",
        43: ",", 44: "/", 45: "n", 46: "m", 47: ".", 50: "`",
    ]

    private static func usCharacter(_ keyCode: UInt16) -> UnicodeScalar? {
        usCharacters[keyCode]
    }

    private static func namedKey(_ keyCode: UInt16) -> LingXiaTerminalKeyInput? {
        switch Int(keyCode) {
        case 123: return LingXiaTerminalKeyInput(vk: 0x25) // left
        case 124: return LingXiaTerminalKeyInput(vk: 0x27) // right
        case 125: return LingXiaTerminalKeyInput(vk: 0x28) // down
        case 126: return LingXiaTerminalKeyInput(vk: 0x26) // up
        case 48: return LingXiaTerminalKeyInput(character: "\t")
        case 51: return LingXiaTerminalKeyInput(character: "\u{08}") // backspace
        case 53: return LingXiaTerminalKeyInput(character: "\u{1B}")
        case 36, 76: return LingXiaTerminalKeyInput(character: "\r") // return, keypad enter
        case 114: return LingXiaTerminalKeyInput(vk: 0x2D) // help, where a PC keyboard has insert
        case 115: return LingXiaTerminalKeyInput(vk: 0x24) // home
        case 119: return LingXiaTerminalKeyInput(vk: 0x23) // end
        case 116: return LingXiaTerminalKeyInput(vk: 0x21) // page up
        case 121: return LingXiaTerminalKeyInput(vk: 0x22) // page down
        case 117: return LingXiaTerminalKeyInput(vk: 0x2E) // forward delete
        case 122: return LingXiaTerminalKeyInput(vk: 0x70) // F1
        case 120: return LingXiaTerminalKeyInput(vk: 0x71)
        case 99: return LingXiaTerminalKeyInput(vk: 0x72)
        case 118: return LingXiaTerminalKeyInput(vk: 0x73)
        case 96: return LingXiaTerminalKeyInput(vk: 0x74)
        case 97: return LingXiaTerminalKeyInput(vk: 0x75)
        case 98: return LingXiaTerminalKeyInput(vk: 0x76)
        case 100: return LingXiaTerminalKeyInput(vk: 0x77)
        case 101: return LingXiaTerminalKeyInput(vk: 0x78)
        case 109: return LingXiaTerminalKeyInput(vk: 0x79)
        case 103: return LingXiaTerminalKeyInput(vk: 0x7A)
        case 111: return LingXiaTerminalKeyInput(vk: 0x7B) // F12
        case 105: return LingXiaTerminalKeyInput(vk: 0x7C)
        case 107: return LingXiaTerminalKeyInput(vk: 0x7D)
        case 113: return LingXiaTerminalKeyInput(vk: 0x7E)
        case 106: return LingXiaTerminalKeyInput(vk: 0x7F)
        case 64: return LingXiaTerminalKeyInput(vk: 0x80)
        case 79: return LingXiaTerminalKeyInput(vk: 0x81)
        case 80: return LingXiaTerminalKeyInput(vk: 0x82)
        case 90: return LingXiaTerminalKeyInput(vk: 0x83) // F20
        default: return nil
        }
    }

    private static func controlSequence(for event: NSEvent) -> String? {
        guard let chars = event.charactersIgnoringModifiers,
              let scalar = chars.unicodeScalars.first else {
            return nil
        }
        switch scalar.value {
        case 0x61...0x7A:
            return UnicodeScalar(scalar.value - 96).map(String.init)
        case 0x40, 0x20:
            return "\u{0}"
        case 0x5B:
            return "\u{1B}"
        case 0x5C:
            return "\u{1C}"
        case 0x5D:
            return "\u{1D}"
        case 0x5E:
            return "\u{1E}"
        case 0x5F, 0x2F:
            return "\u{1F}"
        default:
            return nil
        }
    }
}

@MainActor
func lxTerminalIsNoisyDiagnostic(_ message: String) -> Bool {
    message.hasPrefix("pane.snapshot ")
        || message.hasPrefix("workspace.layout ")
}

private let lxTerminalViewOSLog = OSLog(subsystem: "LingXia", category: "MacTerminal")

@MainActor
func lxTerminalLog(_ message: String, type: OSLogType = .info) {
    let traceFrames = ProcessInfo.processInfo.environment["LX_TERMINAL_TRACE_FRAMES"] == "1"
    let debugEnabled = ProcessInfo.processInfo.environment["LX_TERMINAL_DEBUG_LOGS"] == "1"
    let stdoutEnabled = ProcessInfo.processInfo.environment["LX_TERMINAL_STDOUT_LOGS"] == "1"
    let noisy = lxTerminalIsNoisyDiagnostic(message)
    guard !noisy || traceFrames || debugEnabled || type == .error || type == .fault else {
        return
    }

    if stdoutEnabled {
        let line = "[LingXia][Terminal] \(message)\n"
        FileHandle.standardOutput.write(Data(line.utf8))
        NSLog("%@", line.trimmingCharacters(in: .newlines))
    }

    guard debugEnabled || type == .error || type == .fault else {
        return
    }
    os_log("%{public}@", log: lxTerminalViewOSLog, type: type, message)
}

func lxTerminalLogAsync(_ message: String, type: OSLogType = .info) {
    DispatchQueue.main.async {
        lxTerminalLog(message, type: type)
    }
}

private struct LingXiaTerminalAutomationCommand: Decodable {
    struct Params: Decodable {
        var direction: String?
        var maximized: Bool?
        var text: String?
        var paneId: String?
    }

    let id: UInt64
    let action: String
    let params: Params
}

@MainActor
final class LingXiaTerminalWorkspaceView: NSView {
    enum Presentation: Equatable {
        case main
        case aside
    }

    private static let log = lxTerminalViewOSLog
    private static let toolbarHeight: CGFloat = 34

    @MainActor
    private final class TerminalTab {
        let id = UUID()
        var processTitle: String
        var detailTitle: String?
        var customTitle: String?
        var titlePinnedByUser = false
        let rootContainer = NSView()
        var panes: [UUID: LingXiaTerminalPaneView] = [:]
        /// The last titles of each pane, for when it becomes the active one.
        var paneTitles: [UUID: (process: String?, detail: String?)] = [:]
        var activePaneID: UUID?
        var zoomedPaneID: UUID?

        init(processTitle: String) {
            self.processTitle = processTitle
            rootContainer.wantsLayer = true
            rootContainer.translatesAutoresizingMaskIntoConstraints = false
            rootContainer.layer?.backgroundColor = NSColor.lxTerminalBackground.cgColor
        }

        var displayTitle: String {
            let cleaned = (customTitle ?? processTitle).trimmingCharacters(in: .whitespacesAndNewlines)
            return cleaned.isEmpty ? "terminal" : cleaned
        }

        /// Of the pane that needs the user most.
        var status: LingXiaTerminalTabStatus? {
            panes.values
                .compactMap { LingXiaTerminalTabStatus(program: $0.status, attention: $0.attention) }
                .max { $0.kind.rawValue < $1.kind.rawValue }
        }

        var displaySubtitle: String? {
            let cleaned = detailTitle?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            guard !cleaned.isEmpty, cleaned != displayTitle else {
                return nil
            }
            return cleaned
        }
    }

    private let surfaceID: String
    private var presentation: Presentation

    var onRequestClosePanel: (() -> Void)?
    var onToggleSurfaceZoom: ((Bool) -> Void)?
    var onActiveTitleChanged: ((String) -> Void)?

    var activeTitle: String? { activeTab()?.displayTitle }

    private let toolbarStack = NSView()
    private let tabRailView = LingXiaTerminalTabRailView()
    private let contentHost = NSView()
    private var tabs: [TerminalTab] = []
    private var activeTabID: UUID?
    private var surfaceZoomed = false
    nonisolated(unsafe) private var mouseEventMonitor: Any?
    nonisolated(unsafe) private var keyEventMonitor: Any?
    nonisolated(unsafe) private var chromeObserver: NSObjectProtocol?
    nonisolated(unsafe) private var quitObserver: NSObjectProtocol?
    private static let opened = NSHashTable<LingXiaTerminalWorkspaceView>.weakObjects()
    private var layoutNotedAt = DispatchTime.now()
    private var keysProtected = false
    private var visualTimer: Timer?
    private var lastConfigGeneration = terminalConfigGeneration()
    private var lastVisualGeneration = terminalVisualGeneration()
    private var inputArmed = false

    nonisolated override var isFlipped: Bool { true }

    init(surfaceID: String, presentation: Presentation = .aside) {
        self.surfaceID = surfaceID
        self.presentation = presentation
        super.init(frame: .zero)
        lxTerminalLog("workspace.init surface=\(surfaceID)")
        Self.opened.add(self)
        setupLayout()
        installEventMonitorsIfNeeded()
        if !restoreTabs() {
            createTabAndActivate()
        }
        startVisualUpdates()
        quitObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.willTerminateNotification, object: nil, queue: .main
        ) { _ in
            MainActor.assumeIsolated {
                // The save is the last one, so it waits for every terminal.
                Self.opened.allObjects.forEach { $0.noteLayout() }
                terminalSaveLayouts()
            }
        }
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func setPresentation(_ presentation: Presentation) {
        guard self.presentation != presentation else { return }
        if presentation == .main {
            setSurfaceZoomEnabled(false, notifyRuntime: false)
        }
        self.presentation = presentation
        tabRailView.showsSurfaceZoomControl = presentation == .aside
        needsLayout = true
    }

    deinit {
        terminalAutomationRemoveWorkspace(surfaceID)
        terminalSetLayout(surfaceID, "")
        if keysProtected {
            DisableSecureEventInput()
        }
        if let quitObserver {
            NotificationCenter.default.removeObserver(quitObserver)
        }
        if let mouseEventMonitor {
            NSEvent.removeMonitor(mouseEventMonitor)
        }
        if let keyEventMonitor {
            NSEvent.removeMonitor(keyEventMonitor)
        }
        if let chromeObserver {
            NotificationCenter.default.removeObserver(chromeObserver)
        }
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        lxTerminalLog("workspace.viewDidMoveToWindow surface=\(surfaceID) hasWindow=\(window != nil)")
        updateEventMonitors()
        startVisualUpdates()
        focusActiveTerminal()
    }

    /// Out of sight too, though less often: tools can still command the terminal.
    private func startVisualUpdates() {
        visualTimer?.invalidate()
        let timer = Timer(timeInterval: window == nil ? 0.25 : 0.05, repeats: true) { [weak self] timer in
            guard let self else {
                timer.invalidate()
                return
            }
            MainActor.assumeIsolated { self.refreshVisualIfNeeded() }
        }
        RunLoop.main.add(timer, forMode: .common)
        visualTimer = timer
    }

    /// Keeps other apps from reading the keys while a password is typed here.
    private func protectPassword() {
        let pane = activeTab().flatMap { activePane(in: $0) }
        let typing = window?.isKeyWindow == true
            && (window?.firstResponder as? NSView).map { view in pane.map(view.isDescendant(of:)) ?? false } ?? false
        let protect = typing && terminalSessionReadsPassword(pane?.startedSession ?? 0)
        guard protect != keysProtected else { return }
        // The system counts the calls of each app.
        let status = protect ? EnableSecureEventInput() : DisableSecureEventInput()
        if status == noErr {
            keysProtected = protect
        }
    }

    private func refreshVisualIfNeeded() {
        processAutomationCommands()
        protectPassword()
        if .now() > layoutNotedAt + .seconds(2) {
            noteLayout()
        }
        let configGeneration = terminalConfigGeneration()
        let visualGeneration = terminalVisualGeneration()
        let configChanged = configGeneration != lastConfigGeneration
        let visualChanged = visualGeneration != lastVisualGeneration
        guard configChanged || visualChanged else { return }
        lastConfigGeneration = configGeneration
        lastVisualGeneration = visualGeneration
        if visualChanged {
            LingXiaTerminalChrome.reload()
        }
        publishAutomationSnapshot()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        guard window != nil else { return }
        let dark = effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        terminalRefreshAppearance(dark)
    }

    override func layout() {
        super.layout()
        let toolbarHeight = Self.toolbarHeight
        toolbarStack.frame = NSRect(x: 0, y: 0, width: bounds.width, height: toolbarHeight)
        tabRailView.frame = NSRect(x: 0, y: 0, width: bounds.width, height: toolbarHeight)
        contentHost.frame = NSRect(
            x: 0,
            y: toolbarHeight,
            width: bounds.width,
            height: max(0, bounds.height - toolbarHeight)
        )
        toolbarStack.layoutSubtreeIfNeeded()
        contentHost.layoutSubtreeIfNeeded()
        lxTerminalLog(
            "workspace.layout surface=\(surfaceID) frame=\(String(format: "%.0f,%.0f %.0fx%.0f", frame.minX, frame.minY, frame.width, frame.height)) bounds=\(String(format: "%.0f,%.0f %.0fx%.0f", bounds.minX, bounds.minY, bounds.width, bounds.height)) toolbarFrame=\(String(format: "%.0f,%.0f %.0fx%.0f", toolbarStack.frame.minX, toolbarStack.frame.minY, toolbarStack.frame.width, toolbarStack.frame.height)) contentFrame=\(String(format: "%.0f,%.0f %.0fx%.0f", contentHost.frame.minX, contentHost.frame.minY, contentHost.frame.width, contentHost.frame.height))"
        )
        publishAutomationSnapshot()
    }

    func focusActiveTerminal() {
        ensureOpenTab()
        guard let tab = activeTab(),
              let activePane = activePane(in: tab) else {
            lxTerminalLog("workspace.focusActiveTerminal no-active-pane surface=\(surfaceID)", type: .error)
            return
        }
        inputArmed = true
        lxTerminalLog("workspace.focusActiveTerminal surface=\(surfaceID) tab=\(tab.id.uuidString) pane=\(activePane.paneID.uuidString) window=\(window != nil)")
        activePane.focusTerminal()
        let tabID = tab.id
        let paneID = activePane.paneID
        DispatchQueue.main.async { [weak self, weak activePane] in
            guard let self,
                  let tab = self.tabs.first(where: { $0.id == tabID }),
                  tab.activePaneID == paneID else {
                return
            }
            activePane?.focusTerminal()
        }
    }

    func ensureOpenTab() {
        if tabs.isEmpty {
            lxTerminalLog("workspace.ensureOpenTab creating surface=\(surfaceID)")
            createTabAndActivate()
        }
    }

    func disarmInput() {
        inputArmed = false
        lxTerminalLog("workspace.disarmInput surface=\(surfaceID)")
    }

    func setSurfaceZoomEnabled(_ enabled: Bool, notifyRuntime: Bool = true) {
        guard surfaceZoomed != enabled else { return }
        surfaceZoomed = enabled
        tabRailView.isSurfaceZoomed = enabled
        lxTerminalLog("workspace.surfaceZoom surface=\(surfaceID) enabled=\(enabled) notify=\(notifyRuntime)")
        if notifyRuntime {
            onToggleSurfaceZoom?(enabled)
        }
        if enabled {
            focusActiveTerminal()
        }
    }

    private func toggleSurfaceZoomFromUI() {
        setSurfaceZoomEnabled(!surfaceZoomed, notifyRuntime: true)
    }

    private func setupLayout() {
        wantsLayer = true
        layer?.backgroundColor = NSColor.lxTerminalBackground.cgColor
        translatesAutoresizingMaskIntoConstraints = false
        setContentHuggingPriority(.defaultLow, for: .horizontal)
        setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        toolbarStack.translatesAutoresizingMaskIntoConstraints = true
        toolbarStack.wantsLayer = true
        toolbarStack.layer?.backgroundColor = NSColor.lxTerminalChrome.cgColor
        toolbarStack.layer?.zPosition = 10
        toolbarStack.setContentHuggingPriority(.defaultLow, for: .horizontal)
        toolbarStack.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        tabRailView.translatesAutoresizingMaskIntoConstraints = true
        tabRailView.wantsLayer = true
        tabRailView.layer?.zPosition = 11
        tabRailView.setContentHuggingPriority(.defaultLow, for: .horizontal)
        tabRailView.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        tabRailView.onSelect = { [weak self] id in
            self?.activateTab(id: id, focusPane: true)
        }
        tabRailView.onRenameRequest = { [weak self] id in
            guard let self else { return }
            self.activateTab(id: id, focusPane: false)
            self.tabRailView.beginEditing(tabID: id)
        }
        tabRailView.onClose = { [weak self] id in
            self?.askToCloseTab(id: id)
        }
        tabRailView.onMove = { [weak self] id, place in
            guard let self, let from = self.tabs.firstIndex(where: { $0.id == id }),
                  self.tabs.indices.contains(place) else { return }
            self.tabs.insert(self.tabs.remove(at: from), at: place)
            self.refreshTabStrip()
            self.publishAutomationSnapshot()
        }
        tabRailView.onNewTab = { [weak self] in
            self?.createTabAndActivate()
        }
        tabRailView.onToggleSurfaceZoom = { [weak self] in
            self?.toggleSurfaceZoomFromUI()
        }
        tabRailView.onCommitTitle = { [weak self] id, title in
            guard let self,
                  let tab = self.tabs.first(where: { $0.id == id }) else {
                return
            }
            self.updateManualTitle(title, tabID: tab.id)
            self.activateTab(id: tab.id, focusPane: true)
        }
        tabRailView.isSurfaceZoomed = surfaceZoomed
        tabRailView.showsSurfaceZoomControl = presentation == .aside

        toolbarStack.addSubview(tabRailView)

        contentHost.wantsLayer = true
        contentHost.layer?.backgroundColor = NSColor.lxTerminalBackground.cgColor
        contentHost.layer?.zPosition = 0
        contentHost.translatesAutoresizingMaskIntoConstraints = true
        contentHost.setContentHuggingPriority(.defaultLow, for: .horizontal)
        contentHost.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        addSubview(contentHost)
        addSubview(toolbarStack, positioned: .above, relativeTo: contentHost)

        chromeObserver = NotificationCenter.default.addObserver(
            forName: LingXiaTerminalChrome.didChangeNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.applyChromeColors() }
        }
    }

    /// Re-apply every chrome color a layer is holding a copy of. Layer colors
    /// are snapshots, so a scheme change has to walk them; anything drawn in
    /// `draw(_:)` only needs the redraw below.
    private func applyChromeColors() {
        layer?.backgroundColor = NSColor.lxTerminalBackground.cgColor
        toolbarStack.layer?.backgroundColor = NSColor.lxTerminalChrome.cgColor
        contentHost.layer?.backgroundColor = NSColor.lxTerminalBackground.cgColor
        tabRailView.refreshChromeColors()
        for tab in tabs {
            tab.rootContainer.layer?.backgroundColor = NSColor.lxTerminalBackground.cgColor
            for pane in tab.panes.values {
                pane.refreshChromeColors()
            }
        }
        needsDisplay = true
    }

    private func updateEventMonitors() {
        installEventMonitorsIfNeeded()
    }

    private func installEventMonitorsIfNeeded() {
        if mouseEventMonitor == nil {
            lxTerminalLog("workspace.installMouseEventMonitor surface=\(surfaceID)")
            mouseEventMonitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown]) { [weak self] event in
                guard let self else { return event }
                return self.handleLocalMouseDown(event)
            }
        }

        if keyEventMonitor == nil {
            lxTerminalLog("workspace.installKeyEventMonitor surface=\(surfaceID)")
            keyEventMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
                guard let self else { return event }
                return self.handleLocalKeyDown(event)
            }
        }
    }

    private func removeEventMonitors() {
        if let mouseEventMonitor {
            NSEvent.removeMonitor(mouseEventMonitor)
            self.mouseEventMonitor = nil
            lxTerminalLog("workspace.removeMouseEventMonitor surface=\(surfaceID)")
        }
        if let keyEventMonitor {
            NSEvent.removeMonitor(keyEventMonitor)
            self.keyEventMonitor = nil
            lxTerminalLog("workspace.removeKeyEventMonitor surface=\(surfaceID)")
        }
    }

    private func handleLocalMouseDown(_ event: NSEvent) -> NSEvent? {
        let inside = containsEventInWorkspace(event)
        inputArmed = inside
        lxTerminalLog("workspace.mouseDown surface=\(surfaceID) type=\(event.type.rawValue) inside=\(inside) inputArmed=\(inputArmed) window=\(window != nil)")
        guard inside else { return event }

        let point = convert(event.locationInWindow, from: nil)
        let hitTabRail = tabRailView.frame.contains(point)
        if hitTabRail {
            // Keep tab strip interactions isolated; avoid stealing focus while renaming.
            inputArmed = false
            return event
        }

        if let tab = activeTab(),
           let pane = activePane(in: tab) {
            if pane.shouldPreserveFocus(for: event) {
                return event
            }
            lxTerminalLog("workspace.mouseDown focusPane surface=\(surfaceID) pane=\(pane.paneID.uuidString)")
            pane.focusTerminal()
        }

        if event.type == .rightMouseDown {
            lxTerminalLog("workspace.rightMouseDown forward surface=\(surfaceID)")
            return event
        }

        return event
    }

    private func handleLocalKeyDown(_ event: NSEvent) -> NSEvent? {
        guard inputArmed else { return event }
        guard let window, event.window === window else { return event }
        guard !tabRailView.isEditingTitle else { return event }
        guard let tab = activeTab(),
              let pane = activePane(in: tab) else {
            return event
        }

        if pane.ownsFirstResponder(window.firstResponder) {
            return event
        }
        // A page or a field elsewhere in the window took focus without a click here.
        if let responder = window.firstResponder, responder !== window,
           (responder as? NSView)?.isDescendant(of: self) != true {
            return event
        }

        let responder = window.firstResponder.map { String(describing: type(of: $0)) } ?? "nil"
        let consumed = pane.consumeKeyDown(event, source: "workspace.fallback")
        lxTerminalLog(
            "workspace.keyDownFallback surface=\(surfaceID) pane=\(pane.paneID.uuidString) keyCode=\(event.keyCode) consumed=\(consumed) firstResponder=\(responder)"
        )
        return consumed ? nil : event
    }

    private func containsEventInWorkspace(_ event: NSEvent) -> Bool {
        // A press in a float over the terminal is not one on the terminal.
        guard let window, event.window == nil || event.window === window else { return false }
        let screenPoint = event.window == nil
            ? NSEvent.mouseLocation
            : window.convertPoint(toScreen: event.locationInWindow)
        let rectInWindow = convert(bounds, to: nil)
        let rectInScreen = window.convertToScreen(rectInWindow)
        return rectInScreen.contains(screenPoint)
    }

    private func showSplitMenu(for event: NSEvent) {
        let menu = NSMenu(title: "Terminal")
        menu.addItem(splitMenuItem(L10n.string("lx_terminal_split_left"), action: #selector(splitLeftFromMenu)))
        menu.addItem(splitMenuItem(L10n.string("lx_terminal_split_right"), action: #selector(splitRightFromMenu)))
        menu.addItem(splitMenuItem(L10n.string("lx_terminal_split_up"), action: #selector(splitTopFromMenu)))
        menu.addItem(splitMenuItem(L10n.string("lx_terminal_split_down"), action: #selector(splitBottomFromMenu)))
        let point = convert(event.locationInWindow, from: nil)
        lxTerminalLog("workspace.showSplitMenu surface=\(surfaceID) point=\(point)")
        menu.popUp(positioning: nil, at: point, in: self)
    }

    private func splitMenuItem(_ title: String, action: Selector) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
        item.target = self
        return item
    }

    @objc private func splitLeftFromMenu() {
        lxTerminalLog("workspace.menuAction splitLeft surface=\(surfaceID)")
        splitActivePane(direction: .left)
    }

    @objc private func splitRightFromMenu() {
        lxTerminalLog("workspace.menuAction splitRight surface=\(surfaceID)")
        splitActivePane(direction: .right)
    }

    @objc private func splitTopFromMenu() {
        lxTerminalLog("workspace.menuAction splitTop surface=\(surfaceID)")
        splitActivePane(direction: .up)
    }

    @objc private func splitBottomFromMenu() {
        lxTerminalLog("workspace.menuAction splitBottom surface=\(surfaceID)")
        splitActivePane(direction: .down)
    }

    private func makeToolbarButton(title: String, action: Selector, toolTip: String) -> NSButton {
        let button = NSButton(title: title, target: self, action: action)
        button.bezelStyle = .texturedRounded
        button.controlSize = .small
        button.toolTip = toolTip
        button.setContentHuggingPriority(.required, for: .horizontal)
        button.setContentCompressionResistancePriority(.required, for: .horizontal)
        return button
    }

    @objc private func didPressCloseActiveTab() {
        if let activeTabID {
            askToCloseTab(id: activeTabID)
        }
    }

    private func perform(_ action: String) {
        guard let tab = activeTab(), let index = tabs.firstIndex(where: { $0.id == tab.id }) else { return }
        switch action {
        case "newTab": createTabAndActivate()
        case "nextTab": activateTab(id: tabs[(index + 1) % tabs.count].id, focusPane: true)
        case "previousTab": activateTab(id: tabs[(index + tabs.count - 1) % tabs.count].id, focusPane: true)
        case "splitRight": splitActivePane(direction: .right)
        case "splitDown": splitActivePane(direction: .down)
        case "lastTab": activateTab(id: tabs[tabs.count - 1].id, focusPane: true)
        case "moveTabLeft": moveTab(at: index, by: -1)
        case "moveTabRight": moveTab(at: index, by: 1)
        case "focusPaneLeft": focusPane(.left, in: tab)
        case "focusPaneRight": focusPane(.right, in: tab)
        case "focusPaneUp": focusPane(.up, in: tab)
        case "focusPaneDown": focusPane(.down, in: tab)
        case "resizePaneLeft": resizePane(.left, in: tab)
        case "resizePaneRight": resizePane(.right, in: tab)
        case "resizePaneUp": resizePane(.up, in: tab)
        case "resizePaneDown": resizePane(.down, in: tab)
        case "closePane":
            guard let pane = activePane(in: tab) else { return }
            askToClose([pane]) { [weak self] in
                self?.closePane(pane.paneID, forTabID: tab.id)
            }
        default:
            if action.hasPrefix("tab"), let number = Int(action.dropFirst(3)), tabs.indices.contains(number - 1) {
                activateTab(id: tabs[number - 1].id, focusPane: true)
            }
        }
    }

    private func moveTab(at index: Int, by step: Int) {
        guard tabs.indices.contains(index + step) else { return }
        tabs.swapAt(index, index + step)
        refreshTabStrip()
        publishAutomationSnapshot()
    }

    /// Goes to the nearest pane on that side, the one with most of its edge along this one.
    private func focusPane(_ direction: LingXiaTerminalSplitDirection, in tab: TerminalTab) {
        guard tab.zoomedPaneID == nil, let from = activePane(in: tab) else { return }
        // Neither coordinate space is flipped the same way, so all are compared in the window's.
        let own = from.convert(from.bounds, to: nil)
        func place(_ pane: LingXiaTerminalPaneView) -> (gap: CGFloat, shared: CGFloat) {
            let other = pane.convert(pane.bounds, to: nil)
            let across = min(own.maxX, other.maxX) - max(own.minX, other.minX)
            let along = min(own.maxY, other.maxY) - max(own.minY, other.minY)
            switch direction {
            case .left: return (own.minX - other.maxX, along)
            case .right: return (other.minX - own.maxX, along)
            case .up: return (other.minY - own.maxY, across)
            case .down: return (own.minY - other.maxY, across)
            }
        }
        let beside = tab.panes.values
            .filter { $0 !== from }
            .map { (pane: $0, place: place($0)) }
            .filter { $0.place.gap >= -1 && $0.place.shared > 0 }
        let nearest = beside.min {
            ($0.place.gap.rounded(), -$0.place.shared) < ($1.place.gap.rounded(), -$1.place.shared)
        }
        nearest?.pane.focusTerminal()
    }

    /// Moves the divider nearest around the active pane towards that side.
    private func resizePane(_ direction: LingXiaTerminalSplitDirection, in tab: TerminalTab) {
        guard tab.zoomedPaneID == nil, let pane = activePane(in: tab) else { return }
        let sideBySide = direction == .left || direction == .right
        var view: NSView? = pane
        while let current = view, current !== tab.rootContainer {
            if let split = current as? LingXiaTerminalSplitView, split.isVertical == sideBySide {
                split.moveDivider(by: direction == .left || direction == .up ? -20 : 20)
                return
            }
            view = current.superview
        }
    }

    private func askToCloseTab(id: UUID) {
        guard let tab = tabs.first(where: { $0.id == id }) else { return }
        askToClose(Array(tab.panes.values)) { [weak self] in
            self?.closeTab(id: id)
        }
    }

    /// The programs that closing the whole workspace would end.
    var runningPrograms: Set<String> {
        Set(tabs.flatMap { $0.panes.values }.compactMap { $0.runningProgram() })
    }

    /// Runs `close`, after asking if it would end a running program.
    private func askToClose(_ panes: [LingXiaTerminalPaneView], close: @escaping @MainActor () -> Void) {
        Self.askToClose(Set(panes.compactMap { $0.runningProgram() }), in: window, close: close)
    }

    /// Runs `close`, after asking if `programs` run. A terminal closed from the sidebar may be in
    /// no window.
    static func askToClose(
        _ programs: Set<String>,
        in window: NSWindow?,
        close: @escaping @MainActor () -> Void
    ) {
        ask(before: .close, ending: programs, in: window, then: close)
    }

    /// What ends the programs, by the name of its messages.
    private enum Ending: String {
        case close, quit, restart
    }

    private static func ask(
        before ending: Ending,
        ending programs: Set<String>,
        in window: NSWindow?,
        then end: @escaping @MainActor () -> Void
    ) {
        guard !programs.isEmpty else {
            end()
            return
        }
        let alert = endProgramsAlert(programs, ending)
        guard let window, window.isVisible else {
            if alert.runModal() == .alertFirstButtonReturn { end() }
            return
        }
        // Already asking.
        guard window.attachedSheet == nil else { return }
        alert.beginSheetModal(for: window) { response in
            if response == .alertFirstButtonReturn {
                end()
            }
        }
    }

    /// Whether to quit, which would end `programs`. Of its own window: the app's may be hidden.
    static func confirmsQuit(ending programs: Set<String>) -> Bool {
        guard !programs.isEmpty else { return true }
        NSApp.activate(ignoringOtherApps: true)
        return endProgramsAlert(programs, .quit).runModal() == .alertFirstButtonReturn
    }

    private static func endProgramsAlert(_ programs: Set<String>, _ ending: Ending) -> NSAlert {
        let message = "lx_terminal_\(ending.rawValue)_running"
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = L10n.string("\(message)_title")
        alert.informativeText = L10n.string(message, programs.sorted().joined(separator: ", "))
        alert.addButton(withTitle: L10n.string("lx_terminal_\(ending.rawValue)"))
        alert.addButton(withTitle: L10n.string("lx_common_cancel"))
        return alert
    }

    @objc private func didPressSplitLeft() {
        splitActivePane(direction: .left)
    }

    @objc private func didPressSplitRight() {
        splitActivePane(direction: .right)
    }

    @objc private func didPressSplitUp() {
        splitActivePane(direction: .up)
    }

    @objc private func didPressSplitDown() {
        splitActivePane(direction: .down)
    }

    /// Opens the tabs this terminal had when the app quit. Returns false if there are none.
    private func restoreTabs() -> Bool {
        let json = terminalRestoreLayout(surfaceID).toString()
        guard let layout = try? JSONDecoder().decode(LingXiaTerminalLayout.self, from: Data(json.utf8)) else {
            return false
        }
        for saved in layout.tabs {
            let tab = TerminalTab(processTitle: "terminal")
            tab.customTitle = saved.title
            tab.titlePinnedByUser = saved.title != nil
            installRootView(openNode(saved.root, in: tab, focused: saved.focused), into: tab.rootContainer)
            tabs.append(tab)
        }
        guard !tabs.isEmpty else { return false }
        activateTab(id: tabs[min(layout.active, tabs.count - 1)].id, focusPane: true)
        return true
    }

    private func openNode(_ node: LingXiaTerminalLayout.Node, in tab: TerminalTab, focused: UInt64) -> NSView {
        switch node {
        case .pane(let saved):
            let pane = makePane(forTabID: tab.id, opening: .init(restored: saved))
            tab.panes[pane.paneID] = pane
            if saved == focused || tab.activePaneID == nil {
                tab.activePaneID = pane.paneID
            }
            return pane
        case .split(let vertical, let ratio, let first, let second):
            let split = LingXiaTerminalSplitView()
            split.isVertical = vertical
            split.translatesAutoresizingMaskIntoConstraints = false
            for child in [first, second] {
                split.addArrangedSubview(openNode(child, in: tab, focused: focused))
            }
            split.placeDivider(at: ratio)
            return split
        }
    }

    /// Tells which tabs and panes there are, for when the app starts again.
    private func noteLayout() {
        layoutNotedAt = .now()
        let saved = tabs.compactMap { tab -> LingXiaTerminalLayout.Tab? in
            guard let view = tab.rootContainer.subviews.first, let root = layoutNode(view) else { return nil }
            let focused = activePane(in: tab)?.startedSession ?? 0
            return .init(
                title: tab.titlePinnedByUser ? tab.customTitle : nil,
                focused: focused == 0 ? root.firstPane : focused,
                root: root
            )
        }
        // Some pane has not started yet.
        guard !saved.isEmpty, saved.count == tabs.count else { return }
        let active = tabs.firstIndex { $0.id == activeTabID } ?? 0
        guard let json = try? JSONEncoder().encode(LingXiaTerminalLayout(tabs: saved, active: active)) else { return }
        terminalSetLayout(surfaceID, String(decoding: json, as: UTF8.self))
    }

    private func layoutNode(_ view: NSView) -> LingXiaTerminalLayout.Node? {
        if let pane = view as? LingXiaTerminalPaneView {
            return pane.startedSession == 0 ? nil : .pane(pane.startedSession)
        }
        guard let split = view as? LingXiaTerminalSplitView, split.arrangedSubviews.count == 2,
              let first = layoutNode(split.arrangedSubviews[0]),
              let second = layoutNode(split.arrangedSubviews[1]) else { return nil }
        return .split(vertical: split.isVertical, ratio: split.ratio, first: first, second: second)
    }

    private func createTabAndActivate(shell: String? = nil) {
        let inheritedDirectory = activeTab()
            .flatMap { activePane(in: $0) }
            .flatMap { $0.currentWorkingDirectory() }
        let tab = TerminalTab(processTitle: "terminal")
        let firstPane = makePane(forTabID: tab.id, opening: .init(directory: inheritedDirectory, shell: shell))
        installRootView(firstPane, into: tab.rootContainer)
        tab.panes[firstPane.paneID] = firstPane
        tab.activePaneID = firstPane.paneID
        tabs.append(tab)
        lxTerminalLog("workspace.createTab surface=\(surfaceID) tab=\(tab.id.uuidString) pane=\(firstPane.paneID.uuidString) totalTabs=\(tabs.count)")
        activateTab(id: tab.id, focusPane: true)
    }

    private func refreshTabStrip() {
        tabRailView.items = tabs.map {
            LingXiaTerminalTabRailView.Item(
                id: $0.id,
                title: $0.displayTitle,
                subtitle: $0.displaySubtitle,
                active: $0.id == activeTabID,
                status: $0.status
            )
        }
        if let title = activeTitle {
            onActiveTitleChanged?(title)
        }
    }

    private func activateTab(id: UUID, focusPane: Bool) {
        guard let tab = tabs.first(where: { $0.id == id }) else { return }
        activeTabID = id
        lxTerminalLog("workspace.activateTab surface=\(surfaceID) tab=\(id.uuidString) focusPane=\(focusPane)")
        refreshTabStrip()
        installRootView(tab.rootContainer, into: contentHost)
        applyZoomState(in: tab)
        updatePaneHighlight(in: tab)
        if focusPane,
           let activePane = activePane(in: tab) {
            activePane.focusTerminal()
        }
    }

    private func closeTab(id: UUID) {
        guard let index = tabs.firstIndex(where: { $0.id == id }) else { return }
        let closingActiveTab = activeTabID == id
        let tab = tabs.remove(at: index)
        lxTerminalLog("workspace.closeTab surface=\(surfaceID) tab=\(id.uuidString) remaining=\(tabs.count)")
        tab.rootContainer.removeFromSuperview()

        if tabs.isEmpty {
            activeTabID = nil
            contentHost.subviews.forEach { $0.removeFromSuperview() }
            refreshTabStrip()
            onRequestClosePanel?()
            return
        }

        if closingActiveTab {
            let nextIndex = min(index, tabs.count - 1)
            activateTab(id: tabs[nextIndex].id, focusPane: true)
        } else {
            refreshTabStrip()
        }
        publishAutomationSnapshot()
    }

    @discardableResult
    private func splitActivePane(direction: LingXiaTerminalSplitDirection) -> Bool {
        guard let tab = activeTab(),
              let activePane = activePane(in: tab) else {
            lxTerminalLog("workspace.split no-active-pane surface=\(surfaceID) direction=\(direction)", type: .error)
            return false
        }
        lxTerminalLog("workspace.split start surface=\(surfaceID) direction=\(direction) activePane=\(activePane.paneID.uuidString)")

        let newPane = makePane(
            forTabID: tab.id,
            opening: .init(directory: activePane.currentWorkingDirectory(), shell: activePane.shell)
        )
        newPane.translatesAutoresizingMaskIntoConstraints = false
        activePane.translatesAutoresizingMaskIntoConstraints = false
        let split = LingXiaTerminalSplitView()
        // left/right → panes side by side (vertical divider); up/down → stacked.
        split.isVertical = (direction == .left || direction == .right)
        split.translatesAutoresizingMaskIntoConstraints = false

        guard replaceNodeView(activePane, with: split, in: tab.rootContainer) else {
            LXLog.error("terminal split failed: cannot replace pane surface=\(surfaceID)", category: "MacTerminal")
            lxTerminalLog("workspace.split failed-replace surface=\(surfaceID) direction=\(direction)", type: .error)
            return false
        }

        if direction == .left || direction == .up {
            split.addArrangedSubview(newPane)
            split.addArrangedSubview(activePane)
        } else {
            split.addArrangedSubview(activePane)
            split.addArrangedSubview(newPane)
        }

        tab.panes[newPane.paneID] = newPane
        tab.activePaneID = newPane.paneID
        tab.zoomedPaneID = nil
        applyZoomState(in: tab)
        tab.rootContainer.needsLayout = true
        tab.rootContainer.layoutSubtreeIfNeeded()
        split.equalizeAfterInsertion()
        updatePaneHighlight(in: tab)
        newPane.focusTerminal()
        lxTerminalLog("workspace.split complete surface=\(surfaceID) direction=\(direction) newPane=\(newPane.paneID.uuidString) totalPanes=\(tab.panes.count)")
        publishAutomationSnapshot()
        return true
    }

    private func processAutomationCommands() {
        for _ in 0..<8 {
            let raw = terminalAutomationTakeCommand(surfaceID).toString()
            guard !raw.isEmpty else { return }
            guard let data = raw.data(using: .utf8),
                  let command = try? JSONDecoder().decode(
                    LingXiaTerminalAutomationCommand.self,
                    from: data
                  ) else {
                continue
            }

            switch command.action {
            case "split":
                let direction: LingXiaTerminalSplitDirection?
                switch command.params.direction {
                case "left": direction = .left
                case "right": direction = .right
                case "up": direction = .up
                case "down": direction = .down
                default: direction = nil
                }
                guard let direction else {
                    _ = terminalAutomationCompleteCommand(
                        command.id,
                        false,
                        "split requires left, right, up, or down"
                    )
                    continue
                }
                guard splitActivePane(direction: direction) else {
                    _ = terminalAutomationCompleteCommand(
                        command.id,
                        false,
                        "terminal surface has no active pane"
                    )
                    continue
                }
                layoutSubtreeIfNeeded()
                let snapshot = automationSnapshotJSON()
                _ = terminalAutomationPublishSnapshot(surfaceID, snapshot)
                _ = terminalAutomationCompleteCommand(command.id, true, snapshot)
            case "setMaximized":
                guard let maximized = command.params.maximized else {
                    _ = terminalAutomationCompleteCommand(
                        command.id,
                        false,
                        "setMaximized requires a boolean 'maximized'"
                    )
                    continue
                }
                setSurfaceZoomEnabled(maximized, notifyRuntime: true)
                layoutSubtreeIfNeeded()
                let zoomSnapshot = automationSnapshotJSON()
                _ = terminalAutomationPublishSnapshot(surfaceID, zoomSnapshot)
                _ = terminalAutomationCompleteCommand(command.id, true, zoomSnapshot)
            case "newTab":
                createTabAndActivate()
                layoutSubtreeIfNeeded()
                let snapshot = automationSnapshotJSON()
                _ = terminalAutomationPublishSnapshot(surfaceID, snapshot)
                _ = terminalAutomationCompleteCommand(command.id, true, snapshot)
            case "closePane":
                let tab = command.params.paneId.map { id in
                    tabs.first { tab in tab.panes.keys.contains { $0.uuidString == id } }
                } ?? activeTab()
                let paneID = command.params.paneId.flatMap(UUID.init(uuidString:)) ?? tab?.activePaneID
                guard let tab, let paneID else {
                    _ = terminalAutomationCompleteCommand(command.id, false, "terminal pane is not available")
                    continue
                }
                // Answered first: with its last pane the surface is gone.
                _ = terminalAutomationCompleteCommand(command.id, true, "{}")
                closePane(paneID, forTabID: tab.id)
            case "input":
                guard let text = command.params.text else {
                    _ = terminalAutomationCompleteCommand(command.id, false, "input requires text")
                    continue
                }
                guard let tab = activeTab(), let activePane = activePane(in: tab) else {
                    _ = terminalAutomationCompleteCommand(
                        command.id,
                        false,
                        "terminal surface has no active pane"
                    )
                    continue
                }
                activePane.sendInput(text)
                let snapshot = automationSnapshotJSON()
                _ = terminalAutomationCompleteCommand(command.id, true, snapshot)
            default:
                _ = terminalAutomationCompleteCommand(
                    command.id,
                    false,
                    "unknown terminal automation action '\(command.action)'"
                )
            }
        }
    }

    private func publishAutomationSnapshot() {
        _ = terminalAutomationPublishSnapshot(surfaceID, automationSnapshotJSON())
    }

    private func automationSnapshotJSON() -> String {
        let tabsSnapshot: [[String: Any]] = tabs.map { tab in
            let active = tab.id == activeTabID
            var value: [String: Any] = [
                "id": tab.id.uuidString,
                "active": active,
                "paneCount": tab.panes.count,
            ]
            if let activePaneID = tab.activePaneID {
                value["activePaneId"] = activePaneID.uuidString
            }
            if let root = tab.rootContainer.subviews.first,
               let tree = automationPaneTree(root, tab: tab, tabActive: active) {
                value["tree"] = tree
            }
            return value
        }
        var value: [String: Any] = [
            "surfaceId": surfaceID,
            "presentation": presentation == .main ? "main" : "aside",
            "visible": window != nil && !isHidden,
            // Expanded to the full content area. A layout sync used to reset
            // this silently, so automation has to be able to assert it holds.
            "maximized": surfaceZoomed,
            "tabCount": tabs.count,
            "paneCount": tabs.reduce(0) { $0 + $1.panes.count },
            "configGeneration": terminalConfigGeneration(),
            "visualGeneration": terminalVisualGeneration(),
            "config": terminalAutomationJSONObject(terminalCurrentConfig().toString()),
            "chrome": terminalAutomationJSONObject(terminalSurfaceChrome().toString()),
            "tabs": tabsSnapshot,
        ]
        if let activeTabID {
            value["activeTabId"] = activeTabID.uuidString
        }
        guard JSONSerialization.isValidJSONObject(value),
              let data = try? JSONSerialization.data(
                withJSONObject: value,
                options: [.sortedKeys]
              ) else {
            return "{}"
        }
        return String(decoding: data, as: UTF8.self)
    }

    private func automationPaneTree(
        _ view: NSView,
        tab: TerminalTab,
        tabActive: Bool
    ) -> [String: Any]? {
        if let pane = view as? LingXiaTerminalPaneView {
            return [
                "kind": "leaf",
                "pane": pane.automationSnapshot(
                    in: tab.rootContainer,
                    active: tabActive && tab.activePaneID == pane.paneID
                ),
            ]
        }
        if let split = view as? LingXiaTerminalSplitView {
            let children = split.arrangedSubviews.compactMap {
                automationPaneTree($0, tab: tab, tabActive: tabActive)
            }
            return [
                "kind": "split",
                "axis": split.isVertical ? "horizontal" : "vertical",
                "children": children,
            ]
        }
        return view.subviews.first.flatMap {
            automationPaneTree($0, tab: tab, tabActive: tabActive)
        }
    }

    private func terminalAutomationJSONObject(_ json: String) -> Any {
        guard let data = json.data(using: .utf8),
              let value = try? JSONSerialization.jsonObject(with: data) else {
            return [String: Any]()
        }
        return value
    }

    /// Reparents an existing pane beside another leaf in the same tab. The
    /// pane view owns its PTY session, so moving the view preserves the
    /// running process, scrollback, current directory, and title state.
    private func movePane(
        sourceID: UUID,
        targetID: UUID,
        direction: LingXiaTerminalSplitDirection,
        tabID: UUID
    ) -> Bool {
        guard sourceID != targetID,
              let tab = tabs.first(where: { $0.id == tabID }),
              tab.id == activeTabID,
              tab.panes.count > 1,
              let source = tab.panes[sourceID],
              let target = tab.panes[targetID],
              source.superview != nil,
              target.superview != nil,
              detachPaneForMove(source, in: tab.rootContainer) else {
            return false
        }

        let split = LingXiaTerminalSplitView()
        split.isVertical = (direction == .left || direction == .right)
        split.translatesAutoresizingMaskIntoConstraints = false
        guard replaceNodeView(target, with: split, in: tab.rootContainer) else {
            LXLog.error("terminal pane move failed: cannot replace target surface=\(surfaceID)", category: "MacTerminal")
            installRootView(source, into: tab.rootContainer)
            return false
        }

        source.translatesAutoresizingMaskIntoConstraints = false
        target.translatesAutoresizingMaskIntoConstraints = false
        if direction == .left || direction == .up {
            split.addArrangedSubview(source)
            split.addArrangedSubview(target)
        } else {
            split.addArrangedSubview(target)
            split.addArrangedSubview(source)
        }

        tab.activePaneID = sourceID
        tab.zoomedPaneID = nil
        applyZoomState(in: tab)
        tab.rootContainer.needsLayout = true
        tab.rootContainer.layoutSubtreeIfNeeded()
        split.equalizeAfterInsertion()
        updatePaneHighlight(in: tab)
        source.focusTerminal()
        lxTerminalLog(
            "workspace.movePane surface=\(surfaceID) tab=\(tabID.uuidString) source=\(sourceID.uuidString) target=\(targetID.uuidString) direction=\(direction)"
        )
        return true
    }

    private func detachPaneForMove(_ pane: LingXiaTerminalPaneView, in root: NSView) -> Bool {
        guard let split = pane.superview as? NSSplitView else {
            return false
        }
        split.removeArrangedSubview(pane)
        pane.removeFromSuperview()
        collapseSingleChildSplit(split, in: root)
        return true
    }

    private func replaceNodeView(_ target: NSView, with replacement: NSView, in root: NSView) -> Bool {
        guard let parent = target.superview else { return false }
        if let split = parent as? NSSplitView {
            if let terminalSplit = split as? LingXiaTerminalSplitView {
                return terminalSplit.replaceArrangedSubviewPreservingDivider(
                    target,
                    with: replacement
                )
            }
            guard let index = split.arrangedSubviews.firstIndex(of: target) else { return false }
            split.removeArrangedSubview(target)
            target.removeFromSuperview()
            replacement.translatesAutoresizingMaskIntoConstraints = true
            split.insertArrangedSubview(replacement, at: index)
            return true
        }

        if parent === root {
            target.removeFromSuperview()
            installRootView(replacement, into: root)
            return true
        }

        target.removeFromSuperview()
        parent.addSubview(replacement)
        NSLayoutConstraint.activate([
            replacement.topAnchor.constraint(equalTo: parent.topAnchor),
            replacement.leadingAnchor.constraint(equalTo: parent.leadingAnchor),
            replacement.trailingAnchor.constraint(equalTo: parent.trailingAnchor),
            replacement.bottomAnchor.constraint(equalTo: parent.bottomAnchor),
        ])
        return true
    }

    private func installRootView(_ view: NSView, into container: NSView) {
        if view.superview === container {
            return
        }
        container.subviews.forEach { $0.removeFromSuperview() }
        view.translatesAutoresizingMaskIntoConstraints = false
        container.addSubview(view)
        NSLayoutConstraint.activate([
            view.topAnchor.constraint(equalTo: container.topAnchor),
            view.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            view.trailingAnchor.constraint(equalTo: container.trailingAnchor),
            view.bottomAnchor.constraint(equalTo: container.bottomAnchor),
        ])
    }

    // The tab owns its panes. Keep only its ID in the callbacks a pane retains.
    private func makePane(
        forTabID tabID: UUID,
        opening: LingXiaTerminalOpening
    ) -> LingXiaTerminalPaneView {
        let pane = LingXiaTerminalPaneView(surfaceID: surfaceID, opening: opening)
        lxTerminalLog("workspace.makePane surface=\(surfaceID) tab=\(tabID.uuidString) pane=\(pane.paneID.uuidString)")
        pane.onActivated = { [weak self] paneID in
            guard let self else { return }
            self.activatePane(paneID, forTabID: tabID)
        }
        pane.onSplitRequested = { [weak self] paneID, direction in
            guard let self else { return }
            self.activatePane(paneID, forTabID: tabID)
            self.splitActivePane(direction: direction)
        }
        pane.onZoomRequested = { [weak self] paneID in
            self?.togglePaneZoom(paneID, forTabID: tabID)
        }
        pane.onRestartRequested = { [weak self, weak pane] _ in
            guard let self, let pane else { return }
            let programs = Set([pane.runningProgram()].compactMap { $0 })
            Self.ask(before: .restart, ending: programs, in: self.window) { [weak pane] in
                pane?.restartShell()
            }
        }
        pane.onTitleChanged = { [weak self] paneID, processTitle, detailTitle in
            self?.updateTitle(processTitle: processTitle, detailTitle: detailTitle, paneID: paneID, tabID: tabID)
        }
        pane.onStatusChanged = { [weak self] in
            self?.refreshTabStrip()
        }
        pane.onAction = { [weak self] action in
            self?.perform(action)
        }
        pane.onNewTab = { [weak self] shell in
            self?.createTabAndActivate(shell: shell)
        }
        pane.onManualTitleChanged = { [weak self] paneID, title in
            let _ = paneID
            self?.updateManualTitle(title, tabID: tabID)
        }
        pane.onTitleEditRequested = { [weak self] paneID in
            guard let self else { return }
            self.activatePane(paneID, forTabID: tabID)
            self.tabRailView.beginEditing(tabID: tabID)
        }
        pane.onExited = { [weak self] paneID in
            self?.closePane(paneID, forTabID: tabID)
        }
        pane.onCloseRequested = { [weak self, weak pane] paneID in
            guard let self, let pane else { return }
            self.askToClose([pane]) { [weak self] in
                self?.closePane(paneID, forTabID: tabID)
            }
        }
        pane.onPaneMoveRequested = { [weak self] sourceID, targetID, direction in
            self?.movePane(
                sourceID: sourceID,
                targetID: targetID,
                direction: direction,
                tabID: tabID
            ) ?? false
        }
        return pane
    }

    private func updateTitle(processTitle: String?, detailTitle: String?, paneID: UUID, tabID: UUID) {
        guard let tab = tabs.first(where: { $0.id == tabID }), tab.panes[paneID] != nil else {
            return
        }
        tab.paneTitles[paneID] = (processTitle, detailTitle)
        guard tab.activePaneID == paneID else { return }
        showActivePaneTitle(in: tab)
    }

    private func showActivePaneTitle(in tab: TerminalTab) {
        guard let paneID = tab.activePaneID,
              let (processTitle, detailTitle) = tab.paneTitles[paneID],
              !tab.titlePinnedByUser else {
            return
        }
        let previousTitle = tab.displayTitle
        let previousSubtitle = tab.displaySubtitle
        let cleanedProcess = processTitle?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let cleanedDetail = detailTitle?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if !cleanedProcess.isEmpty {
            tab.processTitle = cleanedProcess
        }
        tab.detailTitle = cleanedDetail.isEmpty ? nil : cleanedDetail
        if previousTitle != tab.displayTitle || previousSubtitle != tab.displaySubtitle {
            refreshTabStrip()
        }
    }

    private func updateManualTitle(_ title: String, tabID: UUID) {
        let cleaned = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleaned.isEmpty,
              let tab = tabs.first(where: { $0.id == tabID }) else {
            return
        }
        tab.customTitle = cleaned
        tab.titlePinnedByUser = true
        tab.detailTitle = nil
        refreshTabStrip()
    }

    private func closePane(_ paneID: UUID, forTabID tabID: UUID) {
        guard let tab = tabs.first(where: { $0.id == tabID }),
              let pane = tab.panes[paneID] else {
            return
        }

        lxTerminalLog("workspace.closePane surface=\(surfaceID) tab=\(tabID.uuidString) pane=\(paneID.uuidString)")

        if tab.panes.count <= 1 {
            closeTab(id: tabID)
            return
        }

        tab.panes.removeValue(forKey: paneID)
        tab.paneTitles.removeValue(forKey: paneID)
        let neighbour = (pane.superview as? NSSplitView).flatMap { split in
            split.arrangedSubviews.first { $0 !== pane }.flatMap(firstPane)
        }
        if let split = pane.superview as? NSSplitView {
            split.removeArrangedSubview(pane)
            pane.removeFromSuperview()
            collapseSingleChildSplit(split, in: tab.rootContainer)
        } else {
            pane.removeFromSuperview()
        }

        if tab.activePaneID == paneID {
            tab.activePaneID = neighbour?.paneID ?? tab.panes.keys.first
            showActivePaneTitle(in: tab)
        }
        if tab.zoomedPaneID == paneID {
            tab.zoomedPaneID = nil
        }
        applyZoomState(in: tab)
        updatePaneHighlight(in: tab)
        if let activePane = activePane(in: tab) {
            activePane.focusTerminal()
        }
        // The pane may have been what the tab's mark was about.
        refreshTabStrip()
        publishAutomationSnapshot()
    }

    private func firstPane(in view: NSView) -> LingXiaTerminalPaneView? {
        if let pane = view as? LingXiaTerminalPaneView { return pane }
        return (view as? NSSplitView)?.arrangedSubviews.lazy.compactMap { self.firstPane(in: $0) }.first
    }

    private func collapseSingleChildSplit(_ split: NSSplitView, in root: NSView) {
        guard split.arrangedSubviews.count == 1,
              let survivor = split.arrangedSubviews.first else {
            return
        }

        split.removeArrangedSubview(survivor)
        survivor.removeFromSuperview()

        if let parentSplit = split.superview as? NSSplitView,
           let index = parentSplit.arrangedSubviews.firstIndex(of: split) {
            parentSplit.removeArrangedSubview(split)
            split.removeFromSuperview()
            survivor.translatesAutoresizingMaskIntoConstraints = true
            parentSplit.insertArrangedSubview(survivor, at: index)
            collapseSingleChildSplit(parentSplit, in: root)
            return
        }

        if split.superview === root {
            split.removeFromSuperview()
            installRootView(survivor, into: root)
            return
        }

        guard let parent = split.superview else {
            return
        }
        split.removeFromSuperview()
        survivor.translatesAutoresizingMaskIntoConstraints = false
        parent.addSubview(survivor)
        NSLayoutConstraint.activate([
            survivor.topAnchor.constraint(equalTo: parent.topAnchor),
            survivor.leadingAnchor.constraint(equalTo: parent.leadingAnchor),
            survivor.trailingAnchor.constraint(equalTo: parent.trailingAnchor),
            survivor.bottomAnchor.constraint(equalTo: parent.bottomAnchor),
        ])
    }

    private func activatePane(_ paneID: UUID, forTabID tabID: UUID) {
        guard let tab = tabs.first(where: { $0.id == tabID }) else { return }
        inputArmed = true
        tab.activePaneID = paneID
        lxTerminalLog("workspace.activatePane surface=\(surfaceID) tab=\(tabID.uuidString) pane=\(paneID.uuidString)")
        if activeTabID != tabID {
            activateTab(id: tabID, focusPane: false)
        }
        showActivePaneTitle(in: tab)
        updatePaneHighlight(in: tab)
        publishAutomationSnapshot()
    }

    private func togglePaneZoom(_ paneID: UUID, forTabID tabID: UUID) {
        guard let tab = tabs.first(where: { $0.id == tabID }),
              tab.panes[paneID] != nil else {
            return
        }
        inputArmed = true
        tab.activePaneID = paneID
        tab.zoomedPaneID = (tab.zoomedPaneID == paneID) ? nil : paneID
        lxTerminalLog("workspace.toggleZoom surface=\(surfaceID) tab=\(tabID.uuidString) pane=\(paneID.uuidString) zoomed=\(tab.zoomedPaneID != nil)")
        applyZoomState(in: tab)
        updatePaneHighlight(in: tab)
        publishAutomationSnapshot()
        tab.panes[paneID]?.focusTerminal()
    }

    private func updatePaneHighlight(in tab: TerminalTab) {
        for (paneID, pane) in tab.panes {
            pane.setActive(paneID == tab.activePaneID)
            pane.setZoomed(tab.zoomedPaneID == paneID)
        }
    }

    private func applyZoomState(in tab: TerminalTab) {
        let dragEnabled = tab.panes.count > 1 && tab.zoomedPaneID == nil
        for (paneID, pane) in tab.panes {
            pane.isHidden = tab.zoomedPaneID.map { $0 != paneID } ?? false
            pane.setPaneDragEnabled(dragEnabled)
        }
        tab.rootContainer.layoutSubtreeIfNeeded()
    }

    private func activeTab() -> TerminalTab? {
        guard let activeTabID else { return nil }
        return tabs.first(where: { $0.id == activeTabID })
    }

    private func activePane(in tab: TerminalTab) -> LingXiaTerminalPaneView? {
        if let paneID = tab.activePaneID,
           let pane = tab.panes[paneID] {
            return pane
        }
        if let first = tab.panes.values.first {
            tab.activePaneID = first.paneID
            return first
        }
        return nil
    }
}

#endif
