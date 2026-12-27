#if os(macOS)
import AppKit
import WebKit
import XCTest
@testable import lingxia

@MainActor
final class FloatCardTests: XCTestCase {
    private func card(_ appId: String) -> FloatCard {
        FloatCard(appId: appId, surfaceId: "card", frame: NSRect(x: 0, y: 0, width: 300, height: 200), cornerRadius: 12)
    }

    func testPercentFloatAlignsBothEdgesInItsOwnWindow() {
        let region = NSRect(x: -900.5, y: 40, width: 901, height: 623)
        let half = region.insetBy(dx: region.width / 4, dy: region.height / 4)
        for scale: CGFloat in [1, 2] {
            let card = LxAppSurface.alignedFloat(half, in: region, scale: scale)
            for distance in [card.minX - region.minX, card.minY - region.minY, card.width, card.height] {
                XCTAssertEqual(distance * scale, (distance * scale).rounded())
            }
            XCTAssertEqual(card.midX, half.midX, accuracy: 0.5 / scale)
            XCTAssertEqual(card.midY, half.midY, accuracy: 0.5 / scale)
            XCTAssertEqual(card.width, half.width, accuracy: 1 / scale)
            XCTAssertEqual(card.height, half.height, accuracy: 1 / scale)
        }
    }

    func testADocumentStartsUnderTheStripAlsoAfterAResize() {
        let card = FloatCard(
            appId: "float-card", surfaceId: "card", frame: NSRect(x: 0, y: 0, width: 300, height: 200), cornerRadius: 12,
            strip: DocumentStrip.height)
        XCTAssertEqual(card.content.frame, NSRect(x: 0, y: 0, width: 300, height: 152))
        card.setFrameSize(NSSize(width: 400, height: 600))
        XCTAssertEqual(card.content.frame, NSRect(x: 0, y: 0, width: 400, height: 552))
        XCTAssertEqual(card.closeButtonMargin, 8)
        XCTAssertEqual(card.closeButtonMargin + DocumentStrip.button + 8, DocumentStrip.height)
    }

    func testAnyOtherPageFillsItsCard() {
        let card = card("float-card")
        XCTAssertEqual(card.content.frame, card.bounds)
        XCTAssertEqual(card.closeButtonMargin, 12)
    }

    private func brightness(_ card: FloatCard) throws -> CGFloat {
        let ground = try XCTUnwrap(card.subviews.first?.layer?.backgroundColor)
        return try XCTUnwrap(NSColor(cgColor: ground)?.usingColorSpace(.sRGB)).brightnessComponent
    }

