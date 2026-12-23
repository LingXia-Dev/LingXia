#if os(iOS)
import UIKit
import XCTest
@testable import lingxia

final class GpuTextInputTests: XCTestCase {
    /// UIKit's password AutoFill writes only the focused field of a form that lies inside a text
    /// input, and the page's credential fields lie inside the page.
    func testThePageAroundTheCredentialFieldsIsNoTextInput() {
        XCTAssertFalse(GpuPageView.self is any UITextInput.Type)
        XCTAssertFalse(GpuPageView.self is any UIKeyInput.Type)
    }
}
#endif
