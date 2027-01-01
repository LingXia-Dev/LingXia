#if os(macOS)
import AppKit
import CLingXiaRustAPI
import OSLog

private struct LingXiaTerminalTitleState: Decodable {
    let processTitle: String
    let title: String?
    let titleGeneration: UInt64
    let status: LingXiaTerminalProgramStatus?
    let attention: Bool
}

/// How a pane's session opens.
struct LingXiaTerminalOpening: Sendable {
    var directory: String?
    /// One of `terminalShells`, instead of the one in the settings.
    var shell: String?
    /// A pane of the layout to restore, or 0.
    var restored: UInt64 = 0
}

/// What a program says it is doing.
struct LingXiaTerminalProgramStatus: Decodable, Equatable, Sendable {
    enum State: String, Decodable, Sendable {
        case idle, working, done, blocked, error
    }

    let state: State
    let progress: Int?
    let app: String?
    let title: String?
    let message: String?
}

/// The rows on screen, for VoiceOver.
private struct LingXiaTerminalScreenText: Decodable {
    struct Row: Decodable {
        let text: String
        /// The column of each UTF-16 unit.
        let columns: [Int]
    }

    let rows: [Row]
    let cursorRow: Int
    let cursorColumn: Int

    var text: String { rows.map(\.text).joined(separator: "\n") }

    /// Where each row starts in `text`.
    func start(of row: Int) -> Int {
        rows.prefix(max(0, row)).reduce(0) { $0 + $1.columns.count + 1 }
    }

    func row(at index: Int) -> Int {
        var end = 0
        for (row, content) in rows.enumerated() {
            end += content.columns.count + 1
            if index < end { return row }
        }
        return max(0, rows.count - 1)
    }

    func index(row: Int, column: Int) -> Int {
        guard rows.indices.contains(row) else { return start(of: rows.count) }
        let columns = rows[row].columns
        return start(of: row) + (columns.firstIndex { $0 >= column } ?? columns.count)
    }

    func column(at index: Int, in row: Int) -> Int {
        guard rows.indices.contains(row) else { return 0 }
        let columns = rows[row].columns
        let offset = max(0, index - start(of: row))
        return offset < columns.count ? columns[offset] : (columns.last ?? -1) + 1
    }
}

/// What a program asked of the desktop.
private struct LingXiaTerminalRequests: Decodable, Sendable {
    let clipboard: String?
    let attention: Bool
    let bell: Bool
}

/// Passes on that a session has output, once until its owner has read it.
final class LingXiaTerminalOutputSignals: @unchecked Sendable {
    static let shared = LingXiaTerminalOutputSignals()

    private struct Watcher {
        let wake: @Sendable () -> Void
        var raised = false
    }

    private let lock = NSLock()
    private var watchers: [UInt64: Watcher] = [:]

    func watch(_ session: UInt64, wake: @escaping @Sendable () -> Void) {
        lock.withLock { watchers[session] = Watcher(wake: wake) }
    }

    func unwatch(_ session: UInt64) {
        lock.withLock { _ = watchers.removeValue(forKey: session) }
    }

    func rearm(_ session: UInt64) {
        lock.withLock { watchers[session]?.raised = false }
    }

    /// Called on the thread that reads the session.
    func raise(_ session: UInt64) {
        let wake: (@Sendable () -> Void)? = lock.withLock {
            guard let watcher = watchers[session], !watcher.raised else { return nil }
            watchers[session]?.raised = true
            return watcher.wake
        }
        wake?()
    }
}

private struct LingXiaTerminalScrollbar: Decodable {
    let total: UInt64
    let offset: UInt64
    let len: UInt64
}

private struct LingXiaTerminalImageSnapshot: Decodable, Sendable {
    let changed: Bool
    let generation: UInt64
    let images: [LingXiaTerminalImage]
    let placements: [LingXiaTerminalImagePlacement]

    private enum CodingKeys: String, CodingKey {
        case changed, generation, images, placements
    }

    init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        changed = try values.decode(Bool.self, forKey: .changed)
        generation = try values.decode(UInt64.self, forKey: .generation)
        images = try values.decodeIfPresent([LingXiaTerminalImage].self, forKey: .images) ?? []
        placements = try values.decodeIfPresent([LingXiaTerminalImagePlacement].self, forKey: .placements) ?? []
    }
}

private struct LingXiaTerminalImage: Decodable, Sendable {
    let id: UInt32
    let width: UInt32
    let height: UInt32
    /// Absent if it came with an earlier snapshot.
    let pngBase64: String?
}

private struct LingXiaTerminalImagePlacement: Decodable, Sendable {
    let imageId: UInt32
    let placementId: UInt32
    let line: Int64
    let col: UInt16
    let columns: UInt16
    let rows: UInt16
    let xOffset: UInt16
    let yOffset: UInt16
    let sourceX: UInt32
    let sourceY: UInt32
    let sourceWidth: UInt32
    let sourceHeight: UInt32
    let zIndex: Int32
    let alternateScreen: Bool
    let virtualPlacement: Bool
}

private struct LingXiaTerminalSearchMatch: Decodable, Sendable {
    let startLine: Int64
    let startCol: UInt16
    let endLine: Int64
    let endCol: UInt16
}

private struct LingXiaTerminalSearchResults: Decodable, Sendable {
    let matches: [LingXiaTerminalSearchMatch]
    let total: UInt64
    let truncated: Bool
    let cancelled: Bool
}

private struct LingXiaTerminalLink: Decodable, Equatable, Sendable {
    struct Span: Decodable, Equatable, Sendable {
        let line: Int64
        let startCol: Int
        let endCol: Int
    }

    /// Opaque: handed back to open the link.
    let target: String
    let label: String
    let spans: [Span]

    func covers(line: Int64, col: Int) -> Bool {
        spans.contains { $0.line == line && col >= $0.startCol && col < $0.endCol }
    }
}

/// Where the link under the pointer goes, shown beside it: its text may say something else.
private final class LingXiaTerminalLinkLabel: NSView {
    private static let padding = NSSize(width: 8, height: 4)
    private let field = NSTextField(labelWithString: "")

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.cornerRadius = 5
        layer?.borderWidth = 1
        field.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        field.lineBreakMode = .byTruncatingMiddle
        field.maximumNumberOfLines = 1
        addSubview(field)
        isHidden = true
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    // It must not come between the pointer and the link.
    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    /// Shows `text` under `anchor`, or over it at the bottom of `area`.
    func show(_ text: String, beside anchor: NSRect, in area: NSRect) {
        let foreground = NSColor.lxTerminalForeground
        layer?.backgroundColor = NSColor.lxTerminalBackground.cgColor
        layer?.borderColor = foreground.withAlphaComponent(0.3).cgColor
        field.textColor = foreground
        field.stringValue = text
        // The cell's size: the intrinsic one leaves out its insets, which cuts the text.
        let content = field.cell?.cellSize ?? field.intrinsicContentSize
        let margin: CGFloat = 4
        let size = NSSize(
            width: min(ceil(content.width) + 2 * Self.padding.width, max(0, area.width - 2 * margin)),
            height: ceil(content.height) + 2 * Self.padding.height
        )
        let below = anchor.minY - margin - size.height
        frame = NSRect(
            x: max(margin, min(anchor.minX, area.width - margin - size.width)),
            y: below >= margin ? below : anchor.maxY + margin,
            width: size.width,
            height: size.height
        )
        field.frame = bounds.insetBy(dx: Self.padding.width, dy: Self.padding.height)
        isHidden = false
    }
}

private final class LingXiaTerminalImagePreviewController: NSWindowController {
    init(image: NSImage, title: String) {
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 760, height: 560),
            styleMask: [.titled, .closable, .resizable, .miniaturizable],
            backing: .buffered,
            defer: false
        )
        window.title = title
        window.isReleasedWhenClosed = false
        window.backgroundColor = .black
        let imageView = NSImageView(frame: window.contentView?.bounds ?? .zero)
        imageView.autoresizingMask = [.width, .height]
        imageView.image = image
        imageView.imageScaling = .scaleProportionallyUpOrDown
        imageView.wantsLayer = true
        imageView.layer?.backgroundColor = NSColor.black.cgColor
        window.contentView = imageView
        super.init(window: window)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }
}

struct LingXiaTerminalGridPoint: Equatable, Sendable {
    var row: Int
    var col: Int
}

/// A cell by its line numbered from the start of the session, which neither scrolling nor new
/// output moves.
private struct LingXiaTerminalLinePoint: Comparable {
    var line: Int64
    var col: Int

    static func < (lhs: Self, rhs: Self) -> Bool {
        (lhs.line, lhs.col) < (rhs.line, rhs.col)
    }
}

/// A mouse event for a program that tracks the mouse, at a viewport cell.
private struct LingXiaTerminalMouseReport: Sendable {
    enum Action: UInt8 { case press, release, move }
    enum Button: UInt8 { case none, left, middle, right }

    let action: Action
    let button: Button
    let cell: LingXiaTerminalGridPoint
    let modifiers: NSEvent.ModifierFlags
}

private extension NSPasteboard.PasteboardType {
    static let lxTerminalPane = NSPasteboard.PasteboardType("dev.lingxia.terminal-pane")
}

@MainActor
private final class LingXiaTerminalPaneDragHandleView: NSView {
    var onBeginDrag: ((NSEvent) -> Void)?
    var dragEnabled = false {
        didSet {
            if !dragEnabled {
                mouseDownEvent = nil
                mouseDownLocation = nil
            }
            isHidden = !dragEnabled
            needsDisplay = true
        }
    }
    private var trackingArea: NSTrackingArea?
    private var hovered = false
    private var mouseDownEvent: NSEvent?
    private var mouseDownLocation: NSPoint?

    private static let dragThreshold: CGFloat = 4

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let trackingArea {
            removeTrackingArea(trackingArea)
        }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.activeInKeyWindow, .mouseEnteredAndExited, .mouseMoved, .cursorUpdate],
            owner: self
        )
        addTrackingArea(area)
        trackingArea = area
    }

    override func mouseEntered(with event: NSEvent) {
        hovered = true
        needsDisplay = true
    }

    override func mouseExited(with event: NSEvent) {
        hovered = false
        needsDisplay = true
    }

    override func cursorUpdate(with event: NSEvent) {
        NSCursor.openHand.set()
    }

    override func mouseDown(with event: NSEvent) {
        guard dragEnabled else { return }
        mouseDownEvent = event
        mouseDownLocation = convert(event.locationInWindow, from: nil)
    }

    override func mouseDragged(with event: NSEvent) {
        guard dragEnabled, let mouseDownEvent, let mouseDownLocation else { return }
        let current = convert(event.locationInWindow, from: nil)
        guard hypot(current.x - mouseDownLocation.x, current.y - mouseDownLocation.y)
            >= Self.dragThreshold else { return }
        self.mouseDownEvent = nil
        self.mouseDownLocation = nil
        onBeginDrag?(mouseDownEvent)
    }

    override func mouseUp(with event: NSEvent) {
        mouseDownEvent = nil
        mouseDownLocation = nil
    }

    override func draw(_ dirtyRect: NSRect) {
        guard dragEnabled else { return }
        if hovered {
            NSColor.lxTerminalChromeRaised.withAlphaComponent(0.94).setFill()
            NSBezierPath(roundedRect: bounds.insetBy(dx: 1, dy: 1), xRadius: 8, yRadius: 8).fill()
        }
        (hovered ? NSColor.lxTerminalForeground.withAlphaComponent(0.72) : NSColor.lxTerminalDivider).setFill()
        let diameter: CGFloat = 3
        let spacing: CGFloat = 4
        let totalWidth = diameter * 3 + spacing * 2
        let origin = NSPoint(x: (bounds.width - totalWidth) / 2, y: (bounds.height - diameter) / 2)
        for index in 0..<3 {
            NSBezierPath(
                ovalIn: NSRect(
                    x: origin.x + CGFloat(index) * (diameter + spacing),
                    y: origin.y,
                    width: diameter,
                    height: diameter
                )
            ).fill()
        }

    }
}

@MainActor
private final class LingXiaTerminalPaneCloseButton: NSButton {
    private var hovered = false {
        didSet { updateAppearance() }
    }
    private var trackingArea_: NSTrackingArea?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        isBordered = false
        bezelStyle = .regularSquare
        imagePosition = .imageOnly
        imageScaling = .scaleProportionallyDown
        image = LxIcon.image(named: "icon_close_x", size: CGSize(width: 12, height: 12))
        followName("lx_common_close", toolTip: true)
        focusRingType = .none
        wantsLayer = true
        layer?.cornerRadius = 12
        updateAppearance()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let trackingArea_ {
            removeTrackingArea(trackingArea_)
        }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.activeInKeyWindow, .mouseEnteredAndExited, .inVisibleRect],
            owner: self
        )
        addTrackingArea(area)
        trackingArea_ = area
    }

    override func mouseEntered(with event: NSEvent) {
        hovered = true
    }

    override func mouseExited(with event: NSEvent) {
        hovered = false
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        nil
    }

    private func updateAppearance() {
        contentTintColor = hovered
            ? NSColor.lxTerminalForeground.withAlphaComponent(0.92)
            : NSColor.lxTerminalForeground.withAlphaComponent(0.52)
        layer?.backgroundColor = hovered
            ? NSColor.lxTerminalForeground.withAlphaComponent(0.16).cgColor
            : NSColor.lxTerminalForeground.withAlphaComponent(0.09).cgColor
    }
}

struct LingXiaTerminalSearch: Equatable, Sendable {
    var query: String
    var caseSensitive: Bool
    var wholeWord: Bool
    var regex: Bool
}

@MainActor
private final class LingXiaTerminalSearchBar: NSVisualEffectView, NSSearchFieldDelegate {
    var onSearch: ((LingXiaTerminalSearch) -> Void)?
    var onNavigate: ((Int) -> Void)?
    var onClose: (() -> Void)?

