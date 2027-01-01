#if os(macOS)
import AppKit

@MainActor
private final class LingXiaTerminalInlineTitleTextView: NSTextView {
    var onCommit: ((String) -> Void)?
    var onCancel: (() -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        configure()
    }

    override init(frame frameRect: NSRect, textContainer container: NSTextContainer?) {
        super.init(frame: frameRect, textContainer: container)
        configure()
    }

    private func configure() {
        drawsBackground = true
        backgroundColor = .lxTerminalBackground
        insertionPointColor = NSColor.lxTerminalForeground.withAlphaComponent(0.95)
        textColor = NSColor.lxTerminalForeground.withAlphaComponent(0.96)
        font = NSFont.systemFont(ofSize: 12, weight: .semibold)
        isRichText = false
        isAutomaticQuoteSubstitutionEnabled = false
        isAutomaticDashSubstitutionEnabled = false
        isAutomaticTextReplacementEnabled = false
        isHorizontallyResizable = false
        isVerticallyResizable = false
        textContainerInset = NSSize(width: 0, height: 1)
        textContainer?.lineFragmentPadding = 0
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override var acceptsFirstResponder: Bool { true }

    override func keyDown(with event: NSEvent) {
        // An input method composing text takes Return and Escape itself.
        if hasMarkedText() {
            super.keyDown(with: event)
            return
        }
        if event.keyCode == 36 || event.keyCode == 76 {
            onCommit?(string)
            return
        }
        if event.keyCode == 53 {
            onCancel?()
            return
        }
        super.keyDown(with: event)
    }

    override func insertNewline(_ sender: Any?) {
        onCommit?(string)
    }

    override func insertTab(_ sender: Any?) {
        onCommit?(string)
    }

    override func resignFirstResponder() -> Bool {
        let result = super.resignFirstResponder()
        onCommit?(string)
        return result
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        nil
    }

}

/// What a tab shows of its programs.
struct LingXiaTerminalTabStatus: Equatable {
    /// In the order they matter.
    enum Kind: Int {
        case working, attention, done, error, blocked
    }

    let kind: Kind
    let progress: Int?
    /// Untrusted, so never markup.
    let text: String

    init?(program: LingXiaTerminalProgramStatus?, attention: Bool) {
        let shown: Kind? = switch program?.state {
        case .blocked: .blocked
        case .error: .error
        case .done: .done
        case .working: attention ? .attention : .working
        case .idle, nil: attention ? .attention : nil
        }
        guard let shown else { return nil }
        kind = shown
        progress = program?.progress
        let state = switch shown {
        case .working: "lx_terminal_status_working"
        case .attention: "lx_terminal_status_attention"
        case .done: "lx_terminal_status_done"
        case .error: "lx_terminal_status_error"
        case .blocked: "lx_terminal_status_blocked"
        }
        text = [L10n.string(state), program?.title ?? program?.app, program?.message]
            .compactMap { $0 }
            .joined(separator: " · ")
    }

    var symbol: String {
        switch kind {
        case .working: "ellipsis.circle"
        case .attention: "bell.fill"
        case .done: "checkmark.circle.fill"
        case .error: "xmark.circle.fill"
        case .blocked: "exclamationmark.circle.fill"
        }
    }

    var color: NSColor {
        switch kind {
        case .working: .secondaryLabelColor
        case .attention: .systemBlue
        case .done: .systemGreen
        case .error: .systemRed
        case .blocked: .systemOrange
        }
    }
}

@MainActor
final class LingXiaTerminalTabRailView: NSView {
    struct Item: Equatable {
        let id: UUID
        let title: String
        let subtitle: String?
        let active: Bool
        let status: LingXiaTerminalTabStatus?

        func isSameTab(as other: Item) -> Bool {
            id == other.id && title == other.title && subtitle == other.subtitle && active == other.active
        }
    }

