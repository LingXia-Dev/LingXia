#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

@MainActor
final class PopupWindowTests: XCTestCase {
    private final class Host: NSWindow {
        var asked: [String] = []
        override func performClose(_ sender: Any?) { asked.append("close") }
        override func performMiniaturize(_ sender: Any?) { asked.append("miniaturize") }
        override func performZoom(_ sender: Any?) { asked.append("zoom") }
        override func miniaturize(_ sender: Any?) { asked.append("miniaturize by menu") }
        override func zoom(_ sender: Any?) { asked.append("zoom by menu") }
        override func toggleFullScreen(_ sender: Any?) { asked.append("full screen") }
    }

    private let buttons: [NSWindow.ButtonType] = [.closeButton, .miniaturizeButton, .zoomButton]
    private let frame = NSRect(x: 120, y: 140, width: 640, height: 420)

    private func makeHost() -> Host {
        let host = Host(
            contentRect: frame,
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered, defer: false)
        host.isReleasedWhenClosed = false
        host.setFrame(frame, display: false)
        // Where a shell with its own title bar puts them.
        for (index, type) in buttons.enumerated() {
            host.standardWindowButton(type)?.setFrameOrigin(NSPoint(x: 31 + 20 * index, y: 5))
        }
        return host
    }

    private func makePopup() -> (PopupWindow, card: NSView) {
        let popup = PopupWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
        popup.isReleasedWhenClosed = false
        let content = NSView(frame: NSRect(origin: .zero, size: frame.size))
        let card = NSView(frame: NSRect(x: 100, y: 100, width: 200, height: 200))
        content.addSubview(card)
        popup.contentView = content
        return (popup, card)
    }

    private func place(_ type: NSWindow.ButtonType, in window: NSWindow) -> NSRect? {
        window.standardWindowButton(type).map { $0.convert($0.bounds, to: nil) }
    }

    func testSpanningTakesTheHostsButtonsAndHandsThemOver() throws {
        let host = makeHost()
        let (popup, _) = makePopup()
        popup.span(host, stripUnder: nil)
        popup.setFrame(host.frame, display: false)

        XCTAssertEqual(popup.frame, host.frame)
        XCTAssertEqual(popup.contentView?.frame.size, host.frame.size, "the page runs under the title bar")
        for type in buttons {
            XCTAssertEqual(place(type, in: popup), place(type, in: host))
        }
        XCTAssertFalse(popup.isMovable, "its title bar must not pull it off the host")

        popup.performClose(nil)
        popup.performMiniaturize(nil)
        popup.performZoom(nil)
        popup.miniaturize(nil)
        popup.zoom(nil)
        popup.toggleFullScreen(nil)
        XCTAssertEqual(
            host.asked, ["close", "miniaturize", "zoom", "miniaturize by menu", "zoom by menu", "full screen"])
    }

    func testTheButtonsStayWithTheHostsAsItResizes() {
        let host = LxAppWindow(
            contentRect: frame, styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered, defer: false)
        host.isReleasedWhenClosed = false
        host.configureForTabStyle()
        let (popup, _) = makePopup()
        popup.span(host, stripUnder: nil)
        host.addChildWindow(popup, ordered: .above)
        // As the shell lays floats out: in the middle of the host's own resize.
        let resizes = NotificationCenter.default.addObserver(
            forName: NSWindow.didResizeNotification, object: host, queue: nil
        ) { _ in MainActor.assumeIsolated { popup.setFrame(host.frame, display: false) } }
        defer { NotificationCenter.default.removeObserver(resizes) }

        host.setFrame(NSRect(x: 90, y: 100, width: 800, height: 560), display: false)
        XCTAssertEqual(popup.frame, host.frame)
        for type in buttons {
            XCTAssertEqual(place(type, in: popup), place(type, in: host))
        }
    }

    func testAHostWithoutButtonsLendsNone() {
        let host = makeHost()
        for type in buttons { host.standardWindowButton(type)?.isHidden = true }
        let (popup, _) = makePopup()
        popup.span(host, stripUnder: nil)
        for type in buttons {
            XCTAssertEqual(popup.standardWindowButton(type)?.isHidden, true)
        }
    }

    func testTheStripLiesOverACoverAndUnderACard() throws {
        let host = makeHost()
        let (cover, _) = makePopup()
        cover.span(host, stripUnder: nil)
        XCTAssertTrue(cover.contentView?.subviews.last is WindowDragStrip)

        let (popup, card) = makePopup()
        popup.span(host, stripUnder: card)
        popup.span(host, stripUnder: card)
        let views = try XCTUnwrap(popup.contentView?.subviews)
        XCTAssertEqual(views.filter { $0 is WindowDragStrip }.count, 1)
        XCTAssertTrue(views.last === card, "a card reaching the title bar keeps its clicks")
    }

    func testTheButtonsStayOnTheHostsWhenAppKitLaysThemOutLater() {
        let host = makeHost()
        let (popup, _) = makePopup()
        popup.span(host, stripUnder: nil)
        for round in ["first", "again"] {
            popup.setFrame(host.frame, display: false)
            popup.contentView?.superview?.needsLayout = true
            popup.layoutIfNeeded()
            for type in buttons {
                XCTAssertEqual(place(type, in: popup), place(type, in: host), round)
            }
            popup.span(nil, stripUnder: nil)
            popup.span(host, stripUnder: nil)
        }
    }

    func testTheStripIsAsWideAsAPanelOverTheWholeHost() throws {
        let host = makeHost()
        let (drawer, panel) = makePopup()
        panel.frame = NSRect(x: 0, y: 0, width: 240, height: frame.height)
        drawer.span(host, stripUnder: nil, across: panel)
        drawer.setFrame(host.frame, display: false)
        let content = try XCTUnwrap(drawer.contentView)
        content.layoutSubtreeIfNeeded()
        let top = content.bounds.maxY - 10
        XCTAssertTrue(content.hitTest(NSPoint(x: 230, y: top)) is WindowDragStrip)
        XCTAssertTrue(content.hitTest(NSPoint(x: 250, y: top)) === content, "beside the panel a press closes it")
    }

    func testAWindowManagerMovesTheHostWithItsCover() {
        let host = makeHost()
        let (popup, _) = makePopup()
        popup.span(host, stripUnder: nil)
        popup.setFrame(host.frame, display: false)
        host.addChildWindow(popup, ordered: .above)

        let place = NSRect(x: 180, y: 200, width: 560, height: 380)
        popup.setAccessibilityFrame(place)
        XCTAssertEqual([host.frame, popup.frame], [place, place])
    }

    func testLeavingTheHostGivesThePlainPopupBack() {
        let host = makeHost()
        let (popup, card) = makePopup()
        let field = NSTextView(frame: card.bounds)
        card.addSubview(field)
        popup.span(host, stripUnder: card)
        XCTAssertTrue(popup.makeFirstResponder(field))
        popup.span(nil, stripUnder: card)
        XCTAssertIdentical(popup.firstResponder, field, "the user goes on typing")
        let part = NSRect(x: 300, y: 146, width: 454, height: 408)
        popup.setFrame(part, display: false)

        XCTAssertNil(popup.spanned)
        XCTAssertFalse(popup.styleMask.contains(.titled))
        XCTAssertEqual(popup.frame, part)
        XCTAssertEqual(popup.contentView?.subviews.contains { $0 is WindowDragStrip }, false)
    }
}
#endif
