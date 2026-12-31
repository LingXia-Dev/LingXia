import Foundation

/// The platform half of a GPU page's input method: requests to the core, and what the
/// view must do when an editor connects, changes or goes away.
@MainActor
protocol GpuImeHost: AnyObject {
    func imeRequest(_ message: GpuFrameInputRequestMessage, reply: @escaping (GpuFrameInputReply?) -> Void)
    /// Present again: `rebuild` reruns the View, otherwise only redraws.
    func imeRender(rebuild: Bool)
    /// The presented node `identity`, for the editor a NEXT/PREVIOUS action moved to.
    func imeNode(_ identity: String) -> GpuFrameNode?
    /// An editor connected: take keyboard focus.
    func imeConnected(_ editor: GpuEditorMirror)
    /// The connected editor went away; `hide` when the keyboard should go with it.
    func imeDisconnected(hide: Bool)
    /// The editor's text or selection changed outside the platform's own edits.
    func imeInvalidated()
    func imeCaret(eligible: Bool, editor: GpuEditorMirror?)
    /// A submit asked for the on-screen keyboard to go; the editor stays focused.
    func imeHideKeyboard()
}

/// The main-thread mirror of a connected editor. The core's editor stays authoritative:
/// edits apply here at once, go to the core in batches, and its acknowledged state wins.
@MainActor
final class GpuEditorMirror {
    typealias Edit = GpuFrameInputEditMessage
    private static let maxBytes = GpuFrameInputLimits.editorTextBytes
    private static let maxPendingBytes = GpuFrameInputLimits.inputRequestBytes
    private static let maxEdits = GpuFrameInputLimits.inputBatchEdits
    /// A request's envelope per edit, beyond the edit itself.
    private static let editOverhead = 64

    let identity: String
    let token: UInt64
    private let send: (UInt64, [Edit]) -> Void
    private let notify: () -> Void
    private(set) var text = ""
    private(set) var anchor = 0
    private(set) var focus = 0
    private(set) var composeStart = -1
    private(set) var composeEnd = -1
    private var depth = 0
    private var queuedBytes = 0
    private var pendingBytes = 0
    private(set) var closed = false
    /// A caret key, undo, redo, cut, select all or heard paste is out: only the core knows what it leaves. Input
    /// waits for the answer in `GpuIme`.
    private(set) var awaitingCore = false
    private var undoable = false
    private var redoable = false
    /// The page's `canCopy`, for the copy and the cut it hears.
    private var copyable: Bool?
    private var cuttable: Bool?
    private var queued: [Edit] = []
    /// Sent revisions not yet acknowledged, with their byte cost.
    private var pending: [(revision: UInt64, bytes: Int)] = []
    private(set) var revision: UInt64 = 0
    var multiline = false
    var secure = false
    var returnInsertsNewline = false
    /// `maxLength` in UTF-16 units like the core, or -1; inserts are cut to fit.
    var maxLength = -1

    init?(identity: String, token: UInt64, state: GpuFrameEditorState,
          send: @escaping (UInt64, [Edit]) -> Void, changed: @escaping () -> Void) {
        self.identity = identity
        self.token = token
        self.send = send
        self.notify = changed
        guard install(state) else { return nil }
    }

    private var utf16: NSString { text as NSString }
    var length: Int { utf16.length }
    var selection: NSRange { NSRange(location: min(anchor, focus), length: abs(anchor - focus)) }
    var marked: NSRange? {
        composeStart >= 0 ? NSRange(location: composeStart, length: composeEnd - composeStart) : nil
    }
    func substring(_ range: NSRange) -> String {
        let clamped = NSIntersectionRange(range, NSRange(location: 0, length: length))
        return utf16.substring(with: clamped)
    }

