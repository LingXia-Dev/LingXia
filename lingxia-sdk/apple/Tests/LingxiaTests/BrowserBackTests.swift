import WebKit
import XCTest
@testable import lingxia

final class BrowserBackTests: XCTestCase {
    private func back(
        menuOpen: Bool = false, aside: Bool = false, startPageShown: Bool = false, canGoBack: Bool = false
    ) -> BrowserBack {
        BrowserBack(menuOpen: menuOpen, aside: aside, startPageShown: startPageShown, canGoBack: canGoBack)
    }

    func testTheHistoryComesBeforeTheBrowserIsLeft() {
        XCTAssertEqual(back(canGoBack: true), .goesBackInPage)
        XCTAssertEqual(back(), .leavesBrowser)
    }

    func testAnOpenMenuGoesFirst() {
        XCTAssertEqual(back(menuOpen: true, canGoBack: true), .closesMenu)
        XCTAssertEqual(back(menuOpen: true, aside: true), .closesMenu)
    }

    func testTheSidePanelAndTheStartPageAreLeftAtOnce() {
        XCTAssertEqual(back(aside: true, canGoBack: true), .leavesBrowser)
        XCTAssertEqual(back(startPageShown: true, canGoBack: true), .leavesBrowser)
    }

    @MainActor
    func testTheErrorPageHidesThePageOneWasOn() {
        let read = "https://a.example/read", dead = "https://dead.example/"
        XCTAssertTrue(WKWebView.errorPageCovers(entry: read, failed: dead))
        XCTAssertFalse(WKWebView.errorPageCovers(entry: dead, failed: dead), "a page that failed again")
        XCTAssertFalse(WKWebView.errorPageCovers(entry: nil, failed: dead), "the first page of the tab")
        XCTAssertFalse(WKWebView.errorPageCovers(entry: read, failed: nil))
    }

    /// Called by name, as the WebView runtime does for automation.
    @MainActor
    func testBackFromTheErrorPageReturnsToThePageOneWasOn() async throws {
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let (first, second) = (folder.appending(path: "first.html"), folder.appending(path: "second.html"))
        let view = WKWebView()
        func shows(_ title: String) async throws {
            for _ in 0..<100 where view.title != title || view.isLoading {
                try await Task.sleep(for: .milliseconds(50))
            }
            XCTAssertEqual(view.title, title)
        }
        for page in [first, second] {
            let title = page.lastPathComponent
            try "<title>\(title)</title>".write(to: page, atomically: true, encoding: .utf8)
            view.loadFileURL(page, allowingReadAccessTo: folder)
            try await shows(title)
        }
        let failed = [("https://dead.example/", "second.html"), (second.absoluteString, "first.html")]
        for (address, before) in failed {
            view.loadHTMLString("<title>Error</title>", baseURL: URL(string: "about:blank"))
            try await shows("Error")
            let back = NSSelectorFromString("lingxiaGoBackFromErrorPageOf:")
            view.perform(back, with: address)
            try await shows(before)
        }
    }
}
