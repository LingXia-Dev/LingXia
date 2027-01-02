import Foundation

/// What the launch shows in one window. The CLI, Android and HarmonyOS choose by
/// the same rule.
enum LaunchFace: Equatable {
    case image
    case landscape
    /// The ground with the centred icon.
    case icon

    /// The share of an image, in tenths, that filling the window must leave in
    /// sight, unless it is an upright phone's.
    private static let minVisibleTenths = 7
    private static let widePoints: CGFloat = 600

    /// The window in pixels with `scale` of them to a point, and the image's pixels.
    static func choose(
        width: Int, height: Int, scale: CGFloat, image: (width: Int, height: Int)?,
        hasLandscape: Bool
    ) -> LaunchFace {
        if hasLandscape, width > height { return .landscape }
        guard let image else { return .icon }
        if width <= height, CGFloat(width) / scale < widePoints { return .image }
        // Whole numbers, so that exactly 70 % counts on every platform.
        let a = width * image.height
        let b = height * image.width
        return 10 * min(a, b) >= minVisibleTenths * max(a, b) ? .image : .icon
    }
}
