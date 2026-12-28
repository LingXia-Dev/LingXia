#if os(macOS)
import AppKit

/// A float's card: the floor of what it holds, seen until that draws, with a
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
    private let surfaceId: String
    private var spinner: NSProgressIndicator?

    /// `strip` keeps the top of the card free for the close button of a web document.
    init(appId: String, surfaceId: String, frame: NSRect, cornerRadius: CGFloat, strip: CGFloat = 0) {
        self.appId = appId
        self.surfaceId = surfaceId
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

    private let line = CALayer()
    private var corners: FloatCorners?

    /// Near a side the shadow draws in, as its window ends there.
    func take(_ corners: FloatCorners) {
        guard let layer, let shape = body.layer else { return }
        shape.maskedCorners = corners.card
        let stands = corners.room > 0
        self.corners = corners
        updateHairline()
        let near = min(1, corners.room / Self.shadowReach)
        layer.shadowOpacity = stands ? Self.shadowOpacity : 0
        layer.shadowRadius = Self.shadowBlur * near
        layer.shadowOffset = CGSize(width: 0, height: -Self.shadowDrop * near)
        // Without a path the shadow is taken from the page again in every frame it draws.
        let radius = min(shape.cornerRadius, bounds.width / 2, bounds.height / 2)
        layer.shadowPath = stands
            ? CGPath(roundedRect: bounds, cornerWidth: radius, cornerHeight: radius, transform: nil) : nil
    }

    /// One device pixel, also on another screen.
    private func updateHairline() {
        let scale = window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2
        if let body = body.layer { corners?.placeLine(line, on: body, scale: scale) }
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        updateHairline()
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

    /// The colours, in the look of what the card holds, which its float's window does not carry.
    func updateGround() {
        let dark = WebViewManager.resolvedDarkAppearance(appId: appId)
        guard let appearance = NSAppearance(named: dark ? .darkAqua : .aqua) else { return }
        let ground = WebViewManager.floor(appId: appId, shown: surfaceId)
            ?? LxAppHostTheme.resolved(.overlayBackground, for: appearance)
        appearance.performAsCurrentDrawingAppearance {
            body.layer?.backgroundColor = ground.cgColor
            line.borderColor = (NativeComponentColorStyle.parseColor(
                themeRole("", "line-on-overlay", dark).toString()) ?? NSColor.separatorColor).cgColor
            layer?.shadowColor = (role("shadow") ?? .black).cgColor
        }
        // Against the ground, as a page can have another appearance than its lxapp.
        if let color = ground.usingColorSpace(.sRGB) {
            let luminance = 0.2126 * color.redComponent + 0.7152 * color.greenComponent + 0.0722 * color.blueComponent
            spinner?.appearance = NSAppearance(named: luminance < 0.5 ? .darkAqua : .aqua)
        }
    }

    private func role(_ name: String) -> NSColor? {
        NativeComponentColorStyle.parseColor(roleOf(appId, surfaceId, name).toString())
    }
}
#endif
