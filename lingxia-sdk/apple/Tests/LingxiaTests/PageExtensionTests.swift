#if os(macOS) && compiler(>=6.2)
import AppKit
import XCTest
@testable import lingxia

@available(macOS 26.0, *)
@MainActor
final class PageExtensionTests: XCTestCase {
    /// A page beside a 148-point sidebar strip, as the shell lays it out.
    private func shown(_ view: LxAppPageExtension) -> (window: NSWindow, page: NSView) {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 800, height: 600),
                              styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let card = NSView(), page = NSButton(title: "", target: nil, action: nil)
        page.isBordered = false
        view.automaticallyPlacesContentView = false
        view.contentView = card
        let root = window.contentView!
        root.addSubview(view)
        card.addSubview(page)
        for each in [view, card, page] { each.translatesAutoresizingMaskIntoConstraints = false }
        NSLayoutConstraint.activate([
            card.leadingAnchor.constraint(equalTo: root.leadingAnchor, constant: 148),
            card.trailingAnchor.constraint(equalTo: root.trailingAnchor, constant: -6),
            card.topAnchor.constraint(equalTo: root.topAnchor, constant: 6),
            card.bottomAnchor.constraint(equalTo: root.bottomAnchor, constant: -6),
            page.leadingAnchor.constraint(equalTo: card.leadingAnchor),
            page.trailingAnchor.constraint(equalTo: card.trailingAnchor),
            page.topAnchor.constraint(equalTo: card.topAnchor),
            page.bottomAnchor.constraint(equalTo: card.bottomAnchor),
            view.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            view.trailingAnchor.constraint(equalTo: card.trailingAnchor),
            view.topAnchor.constraint(equalTo: card.topAnchor),
            view.bottomAnchor.constraint(equalTo: card.bottomAnchor),
        ])
        window.alphaValue = 0
        window.orderBack(nil)
        root.layoutSubtreeIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.3))
        return (window, page)
    }

    private func missed(_ window: NSWindow, _ page: NSView) -> [NSPoint] {
        let root = window.contentView!
        var points: [NSPoint] = []
        for x in stride(from: 152.0, to: 792, by: 32) {
            for y in stride(from: 10.0, to: 592, by: 29) {
                let point = NSPoint(x: x, y: y)
                if root.hitTest(root.convert(point, to: root.superview)) !== page { points.append(point) }
            }
        }
        return points
    }

    func testEveryPointOfThePageReachesIt() {
        let (window, page) = shown(LxAppPageExtension(frame: .zero))
        defer { window.close() }
        XCTAssertEqual(missed(window, page), [])
        let root = window.contentView!
        XCTAssertIdentical(root.hitTest(root.convert(NSPoint(x: 60, y: 300), to: root.superview)), root,
                           "the strip beneath the sidebar takes no click")
    }
}
#endif