    @discardableResult
    private func install(_ state: GpuFrameEditorState) -> Bool {
        let value = state.text
        let ns = value as NSString
        let anchor = state.selection.count >= 2 ? Int(state.selection[0]) : 0
        let focus = state.selection.count >= 2 ? Int(state.selection[1]) : 0
        let composing = (state.composition?.count ?? 0) >= 2
        let start = composing ? Int(state.composition![0]) : -1
        let end = composing ? Int(state.composition![1]) : -1
        guard Self.valid(value), Self.boundary(ns, anchor), Self.boundary(ns, focus),
              start == -1 || (Self.boundary(ns, start) && Self.boundary(ns, end) && start < end)
        else { return false }
        text = value
        self.anchor = anchor
        self.focus = focus
        composeStart = start
        composeEnd = end
        undoable = state.canUndo
        redoable = state.canRedo
        copyable = state.canCopy
        cuttable = state.canCut
        return true
    }

    var settled: Bool { !closed && depth == 0 && queued.isEmpty && pending.isEmpty }
    var canUndo: Bool { settled && undoable }
    var canRedo: Bool { settled && redoable }
    /// Whether the menus offer Copy, and Cut where the text can change.
    var canCopy: Bool { !secure && (copyable ?? (anchor != focus)) }
    var canCut: Bool { !secure && (cuttable ?? (anchor != focus)) }

    /// The core answered revision `acknowledged`; true when the platform must resync
    /// its view of the text (after undo or redo, or when the page left another text).
    func acknowledge(_ acknowledged: UInt64, state: GpuFrameEditorState?) -> Bool {
        guard !closed, pending.contains(where: { $0.revision == acknowledged }) else { return false }
        for entry in pending where entry.revision <= acknowledged { pendingBytes -= entry.bytes }
        pending.removeAll { $0.revision <= acknowledged }
        guard acknowledged == revision, queued.isEmpty else { return false }
        let (awaited, typed) = (awaitingCore, text)
        awaitingCore = false
        guard let state, install(state) else { return false }
        notify()
        return awaited || text != typed
    }

    /// A presented frame's state, taken only when nothing was edited since `captured`.
    func acceptFrame(_ captured: UInt64, state: GpuFrameEditorState?) {
        if !closed, captured == revision, pending.isEmpty, queued.isEmpty, let state, install(state) {
            notify()
        }
    }

    func close() {
        closed = true
        queued = []
        pending = []
        pendingBytes = 0
        queuedBytes = 0
        depth = 0
        awaitingCore = false
    }

    func beginBatch() -> Bool {
        if closed || awaitingCore || depth >= Self.maxEdits { return false }
        depth += 1
        return true
    }

    func endBatch() {
        guard !closed, depth > 0 else { return }
        depth -= 1
        if depth == 0 { flush() }
    }

    private func reserve(_ edits: [Edit], unseen: Bool = false) -> Bool {
        if closed || (awaitingCore && !unseen) || queued.count + edits.count > Self.maxEdits
            || pending.count >= Self.maxEdits { return false }
        let encoder = JSONEncoder()
        var bytes = 0
        for edit in edits {
            guard let data = try? encoder.encode(edit) else { return false }
            bytes += data.count + Self.editOverhead
        }
        if pendingBytes + queuedBytes + bytes > Self.maxPendingBytes { return false }
        queued.append(contentsOf: edits)
        queuedBytes += bytes
        return true
    }

    private func changed() {
        if depth == 0 { flush() }
    }

    private func flush() {
        if queued.isEmpty { return }
        let edits = queued
        let bytes = queuedBytes
        queued = []
        queuedBytes = 0
        revision += 1
        pending.append((revision, bytes))
        pendingBytes += bytes
        send(revision, edits)
        notify()
    }

    static func boundary(_ value: NSString, _ offset: Int) -> Bool {
        guard offset >= 0, offset <= value.length else { return false }
        guard offset > 0, offset < value.length else { return true }
        return !(UTF16.isLeadSurrogate(value.character(at: offset - 1))
            && UTF16.isTrailSurrogate(value.character(at: offset)))
    }

