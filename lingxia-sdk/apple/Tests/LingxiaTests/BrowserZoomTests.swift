#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

final class BrowserZoomTests: XCTestCase {
    func testTheKeysOfEveryKeyboard() {
        XCTAssertEqual(BrowserZoom(key: "=", flags: .command), .larger)
        XCTAssertEqual(BrowserZoom(key: "+", flags: [.command, .shift]), .larger)
        XCTAssertEqual(BrowserZoom(key: "+", flags: [.command, .numericPad]), .larger)
        XCTAssertEqual(BrowserZoom(key: "-", flags: .command), .smaller)
        XCTAssertEqual(BrowserZoom(key: "0", flags: [.command, .shift]), .actual)
    }

    func testOtherKeysStayThePagesAndTheApps() {
        XCTAssertNil(BrowserZoom(key: "+", flags: .shift))
        XCTAssertNil(BrowserZoom(key: "0", flags: [.command, .option]))
        XCTAssertNil(BrowserZoom(key: "-", flags: [.command, .control]))
        XCTAssertNil(BrowserZoom(key: "=", flags: [.command, .shift]))
        XCTAssertNil(BrowserZoom(key: "1", flags: .command))
    }

    func testStepsLeadThereAndBackAndEnd() {
        XCTAssertEqual(BrowserZoom.larger.from(1), 1.15)
        XCTAssertEqual(BrowserZoom.smaller.from(1.15), 1)
        XCTAssertEqual(BrowserZoom.larger.from(1.1), 1.15)
        XCTAssertEqual(BrowserZoom.larger.from(3), 3)
        XCTAssertEqual(BrowserZoom.smaller.from(0.5), 0.5)
        XCTAssertEqual(BrowserZoom.actual.from(2.5), 1)
    }
}
#endif
