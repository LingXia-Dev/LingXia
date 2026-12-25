#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

@MainActor
final class FloatCardTests: XCTestCase {
    private func card(_ appId: String) -> FloatCard {
        FloatCard(appId: appId, frame: NSRect(x: 0, y: 0, width: 300, height: 200), cornerRadius: 12)
    }

    private func brightness(_ card: FloatCard) throws -> CGFloat {
        let ground = try XCTUnwrap(card.layer?.backgroundColor)
        return try XCTUnwrap(NSColor(cgColor: ground)?.usingColorSpace(.sRGB)).brightnessComponent
    }

    func testTheGroundIsInTheLxappsSchemeAndFollowsIt() throws {
        LxAppAppearanceRegistry.set(appId: "float-card", dark: true)
        defer { LxAppAppearanceRegistry.clear(appId: "float-card") }
        let card = card("float-card")
        XCTAssertLessThan(try brightness(card), 0.3)
        LxAppAppearanceRegistry.set(appId: "float-card", dark: false)
        card.updateGround()
        XCTAssertGreaterThan(try brightness(card), 0.8)
    }

    func testASlowWebPageLeavesTheSpinnerOnTheGroundUntilItDraws() {
        let card = card("float-card")
        card.showsPage = false
        card.spin()
        XCTAssertEqual(card.content.alphaValue, 0)
        XCTAssertFalse(card.content.isHidden, "a hidden page never draws")
        XCTAssertTrue(card.subviews.last is NSProgressIndicator)
        card.pageDrew()
        XCTAssertEqual(card.content.alphaValue, 1)
        XCTAssertFalse(card.subviews.contains { $0 is NSProgressIndicator })
    }
}
#endif
