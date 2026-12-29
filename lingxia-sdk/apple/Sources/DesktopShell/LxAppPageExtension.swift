#if os(macOS) && compiler(>=6.2)
import AppKit

/// Carries the page's edge on beneath the sidebar. The system's view would take the page's clicks
/// itself, so a point is looked up in the page alone.
@available(macOS 26.0, *)
final class LxAppPageExtension: NSBackgroundExtensionView {
    override func hitTest(_ point: NSPoint) -> NSView? {
        guard !isHidden, let content = contentView, let parent = content.superview else { return nil }
        return content.hitTest(parent.convert(point, from: superview))
    }
}
#endif