    static func valid(_ value: String) -> Bool { value.utf8.count <= maxBytes }

    /// Replace the composition (or the selection, for `key` input) with `value`; the caret
    /// lands as Android's `commitText` cursor says: past the text for 1.
    @discardableResult
    func replace(_ value: String, cursor: Int = 1, composing: Bool, key: Bool = false) -> Bool {
        let replacement = Edit.replace(text: value, cursor: Int64(cursor), composing: composing)
        let edits = key && composeStart >= 0 ? [Edit.finishComposition, replacement] : [replacement]
        return insert(value, cursor: cursor, composing: composing, key: key, edits: edits)
    }

    func returnKey(shift: Bool = false) {
        if shift {
            if multiline { replace("\n", composing: false, key: true) }
            return
        }
        if returnInsertsNewline {
            _ = insert("\n", cursor: 1, composing: false, key: true, edits: [.returnKey])
        } else {
            guard reserve([.returnKey]) else { return }
            composeStart = -1
            composeEnd = -1
        }
        flush()
    }

    private func insert(_ value: String, cursor: Int, composing: Bool, key: Bool, edits: [Edit]) -> Bool {
        guard !closed, Self.valid(value) else { return false }
        let start = composeStart >= 0 && !key ? composeStart : min(anchor, focus)
        let end = composeEnd >= 0 && !key ? composeEnd : max(anchor, focus)
        // Only the mirror trims here. The receiving editor can have a different limit.
        let insert = fit(value, start, end)
        let inserted = (insert as NSString).length
        let next = utf16.replacingCharacters(in: NSRange(location: start, length: end - start), with: insert)
        let position = cursor > 0 ? start + inserted + cursor - 1 : start + cursor
        let caret = max(0, min((next as NSString).length, position))
        guard Self.valid(next), Self.boundary(next as NSString, caret), reserve(edits) else { return false }
        text = next
        anchor = caret
        focus = caret
        composeStart = composing && inserted > 0 ? start : -1
        composeEnd = composeStart >= 0 ? start + inserted : -1
        changed()
        return true
    }

    /// A paste the page does not hear. Without text it leaves what is selected.
    @discardableResult
    func paste(_ value: String?) -> Bool {
        guard let value, !value.isEmpty else { return false }
        return replace(value, composing: false, key: true)
    }

    private func fit(_ insert: String, _ start: Int, _ end: Int) -> String {
        guard maxLength >= 0 else { return insert }
        var room = maxLength - (start + length - end)
        if room <= 0 { return "" }
        let ns = insert as NSString
        if ns.length <= room { return insert }
        // Never split a surrogate pair.
        if UTF16.isLeadSurrogate(ns.character(at: room - 1)) { room -= 1 }
        return ns.substring(to: room)
    }

    func replaceAll(_ value: String) -> Bool {
        let value = fit(value, 0, length)
        guard Self.valid(value), reserve([
            .finishComposition, .selectAll,
            .replace(text: value, cursor: 1, composing: false),
        ]) else { return false }
        text = value
        anchor = (value as NSString).length
        focus = anchor
        composeStart = -1
        composeEnd = -1
        changed()
        return true
    }

    @discardableResult
    func setSelection(_ start: Int, _ end: Int) -> Bool {
        guard Self.boundary(utf16, start), Self.boundary(utf16, end),
              reserve([.selection(anchor: UInt32(start), focus: UInt32(end))]) else { return false }
        anchor = start
        focus = end
        changed()
        return true
    }

    /// A selection from a pointer or an assistive action: any composition ends first.
    @discardableResult
    func select(_ start: Int, _ end: Int) -> Bool {
        guard Self.boundary(utf16, start), Self.boundary(utf16, end) else { return false }
        let selection = Edit.selection(anchor: UInt32(start), focus: UInt32(end))
        guard reserve(composeStart >= 0 ? [.finishComposition, selection] : [selection]) else { return false }
        composeStart = -1
        composeEnd = -1
        anchor = start
        focus = end
        changed()
        return true
    }

