#if os(macOS)
import AppKit

/// A float's card: the ground of its lxapp's floating pages, seen until the page draws, with a
/// shadow and a hairline that part it from what lies under it.
final class FloatCard: NSView {
    /// How far the shadow is seen past the card.
    static let shadowReach = 2 * shadowBlur + shadowDrop
    private static let shadowBlur: CGFloat = 20
    private static let shadowDrop: CGFloat = 6
    private static let shadowOpacity: Float = 0.18

    /// What the page fills: all of the card, or what the strip leaves of it.
    let content = NSView()
    /// Cuts the page to the card's corners; the card's own layer would cut its shadow as well.
    private let body = NSView()
    private let strip: CGFloat
    private let appId: String
    private var spinner: NSProgressIndicator?

    /// `strip` keeps the top of the card free for the close button of a web document.
    init(appId: String, frame: NSRect, cornerRadius: CGFloat, strip: CGFloat = 0) {
        self.appId = appId
        self.strip = strip
        super.init(frame: frame)
        wantsLayer = true
        layer?.masksToBounds = false
        body.frame = bounds
        body.autoresizingMask = [.width, .height]
        body.wantsLayer = true
        body.layer?.cornerRadius = cornerRadius
        body.layer?.masksToBounds = true
        body.layer?.edgeAntialiasingMask = [.layerLeftEdge, .layerRightEdge, .layerBottomEdge, .layerTopEdge]
        addSubview(body)
        content.frame = DocumentStrip.document(in: bounds, strip: strip)
        content.autoresizingMask = [.width, .height]
        content.wantsLayer = true
        body.addSubview(content)
        updateGround()
    }

    /// Takes the shape for where the card lies now, at its present size. One that touches its
    /// region needs no edge; near a side the shadow draws in, as its window ends there.
    func take(_ corners: FloatCorners) {
        guard let layer, let shape = body.layer else { return }
        shape.maskedCorners = corners.card
        let stands = corners.room > 0
        shape.borderWidth = stands ? 1 / (window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2) : 0
        let near = min(1, corners.room / Self.shadowReach)
        layer.shadowOpacity = stands ? Self.shadowOpacity : 0
        layer.shadowRadius = Self.shadowBlur * near
        layer.shadowOffset = CGSize(width: 0, height: -Self.shadowDrop * near)
        // Without a path the shadow is taken from the page again in every frame it draws.
        let radius = min(shape.cornerRadius, bounds.width / 2, bounds.height / 2)
        layer.shadowPath = stands
            ? CGPath(roundedRect: bounds, cornerWidth: radius, cornerHeight: radius, transform: nil) : nil
    }

    required init?(coder: NSCoder) {
        nil
    }

    /// How far the close button lies from the card's top and its end.
    var closeButtonMargin: CGFloat { strip > 0 ? DocumentStrip.buttonMargin : 12 }

    /// A web view is white until its page draws. Clear, not hidden: a hidden page draws nothing.
    var showsPage = true {
        didSet { content.alphaValue = showsPage ? 1 : 0 }
    }

    func spin() {
        guard spinner == nil else { return }
        let spinner = NSProgressIndicator()
        spinner.style = .spinning
        spinner.controlSize = .small
        spinner.translatesAutoresizingMaskIntoConstraints = false
        addSubview(spinner)
        NSLayoutConstraint.activate([
            spinner.centerXAnchor.constraint(equalTo: centerXAnchor),
            spinner.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
        spinner.startAnimation(nil)
        self.spinner = spinner
        updateGround()
    }

    func pageDrew() {
        spinner?.removeFromSuperview()
        spinner = nil
        showsPage = true
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        updateGround()
    }

    /// The colours, in the lxapp's own scheme, which its float's window does not carry.
    func updateGround() {
        let dark = WebViewManager.resolvedDarkAppearance(appId: appId)
        guard let appearance = NSAppearance(named: dark ? .darkAqua : .aqua) else { return }
        let ground = WebViewManager.declaredOverlayColor(appId: appId, dark: dark)
            ?? LxAppHostTheme.resolved(.overlayBackground, for: appearance)
        appearance.performAsCurrentDrawingAppearance {
            body.layer?.backgroundColor = ground.cgColor
            body.layer?.borderColor = (role("line-on-overlay", dark: dark) ?? .separatorColor).cgColor
            layer?.shadowColor = (role("shadow", dark: dark) ?? .black).cgColor
        }
        spinner?.appearance = appearance
    }

    private func role(_ name: String, dark: Bool) -> NSColor? {
        NativeComponentColorStyle.parseColor(themeRole(appId, name, dark).toString())
    }
}
#endif
