#if os(macOS)
import XCTest
@testable import lingxia

final class FloatCornersTests: XCTestCase {
    private let region = CGRect(x: 100, y: 50, width: 800, height: 600)
    private let bottom: CACornerMask = [.layerMinXMinYCorner, .layerMaxXMinYCorner]
    private let top: CACornerMask = [.layerMinXMaxYCorner, .layerMaxXMaxYCorner]
    private let left: CACornerMask = [.layerMinXMinYCorner, .layerMinXMaxYCorner]

    func testACoverTakesTheRegionsCorners() {
        let corners = FloatCorners(region: region, card: region, clip: region)
        XCTAssertEqual(corners.window, top.union(bottom))
        XCTAssertEqual(corners.card, [])
    }

    func testASheetRoundsOnlyItsTop() {
        let sheet = CGRect(x: 100, y: 50, width: 800, height: 300)
        XCTAssertEqual(FloatCorners(region: region, card: sheet, clip: region).card, top)
    }

    func testADrawerRoundsOnlyItsInnerEdge() {
        let drawer = CGRect(x: 580, y: 50, width: 320, height: 600)
        XCTAssertEqual(FloatCorners(region: region, card: drawer, clip: region).card, left)
    }

    func testADialogRoundsAllItsCorners() {
        let dialog = CGRect(x: 320, y: 230, width: 360, height: 240)
        XCTAssertEqual(FloatCorners(region: region, card: dialog, clip: region).card, top.union(bottom))
    }

    func testARegionUnderAPanelsTabStripMeetsOnlyThePanelsBottom() {
        let panel = CGRect(x: 100, y: 50, width: 800, height: 636)
        XCTAssertEqual(FloatCorners(region: region, card: region, clip: panel).window, bottom)
    }

    func testARegionCutByTheScreenEdgeStaysSquareThere() {
        let card = CGRect(x: 100, y: 50, width: 900, height: 600)
        XCTAssertEqual(FloatCorners(region: region, card: region, clip: card).window, left)
    }

    func testASquareHostRoundsNoWindowCorner() {
        XCTAssertEqual(FloatCorners(region: region, card: region, clip: nil).window, [])
    }

    func testAFractionOfAPointApartStillMeets() {
        let clip = region.offsetBy(dx: 0.5, dy: -0.5)
        XCTAssertEqual(FloatCorners(region: region, card: region, clip: clip).window, top.union(bottom))
        XCTAssertEqual(FloatCorners(region: region, card: region, clip: region.offsetBy(dx: 0, dy: 6)).window, [])
    }
}
#endif
