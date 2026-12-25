#if os(macOS)
import AppKit

/// A float's card: the ground of its lxapp's floating pages, seen until the page draws.
final class FloatCard: NSView {
    /// What the page fills.
    let content = NSView()
    private let appId: String
    private var spinner: NSProgressIndicator?

    init(appId: String, frame: NSRect, cornerRadius: CGFloat) {
        self.appId = appId
        super.init(frame: frame)
        wantsLayer = true
        layer?.cornerRadius = cornerRadius
        layer?.masksToBounds = true
        layer?.edgeAntialiasingMask = [.layerLeftEdge, .layerRightEdge, .layerBottomEdge, .layerTopEdge]
        content.frame = bounds
        content.autoresizingMask = [.width, .height]
        content.wantsLayer = true
        addSubview(content)
        updateGround()
    }

    required init?(coder: NSCoder) {
        nil
    }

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

    /// In the lxapp's own scheme, which its float's window does not carry.
    func updateGround() {
        let dark = WebViewManager.resolvedDarkAppearance(appId: appId)
        guard let appearance = NSAppearance(named: dark ? .darkAqua : .aqua) else { return }
        let ground = WebViewManager.declaredOverlayColor(appId: appId, dark: dark)
            ?? LxAppHostTheme.resolved(.overlayBackground, for: appearance)
        appearance.performAsCurrentDrawingAppearance { layer?.backgroundColor = ground.cgColor }
        spinner?.appearance = appearance
    }
}
#endif
