#if os(macOS)
import AppKit

@MainActor
protocol HostThemePanel: AnyObject {
    func restylePanel()
}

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
            NativeComponentColorStyle.parseColor(hostGroundStep(ground.rawValue, step.rawValue, isDark(appearance)).toString())
                ?? platformDefault(step)
        }
    }

    /// The hairline round a page card on the shell; clear where the two grounds part without it.
    static var pageEdge: NSColor {
        NSColor(name: nil) { appearance in
            let edge = hostPageEdge(isDark(appearance)).toString()
            return edge == "none" ? .clear : NativeComponentColorStyle.parseColor(edge) ?? .separatorColor
        }
    }

    /// Chrome resolves these colours into layers when it is built or its appearance changes,
    /// so a replaced host theme (a dev session's saved `themes/*.json`) asks every view in
    /// every window to do that again.
    @MainActor
    static func reapplyEverywhere() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        for window in NSApp.windows {
            (window as? HostThemePanel)?.restylePanel()
            guard let root = window.contentView?.superview ?? window.contentView else { continue }
            reapply(root)
        }
    }

    /// Only the SDK's own views: AppKit and WebKit views resolve dynamic colours at draw time.
    @MainActor
    private static func reapply(_ view: NSView) {
        view.lxPullToRefreshController?.restyle()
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
        return NativeComponentColorStyle.parseColor(themeRole("", roleName(role), dark).toString())
            ?? platformDefault(role, dark: dark)
    }

    /// How much of `role` lies over a system material that at worst looks like `beneath`.
    static func share(of role: LxAppHostThemeRole, over beneath: String, for appearance: NSAppearance) -> CGFloat {
        CGFloat(hostGroundShare(roleName(role), beneath, isDark(appearance)))
    }

    static func isDark(_ appearance: NSAppearance) -> Bool {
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

    /// `alpha: nil` keeps the role color's own alpha, so a translucent hairline (a theme's
    /// `line`, or the platform's `separatorColor`) is not forced up to a solid line.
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

/// A sibling below the sidebar keeps AppKit vibrancy out of the product's text and icons.
@MainActor
final class SidebarBackdrop: NSView {
    enum Placement { case docked, peek, panel }
    private let placement: Placement
    private let tint = NSView()
    private var material: NSView?

    init(_ placement: Placement) {
        self.placement = placement
        super.init(frame: .zero)
        wantsLayer = true
        // Glass draws a dark rim outside its bounds, into the card and its margins.
        // A peek, unlike the dock, needs its shadow outside the slot.
        if placement == .docked { layer?.masksToBounds = true }
        tint.wantsLayer = true
        tint.autoresizingMask = [.width, .height]
        addSubview(tint)
        NSWorkspace.shared.notificationCenter.addObserver(
            self, selector: #selector(refresh), name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func viewWillMove(toWindow newWindow: NSWindow?) {
        super.viewWillMove(toWindow: newWindow)
        for name in [NSWindow.didBecomeMainNotification, NSWindow.didResignMainNotification,
                     NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification] {
            if let window { NotificationCenter.default.removeObserver(self, name: name, object: window) }
            if let newWindow {
                NotificationCenter.default.addObserver(self, selector: #selector(refresh), name: name, object: newWindow)
            }
        }
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        refresh()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        refresh()
    }

    private func makeMaterial() -> NSView {
        #if compiler(>=6.2)
        if #available(macOS 26.0, *), placement != .panel {
            let glass = NSGlassEffectView(frame: bounds)
            glass.contentView = NSView(frame: bounds)
            glass.style = .regular
            glass.cornerRadius = 0
            return glass
        }
        #endif
        let effect = NSVisualEffectView(frame: bounds)
        effect.material = placement == .docked ? .sidebar : .popover
        effect.blendingMode = placement == .peek ? .withinWindow : .behindWindow
        effect.state = placement == .panel ? .active : .followsWindowActiveState
        return effect
    }

    /// The material over what suits its look least: black in light, bright colours in dark. Glass lets
    /// more of it through than the older materials do; in dark it dims a white page, not a colourful one.
    private var worstBeneath: String {
        let dark = LxAppHostTheme.isDark(effectiveAppearance)
        if material is NSVisualEffectView { return dark ? "#505050" : "#d0d0d0" }
        return dark ? "#ffffff" : "#858585"
    }

    /// The older dark materials are a light grey, which at the common least share takes a deep
    /// ground's hue; more of the ground stays over them.
    private var leastShare: CGFloat {
        material is NSVisualEffectView && LxAppHostTheme.isDark(effectiveAppearance) ? 0.85 : 0
    }

    @objc private func refresh() {
        let workspace = NSWorkspace.shared
        // A sheet or file panel takes key status while its window stays main. The rail's nonactivating
        // child panel hides on app deactivation and becomes neither.
        let active = placement == .panel
            || window.map { $0.canBecomeMain ? $0.isMainWindow : $0.isKeyWindow } == true
        let enabled = window != nil && !hostGlassSolid() && !workspace.accessibilityDisplayShouldReduceTransparency
            && !workspace.accessibilityDisplayShouldIncreaseContrast
        if enabled, material == nil {
            let effect = makeMaterial()
            effect.autoresizingMask = [.width, .height]
            addSubview(effect, positioned: .below, relativeTo: tint)
            material = effect
        } else if !enabled {
            material?.removeFromSuperview()
            material = nil
        }
        let role: LxAppHostThemeRole = placement == .panel ? .overlayBackground : .shell
        let color = LxAppHostTheme.resolved(role, for: effectiveAppearance)
        // The older material draws its own inactive look (`followsWindowActiveState`). Glass stays
        // mounted under the flat base, so reactivating does not rebuild it.
        let translucent = enabled && (active || material is NSVisualEffectView)
        let alpha = translucent
            ? max(leastShare, LxAppHostTheme.share(of: role, over: worstBeneath, for: effectiveAppearance))
            : 1
        tint.layer?.backgroundColor = themeCGColor(color.withAlphaComponent(alpha))
    }
}
#endif
