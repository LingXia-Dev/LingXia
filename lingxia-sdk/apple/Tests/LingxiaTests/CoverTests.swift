#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

@MainActor
final class CoverTests: XCTestCase {
    private let frame = NSRect(x: 120, y: 140, width: 640, height: 420)

    private func makeHost() -> LxAppWindow {
        let host = LxAppWindow(
            contentRect: frame, styleMask: [.titled, .closable, .resizable, .fullSizeContentView],
            backing: .buffered, defer: false)
        host.isReleasedWhenClosed = false
        host.contentView?.addSubview(NSButton(title: "Behind", target: nil, action: nil))
        return host
    }

    private func makePopup(cover: Bool) -> PopupWindow {
        let popup = PopupWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
        popup.isReleasedWhenClosed = false
        popup.isCover = cover
        return popup
    }

    private func isReached(_ window: NSWindow) -> Bool {
        XCTAssertEqual(window.canBecomeKey, window.canBecomeMain)
        XCTAssertEqual(window.canBecomeKey, window.accessibilityChildren()?.isEmpty == false)
        return window.canBecomeKey
    }

    func testOnlyTheCoverAndWhatOpensAfterItAreReached() {
        let host = makeHost()
        let before = makePopup(cover: false), cover = makePopup(cover: true), after = makePopup(cover: false)
        for popup in [before, cover, after] {
            popup.contentView?.addSubview(NSButton(title: "On it", target: nil, action: nil))
        }
        host.addChildWindow(before, ordered: .above)
        XCTAssertTrue(isReached(host))
        XCTAssertTrue(isReached(before))

        host.addChildWindow(cover, ordered: .above)
        host.addChildWindow(after, ordered: .above)
        XCTAssertEqual([host, before, cover, after].map(isReached), [false, false, true, true])

        host.removeChildWindow(cover)
        XCTAssertEqual([host, before, after].map(isReached), [true, true, true])
    }

    /// The test runs as a program that is not in front.
    func testAFloatThatOpensBehindAnotherProgramLeavesTheOrderOfTheWindows() throws {
        try XCTSkipIf(NSApplication.shared.isActive)
        let host = makeHost(), other = makeHost()
        let sheet = makePopup(cover: false), cover = makePopup(cover: true)
        defer { for window in [cover, sheet, other, host] { window.orderOut(nil) } }
        other.orderBack(nil)
        host.orderBack(nil)
        for float in [sheet, cover] { LxAppSurface.orderSurface(float, parent: host) }
        let ours = [cover, sheet, other, host]
        let order = NSWindow.windowNumbers(options: [])!.compactMap { number in
            ours.firstIndex { $0.windowNumber == number.intValue }
        }
        XCTAssertEqual(order, [2, 0, 1, 3], "the other window, then the host under its floats")
    }

    func testTheGreenButtonOfACoverPressesTheHostsOwn() throws {
        final class Presses: NSObject {
            var count = 0
            @objc func press() { count += 1 }
        }
        let host = makeHost(), cover = makePopup(cover: true), presses = Presses()
        let own = try XCTUnwrap(host.standardWindowButton(.zoomButton))
        own.target = presses
        own.action = #selector(Presses.press)
        host.addChildWindow(cover, ordered: .above)
        cover.span(host, stripUnder: nil)
        try XCTUnwrap(cover.standardWindowButton(.zoomButton)).performClick(nil)
        XCTAssertEqual(presses.count, 1)
    }

    func testAHostUnderACoverStillShowsItsContent() {
        let host = makeHost(), cover = makePopup(cover: true)
        XCTAssertTrue(macOSLxApp.showsContent(host))
        host.addChildWindow(cover, ordered: .above)
        XCTAssertTrue(macOSLxApp.showsContent(host))
        XCTAssertFalse(macOSLxApp.showsContent(cover))
    }

    func testTheKeyboardGoesToTheFrontWindowThatComesBack() {
        let covered = makeHost(), other = makeHost()
        let cover = makePopup(cover: true)
        covered.addChildWindow(cover, ordered: .above)
        func taker(active: Bool = true, key: NSWindow? = nil, back: LxAppWindow? = nil, front: LxAppWindow...) -> NSWindow? {
            LxAppWindow.keyboardTaker(active: active, key: key, back: back, ordered: front)
        }
        XCTAssertNil(taker(front: covered, other), "both are away")

        for window in [covered, other, cover] { window.alphaValue = 0 }
        for host in [covered, other] { host.orderBack(nil) }
        defer { for host in [covered, other] { host.orderOut(nil) } }
        XCTAssertIdentical(taker(front: covered, other), cover)
        XCTAssertIdentical(taker(front: other, covered), other)
        XCTAssertNil(taker(active: false, front: covered, other), "the user is in another app")
        XCTAssertNil(taker(key: other, front: covered, other), "AppKit has chosen")
        XCTAssertIdentical(taker(key: other, back: covered, front: other, covered), cover)
        XCTAssertNil(taker(key: cover, back: covered, front: covered, other))
    }

