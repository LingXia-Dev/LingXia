#if os(macOS)
import WebKit
import XCTest
@testable import lingxia

final class BrowserDownloadMenuTests: XCTestCase {
    /// The first link stands where the picture's mirror image would be in a view 400 high.
    private static let page = """
        <title>Page</title>
        <style>body { margin: 0; height: 3000px } .at { position: absolute; left: 20px; width: 100px; height: 60px }</style>
        <a class="at" style="top: 320px" href="/mirrored.zip">link</a>
        <img class="at" style="top: 20px" src="/high.png">
        <a class="at" style="top: 1320px" href="/far.zip">link</a>
        <img class="at" style="top: 1020px" src="/low.png">
        <div style="position: absolute; left: 200px; top: 20px; width: 150px; height: 200px">
          text <a style="position: absolute; top: 150px" href="/inside.zip">link</a>
        </div>
        """

    @MainActor
    func testTheMenuOffersWhatLiesUnderThePointer() async throws {
        let view = BrowserContextMenuWebView(
            frame: NSRect(x: 0, y: 0, width: 400, height: 400), configuration: WKWebViewConfiguration())
        view.loadHTMLString(Self.page, baseURL: URL(string: "http://site.invalid/"))
        for _ in 0..<100 where view.title != "Page" || view.isLoading {
            try await Task.sleep(for: .milliseconds(50))
        }

        func offered(_ x: Double, _ y: Double) async -> String? {
            await withCheckedContinuation { answer in
                view.findDownloadCandidate(at: NSPoint(x: x, y: y)) {
                    answer.resume(returning: $0.flatMap { URL(string: $0.url)?.lastPathComponent })
                }
            }
        }
        func scroll(to y: Int) async throws {
            _ = try await view.evaluateJavaScript("scrollTo(0, \(y)); 1")
        }

        let picture = await offered(60, 50), link = await offered(60, 350)
        XCTAssertEqual(picture, "high.png")
        XCTAssertEqual(link, "mirrored.zip")
        let ground = await offered(380, 390), text = await offered(300, 60)
        XCTAssertNil(ground)
        XCTAssertNil(text, "a link elsewhere in the same box")

        let entry = await withCheckedContinuation { answer in
            view.findDownloadCandidate(at: NSPoint(x: 60, y: 50)) { answer.resume(returning: $0?.menuTitle) }
        }
        XCTAssertEqual(entry, L10n.string("lx_browser_download_image"))

        try await scroll(to: 1000)
        let scrolled = await offered(60, 50)
        XCTAssertEqual(scrolled, "low.png")
        try await scroll(to: 0)

        view.pageZoom = 1.5
        let zoomed = await offered(90, 75), above = await offered(60, 350)
        XCTAssertEqual(zoomed, "high.png")
        XCTAssertNil(above, "the link moved down")
    }
}
#endif
