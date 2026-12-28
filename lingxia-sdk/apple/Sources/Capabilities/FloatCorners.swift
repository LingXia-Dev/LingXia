import QuartzCore

/// Which corners round a float: its window's where they meet the rounded shape it lies in, its
/// card's everywhere else. A card corner in a corner of the region takes the region's shape, so
/// the backdrop shows behind neither.
struct FloatCorners: Equatable {
    let window: CACornerMask
    let card: CACornerMask
    /// The nearest exposed side limits the shadow. A cover has none.
    let room: CGFloat
    private let left, right, low, high: CGFloat

    /// Frames in one coordinate space. `clip` is the rounded shape, nil when there is none.
    init(region: CGRect, card: CGRect, clip: CGRect?) {
        window = clip.map { Self.shared(region, $0) } ?? []
        self.card = CACornerMask.all.subtracting(Self.shared(card, region))
        left = card.minX - region.minX
        right = region.maxX - card.maxX
        low = card.minY - region.minY
        high = region.maxY - card.maxY
        room = [left, right, low, high].filter { $0 >= 1 }.min() ?? 0
    }

    /// Clip just the stroke on flush sides. Masking the card would cut into the page.
    @MainActor func placeLine(_ line: CALayer, on body: CALayer, scale: CGFloat) {
        let pixel = 1 / max(1, scale)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if line.superlayer !== body {
            line.zPosition = 1
            body.addSublayer(line)
        }
        line.contentsScale = max(1, scale)
        line.frame = body.bounds
        line.cornerRadius = body.cornerRadius
        line.cornerCurve = body.cornerCurve
        line.maskedCorners = body.maskedCorners
        line.borderWidth = room > 0 ? pixel : 0
        let x = left < 1 ? pixel : 0
        let y = low < 1 ? pixel : 0
        let mask = line.mask ?? CALayer()
        mask.contentsScale = line.contentsScale
        mask.backgroundColor = CGColor(gray: 0, alpha: 1)
        mask.frame = CGRect(x: x, y: y,
                            width: max(0, line.bounds.width - x - (right < 1 ? pixel : 0)),
                            height: max(0, line.bounds.height - y - (high < 1 ? pixel : 0)))
        line.mask = mask
        CATransaction.commit()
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