    private func makeCard() -> UpdateCardPanel {
        let card = UpdateCardPanel(contentRect: frame, styleMask: [.titled], backing: .buffered, defer: false)
        card.isReleasedWhenClosed = false
        card.contentView?.addSubview(NSButton(title: "Restart", target: nil, action: nil))
        return card
    }

    func testAnUpdateCardUnderACoverIsNotReached() {
        let host = makeHost()
        let card = makeCard(), cover = makePopup(cover: true)
        host.addChildWindow(card, ordered: .above)
        XCTAssertTrue(card.canBecomeKey)

        host.addChildWindow(cover, ordered: .above)
        XCTAssertFalse(card.canBecomeKey)
        XCTAssertEqual(card.accessibilityChildren()?.isEmpty, true)

        host.removeChildWindow(cover)
        XCTAssertTrue(card.canBecomeKey)
        XCTAssertEqual(card.accessibilityChildren()?.isEmpty, false)
    }

    func testAWindowWaitingForItsCoverIsSeenOnlyWithIt() {
        let host = makeHost()
        let cover = makePopup(cover: true)
        host.keepOutOfSight()
        XCTAssertEqual(host.alphaValue, 0)
        XCTAssertFalse(host.canBecomeKey)
        XCTAssertTrue(host.ignoresMouseEvents, "a press goes to what the user sees")

        host.addChildWindow(cover, ordered: .above)
        XCTAssertEqual(cover.alphaValue, 0, "a cover still loading is not shown")

        host.comeIntoSight(coverDrawn: true)
        XCTAssertEqual([host.alphaValue, cover.alphaValue], [1, 1])
        XCTAssertEqual([host.ignoresMouseEvents, cover.ignoresMouseEvents], [false, false])
        XCTAssertFalse(host.canBecomeKey)
        XCTAssertTrue(cover.canBecomeKey)
    }

    func testAnUpdateCardWaitsWithTheWindow() {
        let host = makeHost()
        let card = makeCard()
        host.keepOutOfSight()
        host.addChildWindow(card, ordered: .above)
        XCTAssertEqual(card.alphaValue, 0)
        XCTAssertFalse(card.canBecomeKey, "Return would press a button nobody sees")

        host.comeIntoSight(coverDrawn: true)
        XCTAssertEqual(card.alphaValue, 1)
        XCTAssertTrue(card.canBecomeKey)
    }

