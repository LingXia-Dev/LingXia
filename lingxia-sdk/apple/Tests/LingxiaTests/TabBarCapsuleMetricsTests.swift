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

    func testASimulatedPhonesCapsuleSitsWhereThePhonesDoes() {
        let screen = PhoneTabCapsule.Screen(width: 393, bottomGap: TabBarMetrics.capsuleBottomGap(safeBottom: 34))
        let bar = PhoneTabCapsule(screen: screen, items: 4, overflowStart: -1)
        XCTAssertEqual(bar.frame(in: CGSize(width: 393, height: 852)), CGRect(x: 16.5, y: 767, width: 360, height: 64))
        XCTAssertEqual(bar.frame(ofSlot: 1), CGRect(x: 92, y: 4, width: 88, height: 56))
        let mirrored = PhoneTabCapsule(screen: screen, items: 4, overflowStart: -1, rightToLeft: true)
        XCTAssertEqual(mirrored.frame(ofSlot: 0), bar.frame(ofSlot: 3))
    }

    func testAPressPastACapsulesRoundEndsIsThePages() {
        let bar = PhoneTabCapsule(screen: .init(width: 393, bottomGap: 21), items: 4, overflowStart: -1)
        XCTAssertTrue(bar.contains(CGPoint(x: 180, y: 1)))
        XCTAssertTrue(bar.contains(CGPoint(x: 1, y: 32)))
        for corner in [CGPoint(x: 2, y: 2), CGPoint(x: 358, y: 2), CGPoint(x: 2, y: 62), CGPoint(x: 358, y: 62)] {
            XCTAssertFalse(bar.contains(corner))
        }
        XCTAssertFalse(bar.contains(CGPoint(x: 180, y: 65)))
    }

    func testAListKeepsWithinTheRoomAboveItsBar() {
        // Three rows over an upright phone; six over a small one held sideways.
        XCTAssertEqual(PopoverMetrics.height(rows: 3, room: 767), 152)
        XCTAssertEqual(PopoverMetrics.contentHeight(rows: 6), 296)
        XCTAssertEqual(PopoverMetrics.height(rows: 6, room: 295), 279)
    }

    func testASimulatedPhonesFoldedItemsShareTheLastCell() {
        let bar = PhoneTabCapsule(screen: .init(width: 360, bottomGap: 16), items: 7, overflowStart: 4)
        XCTAssertEqual(bar.slots, 5)
        XCTAssertEqual((0..<7).map(bar.slot(ofItem:)), [0, 1, 2, 3, 4, 4, 4])
        // A narrower screen than the runtime folds for.
        let narrow = PhoneTabCapsule(screen: .init(width: 296, bottomGap: 16), items: 5, overflowStart: -1)
        XCTAssertEqual([narrow.fold, narrow.slots], [3, 4])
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
