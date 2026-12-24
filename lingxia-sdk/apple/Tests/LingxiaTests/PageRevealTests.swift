#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

@MainActor
final class PageRevealTests: XCTestCase {
    /// What waits for the page's picture runs at most once, off the caller's stack.
    private func reveals(orBlank: Bool, _ tell: (GpuPageView) -> Void) -> Int {
        let page = GpuPageView(token: -1)
        var count = 0
        page.reveal(orBlank: orBlank) { count += 1 }
        tell(page)
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        return count
    }

    func testAWaitingPanelKeepsItsSpinnerUntilThePageHasAPicture() {
        XCTAssertEqual(reveals(orBlank: false) { $0.revealed(blank: true) }, 0)
        XCTAssertEqual(reveals(orBlank: false) { $0.revealed(blank: true); $0.revealed(blank: false) }, 1)
    }

    func testAPageThatFailsShowsItsMessageInsteadOfTheSpinner() {
        XCTAssertEqual(reveals(orBlank: false) {
            $0.revealed(blank: true)
            $0.showRecovery(message: 1, action: 1, covers: true, back: false)
        }, 1)
    }

    func testAPageThatReplacesAnotherStillTakesOverAfterTheLimit() {
        XCTAssertEqual(reveals(orBlank: true) { $0.revealed(blank: true) }, 1)
    }
}
#endif