    var items: [Item] = [] {
        didSet {
            // Rebuilding tears down every tab view (and its hover state);
            // skip when nothing changed.
            guard items != oldValue else { return }
            if items.count == oldValue.count, zip(items, oldValue).allSatisfy({ $0.isSameTab(as: $1) }) {
                for item in items {
                    tabViews[item.id]?.status = item.status
                }
                return
            }
            if let editingID, !items.contains(where: { $0.id == editingID }) {
                cancelEditing()
            }
            if editingID != nil {
                invalidateIntrinsicContentSize()
                needsDisplay = true
                needsLayout = true
                return
            }
            rebuildTabs()
            invalidateIntrinsicContentSize()
            needsDisplay = true
            needsLayout = true
        }
    }

    var onSelect: ((UUID) -> Void)?
    var onRenameRequest: ((UUID) -> Void)?
    var onMove: ((UUID, Int) -> Void)?
    var onClose: ((UUID) -> Void)?
    var onNewTab: (() -> Void)?
    var onToggleSurfaceZoom: (() -> Void)?
    var onCommitTitle: ((UUID, String) -> Void)?
    var isSurfaceZoomed: Bool = false {
        didSet {
            zoomButton.setZoomed(isSurfaceZoomed)
        }
    }
    var showsSurfaceZoomControl: Bool = true {
        didSet {
            zoomButton.isHidden = !showsSurfaceZoomControl
        }
    }

    private let stackView = NSStackView()
    private let flexibleSpace = NSView()
    private let zoomButton = LingXiaTerminalZoomButton()
    private let addButton = LingXiaTerminalAddTabButton()
    private let titleEditor = LingXiaTerminalInlineTitleTextView(frame: .zero)
    private var tabViews: [UUID: LingXiaTerminalTabChromeView] = [:]
    private var editingID: UUID?
    /// The window that a drag cannot move now.
    private weak var heldWindow: NSWindow?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        translatesAutoresizingMaskIntoConstraints = false
        wantsLayer = true
        layer?.backgroundColor = NSColor.lxTerminalChrome.cgColor

        stackView.orientation = .horizontal
        stackView.alignment = .centerY
        stackView.distribution = .fill
        stackView.spacing = 2
        stackView.edgeInsets = NSEdgeInsets(top: 2, left: 0, bottom: 0, right: 6)
        stackView.translatesAutoresizingMaskIntoConstraints = false
        stackView.setContentHuggingPriority(.defaultLow, for: .horizontal)
        stackView.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        addSubview(stackView)

        flexibleSpace.setContentHuggingPriority(.defaultLow, for: .horizontal)
        flexibleSpace.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        titleEditor.translatesAutoresizingMaskIntoConstraints = true
        titleEditor.isHidden = true
        titleEditor.wantsLayer = true
        titleEditor.layer?.zPosition = 100
        titleEditor.onCommit = { [weak self] text in
            self?.commitTitleEditor(text)
        }
        titleEditor.onCancel = { [weak self] in
            self?.cancelEditing()
        }
        addSubview(titleEditor, positioned: .above, relativeTo: stackView)

        zoomButton.target = self
        zoomButton.action = #selector(toggleSurfaceZoom)
        zoomButton.setContentHuggingPriority(.required, for: .horizontal)
        zoomButton.setContentCompressionResistancePriority(.required, for: .horizontal)
        zoomButton.widthAnchor.constraint(equalToConstant: 22).isActive = true
        zoomButton.heightAnchor.constraint(equalToConstant: 22).isActive = true

        addButton.target = self
        addButton.action = #selector(addTab)
        addButton.setContentHuggingPriority(.required, for: .horizontal)
        addButton.setContentCompressionResistancePriority(.required, for: .horizontal)
        addButton.widthAnchor.constraint(equalToConstant: 22).isActive = true
        addButton.heightAnchor.constraint(equalToConstant: 22).isActive = true