    private let field = NSSearchField()
    private let caseButton = NSButton(title: "Aa", target: nil, action: nil)
    private let wordButton = NSButton(title: "ab", target: nil, action: nil)
    private let regexButton = NSButton(title: ".*", target: nil, action: nil)
    private let statusLabel = NSTextField(labelWithString: "")
    private lazy var previousButton = iconButton("chevron.up", name: "lx_terminal_search_previous", action: #selector(previousMatch))
    private lazy var nextButton = iconButton("chevron.down", name: "lx_terminal_search_next", action: #selector(nextMatch))
    private lazy var clearButton = iconButton("trash", name: "lx_terminal_search_clear", action: #selector(clearSearch))
    private lazy var closeButton = iconButton("xmark", name: "lx_terminal_search_close", action: #selector(closeSearch))

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        material = .popover
        blendingMode = .withinWindow
        state = .active
        wantsLayer = true
        layer?.cornerRadius = 11
        layer?.borderWidth = 1
        layer?.borderColor = NSColor.lxTerminalDivider.withAlphaComponent(0.65).cgColor
        shadow = NSShadow()
        shadow?.shadowBlurRadius = 14
        shadow?.shadowOffset = NSSize(width: 0, height: -4)
        shadow?.shadowColor = NSColor.black.withAlphaComponent(0.28)

        field.followLanguage { $0.placeholderString = L10n.string("lx_terminal_search") }
        field.delegate = self
        field.sendsSearchStringImmediately = true
        field.target = self
        field.action = #selector(searchChanged)

        configureToggle(caseButton, name: "lx_terminal_search_case")
        configureToggle(wordButton, name: "lx_terminal_search_word")
        configureToggle(regexButton, name: "lx_terminal_match_regex")
        statusLabel.textColor = .secondaryLabelColor
        statusLabel.alignment = .center
        statusLabel.font = .monospacedDigitSystemFont(ofSize: 11, weight: .medium)
        statusLabel.setContentCompressionResistancePriority(.required, for: .horizontal)

        let views: [NSView] = [
            field, caseButton, wordButton, regexButton, statusLabel,
            previousButton, nextButton, clearButton, closeButton,
        ]
        for view in views {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        let minimumFieldWidth = field.widthAnchor.constraint(greaterThanOrEqualToConstant: 130)
        minimumFieldWidth.priority = .defaultHigh
        NSLayoutConstraint.activate([
            field.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12),
            field.centerYAnchor.constraint(equalTo: centerYAnchor),
            minimumFieldWidth,
            caseButton.leadingAnchor.constraint(equalTo: field.trailingAnchor, constant: 8),
            caseButton.centerYAnchor.constraint(equalTo: centerYAnchor),
            wordButton.leadingAnchor.constraint(equalTo: caseButton.trailingAnchor, constant: 4),
            wordButton.centerYAnchor.constraint(equalTo: centerYAnchor),
            regexButton.leadingAnchor.constraint(equalTo: wordButton.trailingAnchor, constant: 4),
            regexButton.centerYAnchor.constraint(equalTo: centerYAnchor),
            statusLabel.leadingAnchor.constraint(equalTo: regexButton.trailingAnchor, constant: 5),
            statusLabel.centerYAnchor.constraint(equalTo: centerYAnchor),
            previousButton.leadingAnchor.constraint(equalTo: statusLabel.trailingAnchor, constant: 4),
            previousButton.centerYAnchor.constraint(equalTo: centerYAnchor),
            nextButton.leadingAnchor.constraint(equalTo: previousButton.trailingAnchor, constant: 2),
            nextButton.centerYAnchor.constraint(equalTo: centerYAnchor),
            clearButton.leadingAnchor.constraint(equalTo: nextButton.trailingAnchor, constant: 7),
            clearButton.centerYAnchor.constraint(equalTo: centerYAnchor),
            closeButton.leadingAnchor.constraint(equalTo: clearButton.trailingAnchor, constant: 4),
            closeButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10),
            closeButton.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
        setResult(active: nil, total: 0)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private var submitted: LingXiaTerminalSearch?

    var identity: LingXiaTerminalSearch {
        LingXiaTerminalSearch(
            query: field.stringValue,
            caseSensitive: caseButton.state == .on,
            wholeWord: wordButton.state == .on,
            regex: regexButton.state == .on
        )
    }

    func focus() {
        window?.makeFirstResponder(field)
        field.selectText(nil)
    }

    func setResult(active: Int?, total: UInt64) {
        if field.stringValue.isEmpty {
            statusLabel.stringValue = ""
        } else if let active, total > 0 {
            statusLabel.stringValue = "\(active + 1)/\(total)"
        } else {
            statusLabel.stringValue = "0/0"
        }
        previousButton.isEnabled = total > 0
        nextButton.isEnabled = total > 0
        clearButton.isEnabled = !field.stringValue.isEmpty
    }

    func controlTextDidChange(_ notification: Notification) {
        submit()
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        // The field's own Escape only empties it.
        if selector == #selector(cancelOperation(_:)) {
            closeSearch()
            return true
        }
        guard selector == #selector(insertNewline(_:)) else { return false }
        onNavigate?(NSEvent.modifierFlags.contains(.shift) ? -1 : 1)
        return true
    }

    @objc private func searchChanged() {
        submit()
    }

    @objc private func toggleOption(_ button: NSButton) {
        showState(of: button)
        submit()
    }

    /// The system's own buttons of this kind look the same on and off.
    private func showState(of button: NSButton) {
        let on = button.state == .on
        let fill = on ? NSColor.controlAccentColor.withAlphaComponent(0.28) : .gray.withAlphaComponent(0.16)
        button.layer?.backgroundColor = fill.cgColor
        button.contentTintColor = on ? .controlAccentColor : .labelColor
    }

    @objc private func previousMatch() {
        onNavigate?(-1)
    }

    @objc private func nextMatch() {
        onNavigate?(1)
    }

    @objc private func clearSearch() {
        field.stringValue = ""
        submit()
        focus()
    }

    @objc private func closeSearch() {
        onClose?()
    }

    private func submit() {
        let identity = identity
        // The field reports a change both as its delegate's and by its action.
        guard submitted != identity else { return }
        submitted = identity
        onSearch?(identity)
    }

    /// The letters on it are its title, so the words are only its tooltip.
    private func configureToggle(_ button: NSButton, name: String) {
        button.setButtonType(.toggle)
        button.isBordered = false
        button.wantsLayer = true
        button.layer?.cornerRadius = 5
        button.controlSize = .small
        button.followLanguage { $0.toolTip = L10n.string(name) }
        button.target = self
        button.action = #selector(toggleOption(_:))
        button.widthAnchor.constraint(equalToConstant: 34).isActive = true
        button.heightAnchor.constraint(equalToConstant: 20).isActive = true
        showState(of: button)
    }

    private func iconButton(_ symbol: String, name: String, action: Selector) -> NSButton {
        let button = NSButton(image: NSImage(systemSymbolName: symbol, accessibilityDescription: nil) ?? NSImage(), target: self, action: action)
        button.bezelStyle = .accessoryBarAction
        button.controlSize = .small
        button.followName(name, toolTip: true)
        button.imageScaling = .scaleProportionallyDown
        button.widthAnchor.constraint(equalToConstant: 28).isActive = true
        return button
    }
}

@MainActor
private final class LingXiaTerminalPaneDropOverlay: NSView {
    override func draw(_ dirtyRect: NSRect) {
        NSColor.controlAccentColor.withAlphaComponent(0.12).setFill()
        bounds.fill()
        NSColor.controlAccentColor.withAlphaComponent(0.95).setStroke()
        let path = NSBezierPath(rect: bounds.insetBy(dx: 1.5, dy: 1.5))
        path.lineWidth = 3
        path.stroke()
    }
}

@MainActor
final class LingXiaTerminalPaneView: NSView, NSDraggingSource {
    let paneID = UUID()
    var onActivated: ((UUID) -> Void)?
    var onSplitRequested: ((UUID, LingXiaTerminalSplitDirection) -> Void)?
    var onZoomRequested: ((UUID) -> Void)?
    var onRestartRequested: ((UUID) -> Void)?
    var onTitleChanged: ((UUID, String?, String?) -> Void)?
    var onStatusChanged: (() -> Void)?
    /// The shortcut to act on a tab or on the panes.
    var onAction: ((String) -> Void)?
    /// Asks for a tab with the shell of that name.
    var onNewTab: ((String) -> Void)?
    private(set) var status: LingXiaTerminalProgramStatus?
    /// It rang the bell or sent a notification while the user was elsewhere.
    private(set) var attention = false
    var onManualTitleChanged: ((UUID, String) -> Void)?
    var onTitleEditRequested: ((UUID) -> Void)?
    var onExited: ((UUID) -> Void)?
    var onCloseRequested: ((UUID) -> Void)?
    var onPaneMoveRequested: ((UUID, UUID, LingXiaTerminalSplitDirection) -> Bool)?

    /// The shell ended at once. The pane stays, to show what it said, until a key is pressed.
    private var startFailed = false

    private let terminalView = LingXiaTerminalCanvasView()
    private let dragHandle = LingXiaTerminalPaneDragHandleView()
    private let closeButton = LingXiaTerminalPaneCloseButton()
    private let searchBar = LingXiaTerminalSearchBar()
    private let dropOverlay = LingXiaTerminalPaneDropOverlay()
    private let linkLabel = LingXiaTerminalLinkLabel()
    private let session: LingXiaPTYTerminalSession
    private var font = LingXiaTerminalFont.regular()
    private var dropDirection: LingXiaTerminalSplitDirection?
    private var searchResults = LingXiaTerminalSearchResults(matches: [], total: 0, truncated: false, cancelled: false)
    private var activeSearchMatch: Int?
    private var paneTrackingArea: NSTrackingArea?
    private var paneControlsEnabled = false
    private var paneHovered = false

    /// The engine's session, or 0.
    var startedSession: UInt64 { session.startedSession }

    /// What the user picked, for panes split off this one.
    var shell: String? {
        let name = terminalSessionShell(startedSession).toString()
        return name.isEmpty ? nil : name
    }

    init(surfaceID: String, opening: LingXiaTerminalOpening = .init()) {
        self.session = LingXiaPTYTerminalSession(surfaceID: surfaceID, opening: opening)
        super.init(frame: .zero)
        lxTerminalLog("pane.init pane=\(paneID.uuidString)")
        translatesAutoresizingMaskIntoConstraints = false
        wantsLayer = true
        layer?.cornerRadius = 0
        layer?.borderColor = NSColor.clear.cgColor
        layer?.borderWidth = 0
        layer?.backgroundColor = NSColor.lxTerminalBackground.cgColor

        setupTerminalView()
        setupLayout()
        registerForDraggedTypes([.lxTerminalPane, .fileURL, .string])

        dragHandle.onBeginDrag = { [weak self] event in
            self?.beginPaneDrag(with: event)
        }
        closeButton.target = self
        closeButton.action = #selector(closePane)

        searchBar.onSearch = { [weak self] search in
            self?.performSearch(search)
        }
        searchBar.onNavigate = { [weak self] delta in
            self?.navigateSearch(delta: delta)
        }
        searchBar.onClose = { [weak self] in
            self?.hideSearch()
        }

        terminalView.onInput = { [weak self] input in
            if self?.dismissFailedStart() == true { return }
            if let self {
                lxTerminalLog("pane.textInput pane=\(self.paneID.uuidString) bytes=\(input.utf8.count)")
            }
            self?.session.send(input)
        }
        terminalView.onPaste = { [weak self] text, confirmed, completion in
            self?.session.paste(text, confirmed: confirmed, completion: completion)
        }
        terminalView.onFindUnit = { [weak self] point, wholeLine in
            self?.session.unit(at: point, wholeLine: wholeLine)
        }
        terminalView.onCopyModeKey = { [weak self] vk, typed, ctrl in
            self?.session.pressInCopyMode(vk, typed, ctrl: ctrl) ?? []
        }
        terminalView.onCopyModeEnd = { [weak self] in
            self?.session.endCopyMode()
        }
        terminalView.onCopy = { [weak self] start, end, block in
            self?.session.copy(from: start, to: end, block: block)
        }
        terminalView.onKey = { [weak self] key in
            if key.kind == .press, self?.dismissFailedStart() == true { return }
            self?.session.send(key)
        }
        terminalView.onMousePress = { [weak self] report in
            self?.session.press(report) ?? false
        }
        terminalView.onMouse = { [weak self] report in
            self?.session.report(report)
        }
        terminalView.onFocusChanged = { [weak self] focused in
            self?.session.setFocused(focused)
        }
        terminalView.onActivated = { [weak self] in
            guard let self else { return }
            self.onActivated?(self.paneID)
        }
        terminalView.onSplitRequested = { [weak self] direction in
            guard let self else { return }
            self.onActivated?(self.paneID)
            self.onSplitRequested?(self.paneID, direction)
        }
        terminalView.onResize = { [weak self] cols, rows, cellWidth, cellHeight in
            self?.session.resize(
                cols: cols,
                rows: rows,
                cellWidth: cellWidth,
                cellHeight: cellHeight
            )
        }
        terminalView.onScroll = { [weak self] rows, columns, modifiers, col, row, allowApplicationInput in
            self?.session.scroll(
                rows: rows,
                columns: columns,
                modifiers: modifiers,
                col: col,
                row: row,
                allowApplicationInput: allowApplicationInput
            )
        }
        terminalView.onTitleEditRequested = { [weak self] in
            guard let self else { return }
            self.onTitleEditRequested?(self.paneID)
        }
        terminalView.onReflow = { [weak self] in
            self?.searchAgain()
        }
        terminalView.onNewTab = { [weak self] shell in
            self?.onNewTab?(shell)
        }
        terminalView.onAction = { [weak self] action in
            guard let self, !self.session.perform(action) else { return }
            switch action {
            case "find": self.showSearch()
            case "copyMode": self.terminalView.showCopyMode(self.session.toggleCopyMode())
            case "copyCommandOutput": self.session.copyCommandOutput()
            case "zoomPane": self.onZoomRequested?(self.paneID)
            case "restartShell": self.onRestartRequested?(self.paneID)
            default: self.onAction?(action)
            }
        }
        terminalView.onScreenText = { [weak self] in
            self?.session.screenText()
        }
        terminalView.onFindLink = { [weak self] line, col, toOpen, completion in
            self?.session.findLink(line: line, col: col, toOpen: toOpen, completion: completion)
        }
        terminalView.onLinkShown = { [weak self] label, anchor in
            guard let self else { return }
            if let label {
                self.linkLabel.show(label, beside: self.convert(anchor, from: self.terminalView), in: self.bounds)
            } else {
                self.linkLabel.isHidden = true
            }
        }

        session.onUpdate = { [weak self] frame, images in
            if let images {
                self?.terminalView.applyImages(images)
            }
            self?.terminalView.applyFrame(frame)
        }
        session.onRequests = { [weak self] requests in
            self?.handle(requests)
        }
        session.onConfigChanged = { [weak self] in
            Task { @MainActor [weak self] in
                self?.applySettings(LingXiaTerminalSettings.current())
            }
        }
        session.onTitles = { [weak self] state in
            Task { @MainActor [weak self] in
                guard let self else { return }
                self.onTitleChanged?(self.paneID, state.processTitle, state.title)
                if self.status != state.status || self.attention != state.attention {
                    self.status = state.status
                    self.attention = state.attention
                    self.onStatusChanged?()
                }
            }
        }
        session.onError = { [weak self] error in
            Task { @MainActor [weak self] in
                if let self {
                    lxTerminalLog("pane.error pane=\(self.paneID.uuidString) error=\(error)", type: .error)
                }
                self?.appendOutput("\r\n[terminal error] \(error)\r\n")
            }
        }
        session.onExit = { [weak self] atOnce in
            Task { @MainActor [weak self] in
                guard let self else { return }
                if atOnce {
                    lxTerminalLog("pane.startFailed pane=\(self.paneID.uuidString)")
                    self.startFailed = true
                    return
                }
                lxTerminalLog("pane.exit pane=\(self.paneID.uuidString)")
                self.onExited?(self.paneID)
            }
        }
        session.start()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    deinit {
        lxTerminalLogAsync("pane.deinit pane=\(paneID.uuidString)")
        session.stop()
    }

    func setActive(_ active: Bool) {
        layer?.borderWidth = 0
    }

    private func handle(_ requests: LingXiaTerminalRequests) {
        if let text = requests.clipboard {
            let pasteboard = NSPasteboard.general
            pasteboard.clearContents()
            pasteboard.setString(text, forType: .string)
        }
        if requests.bell {
            NSSound.beep()
        }
        if requests.attention {
            // Does nothing while the app is in front.
            NSApp.requestUserAttention(.informationalRequest)
        }
    }

    func setZoomed(_ zoomed: Bool) {
        terminalView.zoomed = zoomed
    }

    func setPaneDragEnabled(_ enabled: Bool) {
        paneControlsEnabled = enabled
        dragHandle.dragEnabled = enabled
        terminalView.hasSiblings = enabled
        updatePaneControlsVisibility()
    }

    func focusTerminal() {
        guard let window else {
            lxTerminalLog("pane.focusTerminal no-window pane=\(paneID.uuidString)")
            return
        }
        layoutSubtreeIfNeeded()
        window.makeKey()
        let accepted = window.makeFirstResponder(terminalView)
        let responder = window.firstResponder.map { String(describing: type(of: $0)) } ?? "nil"
        lxTerminalLog(
            "pane.focusTerminal pane=\(paneID.uuidString) accepted=\(accepted) firstResponder=\(responder) terminalWindow=\(terminalView.window != nil) terminalBounds=\(String(format: "%.0fx%.0f", terminalView.bounds.width, terminalView.bounds.height))"
        )
        if !accepted {
            let fallbackAccepted = window.makeFirstResponder(self)
            let fallbackResponder = window.firstResponder.map { String(describing: type(of: $0)) } ?? "nil"
            lxTerminalLog(
                "pane.focusTerminal fallback pane=\(paneID.uuidString) accepted=\(fallbackAccepted) firstResponder=\(fallbackResponder)"
            )
        }
        onActivated?(paneID)
    }

    func shouldPreserveFocus(for event: NSEvent) -> Bool {
        guard !searchBar.isHidden else { return false }
        return searchBar.frame.contains(convert(event.locationInWindow, from: nil))
    }

    func currentWorkingDirectory() -> String? {
        session.currentWorkingDirectory()
    }

    func runningProgram() -> String? {
        session.runningProgram()
    }

    /// Ends the shell and starts another where it was.
    func restartShell() {
        startFailed = false
        terminalView.clearImages()
        session.restart()
    }

    /// Closes the pane if it is only kept to show why its shell failed. Returns whether it was.
    private func dismissFailedStart() -> Bool {
        guard startFailed else { return false }
        startFailed = false
        onExited?(paneID)
        return true
    }

    func sendInput(_ input: String) {
        lxTerminalLog("pane.sendInput pane=\(paneID.uuidString) bytes=\(input.utf8.count)")
        session.send(input)
    }

    func ownsFirstResponder(_ responder: NSResponder?) -> Bool {
        guard let responder else { return false }
        if responder === self || responder === terminalView {
            return true
        }
        guard let responderView = responder as? NSView else {
            return false
        }
        return responderView === self
            || responderView === terminalView
            || responderView.isDescendant(of: self)
    }

    @discardableResult
    func consumeKeyDown(_ event: NSEvent, source: String) -> Bool {
        terminalView.consumeKeyDown(event, source: source)
    }

    override var acceptsFirstResponder: Bool { true }
    override var canBecomeKeyView: Bool { true }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        true
    }

    override func becomeFirstResponder() -> Bool {
        lxTerminalLog("pane.becomeFirstResponder pane=\(paneID.uuidString)")
        onActivated?(paneID)
        return true
    }

    override func mouseDown(with event: NSEvent) {
        lxTerminalLog("pane.mouseDown pane=\(paneID.uuidString)")
        let accepted = window?.makeFirstResponder(terminalView) ?? false
        lxTerminalLog("pane.mouseDown focusCanvas pane=\(paneID.uuidString) accepted=\(accepted)")
        onActivated?(paneID)
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let paneTrackingArea {
            removeTrackingArea(paneTrackingArea)
        }
        let area = NSTrackingArea(
            rect: paneControlsHoverRect,
            options: [.activeInKeyWindow, .mouseEnteredAndExited],
            owner: self
        )
        addTrackingArea(area)
        paneTrackingArea = area
    }

    override func mouseEntered(with event: NSEvent) {
        paneHovered = true
        updatePaneControlsVisibility()
    }

    override func mouseExited(with event: NSEvent) {
        paneHovered = false
        updatePaneControlsVisibility()
    }

    override func layout() {
        super.layout()
        dragHandle.frame = NSRect(
            x: max(0, (bounds.width - 34) / 2),
            y: max(0, bounds.height - 23),
            width: min(34, bounds.width),
            height: min(20, bounds.height)
        )
        closeButton.frame = NSRect(
            x: max(0, bounds.width - 30),
            y: max(0, bounds.height - 27),
            width: min(24, bounds.width),
            height: min(24, bounds.height)
        )
        let searchWidth = min(460, max(320, bounds.width - 24))
        searchBar.frame = NSRect(
            x: max(12, bounds.width - searchWidth - 12),
            y: max(12, bounds.height - 75),
            width: searchWidth,
            height: 46
        )
        updateDropOverlayFrame()
    }

    private var paneControlsHoverRect: NSRect {
        let height = min(32, bounds.height)
        return NSRect(x: 0, y: bounds.height - height, width: bounds.width, height: height)
    }

    override func keyDown(with event: NSEvent) {
        if !consumeKeyDown(event, source: "pane") {
            lxTerminalLog("pane.keyDown pass pane=\(paneID.uuidString) keyCode=\(event.keyCode)")
            super.keyDown(with: event)
        }
    }

    /// Re-apply the chrome colors this view's layers are holding a copy of.
    /// Layer colors are snapshots, so a scheme change has to walk them.
    func refreshChromeColors() {
        layer?.backgroundColor = NSColor.lxTerminalBackground.cgColor
        terminalView.layer?.backgroundColor = NSColor.lxTerminalBackground.cgColor
        session.refreshFrame()
        terminalView.refreshVisualColors()
        needsDisplay = true
    }

    func automationSnapshot(in root: NSView, active: Bool) -> [String: Any] {
        let rect = convert(bounds, to: root)
        return [
            "paneId": paneID.uuidString,
            "session": session.startedSession,
            "active": active,
            "visible": !isHidden && rect.width > 1 && rect.height > 1,
            "frame": [
                "x": rect.minX,
                "y": rect.minY,
                "width": rect.width,
                "height": rect.height,
            ],
            "grid": terminalView.automationSnapshot(),
        ]
    }

    private func setupTerminalView() {
        terminalView.translatesAutoresizingMaskIntoConstraints = false
        applySettings(LingXiaTerminalSettings.load())
    }

    /// Adopt a configuration. The theme is already in effect — the engine
    /// applies it — so only what the platform draws is set here.
    private func applySettings(_ settings: LingXiaTerminalSettings) {
        font = settings.makeFont()
        terminalView.font = font
        terminalView.lineHeightScale = settings.font.lineHeight
        terminalView.ligatures = settings.font.ligatures
        terminalView.optionAsAlt = settings.keyboard.optionAsAlt
        terminalView.copyOnSelect = settings.selection.copyOnSelect
    }

    func showContextMenu(fromWindowEvent event: NSEvent) {
        terminalView.showContextMenu(fromWindowEvent: event)
    }

    private func setupLayout() {
        addSubview(terminalView)
        addSubview(linkLabel, positioned: .above, relativeTo: terminalView)
        dropOverlay.isHidden = true
        dropOverlay.wantsLayer = true
        addSubview(dropOverlay, positioned: .above, relativeTo: linkLabel)
        searchBar.isHidden = true
        addSubview(searchBar, positioned: .above, relativeTo: dropOverlay)
        dragHandle.isHidden = true
        addSubview(dragHandle, positioned: .above, relativeTo: searchBar)
        closeButton.isHidden = true
        addSubview(closeButton, positioned: .above, relativeTo: dragHandle)
        NSLayoutConstraint.activate([
            terminalView.topAnchor.constraint(equalTo: topAnchor),
            terminalView.leadingAnchor.constraint(equalTo: leadingAnchor),
            terminalView.trailingAnchor.constraint(equalTo: trailingAnchor),
            terminalView.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
    }

    @objc private func closePane() {
        onCloseRequested?(paneID)
    }

    private func updatePaneControlsVisibility() {
        let visible = paneControlsEnabled && paneHovered
        dragHandle.isHidden = !visible
        closeButton.isHidden = !visible
    }

    private func beginPaneDrag(with event: NSEvent) {
        let pasteboardItem = NSPasteboardItem()
        pasteboardItem.setString(paneID.uuidString, forType: .lxTerminalPane)
        let draggingItem = NSDraggingItem(pasteboardWriter: pasteboardItem)
        let imageSize = NSSize(width: 32, height: 18)
        let image = NSImage(size: imageSize, flipped: false) { rect in
            NSColor.lxTerminalChromeRaised.withAlphaComponent(0.94).setFill()
            NSBezierPath(
                roundedRect: rect.insetBy(dx: 1, dy: 1),
                xRadius: 6,
                yRadius: 6
            ).fill()
            NSColor.lxTerminalAccent.withAlphaComponent(0.8).setFill()
            let diameter: CGFloat = 3
            let spacing: CGFloat = 4
            let totalWidth = diameter * 3 + spacing * 2
            for index in 0..<3 {
                NSBezierPath(
                    ovalIn: NSRect(
                        x: (rect.width - totalWidth) / 2 + CGFloat(index) * (diameter + spacing),
                        y: (rect.height - diameter) / 2,
                        width: diameter,
                        height: diameter
                    )
                ).fill()
            }
            return true
        }
        let point = convert(event.locationInWindow, from: nil)
        draggingItem.setDraggingFrame(
            NSRect(
                x: point.x - imageSize.width / 2,
                y: point.y - imageSize.height / 2,
                width: imageSize.width,
                height: imageSize.height
            ),
            contents: image
        )
        let session = beginDraggingSession(with: [draggingItem], event: event, source: self)
        session.animatesToStartingPositionsOnCancelOrFail = true
        session.draggingFormation = .none
        lxTerminalLog("pane.drag begin pane=\(paneID.uuidString)")
    }

    func draggingSession(
        _ session: NSDraggingSession,
        sourceOperationMaskFor context: NSDraggingContext
    ) -> NSDragOperation {
        .move
    }

    func ignoreModifierKeys(for session: NSDraggingSession) -> Bool {
        true
    }

    func draggingSession(
        _ session: NSDraggingSession,
        endedAt screenPoint: NSPoint,
        operation: NSDragOperation
    ) {
        lxTerminalLog("pane.drag end pane=\(paneID.uuidString) moved=\(operation == .move)")
    }

    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation {
        updateDropTarget(sender)
    }

    override func draggingUpdated(_ sender: any NSDraggingInfo) -> NSDragOperation {
        updateDropTarget(sender)
    }

    override func draggingExited(_ sender: (any NSDraggingInfo)?) {
        clearDropTarget()
    }

    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        if let text = droppedText(sender) {
            focusTerminal()
            terminalView.insert(text)
            return true
        }
        guard let sourceID = draggedPaneID(from: sender),
              sourceID != paneID,
              let dropDirection else {
            clearDropTarget()
            return false
        }
        clearDropTarget()
        let moved = onPaneMoveRequested?(sourceID, paneID, dropDirection) ?? false
        lxTerminalLog(
            "pane.drag drop source=\(sourceID.uuidString) target=\(paneID.uuidString) direction=\(dropDirection) moved=\(moved)"
        )
        return moved
    }

    /// The dropped files' paths, or the dropped text. Nil for a pane.
    private func droppedText(_ sender: any NSDraggingInfo) -> String? {
        let pasteboard = sender.draggingPasteboard
        guard !terminalView.readOnly, draggedPaneID(from: sender) == nil else { return nil }
        let files = pasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true])
        if let files = files as? [URL], !files.isEmpty {
            return files.map { terminalQuotedPath($0.path).toString() }.joined()
        }
        return pasteboard.string(forType: .string).flatMap { $0.isEmpty ? nil : $0 }
    }

    private func updateDropTarget(_ sender: any NSDraggingInfo) -> NSDragOperation {
        if draggedPaneID(from: sender) == nil {
            clearDropTarget()
            return droppedText(sender) == nil ? [] : .copy
        }
        guard let sourceID = draggedPaneID(from: sender),
              sourceID != paneID,
              onPaneMoveRequested != nil else {
            clearDropTarget()
            return []
        }
        let point = convert(sender.draggingLocation, from: nil)
        dropDirection = nearestDropDirection(to: point, keeping: dropDirection)
        dropOverlay.isHidden = dropDirection == nil
        if dropDirection != nil {
            updateDropOverlayFrame()
            return .move
        }
        return []
    }

    private func draggedPaneID(from sender: any NSDraggingInfo) -> UUID? {
        guard let value = sender.draggingPasteboard.string(forType: .lxTerminalPane) else {
            return nil
        }
        return UUID(uuidString: value)
    }

    private func nearestDropDirection(
        to point: NSPoint,
        keeping current: LingXiaTerminalSplitDirection?
    ) -> LingXiaTerminalSplitDirection? {
        let width = max(bounds.width, 1)
        let height = max(bounds.height, 1)
        let x = min(max(point.x / width, 0), 1)
        let y = min(max(point.y / height, 0), 1)
        let candidates: [(distance: CGFloat, direction: LingXiaTerminalSplitDirection)] = [
            (x, .left),
            (1 - x, .right),
            (1 - y, .up),
            (y, .down),
        ]
        guard let nearest = candidates.min(by: { $0.distance < $1.distance }) else {
            return nil
        }
        let zone: CGFloat = 0.35
        let hysteresis: CGFloat = 0.06
        if let current,
           let currentDistance = candidates.first(where: { $0.direction == current })?.distance,
           currentDistance <= zone + hysteresis,
           (nearest.distance > zone || nearest.distance + hysteresis >= currentDistance) {
            return current
        }
        return nearest.distance <= zone ? nearest.direction : nil
    }

    private func updateDropOverlayFrame() {
        guard let dropDirection else { return }
        switch dropDirection {
        case .left:
            dropOverlay.frame = NSRect(x: 0, y: 0, width: bounds.width / 2, height: bounds.height)
        case .right:
            dropOverlay.frame = NSRect(x: bounds.width / 2, y: 0, width: bounds.width / 2, height: bounds.height)
        case .up:
            dropOverlay.frame = NSRect(x: 0, y: bounds.height / 2, width: bounds.width, height: bounds.height / 2)
        case .down:
            dropOverlay.frame = NSRect(x: 0, y: 0, width: bounds.width, height: bounds.height / 2)
        }
        dropOverlay.needsDisplay = true
    }

    private func clearDropTarget() {
        dropDirection = nil
        dropOverlay.isHidden = true
    }

    private func appendOutput(_ output: String) {
        terminalView.append(output)
    }

    private func showSearch() {
        if searchBar.isHidden {
            searchBar.isHidden = false
            // The text of the last search is still there, and its matches are not.
            searchAgain()
        }
        // A context menu restores its previous responder while dismissing. Focus
        // on the next run-loop turn so Find consistently owns keyboard input.
        DispatchQueue.main.async { [weak self] in
            guard let self, !self.searchBar.isHidden else { return }
            self.searchBar.focus()
        }
    }

    /// The lines moved to other rows, or another screen took their place.
    private func searchAgain() {
        guard !searchBar.isHidden else { return }
        performSearch(searchBar.identity, reveal: false)
    }

    private func hideSearch() {
        searchBar.isHidden = true
        session.cancelSearch()
        searchResults = LingXiaTerminalSearchResults(matches: [], total: 0, truncated: false, cancelled: false)
        activeSearchMatch = nil
        terminalView.applySearch(matches: [], active: nil)
        focusTerminal()
    }

    private func performSearch(_ search: LingXiaTerminalSearch, reveal: Bool = true) {
        guard !search.query.isEmpty else {
            session.cancelSearch()
            searchResults = LingXiaTerminalSearchResults(matches: [], total: 0, truncated: false, cancelled: false)
            activeSearchMatch = nil
            terminalView.applySearch(matches: [], active: nil)
            searchBar.setResult(active: nil, total: 0)
            return
        }
        session.search(search) { [weak self] results in
            guard let self, !self.searchBar.isHidden, self.searchBar.identity == search else { return }
            self.searchResults = results
            let last = results.matches.count - 1
            self.activeSearchMatch = last < 0 ? nil : reveal ? 0 : min(self.activeSearchMatch ?? 0, last)
            self.applyActiveSearchMatch(reveal: reveal)
        }
    }

    private func navigateSearch(delta: Int) {
        guard !searchResults.matches.isEmpty else { return }
        let current = activeSearchMatch ?? 0
        activeSearchMatch = (current + delta + searchResults.matches.count) % searchResults.matches.count
        applyActiveSearchMatch()
    }

    private func applyActiveSearchMatch(reveal: Bool = true) {
        searchBar.setResult(active: activeSearchMatch, total: searchResults.total)
        terminalView.applySearch(matches: searchResults.matches, active: activeSearchMatch)
        if reveal, let activeSearchMatch {
            session.scroll(toLine: searchResults.matches[activeSearchMatch].startLine)
        }
    }


}

@MainActor
private final class LingXiaTerminalCanvasView: NSView {
    /// Padding on every side of the grid, in points.
    static let gridInset: CGFloat = 10
    var onInput: ((String) -> Void)?
    /// Pastes text; unless confirmed, asks first when it would run by itself.
    var onPaste: ((String, Bool, @escaping @MainActor @Sendable (LingXiaPTYTerminalSession.PasteResult) -> Void) -> Void)?
    /// Finds the word, or the whole line, at a point.
    fileprivate var onFindUnit: ((LingXiaTerminalLinePoint, Bool) -> (start: LingXiaTerminalLinePoint, end: LingXiaTerminalLinePoint)?)?
    /// Gives a key to the copy mode; the answer is empty if it is off.
    var onCopyModeKey: ((UInt32, String, Bool) -> [Int64])?
    var onCopyModeEnd: (() -> Void)?
    private var inCopyMode = false
    /// Sends a named key with its modifiers.
    var onKey: ((LingXiaTerminalKeyInput) -> Void)?
    /// Keys down that the program was told of, by key code.
    private var keysDown: [UInt16: LingXiaTerminalKeyInput] = [:]
    /// Gives a press to the program if it tracks the mouse, and answers whether it does.
    var onMousePress: ((LingXiaTerminalMouseReport) -> Bool)?
    /// Reports a release or a movement.
    var onMouse: ((LingXiaTerminalMouseReport) -> Void)?
    /// Copies the text between two cells; it may reach outside the viewport.
    var onCopy: ((LingXiaTerminalLinePoint, LingXiaTerminalLinePoint, Bool) -> Void)?
    var onFocusChanged: ((Bool) -> Void)?
    var onActivated: (() -> Void)?
    var onSplitRequested: ((LingXiaTerminalSplitDirection) -> Void)?
    var onResize: ((UInt16, UInt16, UInt16, UInt16) -> Void)?
    var onScroll: ((Int, Int, UInt8, UInt16, UInt16, Bool) -> Void)?
    var onTitleEditRequested: (() -> Void)?
    /// The width or the screen changed, so rows found before are others now.
    var onReflow: (() -> Void)?
    var onAction: ((String) -> Void)?
    /// Asks for a tab with the shell of that name.
    var onNewTab: ((String) -> Void)?
    var onScreenText: (() -> LingXiaTerminalScreenText?)?
    var copyOnSelect = false
    private var screenText: LingXiaTerminalScreenText?
    private var textChangeAnnounced = false
    /// Finds the link in a cell (absolute line, column) and answers on the main actor.
    var onFindLink: ((Int64, Int, Bool, @escaping @MainActor @Sendable (LingXiaTerminalLink?) -> Void) -> Void)?
    /// The label of the link under the pointer and where its row is, or nil once there is none.
    var onLinkShown: ((String?, NSRect) -> Void)?
    var zoomed = false
    /// The tab has other panes.
    var hasSiblings = false

    var font = LingXiaTerminalFont.regular() {
        didSet {
            recalculateGridSize()
            setNeedsRender()
        }
    }

    /// Multiplier on the font's natural line height, from configuration.
    var lineHeightScale: CGFloat = 1 {
        didSet {
            recalculateGridSize()
            setNeedsRender()
        }
    }

    private var cols = 120
    private var rows = 32
    private var cursorRow = 0
    private var cursorCol = 0
    private var cursorVisible = true
    private var cursorMoved = ProcessInfo.processInfo.systemUptime
    private var blinkScheduled = false
    private var cursorStyle = "block"
    private var alternateScreen = false
    private var scrollbar: LingXiaTerminalScrollbar?
    private var scrollbarVisible = false
    private var scrollbarVisibilityToken: UInt64 = 0
    private var charSize = NSSize(width: 7.2, height: 15)
    private typealias GridSize = (cols: UInt16, rows: UInt16, cellWidth: UInt16, cellHeight: UInt16)
    private var gridSize: GridSize?
    private var lastSentSize: GridSize?
    private var sendingSize = false
    private var selectionAnchor: LingXiaTerminalLinePoint?
    private var selectionFocus: LingXiaTerminalLinePoint?
    /// Where the pointer is while it drags a selection, in view coordinates.
    private var selectionPointer: NSPoint?
    /// The word or line the selection started with.
    private var selectionUnit: (start: LingXiaTerminalLinePoint, end: LingXiaTerminalLinePoint)?
    private var selectionByLine = false
    /// The same columns of every line, as Option asks for.
    private var selectionIsBlock = false
    private var autoscrollTimer: Timer?
    /// Buttons whose press went to the program: their movement and release do too.
    private var programButtons: [LingXiaTerminalMouseReport.Button] = []
    /// The cell last reported to the program.
    private var programCell: LingXiaTerminalGridPoint?
    private var scrollRowRemainder: CGFloat = 0
    private var scrollColumnRemainder: CGFloat = 0
    private(set) var readOnly = false
    private var markedText = NSMutableAttributedString()
    private var markedTextSelection = NSRange(location: 0, length: 0)
    private var keyTextAccumulator: [String]?
    private let renderer = LingXiaTerminalMetalRenderer()
    private var redrawingMissed = false
    private var frame_: LingXiaTerminalGPUFrame?
    private var terminalImages: [UInt32: CGImage] = [:]
    private var imagePlacements: [LingXiaTerminalImagePlacement] = []
    private var imagePreviewController: LingXiaTerminalImagePreviewController?
    private var pressedImageID: UInt32?
    private var searchMatches: [LingXiaTerminalSearchMatch] = []
    private var activeSearchMatch: Int?
    private var renderScheduled = false
    /// The link under the pointer while Command is held.
    private var shownLink: LingXiaTerminalLink?
    /// The cell last looked up; an answer for another one comes too late.
    private var linkCell: (line: Int64, col: Int)?
    /// Command was down at the press, and the pointer has not left the cell since.
    private var linkPress: (line: Int64, col: Int)?
    private var linkTrackingArea: NSTrackingArea?
    nonisolated(unsafe) private var modifierMonitor: Any?
    /// Option sends Alt instead of typing its characters; comes from configuration.
    var optionAsAlt = false
    /// Shape runs with the font's ligatures; comes from configuration.
    var ligatures = true {
        didSet { setNeedsRender() }
    }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layerContentsRedrawPolicy = .onSetNeedsDisplay
        if renderer == nil {
            LXLog.error("terminal GPU renderer unavailable", category: "MacTerminal")
            layer?.backgroundColor = NSColor.lxTerminalBackground.cgColor
        }
    }

    /// The grid is drawn by Metal, so the view's backing store *is* the
    /// drawable — there is no CoreGraphics pass over the cells at all.
    override func makeBackingLayer() -> CALayer {
        guard let renderer else { return super.makeBackingLayer() }
        let layer = renderer.makeLayer()
        layer.contentsScale = backingScale
        return layer
    }

    /// A custom backing layer makes this view *layer-hosting*: AppKit never
    /// calls `draw(_:)` or `updateLayer()` for it, so redraws are scheduled
    /// here instead of through `needsDisplay`.
    private func setNeedsRender() {
        guard !renderScheduled else { return }
        renderScheduled = true
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.renderScheduled = false
            self.renderGPUFrame()
        }
    }

    /// Theme chrome and the engine frame move on separate lightweight polls.
    /// Repaint the current frame immediately so cursor/selection colors do not
    /// wait for PTY input; the next engine frame then supplies the new palette.
    func refreshVisualColors() {
        needsDisplay = true
        setNeedsRender()
    }

    func automationSnapshot() -> [String: Any] {
        let frame = frame_ ?? LingXiaTerminalGPUFrame()
        return [
            "cols": cols,
            "rows": rows,
            "generation": frame.generation,
            "defaultForeground": frame.defaultForeground,
            "defaultBackground": frame.defaultBackground,
            "cursorRow": cursorRow,
            "cursorCol": cursorCol,
            "cursorVisible": cursorVisible,
            "cursorStyle": cursorStyle,
        ]
    }

    /// AppKit never calls this while the view is on screen — a layer-hosting
    /// view draws through its own layer. It runs only when something replays
    /// the view tree through CoreGraphics, which is exactly what window
    /// screenshot automation does, and which cannot see a Metal layer. Render
    /// the same frame offscreen so captures show the terminal rather than a
    /// blank rectangle.
    override func draw(_ dirtyRect: NSRect) {
        guard let renderer, let context = NSGraphicsContext.current?.cgContext else { return }
        guard let image = renderer.image(frame: frame_ ?? LingXiaTerminalGPUFrame(), context: renderContext()) else {
            return
        }
        context.draw(image, in: bounds)
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        // Cells are whole device pixels, so another scale means other metrics.
        recalculateGridSize()
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        setNeedsRender()
    }

    private var metalLayer: CAMetalLayer? { layer as? CAMetalLayer }

    /// Hand the engine's frame to the GPU. Nothing is converted per cell:
    /// the renderer walks the same buffers the engine produced.
    func applyFrame(_ frame: LingXiaTerminalGPUFrame) {
        // Another width wraps the text anew, so the rows selected now hold other text; the
        // alternate screen has rows of its own.
        if max(1, frame.cols) != cols || frame.alternateScreen != alternateScreen {
            selectionAnchor = nil
            selectionFocus = nil
            onReflow?()
        }
        cols = max(1, frame.cols)
        rows = max(1, frame.rows)
        if frame.cursorRow != cursorRow || frame.cursorCol != cursorCol
            || frame.cursorBlinking != frame_?.cursorBlinking {
            cursorMoved = ProcessInfo.processInfo.systemUptime
        }
        cursorRow = frame.cursorRow
        cursorCol = frame.cursorCol
        cursorVisible = frame.cursorVisible
        cursorStyle = ["block", "bar", "underline", "block-hollow"][Int(min(frame.cursorStyle, 3))]
        alternateScreen = frame.alternateScreen
        if frame.scrollbarTotal > 0 {
            scrollbar = LingXiaTerminalScrollbar(
                total: frame.scrollbarTotal,
                offset: frame.scrollbarOffset,
                len: frame.scrollbarLen
            )
        } else {
            scrollbar = nil
        }
        frame_ = frame
        if let selectionPointer {
            extendSelection(to: linePoint(for: selectionPointer))
        }
        // The text under a pointer at rest may be another one now.
        if linkCell != nil {
            updateLink(at: nil, modifiers: NSEvent.modifierFlags)
        }
        if hasMarkedText() {
            inputContext?.invalidateCharacterCoordinates()
        }
        screenTextChanged()
        setNeedsRender()
    }

    func applyImages(_ snapshot: LingXiaTerminalImageSnapshot) {
        guard snapshot.changed else { return }
        terminalImages = Dictionary(uniqueKeysWithValues: snapshot.images.compactMap { image in
            guard let png = image.pngBase64 else {
                return terminalImages[image.id].map { (image.id, $0) }
            }
            guard let data = Data(base64Encoded: png),
                  let decoded = NSImage(data: data) else { return nil }
            var rect = NSRect(origin: .zero, size: decoded.size)
            guard let cgImage = decoded.cgImage(forProposedRect: &rect, context: nil, hints: nil) else {
                return nil
            }
            return (image.id, cgImage)
        })
        imagePlacements = snapshot.placements.filter { terminalImages[$0.imageId] != nil }.sorted { lhs, rhs in
            if lhs.zIndex != rhs.zIndex { return lhs.zIndex < rhs.zIndex }
            if lhs.imageId != rhs.imageId { return lhs.imageId < rhs.imageId }
            return lhs.placementId < rhs.placementId
        }
        renderer?.updateImages(terminalImages)
        setNeedsRender()
    }

    func clearImages() {
        terminalImages.removeAll(keepingCapacity: false)
        imagePlacements.removeAll(keepingCapacity: false)
        renderer?.updateImages([:])
        setNeedsRender()
    }

    func applySearch(matches: [LingXiaTerminalSearchMatch], active: Int?) {
        searchMatches = matches
        activeSearchMatch = active
        setNeedsRender()
    }

    private var isShown: Bool { window != nil && !isHiddenOrHasHiddenAncestor }

    /// A terminal nobody sees, such as one in another tab, keeps no window-sized buffers.
    private func releaseBuffersIfHidden() {
        // A view on its way to another place in the window leaves the window for a moment.
        DispatchQueue.main.async { [weak self] in
            guard let self, !self.isShown else { return }
            self.renderer?.releaseBuffers()
        }
    }

    private func renderGPUFrame() {
        guard isShown else { return }
        guard let renderer, let metalLayer else { return }
        let scale = backingScale
        metalLayer.contentsScale = scale
        let size = bounds.size
        guard size.width > 0, size.height > 0 else { return }
        renderer.render(frame: frame_ ?? LingXiaTerminalGPUFrame(), context: renderContext(), in: metalLayer)
        // Once: a screen with more glyphs than the atlas holds would never be done.
        if renderer.missedGlyphs, !redrawingMissed {
            redrawingMissed = true
            setNeedsRender()
        } else {
            redrawingMissed = false
        }
    }

    private func renderContext() -> LingXiaTerminalRenderContext {
        let scale = backingScale
        var context = LingXiaTerminalRenderContext(
            cellSize: charSize,
            baseline: terminalBaselineOffset(),
            font: font,
            scale: scale,
            viewSize: bounds.size
        )
        context.inset = Self.gridInset
        context.selection = selectionSpans()
        context.selectionColor = NSColor.lxTerminalSelectionBackground
        context.selectionForegroundColor = NSColor.lxTerminalSelectionForeground
        context.searchHighlights = searchHighlightSpans()
        context.linkSpans = linkSpans()
        context.cursorColor = NSColor.lxTerminalCursor
        context.focused = window?.isKeyWindow == true && window?.firstResponder === self
        context.drawCursor = !hasMarkedText() && frame_?.exited != true
        if context.focused, context.drawCursor, cursorVisible, frame_?.cursorBlinking == true {
            context.drawCursor = blink()
        }
        context.markedText = markedText.string.isEmpty ? nil : markedText.string
        context.markedTextOrigin = LingXiaTerminalGridPoint(row: cursorRow, col: cursorCol)
        context.scrollbarColor = scrollbarVisible
            ? NSColor.lxTerminalForeground.withAlphaComponent(0.28)
            : NSColor.clear
        context.ligatures = ligatures
        context.images = visibleImagePlacements()
        return context
    }

    /// Whether the blinking cursor shows now. Draws again when that changes.
    private func blink() -> Bool {
        let since = ProcessInfo.processInfo.systemUptime - cursorMoved
        let left = terminalCursorBlink(UInt64(max(0, since * 1000)))
        if left != 0, !blinkScheduled {
            blinkScheduled = true
            DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(Int(abs(left)))) { [weak self] in
                self?.blinkScheduled = false
                self?.setNeedsRender()
            }
        }
        return left >= 0
    }