    @discardableResult
    func finishComposition() -> Bool {
        guard reserve([.finishComposition]) else { return false }
        composeStart = -1
        composeEnd = -1
        changed()
        return true
    }

    /// Backspace or forward delete. What is selected goes, or the character beside the caret,
    /// counted from there: the core may have changed the text since, so no offset of this one holds.
    /// With nothing to delete here it still goes to the core, which hands it to an editor's `keys` when
    /// there is nothing in its own text either.
    @discardableResult
    func deleteKey(forward: Bool) -> Bool {
        if anchor != focus { return replace("", composing: false, key: true) }
        let range = characterBesideCaret(forward: forward)
        guard range != nil || marked == nil else { return false }
        let points = UInt32(range.map { utf16.substring(with: $0).unicodeScalars.count } ?? 1)
        let edit = Edit.deleteSurrounding(before: forward ? 0 : points, after: forward ? points : 0, codePoints: true)
        guard reserve(composeStart >= 0 ? [.finishComposition, edit] : [edit]) else { return false }
        if let range {
            text = utf16.replacingCharacters(in: range, with: "")
            anchor = range.location
            focus = anchor
        }
        composeStart = -1
        composeEnd = -1
        changed()
        return true
    }

    private func characterBesideCaret(forward: Bool) -> NSRange? {
        guard forward ? focus < length : focus > 0 else { return nil }
        return utf16.rangeOfComposedCharacterSequence(at: forward ? focus : focus - 1)
    }

    /// The mirror keeps no history: undo and redo wait for the core's state. The page may have steps
    /// this side does not know of, so the core is always asked.
    @discardableResult
    func history(undo: Bool) -> Bool { command(undo ? .undo : .redo) }

    /// The core hands the clipboard what the page leaves to it, and removes a cut's text once it is
    /// there. The page hears it with nothing selected too.
    @discardableResult
    func copy(cut: Bool) -> Bool { command(cut ? .cut : .copy, changes: cut) }

    private func command(_ command: Edit, changes: Bool = true) -> Bool {
        guard reserve([command]) else { return false }
        awaitingCore = changes
        changed()
        return true
    }

    /// A caret key or select all: the core moves, extends or deletes on the lines it drew.
    @discardableResult
    func move(_ moves: [Edit]) -> Bool {
        guard reserve(composeStart >= 0 ? [.finishComposition] + moves : moves, unseen: true)
        else { return false }
        composeStart = -1
        composeEnd = -1
        awaitingCore = true
        changed()
        return true
    }

    @discardableResult
    func selectAll() -> Bool { move([.selectAll]) }

    /// A revision for a paste the page hears first; the text changes here once the core answers.
    func reservePaste() -> UInt64? {
        guard !closed, !awaitingCore, depth == 0, queued.isEmpty,
              pending.count < Self.maxEdits else { return nil }
        awaitingCore = true
        revision += 1
        pending.append((revision, 0))
        notify()
        return revision
    }
}

/// Focus and editor lifecycle for one GPU page, shared by AppKit and UIKit. Every
/// request goes to the core; its replies decide what is connected.
@MainActor
final class GpuIme {
    struct Ticket {
        let epoch: UInt64
        let editor: GpuEditorMirror?
        let revision: UInt64
    }

    /// `GpuPages.imeEdit` codes: the core resends a not-ready edit and fails a failed one.
    static let applied: UInt8 = 0
    static let notReady: UInt8 = 1
    static let failed: UInt8 = 2

