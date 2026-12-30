#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

@MainActor
final class TerminalPaneLifetimeTests: XCTestCase {
    private func firstPane(in view: NSView) -> LingXiaTerminalPaneView? {
        if let pane = view as? LingXiaTerminalPaneView { return pane }
        for child in view.subviews {
            if let pane = firstPane(in: child) { return pane }
        }
        return nil
    }

    func testClosingLastPaneReleasesItWhileWorkspaceLives() async throws {
        let workspace = LingXiaTerminalWorkspaceView(surfaceID: UUID().uuidString)
        var requestedClose = false
        workspace.onRequestClosePanel = { requestedClose = true }
        weak var closed: LingXiaTerminalPaneView?
        try autoreleasepool {
            let pane = try XCTUnwrap(firstPane(in: workspace))
            closed = pane
            pane.onCloseRequested?(pane.paneID)
        }
        XCTAssertTrue(requestedClose)
        XCTAssertNil(firstPane(in: workspace))
        // AppKit can retain a removed layer until the next display transaction.
        for _ in 0..<100 where closed != nil {
            try await Task.sleep(nanoseconds: 20_000_000)
        }
        XCTAssertNil(closed)
    }
}
#endif
