import WebKit
import XCTest
@testable import lingxia

@MainActor
final class PaintedDocumentTests: XCTestCase {
    /// Serves a page at once and its stylesheet only when told.
    private final class SlowStyle: NSObject, WKURLSchemeHandler {
        private var style: WKURLSchemeTask?

        func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
            if task.request.url?.path == "/style.css" {
                style = task
            } else {
                answer(task, "text/html", "<link rel=stylesheet href=/style.css><p>Page</p>")
            }
        }

        func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) { style = nil }

        var isAsked: Bool { style != nil }

        func sendStyle() {
            guard let style else { return }
            answer(style, "text/css", "body { background: black }")
        }

        private func answer(_ task: WKURLSchemeTask, _ type: String, _ body: String) {
            let data = Data(body.utf8)
            task.didReceive(URLResponse(
                url: task.request.url!, mimeType: type, expectedContentLength: data.count,
                textEncodingName: "utf-8"))
            task.didReceive(data)
            task.didFinish()
        }
    }

    func testWaitsForTheStylesheetAndTellsOnce() async throws {
        let site = SlowStyle()
        let configuration = WKWebViewConfiguration()
        configuration.setURLSchemeHandler(site, forURLScheme: "site")
        let view = WKWebView(frame: CGRect(x: 0, y: 0, width: 320, height: 240), configuration: configuration)
        var told = 0
        let painted = expectation(description: "painted")
        view.whenDocumentHasPainted { _ in
            told += 1
            painted.fulfill()
        }
        view.load(URLRequest(url: try XCTUnwrap(URL(string: "about:blank"))))
        try await Task.sleep(nanoseconds: 500_000_000)
        XCTAssertEqual(told, 0, "a blank document")

        view.load(URLRequest(url: try XCTUnwrap(URL(string: "site://page/"))))
        for _ in 0..<100 where !site.isAsked { try await Task.sleep(nanoseconds: 50_000_000) }
        XCTAssertTrue(site.isAsked)
        try await Task.sleep(nanoseconds: 500_000_000)
        XCTAssertEqual(told, 0, "no style yet")

        site.sendStyle()
        await fulfillment(of: [painted], timeout: 10)
        view.loadHTMLString("<p>Next</p>", baseURL: URL(string: "https://site.example/"))
        try await Task.sleep(nanoseconds: 500_000_000)
        XCTAssertEqual(told, 1)
    }

    func testAppPageAcceptsItsLogicalBaseAndDropsTheCancelledWatch() async {
        // WebKit refuses a base of a scheme nobody serves.
        let configuration = WKWebViewConfiguration()
        configuration.setURLSchemeHandler(SlowStyle(), forURLScheme: "lx")
        let view = WKWebView(frame: CGRect(x: 0, y: 0, width: 320, height: 420), configuration: configuration)
        let painted = expectation(description: "tray page painted")
        view.whenDocumentHasPainted(appPage: true) { _ in XCTFail("superseded paint") }
        view.cancelDocumentPaintWatch()
        view.whenDocumentHasPainted(appPage: true) { _ in painted.fulfill() }
        view.loadHTMLString("<p>Tray</p>", baseURL: URL(string: "lx://lxapp/host/tray"))
        await fulfillment(of: [painted], timeout: 10)
    }
}
