#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

@MainActor
final class ModalFloatTests: XCTestCase {
    private let frame = NSRect(x: 120, y: 140, width: 640, height: 420)
    private var host: LxAppWindow!
    private var card: NSView!
    private let row = NSTextField(), field = NSTextField(), other = NSTextField()

    /// A sidebar row beside the card of an lxapp with two fields.
    override func setUp() async throws {
        host = LxAppWindow(
            contentRect: frame, styleMask: [.titled, .closable, .resizable, .fullSizeContentView],
            backing: .buffered, defer: false)
        host.isReleasedWhenClosed = false
        card = LxAppHostThemeLayerView(role: .surfaceBackground)
        card.frame = NSRect(x: 200, y: 0, width: 440, height: 420)
        for view in [row, card!] { host.contentView?.addSubview(view) }
        for view in [field, other] { card.addSubview(view) }
    }

    private func makeFloat(modal: Bool, over region: NSView? = nil) -> PopupWindow {
        let float = PopupWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
        float.isReleasedWhenClosed = false
        float.isModal = modal
        float.region = region ?? card
        return float
    }

    private var typesIn: NSView? {
        (host.firstResponder as? NSText)?.delegate as? NSView ?? host.firstResponder as? NSView
    }

    func testTheKeyboardStaysOutOfThePageUnderAModalFloat() {
        XCTAssertTrue(host.makeFirstResponder(field))
        let float = makeFloat(modal: true)
        host.addChildWindow(float, ordered: .above)
        XCTAssertIdentical(typesIn, field, "its caret stays while the float has the keyboard")

        host.becomeKey()
        XCTAssertNil(typesIn, "a press on the sidebar brings the window the keyboard, not the page")
        XCTAssertFalse(host.makeFirstResponder(other))
        XCTAssertTrue(host.makeFirstResponder(row))

        XCTAssertTrue(host.makeFirstResponder(nil))
        host.removeChildWindow(float)
        XCTAssertIdentical(typesIn, other, "the page has what it asked for last")
    }

    func testAScreenReaderFindsTheSidebarAndNotThePageUnderAModalFloat() {
        XCTAssertEqual(card.accessibilityChildren()?.isEmpty, false)
        let float = makeFloat(modal: true)
        host.addChildWindow(float, ordered: .above)
        XCTAssertEqual(card.accessibilityChildren()?.isEmpty, true)
        XCTAssertEqual(host.accessibilityChildren()?.isEmpty, false)

        host.removeChildWindow(float)
        XCTAssertEqual(card.accessibilityChildren()?.isEmpty, false)
    }

    func testAFloatThatIsNotModalLeavesThePageInReach() {
        host.addChildWindow(makeFloat(modal: false), ordered: .above)
        host.becomeKey()
        XCTAssertTrue(host.makeFirstResponder(field))
        XCTAssertEqual(card.accessibilityChildren()?.isEmpty, false)
    }

    func testAModalFloatOverACoverKeepsTheCoverOutOfReach() {
        let cover = makeFloat(modal: true), float = makeFloat(modal: true)
        cover.isCover = true
        for window in [cover, float] { window.span(host, stripUnder: nil) }
        host.addChildWindow(cover, ordered: .above)
        XCTAssertTrue(cover.canBecomeKey)
        host.addChildWindow(float, ordered: .above)
        XCTAssertEqual([host, cover, float].map(\.canBecomeKey), [false, false, true])

        host.removeChildWindow(float)
        XCTAssertEqual([host, cover].map(\.canBecomeKey), [false, true])
    }

    func testAFloatThatComesBackLiesUnderTheOneOpenedAfterIt() {
        let first = makeFloat(modal: false), second = makeFloat(modal: false)
        for float in [second, first] { host.addChildWindow(float, ordered: .above) }
        for window in [host!, first, second] { window.alphaValue = 0 }
        host.orderBack(nil)
        defer { host.orderOut(nil) }
        host.stack([first, second])
        XCTAssertEqual(host.childWindows, [first, second])
    }

    func testAPressOnAFloatIsToldBeforeThePageHasIt() throws {
        let float = makeFloat(modal: false)
        var told = 0
        float.pressed = { told += 1 }
        for (type, count) in [(NSEvent.EventType.leftMouseDown, 1), (.leftMouseUp, 1), (.rightMouseDown, 2)] {
            float.sendEvent(try XCTUnwrap(NSEvent.mouseEvent(
                with: type, location: NSPoint(x: 9, y: 9), modifierFlags: [], timestamp: 0,
                windowNumber: float.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)))
            XCTAssertEqual(told, count)
        }
    }

    func testAFloatComesInFromTheEdgeItLiesAt() {
        let region = CGSize(width: 1000, height: 600)
        func way(_ position: Int32, _ card: CGRect) -> FloatEntrance {
            FloatEntrance(position: position, card: card, region: region)
        }
        XCTAssertEqual(way(2, CGRect(x: 0, y: 0, width: 300, height: 600)), .sideways(-300))
        XCTAssertEqual(way(3, CGRect(x: 700, y: 0, width: 300, height: 600)), .sideways(300))
        XCTAssertEqual(way(1, CGRect(x: 0, y: 0, width: 1000, height: 250)), .upright(-250))
        XCTAssertEqual(way(0, CGRect(x: 350, y: 200, width: 300, height: 200)), .fade)
    }
}
#endif
