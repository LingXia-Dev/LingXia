import XCTest
@testable import lingxia

final class FloatPlacementTests: XCTestCase {
    private let upright = CGRect(x: 0, y: 0, width: 390, height: 844)
    private let onItsSide = CGRect(x: 0, y: 0, width: 844, height: 390)

    private func float(
        width: Double = .nan, height: Double = .nan, widthRatio: Double = .nan, heightRatio: Double = .nan,
        position: Int32, pressBeside: Bool = false
    ) -> FloatPlacement {
        FloatPlacement(
            width: width, height: height, widthRatio: widthRatio, heightRatio: heightRatio, position: position,
            closesOnlyByPressBeside: pressBeside)
    }

    func testASheetStaysAtTheLowerEdgeAsWideAsTheWindow() {
        let sheet = float(widthRatio: 1, heightRatio: 0.5, position: 1)
        XCTAssertEqual(sheet.frame(in: onItsSide), CGRect(x: 0, y: 195, width: 844, height: 195))
        XCTAssertEqual(sheet.frame(in: upright), CGRect(x: 0, y: 422, width: 390, height: 422))
    }

    func testADialogStaysInTheMiddleAndIsCutToTheWindow() {
        let dialog = float(width: 480, height: 640, position: 0)
        XCTAssertEqual(dialog.frame(in: onItsSide), CGRect(x: 182, y: 0, width: 480, height: 390))
        XCTAssertEqual(dialog.frame(in: upright), CGRect(x: 0, y: 102, width: 390, height: 640))
    }

    func testADrawerKeepsRoomToPressBesideIt() {
        let drawer = float(width: 420, heightRatio: 1, position: 2, pressBeside: true)
        XCTAssertEqual(drawer.frame(in: onItsSide), CGRect(x: 0, y: 0, width: 420, height: 390))
        XCTAssertEqual(drawer.frame(in: upright), CGRect(x: 0, y: 0, width: 334, height: 844))
        let right = float(width: 420, heightRatio: 1, position: 3, pressBeside: true)
        XCTAssertEqual(right.frame(in: upright), CGRect(x: 56, y: 0, width: 334, height: 844))
    }

    func testADrawerWithACloseButtonMayFillTheWindow() {
        let drawer = float(width: 420, heightRatio: 1, position: 2)
        XCTAssertEqual(drawer.frame(in: upright), upright)
    }

    func testAFloatWithoutASizeTakesItsPartOfTheWindow() {
        let frame = float(position: 4).frame(in: CGRect(x: 0, y: 0, width: 400, height: 800))
        XCTAssertEqual(frame.minY, 0)
        XCTAssertEqual(frame.midX, 200, accuracy: 0.01)
        XCTAssertEqual(frame.width, 360, accuracy: 0.01)
        XCTAssertEqual(frame.height, 440, accuracy: 0.01)
    }
}
