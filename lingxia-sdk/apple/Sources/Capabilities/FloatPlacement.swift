import CoreGraphics

/// Where a float on iOS lies in its window: the size it asked for, cut to the window it has now.
struct FloatPlacement {
    /// What stays free beside a panel that only a press beside it closes; iOS has no Back.
    static let roomBeside: CGFloat = 56
    private static let smallest: CGFloat = 160

    /// Points, or a part of the window; not finite or not positive when not asked for.
    let width: Double
    let height: Double
    let widthRatio: Double
    let heightRatio: Double
    /// `SurfacePosition` of the core: centre, bottom, left, right, top.
    let position: Int32
    let closesOnlyByPressBeside: Bool

    func frame(in window: CGRect) -> CGRect {
        let height = Self.side(height, ratio: heightRatio, otherwise: 0.55, of: window.height)
        var width = Self.side(width, ratio: widthRatio, otherwise: 0.9, of: window.width)
        let isPanel = (position == 2 || position == 3) && height >= window.height
        if isPanel && closesOnlyByPressBeside {
            width = min(width, max(window.width - Self.roomBeside, 0))
        }
        let x = switch position {
        case 2: window.minX
        case 3: window.maxX - width
        default: window.midX - width / 2
        }
        let y = switch position {
        case 1: window.maxY - height
        case 4: window.minY
        default: window.midY - height / 2
        }
        return CGRect(x: x, y: y, width: width, height: height)
    }

    private static func side(_ asked: Double, ratio: Double, otherwise: CGFloat, of window: CGFloat) -> CGFloat {
        let size = if asked.isFinite, asked > 0 {
            CGFloat(asked)
        } else if ratio.isFinite, ratio > 0 {
            window * CGFloat(min(ratio, 1))
        } else {
            window * otherwise
        }
        return min(max(size, smallest), window)
    }
}
