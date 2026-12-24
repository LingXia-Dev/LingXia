#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

@MainActor
final class PageCardTests: XCTestCase {
    private func card() -> (LxAppPageCard, NSWindow) {
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 400, height: 300),
            styleMask: [.borderless], backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        let card = LxAppPageCard(cornerRadius: 10)
        window.contentView = card
        card.layoutSubtreeIfNeeded()
        return (card, window)
    }

    func testThePageLiesInsideAHairlineOfOnePhysicalPixel() {
        let (card, window) = card()
        let pixel = 1 / window.backingScaleFactor
        XCTAssertEqual(card.layer?.borderWidth, pixel)
        XCTAssertEqual(card.content.frame, card.bounds.insetBy(dx: pixel, dy: pixel))
        XCTAssertEqual(card.content.layer?.cornerRadius, 10 - pixel)
    }

    func testACardThatFillsItsPaneGivesThePageEveryPixel() {
        let (card, window) = card()
        card.fillsPane = true
        card.layoutSubtreeIfNeeded()
        XCTAssertEqual(card.layer?.borderWidth, 0)
        XCTAssertEqual(card.content.frame, card.bounds)
        card.fillsPane = false
        card.layoutSubtreeIfNeeded()
        XCTAssertEqual(card.content.frame.minX, 1 / window.backingScaleFactor)
    }
}
#endif
