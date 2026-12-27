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

    /// The window is up: the open needs no press to come in front, and must not leave it behind.
    func testAnOpenWithTheWindowUpUsesThePressToo() {
        var act = ActOutside()
        act.mark(now: 99)
        XCTAssertTrue(act.bringsForward(putAway: false, appActive: true, driven: false, now: 100))
        XCTAssertFalse(act.take(now: 101))
    }

    func testAMainThatIsNothingNewStaysBehindAnotherProgram() {
        var act = ActOutside()
        func opens(nothingNew: Bool, active: Bool = false) -> Bool {
            act.bringsForward(
                putAway: false, appActive: active, driven: false, nothingNew: nothingNew, now: 100)
        }
        XCTAssertTrue(opens(nothingNew: false))
        XCTAssertFalse(opens(nothingNew: true))
        act.mark(now: 99)
        XCTAssertTrue(opens(nothingNew: true), "the tray was pressed")
        XCTAssertFalse(opens(nothingNew: true))
        XCTAssertTrue(opens(nothingNew: true, active: true))
    }

    @MainActor
    func testALinkCanShowARefusalWithoutOpeningAPage() {
        LxAppShell.actOutside = ActOutside()
        let link = URL(string: "https://example.com/orders/7")!
        LxApp.deliverAppLink(link, deliver: { _ in 0 }) { XCTFail("unconfigured host") }
        XCTAssertFalse(LxAppShell.actOutside.take())
        var delivered = ""
        var raised = false
        LxApp.deliverAppLink(link, deliver: {
            delivered = $0
            return 1
        }) {
            raised = LxAppShell.actOutside.bringsForward(putAway: true, appActive: false, driven: true)
        }
        XCTAssertEqual(delivered, link.absoluteString)
        XCTAssertTrue(raised)
        XCTAssertFalse(LxAppShell.actOutside.take())
    }

    @MainActor
    func testActivationWithoutAnOpenDoesNotAuthorizeALaterFloat() {
        LxAppShell.answerNow {}
        XCTAssertFalse(LxAppShell.actOutside.bringsForward(
            putAway: true, appActive: false, driven: false, float: true))
    }
}
#endif
