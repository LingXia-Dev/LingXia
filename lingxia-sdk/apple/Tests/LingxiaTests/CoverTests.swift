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
}
#endif
