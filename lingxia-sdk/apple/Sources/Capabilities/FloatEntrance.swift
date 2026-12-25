#if os(macOS)
import CoreGraphics

/// How a float's card comes in: from beyond the edge of its region that it belongs to, or, in the
/// middle, out of nothing.
enum FloatEntrance: Equatable {
    /// So far beside its place at the start, y up.
    case sideways(CGFloat)
    case upright(CGFloat)
    case fade

    /// `card` lies in a region of that size, whose origin is zero.
    init(position: Int32, card: CGRect, region: CGSize) {
        switch position {
        case 1: self = .upright(-card.maxY)
        case 2: self = .sideways(-card.maxX)
        case 3: self = .sideways(region.width - card.minX)
        case 4: self = .upright(region.height - card.minY)
        default: self = .fade
        }
    }
}
#endif
