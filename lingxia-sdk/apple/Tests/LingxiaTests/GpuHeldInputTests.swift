import XCTest
#if os(iOS)
import UIKit
#elseif os(macOS)
import AppKit
#endif
@testable import lingxia

/// Typing behind a key that the page took, or that only the core can answer.
@MainActor
final class GpuHeldInputTests: XCTestCase {
    private final class Host: GpuImeHost {
        var sent: [[String: Any]] = []
        var replies: [(GpuFrameInputReply?) -> Void] = []
        var invalidated = 0

        func imeRequest(_ message: GpuFrameInputRequestMessage, reply: @escaping (GpuFrameInputReply?) -> Void) {
            let data = try! JSONEncoder().encode(message)
            sent.append(try! JSONSerialization.jsonObject(with: data) as! [String: Any])
            replies.append(reply)
        }
        func imeRender(rebuild: Bool) {}
        func imeNode(_ identity: String) -> GpuFrameNode? { nil }
        func imeConnected(_ editor: GpuEditorMirror) {}
        func imeDisconnected(hide: Bool) {}
        func imeInvalidated() { invalidated += 1 }
        func imeCaret(eligible: Bool, editor: GpuEditorMirror?) {}
        func imeHideKeyboard() {}

        /// The edits sent, as "editor: op op".
        var edits: [String] {
            sent.filter { $0["op"] as? String == "edit" }.map { message in
                let ops = (message["edits"] as! [[String: Any]]).map { $0["text"] as? String ?? $0["op"] as! String }
                return "\(message["identity"]!): \(ops.joined(separator: " "))"
            }
        }
    }

    private func node(_ identity: String, token: Int, text: String = "", hears: Bool = false) throws -> GpuFrameNode {
        let end = text.utf16.count
        let edit = #"{"text":"\#(text)","selection":[\#(end),\#(end)],"focused":true,"canUndo":false,"canRedo":false}"#
        let ime = #"{"keyboard":"text","secure":false,"multiline":true,"capitalize":"none","suggestions":true,"returnKey":"default","returnInsertsNewline":true,"hideOnSubmit":false}"#
        let input = """
        {"value":"","placeholder":"","secure":false,"keyboard":"text","autoFocus":true,"submitOnEnter":false,
         "enabled":true,"edit":\(edit),"editToken":\(token),"scrollOffset":[0,0],"ime":\(ime),"raiseKeyboard":true\(hears ? #","onPaste":7"# : "")}
        """
        let json = """
        {"identity":"\(identity)","tag":"textarea","testId":"","text":"","bounds":[0,0,9,9],
         "visibleBounds":[0,0,9,9],"radius":0,"order":0,"input":\(input)}
        """
        return try JSONDecoder().decode(GpuFrameNode.self, from: Data(json.utf8))
    }

