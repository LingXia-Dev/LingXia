#if os(macOS)
import XCTest
@testable import lingxia

final class ActOutsideTests: XCTestCase {
    func testOneOpenAnswersAPressAndNoneAfterThat() {
        var act = ActOutside()
        XCTAssertFalse(act.take(now: 100))
        act.mark(now: 100)
        XCTAssertTrue(act.take(now: 103))
        XCTAssertFalse(act.take(now: 104))
    }

    func testAnOpenLongAfterThePressIsTheAppsOwn() {
        var act = ActOutside()
        act.mark(now: 100)
        XCTAssertFalse(act.take(now: 111))
    }

    func testAWindowInTheDockComesBackForThePersonAndNotForTheAppsOwnOpen() {
        var act = ActOutside()
        func opens(putAway: Bool, active: Bool = false, driven: Bool = false) -> Bool {
            act.bringsForward(putAway: putAway, appActive: active, driven: driven, now: 100)
        }
        XCTAssertFalse(opens(putAway: true))
        XCTAssertTrue(opens(putAway: false))
        XCTAssertFalse(opens(putAway: false, driven: true))
        XCTAssertTrue(opens(putAway: true, active: true, driven: true))
        act.mark(now: 99)
        XCTAssertTrue(opens(putAway: true, driven: true))
        XCTAssertFalse(opens(putAway: true))
    }

    /// The window is up: the open needs no press to come in front, and must not leave it behind.
    func testAnOpenWithTheWindowUpUsesThePressToo() {
        var act = ActOutside()
        act.mark(now: 99)
        XCTAssertTrue(act.bringsForward(putAway: false, appActive: true, driven: false, now: 100))
        XCTAssertFalse(act.take(now: 101))
    }

    @MainActor
    func testALinkTheAppTakesIsAnActOfTheUser() {
        LxAppShell.actOutside = ActOutside()
        let link = URL(string: "https://example.com/orders/7")!
        LxApp.deliverAppLink(link) { _ in 0 }
        XCTAssertFalse(LxAppShell.actOutside.take())
        var delivered = ""
        LxApp.deliverAppLink(link) {
            delivered = $0
            return 1
        }
        XCTAssertEqual(delivered, link.absoluteString)
        XCTAssertTrue(LxAppShell.actOutside.take())
    }
}
#endif