    weak var host: GpuImeHost?
    private(set) var editor: GpuEditorMirror?
    /// The connected editor's `input` from the frame: the core's keyboard configuration.
    private(set) var input: GpuFrameInput?
    /// The connected editor's presented node, for its geometry.
    private(set) var node: GpuFrameNode?
    private var pendingFocus = false
    /// True for one frame after an editor's edit reply reports a token swap (e.g. a line-start rule
    /// replacing a paragraph with a list/quote editor), until the next presented frame connects the
    /// replacement editor or confirms focus left editing.
    private var handoffPending = false
    /// The page took a key: what is typed behind it waits until its result is on screen.
    private var holding = false
    private var held = GpuHeldInput()
    /// Held input is being acted on; what it leads to does not queue behind the rest.
    private var running = false
    private var late = 0
    /// Counts what ends an input method's composition: another editor, or text it has to read anew.
    private var session = 0
    /// What the platform does with the key the page took, should the page let it pass.
    private var passed: (() -> Void)?
    /// The token this side last blurred: a frame drawn before the core saw the blur still
    /// shows it focused.
    private var blurred: UInt64?
    private var epoch: UInt64 = 0
    private var touchSerial: UInt64 = 0
    var caretActive = true { didSet { if !caretActive { touchSerial += 1 }; updateCaret() } }

    init(host: GpuImeHost) { self.host = host }

    var hasFocus: Bool { editor != nil }
    var isActive: Bool { editor != nil || pendingFocus || handoffPending }

    private var blocked: Bool { pendingFocus || handoffPending || editor?.awaitingCore == true }
    /// Whether what is typed now has to wait. Ask before building what `hold` would keep: most keys
    /// wait for nothing.
    var waits: Bool { blocked || (!running && (holding || !held.isEmpty)) }

    /// True when a key press has to wait: `run` acts on it in its turn.
    func hold(key code: Int, repeats: Bool, _ run: @escaping () -> Void) -> Bool {
        guard waits else { return false }
        held.key(code, repeats: repeats, run)
        return true
    }

    private func place() -> Int? {
        guard running else { return nil }
        late += 1
        return late - 1
    }

    /// As `hold(key:)`, for a command: one of a menu, or a change of the selection, which is
    /// `own` to the text it was made in.
    func hold(own: Bool = false, _ run: @escaping () -> Void) -> Bool {
        guard waits else { return false }
        let session = session
        held.command(at: place()) { [weak self] in
            if !own || self?.session == session { run() }
        }
        return true
    }

    /// As `hold(key:)`, for text that comes without a key. `elsewhere` runs instead in another
    /// editor than the one it was typed in: the letters stay, without the composition or the range
    /// that was that editor's.
    func hold(text run: @escaping () -> Void, composing: Bool = false, elsewhere plain: (() -> Void)? = nil) -> Bool {
        guard waits else { return false }
        let session = session
        held.text(at: place(), composing: composing) { [weak self] in
            if let plain, self?.session != session { plain() } else { run() }
        }
        return true
    }

    func keyUp(_ code: Int?, release: (() -> Void)? = nil) {
        held.keyUp(code, release: release)
        if release != nil { resume() }
    }

    /// Unlike a candidate, Return keeps the composition ahead of it in the queue.
    func returnKey(shift: Bool = false) {
        if waits, hold({ [weak self] in self?.returnKey(shift: shift) }) { return }
        editor?.returnKey(shift: shift)
    }

    /// The core's `Hold`: 0 begins, 1 ends and 2 drops what waits.
    func hold(_ state: UInt8) {
        holding = state == 0
        if holding { return }
        passed = nil
        if state == 2 { held.clear() }
        resume()
    }

    /// The page took a key; `run` does what the platform does with it unlisted.
    func offered(_ run: @escaping () -> Void) { passed = run }

    /// The page let the key it took pass, and the core has no use for it.
    func keyLeft() {
        guard let run = passed else { return }
        passed = nil
        act(run)
    }

    private func act(_ run: () -> Void) {
        let outer = running
        running = true
        late = 0
        run()
        running = outer
    }

