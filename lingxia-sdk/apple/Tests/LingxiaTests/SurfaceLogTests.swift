import XCTest
@testable import lingxia

final class SurfaceLogTests: XCTestCase {
    func testOnlyAppPagesKeepTheirPath() {
        let page = LxAppSurfaceContent.page(instanceId: "1", path: "pages/x/index")
        XCTAssertEqual(page.logPath, "pages/x/index")
        for (address, expected) in [
            ("https://user:pw@example.com:8443/p?code=s#frag", "https://example.com"),
            ("lingxia://app/a.png?v=1#f", "lingxia://app/a.png"),
            ("FILE://share/private", "file:"),
            ("data:text/plain,secret", "data:"),
            ("blob:https://example.com/secret", "blob:"),
            ("tel:123", "tel:"),
            ("not an address", "?"),
        ] {
            XCTAssertEqual(LxAppSurfaceContent.url(address).logPath, expected)
        }
    }
}
