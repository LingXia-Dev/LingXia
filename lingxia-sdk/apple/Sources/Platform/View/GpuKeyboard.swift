import CoreGraphics

enum GpuKeyboard {
    /// How much of a page's bottom a keyboard at `frame` covers, all in the page's coordinates:
    /// 0 for one below the page. Nil for a frame of no keyboard at the bottom of `window`: the
    /// system also tells an empty frame, and a floating keyboard takes no room from the page.
    static func height(of frame: CGRect, over bounds: CGRect, in window: CGRect) -> CGFloat? {
        if frame.minY >= bounds.maxY { return 0 }
        guard !frame.isEmpty, frame.maxY >= window.maxY - 1 else { return nil }
        return bounds.maxY - max(frame.minY, bounds.minY)
    }
}
