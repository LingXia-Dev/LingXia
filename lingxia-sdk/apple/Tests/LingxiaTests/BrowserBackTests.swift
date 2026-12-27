import XCTest
@testable import lingxia

final class BrowserBackTests: XCTestCase {
    private func back(
        menuOpen: Bool = false, aside: Bool = false, startPageShown: Bool = false, canGoBack: Bool = false
    ) -> BrowserBack {
        BrowserBack(menuOpen: menuOpen, aside: aside, startPageShown: startPageShown, canGoBack: canGoBack)
    }

    func testTheHistoryComesBeforeTheBrowserIsLeft() {
        XCTAssertEqual(back(canGoBack: true), .goesBackInPage)
        XCTAssertEqual(back(), .leavesBrowser)
    }

    func testAnOpenMenuGoesFirst() {
        XCTAssertEqual(back(menuOpen: true, canGoBack: true), .closesMenu)
        XCTAssertEqual(back(menuOpen: true, aside: true), .closesMenu)
    }

    func testTheSidePanelAndTheStartPageAreLeftAtOnce() {
        XCTAssertEqual(back(aside: true, canGoBack: true), .leavesBrowser)
        XCTAssertEqual(back(startPageShown: true, canGoBack: true), .leavesBrowser)
    }
}
