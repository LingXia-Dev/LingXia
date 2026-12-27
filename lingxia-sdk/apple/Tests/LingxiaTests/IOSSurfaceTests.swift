#if os(iOS)
import UIKit
import XCTest
@testable import lingxia

@MainActor
final class IOSSurfaceTests: XCTestCase {
    private func popup(drillIn: Bool) -> LxAppSurface.PopupViewController {
        let placement = FloatPlacement(
            width: .nan, height: .nan, widthRatio: 1, heightRatio: 0.5, position: 1,
            closesOnlyByPressBeside: false)
        return LxAppSurface.PopupViewController(
            id: "surface", appId: "surface-test", page: nil, placement: placement,
            fillsScreen: drillIn, usesDrillInChrome: drillIn, closeButtonVisible: !drillIn,
            dismissOnOutside: false, modal: true, hasStrip: false)
    }

    func testPicturesSpeakTheAppLanguageAndOpenSurfacesFollowASwitch() throws {
        let ask = L10n.askLanguage
        defer {
            L10n.askLanguage = ask
            NotificationCenter.default.post(name: Lingxia.displayLanguageDidChangeNotification, object: nil)
        }
        L10n.askLanguage = { "en-US" }
        let cards = [popup(drillIn: false), popup(drillIn: true)]
        let buttons = try cards.map { card in
            try XCTUnwrap(card.view.subviews.compactMap { $0 as? UIButton }.first)
        }
        XCTAssertEqual(buttons.compactMap(\.accessibilityLabel), ["Close", "Back"])
        L10n.askLanguage = { "zh-CN" }
        NotificationCenter.default.post(name: Lingxia.displayLanguageDidChangeNotification, object: nil)
        XCTAssertEqual(buttons.compactMap(\.accessibilityLabel), ["关闭", "返回"])
        XCTAssertEqual(NavigationButton(isBackButton: true, action: {}).accessibleName, "返回")
        XCTAssertEqual(NavigationButton(isBackButton: false, action: {}).accessibleName, "首页")
        XCTAssertEqual(NavigationButton(isBackButton: false, title: "Start", action: {}).accessibleName, "Start")
    }

    func testSheetClipsThePageButKeepsItsShadowAndTopLineAtBothHeights() throws {
        let sheet = LxAppSheetViewController(
            appId: "surface-test", sessionId: 7, options: .default
        ) { _, _, _ in }
        let container = UIView(frame: CGRect(x: 0, y: 0, width: 400, height: 800))
        container.addSubview(sheet.view)
        for height: CGFloat in [560, 780] {
            sheet.view.frame = CGRect(x: 0, y: 800 - height, width: 400, height: height)
            sheet.view.setNeedsLayout()
            sheet.view.layoutIfNeeded()
            XCTAssertTrue(sheet.contentController.view.clipsToBounds)
            XCTAssertFalse(sheet.view.clipsToBounds)
            XCTAssertGreaterThan(sheet.view.layer.shadowOpacity, 0)
            let line = try XCTUnwrap(sheet.view.layer.sublayers?.first { $0.borderWidth > 0 })
            XCTAssertEqual(line.frame, sheet.view.bounds)
            XCTAssertGreaterThan(line.zPosition, sheet.contentController.view.layer.zPosition)
            let clip = try XCTUnwrap(line.mask?.frame)
            XCTAssertEqual(clip.minY, 0)
            XCTAssertLessThan(clip.maxY, height)
        }
    }

    func testASeatedFloatKeepsOnlyTheTopLineOverThePageAndFollowsTheScheme() throws {
        LxAppAppearanceRegistry.set(appId: "surface-test", dark: false)
        defer { LxAppAppearanceRegistry.clear(appId: "surface-test") }
        let card = popup(drillIn: false)
        card.view.frame = CGRect(x: 0, y: 0, width: 400, height: 800)
        card.view.layoutIfNeeded()
        let page = UIView(frame: card.contentView.bounds)
        card.contentView.addSubview(page)
        let line = try XCTUnwrap(card.contentView.layer.sublayers?.first { $0.borderWidth > 0 })
        XCTAssertGreaterThan(line.zPosition, page.layer.zPosition)
        let clip = try XCTUnwrap(line.mask?.frame)
        XCTAssertEqual(clip.minY, 0)
        XCTAssertEqual(clip.minX, line.borderWidth)
        XCTAssertLessThan(clip.maxX, card.contentView.bounds.maxX)
        XCTAssertLessThan(clip.maxY, card.contentView.bounds.maxY)
        let light = try XCTUnwrap(line.borderColor)
        LxAppAppearanceRegistry.set(appId: "surface-test", dark: true)
        XCTAssertNotEqual(try XCTUnwrap(line.borderColor), light)
    }
}
#endif