    func testTheGroundIsTheFloorOfWhatTheCardHoldsFromItsFirstMoment() throws {
        let ask = WebViewManager.askFloor
        defer { WebViewManager.askFloor = ask }
        var floor = "#ff0000"
        WebViewManager.askFloor = { appId, shown in
            XCTAssertEqual([appId, shown], ["float-card", "card"])
            return floor
        }
        let card = card("float-card")
        func ground() throws -> NSColor {
            let color = try XCTUnwrap(card.subviews.first?.layer?.backgroundColor)
            return try XCTUnwrap(NSColor(cgColor: color)?.usingColorSpace(.sRGB))
        }
        XCTAssertEqual(try ground().redComponent, 1, accuracy: 0.01)
        XCTAssertEqual(try ground().blueComponent, 0, accuracy: 0.01)
        floor = "#0000ff"
        card.updateGround()
        XCTAssertEqual(try ground().blueComponent, 1, accuracy: 0.01)
        card.spin()
        let spinner = try XCTUnwrap(card.subviews.lazy.compactMap { $0 as? NSProgressIndicator }.first)
        for (color, look) in [("#2e3544", NSAppearance.Name.darkAqua), ("#ffffff", .aqua)] {
            floor = color
            card.updateGround()
            XCTAssertEqual(spinner.appearance?.name, look, color)
        }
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

    /// `room` points from the nearest side of a wide region.
    private func lie(_ card: FloatCard, room: CGFloat) {
        let region = NSRect(x: 0, y: 0, width: 2000, height: 2000)
        card.setFrameOrigin(NSPoint(x: room, y: 900))
        card.take(FloatCorners(region: region, card: card.frame, clip: nil))
    }

    func testACardThatStandsFreeHasAShadowRoundItAndALine() throws {
        let card = card("float-card")
        lie(card, room: 300)
        let layer = try XCTUnwrap(card.layer), page = try XCTUnwrap(card.subviews.first?.layer)
        XCTAssertGreaterThan(layer.shadowOpacity, 0)
        XCTAssertFalse(layer.masksToBounds, "it would cut the shadow")
        XCTAssertEqual(layer.shadowPath?.boundingBox, card.bounds)
        let line = try XCTUnwrap(page.sublayers?.last)
        XCTAssertGreaterThan(line.borderWidth, 0)
        XCTAssertEqual(line.mask?.frame, page.bounds)
        XCTAssertTrue(page.masksToBounds)

        card.setFrameSize(NSSize(width: 500, height: 320))
        lie(card, room: 300)
        XCTAssertEqual(layer.shadowPath?.boundingBox, CGRect(x: 0, y: 0, width: 500, height: 320))
    }

    func testTheShadowEndsBeforeTheWindowDoes() throws {
        let card = card("float-card"), layer = try XCTUnwrap(card.layer)
        for room: CGFloat in [4, 20, 60, 300] {
            lie(card, room: room)
            XCTAssertLessThanOrEqual(2 * layer.shadowRadius - layer.shadowOffset.height, room)
        }
    }

    func testTheLineLeavesOnlyTheFlushSideAndACoverHasNoEdge() throws {
        let card = card("float-card")
        lie(card, room: 0)
        let line = try XCTUnwrap(card.subviews.first?.layer?.sublayers?.last)
        let clip = try XCTUnwrap(line.mask?.frame)
        XCTAssertGreaterThan(clip.minX, 0)
        XCTAssertEqual(clip.maxX, card.bounds.maxX)
        XCTAssertEqual(clip.height, card.bounds.height)
        XCTAssertGreaterThan(try XCTUnwrap(card.layer?.shadowOpacity), 0)
        card.take(FloatCorners(region: card.frame, card: card.frame, clip: nil))
        XCTAssertEqual(card.layer?.shadowOpacity, 0)
        XCTAssertEqual(line.borderWidth, 0)
    }

    func testTheRoundCloseButtonSaysWhatItIs() throws {
        let overlay = NSView(frame: NSRect(x: 0, y: 0, width: 300, height: 200))
        LxAppSurface.addCloseButton(to: overlay, id: "card", appId: "float-card")
        let button = try XCTUnwrap(overlay.subviews.first)
        let element = try XCTUnwrap(NSAccessibility.unignoredDescendant(of: button) as? NSAccessibilityProtocol)
        XCTAssertTrue(element.isAccessibilityElement())
        XCTAssertEqual(element.accessibilityRole(), .button)
        XCTAssertEqual(element.accessibilityLabel(), L10n.string("lx_common_close"))
        XCTAssertNotEqual(element.accessibilityLabel(), "lx_common_close", "the SDK has the word")
    }

    /// WebKit makes the origin and the frame itself: these are empty, and never freed, which it forbids.
    private func unread<T: NSObject>(_ type: T.Type) throws -> T {
        let object = try XCTUnwrap(class_createInstance(type, 0) as? T)
        _ = Unmanaged.passRetained(object)
        return object
    }

    @MainActor private final class Answer { var value: WKPermissionDecision? }

    func testASignInWindowGetsNoCameraAndNoMicrophone() throws {
        let url = try XCTUnwrap(URL(string: "https://id.example/"))
        let delegate: WKUIDelegate = LxAppSurface.WebNavigationDelegate(surfaceId: "sign-in", initialURL: url)
        let (origin, frame) = (try unread(WKSecurityOrigin.self), try unread(WKFrameInfo.self))
        for type in [WKMediaCaptureType.camera, .microphone, .cameraAndMicrophone] {
            let answer = Answer()
            let asks: Void? = delegate.webView?(
                WKWebView(), requestMediaCapturePermissionFor: origin, initiatedByFrame: frame,
                type: type, decisionHandler: { answer.value = $0 })
            XCTAssertNotNil(asks)
            XCTAssertEqual(answer.value, .deny)
        }
    }

    func testOnlyASignInsMenuHasNoDownload() throws {
        let click = try XCTUnwrap(NSEvent.mouseEvent(
            with: .rightMouseDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0,
            context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        for store in [WKWebsiteDataStore.nonPersistent(), .default()] {
            let configuration = WKWebViewConfiguration()
            configuration.websiteDataStore = store
            let tab = BrowserContextMenuWebView(frame: .zero, configuration: configuration)
            tab.currentPath = "/tabs/one"
            XCTAssertEqual(tab.offersDownloads, store.isPersistent)
            let menu = NSMenu()
            for name in ["OpenLink", "DownloadLinkedFile", "DownloadImage", "Copy"] {
                let item = NSMenuItem(title: name, action: nil, keyEquivalent: "")
                item.identifier = NSUserInterfaceItemIdentifier("WKMenuItemIdentifier\(name)")
                menu.addItem(item)
            }
            tab.willOpenMenu(menu, with: click)
            XCTAssertEqual(menu.items.filter { $0.title.hasPrefix("Download") }.count, store.isPersistent ? 2 : 0)
            XCTAssertTrue(menu.items.contains { $0.title == "Copy" })
        }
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
