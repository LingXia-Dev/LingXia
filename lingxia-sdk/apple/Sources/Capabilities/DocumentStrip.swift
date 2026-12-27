import CoreGraphics

/// The strip above a web document native code owns: it holds the close button, so that this lies on
/// nothing of the page. The float keeps its size and the document gets what is left.
enum DocumentStrip {
    static let height: CGFloat = 48
    static let button: CGFloat = 32
    /// From the strip's top and from its end.
    static let buttonMargin = (height - button) / 2

    /// What of a card's `bounds` is left under a strip of this height, counted from the bottom up.
    static func document(in bounds: CGRect, strip: CGFloat) -> CGRect {
        CGRect(x: bounds.minX, y: bounds.minY, width: bounds.width, height: max(0, bounds.height - strip))
    }
}
