#if os(macOS)
import AppKit
import WebKit
import XCTest
@testable import lingxia

@MainActor
final class WindowCaptureTests: XCTestCase {
    func testCachedChromeCannotStandInForVisibleWebContent() throws {
        let frame = NSRect(x: 0, y: 0, width: 320, height: 240)
        let window = NSWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        let content = try XCTUnwrap(window.contentView)
        let tab = NSView(frame: frame)
        content.addSubview(tab)
        tab.addSubview(WKWebView(frame: frame))
        let rep = try XCTUnwrap(content.bitmapImageRepForCachingDisplay(in: content.bounds))
        XCTAssertTrue(GpuCapture.overlay(content, into: rep)?.contains("web content") == true)
        tab.isHidden = true
        XCTAssertNil(GpuCapture.overlay(content, into: rep))
    }

    func testPagesAreDrawnBackToFront() {
        let content = NSView(), aside = NSView(), hidden = NSView()
        let docked = GpuPageView(token: -2), main = GpuPageView(token: -1), parked = GpuPageView(token: -3)
        aside.addSubview(docked)
        hidden.addSubview(parked)
        hidden.isHidden = true
        for view in [main, aside, hidden] { content.addSubview(view) }
        XCTAssertEqual(GpuPages.pagesBackToFront(in: content).map(\.token), [-1, -2])
        content.addSubview(main)
        XCTAssertEqual(GpuPages.pagesBackToFront(in: content).map(\.token), [-2, -1])
    }
}
#endif
