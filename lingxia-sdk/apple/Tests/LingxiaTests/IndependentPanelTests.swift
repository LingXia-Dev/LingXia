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

    func testClickDuringLaunchSurvivesARedirectUntilShownOrDismissed() {
        var intent = PanelIntent()
        XCTAssertTrue(intent.beginOpen())
        XCTAssertFalse(intent.requested)
        intent.request()
        XCTAssertFalse(intent.beginOpen())
        intent.opened()
        let original = IndependentPanelPage(sessionId: 1, instanceId: "tray")
        XCTAssertFalse(original.isCurrent(sessionId: 1, top: "detail"))
        XCTAssertTrue(intent.requested)
        intent.shown()
        XCTAssertFalse(intent.requested)
        intent.request()
        intent.hide()
        XCTAssertFalse(intent.requested)
    }

    @MainActor
    func testCurrentFrameNeedsNoEventOnReturn() async throws {
        var checks = 0
        let ready = try await PanelReadiness().untilReady(limitNs: 0) { _ in
            checks += 1
            return true
        }
        XCTAssertTrue(ready)
        XCTAssertEqual(checks, 1)
    }

    @MainActor
    func testHeldFrameWakesAndRechecksAfterResizeOrThemeChange() async throws {
        var checks = 0
        let ready = try await PanelReadiness().untilReady { wake in
            checks += 1
            if checks == 3 { return true }
            // Even an event before the suspension must reach the waiter.
            wake()
            return false
        }
        XCTAssertTrue(ready)
        XCTAssertEqual(checks, 3)
    }

    @MainActor
    func testNoFrameReleasesOnTheLimit() async throws {
        let ready = try await PanelReadiness().untilReady(limitNs: 0) { _ in false }
        XCTAssertFalse(ready)
    }

    @MainActor
    func testHideInvalidatesAnOutstandingFrame() async throws {
        let wait = PanelReadiness()
        do {
            _ = try await wait.untilReady { wake in
                wait.cancel()
                wake()
                return false
            }
            XCTFail("A hidden panel must not order in")
        } catch is CancellationError {}
    }
}
#endif