    /// Selection as row spans, the form the renderer draws.
    private func selectionSpans() -> [(row: Int, startCol: Int, endCol: Int)] {
        guard let selection = normalizedSelection() else { return [] }
        let top = topRow
        let first = max(selection.start.line, top)
        let last = min(selection.end.line, top + Int64(rows) - 1)
        guard first <= last else { return [] }
        return (first...last).compactMap { line in
            let startCol = selectionIsBlock || line == selection.start.line ? selection.start.col : 0
            let endCol = selectionIsBlock || line == selection.end.line ? selection.end.col : cols
            guard endCol > startCol else { return nil }
            return (row: Int(line - top), startCol: startCol, endCol: min(endCol, cols))
        }
    }

    /// The first visible row, counted from the oldest scrollback line.
    private var topLine: Int64 {
        Int64(clamping: frame_?.scrollbarOffset ?? 0)
    }

    /// The first visible row, numbered from the start of the session.
    private var topRow: Int64 {
        topLine + (frame_?.firstLine ?? 0)
    }

    private func linkSpans() -> [(row: Int, startCol: Int, endCol: Int)] {
        guard let shownLink else { return [] }
        let top = topLine
        return shownLink.spans.compactMap { span in
            guard span.line >= top, span.line < top + Int64(rows) else { return nil }
            return (row: Int(span.line - top), startCol: span.startCol, endCol: min(span.endCol, cols))
        }
    }

