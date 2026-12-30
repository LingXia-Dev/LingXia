#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

final class ThemeColorTests: XCTestCase {
    @MainActor
    func testLiveRefreshTakesFreshAccentWithoutLosingPull() throws {
        let parent = NSView(frame: NSRect(x: 0, y: 0, width: 320, height: 100))
        func fill(_ bar: MacRefreshBarView) throws -> CALayer {
            try XCTUnwrap(bar.layer?.sublayers?.first?.sublayers?.last)
        }
        let live = MacRefreshBarView()
        live.showPull(0.5, in: parent, color: .red)
        parent.layoutSubtreeIfNeeded()
        let before = try fill(live)
        let oldColor = before.backgroundColor
        let width = before.bounds.width
        XCTAssertGreaterThan(width, 0)
        live.restyle(color: .blue)
        let fresh = MacRefreshBarView()
        fresh.showPull(0.5, in: parent, color: .blue)
        XCTAssertTrue(try fill(live) === before)
        XCTAssertEqual(before.bounds.width, width)
        XCTAssertNotEqual(before.backgroundColor, oldColor)
        XCTAssertEqual(before.backgroundColor, try fill(fresh).backgroundColor)
    }

    /// What the core hands chrome for a role, which a theme may write translucent.
    func testARoleIsReadAsWrittenWithItsAlpha() throws {
        for (hex, alpha) in [("#2571ec", 255), ("#2571ec99", 0x99)] {
            let color = try XCTUnwrap(NativeComponentColorStyle.parseColor(hex))
            XCTAssertEqual(color.colorSpace, .sRGB, hex)
            let parts = [color.redComponent, color.greenComponent, color.blueComponent, color.alphaComponent]
            XCTAssertEqual(parts.map { Int(($0 * 255).rounded()) }, [0x25, 0x71, 0xec, alpha], hex)
        }
    }
}
#endif