    /// What waits is acted on as if typed now: without an editor, text goes nowhere and a fresh
    /// press to what has the focus.
    private func resume() {
        guard !running else { return }
        while !holding, !blocked, let run = held.next(editor: editor != nil) {
            act(run)
        }
    }
    var ime: GpuFrameIme? { input?.ime }
    func capture() -> Ticket { Ticket(epoch: epoch, editor: editor, revision: editor?.revision ?? 0) }

    static func editable(_ node: GpuFrameNode?) -> Bool { node?.input?.enabled == true }

    func updateCaret() { host?.imeCaret(eligible: caretActive, editor: editor) }

    func focus(_ node: GpuFrameNode, generation: UInt64) {
        focus(node, generation: generation, selection: nil, then: nil)
    }

    /// A press in an editor at a logical point: focus it with the caret (or word) there.
    func touch(_ node: GpuFrameNode, generation: UInt64, x: Float, y: Float, word: Bool) {
        guard caretActive, Self.editable(node), !pendingFocus, x.isFinite, y.isFinite else {
            _ = LXLog.info("editor touch \(node.identity) ignored: caret \(caretActive), editable \(Self.editable(node)), focus pending \(pendingFocus)", category: "GpuEditor")
            return
        }
        if let editor, !editor.settled {
            _ = LXLog.info("editor touch \(node.identity) ignored: \(editor.identity) has unacknowledged edits", category: "GpuEditor")
            return
        }
        let ticket = capture()
        touchSerial += 1
        let serial = touchSerial
        host?.imeRequest(.hitTest(identity: node.identity, generation: generation, point: [x, y], word: word)) { [weak self] reply in
            guard let self else { return }
            guard serial == self.touchSerial, ticket.epoch == self.epoch, ticket.editor === self.editor else {
                _ = LXLog.info("editor touch \(node.identity): superseded before the hit test answered", category: "GpuEditor")
                return
            }
            if let editor = self.editor, ticket.revision != editor.revision || !editor.settled {
                _ = LXLog.info("editor touch \(node.identity): \(editor.identity) changed before the hit test answered", category: "GpuEditor")
                return
            }
            guard let selection = reply?.selection, selection.count == 2 else {
                _ = LXLog.info("editor touch \(node.identity): hit test refused", category: "GpuEditor")
                return
            }
            self.focus(node, generation: generation, selection: (Int(selection[0]), Int(selection[1])), then: nil)
        }
    }

    /// An assistive or automation edit: replace the text, or select `start..end`.
    func edit(_ node: GpuFrameNode, generation: UInt64, text: String?, start: Int, end: Int) -> UInt8 {
        guard Self.editable(node), let input = node.input else { return Self.failed }
        if !caretActive || pendingFocus { return Self.notReady }
        let current = editor.map { $0.identity == node.identity } ?? false
        let value = current ? editor!.text : input.value
        let ns = value as NSString
        var (start, end) = (start, end)
        if text == nil, start == -1, end == -1 {
            start = current ? editor!.focus : ns.length
            end = start
        }
        if let text {
            if !GpuEditorMirror.valid(text) { return Self.failed }
        } else if !GpuEditorMirror.boundary(ns, start) || !GpuEditorMirror.boundary(ns, end) {
            return Self.failed
        }
        if current, let editor {
            // The mirror refuses only while its edit queue is full.
            let done = text.map { editor.replaceAll($0) } ?? editor.select(start, end)
            if done, text != nil { invalidate() }
            return done ? Self.applied : Self.notReady
        }
        focus(node, generation: generation, selection: nil) { editor in
            if let text { _ = editor.replaceAll(text) } else { editor.select(start, end) }
        }
        return Self.applied
    }

