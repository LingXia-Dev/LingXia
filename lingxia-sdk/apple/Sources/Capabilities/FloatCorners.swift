#if os(macOS)
import QuartzCore

/// Which corners round a float: its window's where they meet the rounded shape it lies in, its
/// card's everywhere else. A card corner in a corner of the region takes the region's shape, so
/// the backdrop shows behind neither.
struct FloatCorners: Equatable {
    let window: CACornerMask
    let card: CACornerMask
    /// From the card to the nearest side of its region; 0 where it touches one.
    let room: CGFloat

    /// Frames in one coordinate space, y up. `clip` is the rounded shape, nil when there is none.
    init(region: CGRect, card: CGRect, clip: CGRect?) {
        window = clip.map { Self.shared(region, $0) } ?? []
        self.card = CACornerMask.all.subtracting(Self.shared(card, region))
        let nearest = min(
            card.minX - region.minX, region.maxX - card.maxX, card.minY - region.minY, region.maxY - card.maxY)
        room = nearest < 1 ? 0 : nearest
    }

    private static func shared(_ a: CGRect, _ b: CGRect) -> CACornerMask {
        // Constraints and screen conversion may leave the frames a fraction apart.
        let meets = { (p: CGFloat, q: CGFloat) in abs(p - q) < 1 }
        let left = meets(a.minX, b.minX), right = meets(a.maxX, b.maxX)
        let bottom = meets(a.minY, b.minY), top = meets(a.maxY, b.maxY)
        var corners: CACornerMask = []
        if left && bottom { corners.insert(.layerMinXMinYCorner) }
        if right && bottom { corners.insert(.layerMaxXMinYCorner) }
        if left && top { corners.insert(.layerMinXMaxYCorner) }
        if right && top { corners.insert(.layerMaxXMaxYCorner) }
        return corners
    }
}

private extension CACornerMask {
    static let all: CACornerMask = [
        .layerMinXMinYCorner, .layerMaxXMinYCorner, .layerMinXMaxYCorner, .layerMaxXMaxYCorner,
    ]
}
#endif
