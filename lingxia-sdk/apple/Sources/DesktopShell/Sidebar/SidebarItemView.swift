#if os(macOS)
import AppKit
import CLingXiaRustAPI

/// A single page entry in the sidebar (~34pt high)
/// Displays icon + title + optional badge/red dot, with hover/selection highlighting
@MainActor
class SidebarItemView: NSView {

    struct Layout {
        static let height: CGFloat = 34
        static let iconSize: CGFloat = 18
        static let leadingPadding: CGFloat = 30
        static let trailingPadding: CGFloat = 8
        static let iconTitleSpacing: CGFloat = 8
        static let cornerRadius: CGFloat = 6
        /// Inset from item leading edge so the selection background
        /// aligns with the connector line (SidebarGroupView.Layout.groupInset + 14 - groupInset = 14).
        static let selectionLeadingInset: CGFloat = 22
    }

    private let selectionBackground = NSView()
    private let iconView = NSImageView()
    private let titleLabel = NSTextField(labelWithString: "")
    private let badgeLabel = NSTextField(labelWithString: "")
    private let badgeBackground = NSView()
    private let redDotView = NSView()

    private var trackingArea: NSTrackingArea?
    private(set) var isHovered = false
    var isSelected = false {
        didSet {
            guard oldValue != isSelected else { return }
            setAccessibilityValue(NSNumber(value: isSelected))
            setAccessibilitySelected(isSelected)
            updateAppearance(animated: true)
            if window != nil { NSAccessibility.post(element: self, notification: .valueChanged) }
        }
    }
    /// Whether this item currently shows a badge or red dot — feeds the
    /// group header's collapsed aggregate.
    private(set) var hasNotification = false
    /// Collapses the hidden badge capsule to zero width so it stops
    /// reserving title space on rows without a badge.
    private var badgeCollapsed: NSLayoutConstraint?
    private var badgeTextPins: [NSLayoutConstraint] = []
    /// The item's single icon; selection is styled, not swapped, exactly like
    /// the mobile tabbar.
    private var iconPath = ""
    private var iconIsTemplate = true
    /// Decoded, tile-sized icons by app + path + file stamp. Every sidebar
    /// refresh reconfigures every row; decoding the PNG/PDF again each time
    /// was most of the per-click main-thread cost.
    private static var iconCache: [String: (image: NSImage, isTemplate: Bool)] = [:]

    let itemIndex: Int
    /// Declaration index in `lxapp.json` — what `TabBarClick` and selection key on.
    /// `itemIndex` is the visible slot, which diverges once `showOn` drops an item.
    private(set) var tabIndex: Int
    let appId: String
    var onClick: ((Int) -> Void)?

    /// The sidebar, or the panel a rail opens.
    private let ground: LxAppHostGround

