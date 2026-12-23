#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

@MainActor
final class AutomationPressTests: XCTestCase {
    private func press(number: Int) throws -> NSEvent {
        try XCTUnwrap(NSEvent.mouseEvent(
            with: .leftMouseDown, location: .zero, modifierFlags: [], timestamp: 0,
            windowNumber: 0, context: nil, eventNumber: number, clickCount: 1, pressure: 1))
    }

    func testOnlyAutomationsNumberMarksAPress() throws {
        XCTAssertTrue(try press(number: NSEvent.injectedNumber).isInjected)
        XCTAssertFalse(try press(number: 0).isInjected)
    }

    /// The Rust side writes the number and the SDK reads it.
    func testTheNumberIsTheOneAutomationWrites() throws {
        let root = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent()
        let source = try String(
            contentsOf: root.appendingPathComponent("crates/lingxia-platform/src/apple/mouse.rs"), encoding: .utf8)
        XCTAssertTrue(source.contains("INJECTED_EVENT: isize = 0x\(String(NSEvent.injectedNumber, radix: 16, uppercase: true));"))
    }
}
#endif