    private func focus(_ node: GpuFrameNode, generation: UInt64, selection: (Int, Int)?,
                       then: ((GpuEditorMirror) -> Void)?) {
        touchSerial += 1
        guard Self.editable(node) else { return }
        if let editor, editor.identity == node.identity {
            if let selection { editor.select(selection.0, selection.1) }
            then?(editor)
            host?.imeConnected(editor)
            return
        }
        drop(hide: false)
        pendingFocus = true
        let requested = epoch
        let identity = node.identity
        host?.imeRequest(.focus(identity: identity, generation: generation)) { [weak self] reply in
            guard let self else { return }
            if requested != self.epoch {
                // Superseded: give back the focus the core granted meanwhile.
                if !self.pendingFocus, self.editor == nil, let token = reply?.token {
                    _ = LXLog.info("editor \(identity): focus superseded before its reply; blurring it", category: "GpuEditor")
                    self.blurred = token
                    self.host?.imeRequest(.blur(identity: identity, token: token)) { [weak self] _ in
                        self?.host?.imeRender(rebuild: false)
                    }
                }
                return
            }
            self.pendingFocus = false
            if let reply {
                self.activate(node, token: reply.token ?? 0, state: reply.state) { editor in
                    if let selection { editor.select(selection.0, selection.1) }
                    then?(editor)
                }
            }
            self.host?.imeRender(rebuild: false)
            self.resume()
        }
    }

    /// After each presented frame: follow the core's focused editor (`node`, or none).
    func presented(_ node: GpuFrameNode?, ticket: Ticket) {
        guard ticket.epoch == epoch, !pendingFocus else { return }
        defer { resume() }
        guard let node, Self.editable(node), let input = node.input, let token = input.editToken, token > 0 else {
            handoffPending = false
            if let editor {
                _ = LXLog.info("editor \(editor.identity) dropped: the presented frame has no focused editor", category: "GpuEditor")
                drop(hide: true)
            }
            return
        }
        if let editor, editor.token == token, editor.identity == node.identity {
            if ticket.editor === editor { editor.acceptFrame(ticket.revision, state: Self.state(input.edit)) }
            self.input = input
            self.node = node
            configure(editor)
        } else if editor != nil || handoffPending || (input.raiseKeyboard && token != blurred) {
            activate(node, token: token, state: Self.state(input.edit))
        }
    }

    private static func state(_ edit: GpuFrameEdit?) -> GpuFrameEditorState? {
        guard let edit else { return nil }
        return GpuFrameEditorState(
            text: edit.text, selection: edit.selection, composition: edit.composition,
            focused: edit.focused, canUndo: edit.canUndo, canRedo: edit.canRedo, canCopy: edit.canCopy, canCut: edit.canCut)
    }

    private func configure(_ editor: GpuEditorMirror) {
        guard let ime = input?.ime else { return }
        editor.multiline = ime.multiline
        editor.returnInsertsNewline = ime.returnInsertsNewline
        editor.secure = ime.secure
        editor.maxLength = ime.maxLength.map(Int.init) ?? -1
    }

    private func activate(_ node: GpuFrameNode, token: UInt64, state: GpuFrameEditorState?,
                          initialize: ((GpuEditorMirror) -> Void)? = nil) {
        guard let state, token > 0 else { return }
        drop(hide: false)
        let created = epoch
        var made: GpuEditorMirror?
        made = GpuEditorMirror(identity: node.identity, token: token, state: state, send: { [weak self] revision, edits in
            guard let self, let current = made else { return }
            self.host?.imeRequest(.edit(identity: current.identity, token: current.token, edits: edits, submit: false)) { [weak self] reply in
                guard let self, created == self.epoch, current === self.editor else { return }
                if let moved = reply?.movedTo {
                    // NEXT/PREVIOUS: the reply's token and state belong to the editor focus moved to.
                    if let next = self.host?.imeNode(moved), Self.editable(next) {
                        self.activate(next, token: reply?.token ?? 0, state: reply?.state)
                    } else {
                        self.drop(hide: true)
                    }
                    self.host?.imeRender(rebuild: reply?.needsViewRender == true)
                    self.resume()
                    return
                }
                guard let reply, reply.token == current.token else {
                    self.drop(hide: false)
                    self.handoffPending = true
                    self.host?.imeRender(rebuild: false)
                    return
                }
                if current.acknowledge(revision, state: reply.state) { self.invalidate() }
                self.resume()
                if reply.hideOnSubmit == true { self.host?.imeHideKeyboard() }
                self.host?.imeRender(rebuild: reply.needsViewRender == true)
            }
        }, changed: { [weak self] in self?.updateCaret() })
        guard let editor = made else { return }
        self.editor = editor
        self.input = node.input
        self.node = node
        configure(editor)
        // Publish external text or selection before the platform reads the initial state.
        initialize?(editor)
        handoffPending = false
        host?.imeConnected(editor)
        updateCaret()
    }

