#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

final class ThemeColorTests: XCTestCase {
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
