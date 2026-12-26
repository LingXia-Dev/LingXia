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

    func testAWindowComesForwardForThePersonAndForNoFloatOfTheAppsOwn() {
        var act = ActOutside()
        for float in [false, true] {
            func opens(putAway: Bool, active: Bool = false, driven: Bool = false) -> Bool {
                act.bringsForward(putAway: putAway, appActive: active, driven: driven, float: float, now: 100)
            }
            XCTAssertFalse(opens(putAway: true))
            XCTAssertEqual(opens(putAway: false), !float, "up, behind another program")
            XCTAssertFalse(opens(putAway: false, driven: true))
            XCTAssertTrue(opens(putAway: true, active: true, driven: true))
            for putAway in [true, false] {
                act.mark(now: 99)
                XCTAssertTrue(opens(putAway: putAway, driven: true))
                XCTAssertFalse(opens(putAway: putAway, driven: true))
            }
        }
    }

    func testAFloatDoesNotTakeAnLxappsTurnToComeForward() {
        var act = ActOutside()
        act.mounts("a", appActive: true)
        act.mounts("b", appActive: false)
        XCTAssertFalse(act.bringsForward(putAway: false, appActive: false, driven: false, float: true, now: 100))
        XCTAssertTrue(
            act.bringsForward(putAway: false, appActive: false, driven: false, opened: "b", shown: true, now: 100))
    }

    /// The window is up: the open needs no press to come in front, and must not leave it behind.
    func testAnOpenWithTheWindowUpUsesThePressToo() {
        var act = ActOutside()
        act.mark(now: 99)
        XCTAssertTrue(act.bringsForward(putAway: false, appActive: true, driven: false, now: 100))
        XCTAssertFalse(act.take(now: 101))
    }

    func testAnLxappThatOpensItselfAgainStaysBehindAnotherProgram() {
        var act = ActOutside()
        act.mounts("a", appActive: true)
        func opensAgain(active: Bool = false) -> Bool {
            act.bringsForward(putAway: false, appActive: active, driven: false, opened: "a", shown: true, now: 100)
        }
        XCTAssertFalse(opensAgain())
        act.mark(now: 99)
        XCTAssertTrue(opensAgain(), "the tray was pressed")
        XCTAssertFalse(opensAgain())
        XCTAssertTrue(opensAgain(active: true))
    }

    /// Its page is there before the open asks to come in front.
    func testAnLxappNewToTheWindowComesForwardOnce() {
        var act = ActOutside()
        func opens(_ appId: String, shown: Bool = true) -> Bool {
            act.bringsForward(putAway: false, appActive: false, driven: false, opened: appId, shown: shown, now: 100)
        }
        act.mounts("a", appActive: true)
        act.mounts("b", appActive: false)
        XCTAssertTrue(opens("b"))
        act.mounts("b", appActive: false)
        XCTAssertFalse(opens("b"), "a restart brings back what was there")
        act.mounts("a", appActive: false)
        act.seen()
        XCTAssertFalse(opens("a"), "the user was back since")
        // One that is in the window already is mounted after it asked.
        XCTAssertTrue(opens("b", shown: false))
        act.mounts("b", appActive: false)
        XCTAssertFalse(opens("b"))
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