    init(appId: String, itemIndex: Int, ground: LxAppHostGround = .shell) {
        self.appId = appId
        self.ground = ground
        self.itemIndex = itemIndex
        self.tabIndex = itemIndex
        super.init(frame: .zero)
        setupViews()
        focusRingType = .none
        setAccessibilityElement(true)
        setAccessibilityRole(.radioButton)
        setAccessibilityValue(NSNumber(value: false))
        ([titleLabel, badgeLabel, iconView] as [NSView]).forEach { $0.setAccessibilityElement(false) }
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override var mouseDownCanMoveWindow: Bool { false }

    private func setupViews() {
        wantsLayer = true

        // Selection/hover background — inset to align with the connector line
        selectionBackground.translatesAutoresizingMaskIntoConstraints = false
        selectionBackground.wantsLayer = true
        selectionBackground.layer?.cornerRadius = 7
        addSubview(selectionBackground)
        // Icon
        iconView.translatesAutoresizingMaskIntoConstraints = false
        iconView.imageScaling = .scaleProportionallyDown
        iconView.wantsLayer = true
        addSubview(iconView)

        // Title
        titleLabel.translatesAutoresizingMaskIntoConstraints = false
        titleLabel.font = NSFont.systemFont(ofSize: 15)
        titleLabel.textColor = LxAppHostTheme.foreground
        titleLabel.lineBreakMode = .byTruncatingTail
        titleLabel.maximumNumberOfLines = 1
        addSubview(titleLabel)

        // Badge background
        badgeBackground.translatesAutoresizingMaskIntoConstraints = false
        badgeBackground.wantsLayer = true
        badgeBackground.layer?.backgroundColor = themeCGColor(NSColor.systemRed)
        badgeBackground.layer?.cornerRadius = 7.5
        badgeBackground.isHidden = true
        addSubview(badgeBackground)

        // Badge label
        badgeLabel.translatesAutoresizingMaskIntoConstraints = false
        badgeLabel.font = NSFont.systemFont(ofSize: 9.5, weight: .semibold)
        badgeLabel.textColor = NSColor.white
        badgeLabel.alignment = .center
        badgeLabel.isHidden = true
        badgeBackground.addSubview(badgeLabel)

        // Red dot
        redDotView.translatesAutoresizingMaskIntoConstraints = false
        redDotView.wantsLayer = true
        redDotView.layer?.backgroundColor = themeCGColor(NSColor.systemRed)
        redDotView.layer?.cornerRadius = 4
        redDotView.isHidden = true
        addSubview(redDotView)

        NSLayoutConstraint.activate([
            heightAnchor.constraint(equalToConstant: Layout.height),

            // Selection background: inset from item leading to align with connector line
            selectionBackground.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Layout.selectionLeadingInset),
            selectionBackground.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
            selectionBackground.topAnchor.constraint(equalTo: topAnchor, constant: 2),
            selectionBackground.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -2),

            iconView.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Layout.leadingPadding),
            iconView.centerYAnchor.constraint(equalTo: centerYAnchor),
            iconView.widthAnchor.constraint(equalToConstant: Layout.iconSize),
            iconView.heightAnchor.constraint(equalToConstant: Layout.iconSize),

            titleLabel.leadingAnchor.constraint(equalTo: iconView.trailingAnchor, constant: Layout.iconTitleSpacing),
            titleLabel.centerYAnchor.constraint(equalTo: centerYAnchor),
            titleLabel.trailingAnchor.constraint(lessThanOrEqualTo: badgeBackground.leadingAnchor, constant: -6),

            // Inside the selection card's edge so a selected row keeps the
            // badge fully on the card, with clear air to the sidebar edge.
            badgeBackground.trailingAnchor.constraint(equalTo: selectionBackground.trailingAnchor, constant: -10),
            badgeBackground.centerYAnchor.constraint(equalTo: centerYAnchor),
            badgeBackground.heightAnchor.constraint(equalToConstant: 15),

            badgeLabel.centerXAnchor.constraint(equalTo: badgeBackground.centerXAnchor),
            badgeLabel.centerYAnchor.constraint(equalTo: badgeBackground.centerYAnchor),


            redDotView.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Layout.trailingPadding),
            redDotView.centerYAnchor.constraint(equalTo: centerYAnchor),
            redDotView.widthAnchor.constraint(equalToConstant: 8),
            redDotView.heightAnchor.constraint(equalToConstant: 8),
        ])

        updateAppearance()
    }

    /// Configure with TabBarItem data from Rust
    private func setBadgeVisible(_ visible: Bool) {
        if badgeCollapsed == nil {
            // Equalities pin the capsule's width to its text (inequalities
            // leave it under-determined and the engine stretches it); the
            // zero-width alternative collapses hidden capsules entirely.
            badgeTextPins = [
                badgeLabel.leadingAnchor.constraint(equalTo: badgeBackground.leadingAnchor, constant: 5),
                badgeLabel.trailingAnchor.constraint(equalTo: badgeBackground.trailingAnchor, constant: -5),
                badgeBackground.widthAnchor.constraint(greaterThanOrEqualToConstant: 15),
            ]
            badgeCollapsed = badgeBackground.widthAnchor.constraint(equalToConstant: 0)
        }
        if visible {
            badgeCollapsed?.isActive = false
            NSLayoutConstraint.activate(badgeTextPins)
        } else {
            NSLayoutConstraint.deactivate(badgeTextPins)
            badgeCollapsed?.isActive = true
        }
    }

    func configure(item: TabBarItem) {
        tabIndex = item.cachedIndex
        titleLabel.stringValue = item.cachedText
        hasNotification = false
        badgeLabel.isHidden = true
        badgeBackground.isHidden = true
        redDotView.isHidden = true
        setBadgeVisible(false)

        iconPath = item.cachedIconPath
        loadIcon(path: iconPath)

        // Badge / red dot from Rust state
        if let rustItem = getTabBarItem(appId, Int32(itemIndex)) {
            let badgeText = rustItem.badge.toString()
            hasNotification = !badgeText.isEmpty || rustItem.has_red_dot
            if !badgeText.isEmpty {
                badgeLabel.stringValue = badgeText
                badgeLabel.isHidden = false
                badgeBackground.isHidden = false
                setBadgeVisible(true)
                redDotView.isHidden = true
            } else if rustItem.has_red_dot {
                badgeLabel.isHidden = true
                badgeBackground.isHidden = true
                setBadgeVisible(false)
                redDotView.isHidden = false
            } else {
                badgeLabel.isHidden = true
                badgeBackground.isHidden = true
                setBadgeVisible(false)
                redDotView.isHidden = true
            }
        }
        let title = item.cachedText.isEmpty ? item.cachedPagePath : item.cachedText
        setAccessibilityLabel(badgeLabel.isHidden ? title : "\(title), \(badgeLabel.stringValue)")
    }

    private func loadIcon(path: String) {
        let key = "\(appId)|\(path)|\(TabBarHelper.fileStamp(path))"
        if let cached = Self.iconCache[key] {
            applyIcon(cached.image, isTemplate: cached.isTemplate)
            return
        }
        let image: NSImage?
        if path.hasPrefix("SF:") {
            let symbolName = String(path.dropFirst(3))
            image = NSImage(systemSymbolName: symbolName, accessibilityDescription: nil)
        } else if path.hasPrefix("/") {
            image = TabBarHelper.chromeIconImage(contentsOfFile: path)
        } else if !path.isEmpty {
            // Try bundle image first, then resources path
            if let bundleImage = NSImage(named: path) {
                image = bundleImage
            } else {
                let resourcesPath = Bundle.main.resourcePath ?? ""
                let fullPath = "\(resourcesPath)/\(appId)/\(path)"
                image = TabBarHelper.chromeIconImage(contentsOfFile: fullPath)
            }
        } else {
            image = nil
        }

        let resolvedPath = image == nil ? "SF:doc" : path
        let resolvedImage = image
            ?? NSImage(systemSymbolName: "doc", accessibilityDescription: nil)
        let isTemplate = TabBarHelper.isTemplateIcon(resolvedPath)
        let sized = resolvedImage.map {
            TabBarHelper.appKitIcon($0, path: resolvedPath, size: Layout.iconSize)
        }
        if let sized {
            Self.iconCache[key] = (sized, isTemplate)
        }
        applyIcon(sized, isTemplate: isTemplate)
    }

    private func applyIcon(_ image: NSImage?, isTemplate: Bool) {
        iconIsTemplate = isTemplate
        iconView.image = image
        iconView.layer?.cornerRadius = isTemplate ? 0 : Layout.iconSize * TabBarHelper.appTileCornerRatio
        iconView.layer?.masksToBounds = !isTemplate
        updateAppearance()
    }

    private func updateAppearance(animated: Bool = false) {
        let fill = isSelected ? LxAppHostTheme.step(.selected, on: ground) :
            (isHovered ? LxAppHostTheme.step(.hovered, on: ground) : NSColor.clear)
        if animated, window != nil, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion,
           let layer = selectionBackground.layer {
            let fade = CABasicAnimation(keyPath: "backgroundColor")
            fade.fromValue = layer.presentation()?.backgroundColor ?? layer.backgroundColor
            fade.toValue = themeCGColor(fill)
            fade.duration = 0.14
            layer.add(fade, forKey: "selection")
        } else {
            selectionBackground.layer?.removeAnimation(forKey: "selection")
        }
        selectionBackground.layer?.backgroundColor = themeCGColor(fill)
        titleLabel.font = NSFont.systemFont(ofSize: 15, weight: isSelected ? .semibold : .regular)
        titleLabel.textColor = LxAppHostTheme.foreground
        iconView.contentTintColor = iconIsTemplate ? (isSelected ? LxAppHostTheme.accent : LxAppHostTheme.mutedForeground) : nil
    }

    override var acceptsFirstResponder: Bool { true }

    /// The ring is for a reader at the keyboard: focus from a click, or as the window's first
    /// view, shows none beside the selection.
    override func becomeFirstResponder() -> Bool {
        focusRingType = NSApp.currentEvent?.type == .keyDown ? .exterior : .none
        return super.becomeFirstResponder()
    }

    override var focusRingMaskBounds: NSRect { selectionBackground.frame }
    override func drawFocusRingMask() {
        NSBezierPath(roundedRect: focusRingMaskBounds, xRadius: 7, yRadius: 7).fill()
    }

    override func accessibilityPerformPress() -> Bool {
        guard let onClick, !isHiddenOrHasHiddenAncestor else { return false }
        onClick(tabIndex)
        return true
    }

    override func keyDown(with event: NSEvent) {
        guard event.modifierFlags.intersection([.command, .control, .option]).isEmpty else {
            super.keyDown(with: event)
            return
        }
        switch event.keyCode {
        case 36, 49, 76:
            if !event.isARepeat { _ = accessibilityPerformPress() }
        case 125, 126:
            let rows = superview?.subviews.compactMap { $0 as? SidebarItemView }.filter { !$0.isHidden } ?? []
            guard let i = rows.firstIndex(where: { $0 === self }) else { return }
            let next = i + (event.keyCode == 125 ? 1 : -1)
            if rows.indices.contains(next) {
                window?.makeFirstResponder(rows[next])
                rows[next].scrollToVisible(rows[next].bounds)
            }
        default: super.keyDown(with: event)
        }
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        updateAppearance()
    }

    // MARK: - Hit testing

    override func hitTest(_ point: NSPoint) -> NSView? {
        // AppKit gives this point in the superview's coordinate space here.
        guard !isHidden, frame.contains(point) else { return nil }
        return self
    }

    // MARK: - Mouse tracking

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let existing = trackingArea {
            removeTrackingArea(existing)
        }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.mouseEnteredAndExited, .activeInActiveApp],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        trackingArea = area
    }

    override func mouseEntered(with event: NSEvent) {
        isHovered = true
        updateAppearance()
    }

    override func mouseExited(with event: NSEvent) {
        isHovered = false
        updateAppearance()
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        return true
    }

    override func mouseDown(with event: NSEvent) {
        onClick?(tabIndex)
    }
}

#endif
