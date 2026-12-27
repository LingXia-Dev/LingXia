#if os(iOS)
import XCTest
@testable import lingxia

@MainActor
final class IOSInitialHomeTests: XCTestCase {
    func testForegroundRetryGoesToTheControllerThatAskedForHome() {
        let previous = LxAppCore.homeLxAppId
        defer { LxAppCore.homeLxAppId = previous }
        let home = "com.example.home"
        LxAppCore.homeLxAppId = home
        let controller = LxAppController()
        XCTAssertTrue(LxAppActiveHost.requestHome(using: controller, waitForOpen: true))
        LxAppActiveHost.initialHomeFailed()
        XCTAssertTrue(LxAppActiveHost.controllerForOpen(appId: home, presentation: 0) === controller)

        // The controller itself can refuse the retry after it was handed the session.
        LxAppActiveHost.initialHomeFailed()
        XCTAssertTrue(LxAppActiveHost.controllerForOpen(appId: home, presentation: 0) === controller)
        XCTAssertNil(LxAppActiveHost.controllerForOpen(appId: home, presentation: 0))
    }
}
#endif
