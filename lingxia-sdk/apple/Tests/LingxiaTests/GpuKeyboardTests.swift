import CoreGraphics
import XCTest
@testable import lingxia

final class GpuKeyboardTests: XCTestCase {
    private let window = CGRect(x: 0, y: 0, width: 414, height: 896)
    private let docked = CGRect(x: 0, y: 550, width: 414, height: 346)

    private func height(_ frame: CGRect, page: CGRect? = nil) -> CGFloat? {
        GpuKeyboard.height(of: frame, over: page ?? window, in: window)
    }

    func testADockedKeyboardTakesItsHeight() {
        XCTAssertEqual(height(docked), 346)
        // A page in a panel may end above the window's bottom or, sliding in, below it.
        XCTAssertEqual(height(docked, page: CGRect(x: 0, y: 0, width: 414, height: 800)), 250)
        XCTAssertEqual(height(docked, page: CGRect(x: 0, y: 200, width: 414, height: 896)), 546)
        XCTAssertEqual(height(docked, page: CGRect(x: 0, y: 600, width: 414, height: 200)), 200)
    }

    func testAKeyboardBelowThePageTakesNothing() {
        XCTAssertEqual(height(CGRect(x: 0, y: 896, width: 414, height: 346)), 0)
    }

    func testAFrameOfNoDockedKeyboardIsRefused() {
        XCTAssertNil(height(.zero))
        XCTAssertNil(height(CGRect(x: 40, y: 300, width: 320, height: 260)))
    }
}

#if os(iOS)
import UIKit

@MainActor
final class GpuPageKeyboardTests: XCTestCase {
    private func tell(_ frame: CGRect) {
        NotificationCenter.default.post(
            name: UIResponder.keyboardWillChangeFrameNotification, object: nil,
            userInfo: [UIResponder.keyboardFrameEndUserInfoKey: frame])
    }

    func testAnEmptyFrameAndLeavingTheScreenLeaveNoKeyboardOverThePage() {
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 414, height: 896))
        let page = GpuPageView(token: -1)
        page.frame = window.bounds
        window.addSubview(page)
        let keyboard = CGRect(x: 0, y: 550, width: 414, height: 346)
        tell(keyboard)
        XCTAssertEqual(page.keyboardHeight, 346)
        tell(.zero)
        XCTAssertEqual(page.keyboardHeight, 0)
        tell(keyboard)
        page.removeFromSuperview()
        window.addSubview(page)
        XCTAssertEqual(page.keyboardHeight, 0)
    }
}
#endif
