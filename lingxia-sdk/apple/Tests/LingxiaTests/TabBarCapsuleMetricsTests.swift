import XCTest
@testable import lingxia

final class TabBarCapsuleMetricsTests: XCTestCase {
    private func cells(_ width: CGFloat, _ items: Int, _ overflowStart: Int = -1) -> [CGFloat] {
        let layout = TabBarMetrics.capsuleCells(width: width, items: items, overflowStart: overflowStart)
        return [layout.cell, CGFloat(layout.fold)]
    }

    func testCellsShareTheWidthWithinTheirBounds() {
        // 360 pt wide: three items stop growing at 96 pt, five share the room at 64 pt.
        XCTAssertEqual(cells(360, 3), [96, -1])
        XCTAssertEqual(cells(360, 5), [64, -1])
        XCTAssertEqual(cells(414, 5), [74, -1])
        // The runtime's fold (four items and "more") is kept.
        XCTAssertEqual(cells(360, 7, 4), [64, 4])
    }

    func testCellsBelowTheMinimumFoldIntoMore() {
        // Five cells would drop below 56 pt: four show, "more" included, sharing the room.
        XCTAssertEqual(cells(296, 5), [64, 3])
        XCTAssertEqual(cells(240, 5), [66, 2])
        // Never fewer than two slots.
        XCTAssertEqual(cells(160, 3), [60, 1])
    }

    func testLargeTextReservesRoomForLabelsAndMore() {
        let layout = TabBarMetrics.capsuleCells(width: 360, items: 5, overflowStart: -1, textScale: 1.5)
        XCTAssertEqual(layout.fold, 2)
        XCTAssertEqual(layout.cell, 96)
    }

    func testTopBarCellsTakeTheirNaturalWidthAndFold() {
        let layout = TabBarMetrics.topBarCells(width: 1024, items: 5, overflowStart: -1, natural: 107.2)
        XCTAssertEqual(layout.cell, 108)
        XCTAssertEqual(layout.fold, -1)
        // 640 pt of room holds five cells: four tabs and "more".
        XCTAssertEqual(TabBarMetrics.topBarCells(width: 680, items: 8, overflowStart: -1, natural: 120).fold, 4)
        XCTAssertEqual(TabBarMetrics.topBarCells(width: 1024, items: 2, overflowStart: -1, natural: 20).cell, 72)
        XCTAssertEqual(TabBarMetrics.topBarCells(width: 1024, items: 2, overflowStart: -1, natural: 400).cell, 176)
    }

    func testBottomGapClearsTheHomeIndicator() {
        // No inset: the side margin.
        XCTAssertEqual(TabBarMetrics.capsuleBottomGap(safeBottom: 0), 16)
        // A 34 pt home-indicator inset: the capsule sits 13 pt into it, 8 pt above the indicator.
        XCTAssertEqual(TabBarMetrics.capsuleBottomGap(safeBottom: 34), 21)
        XCTAssertEqual(TabBarMetrics.capsuleBarHeight(safeBottom: 34), 85)
    }

    func testSelectionPillLeavesAndLandsOnItsCells() {
        let slide = TabPillSlide(from: CGRect(x: 300, y: 4, width: 74, height: 56), to: CGRect(x: 4, y: 4, width: 74, height: 56))
        XCTAssertEqual(slide.frame(at: 0), slide.from)
        XCTAssertEqual(slide.frame(at: 0.4).minX, 4, accuracy: 0.5)
        XCTAssertEqual(slide.frame(at: 0.05).minY, 4)
    }

    func testASlideRedirectedMidwayKeepsItsSpeed() {
        let first = TabPillSlide(from: CGRect(x: 0, y: 0, width: 74, height: 56), to: CGRect(x: 222, y: 0, width: 74, height: 56))
        let at = first.frame(at: 0.05), speed = first.speed(at: 0.05), end = CGRect(x: 296, y: 0, width: 74, height: 56)
        let next = TabPillSlide(from: at, to: end, velocity: speed / (end.midX - at.midX))
        XCTAssertGreaterThan(speed, 0)
        XCTAssertEqual(next.frame(at: 0.001).midX - at.midX, speed * 0.001, accuracy: speed * 0.0002)
    }
}