    /// The cell under a point, or nil outside the grid.
    private func linkCell(at point: NSPoint) -> (line: Int64, col: Int)? {
        let grid = bounds.insetBy(dx: Self.gridInset, dy: Self.gridInset)
        guard grid.contains(point) else { return nil }
        let cell = gridPoint(for: point)
        guard cell.col < cols else { return nil }
        return (topLine + Int64(cell.row), cell.col)
    }

    /// Looks for the link under the pointer while Command is held; without a point, where the
    /// pointer is now.
    private func updateLink(at point: NSPoint?, modifiers: NSEvent.ModifierFlags) {
        guard terminalHasLinks() else { return }
        let point = point ?? window.map { convert($0.mouseLocationOutsideOfEventStream, from: nil) }
        // Not while a selection is dragged.
        guard modifiers.contains(.command), NSEvent.pressedMouseButtons & 1 == 0 || linkPress != nil,
              let point, let cell = linkCell(at: point) else {
            clearLink()
            return
        }
        linkCell = cell
        if let shownLink, !shownLink.covers(line: cell.line, col: cell.col) {
            show(link: nil)
        }
        onFindLink?(cell.line, cell.col, false) { [weak self] link in
            guard let self, let current = self.linkCell, current == cell else { return }
            self.show(link: link)
        }
    }

    private func show(link: LingXiaTerminalLink?) {
        guard link != shownLink else { return }
        shownLink = link
        window?.invalidateCursorRects(for: self)
        setNeedsRender()
        let row = linkSpans().first { span in linkCell.map { $0.line == topLine + Int64(span.row) } ?? true }
        guard let link, let row else {
            onLinkShown?(nil, .zero)
            return
        }
        onLinkShown?(link.label, rect(of: row))
    }

    private func rect(of span: (row: Int, startCol: Int, endCol: Int)) -> NSRect {
        NSRect(
            x: Self.gridInset + CGFloat(span.startCol) * charSize.width,
            y: bounds.height - Self.gridInset - CGFloat(span.row + 1) * charSize.height,
            width: CGFloat(span.endCol - span.startCol) * charSize.width,
            height: charSize.height
        )
    }

    override func resetCursorRects() {
        super.resetCursorRects()
        for span in linkSpans() {
            addCursorRect(rect(of: span), cursor: .pointingHand)
        }
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let linkTrackingArea {
            removeTrackingArea(linkTrackingArea)
        }
        let area = NSTrackingArea(
            rect: .zero,
            options: [.activeInKeyWindow, .inVisibleRect, .mouseMoved, .mouseEnteredAndExited],
            owner: self
        )
        addTrackingArea(area)
        linkTrackingArea = area
    }

    override func mouseEntered(with event: NSEvent) {
        // `flagsChanged` goes to the focused view, which may be another pane.
        guard modifierMonitor == nil, terminalHasLinks() else { return }
        modifierMonitor = NSEvent.addLocalMonitorForEvents(matching: .flagsChanged) { [weak self] event in
            self?.updateLink(at: nil, modifiers: event.modifierFlags)
            return event
        }
        updateLink(at: nil, modifiers: event.modifierFlags)
    }

    override func mouseMoved(with event: NSEvent) {
        updateLink(at: convert(event.locationInWindow, from: nil), modifiers: event.modifierFlags)
        hoverProgram(event)
    }

    override func mouseExited(with event: NSEvent) {
        stopLinks()
    }

    private func stopLinks() {
        if let modifierMonitor {
            NSEvent.removeMonitor(modifierMonitor)
            self.modifierMonitor = nil
        }
        clearLink()
    }

    private func clearLink() {
        linkCell = nil
        show(link: nil)
    }

    /// Opens the link in the cell pressed, the one shown if there is one.
    private func openLink(at cell: (line: Int64, col: Int)) {
        if let shownLink, shownLink.covers(line: cell.line, col: cell.col) {
            _ = terminalOpenLink(shownLink.target)
            return
        }
        onFindLink?(cell.line, cell.col, true) { link in
            if let link {
                _ = terminalOpenLink(link.target)
            }
        }
    }

    private func searchHighlightSpans() -> [(row: Int, startCol: Int, endCol: Int, active: Bool)] {
        guard let frame = frame_ else { return [] }
        let top = topRow
        let bottom = top + Int64(frame.rows)
        var spans: [(row: Int, startCol: Int, endCol: Int, active: Bool)] = []
        for (index, match) in searchMatches.enumerated() {
            let first = max(match.startLine, top)
            let last = min(match.endLine, bottom - 1)
            guard first <= last else { continue }
            for line in first...last {
                let start = line == match.startLine ? Int(match.startCol) : 0
                let end = line == match.endLine ? Int(match.endCol) : frame.cols
                if end > start {
                    spans.append((
                        row: Int(line - top),
                        startCol: start,
                        endCol: min(end, frame.cols),
                        active: index == activeSearchMatch
                    ))
                }
            }
        }
        return spans
    }

