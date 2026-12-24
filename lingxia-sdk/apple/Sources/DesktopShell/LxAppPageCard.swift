#if os(macOS)
import AppKit

/// The card a page lies in on the shell: rounded, on the page floor, with a hairline of one
/// physical pixel inside its shape. The page is laid out inside the hairline, so the line covers
/// nothing of it, and both belong to one layer tree, so they resize as one.
@MainActor
final class LxAppPageCard: NSView {
    /// What the page fills.
    let content = NSView()

    var cornerRadius: CGFloat {
        didSet { if oldValue != cornerRadius { updateEdge() } }
    }

    /// Set while the card covers its whole pane: no shell shows around it to be parted from.
    var fillsPane = false {
        didSet { if oldValue != fillsPane { updateEdge() } }
    }

    private var insets: [NSLayoutConstraint] = []

    init(cornerRadius: CGFloat) {
        self.cornerRadius = cornerRadius
        super.init(frame: .zero)
        wantsLayer = true
        layer?.masksToBounds = true
        content.wantsLayer = true
        content.layer?.masksToBounds = true
        content.translatesAutoresizingMaskIntoConstraints = false
        addSubview(content)
        insets = [
            content.topAnchor.constraint(equalTo: topAnchor),
            content.leadingAnchor.constraint(equalTo: leadingAnchor),
            bottomAnchor.constraint(equalTo: content.bottomAnchor),
            trailingAnchor.constraint(equalTo: content.trailingAnchor),
        ]
        NSLayoutConstraint.activate(insets)
        updateColors()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        updateColors()
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        updateEdge()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        updateColors()
    }

    private func updateColors() {
        layer?.backgroundColor = themeCGColor(LxAppHostTheme.pageFloor)
        updateEdge()
    }

    private func updateEdge() {
        let color = themeCGColor(LxAppHostTheme.pageEdge)
        let drawn = !fillsPane && cornerRadius > 0 && color.alpha > 0
        let scale = window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2
        let width = drawn ? 1 / max(1, scale) : 0
        layer?.cornerRadius = cornerRadius
        layer?.borderColor = color
        layer?.borderWidth = width
        content.layer?.cornerRadius = max(0, cornerRadius - width)
        for inset in insets where inset.constant != width {
            inset.constant = width
        }
    }
}
#endif
