#if os(macOS)
import XCTest
@testable import lingxia

final class IndependentPanelTests: XCTestCase {
    func testOnlyTheCurrentInstanceOfTheLiveSessionCanBeRestored() {
        let page = IndependentPanelPage(sessionId: 1, instanceId: "tray")
        XCTAssertTrue(page.isCurrent(sessionId: 1, top: "tray"))
        XCTAssertFalse(page.isCurrent(sessionId: 1, top: "detail"))
        XCTAssertFalse(page.isCurrent(sessionId: 1, top: nil))
        XCTAssertFalse(page.isCurrent(sessionId: 2, top: "tray"))
    }

    func testRestartStaysInThePanelUntilAMainTakesOver() {
        let page = IndependentPanelPage(sessionId: 1, instanceId: "detail")
        XCTAssertTrue(page.receivesOpen(sessionId: 2, hasMain: false))
        XCTAssertFalse(page.receivesOpen(sessionId: 2, hasMain: true))
        XCTAssertFalse(page.receivesOpen(sessionId: 1, hasMain: false))
    }
}
#endif