    private func visibleImagePlacements() -> [LingXiaTerminalRenderImagePlacement] {
        guard let frame = frame_ else { return [] }
        let top = topRow
        let physical = imagePlacements.compactMap { placement -> LingXiaTerminalRenderImagePlacement? in
            guard !placement.virtualPlacement else { return nil }
            let row = placement.line - top
            let visible = placement.alternateScreen == frame.alternateScreen
                && row < Int64(frame.rows)
                && row + Int64(placement.rows) > 0
            guard visible else { return nil }
            return LingXiaTerminalRenderImagePlacement(
                imageID: placement.imageId,
                rect: CGRect(
                    x: CGFloat(placement.col) * charSize.width + CGFloat(placement.xOffset) / backingScale,
                    y: CGFloat(row) * charSize.height + CGFloat(placement.yOffset) / backingScale,
                    width: CGFloat(placement.columns) * charSize.width,
                    height: CGFloat(placement.rows) * charSize.height
                ),
                source: CGRect(
                    x: CGFloat(placement.sourceX),
                    y: CGFloat(placement.sourceY),
                    width: CGFloat(placement.sourceWidth),
                    height: CGFloat(placement.sourceHeight)
                ),
                zIndex: placement.zIndex
            )
        }
        return (physical + unicodePlaceholderPlacements(frame: frame)).sorted { lhs, rhs in
            if lhs.zIndex != rhs.zIndex { return lhs.zIndex < rhs.zIndex }
            return lhs.imageID < rhs.imageID
        }
    }

    private struct PlaceholderCell {
        let imageID: UInt32
        let placementID: UInt32
        let imageRow: Int
        let imageCol: Int
    }

    private func unicodePlaceholderPlacements(
        frame: LingXiaTerminalGPUFrame
    ) -> [LingXiaTerminalRenderImagePlacement] {
        let prototypes = imagePlacements.filter(\.virtualPlacement)
        guard !prototypes.isEmpty else { return [] }
        var result: [LingXiaTerminalRenderImagePlacement] = []
        for row in 0..<frame.rows {
            var previous: PlaceholderCell?
            for col in 0..<frame.cols {
                guard let cell = frame.cell(row: row, col: col) else { continue }
                let scalars = Array(frame.clusterString(cell).unicodeScalars)
                guard scalars.first?.value == 0x10EEEE else {
                    previous = nil
                    continue
                }
                let diacritics = Array(scalars.dropFirst().prefix(3))
                let colorImageID = cell.fg >> 8
                let placementID = cell.underlineColor >> 8
                var imageRow = diacritics.indices.contains(0)
                    ? Self.placeholderDiacriticIndex(diacritics[0].value)
                    : nil
                var imageCol = diacritics.indices.contains(1)
                    ? Self.placeholderDiacriticIndex(diacritics[1].value)
                    : nil
                var highByte = diacritics.indices.contains(2)
                    ? Self.placeholderDiacriticIndex(diacritics[2].value)
                    : nil
                if let highByte, highByte > UInt8.max { continue }
                if let previous,
                   previous.imageID & 0x00FF_FFFF == colorImageID,
                   previous.placementID == placementID {
                    if imageRow == nil {
                        imageRow = previous.imageRow
                        imageCol = previous.imageCol + 1
                        highByte = Int(previous.imageID >> 24)
                    } else if imageCol == nil, imageRow == previous.imageRow {
                        imageCol = previous.imageCol + 1
                        highByte = Int(previous.imageID >> 24)
                    } else if highByte == nil,
                              imageRow == previous.imageRow,
                              imageCol == previous.imageCol + 1 {
                        highByte = Int(previous.imageID >> 24)
                    }
                }
                let resolvedRow = imageRow ?? 0
                let resolvedCol = imageCol ?? 0
                let imageID = colorImageID | UInt32(highByte ?? 0) << 24
                let decoded = PlaceholderCell(
                    imageID: imageID,
                    placementID: placementID,
                    imageRow: resolvedRow,
                    imageCol: resolvedCol
                )
                previous = decoded
                let prototype = prototypes.first {
                    $0.imageId == imageID
                        && (placementID == 0 || $0.placementId == placementID)
                }
                guard let prototype,
                      resolvedRow >= 0, resolvedCol >= 0,
                      resolvedRow < Int(prototype.rows),
                      resolvedCol < Int(prototype.columns) else { continue }
                let sourceWidth = CGFloat(prototype.sourceWidth) / CGFloat(prototype.columns)
                let sourceHeight = CGFloat(prototype.sourceHeight) / CGFloat(prototype.rows)
                result.append(LingXiaTerminalRenderImagePlacement(
                    imageID: imageID,
                    rect: CGRect(
                        x: CGFloat(col) * charSize.width,
                        y: CGFloat(row) * charSize.height,
                        width: charSize.width,
                        height: charSize.height
                    ),
                    source: CGRect(
                        x: CGFloat(prototype.sourceX) + CGFloat(resolvedCol) * sourceWidth,
                        y: CGFloat(prototype.sourceY) + CGFloat(resolvedRow) * sourceHeight,
                        width: sourceWidth,
                        height: sourceHeight
                    ),
                    zIndex: prototype.zIndex
                ))
            }
        }
        return result
    }

    private static func placeholderDiacriticIndex(_ scalar: UInt32) -> Int? {
        placeholderDiacriticIndices[scalar]
    }

    /// Kitty's canonical Unicode-placeholder row/column table. The complete
    /// table is required because terminal grids routinely exceed 30 cells.
    private static let placeholderDiacriticIndices: [UInt32: Int] = {
        let diacritics: [UInt32] = [
            0x0305, 0x030D, 0x030E, 0x0310, 0x0312, 0x033D, 0x033E, 0x033F,
            0x0346, 0x034A, 0x034B, 0x034C, 0x0350, 0x0351, 0x0352, 0x0357,
            0x035B, 0x0363, 0x0364, 0x0365, 0x0366, 0x0367, 0x0368, 0x0369,
            0x036A, 0x036B, 0x036C, 0x036D, 0x036E, 0x036F, 0x0483, 0x0484,
            0x0485, 0x0486, 0x0487, 0x0592, 0x0593, 0x0594, 0x0595, 0x0597,
            0x0598, 0x0599, 0x059C, 0x059D, 0x059E, 0x059F, 0x05A0, 0x05A1,
            0x05A8, 0x05A9, 0x05AB, 0x05AC, 0x05AF, 0x05C4, 0x0610, 0x0611,
            0x0612, 0x0613, 0x0614, 0x0615, 0x0616, 0x0617, 0x0657, 0x0658,
            0x0659, 0x065A, 0x065B, 0x065D, 0x065E, 0x06D6, 0x06D7, 0x06D8,
            0x06D9, 0x06DA, 0x06DB, 0x06DC, 0x06DF, 0x06E0, 0x06E1, 0x06E2,
            0x06E4, 0x06E7, 0x06E8, 0x06EB, 0x06EC, 0x0730, 0x0732, 0x0733,
            0x0735, 0x0736, 0x073A, 0x073D, 0x073F, 0x0740, 0x0741, 0x0743,
            0x0745, 0x0747, 0x0749, 0x074A, 0x07EB, 0x07EC, 0x07ED, 0x07EE,
            0x07EF, 0x07F0, 0x07F1, 0x07F3, 0x0816, 0x0817, 0x0818, 0x0819,
            0x081B, 0x081C, 0x081D, 0x081E, 0x081F, 0x0820, 0x0821, 0x0822,
            0x0823, 0x0825, 0x0826, 0x0827, 0x0829, 0x082A, 0x082B, 0x082C,
            0x082D, 0x0951, 0x0953, 0x0954, 0x0F82, 0x0F83, 0x0F86, 0x0F87,
            0x135D, 0x135E, 0x135F, 0x17DD, 0x193A, 0x1A17, 0x1A75, 0x1A76,
            0x1A77, 0x1A78, 0x1A79, 0x1A7A, 0x1A7B, 0x1A7C, 0x1B6B, 0x1B6D,
            0x1B6E, 0x1B6F, 0x1B70, 0x1B71, 0x1B72, 0x1B73, 0x1CD0, 0x1CD1,
            0x1CD2, 0x1CDA, 0x1CDB, 0x1CE0, 0x1DC0, 0x1DC1, 0x1DC3, 0x1DC4,
            0x1DC5, 0x1DC6, 0x1DC7, 0x1DC8, 0x1DC9, 0x1DCB, 0x1DCC, 0x1DD1,
            0x1DD2, 0x1DD3, 0x1DD4, 0x1DD5, 0x1DD6, 0x1DD7, 0x1DD8, 0x1DD9,
            0x1DDA, 0x1DDB, 0x1DDC, 0x1DDD, 0x1DDE, 0x1DDF, 0x1DE0, 0x1DE1,
            0x1DE2, 0x1DE3, 0x1DE4, 0x1DE5, 0x1DE6, 0x1DFE, 0x20D0, 0x20D1,
            0x20D4, 0x20D5, 0x20D6, 0x20D7, 0x20DB, 0x20DC, 0x20E1, 0x20E7,
            0x20E9, 0x20F0, 0x2CEF, 0x2CF0, 0x2CF1, 0x2DE0, 0x2DE1, 0x2DE2,
            0x2DE3, 0x2DE4, 0x2DE5, 0x2DE6, 0x2DE7, 0x2DE8, 0x2DE9, 0x2DEA,
            0x2DEB, 0x2DEC, 0x2DED, 0x2DEE, 0x2DEF, 0x2DF0, 0x2DF1, 0x2DF2,
            0x2DF3, 0x2DF4, 0x2DF5, 0x2DF6, 0x2DF7, 0x2DF8, 0x2DF9, 0x2DFA,
            0x2DFB, 0x2DFC, 0x2DFD, 0x2DFE, 0x2DFF, 0xA66F, 0xA67C, 0xA67D,
            0xA6F0, 0xA6F1, 0xA8E0, 0xA8E1, 0xA8E2, 0xA8E3, 0xA8E4, 0xA8E5,
            0xA8E6, 0xA8E7, 0xA8E8, 0xA8E9, 0xA8EA, 0xA8EB, 0xA8EC, 0xA8ED,
            0xA8EE, 0xA8EF, 0xA8F0, 0xA8F1, 0xAAB0, 0xAAB2, 0xAAB3, 0xAAB7,
            0xAAB8, 0xAABE, 0xAABF, 0xAAC1, 0xFE20, 0xFE21, 0xFE22, 0xFE23,
            0xFE24, 0xFE25, 0xFE26, 0x10A0F, 0x10A38, 0x1D185, 0x1D186, 0x1D187,
            0x1D188, 0x1D189, 0x1D1AA, 0x1D1AB, 0x1D1AC, 0x1D1AD, 0x1D242, 0x1D243,
            0x1D244,
        ]
        return Dictionary(uniqueKeysWithValues: diacritics.enumerated().map { ($1, $0) })
    }()

    private func imageID(at point: NSPoint) -> UInt32? {
        let renderPoint = CGPoint(x: point.x - Self.gridInset, y: bounds.height - point.y - Self.gridInset)
        return visibleImagePlacements().reversed().first { $0.rect.contains(renderPoint) }?.imageID
    }

    private func preview(image: CGImage, imageID: UInt32) {
        let controller = LingXiaTerminalImagePreviewController(
            image: NSImage(cgImage: image, size: NSSize(width: image.width, height: image.height)),
            title: "Terminal Image \(imageID)"
        )
        imagePreviewController = controller
        controller.showWindow(nil)
        controller.window?.center()
        controller.window?.makeKeyAndOrderFront(nil)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override var acceptsFirstResponder: Bool { true }
    override var canBecomeKeyView: Bool { true }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        true
    }

    override func becomeFirstResponder() -> Bool {
        lxTerminalLog("canvas.becomeFirstResponder bounds=\(String(format: "%.0fx%.0f", bounds.width, bounds.height)) cols=\(cols) rows=\(rows)")
        onActivated?()
        reportFocus()
        setNeedsRender()
        return true
    }

    override func resignFirstResponder() -> Bool {
        lxTerminalLog("canvas.resignFirstResponder")
        keysDown = [:]
        reportFocus()
        setNeedsRender()
        return super.resignFirstResponder()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        lxTerminalLog("canvas.viewDidMoveToWindow hasWindow=\(window != nil) bounds=\(String(format: "%.0fx%.0f", bounds.width, bounds.height))")
        layer?.contentsScale = backingScale
        recalculateGridSize()
        stopLinks()
        endSelectionDrag()
        NotificationCenter.default.removeObserver(self, name: NSWindow.didChangeOcclusionStateNotification, object: nil)
        reportFocus()
        NotificationCenter.default.removeObserver(self, name: NSWindow.didResignKeyNotification, object: nil)
        NotificationCenter.default.removeObserver(self, name: NSWindow.didBecomeKeyNotification, object: nil)
        if let window {
            NotificationCenter.default.addObserver(
                self, selector: #selector(occlusionChanged),
                name: NSWindow.didChangeOcclusionStateNotification, object: window
            )
            NotificationCenter.default.addObserver(
                self, selector: #selector(windowResignedKey),
                name: NSWindow.didResignKeyNotification, object: window
            )
            NotificationCenter.default.addObserver(
                self, selector: #selector(reportFocus),
                name: NSWindow.didBecomeKeyNotification, object: window
            )
            setNeedsRender()
        } else {
            releaseBuffersIfHidden()
        }
    }

    @objc private func windowResignedKey() {
        // After Command-Tab the release of Command goes to another app.
        clearLink()
        reportFocus()
    }

