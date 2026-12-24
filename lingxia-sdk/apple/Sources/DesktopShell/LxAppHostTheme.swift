#if os(macOS)
import AppKit

enum LxAppHostThemeRole {
    case shell
    case pageFloor
    case surfaceBackground
    case overlayBackground
    case foreground
    case mutedForeground
    case accent
    case separator
}

/// What a row or a divider lies on. It is drawn as a step of that ground, never in a page role,
/// so it shows on a shell lighter than the page as well as on a darker one.
enum LxAppHostGround: String {
    case shell
    case page = "canvas"
    case overlay = "surface-overlay"
}

enum LxAppHostGroundStep: String {
    case hovered
    case pressed
    case selected
    case line
}

/// Product chrome colours: the host theme's roles, or AppKit's own colours when the product
/// ships no theme.
enum LxAppHostTheme {
    /// The ground around pages: window, sidebar, rail and gutters.
    static var shell: NSColor {
        adaptive(.shell)
    }

    /// What lies under a page until it paints.
    static var pageFloor: NSColor {
        adaptive(.pageFloor)
    }

    static var surfaceBackground: NSColor {
        adaptive(.surfaceBackground)
    }

    /// Panels floating over the shell and its pages.
    static var overlayBackground: NSColor {
        adaptive(.overlayBackground)
    }

    static var foreground: NSColor {
        adaptive(.foreground)
    }

    static var mutedForeground: NSColor {
        adaptive(.mutedForeground)
    }

    static var accent: NSColor {
        adaptive(.accent)
    }

    static var separator: NSColor {
        adaptive(.separator)
    }

    static func step(_ step: LxAppHostGroundStep, on ground: LxAppHostGround) -> NSColor {
        NSColor(name: nil) { appearance in
            parseColor(hostGroundStep(ground.rawValue, step.rawValue, isDark(appearance)).toString())
                ?? platformDefault(step)
        }
    }

    /// The hairline round a page card on the shell; clear where the two grounds part without it.
    static var pageEdge: NSColor {
        NSColor(name: nil) { appearance in
            let edge = hostPageEdge(isDark(appearance)).toString()
            return edge == "none" ? .clear : parseColor(edge) ?? .separatorColor
        }
    }

    /// Chrome resolves these colours into layers when it is built or its appearance changes,
    /// so a replaced host theme (a dev session's saved `themes/*.json`) asks every view in
    /// every window to do that again.
    @MainActor
    static func reapplyEverywhere() {
        for window in NSApp.windows {
            guard let root = window.contentView?.superview ?? window.contentView else { continue }
            reapply(root)
        }
    }

    /// Only the SDK's own views: AppKit and WebKit views resolve dynamic colours at draw time.
    @MainActor
    private static func reapply(_ view: NSView) {
        if Bundle(for: type(of: view)) == Bundle(for: LxAppHostThemeLayerView.self) {
            view.viewDidChangeEffectiveAppearance()
        }
        view.needsDisplay = true
        for subview in view.subviews {
            reapply(subview)
        }
    }

    private static func adaptive(_ role: LxAppHostThemeRole) -> NSColor {
        NSColor(name: nil) { appearance in resolved(role, for: appearance) }
    }

    static func resolved(
        _ role: LxAppHostThemeRole,
        for appearance: NSAppearance
    ) -> NSColor {
        let dark = isDark(appearance)
        return parseColor(themeRole("", roleName(role), dark).toString())
            ?? platformDefault(role, dark: dark)
    }

    private static func isDark(_ appearance: NSAppearance) -> Bool {
        appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
    }

    private static func roleName(_ role: LxAppHostThemeRole) -> String {
        switch role {
        case .shell: "shell"
        case .pageFloor: "canvas"
        case .surfaceBackground: "surface"
        case .overlayBackground: "surface-overlay"
        case .foreground: "text"
        case .mutedForeground: "text-muted"
        case .accent: "accent"
        case .separator: "line"
        }
    }

    private static func platformDefault(_ role: LxAppHostThemeRole, dark: Bool) -> NSColor {
        switch role {
        case .shell: .windowBackgroundColor
        case .pageFloor, .surfaceBackground: .controlBackgroundColor
        // AppKit's lighter ground of the two in either look.
        case .overlayBackground: dark ? .windowBackgroundColor : .controlBackgroundColor
        case .foreground: .labelColor
        case .mutedForeground: .secondaryLabelColor
        case .accent: .controlAccentColor
        case .separator: .separatorColor
        }
    }

    private static func platformDefault(_ step: LxAppHostGroundStep) -> NSColor {
        switch step {
        case .hovered: .labelColor.withAlphaComponent(0.06)
        case .pressed: .labelColor.withAlphaComponent(0.1)
        case .selected: .unemphasizedSelectedContentBackgroundColor
        case .line: .separatorColor
        }
    }

    private static func parseColor(_ value: String) -> NSColor? {
        guard value.count == 7,
              value.first == "#",
              let rgb = UInt32(value.dropFirst(), radix: 16) else {
            return nil
        }
        return NSColor(
            srgbRed: CGFloat((rgb >> 16) & 0xFF) / 255,
            green: CGFloat((rgb >> 8) & 0xFF) / 255,
            blue: CGFloat(rgb & 0xFF) / 255,
            alpha: 1
        )
    }
}

extension NSView {
    /// `NSColor.cgColor` resolves against the *current drawing* appearance,
    /// which outside a draw pass is the system's — not this view's. A layer
    /// colour assigned straight from a dynamic colour therefore ignores the
    /// product's own light/dark setting and never re-resolves when it changes.
    func themeCGColor(_ color: NSColor) -> CGColor {
        var resolved = color.cgColor
        effectiveAppearance.performAsCurrentDrawingAppearance {
            resolved = color.cgColor
        }
        return resolved
    }
}

@MainActor
final class LxAppHostThemeLayerView: NSView {
    private let role: LxAppHostThemeRole
    private let alpha: CGFloat?

    /// `alpha: nil` keeps the role color's own alpha, so a platform hairline
    /// (`separatorColor` is a low-alpha tint) stays a hairline instead of being
    /// forced up to a solid line.
    init(role: LxAppHostThemeRole, alpha: CGFloat? = 1) {
        self.role = role
        self.alpha = alpha
        super.init(frame: .zero)
        wantsLayer = true
        updateThemeColor()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func accessibilityChildren() -> [Any]? {
        isHeldByModalFloat ? [] : super.accessibilityChildren()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        updateThemeColor()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        updateThemeColor()
    }

    private func updateThemeColor() {
        effectiveAppearance.performAsCurrentDrawingAppearance {
            let color = LxAppHostTheme.resolved(role, for: effectiveAppearance)
            layer?.backgroundColor = alpha.map(color.withAlphaComponent)?.cgColor ?? color.cgColor
        }
    }
}
#endif