    private func invalidate() {
        session += 1
        host?.imeInvalidated()
    }

    private func drop(hide: Bool) {
        epoch += 1
        session += 1
        pendingFocus = false
        if hide { handoffPending = false }
        let editing = editor != nil
        editor?.close()
        editor = nil
        input = nil
        node = nil
        updateCaret()
        if editing { host?.imeDisconnected(hide: hide) }
    }

    /// End editing, telling the core when `blur`; `reason` is logged.
    func clear(blur: Bool, reason: String = "") {
        let previous = editor
        if let previous, !reason.isEmpty {
            _ = LXLog.info("editor \(previous.identity) cleared (blur \(blur)): \(reason)", category: "GpuEditor")
        }
        drop(hide: true)
        if blur, let previous {
            blurred = previous.token
            host?.imeRequest(.blur(identity: previous.identity, token: previous.token)) { [weak self] _ in
                self?.host?.imeRender(rebuild: false)
            }
        }
    }

    func reset() {
        hold(2)
        clear(blur: false)
        blurred = nil
    }

    /// The connected editor's page hears pastes with `onPaste`.
    var hearsPaste: Bool { editor != nil && input?.onPaste != nil }

    /// Sends a paste to an editor whose page hears it; the core inserts unless the page cancels.
    /// False when it cannot go as one request: the caller inserts the text as before. `files` are
    /// copies already in the app's temp storage; `filesOmitted` names those that could not be made.
    func paste(_ text: String, html: String?, plain: Bool, files: [GpuFrameHostFile] = [],
               filesOmitted: Bool = false) -> Bool {
        guard let editor, hearsPaste else { return false }
        let message = { (text: String, html: String?, omitted: [String]) in
            GpuFrameInputRequestMessage.paste(identity: editor.identity, token: editor.token, text: text,
                                              html: html, plain: plain, files: files.isEmpty ? nil : files,
                                              omitted: omitted.isEmpty ? nil : omitted)
        }
        let fits = { (message: GpuFrameInputRequestMessage) in
            (try? JSONEncoder().encode(message)).map { $0.count <= GpuFrameInputLimits.pasteRequestBytes } == true
        }
        // What is past its cap or the request's budget is left out and named, never sent to be refused.
        let cap = GpuFrameInputLimits.clipboardBytes
        let html = plain ? nil : html
        var omitted = filesOmitted ? ["files"] : []
        var text = text
        if text.utf8.count > cap {
            text = ""
            omitted.append("text")
        }
        var request = message(text, html, omitted)
        if let html, html.utf8.count > cap || !fits(request) {
            omitted.append("html")
            request = message(text, nil, omitted)
        }
        if !text.isEmpty, !fits(request) { request = message("", nil, omitted + ["text"]) }
        guard fits(request), let revision = editor.reservePaste() else { return false }
        let created = epoch
        host?.imeRequest(request) { [weak self] reply in
            guard let self, created == self.epoch, editor === self.editor else { return }
            guard let reply, reply.token == editor.token else {
                self.drop(hide: true)
                self.host?.imeRender(rebuild: false)
                return
            }
            if editor.acknowledge(revision, state: reply.state) { self.invalidate() }
            self.resume()
            self.host?.imeRender(rebuild: reply.needsViewRender == true)
        }
        return true
    }
}
