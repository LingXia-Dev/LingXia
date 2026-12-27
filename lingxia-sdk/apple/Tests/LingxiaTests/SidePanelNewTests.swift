#if os(macOS)
import AppKit
import XCTest
@testable import lingxia

/// What opens in the side panel is new there unless the panel shows it at that moment.
@MainActor
final class SidePanelNewTests: XCTestCase {
    func testOnlyWhatThePanelShowsIsNothingNew() {
        let workspace = WorkspaceManager()
        XCTAssertFalse(workspace.isPanelVisible(id: "notes"), "never opened")
        for id in ["notes", "chat"] {
            _ = workspace.registerPanel(PanelConfig(id: id, position: .right))
        }
        XCTAssertFalse(workspace.isPanelVisible(id: "notes"), "its page came, the layout did not")
        workspace.showPanel(id: "notes", animated: false)
        XCTAssertTrue(workspace.isPanelVisible(id: "notes"))
        workspace.hidePanel(id: "notes", animated: false)
        workspace.showPanel(id: "chat", animated: false)
        XCTAssertFalse(workspace.isPanelVisible(id: "notes"), "behind another tab of the panel")
        XCTAssertTrue(workspace.isPanelVisible(id: "chat"))
    }
}
#endif
