#if os(macOS)
import WebKit
import XCTest
@testable import lingxia

@MainActor
final class WebDialogTests: XCTestCase {
    private struct Answered: Equatable {
        let accepted: Bool
        let text: String?
        var password: String?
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
                           message: message, defaultText: text) { [self] accepted, text, password in
                answers.append(Answered(accepted: accepted, text: text, password: password))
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

    func testALoginAnswersWithTheNameAndThePassword() throws {
        let page = Page()
        defer { page.window.close() }
        let dialog = try XCTUnwrap(page.show(
            .login, message: "lx_browser_ask_login_elsewhere\nlx_browser_login_unprotected"))
        let fields = try XCTUnwrap(dialog.alert.accessoryView?.subviews as? [NSTextField])
        XCTAssertEqual(fields.count, 2)
        XCTAssertTrue(fields[1] is NSSecureTextField)
        XCTAssertEqual(
            dialog.alert.informativeText,
            L10n.string("lx_browser_ask_login_elsewhere") + "\n\n" + L10n.string("lx_browser_login_unprotected"))
        fields[0].stringValue = "guest"
        fields[1].stringValue = "secret"
        dialog.alert.buttons[0].performClick(nil)
        XCTAssertEqual(page.answers, [Answered(accepted: true, text: "guest", password: "secret")])
    }

    func testAFormIsSentAgainOnlyOnThePersonsWord() throws {
        let page = Page()
        defer { page.window.close() }
        for (button, word) in [(0, true), (1, false)] {
            page.answers = []
            let dialog = try XCTUnwrap(page.show(.sendAgain, message: "lx_browser_ask_send_again"))
            XCTAssertEqual(dialog.alert.informativeText, L10n.string("lx_browser_ask_send_again"))
            XCTAssertEqual(dialog.alert.buttons.map(\.title),
                           [L10n.string("lx_browser_send_again"), L10n.string("lx_common_cancel")])
            dialog.alert.buttons[button].performClick(nil)
            XCTAssertEqual(page.answers.map(\.accepted), [word])
        }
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

    func testALoginWaitsUntilItsPageIsOnTheScreen() async throws {
        let page = Page()
        defer { page.window.close() }
        let view = InputReportingWebView(frame: page.view.frame)
        var answers: [Bool] = []
        func ask(_ kind: WebDialog.Kind) -> NSObject? {
            WebDialog.ask(over: view, kind: kind.rawValue, title: "https://login.example",
                          message: "lx_browser_ask_login", defaultText: nil) { accepted, _, _ in
                answers.append(accepted)
            }
        }
        XCTAssertNil(ask(.confirm), "its page stands still until it is answered")

        let taken = try XCTUnwrap(ask(.login))
        taken.perform(NSSelectorFromString("dismiss"))
        let waiting = try XCTUnwrap(ask(.login))
        XCTAssertTrue(page.window.sheets.isEmpty)
        // A dialog thrown away answers a moment later.
        try await Task.sleep(nanoseconds: 100_000_000)
        XCTAssertEqual(answers, [], "nobody has answered yet")

        page.view.addSubview(view)
        XCTAssertEqual(page.window.sheets.count, 1)
        waiting.perform(NSSelectorFromString("dismiss"))
        XCTAssertEqual(answers, [false])
        XCTAssertTrue(page.window.sheets.isEmpty)
    }

    func testALongMessageLeavesTheButtonsOnTheScreen() {
        let wall = Array(repeating: "line", count: 400).joined(separator: "\n")
        XCTAssertEqual(WebDialog.shortened(wall).split(separator: "\n").count, 24)
        XCTAssertLessThan(WebDialog.shortened(String(repeating: "x", count: 9000)).count, 1600)
        XCTAssertEqual(WebDialog.shortened("Leave?"), "Leave?")
    }
}
#endif
