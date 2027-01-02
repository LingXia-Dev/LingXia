import XCTest
@testable import lingxia

final class LaunchFaceTests: XCTestCase {
    /// The same cases as the CLI's `a_window_chooses_its_face`.
    func testAWindowChoosesItsFace() {
        let image = (width: 1024, height: 2048)
        let squarish = (width: 1200, height: 1600)
        let cases: [(Int, Int, CGFloat, (width: Int, height: Int)?, Bool, LaunchFace)] = [
            (1000, 600, 1, image, true, .landscape),
            (1000, 600, 1, image, false, .icon),
            (600, 1000, 1, image, true, .image),
            (600, 1000, 1, image, false, .image),
            (700, 700, 1, image, true, .icon),
            (1179, 2556, 3, image, true, .image),
            (2556, 1179, 3, image, false, .icon),
            (701, 700, 1, image, true, .landscape),
            // An upright window under 600 points shows any image.
            (1179, 2556, 3, squarish, true, .image),
            (320, 1024, 1, image, true, .image),
            (1799, 2400, 3, image, false, .image),
            (1800, 2400, 3, image, false, .icon),
            (599, 599, 1, image, true, .image),
            // Exactly 70 %, then just under it, at either side.
            (1000, 1400, 1, image, true, .image),
            (2000, 2800, 3, image, true, .image),
            (1001, 1400, 1, image, true, .icon),
            (700, 2000, 1, image, true, .image),
            (699, 2000, 1, image, true, .icon),
            (1179, 2556, 3, nil, true, .icon),
            (2556, 1179, 3, nil, true, .landscape),
            (1179, 2556, 3, nil, false, .icon),
        ]
        for (width, height, scale, image, landscape, face) in cases {
            XCTAssertEqual(
                LaunchFace.choose(
                    width: width, height: height, scale: scale, image: image,
                    hasLandscape: landscape
                ),
                face,
                "\(width)x\(height)@\(scale) \(String(describing: image)) \(landscape)"
            )
        }
    }
}
