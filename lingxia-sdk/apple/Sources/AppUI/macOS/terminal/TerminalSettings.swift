#if os(macOS)
import AppKit

// The configuration in effect for terminal surfaces.
//
// The shared Rust layer owns schema, storage and merging, and applies the
// theme itself — cell colors resolve when a frame is built, so a theme change
// is a repaint of every live session. What is left here is the half only the
// platform can do: work out which of the configured font candidates is
// actually installed, and turn the rest into view state.
@MainActor
struct LingXiaTerminalSettings: Decodable {
    struct Font: Decodable {
        var family: [String] = []
        var size: CGFloat = LingXiaTerminalFont.defaultSize
        var lineHeight: CGFloat = 1
        var ligatures: Bool = true
    }

    struct Keyboard: Decodable {
        var optionAsAlt = false
    }

    struct Selection: Decodable {
        var copyOnSelect = false
    }

    var font = Font()
    var keyboard = Keyboard()
    var selection = Selection()

    /// Publish the installed families so settings and product-control commands
    /// report what is really available. Enumerating them is platform work the
    /// shared configuration layer cannot do.
    nonisolated static func registerInstalledFonts() {
        terminalRegisterFonts(LingXiaTerminalFontCatalog.installedJSON())
    }

    /// Load from the engine, which merges product defaults with the user's
    /// `terminal.json` and applies the theme on the way through.
    static func load() -> LingXiaTerminalSettings {
        let dark = NSApp?.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        let settings = decode(prepare(dark: dark))
        // The load applied the theme, so the chrome derived from it is now
        // current — read it here rather than leaving the first paint on the
        // built-in fallback.
        LingXiaTerminalChrome.reload()
        return settings
    }

    /// Publish the configuration for the given appearance; any thread. Every installed font is
    /// measured, which takes seconds on a Mac with many fonts.
    @discardableResult
    nonisolated static func prepare(dark: Bool) -> String {
        registerInstalledFonts()
        return terminalLoadConfig(dark).toString()
    }

    /// Read the already-published configuration after a generation change.
    /// This avoids re-reading files and enumerating every font per pane.
    static func current() -> LingXiaTerminalSettings {
        decode(terminalCurrentConfig().toString())
    }

    private static func decode(_ json: String) -> LingXiaTerminalSettings {
        guard let data = json.data(using: .utf8),
              let settings = try? JSONDecoder().decode(LingXiaTerminalSettings.self, from: data)
        else {
            LXLog.error("terminal configuration unreadable; using built-in defaults", category: "MacTerminal")
            return LingXiaTerminalSettings()
        }
        return settings
    }

    /// The first installed candidate, with the outcome logged.
    ///
    /// Nothing is bundled, so a configured family may simply be absent; a
    /// silent downgrade is the failure a user cannot diagnose, hence the log
    /// naming both what was asked for and what was used.
    func resolvedFontFamily() -> String? {
        guard !font.family.isEmpty else { return nil }
        let installed = LingXiaTerminalFontCatalog.installed()
        var missing: [String] = []
        for candidate in font.family {
            if let match = installed.first(where: {
                $0.family.compare(candidate, options: .caseInsensitive) == .orderedSame
            }) {
                if !missing.isEmpty {
                    LXLog.info(
                        "terminal font: using \(match.family); not installed: \(missing.joined(separator: ", "))",
                        category: "MacTerminal"
                    )
                }
                return match.family
            }
            missing.append(candidate)
        }
        LXLog.error(
            "terminal font: none of \(font.family.joined(separator: ", ")) is an installed monospace family; falling back",
            category: "MacTerminal"
        )
        return nil
    }

    /// The configured face, or the built-in fallback chain when no candidate
    /// resolves.
    func makeFont() -> NSFont {
        guard let family = resolvedFontFamily(),
              let resolved = LingXiaTerminalFont.named(family, size: font.size)
        else {
            return LingXiaTerminalFont.regular(size: font.size)
        }
        return LingXiaTerminalFont.withCascade(resolved)
    }
}
#endif
