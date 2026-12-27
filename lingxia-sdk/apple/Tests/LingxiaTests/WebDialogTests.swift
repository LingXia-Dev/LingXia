#if os(macOS)
import WebKit
import XCTest
@testable import lingxia

@MainActor
final class WebDialogTests: XCTestCase {
    private struct Answered: Equatable {
        let accepted: Bool
        let text: String?
    }

    @MainActor
    private final class Page {
        let view = WKWebView(frame: NSRect(x: 0, y: 0, width: 320, height: 240))
        let window: NSWindow
        var answers: [Answered] = []

        init() {
            // A sheet needs a window that is up. Off every screen, it disturbs nobody.
            let frame = view.frame.offsetBy(dx: -20_000, dy: -20_000)
            window = NSWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered,
                              defer: false)
            window.isReleasedWhenClosed = false
            window.contentView = view
            window.orderBack(nil)
        }

        func show(_ kind: WebDialog.Kind, message: String = "Leave?",
                  text: String? = nil) -> WebDialog? {
            WebDialog.show(over: view, kind: kind.rawValue, title: "login.example",
                           message: message, defaultText: text) { [self] accepted, text in
                answers.append(Answered(accepted: accepted, text: text))
            }
        }
    }

    func testADialogIsTitledWithTheHostThatAskedAndAnswersOnce() throws {
        let page = Page()
        defer { page.window.close() }
        let dialog = try XCTUnwrap(page.show(.confirm))
        XCTAssertEqual(dialog.alert.messageText, "login.example")
        XCTAssertEqual(dialog.alert.informativeText, "Leave?")
        XCTAssertEqual(page.window.sheets, [dialog.alert.window])

        dialog.alert.buttons[0].performClick(nil)
        dialog.dismiss()
        XCTAssertEqual(page.answers, [Answered(accepted: true, text: nil)])
    }

    func testAPromptAnswersWithItsText() throws {
        let page = Page()
        defer { page.window.close() }
        let dialog = try XCTUnwrap(page.show(.prompt, text: "guest"))
        dialog.alert.buttons[0].performClick(nil)
        XCTAssertEqual(page.answers, [Answered(accepted: true, text: "guest")])
    }

    func testAPromptChangesLanguageWithoutLosingTheAnswer() throws {
        let ask = L10n.askLanguage
        defer { L10n.askLanguage = ask }
        L10n.askLanguage = { "en-US" }
        let page = Page()
        defer { page.window.close() }
        let dialog = try XCTUnwrap(page.show(.prompt, text: "guest"))
        let field = try XCTUnwrap(dialog.alert.accessoryView as? NSTextField)
        field.stringValue = "edited"
        L10n.askLanguage = { "zh-CN" }
        NotificationCenter.default.post(name: Lingxia.displayLanguageDidChangeNotification, object: nil)
        XCTAssertEqual(dialog.alert.buttons.map(\.title), [L10n.string("lx_common_ok"), L10n.string("lx_common_cancel")])
        XCTAssertEqual(dialog.alert.buttons[1].keyEquivalent, "\u{1b}")
        XCTAssertTrue(page.answers.isEmpty)
        dialog.alert.buttons[0].performClick(nil)
        XCTAssertEqual(page.answers, [Answered(accepted: true, text: "edited")])
    }

    func testEveryDialogOfAPageComesDownUnanswered() throws {
        let page = Page()
        defer { page.window.close() }
        let shown = try XCTUnwrap(page.show(.confirm))
        let waiting = try XCTUnwrap(page.show(.alert))
        waiting.dismiss()
        shown.dismiss()
        XCTAssertEqual(page.answers.map(\.accepted), [false, false])
        XCTAssertTrue(page.window.sheets.isEmpty)
    }

    func testAPageOnNoScreenShowsNothing() {
        let page = Page()
        page.window.orderOut(nil)
        XCTAssertNil(page.show(.alert))
    }

    func testALongMessageLeavesTheButtonsOnTheScreen() {
        let wall = Array(repeating: "line", count: 400).joined(separator: "\n")
        XCTAssertEqual(WebDialog.shortened(wall).split(separator: "\n").count, 24)
        XCTAssertLessThan(WebDialog.shortened(String(repeating: "x", count: 9000)).count, 1600)
        XCTAssertEqual(WebDialog.shortened("Leave?"), "Leave?")
    }
}
#endif