    @objc private func reportFocus() {
        // The window changes its first responder only after both views have answered.
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.onFocusChanged?(self.window?.isKeyWindow == true && self.window?.firstResponder === self)
            self.cursorMoved = ProcessInfo.processInfo.systemUptime
            self.setNeedsRender()
        }
    }

    // A hidden or occluded layer gives no drawable, so its frames are skipped: draw again once shown.
    @objc private func occlusionChanged() {
        setNeedsRender()
    }

    override func viewDidUnhide() {
        super.viewDidUnhide()
        setNeedsRender()
    }

    override func viewDidHide() {
        super.viewDidHide()
        releaseBuffersIfHidden()
    }

    override func mouseDown(with event: NSEvent) {
        lxTerminalLog("canvas.mouseDown keyWindow=\(window?.isKeyWindow ?? false)")
        _ = window?.makeFirstResponder(self)
        onActivated?()
        if pressProgram(.left, event) { return }
        let localPoint = convert(event.locationInWindow, from: nil)
        pressedImageID = imageID(at: localPoint)
        linkPress = event.modifierFlags.contains(.command) ? linkCell(at: localPoint) : nil
        let point = linePoint(for: localPoint)
        if inCopyMode {
            inCopyMode = false
            onCopyModeEnd?()
        }
        switch linkPress == nil ? event.clickCount : 1 {
        case 1 where event.modifierFlags.contains(.shift) && normalizedSelection() != nil:
            extendSelection(to: point)
        case 2...:
            selectionIsBlock = false
            selectionByLine = event.clickCount > 2
            selectionUnit = onFindUnit?(point, selectionByLine)
            selectionAnchor = selectionUnit?.start
            selectionFocus = selectionUnit?.end
        default:
            selectionUnit = nil
            selectionIsBlock = event.modifierFlags.contains(.option)
            selectionAnchor = point
            selectionFocus = point
        }
        selectionPointer = selectionAnchor == nil ? nil : localPoint
        setNeedsRender()
    }

    override func mouseDragged(with event: NSEvent) {
        if moveProgram(event) { return }
        guard selectionPointer != nil else { return }
        pressedImageID = nil
        let localPoint = convert(event.locationInWindow, from: nil)
        selectionPointer = localPoint
        extendSelection(to: linePoint(for: localPoint))
        autoscrollSelection()
        if selectionFocus != selectionAnchor, linkPress != nil {
            linkPress = nil
            clearLink()
        }
        setNeedsRender()
    }

    override func mouseUp(with event: NSEvent) {
        if releaseProgram(.left, event) { return }
        defer {
            pressedImageID = nil
            linkPress = nil
        }
        endSelectionDrag()
        guard selectionAnchor == selectionFocus else {
            if copyOnSelect {
                copy(nil)
            }
            return
        }
        selectionAnchor = nil
        selectionFocus = nil
        setNeedsRender()
        if let linkPress, event.clickCount == 1, terminalHasLinks() {
            openLink(at: linkPress)
            return
        }
        let localPoint = convert(event.locationInWindow, from: nil)
        guard let pressedID = pressedImageID,
              imageID(at: localPoint) == pressedID,
              let image = terminalImages[pressedID] else { return }
        preview(image: image, imageID: pressedID)
    }

    /// Gives a press to the program if it tracks the mouse. With Shift held the press stays the
    /// terminal's, for selecting text and the context menu; Command is never the program's.
    private func pressProgram(_ button: LingXiaTerminalMouseReport.Button, _ event: NSEvent) -> Bool {
        let reserved = event.modifierFlags.contains(.shift) || event.modifierFlags.contains(.command)
        // Another button while one is held is part of the same gesture.
        guard !programButtons.isEmpty || (!readOnly && !reserved) else { return false }
        let report = programReport(.press, button, event)
        guard onMousePress?(report) == true else { return false }
        if !programButtons.contains(button) {
            programButtons.append(button)
        }
        programCell = report.cell
        selectionAnchor = nil
        selectionFocus = nil
        setNeedsRender()
        return true
    }

    /// Reports movement to another cell while the program holds a button.
    private func moveProgram(_ event: NSEvent) -> Bool {
        guard let button = programButtons.first else { return false }
        let report = programReport(.move, button, event)
        if report.cell != programCell {
            programCell = report.cell
            onMouse?(report)
        }
        return true
    }

    private func releaseProgram(_ button: LingXiaTerminalMouseReport.Button, _ event: NSEvent) -> Bool {
        guard let index = programButtons.firstIndex(of: button) else { return false }
        programButtons.remove(at: index)
        onMouse?(programReport(.release, button, event))
        return true
    }

    /// Reports movement without a button, which some programs ask for.
    private func hoverProgram(_ event: NSEvent) {
        guard !readOnly, !event.modifierFlags.contains(.shift), !event.modifierFlags.contains(.command),
              linkCell(at: convert(event.locationInWindow, from: nil)) != nil else { return }
        let report = programReport(.move, .none, event)
        guard report.cell != programCell else { return }
        programCell = report.cell
        onMouse?(report)
    }

    private func programReport(
        _ action: LingXiaTerminalMouseReport.Action,
        _ button: LingXiaTerminalMouseReport.Button,
        _ event: NSEvent
    ) -> LingXiaTerminalMouseReport {
        var cell = gridPoint(for: convert(event.locationInWindow, from: nil))
        // gridPoint allows col == cols, the end of a selection.
        cell.col = min(cell.col, max(0, cols - 1))
        return LingXiaTerminalMouseReport(
            action: action,
            button: button,
            cell: cell,
            modifiers: event.modifierFlags
        )
    }

    override func rightMouseDragged(with event: NSEvent) {
        _ = moveProgram(event)
    }

    override func rightMouseUp(with event: NSEvent) {
        _ = releaseProgram(.right, event)
    }

    override func otherMouseDown(with event: NSEvent) {
        guard event.buttonNumber == 2 else { return super.otherMouseDown(with: event) }
        _ = pressProgram(.middle, event)
    }

    override func otherMouseDragged(with event: NSEvent) {
        _ = moveProgram(event)
    }

    override func otherMouseUp(with event: NSEvent) {
        guard event.buttonNumber == 2 else { return super.otherMouseUp(with: event) }
        _ = releaseProgram(.middle, event)
    }

    override func rightMouseDown(with event: NSEvent) {
        _ = window?.makeFirstResponder(self)
        onActivated?()
        if pressProgram(.right, event) { return }
        lxTerminalLog("canvas.rightMouseDown showContextMenu")
        NSMenu.popUpContextMenu(splitMenu(), with: event, for: self)
    }

    override func scrollWheel(with event: NSEvent) {
        let rows = event.hasPreciseScrollingDeltas
            ? event.scrollingDeltaY / max(charSize.height, 1)
            : event.scrollingDeltaY * 3
        let columns = event.hasPreciseScrollingDeltas
            ? event.scrollingDeltaX / max(charSize.width, 1)
            : event.scrollingDeltaX * 3
        // Fingers on a trackpad never go quite straight.
        if abs(event.scrollingDeltaX) > abs(event.scrollingDeltaY) {
            scrollColumnRemainder += columns
        } else {
            scrollRowRemainder += rows
        }
        let wholeRows = Int(scrollRowRemainder.rounded(.towardZero))
        let wholeColumns = Int(scrollColumnRemainder.rounded(.towardZero))
        guard wholeRows != 0 || wholeColumns != 0 else { return }
        scrollRowRemainder -= CGFloat(wholeRows)
        scrollColumnRemainder -= CGFloat(wholeColumns)
        if wholeRows != 0 {
            revealScrollbar()
        }
        var modifiers: UInt8 = 0
        let bits: [(NSEvent.ModifierFlags, UInt8)] = [(.shift, 1), (.option, 2), (.control, 4)]
        for (flag, bit) in bits where event.modifierFlags.contains(flag) {
            modifiers |= bit
        }
        let point = gridPoint(for: convert(event.locationInWindow, from: nil))
        // gridPoint allows col == cols (selection end-of-line); mouse
        // reports need an in-range column.
        let reportCol = UInt16(min(point.col, max(0, cols - 1)))
        onScroll?(-wholeRows, -wholeColumns, modifiers, reportCol, UInt16(point.row), !readOnly)
    }

    func showContextMenu(fromWindowEvent event: NSEvent) {
        lxTerminalLog("canvas.showContextMenuFromWorkspace")
        _ = window?.makeFirstResponder(self)
        onActivated?()
        NSMenu.popUpContextMenu(splitMenu(), with: event, for: self)
    }

    override func layout() {
        super.layout()
        recalculateGridSize()
    }

    @discardableResult
    func consumeKeyDown(_ event: NSEvent, source: String) -> Bool {
        if consumeEditingShortcut(event, source: source) { return true }
        guard !readOnly else {
            lxTerminalLog("\(source).keyDown ignoredReadOnly keyCode=\(event.keyCode)")
            return true
        }
        return sendMappedKeyDown(event, source: source)
    }

    override func keyDown(with event: NSEvent) {
        if consumeEditingShortcut(event, source: "canvas") { return }
        guard !readOnly else {
            lxTerminalLog("canvas.keyDown ignoredReadOnly keyCode=\(event.keyCode)")
            return
        }

        let markedTextBefore = hasMarkedText()
        if optionAsAlt, !markedTextBefore, let key = LingXiaTerminalKeyMapper.altInput(for: event) {
            press(key, event)
            return
        }
        keyTextAccumulator = []
        interpretKeyEvents([event])
        let committedText = keyTextAccumulator ?? []
        keyTextAccumulator = nil
        let composing = markedTextBefore || hasMarkedText()

        if !committedText.isEmpty {
            for text in committedText where !shouldSuppressComposingControlInput(text, composing: composing) {
                guard !text.isEmpty else { continue }
                lxTerminalLog("canvas.ime commit chars=\(text.count) bytes=\(text.utf8.count)")
                if !composing, committedText.count == 1, text.unicodeScalars.count == 1 {
                    press(LingXiaTerminalKeyMapper.typed(text, by: event), event)
                } else {
                    onInput?(text)
                }
            }
            return
        }

        // While an input method owns the event, cursor movement, deletion, and
        // candidate selection must not leak through to the PTY.
        if composing { return }
        if !sendMappedKeyDown(event, source: "canvas") {
            super.keyDown(with: event)
        }
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard event.type == .keyDown, window?.firstResponder === self else {
            return super.performKeyEquivalent(with: event)
        }
        // AppKit opens the context menu with this one, but programs use it.
        if event.keyCode == 36, event.modifierFlags.intersection(.deviceIndependentFlagsMask) == .control {
            keyDown(with: event)
            return true
        }
        return consumeEditingShortcut(event, source: "canvas") || super.performKeyEquivalent(with: event)
    }

    private func consumeEditingShortcut(_ event: NSEvent, source: String) -> Bool {
        let modifiers = event.modifierFlags
        let character = LingXiaTerminalKeyMapper.shortcutCharacter(for: event)
        let action = terminalShortcut(
            LingXiaTerminalKeyMapper.virtualKey(for: event),
            character,
            modifiers.contains(.shift),
            modifiers.contains(.option),
            modifiers.contains(.control),
            modifiers.contains(.command)
        ).toString()
        if !action.isEmpty {
            lxTerminalLog("\(source).keyDown \(action)")
            if !event.isARepeat || terminalActionRepeats(action) {
                perform(action)
            }
            return true
        }
        if inCopyMode, !modifiers.contains(.command) {
            let own = event.characters(byApplyingModifiers: modifiers.intersection([.shift, .option])) ?? ""
            let latin = modifiers.contains(.shift) ? character.uppercased() : character
            let typed = !own.isEmpty && own.allSatisfy(\.isASCII) ? own : latin
            let ctrl = modifiers.contains(.control)
            showCopyMode(onCopyModeKey?(
                LingXiaTerminalKeyMapper.virtualKey(for: event), ctrl ? character : typed, ctrl
            ) ?? [])
            return true
        }
        guard modifiers.intersection([.command, .shift, .option, .control]) == .command else { return false }
        switch character {
        case "c":
            lxTerminalLog("\(source).keyDown commandCopy")
            copy(nil)
            return true
        case "v":
            lxTerminalLog("\(source).keyDown commandPaste")
            paste(nil)
            return true
        default:
            return false
        }
    }

    private func sendMappedKeyDown(_ event: NSEvent, source: String) -> Bool {
        guard let input = LingXiaTerminalKeyMapper.input(for: event, alternateScreen: alternateScreen) else {
            lxTerminalLog("\(source).keyDown pass keyCode=\(event.keyCode)")
            return false
        }
        lxTerminalLog("\(source).keyDown input keyCode=\(event.keyCode)")
        press(input, event)
        return true
    }

    private func press(_ key: LingXiaTerminalKeyInput, _ event: NSEvent) {
        keysDown[event.keyCode] = key
        onKey?(key)
    }

    override func keyUp(with event: NSEvent) {
        guard var key = keysDown.removeValue(forKey: event.keyCode) else { return }
        key.kind = .release
        key.modifiers = event.modifierFlags
        onKey?(key)
    }

    override func flagsChanged(with event: NSEvent) {
        if !readOnly, !hasMarkedText(), let key = LingXiaTerminalKeyMapper.modifierInput(for: event) {
            onKey?(key)
        }
        super.flagsChanged(with: event)
    }

    @objc func paste(_ sender: Any?) {
        guard !readOnly else {
            lxTerminalLog("canvas.paste ignoredReadOnly")
            return
        }
        guard let text = NSPasteboard.general.string(forType: .string), !text.isEmpty else {
            lxTerminalLog("canvas.paste empty")
            return
        }
        lxTerminalLog("canvas.paste chars=\(text.count)")
        paste(text, confirmed: false)
    }

    /// Pastes text that did not come from the clipboard.
    func insert(_ text: String) {
        paste(text, confirmed: false)
    }

    private func paste(_ text: String, confirmed: Bool) {
        onPaste?(text, confirmed) { [weak self] result in
            switch result {
            case .pasted: break
            case .needsConfirmation: self?.confirmPaste(text)
            case .refused: self?.tellPasteFailed()
            }
        }
    }

    private func tellPasteFailed() {
        guard let window, window.attachedSheet == nil else { return }
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = L10n.string("lx_terminal_paste")
        alert.informativeText = L10n.string("lx_terminal_paste_failed")
        alert.beginSheetModal(for: window)
    }

    private func confirmPaste(_ text: String) {
        guard let window else { return }
        let limit = 400
        // Control characters are drawn: an escape may be the only reason for asking.
        let shown = text.unicodeScalars.prefix(limit).map { scalar -> Character in
            switch scalar.value {
            case 0x09, 0x0A, 0x0D: return Character(scalar)
            case 0x00...0x1F: return Character(UnicodeScalar(0x2400 + scalar.value) ?? "\u{FFFD}")
            case 0x7F: return "\u{2421}"
            case 0x80...0x9F: return "\u{FFFD}"
            default: return Character(scalar)
            }
        }
        let preview = String(shown) + (text.unicodeScalars.count > limit ? "…" : "")
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = L10n.string("lx_terminal_paste")
        alert.informativeText = L10n.string("lx_terminal_paste_confirm", preview)
        alert.addButton(withTitle: L10n.string("lx_terminal_paste"))
        // Return cancels: a stray key press must not run the text.
        alert.buttons[0].keyEquivalent = ""
        let cancel = alert.addButton(withTitle: L10n.string("lx_common_cancel"))
        cancel.keyEquivalent = "\r"
        alert.beginSheetModal(for: window) { [weak self] response in
            guard let self, response == .alertFirstButtonReturn, !self.readOnly else { return }
            self.paste(text, confirmed: true)
        }
    }

    @objc func copy(_ sender: Any?) {
        guard let selection = normalizedSelection() else {
            lxTerminalLog("canvas.copy emptySelection")
            return
        }
        // The engine counts from the oldest scrollback line.
        let first = frame_?.firstLine ?? 0
        onCopy?(
            LingXiaTerminalLinePoint(line: selection.start.line - first, col: selection.start.col),
            LingXiaTerminalLinePoint(line: selection.end.line - first, col: selection.end.col),
            selectionIsBlock
        )
    }

    func hasMarkedText() -> Bool {
        markedText.length > 0
    }

    func markedRange() -> NSRange {
        guard hasMarkedText() else { return NSRange(location: NSNotFound, length: 0) }
        return NSRange(location: 0, length: markedText.length)
    }

    func selectedRange() -> NSRange {
        hasMarkedText() ? markedTextSelection : NSRange(location: 0, length: 0)
    }

    func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
        switch string {
        case let value as NSAttributedString:
            markedText = NSMutableAttributedString(attributedString: value)
        case let value as String:
            markedText = NSMutableAttributedString(string: value)
        default:
            markedText = NSMutableAttributedString()
        }
        markedTextSelection = normalizedMarkedTextSelection(selectedRange)
        lxTerminalLog(
            "canvas.ime marked chars=\(markedText.string.count) selected=\(markedTextSelection.location):\(markedTextSelection.length)"
        )
        inputContext?.invalidateCharacterCoordinates()
        setNeedsRender()
    }

    func unmarkText() {
        guard hasMarkedText() else { return }
        markedText = NSMutableAttributedString()
        markedTextSelection = NSRange(location: 0, length: 0)
        lxTerminalLog("canvas.ime unmark")
        inputContext?.invalidateCharacterCoordinates()
        setNeedsRender()
    }

    func validAttributesForMarkedText() -> [NSAttributedString.Key] {
        [.underlineStyle, .markedClauseSegment]
    }

    func attributedSubstring(
        forProposedRange range: NSRange,
        actualRange: NSRangePointer?
    ) -> NSAttributedString? {
        guard hasMarkedText(),
              range.location != NSNotFound,
              range.location <= markedText.length,
              NSMaxRange(range) <= markedText.length else {
            actualRange?.pointee = NSRange(location: NSNotFound, length: 0)
            return nil
        }
        actualRange?.pointee = range
        return markedText.attributedSubstring(from: range)
    }

    func characterIndex(for point: NSPoint) -> Int {
        0
    }

    func firstRect(
        forCharacterRange range: NSRange,
        actualRange: NSRangePointer?
    ) -> NSRect {
        actualRange?.pointee = hasMarkedText() ? markedRange() : selectedRange()
        let x = pixelFloor(Self.gridInset + CGFloat(cursorCol) * charSize.width + markedTextCaretOffset())
        let y = pixelFloor(bounds.height - Self.gridInset - CGFloat(cursorRow + 1) * charSize.height)
        let localRect = NSRect(x: x, y: y, width: 0, height: charSize.height)
        let windowRect = convert(localRect, to: nil)
        return window?.convertToScreen(windowRect) ?? windowRect
    }

    func insertText(_ string: Any, replacementRange: NSRange) {
        let text: String
        switch string {
        case let value as NSAttributedString:
            text = value.string
        case let value as String:
            text = value
        default:
            return
        }

        unmarkText()
        if var accumulator = keyTextAccumulator {
            accumulator.append(text)
            keyTextAccumulator = accumulator
        } else if !readOnly, !text.isEmpty {
            lxTerminalLog("canvas.ime insert chars=\(text.count) bytes=\(text.utf8.count)")
            onInput?(text)
        }
    }

    override func doCommand(by selector: Selector) {
        // keyDown maps terminal commands after interpretKeyEvents returns. This
        // callback intentionally absorbs AppKit's command to avoid an NSBeep.
    }

    // MARK: Accessibility

    private func screenTextChanged() {
        screenText = nil
        guard NSWorkspace.shared.isVoiceOverEnabled, !textChangeAnnounced else { return }
        // Fast output would otherwise bury VoiceOver.
        textChangeAnnounced = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { [weak self] in
            guard let self else { return }
            self.textChangeAnnounced = false
            NSAccessibility.post(element: self, notification: .valueChanged)
            NSAccessibility.post(element: self, notification: .selectedTextChanged)
        }
    }

    private var accessibleScreen: LingXiaTerminalScreenText? {
        if screenText == nil {
            screenText = onScreenText?()
        }
        return screenText
    }

    override func isAccessibilityElement() -> Bool { true }
    override func accessibilityRole() -> NSAccessibility.Role? { .textArea }
    override func accessibilityLabel() -> String? { L10n.string("lx_terminal_label") }
    override func accessibilityValue() -> Any? { accessibleScreen?.text ?? "" }
    override func isAccessibilityFocused() -> Bool { window?.firstResponder === self }

    override func setAccessibilityFocused(_ focused: Bool) {
        if focused {
            window?.makeFirstResponder(self)
        }
    }

    override func accessibilityNumberOfCharacters() -> Int {
        accessibleScreen?.text.utf16.count ?? 0
    }

    override func accessibilityVisibleCharacterRange() -> NSRange {
        NSRange(location: 0, length: accessibilityNumberOfCharacters())
    }

    override func accessibilitySelectedTextRange() -> NSRange {
        guard let screen = accessibleScreen else { return NSRange(location: 0, length: 0) }
        let spans = selectionSpans()
        if let first = spans.first, let last = spans.last {
            let start = screen.index(row: first.row, column: first.startCol)
            return NSRange(location: start, length: max(0, screen.index(row: last.row, column: last.endCol) - start))
        }
        return NSRange(location: screen.index(row: screen.cursorRow, column: screen.cursorColumn), length: 0)
    }

    override func accessibilitySelectedText() -> String? {
        accessibilityString(for: accessibilitySelectedTextRange())
    }

    override func accessibilityInsertionPointLineNumber() -> Int {
        accessibleScreen?.cursorRow ?? 0
    }

    override func accessibilityString(for range: NSRange) -> String? {
        guard let text = accessibleScreen?.text as NSString?, NSMaxRange(range) <= text.length else { return nil }
        return text.substring(with: range)
    }

    override func accessibilityLine(for index: Int) -> Int {
        accessibleScreen?.row(at: index) ?? 0
    }

    override func accessibilityRange(forLine line: Int) -> NSRange {
        guard let screen = accessibleScreen, screen.rows.indices.contains(line) else {
            return NSRange(location: NSNotFound, length: 0)
        }
        return NSRange(location: screen.start(of: line), length: screen.rows[line].columns.count)
    }

    override func accessibilityFrame(for range: NSRange) -> NSRect {
        guard let screen = accessibleScreen, let window else { return .zero }
        let first = screen.row(at: range.location)
        let last = screen.row(at: max(range.location, NSMaxRange(range) - 1))
        let one = first == last
        let startCol = one ? screen.column(at: range.location, in: first) : 0
        let endCol = one ? screen.column(at: NSMaxRange(range), in: first) : cols
        let top = rect(of: (row: first, startCol: startCol, endCol: max(endCol, startCol + 1)))
        let bottom = rect(of: (row: last, startCol: startCol, endCol: max(endCol, startCol + 1)))
        return window.convertToScreen(convert(top.union(bottom), to: nil))
    }

    func append(_ output: String) {
        guard !output.isEmpty else { return }
        LXLog.error("terminal pane message: \(output.trimmingCharacters(in: .whitespacesAndNewlines))", category: "MacTerminal")
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        onActivated?()
        return splitMenu()
    }

    private func splitMenu() -> NSMenu {
        lxTerminalLog("canvas.splitMenu readOnly=\(readOnly) hasSelection=\(normalizedSelection() != nil)")
        let menu = NSMenu(title: "Terminal")
        let copyItem = menuItem(L10n.string("lx_terminal_copy"), action: #selector(copy(_:)))
        copyItem.isEnabled = normalizedSelection() != nil
        menu.addItem(copyItem)
        menu.addItem(menuItem(L10n.string("lx_terminal_paste"), action: #selector(paste(_:))))
        menu.addItem(actionItem("lx_terminal_copy_output", "copyCommandOutput"))
        menu.addItem(actionItem("lx_terminal_select_all", "selectAll"))
        menu.addItem(actionItem("lx_terminal_search", "find"))
        menu.addItem(.separator())
        menu.addItem(actionItem("lx_terminal_split_right", "splitRight"))
        menu.addItem(menuItem(L10n.string("lx_terminal_split_left"), action: #selector(splitLeftFromMenu)))
        menu.addItem(actionItem("lx_terminal_split_down", "splitDown"))
        menu.addItem(menuItem(L10n.string("lx_terminal_split_up"), action: #selector(splitTopFromMenu)))
        if zoomed || hasSiblings {
            menu.addItem(actionItem(zoomed ? "lx_terminal_show_all_panes" : "lx_terminal_zoom_pane", "zoomPane"))
        }
        menu.addItem(.separator())
        menu.addItem(actionItem("lx_terminal_new_tab", "newTab"))
        menu.addItem(shellsItem())
        menu.addItem(menuItem(L10n.string("lx_terminal_change_title"), action: #selector(changeTabTitleFromMenu)))
        menu.addItem(actionItem("lx_terminal_clear", "clear"))
        menu.addItem(actionItem("lx_terminal_reset", "reset"))
        menu.addItem(actionItem("lx_terminal_restart", "restartShell"))
        let readOnlyItem = menuItem(L10n.string("lx_terminal_read_only"), action: #selector(toggleReadOnlyFromMenu))
        readOnlyItem.state = readOnly ? .on : .off
        menu.addItem(readOnlyItem)
        return menu
    }

    private func shellsItem() -> NSMenuItem {
        let item = NSMenuItem(title: L10n.string("lx_terminal_new_tab_with"), action: nil, keyEquivalent: "")
        let shells = NSMenu()
        let names = try? JSONDecoder().decode([String].self, from: Data(terminalShells().toString().utf8))
        for name in names ?? [] {
            shells.addItem(menuItem(name, action: #selector(openTabFromMenu(_:))))
        }
        item.submenu = shells
        return item
    }

    @objc private func openTabFromMenu(_ item: NSMenuItem) {
        onNewTab?(item.title)
    }

    private func menuItem(_ title: String, action: Selector) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
        item.target = self
        return item
    }

    /// An item that does what a shortcut does, and shows its keys.
    private func actionItem(_ title: String, _ action: String) -> NSMenuItem {
        let item = menuItem(L10n.string(title), action: #selector(performFromMenu(_:)))
        item.representedObject = action
        LingXiaTerminalKeyMapper.show(terminalShortcutKeys(action).toString(), on: item)
        return item
    }

    @objc private func performFromMenu(_ item: NSMenuItem) {
        guard let action = item.representedObject as? String else { return }
        lxTerminalLog("canvas.menu \(action)")
        perform(action)
    }

    private func perform(_ action: String) {
        if action == "selectAll" {
            selectAll(nil)
        } else {
            onAction?(action)
        }
    }

    @objc private func splitLeftFromMenu() {
        lxTerminalLog("canvas.menu splitLeft")
        onSplitRequested?(.left)
    }

    @objc private func splitTopFromMenu() {
        lxTerminalLog("canvas.menu splitTop")
        onSplitRequested?(.up)
    }

    @objc private func changeTabTitleFromMenu() {
        lxTerminalLog("canvas.menu changeTabTitle")
        onTitleEditRequested?()
    }

    @objc private func toggleReadOnlyFromMenu() {
        readOnly.toggle()
        lxTerminalLog("canvas.menu toggleReadOnly readOnly=\(readOnly)")
    }

    private func normalizedMarkedTextSelection(_ range: NSRange) -> NSRange {
        guard range.location != NSNotFound else {
            return NSRange(location: markedText.length, length: 0)
        }
        let location = min(max(0, range.location), markedText.length)
        let length = min(max(0, range.length), markedText.length - location)
        return NSRange(location: location, length: length)
    }

    private func shouldSuppressComposingControlInput(_ text: String, composing: Bool) -> Bool {
        guard composing else { return false }
        let scalars = text.unicodeScalars
        guard let scalar = scalars.first,
              scalars.index(after: scalars.startIndex) == scalars.endIndex else {
            return false
        }
        return scalar.value < 0x20
    }

    private func markedTextCaretOffset() -> CGFloat {
        guard hasMarkedText() else { return 0 }
        let text = markedText.string as NSString
        let location = min(markedTextSelection.location, text.length)
        return CGFloat(LingXiaTerminalCellWidth.columns(of: text.substring(to: location))) * charSize.width
    }

    private func gridPoint(for point: NSPoint) -> LingXiaTerminalGridPoint {
        let row = Int(floor((bounds.height - Self.gridInset - point.y) / max(1, charSize.height)))
        let col = Int(floor((point.x - Self.gridInset) / max(1, charSize.width)))
        return LingXiaTerminalGridPoint(
            row: min(max(row, 0), max(0, rows - 1)),
            col: min(max(col, 0), max(0, cols))
        )
    }

    private func linePoint(for point: NSPoint) -> LingXiaTerminalLinePoint {
        let cell = gridPoint(for: point)
        return LingXiaTerminalLinePoint(line: topRow + Int64(cell.row), col: cell.col)
    }

    override func selectAll(_ sender: Any?) {
        guard let frame = frame_ else { return }
        let rows = max(Int64(frame.scrollbarTotal), Int64(frame.rows))
        selectionUnit = nil
        selectionIsBlock = false
        selectionAnchor = LingXiaTerminalLinePoint(line: frame.firstLine, col: 0)
        selectionFocus = LingXiaTerminalLinePoint(line: frame.firstLine + rows - 1, col: frame.cols)
        endSelectionDrag()
        setNeedsRender()
    }

    /// Selects what the copy mode has under its cursor and from where it started.
    func showCopyMode(_ view: [Int64]) {
        inCopyMode = view.count == 6 && view[5] == 0
        guard view.count == 6 else { return }
        endSelectionDrag()
        selectionUnit = nil
        selectionIsBlock = view[4] != 0
        selectionAnchor = LingXiaTerminalLinePoint(line: view[0], col: Int(view[1]))
        selectionFocus = LingXiaTerminalLinePoint(line: view[2], col: Int(view[3]))
        if view[5] == 1 {
            copy(nil)
        }
        if !inCopyMode {
            selectionAnchor = nil
            selectionFocus = nil
        }
        setNeedsRender()
    }

    private func normalizedSelection() -> (start: LingXiaTerminalLinePoint, end: LingXiaTerminalLinePoint)? {
        guard let anchor = selectionAnchor, let focus = selectionFocus, anchor != focus else {
            return nil
        }
        if selectionIsBlock {
            guard anchor.col != focus.col else { return nil }
            return (
                LingXiaTerminalLinePoint(line: min(anchor.line, focus.line), col: min(anchor.col, focus.col)),
                LingXiaTerminalLinePoint(line: max(anchor.line, focus.line), col: max(anchor.col, focus.col))
            )
        }
        return (min(anchor, focus), max(anchor, focus))
    }

    /// By whole words or lines if the selection started with one.
    private func extendSelection(to point: LingXiaTerminalLinePoint) {
        guard let first = selectionUnit else {
            selectionFocus = point
            return
        }
        let unit = first.start <= point && point < first.end
            ? first : onFindUnit?(point, selectionByLine) ?? (start: point, end: point)
        let backwards = unit.start < first.start
        selectionAnchor = backwards ? first.end : first.start
        selectionFocus = backwards ? unit.start : max(first.end, unit.end)
    }

    private func endSelectionDrag() {
        selectionPointer = nil
        autoscrollTimer?.invalidate()
        autoscrollTimer = nil
    }

    /// Scrolls while a selection is dragged past the top or bottom, faster the further out.
    private func autoscrollSelection() {
        guard autoscrollRows() != 0 else {
            autoscrollTimer?.invalidate()
            autoscrollTimer = nil
            return
        }
        guard autoscrollTimer == nil else { return }
        let timer = Timer(timeInterval: 0.05, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                let rows = self.autoscrollRows()
                // Never the program's input: only the view moves.
                self.onScroll?(rows, 0, 0, 0, 0, false)
                self.revealScrollbar()
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        autoscrollTimer = timer
    }

    private func autoscrollRows() -> Int {
        guard let point = selectionPointer else { return 0 }
        let outside = point.y > bounds.height ? bounds.height - point.y : point.y < 0 ? -point.y : 0
        guard outside != 0 else { return 0 }
        let rows = min(8, 1 + Int(abs(outside) / max(1, charSize.height)))
        return outside < 0 ? -rows : rows
    }

    private func revealScrollbar() {
        scrollbarVisibilityToken &+= 1
        let token = scrollbarVisibilityToken
        scrollbarVisible = true
        setNeedsRender()
        DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(900)) { [weak self] in
            guard let self, self.scrollbarVisibilityToken == token else { return }
            self.scrollbarVisible = false
            self.setNeedsRender()
        }
    }

    private func recalculateGridSize() {
        let sample = "W" as NSString
        let measured = sample.size(withAttributes: [.font: font])
        charSize = NSSize(
            // Whole device pixels: glyphs are placed per cell, and one cached box or block
            // sprite must fit every cell exactly.
            width: max(1 / backingScale, (measured.width * backingScale).rounded() / backingScale),
            height: max(1, pixelCeil((font.ascender - font.descender + max(2, font.leading)) * lineHeightScale))
        )
        let nextCols = max(20, Int((bounds.width - 2 * Self.gridInset) / charSize.width))
        let nextRows = max(4, Int((bounds.height - 2 * Self.gridInset) / charSize.height))
        let safeCols = UInt16(max(1, min(nextCols, Int(UInt16.max))))
        let safeRows = UInt16(max(1, min(nextRows, Int(UInt16.max))))
        let cellWidth = max(1, UInt16(clamping: Int((charSize.width * backingScale).rounded())))
        let cellHeight = max(1, UInt16(clamping: Int((charSize.height * backingScale).rounded())))
        gridSize = (cols: safeCols, rows: safeRows, cellWidth: cellWidth, cellHeight: cellHeight)
        if lastSentSize == nil {
            sendGridSize()
        } else if !sendingSize {
            // A split lays its panes out in steps. A shell told of a narrow one takes its prompt
            // for wrapped, and redraws it over the lines above.
            sendingSize = true
            DispatchQueue.main.async { [weak self] in
                self?.sendingSize = false
                self?.sendGridSize()
            }
        }
        setNeedsRender()
    }

    private func sendGridSize() {
        guard let size = gridSize, !bounds.isEmpty, lastSentSize.map({ $0 != size }) ?? true else { return }
        lxTerminalLog(
            "canvas.resizeGrid bounds=\(String(format: "%.0fx%.0f", bounds.width, bounds.height)) char=\(String(format: "%.1fx%.1f", charSize.width, charSize.height)) cols=\(size.cols) rows=\(size.rows) scale=\(String(format: "%.1f", backingScale))"
        )
        lastSentSize = size
        onResize?(size.cols, size.rows, size.cellWidth, size.cellHeight)
    }

    private var backingScale: CGFloat {
        window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2
    }

    private func pixelFloor(_ value: CGFloat) -> CGFloat {
        floor(value * backingScale) / backingScale
    }

    private func pixelCeil(_ value: CGFloat) -> CGFloat {
        ceil(value * backingScale) / backingScale
    }

    private func terminalBaselineOffset() -> CGFloat {
        let glyphHeight = font.ascender - font.descender
        let centeredTopPadding = max(0, (charSize.height - glyphHeight) / 2)
        return pixelFloor(centeredTopPadding - font.descender)
    }
}

#if compiler(>=6.2)
extension LingXiaTerminalCanvasView: @MainActor NSTextInputClient {}
#else
extension LingXiaTerminalCanvasView: @preconcurrency NSTextInputClient {}
#endif

private final class LingXiaPTYTerminalSession: @unchecked Sendable {
    private static let log = OSLog(subsystem: "LingXia", category: "MacTerminalPTY")

    var onUpdate: (@MainActor @Sendable (
        LingXiaTerminalGPUFrame,
        LingXiaTerminalImageSnapshot?
    ) -> Void)?
    var onTitles: ((LingXiaTerminalTitleState) -> Void)?
    var onConfigChanged: (() -> Void)?
    var onRequests: (@MainActor @Sendable (LingXiaTerminalRequests) -> Void)?
    var onError: ((String) -> Void)?
    /// Told whether the shell ended so soon that it cannot have worked.
    var onExit: ((Bool) -> Void)?

    private static let failedStart: UInt64 = 1_000_000_000
    private var startedAt = DispatchTime.now()
    private let ioQueue = DispatchQueue(label: "app.lingxia.terminal.pty", qos: .userInitiated)
    /// Of its own: looking for a file can hang on a dead network drive.
    private let linkQueue = DispatchQueue(label: "app.lingxia.terminal.link", qos: .userInitiated)
    /// Of its own: a search of a long history must not hold up typing.
    private let searchQueue = DispatchQueue(label: "app.lingxia.terminal.search", qos: .userInitiated)
    private let latestSearch = NSLock()
    private var searchNumber: UInt64 = 0
    @MainActor private var linkSearching = false
    @MainActor private var nextLinkSearch: (@MainActor () -> Void)?
    private let decoder = JSONDecoder()
    private var sessionID: UInt64 = 0
    private var readTimer: DispatchSourceTimer?
    private var drainScheduled = false
    private var lastDrain = DispatchTime.now()
    private var pendingInput = ""
    /// What the view last said, for a session that starts later or again.
    private var size: (cols: UInt16, rows: UInt16, cellWidth: UInt16, cellHeight: UInt16)?
    private var focused = false
    private var frameGeneration: UInt64 = 0
    private var imageGeneration: UInt64 = 0
    private var lastTitlePoll = DispatchTime.now()
    private var lastTitleState = ""
    private var lastConfigGeneration: UInt64 = 0
    private let surfaceID: String
    private let opening: LingXiaTerminalOpening
    private let started = NSLock()
    private var startedID: UInt64 = 0

    /// The engine's session, or 0; any thread.
    var startedSession: UInt64 { started.withLock { startedID } }

    init(surfaceID: String, opening: LingXiaTerminalOpening) {
        self.surfaceID = surfaceID
        self.opening = opening
    }

    func start() {
        ioQueue.async { [weak self] in
            guard let self, self.sessionID == 0 else { return }
            self.startOnIOQueue()
        }
    }

    func restart() {
        ioQueue.async { [weak self] in
            guard let self else { return }
            let directory = self.directoryOnIOQueue()
            let shell = terminalSessionShell(self.sessionID).toString()
            self.stopOnIOQueue()
            self.startOnIOQueue(in: directory, shell: shell, restarted: true)
        }
    }

    /// Does what needs no window. Returns false if the window has to act.
    @MainActor
    func perform(_ action: String) -> Bool {
        ioQueue.sync {
            guard terminalSessionPerform(sessionID, action) else { return false }
            scheduleDrainOnIOQueue()
            return true
        }
    }

    private func startOnIOQueue(in directory: String? = nil, shell: String? = nil, restarted: Bool = false) {
        let (cols, rows) = (size?.cols ?? 120, size?.rows ?? 32)
        lxTerminalLogAsync("pty.start create cols=\(cols) rows=\(rows)")
        // Started again, the pane is like the one it replaces and not what was saved of it.
        let id = terminalSessionCreate(
            surfaceID, cols, rows,
            directory ?? opening.directory ?? "",
            shell ?? opening.shell ?? "",
            restarted ? 0 : opening.restored
        )
        guard id != 0 else {
            lxTerminalLogAsync("pty.start failed create", type: .error)
            emitError("terminal runtime failed to start")
            return
        }
        sessionID = id
        startedAt = .now()
        started.withLock { startedID = id }
        lxTerminalLogAsync("pty.start created session=\(id)")
        if let size {
            _ = terminalSessionResizePixels(id, size.cols, size.rows, size.cellWidth, size.cellHeight)
        }
        if focused {
            terminalSessionSetFocused(id, true)
        }
        if !pendingInput.isEmpty {
            let pendingBytes = pendingInput.utf8.count
            let ok = terminalSessionWrite(id, pendingInput)
            lxTerminalLogAsync("pty.flushPending session=\(id) bytes=\(pendingBytes) ok=\(ok)")
            pendingInput.removeAll(keepingCapacity: true)
        }
        startReadTimerOnIOQueue()
    }

    func send(_ input: String) {
        guard !input.isEmpty else { return }
        ioQueue.async { [weak self] in
            self?.sendOnIOQueue(input)
        }
    }

    private func sendOnIOQueue(_ input: String) {
        guard sessionID != 0 else {
            pendingInput += input
            lxTerminalLogAsync("pty.send queued bytes=\(input.utf8.count) pending=\(pendingInput.utf8.count)")
            return
        }
        let ok = terminalSessionWrite(sessionID, input)
        lxTerminalLogAsync("pty.send write session=\(sessionID) bytes=\(input.utf8.count) ok=\(ok)")
        if !ok {
            LXLog.error("terminal write failed session=\(sessionID)", category: "MacTerminalPTY")
        }
        // Typing returns to the bottom, which the program's answer may not show.
        scheduleDrainOnIOQueue()
    }

    func send(_ key: LingXiaTerminalKeyInput) {
        ioQueue.async { [weak self] in
            guard let self else { return }
            if let text = key.text, self.sessionID == 0 || terminalSessionKeyboardFlags(self.sessionID) == 0 {
                if key.kind != .release {
                    self.sendOnIOQueue(text)
                }
                return
            }
            guard self.sessionID != 0 else { return }
            _ = terminalSessionKey(
                self.sessionID,
                key.vk,
                key.character.value,
                key.base.value,
                key.us.value,
                key.modifiers.contains(.shift),
                key.modifiers.contains(.option),
                key.modifiers.contains(.control),
                key.modifiers.contains(.command),
                key.kind.rawValue
            )
        }
    }

    /// The program in front of the shell, which closing would end.
    func runningProgram() -> String? {
        ioQueue.sync {
            guard sessionID != 0 else { return nil }
            let name = terminalSessionRunningProgram(sessionID).toString()
            return name.isEmpty ? nil : name
        }
    }

    @MainActor
    func press(_ report: LingXiaTerminalMouseReport) -> Bool {
        ioQueue.sync { send(report) }
    }

    func report(_ report: LingXiaTerminalMouseReport) {
        ioQueue.async { [weak self] in
            _ = self?.send(report)
        }
    }

    private func send(_ report: LingXiaTerminalMouseReport) -> Bool {
        guard sessionID != 0 else { return false }
        return terminalSessionMouse(
            sessionID,
            report.action.rawValue,
            report.button.rawValue,
            UInt16(clamping: report.cell.col),
            UInt16(clamping: report.cell.row),
            report.modifiers.contains(.shift),
            report.modifiers.contains(.option),
            report.modifiers.contains(.control)
        )
    }

    func unit(
        at point: LingXiaTerminalLinePoint,
        wholeLine: Bool
    ) -> (start: LingXiaTerminalLinePoint, end: LingXiaTerminalLinePoint)? {
        let id = startedSession
        guard id != 0 else { return nil }
        let span = terminalSessionUnitAt(id, point.line, UInt16(clamping: point.col), wholeLine)
        guard span.len() == 4 else { return nil }
        return (
            LingXiaTerminalLinePoint(line: span[0], col: Int(span[1])),
            LingXiaTerminalLinePoint(line: span[2], col: Int(span[3]))
        )
    }

    func copy(from start: LingXiaTerminalLinePoint, to end: LingXiaTerminalLinePoint, block: Bool) {
        ioQueue.async { [weak self] in
            guard let self, self.sessionID != 0 else { return }
            let read = block ? terminalSessionTextInBlock : terminalSessionTextInRange
            let text = read(
                self.sessionID,
                start.line,
                UInt16(clamping: start.col),
                end.line,
                UInt16(clamping: end.col)
            ).toString()
            guard !text.isEmpty else { return }
            DispatchQueue.main.async {
                let pasteboard = NSPasteboard.general
                pasteboard.clearContents()
                pasteboard.setString(text, forType: .string)
            }
        }
    }

    enum PasteResult: UInt8 {
        case pasted
        /// The text would run by itself, and that is not confirmed.
        case needsConfirmation
        /// The program reads nothing.
        case refused
    }

    func paste(
        _ text: String,
        confirmed: Bool,
        completion: @escaping @MainActor @Sendable (PasteResult) -> Void
    ) {
        ioQueue.async { [weak self] in
            guard let self, self.sessionID != 0 else { return }
            let result = PasteResult(rawValue: terminalSessionPaste(self.sessionID, text, confirmed))
            DispatchQueue.main.async { completion(result ?? .refused) }
        }
    }

    func currentWorkingDirectory() -> String? {
        ioQueue.sync { directoryOnIOQueue() }
    }

    private func directoryOnIOQueue() -> String? {
        guard sessionID != 0 else { return opening.directory }
        let path = terminalSessionCurrentDirectory(sessionID).toString()
        return path.isEmpty ? opening.directory : path
    }

    func resize(cols: UInt16, rows: UInt16, cellWidth: UInt16, cellHeight: UInt16) {
        ioQueue.async { [weak self] in
            guard let self else { return }
            self.size = (cols, rows, cellWidth, cellHeight)
            guard self.sessionID != 0 else { return }
            let ok = terminalSessionResizePixels(self.sessionID, cols, rows, cellWidth, cellHeight)
            self.scheduleDrainOnIOQueue()
            lxTerminalLogAsync("pty.resize session=\(self.sessionID) cols=\(cols) rows=\(rows) cell=\(cellWidth)x\(cellHeight) ok=\(ok)")
        }
    }

    func search(
        _ search: LingXiaTerminalSearch,
        completion: @escaping @MainActor @Sendable (LingXiaTerminalSearchResults) -> Void
    ) {
        let number = cancelSearch()
        searchQueue.async { [weak self] in
            guard let self, self.isLatestSearch(number), case let id = self.startedSession, id != 0 else { return }
            let json = terminalSessionSearch(
                id, search.query, search.caseSensitive, search.wholeWord, search.regex
            ).toString()
            guard self.isLatestSearch(number), let data = json.data(using: .utf8),
                  let results = try? JSONDecoder().decode(LingXiaTerminalSearchResults.self, from: data) else {
                return
            }
            DispatchQueue.main.async { [weak self] in
                guard self?.isLatestSearch(number) == true else { return }
                completion(results)
            }
        }
    }

    /// Ends the search that runs, and returns the number of the next.
    @discardableResult
    func cancelSearch() -> UInt64 {
        let number = latestSearch.withLock {
            searchNumber &+= 1
            return searchNumber
        }
        let id = startedSession
        if id != 0 {
            terminalSessionSearchCancel(id)
        }
        return number
    }

    private func isLatestSearch(_ number: UInt64) -> Bool {
        latestSearch.withLock { searchNumber == number }
    }

    /// Looks for one link at a time, unless it is to be opened. Asking again meanwhile replaces a
    /// search that has not started, which then never completes.
    @MainActor
    func findLink(
        line: Int64,
        col: Int,
        toOpen: Bool,
        completion: @escaping @MainActor @Sendable (LingXiaTerminalLink?) -> Void
    ) {
        guard toOpen || !linkSearching else {
            nextLinkSearch = { [weak self] in
                self?.findLink(line: line, col: col, toOpen: false, completion: completion)
            }
            return
        }
        if !toOpen {
            linkSearching = true
        }
        ioQueue.async { [weak self] in
            guard let self else { return }
            let id = self.sessionID
            self.linkQueue.async { [weak self] in
                let json = id == 0 ? "" : terminalSessionLinkAt(id, line, UInt16(clamping: col)).toString()
                let link = json.data(using: .utf8).flatMap {
                    try? JSONDecoder().decode(LingXiaTerminalLink.self, from: $0)
                }
                DispatchQueue.main.async {
                    completion(link)
                    guard let self, !toOpen else { return }
                    self.linkSearching = false
                    let next = self.nextLinkSearch
                    self.nextLinkSearch = nil
                    next?()
                }
            }
        }
    }

    func setFocused(_ focused: Bool) {
        ioQueue.async { [weak self] in
            guard let self else { return }
            self.focused = focused
            guard self.sessionID != 0 else { return }
            terminalSessionSetFocused(self.sessionID, focused)
        }
    }

    func scroll(toLine line: Int64) {
        ioQueue.async { [weak self] in
            guard let self, self.sessionID != 0 else { return }
            _ = terminalSessionScrollToLine(self.sessionID, line)
            self.scheduleDrainOnIOQueue()
        }
    }

    func scroll(
        rows: Int, columns: Int, modifiers: UInt8, col: UInt16, row: UInt16, allowApplicationInput: Bool
    ) {
        ioQueue.async { [weak self] in
            guard let self, self.sessionID != 0 else { return }
            let delta = Int32(clamping: rows)
            let ok = terminalSessionScroll(
                self.sessionID, delta, Int32(clamping: columns), modifiers, col, row, allowApplicationInput
            )
            self.scheduleDrainOnIOQueue()
            lxTerminalLogAsync("pty.scroll session=\(self.sessionID) rows=\(delta) cell=\(col),\(row) ok=\(ok)")
        }
    }

    func refreshFrame() {
        ioQueue.async { [weak self] in
            self?.drainOutputOnIOQueue()
        }
    }

    func stop() {
        // Called from the pane's deinit. Keep the session alive until its PTY is closed.
        ioQueue.async { self.stopOnIOQueue() }
    }

    func toggleCopyMode() -> [Int64] {
        ioQueue.sync { Array(terminalSessionToggleCopyMode(sessionID)) }
    }

    func pressInCopyMode(_ vk: UInt32, _ typed: String, ctrl: Bool) -> [Int64] {
        ioQueue.sync {
            // The key may have scrolled.
            defer { scheduleDrainOnIOQueue() }
            return Array(terminalSessionCopyModeKey(sessionID, vk, typed, ctrl))
        }
    }

    func endCopyMode() {
        ioQueue.async { [weak self] in
            guard let self else { return }
            terminalSessionEndCopyMode(self.sessionID)
        }
    }

    func copyCommandOutput() {
        ioQueue.async { [weak self] in
            guard let self, self.sessionID != 0 else { return }
            let text = terminalSessionCommandOutput(self.sessionID).toString()
            guard !text.isEmpty else { return }
            DispatchQueue.main.async {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(text, forType: .string)
            }
        }
    }

    @MainActor
    func screenText() -> LingXiaTerminalScreenText? {
        let id = startedSession
        guard id != 0 else { return nil }
        let json = terminalSessionTextView(id).toString()
        return try? JSONDecoder().decode(LingXiaTerminalScreenText.self, from: Data(json.utf8))
    }

    /// Shortest time between two frames; output arriving within it is drawn together.
    private static let frameInterval: UInt64 = 8_000_000

    private func startReadTimerOnIOQueue() {
        LingXiaTerminalOutputSignals.shared.watch(sessionID) { [weak self] in
            guard let self else { return }
            self.ioQueue.async { self.scheduleDrainOnIOQueue() }
        }
        terminalSessionWatchOutput(sessionID)
        // For what does not signal: titles, settings, an exit noticed late.
        let timer = DispatchSource.makeTimerSource(queue: ioQueue)
        timer.schedule(deadline: .now(), repeating: .milliseconds(250), leeway: .milliseconds(50))
        timer.setEventHandler { [weak self] in
            self?.drainOutputOnIOQueue()
        }
        timer.resume()
        readTimer = timer
    }

    private func scheduleDrainOnIOQueue() {
        guard !drainScheduled, sessionID != 0 else { return }
        drainScheduled = true
        let due = DispatchTime(uptimeNanoseconds: lastDrain.uptimeNanoseconds + Self.frameInterval)
        ioQueue.asyncAfter(deadline: max(due, .now())) { [weak self] in
            self?.drainOutputOnIOQueue()
        }
    }

    private func stopOnIOQueue() {
        readTimer?.cancel()
        readTimer = nil
        pendingInput.removeAll(keepingCapacity: false)
        frameGeneration = 0
        imageGeneration = 0
        lastTitleState = ""
        if sessionID != 0 {
            lxTerminalLogAsync("pty.stop close session=\(sessionID)")
            LingXiaTerminalOutputSignals.shared.unwatch(sessionID)
            terminalSessionClose(sessionID)
            sessionID = 0
            started.withLock { startedID = 0 }
        }
    }

    private func drainOutputOnIOQueue() {
        drainScheduled = false
        guard sessionID != 0 else { return }
        lastDrain = .now()
        let id = sessionID
        // Before reading, so that output arriving meanwhile signals again.
        LingXiaTerminalOutputSignals.shared.rearm(id)
        // Frames come back as pointers into the engine's retained buffers:
        // no JSON, and a quiet poll allocates nothing at all.
        if let frame = LingXiaTerminalFrameSource.poll(sessionID: id, since: frameGeneration) {
            frameGeneration = frame.generation
            var images: LingXiaTerminalImageSnapshot?
            if frame.imageGeneration != imageGeneration {
                let json = terminalSessionImageSnapshot(id, imageGeneration).toString()
                if let data = json.data(using: .utf8),
                   let snapshot = try? decoder.decode(LingXiaTerminalImageSnapshot.self, from: data) {
                    imageGeneration = snapshot.generation
                    images = snapshot
                }
            }
            emit(frame, images: images)
            forwardRequestsOnIOQueue(id)
            if frame.exited {
                lxTerminalLogAsync("pty.exited session=\(id)")
                stopOnIOQueue()
                emitExit()
                return
            }
        } else if LingXiaTerminalFrameSource.hasExited(sessionID: id, since: frameGeneration) {
            lxTerminalLogAsync("pty.exited session=\(id)")
            stopOnIOQueue()
            emitExit()
            return
        }
        pollTitlesOnIOQueue(id)
    }

    private func forwardRequestsOnIOQueue(_ id: UInt64) {
        let json = terminalSessionRequests(id).toString()
        guard !json.isEmpty, let data = json.data(using: .utf8),
              let requests = try? decoder.decode(LingXiaTerminalRequests.self, from: data) else { return }
        DispatchQueue.main.async { [onRequests] in
            onRequests?(requests)
        }
    }

    /// Titles resolve the foreground process, which costs syscalls — far too
    /// expensive for the frame cadence, and they change at human speed anyway.
    ///
    /// The configuration generation rides along: the engine watches the file
    /// and applies the theme itself, so all that is left is noticing that the
    /// font may have changed — one atomic read on a poll that already runs,
    /// rather than a watch implemented again per platform.
    private func pollTitlesOnIOQueue(_ id: UInt64) {
        let now = DispatchTime.now()
        guard now.uptimeNanoseconds &- lastTitlePoll.uptimeNanoseconds >= 250_000_000 else { return }
        lastTitlePoll = now

        let generation = terminalConfigGeneration()
        if generation != lastConfigGeneration {
            lastConfigGeneration = generation
            DispatchQueue.main.async { [onConfigChanged] in
                onConfigChanged?()
            }
        }
        let json = terminalSessionTitleState(id).toString()
        guard json != lastTitleState, let data = json.data(using: .utf8) else { return }
        lastTitleState = json
        guard let state = try? decoder.decode(LingXiaTerminalTitleState.self, from: data) else { return }
        DispatchQueue.main.async { [onTitles] in
            onTitles?(state)
        }
    }

    private func emit(
        _ frame: LingXiaTerminalGPUFrame,
        images: LingXiaTerminalImageSnapshot?
    ) {
        DispatchQueue.main.async { [onUpdate] in
            onUpdate?(frame, images)
        }
    }

    private func emitError(_ error: String) {
        DispatchQueue.main.async { [onError] in
            onError?(error)
        }
    }

    private func emitExit() {
        let atOnce = DispatchTime.now().uptimeNanoseconds - startedAt.uptimeNanoseconds < Self.failedStart
        DispatchQueue.main.async { [onExit] in
            onExit?(atOnce)
        }
    }
}
#endif