        NSLayoutConstraint.activate([
            stackView.topAnchor.constraint(equalTo: topAnchor),
            stackView.leadingAnchor.constraint(equalTo: leadingAnchor),
            stackView.trailingAnchor.constraint(equalTo: trailingAnchor),
            stackView.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override var intrinsicContentSize: NSSize {
        NSSize(width: NSView.noIntrinsicMetric, height: 34)
    }

    override func layout() {
        super.layout()
        if let editingID {
            positionTitleEditor(for: editingID)
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        NSColor.lxTerminalChrome.setFill()
        bounds.fill()
        let separatorHeight = 1 / max(1, window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2)
        NSColor.lxTerminalBorder.withAlphaComponent(0.16).setFill()
        NSRect(x: 0, y: 0, width: bounds.width, height: separatorHeight).fill()
    }

    override func rightMouseDown(with event: NSEvent) {
        // Keep the tab strip inert on right click; terminal context actions belong to the pane.
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        nil
    }

    /// Re-apply colors cached by child layers and invalidate tab drawing.
    /// Invalidating the rail alone does not redraw its NSView children, which
    /// otherwise leaves an active tab on the previous scheme until hover.
    func refreshChromeColors() {
        layer?.backgroundColor = NSColor.lxTerminalChrome.cgColor
        titleEditor.backgroundColor = .lxTerminalBackground
        titleEditor.insertionPointColor = NSColor.lxTerminalForeground.withAlphaComponent(0.95)
        titleEditor.textColor = NSColor.lxTerminalForeground.withAlphaComponent(0.96)
        tabViews.values.forEach { $0.refreshChromeColors() }
        addButton.refreshChromeColors()
        zoomButton.refreshChromeColors()
        needsDisplay = true
        displayIfNeeded()
    }

    func beginEditing(tabID: UUID) {
        guard let item = items.first(where: { $0.id == tabID }) else {
            return
        }
        editingID = tabID
        titleEditor.string = item.title.isEmpty ? "terminal" : item.title
        titleEditor.isHidden = false
        tabViews.values.forEach { $0.setEditing(false) }
        tabViews[tabID]?.setEditing(true)
        needsDisplay = true
        layoutSubtreeIfNeeded()
        positionTitleEditor(for: tabID)
        window?.makeFirstResponder(titleEditor)
        titleEditor.setSelectedRange(NSRange(location: 0, length: titleEditor.string.utf16.count))
        DispatchQueue.main.async { [weak self] in
            guard let self, self.editingID == tabID else { return }
            self.positionTitleEditor(for: tabID)
            self.window?.makeFirstResponder(self.titleEditor)
            self.titleEditor.setSelectedRange(NSRange(location: 0, length: self.titleEditor.string.utf16.count))
        }
    }

    var isEditingTitle: Bool {
        editingID != nil
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.filter { $0.owner === self }.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(
            rect: bounds,
            options: [.activeAlways, .mouseMoved, .mouseEnteredAndExited, .inVisibleRect],
            owner: self,
            userInfo: nil
        ))
    }

    override func mouseEntered(with event: NSEvent) {
        holdWindow(at: event.locationInWindow)
    }

    override func mouseMoved(with event: NSEvent) {
        holdWindow(at: event.locationInWindow)
    }

    override func mouseExited(with event: NSEvent) {
        releaseWindow()
    }

    override func viewDidHide() {
        super.viewDidHide()
        releaseWindow()
    }

    override func viewWillMove(toWindow newWindow: NSWindow?) {
        super.viewWillMove(toWindow: newWindow)
        releaseWindow()
    }

    /// The strip lies in the title bar, where the system moves the window with a drag whatever the
    /// view does with the press. So the window is held from when the pointer comes over a tab.
    private func holdWindow(at point: NSPoint) {
        guard tabViews.values.contains(where: { $0.convert($0.bounds, to: nil).contains(point) }) else {
            releaseWindow()
            return
        }
        guard let window, heldWindow == nil, window.isMovable else { return }
        window.isMovable = false
        heldWindow = window
    }

    private func releaseWindow() {
        heldWindow?.isMovable = true
        heldWindow = nil
    }

    private func rebuildTabs() {
        stackView.arrangedSubviews.forEach {
            stackView.removeArrangedSubview($0)
            $0.removeFromSuperview()
        }
        tabViews.removeAll(keepingCapacity: true)

        for item in items {
            let tabView = LingXiaTerminalTabChromeView(item: item)
            tabView.onSelect = { [weak self] id in
                self?.onSelect?(id)
            }
            tabView.onRenameRequest = { [weak self] id in
                self?.onRenameRequest?(id)
            }
            tabView.onPress = { [weak self] id, event in
                self?.trackDrag(of: id, from: event)
            }
            tabView.onClose = { [weak self] id in
                self?.onClose?(id)
            }
            let minimumWidth = tabView.widthAnchor.constraint(greaterThanOrEqualToConstant: 122)
            minimumWidth.priority = .defaultHigh
            minimumWidth.isActive = true
            let preferredWidth = tabView.widthAnchor.constraint(equalToConstant: 188)
            preferredWidth.priority = .defaultLow
            preferredWidth.isActive = true
            tabView.widthAnchor.constraint(lessThanOrEqualToConstant: 220).isActive = true
            tabView.heightAnchor.constraint(equalToConstant: 30).isActive = true
            tabView.setContentHuggingPriority(.defaultHigh, for: .horizontal)
            tabView.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            stackView.addArrangedSubview(tabView)
            tabViews[item.id] = tabView
        }

        // Keep tab creation with the tabs and reserve the trailing edge for surface zoom.
        stackView.addArrangedSubview(addButton)
        stackView.addArrangedSubview(flexibleSpace)
        stackView.addArrangedSubview(zoomButton)

        if let editingID {
            DispatchQueue.main.async { [weak self] in
                self?.positionTitleEditor(for: editingID)
            }
        }
    }

    /// Moves a pressed tab along with the pointer until the button is up. The views are made anew
    /// for each order, so none of them could follow the drag itself.
    private func trackDrag(of id: UUID, from press: NSEvent) {
        let start = press.locationInWindow.x
        var dragging = false
        while let event = window?.nextEvent(matching: [.leftMouseDragged, .leftMouseUp]),
              event.type == .leftMouseDragged {
            let x = event.locationInWindow.x
            dragging = dragging || abs(x - start) > 4
            guard dragging, let from = items.firstIndex(where: { $0.id == id }) else { continue }
            stackView.layoutSubtreeIfNeeded()
            // After those whose middle is to the left of the pointer.
            let place = tabViews.filter { other, view in
                other != id && view.convert(view.bounds, to: nil).midX < x
            }.count
            if place != from {
                onMove?(id, place)
            }
        }
        if let window {
            holdWindow(at: window.mouseLocationOutsideOfEventStream)
        }
    }

    private func cancelEditing() {
        guard let editingID else { return }
        self.editingID = nil
        titleEditor.isHidden = true
        tabViews[editingID]?.setEditing(false)
    }

    @objc private func addTab() {
        onNewTab?()
    }

    @objc private func toggleSurfaceZoom() {
        onToggleSurfaceZoom?()
    }

    private func commitTitleEditor(_ text: String? = nil) {
        guard let editingID else {
            return
        }
        let currentText: String = text ?? titleEditor.string
        let cleaned = currentText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleaned.isEmpty else {
            cancelEditing()
            return
        }
        commitTitle(id: editingID, title: cleaned)
    }

    private func commitTitle(id: UUID, title: String) {
        editingID = nil
        titleEditor.isHidden = true
        tabViews[id]?.setEditing(false)
        tabViews[id]?.setTitle(title)
        onCommitTitle?(id, title)
    }

    private func positionTitleEditor(for tabID: UUID) {
        guard let tabView = tabViews[tabID] else { return }
        let tabFrame = convert(tabView.bounds, from: tabView)
        let editorX = tabFrame.minX + 14
        let editorHeight: CGFloat = 18
        titleEditor.frame = NSRect(
            x: editorX,
            y: max(0, tabFrame.midY - editorHeight / 2),
            width: max(32, tabFrame.width - 42),
            height: editorHeight
        )
    }
}

@MainActor
private final class LingXiaTerminalTabChromeView: NSView {
    var onSelect: ((UUID) -> Void)?
    var onPress: ((UUID, NSEvent) -> Void)?
    var onRenameRequest: ((UUID) -> Void)?
    var onClose: ((UUID) -> Void)?

    private let itemID: UUID
    private var isActive: Bool
    private var titleValue: String
    private let closeButton = LingXiaTerminalCloseTabButton()
    private var tracking: NSTrackingArea?
    private var editing = false
    var status: LingXiaTerminalTabStatus? {
        didSet {
            guard oldValue != status else { return }
            showStatus()
        }
    }
    private var isHovered = false {
        didSet {
            guard oldValue != isHovered else { return }
            updateChrome()
        }
    }

    init(item: LingXiaTerminalTabRailView.Item) {
        self.itemID = item.id
        self.isActive = item.active
        self.titleValue = item.title.isEmpty ? "terminal" : item.title
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        wantsLayer = true
        layer?.backgroundColor = NSColor.clear.cgColor
        layer?.masksToBounds = false
        setContentHuggingPriority(.defaultLow, for: .horizontal)
        setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        status = item.status
        followLanguage { $0.showStatus() }

        closeButton.target = self
        closeButton.action = #selector(closeTab)

        addSubview(closeButton)
        updateChrome()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    nonisolated override var isFlipped: Bool { true }

    override var intrinsicContentSize: NSSize {
        NSSize(width: 188, height: 28)
    }

    private func showStatus() {
        toolTip = status?.text ?? L10n.string("lx_terminal_rename_hint")
        needsDisplay = true
    }

    override func isAccessibilityElement() -> Bool { true }
    override func accessibilityRole() -> NSAccessibility.Role? { .radioButton }
    override func accessibilityLabel() -> String? { titleValue }
    override func accessibilityValue() -> Any? { isActive }
    override func accessibilityHelp() -> String? { status?.text }

    override func accessibilityPerformPress() -> Bool {
        onSelect?(itemID)
        return true
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        true
    }

    override func layout() {
        super.layout()
        let closeSize: CGFloat = 16
        closeButton.frame = NSRect(
            x: max(0, bounds.width - closeSize - 10),
            y: max(0, (bounds.height - closeSize) / 2),
            width: closeSize,
            height: closeSize
        )

    }

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        drawTabBackground()
        drawTabTitle()
    }

    override func mouseDown(with event: NSEvent) {
        if event.clickCount >= 2 {
            onRenameRequest?(itemID)
            return
        }
        onSelect?(itemID)
        onPress?(itemID, event)
    }

    override func rightMouseDown(with event: NSEvent) {
        // The tab itself has no context menu; pane-level right click owns terminal actions.
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        nil
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking {
            removeTrackingArea(tracking)
        }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.activeInKeyWindow, .mouseEnteredAndExited, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        tracking = area
    }

    override func mouseEntered(with event: NSEvent) {
        isHovered = true
    }

    override func mouseExited(with event: NSEvent) {
        isHovered = false
    }

    func setEditing(_ editing: Bool) {
        self.editing = editing
        needsDisplay = true
    }

    @objc private func closeTab() {
        onClose?(itemID)
    }

    func setTitle(_ title: String) {
        titleValue = title.trimmingCharacters(in: .whitespacesAndNewlines)
        needsDisplay = true
    }

    private func drawTabBackground() {
        let scale = max(1, window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2)
        let pixel = 1 / scale
        let rect = NSRect(x: 0, y: 2, width: bounds.width, height: bounds.height - 2)

        if isActive {
            let activePath = topRoundedPath(in: rect, radius: 8)
            NSColor.lxTerminalBackground.setFill()
            activePath.fill()

            NSColor.lxTerminalForeground.withAlphaComponent(0.07).setFill()
            NSRect(x: 10, y: 3, width: max(0, bounds.width - 20), height: pixel).fill()

            // Active tabs visually connect into the terminal body, like iTerm tab strips.
            NSColor.lxTerminalBackground.setFill()
            NSRect(x: 0, y: bounds.height - 5, width: bounds.width, height: 5).fill()
        } else {
            if isHovered {
                let inactivePath = NSBezierPath(roundedRect: rect.insetBy(dx: 2, dy: 5), xRadius: 7, yRadius: 7)
                NSColor.lxTerminalForeground.withAlphaComponent(0.045).setFill()
                inactivePath.fill()
            }

            if !isHovered {
                NSColor.lxTerminalForeground.withAlphaComponent(0.055).setFill()
                NSRect(x: bounds.width - pixel, y: 9, width: pixel, height: max(0, bounds.height - 18)).fill()
            }
        }
    }

    private func drawTabTitle() {
        let titleX = 14 + drawStatus()
        let titleRect = NSRect(x: titleX, y: 7, width: max(0, closeButton.frame.minX - 8 - titleX), height: 17)

        guard !editing else { return }
        let paragraph = NSMutableParagraphStyle()
        paragraph.lineBreakMode = .byTruncatingTail
        paragraph.alignment = .left
        let titleColor = isActive
            ? NSColor.lxTerminalForeground.withAlphaComponent(0.97)
            : NSColor.lxTerminalForeground.withAlphaComponent(isHovered ? 0.78 : 0.66)
        (titleValue as NSString).draw(
            in: titleRect,
            withAttributes: [
                .font: NSFont.systemFont(ofSize: 12, weight: isActive ? .semibold : .medium),
                .foregroundColor: titleColor,
                .paragraphStyle: paragraph
            ]
        )
    }

    /// Draws the status before the title and returns the width it takes.
    private func drawStatus() -> CGFloat {
        guard let status, !editing else { return 0 }
        let box = NSRect(x: 12, y: 9, width: 13, height: 13)
        if status.kind == .working, let progress = status.progress {
            let center = NSPoint(x: box.midX, y: box.midY)
            let ring = NSBezierPath(ovalIn: box.insetBy(dx: 1.5, dy: 1.5))
            ring.lineWidth = 2
            status.color.withAlphaComponent(0.3).setStroke()
            ring.stroke()
            let arc = NSBezierPath()
            // This view is flipped, so clockwise is the way angles grow.
            arc.appendArc(
                withCenter: center, radius: box.width / 2 - 1.5,
                startAngle: -90, endAngle: -90 + 3.6 * CGFloat(progress)
            )
            arc.lineWidth = 2
            NSColor.controlAccentColor.setStroke()
            arc.stroke()
        } else {
            let configuration = NSImage.SymbolConfiguration(pointSize: 11, weight: .semibold)
                .applying(.init(paletteColors: [status.kind == .blocked || status.kind == .done || status.kind == .error ? .white : status.color, status.color]))
            let image = NSImage(systemSymbolName: status.symbol, accessibilityDescription: nil)?
                .withSymbolConfiguration(configuration)
            if let image {
                let size = image.size
                image.draw(
                    in: NSRect(x: box.midX - size.width / 2, y: box.midY - size.height / 2, width: size.width, height: size.height),
                    from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil
                )
            }
        }
        return 17
    }

    private func topRoundedPath(in rect: NSRect, radius: CGFloat) -> NSBezierPath {
        let radius = min(radius, rect.width / 2, rect.height)
        let path = NSBezierPath()
        path.move(to: NSPoint(x: rect.minX, y: rect.maxY))
        path.line(to: NSPoint(x: rect.minX, y: rect.minY + radius))
        path.curve(
            to: NSPoint(x: rect.minX + radius, y: rect.minY),
            controlPoint1: NSPoint(x: rect.minX, y: rect.minY + radius * 0.45),
            controlPoint2: NSPoint(x: rect.minX + radius * 0.45, y: rect.minY)
        )
        path.line(to: NSPoint(x: rect.maxX - radius, y: rect.minY))
        path.curve(
            to: NSPoint(x: rect.maxX, y: rect.minY + radius),
            controlPoint1: NSPoint(x: rect.maxX - radius * 0.45, y: rect.minY),
            controlPoint2: NSPoint(x: rect.maxX, y: rect.minY + radius * 0.45)
        )
        path.line(to: NSPoint(x: rect.maxX, y: rect.maxY))
        path.close()
        return path
    }

    private func updateChrome() {
        closeButton.alphaValue = isActive || isHovered ? 1 : 0.48
        closeButton.contentTintColor = NSColor.lxTerminalForeground.withAlphaComponent(isActive ? 0.62 : 0.40)
        needsDisplay = true
    }

    func refreshChromeColors() {
        updateChrome()
    }
}

@MainActor
private final class LingXiaTerminalCloseTabButton: NSButton {
    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        title = "×"
        isBordered = false
        font = NSFont.systemFont(ofSize: 12, weight: .medium)
        focusRingType = .none
        wantsLayer = true
        layer?.cornerRadius = 5
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        nil
    }
}

@MainActor
private class LingXiaTerminalRailIconButton: NSButton {
    private var hovered = false {
        didSet { updateAppearance() }
    }
    private var tracking: NSTrackingArea?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        isBordered = false
        imagePosition = .imageOnly
        font = NSFont.systemFont(ofSize: 12, weight: .semibold)
        focusRingType = .none
        wantsLayer = true
        layer?.cornerRadius = 4
        updateAppearance()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking {
            removeTrackingArea(tracking)
        }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.activeInKeyWindow, .mouseEnteredAndExited, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        tracking = area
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

