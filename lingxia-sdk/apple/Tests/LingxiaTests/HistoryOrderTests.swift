import WebKit
import XCTest

/// The WebView runtime tells the person's Back from a page's by the address the view shows when
/// WebKit asks. This holds WebKit to it.
final class HistoryOrderTests: XCTestCase {
    @MainActor
    private final class Asked: NSObject, WKNavigationDelegate {
        var shown: [String] = []

        func webView(
            _ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
            decisionHandler: @escaping @MainActor @Sendable (WKNavigationActionPolicy) -> Void
        ) {
            if action.navigationType == .backForward {
                shown.append(webView.url?.lastPathComponent ?? "")
            }
            decisionHandler(.allow)
        }
    }

    @MainActor
    func testTheAddressChangesFirstOnlyWhenTheHostGoesBack() async throws {
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let view = WKWebView(), asked = Asked()
        view.navigationDelegate = asked
        func shows(_ title: String) async throws {
            for _ in 0..<100 where view.title != title || view.isLoading {
                try await Task.sleep(for: .milliseconds(50))
            }
            XCTAssertEqual(view.title, title)
        }
        for title in ["first.html", "second.html"] {
            let page = folder.appending(path: title)
            try "<title>\(title)</title>".write(to: page, atomically: true, encoding: .utf8)
            view.loadFileURL(page, allowingReadAccessTo: folder)
            try await shows(title)
        }

        view.goBack()
        try await shows("first.html")
        view.goForward()
        try await shows("second.html")
        XCTAssertEqual(asked.shown, ["first.html", "second.html"], "where the host goes")

        asked.shown = []
        _ = try await view.evaluateJavaScript("history.back(); 1")
        try await shows("first.html")
        XCTAssertEqual(asked.shown, ["second.html"], "where the page still is")
    }
}