    private func escape(repeated: Bool = false) throws -> NSEvent {
        try XCTUnwrap(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil,
            characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: repeated, keyCode: 53))
    }

    func testEscapeClosesTheFloatInFrontThatAPressBesideItCloses() throws {
        let host = makeHost()
        let cover = makePopup(cover: true), drawer = makePopup(cover: true)
        var closed = 0
        drawer.dismiss = {
            closed += 1
            host.removeChildWindow(drawer)
        }
        host.addChildWindow(cover, ordered: .above)
        host.addChildWindow(drawer, ordered: .above)

        drawer.keyDown(with: try escape(repeated: true))
        XCTAssertEqual(closed, 0, "a key held down is one press")
        drawer.keyDown(with: try escape())
        XCTAssertEqual(closed, 1)

        cover.keyDown(with: try escape())
        XCTAssertEqual(host.childWindows, [cover], "only its page ends a cover")
    }

    func testEscapeClosesNativeCodesDocumentAndNotTheCoverUnderIt() throws {
        let host = makeHost()
        let cover = makePopup(cover: true), document = makePopup(cover: true)
        var closed = 0
        document.closeDocument = {
            closed += 1
            host.removeChildWindow(document)
        }
        host.addChildWindow(cover, ordered: .above)
        host.addChildWindow(document, ordered: .above)

        document.keyDown(with: try escape(repeated: true))
        XCTAssertEqual(closed, 0, "a key held down is one press")
        document.keyDown(with: try escape())
        XCTAssertEqual(closed, 1)
        cover.keyDown(with: try escape())
        XCTAssertEqual(host.childWindows, [cover])
    }

    func testEscapeInTheHostClosesAFloatThatLeavesTheHostInReach() throws {
        let host = makeHost()
        let float = makePopup(cover: false)
        var closed = 0
        float.dismiss = { closed += 1 }
        for window in [host, float] { window.alphaValue = 0 }
        host.orderBack(nil)
        defer { host.orderOut(nil) }
        host.addChildWindow(float, ordered: .above)
        host.keyDown(with: try escape())
        XCTAssertEqual(closed, 1)
    }

    func testAWindowIsPutAwayOnceItWasUpAndIsNoLonger() {
        let host = makeHost()
        host.alphaValue = 0
        XCTAssertFalse(host.isPutAway, "a float of the launch comes up with the window")
        host.orderBack(nil)
        XCTAssertFalse(host.isPutAway)
        host.orderOut(nil)
        XCTAssertTrue(host.isPutAway, "a float opened now would stand alone on the screen")
        host.orderBack(nil)
        defer { host.orderOut(nil) }
        XCTAssertFalse(host.isPutAway)
    }

    /// WebKit hands an Escape its page did not use to the views around it, the app's own page among them.
    func testEscapeAWebPageInsideAPageHasNoUseForClosesTheFloat() throws {
        final class WebPage: NSView { override var acceptsFirstResponder: Bool { true } }
        let float = makePopup(cover: true), page = GpuPageView(token: -1), web = WebPage()
        var closed = 0
        float.dismiss = { closed += 1 }
        float.contentView?.addSubview(page)
        page.addSubview(web)
        XCTAssertTrue(float.makeFirstResponder(web))

        web.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        XCTAssertEqual(closed, 1)
    }

    func testFirstWindowWaitsForContentOnceEvenWhenOrderedBehind() {
        let host = makeHost()
        defer { host.orderOut(nil) }
        host.waitForLaunch(home: true, cover: false)
        host.orderBack(nil)
        XCTAssertTrue(host.isVisible)
        XCTAssertEqual(host.alphaValue, 0)
        XCTAssertFalse(host.canBecomeKey)
        host.comeIntoSight(coverDrawn: true)
        XCTAssertEqual(host.alphaValue, 1)
        XCTAssertFalse(host.ignoresMouseEvents)
        host.waitForLaunch(home: true, cover: true)
        XCTAssertEqual(host.alphaValue, 1)
    }

    func testNoHomeAndAFirstFrameBeforeShowNeedNoWait() {
        let native = makeHost(), ready = makeHost()
        native.waitForLaunch(home: false, cover: false)
        ready.comeIntoSight(coverDrawn: true)
        ready.waitForLaunch(home: true, cover: false)
        XCTAssertEqual([native.alphaValue, ready.alphaValue], [1, 1])
    }

    func testANewWindowAfterHomeDrewDoesNotWaitForAnotherSignal() {
        let seen = LingXiaSplashOverlay.homeReadySeen
        defer { LingXiaSplashOverlay.homeReadySeen = seen }
        LingXiaSplashOverlay.notifyHomeReady()
        let host = makeHost()
        host.waitForLaunch(home: true, cover: true)
        XCTAssertEqual(host.alphaValue, 1)
        XCTAssertFalse(host.ignoresMouseEvents)
    }

    func testFirstWindowWithoutAFrameComesUpAtTheDeadline() async throws {
        let host = makeHost()
        host.waitForLaunch(home: true, cover: false, timeout: 0)
        XCTAssertEqual(host.alphaValue, 0)
        try await Task.sleep(nanoseconds: 50_000_000)
        XCTAssertEqual(host.alphaValue, 1)
        XCTAssertFalse(host.ignoresMouseEvents)
        XCTAssertTrue(host.canBecomeKey)
    }

    func testAnOpeningWindowDoesNotWaitForADrawer() {
        let host = makeHost()
        let drawer = makePopup(cover: true)
        drawer.dismiss = {}
        host.keepOutOfSight()
        host.addChildWindow(drawer, ordered: .above)

        host.comeIntoSight(coverDrawn: false)
        XCTAssertEqual([host.alphaValue, drawer.alphaValue], [1, 1])
        XCTAssertTrue(drawer.canBecomeKey)
    }

    func testACoverThatNeverDrawsLeavesTheWindowToTheUser() {
        let host = makeHost()
        let cover = makePopup(cover: true)
        host.keepOutOfSight()
        host.addChildWindow(cover, ordered: .above)

        host.comeIntoSight(coverDrawn: false)
        XCTAssertEqual([host.alphaValue, cover.alphaValue], [1, 0])
        XCTAssertTrue(host.canBecomeKey)
        XCTAssertFalse(host.ignoresMouseEvents)
        XCTAssertFalse(cover.canBecomeKey)
        XCTAssertTrue(cover.ignoresMouseEvents, "clicks go through to the window")

        host.comeIntoSight(coverDrawn: true)
        XCTAssertEqual(cover.alphaValue, 1)
        XCTAssertFalse(cover.ignoresMouseEvents)
        XCTAssertFalse(host.canBecomeKey)
        XCTAssertTrue(cover.canBecomeKey)
    }
}
#endif
