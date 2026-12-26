#if os(macOS)
import XCTest
@testable import lingxia

@MainActor
final class SidebarGroupTests: XCTestCase {
    func testOnlyOneFillSaysWhereTheUserIs() {
        let step = SidebarGroupView.headerStep
        XCTAssertNil(step(true, true, false), "the open group's row says it")
        XCTAssertEqual(step(true, false, false), .selected, "folded, or on a page without a row")
        XCTAssertEqual(step(true, false, true), .selected)
        XCTAssertEqual(step(true, true, true), .hovered)
        XCTAssertEqual(step(false, false, true), .hovered)
        XCTAssertNil(step(false, false, false))
    }
}
#endif