    func applySymbol(systemName: String, fallbackTitle: String) {
        if let symbol = NSImage(systemSymbolName: systemName, accessibilityDescription: nil) {
            symbol.isTemplate = true
            image = symbol
            title = ""
            imagePosition = .imageOnly
        } else {
            image = nil
            title = fallbackTitle
            imagePosition = .noImage
        }
    }

    func refreshChromeColors() {
        updateAppearance()
    }

    private func updateAppearance() {
        layer?.backgroundColor = hovered
            ? NSColor.lxTerminalForeground.withAlphaComponent(0.065).cgColor
            : NSColor.clear.cgColor
        layer?.borderWidth = 0
        layer?.borderColor = NSColor.clear.cgColor
        contentTintColor = NSColor.lxTerminalForeground.withAlphaComponent(hovered ? 0.92 : 0.68)
    }
}

@MainActor
private final class LingXiaTerminalAddTabButton: LingXiaTerminalRailIconButton {
    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        applySymbol(systemName: "plus", fallbackTitle: "+")
        followName("lx_terminal_new_tab", toolTip: true)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }
}

@MainActor
private final class LingXiaTerminalZoomButton: LingXiaTerminalRailIconButton {
    private var zoomed = false

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        followLanguage { $0.setZoomed($0.zoomed) }
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func setZoomed(_ zoomed: Bool) {
        self.zoomed = zoomed
        if zoomed {
            applySymbol(systemName: "arrow.down.right.and.arrow.up.left", fallbackTitle: "[]")
            toolTip = L10n.string("lx_terminal_restore_size")
        } else {
            applySymbol(systemName: "arrow.up.left.and.arrow.down.right", fallbackTitle: "[ ]")
            toolTip = L10n.string("lx_terminal_zoom")
        }
    }
}

#endif
