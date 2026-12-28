#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

@MainActor
final class OpenPanelTests: XCTestCase {
    func testTheMainQueueIsServedWhileAPanelBegunFromItIsOpen() {
        let closed = expectation(description: "the panel closed")
        var served = false
        _ = NSApplication.shared
        DispatchQueue.main.async {
            outsideMainQueue {
                DispatchQueue.main.async { served = true }
                // A modal panel spins the run loop in this mode.
                let end = Date().addingTimeInterval(2)
                while !served, Date() < end {
                    RunLoop.main.run(mode: .modalPanel, before: Date().addingTimeInterval(0.05))
                }
                closed.fulfill()
            }
        }
        wait(for: [closed], timeout: 5)
        XCTAssertTrue(served)
    }
}
#endif