    private func reply(_ token: Int, _ text: String, _ caret: Int) throws -> GpuFrameInputReply {
        let state = #"{"text":"\#(text)","selection":[\#(caret),\#(caret)],"focused":true,"canUndo":false,"canRedo":false}"#
        return try JSONDecoder().decode(
            GpuFrameInputReply.self, from: Data(#"{"token":\#(token),"state":\#(state)}"#.utf8))
    }

    /// As a key press does: at once, or in its turn.
    private func type(_ text: String, _ ime: GpuIme, code: Int = 0, repeats: Bool = false) {
        let run = { _ = ime.editor?.replace(text, composing: false) }
        if !ime.hold(key: code, repeats: repeats, run) { run() }
    }

    func testTypingWaitsForNothingUntilAKeyIsTaken() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1), ticket: ime.capture())
        type("x", ime)
        XCTAssertEqual(host.edits, ["a: x"])
    }

    func testTextThePageLeftReplacesTheTypedAndIsReadAnew() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1, text: "12"), ticket: ime.capture())
        type("x", ime)
        host.replies[0](try reply(1, "12", 2))
        XCTAssertEqual(ime.editor?.text, "12")
        XCTAssertEqual(ime.editor?.focus, 2)
        XCTAssertEqual(host.invalidated, 1)
        type("3", ime)
        host.replies[1](try reply(1, "123", 3))
        XCTAssertEqual(host.invalidated, 1, "what was typed stands")
    }

    func testReturnKeepsTheWaitingCompositionAndTheReplyCanTakeBackTheBreak() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1), ticket: ime.capture())
        ime.hold(0)
        compose("ni", ime)
        ime.returnKey()
        ime.hold(1)
        XCTAssertEqual(host.edits, ["a: ni", "a: returnKey"])
        XCTAssertEqual(ime.editor?.text, "ni\n")
        XCTAssertNil(ime.editor?.marked)
        host.replies[1](try reply(1, "ni", 2))
        XCTAssertEqual(ime.editor?.text, "ni")
        XCTAssertEqual(ime.editor?.focus, 2)
        XCTAssertEqual(host.invalidated, 1)
        ime.editor?.returnInsertsNewline = false
        ime.returnKey(shift: true)
        ime.editor?.paste("\n")
        XCTAssertEqual(host.edits.suffix(2), ["a: \n", "a: \n"])
        ime.returnKey()
        XCTAssertEqual(host.edits.last, "a: returnKey")
    }

    func testUndoAsksTheCoreWhateverStepsAreKnownHere() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1, text: "x"), ticket: ime.capture())
        type("y", ime)
        XCTAssertEqual(ime.editor?.history(undo: true), true, "at once, behind a letter still on its way")
        XCTAssertEqual(host.edits, ["a: y", "a: undo"])
        XCTAssertTrue(ime.waits, "only the core knows what it leaves")
    }

    func testCopyAndCutAskTheCoreWithNothingSelectedAndInputWaitsBehindACut() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1, text: "x"), ticket: ime.capture())
        XCTAssertEqual(ime.editor?.copy(cut: false), true)
        XCTAssertFalse(ime.waits, "a copy changes nothing")
        XCTAssertEqual(ime.editor?.copy(cut: true), true)
        XCTAssertTrue(ime.waits)
        XCTAssertEqual(host.edits, ["a: copy", "a: cut"])
        XCTAssertEqual(ime.editor?.text, "x", "the text goes once the clipboard has it")
    }

    func testSelectAllAsksTheCoreAndInputWaitsForWhereItLeads() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1, text: "ab"), ticket: ime.capture())
        XCTAssertEqual(ime.editor?.selectAll(), true)
        XCTAssertTrue(ime.waits)
        XCTAssertEqual(host.edits, ["a: selectAll"])
        XCTAssertEqual(ime.editor?.anchor, 2, "the page may take it")
    }

    func testAPasteNamesWhatIsTooLargeToBring() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        let large = String(repeating: "t", count: GpuFrameInputLimits.clipboardBytes + 1)
        for (text, html, omitted) in [("a", large, ["html"]), (large, "<b>", ["text"]), (large, large, ["text", "html"])] {
            ime.presented(try node("a", token: host.sent.count + 1, hears: true), ticket: ime.capture())
            XCTAssertTrue(ime.paste(text, html: html, plain: false))
            let sent = try XCTUnwrap(host.sent.last)
            XCTAssertEqual(sent["omitted"] as? [String], omitted)
            XCTAssertEqual(sent["text"] as? String, omitted.contains("text") ? "" : text)
            XCTAssertEqual(sent["html"] as? String, omitted.contains("html") ? nil : html)
        }
    }

    func testAPasteWithoutTextLeavesWhatIsSelected() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1, text: "abc"), ticket: ime.capture())
        ime.editor?.setSelection(0, 3)
        let sent = host.edits.count
        for empty in [nil, ""] { XCTAssertEqual(ime.editor?.paste(empty), false) }
        XCTAssertEqual(ime.editor?.text, "abc")
        XCTAssertEqual(host.edits.count, sent)
        XCTAssertEqual(ime.editor?.paste("x"), true)
        XCTAssertEqual(ime.editor?.text, "x")
    }

    func testHtmlComesBackFromTheClipboardAsItWent() {
        for html in ["<b>a</b>", "<b>\u{4F60}</b>"] { XCTAssertEqual(GpuClipboardHtml.read(GpuClipboardHtml.written(html)), html) }
    }

    func testADeletionGoesToTheCoreWithNothingLeftToDelete() throws {
        for forward in [false, true] {
            let host = Host()
            let ime = GpuIme(host: host)
            ime.presented(try node("a", token: 1, text: "x"), ticket: ime.capture())
            if forward { ime.editor?.setSelection(0, 0) }
            for _ in 0..<2 { XCTAssertEqual(ime.editor?.deleteKey(forward: forward), true) }
            XCTAssertEqual(host.edits.suffix(2), ["a: deleteSurrounding", "a: deleteSurrounding"])
            XCTAssertEqual(ime.editor?.text, "")
            XCTAssertFalse(ime.waits, "letters go on")
            XCTAssertEqual(ime.editor?.replace("n", cursor: forward ? 1 : 0, composing: true), true)
            XCTAssertEqual(ime.editor?.deleteKey(forward: forward), false, "a composition keeps its keys")
        }
    }

    func testADeletionIsCountedFromTheCaretAndASelectionGoesAsItIs() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        let family = "\u{1F468}\u{200D}\u{1F469}"
        ime.presented(try node("a", token: 1, text: "ab\(family)"), ticket: ime.capture())
        let last = { () -> [[String: Any]] in host.sent.last?["edits"] as? [[String: Any]] ?? [] }
        ime.editor?.deleteKey(forward: false)
        XCTAssertEqual(last().map { $0["op"] as? String }, ["deleteSurrounding"], "no offset")
        XCTAssertEqual(last()[0]["before"] as? Int, 3)
        XCTAssertEqual(last()[0]["codePoints"] as? Bool, true)
        ime.editor?.setSelection(0, 0)
        ime.editor?.deleteKey(forward: true)
        XCTAssertEqual(last().map { $0["op"] as? String }, ["deleteSurrounding"])
        XCTAssertEqual(last()[0]["before"] as? Int, 0)
        XCTAssertEqual(last()[0]["after"] as? Int, 1)
        XCTAssertEqual(ime.editor?.text, "b")
        for forward in [false, true] {
            ime.editor?.replace("cd", composing: false)
            ime.editor?.setSelection(0, 2)
            ime.editor?.deleteKey(forward: forward)
            XCTAssertEqual(last().map { $0["op"] as? String }, ["replace"])
            XCTAssertEqual(last()[0]["text"] as? String, "")
            XCTAssertEqual(ime.editor?.text, "b")
        }
    }

    func testTypingBehindATakenKeyGoesInOrderToTheEditorTheResultFocuses() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1), ticket: ime.capture())
        ime.hold(0)
        for letter in ["a", "b", "c"] { type(letter, ime) }
        XCTAssertEqual(host.edits, [])
        ime.presented(try node("b", token: 2), ticket: ime.capture())
        XCTAssertEqual(host.edits, [], "the core says when the result is on screen")
        ime.hold(1)
        XCTAssertEqual(host.edits, ["b: a", "b: b", "b: c"])
        XCTAssertEqual(ime.editor?.text, "abc")
    }

    /// As an input method composes: `setMarkedText`, then the text it settles on.
    private func compose(_ text: String, _ ime: GpuIme) {
        let run = { _ = ime.editor?.replace(text, composing: true) }
        if !ime.hold(text: run, composing: true, elsewhere: { [self] in type(text, ime) }) { run() }
    }

    func testACompositionGoesOnInItsOwnEditorAndLeavesItsLettersInAnother() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1), ticket: ime.capture())
        ime.hold(0)
        for text in ["n", "ni"] { compose(text, ime) }
        ime.hold(1)
        XCTAssertEqual(host.edits, ["a: ni"])
        XCTAssertNotNil(ime.editor?.marked)

        ime.hold(0)
        for text in ["h", "ha"] { compose(text, ime) }
        ime.presented(try node("b", token: 2), ticket: ime.capture())
        ime.hold(1)
        XCTAssertEqual(host.edits, ["a: ni", "b: ha"])
        XCTAssertNil(ime.editor?.marked)

        ime.hold(0)
        compose("hao", ime)
        XCTAssertTrue(ime.hold(text: { [self] in type("好", ime) }))
        ime.presented(try node("c", token: 3), ticket: ime.capture())
        ime.hold(1)
        XCTAssertEqual(host.edits.last, "c: 好", "what it settled on replaces the letters")
        XCTAssertEqual(host.edits.count, 3)
    }

    func testAChangeOfTheSelectionStaysWithTheTextItWasMadeIn() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1), ticket: ime.capture())
        ime.hold(0)
        XCTAssertTrue(ime.hold(own: true) { _ = ime.editor?.select(0, 0) })
        ime.presented(try node("b", token: 2), ticket: ime.capture())
        ime.hold(1)
        XCTAssertEqual(host.edits, [])
    }

    func testTextIsDroppedWithoutAnEditorAndWithThePage() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1), ticket: ime.capture())
        ime.hold(0)
        type("x", ime)
        ime.presented(nil, ticket: ime.capture())
        ime.hold(1)
        ime.presented(try node("b", token: 2), ticket: ime.capture())
        XCTAssertEqual(host.edits, [])
        ime.hold(0)
        type("y", ime)
        ime.hold(2)
        ime.hold(0)
        type("z", ime)
        ime.reset()
        ime.presented(try node("c", token: 3), ticket: ime.capture())
        XCTAssertEqual(host.edits, [])
    }

    func testAHeldKeyWaitsOnceAndLettingGoEndsIt() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1), ticket: ime.capture())
        ime.hold(0)
        for _ in 0..<5 { type("r", ime, code: 36, repeats: true) }
        ime.hold(1)
        XCTAssertEqual(host.edits, ["a: r"])
        ime.hold(0)
        type("r", ime, code: 36, repeats: true)
        type("x", ime)
        ime.keyUp(36)
        ime.hold(1)
        XCTAssertEqual(host.edits, ["a: r", "a: x"])
    }

    func testReleaseFollowsTheFirstDownAndOtherInputEvenAfterBlur() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1), ticket: ime.capture())
        ime.hold(0)
        var seen: [String] = []
        XCTAssertTrue(ime.hold(key: 49, repeats: false) { seen.append("down") })
        type(" ", ime, code: 49, repeats: true)
        XCTAssertTrue(ime.hold { seen.append("other") })
        ime.keyUp(49) { seen.append("up") }
        XCTAssertTrue(seen.isEmpty)
        ime.hold(1)
        XCTAssertEqual(host.edits, [])
        XCTAssertEqual(seen, ["down", "other", "up"])
        ime.hold(0)
        ime.keyUp(49) { seen.append("released after blur") }
        ime.presented(nil, ticket: ime.capture())
        ime.hold(1)
        XCTAssertEqual(seen.last, "released after blur")
    }

    func testReleaseDuringReplayStaysBehindAlreadyQueuedInput() {
        let ime = GpuIme(host: Host())
        ime.hold(0)
        var seen: [String] = []
        XCTAssertTrue(ime.hold(key: 49, repeats: false) {
            ime.keyUp(49) { seen.append("up") }
            seen.append("down")
        })
        XCTAssertTrue(ime.hold { seen.append("other") })
        ime.hold(1)
        XCTAssertEqual(seen, ["down", "other", "up"])
    }

    func testWithoutAnEditorARepeatIsDroppedAndAFreshPressGoesOn() throws {
        let ime = GpuIme(host: Host())
        ime.presented(try node("a", token: 1), ticket: ime.capture())
        var pressed: [String] = []
        ime.hold(0)
        XCTAssertTrue(ime.hold(key: 36, repeats: true) { pressed.append("enter") })
        XCTAssertTrue(ime.hold(key: 48, repeats: false) { pressed.append("tab") })
        ime.presented(nil, ticket: ime.capture())
        ime.hold(1)
        XCTAssertEqual(pressed, ["tab"])
    }

    func testAKeyThePageLetPassRunsAheadOfWhatWaits() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1), ticket: ime.capture())
        ime.hold(0)
        ime.offered { _ = ime.editor?.replace("k", composing: false) }
        type("x", ime)
        ime.keyLeft()
        ime.hold(1)
        XCTAssertEqual(host.edits, ["a: k", "a: x"])
    }

    func testALetterBehindACaretKeyWaitsForWhereTheCoreMovedTheCaret() throws {
        let host = Host()
        let ime = GpuIme(host: host)
        ime.presented(try node("a", token: 1), ticket: ime.capture())
        type("one", ime)
        ime.editor?.move([.move(unit: "line", toward: "back", act: "move")])
        type("x", ime)
        XCTAssertEqual(host.edits, ["a: one", "a: move"])
        host.replies[0](try reply(1, "one", 3))
        XCTAssertEqual(host.edits.count, 2)
        host.replies[1](try reply(1, "one", 0))
        XCTAssertEqual(host.edits, ["a: one", "a: move", "a: x"])
        XCTAssertEqual(ime.editor?.text, "xone")
    }

    func testOnlyAKeyWithACharacterTypes() {
        for text in ["a", "é", " ", "你", "\u{1f600}"] { XCTAssertTrue(GpuKeyRules.types(text), text) }
        // Backspace, Delete, Return, Tab, Escape, an arrow and a key with nothing on it.
        for key in ["\u{8}", "\u{7f}", "\r", "\t", "\u{1b}", "UIKeyInputUpArrow", ""] {
            XCTAssertFalse(GpuKeyRules.types(key), key.debugDescription)
        }
    }

    func testAHeldArrowRepeatsUntilItIsLetGo() {
        let (right, letter, shift) = (0x4F, 0x04, 0xE1)
        XCTAssertTrue(GpuKeyRules.ends(repeat: right, modified: false, released: right))
        XCTAssertFalse(GpuKeyRules.ends(repeat: right, modified: false, released: letter))
        XCTAssertFalse(GpuKeyRules.ends(repeat: right, modified: false, released: shift))
        XCTAssertTrue(GpuKeyRules.ends(repeat: right, modified: true, released: shift), "it would go on selecting")
    }

    #if os(iOS)
    func testHardwareSpaceLeavesCompositionAndLayoutTextAlone() {
        XCTAssertTrue(GpuPageView.physicalSpace(.keyboardSpacebar, characters: " ", marked: false))
        XCTAssertFalse(GpuPageView.physicalSpace(.keyboardSpacebar, characters: " ", marked: true))
        XCTAssertFalse(GpuPageView.physicalSpace(.keyboardSpacebar, characters: "　", marked: false))
        XCTAssertFalse(GpuPageView.physicalSpace(.keyboardA, characters: " ", marked: false))
    }

    private final class SpaceKey: UIKey {
        override var keyCode: UIKeyboardHIDUsage { .keyboardSpacebar }
        override var characters: String { " " }
        override var modifierFlags: UIKeyModifierFlags { [] }
    }
    private final class SpacePress: UIPress {
        override var key: UIKey? { SpaceKey() }
    }

    func testASpaceBehindWaitingLettersStaysWithTheInputMethodUnlessTheEditorListsIt() throws {
        for listed in [false, true] {
            let page = GpuPageView(token: -1), press = SpacePress()
            page.ime.presented(try node("a", token: 1), ticket: page.ime.capture())
            page.typing = { true }
            page.heldSpace = { _, _, _ in listed }
            page.ime.hold(0)
            compose("ni", page.ime)
            XCTAssertEqual(page.pressesToPage([press]).isEmpty, listed)
            XCTAssertEqual(page.spacePress != nil, listed, "only a press the page has is released to it")
        }
    }

    func testCancellationWithoutAKeyStillReleasesTheSamePress() {
        let page = GpuPageView(token: -1)
        let space = UIPress()
        var phases: [UInt8] = []
        page.heldSpace = { phase, _, _ in phases.append(phase); return false }
        page.spacePress = ObjectIdentifier(space)
        page.ime.hold(0)
        page.keysUp([UIPress()])
        XCTAssertNotNil(page.spacePress)
        page.keysUp([space])
        XCTAssertTrue(phases.isEmpty)
        page.ime.hold(1)
        page.keysUp([space])
        XCTAssertEqual(phases, [1])
    }

    func testOnlyTheMouseUsesTheThirdButtonOfTheEvent() {
        let third = UIEvent.ButtonMask(rawValue: 4)
        XCTAssertTrue(GpuPageView.middlePress(.indirectPointer, buttons: third))
        XCTAssertFalse(GpuPageView.middlePress(.indirectPointer, buttons: [.primary, .secondary]))
        XCTAssertFalse(GpuPageView.middlePress(.pencil, buttons: third))
        XCTAssertFalse(GpuPageView.middlePress(.direct, buttons: third))
    }
    #endif

    #if os(macOS)
    func testOnlyThePhysicalPlainSpaceIsOfferedBeforeEditing() throws {
        let page = GpuPageView(token: -1)
        page.ime.presented(try node("a", token: 1), ticket: page.ime.capture())
        var offers: [UInt8] = []
        page.heldSpace = { _, _, flags in offers.append(flags); return true }
        let selection = NSRange(location: NSNotFound, length: 0)
        page.pressing = try XCTUnwrap(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: .shift, timestamp: 0, windowNumber: 0, context: nil,
            characters: " ", charactersIgnoringModifiers: " ", isARepeat: false, keyCode: 49))
        page.insertText(" ", replacementRange: selection)
        XCTAssertEqual(page.ime.editor?.text, "")
        page.insertText("　", replacementRange: selection)
        page.setMarkedText("x", selectedRange: NSRange(location: 1, length: 0), replacementRange: selection)
        page.insertText(" ", replacementRange: selection)
        page.pressing = nil
        page.insertText(" ", replacementRange: selection)
        XCTAssertEqual(offers, [1])
        XCTAssertEqual(page.ime.editor?.text, "　  ")
    }

    func testTakenSpaceRepeatsWithNewModifiersAndReleasesOnceAfterBlur() throws {
        let page = GpuPageView(token: -1)
        page.ime.presented(try node("a", token: 1), ticket: page.ime.capture())
        var events: [String] = []
        page.heldSpace = { phase, repeats, flags in
            events.append("\(phase) \(repeats) \(flags)")
            return phase == 0
        }
        func event(_ type: NSEvent.EventType, repeatKey: Bool = false) throws -> NSEvent {
            try XCTUnwrap(NSEvent.keyEvent(
                with: type, location: .zero, modifierFlags: repeatKey ? [.command, .control] : [],
                timestamp: 0, windowNumber: 0, context: nil, characters: " ",
                charactersIgnoringModifiers: " ", isARepeat: repeatKey, keyCode: 49))
        }
        page.pressing = try event(.keyDown)
        page.insertText(" ", replacementRange: NSRange(location: NSNotFound, length: 0))
        page.pressing = nil
        page.keyDown(with: try event(.keyDown, repeatKey: true))
        page.ime.presented(nil, ticket: page.ime.capture())
        let up = try event(.keyUp)
        page.keyUp(with: up)
        page.keyUp(with: up)
        XCTAssertEqual(events, ["0 false 0", "0 true 12", "1 false 0"])
    }

    func testARangeThatWaitedIsNotTheNextEditors() throws {
        let page = GpuPageView(token: -1)
        page.ime.presented(try node("a", token: 1, text: "abc"), ticket: page.ime.capture())
        page.ime.hold(0)
        page.insertText("é", replacementRange: NSRange(location: 0, length: 1))
        page.ime.presented(try node("b", token: 2, text: "xyz"), ticket: page.ime.capture())
        page.ime.hold(1)
        XCTAssertEqual(page.ime.editor?.text, "xyzé")

        page.ime.presented(try node("c", token: 3, text: "abc"), ticket: page.ime.capture())
        page.ime.hold(0)
        page.insertText("é", replacementRange: NSRange(location: 0, length: 1))
        page.ime.hold(1)
        XCTAssertEqual(page.ime.editor?.text, "ébc")
    }

    private final class Next: NSResponder {
        var keys: [UInt16] = []
        var buttons: [Int] = []
        override func otherMouseDown(with event: NSEvent) { buttons.append(event.buttonNumber) }
        override func otherMouseDragged(with event: NSEvent) { buttons.append(event.buttonNumber) }
        override func otherMouseUp(with event: NSEvent) { buttons.append(event.buttonNumber) }
        override func keyDown(with event: NSEvent) { keys.append(event.keyCode) }
    }

    func testMouseButtonsThePageHasNoUseForGoOnToTheNextResponder() throws {
        let page = GpuPageView(token: -1), next = Next()
        page.nextResponder = next
        for number: Int64 in [2, 3, 4] {
            func event(_ type: CGEventType) throws -> NSEvent {
                let mouse = try XCTUnwrap(CGEvent(mouseEventSource: nil, mouseType: type,
                                                  mouseCursorPosition: .zero, mouseButton: .center))
                mouse.setIntegerValueField(.mouseEventButtonNumber, value: number)
                return try XCTUnwrap(NSEvent(cgEvent: mouse))
            }
            page.otherMouseDown(with: try event(.otherMouseDown))
            page.otherMouseDragged(with: try event(.otherMouseDragged))
            page.otherMouseUp(with: try event(.otherMouseUp))
        }
        XCTAssertEqual(next.buttons, [2, 2, 2, 3, 3, 3, 4, 4, 4])
    }

    func testAMiddlePressEndsWhenTheSystemNoLongerHoldsItAndAutomationsAtTheNextPress() {
        var press = GpuMiddlePress()
        press.began(injected: false)
        XCTAssertFalse(press.lost(buttons: 0b101))
        XCTAssertFalse(press.yielded(), "a person's drag keeps out the other button")
        XCTAssertTrue(press.lost(buttons: 0b001), "the left button may drag again")
        XCTAssertFalse(press.down)
        XCTAssertFalse(press.lost(buttons: 0))
        press.began(injected: true)
        XCTAssertFalse(press.lost(buttons: 0))
        XCTAssertTrue(press.yielded())
        XCTAssertFalse(press.down)
        XCTAssertFalse(press.yielded())
    }

    func testATabThePageLetPassLeavesThePageWhereNothingElseTakesIt() throws {
        let page = GpuPageView(token: -1), next = Next()
        page.nextResponder = next
        page.ime.presented(try node("a", token: 1), ticket: page.ime.capture())
        page.offerEditorKey = { _, _ in true }
        let tab = try XCTUnwrap(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil,
            characters: "\t", charactersIgnoringModifiers: "\t", isARepeat: false, keyCode: 48))
        page.press(tab)
        XCTAssertEqual(next.keys, [], "the page has it")
        page.ime.keyLeft()
        XCTAssertEqual(next.keys, [48])
        XCTAssertNil(page.ime.editor)
    }

    func testTheEditMenuOffersUndoAsTheFieldOrElseThePageDoes() throws {
        let page = GpuPageView(token: -1)
        let undo = NSMenuItem(title: "", action: #selector(GpuPageView.undo(_:)), keyEquivalent: "z")
        page.bindsKey = { _ in false }
        XCTAssertFalse(page.validateMenuItem(undo))
        page.bindsKey = { $0 == GpuPageView.historyChord(undo: true) }
        XCTAssertTrue(page.validateMenuItem(undo))
        page.ime.presented(try node("a", token: 1), ticket: page.ime.capture())
        XCTAssertFalse(page.validateMenuItem(undo), "the field has no step, and undo is the field's")
    }

    func testTheEditMenuOffersCopyAndCutWithTextSelected() throws {
        let page = GpuPageView(token: -1)
        let items = [#selector(GpuPageView.copy(_:)), #selector(GpuPageView.cut(_:))].map { NSMenuItem(title: "", action: $0, keyEquivalent: "") }
        page.ime.presented(try node("a", token: 1, text: "ab"), ticket: page.ime.capture())
        XCTAssertEqual(items.map(page.validateMenuItem), [false, false])
        page.ime.editor?.setSelection(0, 2)
        XCTAssertEqual(items.map(page.validateMenuItem), [true, true])
    }

    func testAnEditingCommandIsThePagesBeforeAMenuEntryCanSwallowIt() throws {
        let page = GpuPageView(token: -1)
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 9, height: 9), styleMask: [], backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.contentView = page
        XCTAssertTrue(window.makeFirstResponder(page))
        let press = try XCTUnwrap(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: .command, timestamp: 0, windowNumber: 0, context: nil,
            characters: "z", charactersIgnoringModifiers: "z", isARepeat: false, keyCode: 6))
        page.bindsKey = { _ in false }
        XCTAssertFalse(page.performKeyEquivalent(with: press), "nothing here undoes")
        page.offerEditorKey = { _, _ in false }
        page.ime.presented(try node("a", token: 1), ticket: page.ime.capture())
        XCTAssertTrue(page.performKeyEquivalent(with: press))
        XCTAssertEqual(page.ime.editor?.awaitingCore, true)
        page.ime.presented(try node("b", token: 2), ticket: page.ime.capture())
        let cut = try XCTUnwrap(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: .command, timestamp: 0, windowNumber: 0, context: nil,
            characters: "x", charactersIgnoringModifiers: "x", isARepeat: false, keyCode: 7))
        XCTAssertTrue(page.performKeyEquivalent(with: cut), "with nothing selected as well")
        XCTAssertEqual(page.ime.editor?.awaitingCore, true)
    }

    func testTheTextSystemsCaretCommandsAreTheCoresMoves() {
        let sent = { (selector: Selector) in
            GpuPageView.moves[selector]?.map { edit -> String in
                guard case .move(let unit, let toward, let act) = edit else { return "?" }
                return "\(unit) \(toward) \(act)"
            }
        }
        XCTAssertEqual(sent(#selector(NSResponder.moveUp(_:))), ["line back move"])
        XCTAssertEqual(sent(#selector(NSResponder.moveDownAndModifySelection(_:))), ["line forward extend"])
        XCTAssertEqual(sent(#selector(NSResponder.moveWordLeft(_:))), ["word left move"])
        XCTAssertEqual(sent(#selector(NSResponder.moveToRightEndOfLine(_:))), ["lineEdge right move"])
        XCTAssertEqual(sent(#selector(NSResponder.moveToEndOfDocument(_:))), ["text forward move"])
        XCTAssertEqual(sent(#selector(NSResponder.deleteWordBackward(_:))), ["word back delete"])
        XCTAssertEqual(sent(#selector(NSResponder.deleteToBeginningOfLine(_:))), ["lineEdge back delete"])
        XCTAssertNil(sent(#selector(NSResponder.pageDown(_:))))
    }
    #endif
}
