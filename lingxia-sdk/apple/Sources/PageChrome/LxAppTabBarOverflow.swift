import CoreGraphics

/// The list a capsule's "more" opens.
enum PopoverMetrics {
    static let cornerRadius: CGFloat = 24
    static let padding: CGFloat = 4
    static let rowHeight: CGFloat = 48
    static let pillInset: CGFloat = 4
    static let gap: CGFloat = 8
    static let maxWidth: CGFloat = 240
    static let iconSize: CGFloat = 24
    static let iconLabelSpacing: CGFloat = 12
    static let rowInset: CGFloat = 16
    /// Between the list and the screen's far edge.
    static let screenMargin: CGFloat = 8

    static func contentHeight(rows: Int) -> CGFloat { 2 * padding + CGFloat(rows) * rowHeight }

    /// The list over a bar that leaves `room` above it; what does not fit scrolls.
    static func height(rows: Int, room: CGFloat) -> CGFloat {
        max(0, min(contentHeight(rows: rows), room - gap - screenMargin))
    }
}

#if os(iOS)
import UIKit

/// The tab items a compact strip could not fit, shown as a panel directly above
/// the bar so the "more" slot reads as an extension of it rather than a modal.
@MainActor
final class LxAppTabBarOverflowPanel: UIView {
    private enum Metrics {
        static let columns = 5
        static let cornerRadius: CGFloat = 16
        static let panelPadding: CGFloat = 8
        static let horizontalInset: CGFloat = 12
        static let bottomGap: CGFloat = 8
        static let cellHeight: CGFloat = 64
        static let iconSize: CGFloat = 24
        static let enterDuration: TimeInterval = 0.16
    }

    /// A phone capsule's "more" opens an anchored popover instead of the panel.
    struct Popover {
        /// The capsule the popover hangs from.
        weak var capsule: UIView?
        weak var anchor: UIView?
        let normal: UIColor
        let selected: UIColor
        let pill: UIColor
        let surface: UIColor
        let hairline: UIColor
    }

    private let panel = UIView()
    private let scrim = UIView()
    private let indices: [Int]
    private var popover: Popover?
    private var paintRows: [(_ normal: UIColor, _ selected: UIColor, _ pill: UIColor) -> Void] = []

    func restyle(config: TabBar, appId: String, popover: Popover?) {
        if let popover {
            self.popover = popover
            panel.backgroundColor = popover.surface
            contactShadow?.backgroundColor = popover.surface
            panel.layer.borderColor = popover.hairline.cgColor
            paintRows.forEach { $0(popover.normal, popover.selected, popover.pill) }
        } else {
            panel.backgroundColor = TabBarHelper.isTransparent(config.background_color)
                ? WebViewManager.overflowPanelColor(appId: appId)
                : PlatformColor(argb: config.background_color)
            let selected = PlatformColor(argb: config.selected_color)
            let normal = PlatformColor(argb: config.color)
            paintRows.forEach { $0(normal, selected, selected.withAlphaComponent(TabBarMetrics.activeIndicatorOpacity)) }
        }
    }
    private var contactShadow: UIView?
    private let onPick: (Int) -> Void
    private let onDismiss: () -> Void
    private var didDismiss = false
    private var closing = false
    private var folded = CGAffineTransform.identity
    private let scroll = UIScrollView()
    private weak var currentRow: UIButton?

    /// - Parameters:
    ///   - indices: positions in `items` to offer, in declaration order.
    ///   - onPick: receives the picked item's declaration index.
    init(
        items: [TabBarItem],
        indices: [Int],
        config: TabBar,
        selectedIndex: Int,
        appId: String,
        popover: Popover? = nil,
        onPick: @escaping (Int) -> Void,
        onDismiss: @escaping () -> Void
    ) {
        self.indices = indices
        self.popover = popover
        self.onPick = onPick
        self.onDismiss = onDismiss
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        isOpaque = false
        backgroundColor = .clear
        layer.zPosition = 10_000
        buildScrim()
        if let popover {
            buildPopover(items: items, selectedIndex: selectedIndex, appId: appId, style: popover)
        } else {
            buildPanel(items: items, config: config, selectedIndex: selectedIndex, appId: appId)
        }
        restyle(config: config, appId: appId, popover: popover)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    /// Fills `host`, which the page chrome already pins above the strip.
    func present(in host: UIView, above _: UIView) {
        translatesAutoresizingMaskIntoConstraints = false
        host.addSubview(self)
        NSLayoutConstraint.activate([
            topAnchor.constraint(equalTo: host.topAnchor),
            leadingAnchor.constraint(equalTo: host.leadingAnchor),
            trailingAnchor.constraint(equalTo: host.trailingAnchor),
            bottomAnchor.constraint(equalTo: host.bottomAnchor)
        ])
        if let capsule = popover?.capsule {
            presentPopover(in: host, capsule: capsule)
            return
        }
        NSLayoutConstraint.activate([
            panel.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Metrics.horizontalInset),
            panel.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Metrics.horizontalInset),
            panel.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -Metrics.bottomGap)
        ])

        scrim.alpha = 0
        host.layoutIfNeeded()
        layoutIfNeeded()
        panel.transform = CGAffineTransform(translationX: 0, y: panel.bounds.height)
        UIView.animate(withDuration: Metrics.enterDuration) {
            self.scrim.alpha = 1
            self.panel.transform = .identity
        }
    }

    @objc private func dismiss() {
        guard !closing, !didDismiss else { return }
        guard popover != nil, !UIAccessibility.isReduceMotionEnabled else {
            finishDismiss()
            return
        }
        closing = true
        panel.isUserInteractionEnabled = false
        UIView.animate(withDuration: 0.14, delay: 0, options: [.beginFromCurrentState, .curveEaseIn]) {
            self.panel.transform = self.folded
            self.contactShadow?.transform = self.folded
            self.panel.alpha = 0
            self.contactShadow?.alpha = 0
            self.scrim.alpha = 0
        } completion: { _ in self.finishDismiss() }
    }

    func closeFromAnchor() { dismiss() }

    override func accessibilityPerformEscape() -> Bool {
        dismiss()
        return true
    }

    func dismissPanel() {
        finishDismiss()
    }

    private func finishDismiss() {
        guard !didDismiss else { return }
        didDismiss = true
        isUserInteractionEnabled = false
        let host = superview
        removeFromSuperview()
        if host?.subviews.contains(where: { $0 is LxAppTabBarOverflowPanel }) != true {
            host?.isUserInteractionEnabled = false
        }
        onDismiss()
    }

    /// Anchor in physical coordinates, including when UIKit mirrors the stack.
    private func presentPopover(in host: UIView, capsule: UIView) {
        host.layoutIfNeeded()
        layoutIfNeeded()
        let frame = capsule.convert(capsule.bounds, to: self)
        let anchor = popover?.anchor ?? capsule
        let cell = anchor.convert(anchor.bounds, to: self)
        let width = min(frame.width, PopoverMetrics.maxWidth)
        let x = min(max(cell.midX - width / 2, frame.minX), frame.maxX - width)
        let ideal = panel.heightAnchor.constraint(equalTo: scroll.contentLayoutGuide.heightAnchor)
        ideal.priority = .defaultHigh
        NSLayoutConstraint.activate([
            panel.widthAnchor.constraint(equalToConstant: width),
            panel.leftAnchor.constraint(equalTo: leftAnchor, constant: x),
            frame.midY < bounds.midY
                ? panel.topAnchor.constraint(equalTo: topAnchor, constant: frame.maxY + PopoverMetrics.gap)
                : panel.topAnchor.constraint(greaterThanOrEqualTo: safeAreaLayoutGuide.topAnchor, constant: 8),
            frame.midY < bounds.midY
                ? panel.bottomAnchor.constraint(lessThanOrEqualTo: safeAreaLayoutGuide.bottomAnchor, constant: -8)
                : panel.bottomAnchor.constraint(equalTo: topAnchor, constant: frame.minY - PopoverMetrics.gap),
            ideal
        ])
        layoutIfNeeded()
        if let currentRow {
            scroll.scrollRectToVisible(currentRow.convert(currentRow.bounds, to: scroll), animated: false)
        }
        accessibilityViewIsModal = true
        UIAccessibility.post(notification: .layoutChanged, argument: (currentRow as UIView?) ?? scroll)
        guard !UIAccessibility.isReduceMotionEnabled else { return }
        let grow = CGAffineTransform(translationX: (cell.midX - panel.frame.midX) * 0.1,
                                     y: panel.bounds.height * 0.05).scaledBy(x: 0.9, y: 0.9)
        folded = grow
        scrim.alpha = 0
        panel.alpha = 0
        contactShadow?.alpha = 0
        panel.transform = grow
        contactShadow?.transform = grow
        UIView.animate(withDuration: Metrics.enterDuration) {
            self.scrim.alpha = 1
            self.panel.alpha = 1
            self.contactShadow?.alpha = 1
            self.panel.transform = .identity
            self.contactShadow?.transform = .identity
        }
    }

    private func buildPopover(items: [TabBarItem], selectedIndex: Int, appId: String, style: Popover) {
        panel.translatesAutoresizingMaskIntoConstraints = false
        panel.layer.cornerRadius = PopoverMetrics.cornerRadius
        panel.layer.borderWidth = 1 / UIScreen.main.scale
        panel.isUserInteractionEnabled = true
        var contact: UIView?
        iOSTabBarWrapper.applyPlateShadow(ambient: panel, contact: &contact, surface: style.surface, in: self)
        contactShadow = contact
        addSubview(panel)
        if let contact {
            NSLayoutConstraint.activate([
                contact.topAnchor.constraint(equalTo: panel.topAnchor),
                contact.bottomAnchor.constraint(equalTo: panel.bottomAnchor),
                contact.leadingAnchor.constraint(equalTo: panel.leadingAnchor),
                contact.trailingAnchor.constraint(equalTo: panel.trailingAnchor)
            ])
        }

        let rows = UIStackView()
        rows.axis = .vertical
        rows.translatesAutoresizingMaskIntoConstraints = false
        scroll.translatesAutoresizingMaskIntoConstraints = false
        scroll.layer.cornerRadius = PopoverMetrics.cornerRadius
        scroll.contentInsetAdjustmentBehavior = .never
        panel.addSubview(scroll)
        scroll.addSubview(rows)
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: panel.topAnchor),
            scroll.bottomAnchor.constraint(equalTo: panel.bottomAnchor),
            scroll.leftAnchor.constraint(equalTo: panel.leftAnchor),
            scroll.rightAnchor.constraint(equalTo: panel.rightAnchor),
            scroll.contentLayoutGuide.widthAnchor.constraint(equalTo: scroll.frameLayoutGuide.widthAnchor)
        ])
        for index in indices where index < items.count {
            rows.addArrangedSubview(buildPopoverRow(
                item: items[index],
                index: index,
                selected: items[index].cachedIndex == selectedIndex,
                appId: appId,
                style: style
            ))
        }
        NSLayoutConstraint.activate([
            rows.topAnchor.constraint(equalTo: scroll.contentLayoutGuide.topAnchor, constant: PopoverMetrics.padding),
            rows.leadingAnchor.constraint(equalTo: scroll.contentLayoutGuide.leadingAnchor, constant: PopoverMetrics.padding),
            rows.trailingAnchor.constraint(equalTo: scroll.contentLayoutGuide.trailingAnchor, constant: -PopoverMetrics.padding),
            rows.bottomAnchor.constraint(equalTo: scroll.contentLayoutGuide.bottomAnchor, constant: -PopoverMetrics.padding)
        ])
    }

    private func buildPopoverRow(item: TabBarItem, index: Int, selected: Bool, appId: String, style: Popover) -> UIView {
        let button = UIButton(type: .custom)
        button.tag = item.cachedIndex
        button.isSelected = selected
        if selected { currentRow = button }
        button.accessibilityLabel = item.spokenName
        button.accessibilityValue = tabItemBadge(appId: appId, position: index)
        button.addTarget(self, action: #selector(cellTapped(_:)), for: .touchUpInside)
        button.heightAnchor.constraint(equalToConstant: PopoverMetrics.rowHeight).isActive = true
        let ink = selected ? style.selected : style.normal
        var marker: UIView?
        var glyph: UIImageView?

        if selected {
            let pill = TabItemPill()
            marker = pill
            pill.isUserInteractionEnabled = false
            pill.translatesAutoresizingMaskIntoConstraints = false
            button.addSubview(pill)
            let inset = PopoverMetrics.pillInset
            NSLayoutConstraint.activate([
                pill.topAnchor.constraint(equalTo: button.topAnchor, constant: inset),
                pill.bottomAnchor.constraint(equalTo: button.bottomAnchor, constant: -inset),
                pill.leadingAnchor.constraint(equalTo: button.leadingAnchor),
                pill.trailingAnchor.constraint(equalTo: button.trailingAnchor)
            ])
        }

        let stack = UIStackView()
        stack.axis = .horizontal
        stack.alignment = .center
        stack.spacing = 12
        stack.translatesAutoresizingMaskIntoConstraints = false
        stack.isUserInteractionEnabled = false
        button.addSubview(stack)

        let path = item.icon_path.toString()
        let text = item.text.toString()
        if !path.isEmpty {
            let icon = UIImageView()
            icon.translatesAutoresizingMaskIntoConstraints = false
            let template = TabBarHelper.isTemplateIcon(path)
            icon.contentMode = template ? .scaleAspectFit : .scaleAspectFill
            icon.clipsToBounds = !template
            icon.layer.cornerRadius = template ? 0 : 6
            NSLayoutConstraint.activate([
                icon.widthAnchor.constraint(equalToConstant: Metrics.iconSize),
                icon.heightAnchor.constraint(equalToConstant: Metrics.iconSize)
            ])
            stack.addArrangedSubview(icon)
            // A failed icon hides itself; the row keeps its label.
            if template { glyph = icon }
            applyUIKitTabIcon(to: icon, path: path, tint: ink, appId: appId)
        }
        let label = UILabel()
        label.text = text.isEmpty ? tabItemMonogram(item) : text
        label.font = UIFontMetrics(forTextStyle: .body).scaledFont(for: UIFont.systemFont(ofSize: 15, weight: selected ? .semibold : .medium), maximumPointSize: 24)
        paintRows.append { normal, accent, pill in
            let ink = selected ? accent : normal
            label.textColor = ink
            glyph?.tintColor = ink
            marker?.backgroundColor = pill
        }
        label.lineBreakMode = .byTruncatingTail
        stack.addArrangedSubview(label)

        if let rustItem = getTabBarItem(appId, Int32(index)) {
            let badge = rustItem.badge.toString()
            if !badge.isEmpty {
                stack.addArrangedSubview(badgeLabel(badge))
            } else if rustItem.has_red_dot {
                stack.addArrangedSubview(redDot())
            }
        }

        NSLayoutConstraint.activate([
            stack.centerYAnchor.constraint(equalTo: button.centerYAnchor),
            stack.leadingAnchor.constraint(equalTo: button.leadingAnchor, constant: 16),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: button.trailingAnchor, constant: -16)
        ])
        return button
    }

    private func buildScrim() {
        scrim.translatesAutoresizingMaskIntoConstraints = false
        scrim.backgroundColor = UIColor.clear
        scrim.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(dismiss)))
        addSubview(scrim)
        NSLayoutConstraint.activate([
            scrim.topAnchor.constraint(equalTo: topAnchor),
            scrim.leadingAnchor.constraint(equalTo: leadingAnchor),
            scrim.trailingAnchor.constraint(equalTo: trailingAnchor),
            scrim.bottomAnchor.constraint(equalTo: bottomAnchor)
        ])
    }

    private func buildPanel(items: [TabBarItem], config: TabBar, selectedIndex: Int, appId: String) {
        panel.translatesAutoresizingMaskIntoConstraints = false
        panel.layer.cornerRadius = Metrics.cornerRadius
        panel.layer.shadowColor = UIColor.black.cgColor
        panel.layer.shadowOpacity = 0.16
        panel.layer.shadowRadius = 12
        panel.layer.shadowOffset = CGSize(width: 0, height: 4)
        // The panel is the modal surface; taps must not fall through to the scrim.
        panel.isUserInteractionEnabled = true
        addSubview(panel)

        let rows = UIStackView()
        rows.axis = .vertical
        rows.spacing = 0
        rows.translatesAutoresizingMaskIntoConstraints = false
        panel.addSubview(rows)

        for chunk in indices.chunked(into: Metrics.columns) {
            rows.addArrangedSubview(
                buildRow(
                    chunk,
                    items: items,
                    config: config,
                    selectedIndex: selectedIndex,
                    appId: appId
                )
            )
        }

        NSLayoutConstraint.activate([
            rows.topAnchor.constraint(equalTo: panel.topAnchor, constant: Metrics.panelPadding),
            rows.leadingAnchor.constraint(equalTo: panel.leadingAnchor, constant: Metrics.panelPadding),
            rows.trailingAnchor.constraint(equalTo: panel.trailingAnchor, constant: -Metrics.panelPadding),
            rows.bottomAnchor.constraint(equalTo: panel.bottomAnchor, constant: -Metrics.panelPadding)
        ])
    }

    /// A short final row keeps the column count of a full one, so cells stay
    /// aligned in a grid instead of spreading across the panel.
    private func buildRow(
        _ rowIndices: [Int],
        items: [TabBarItem],
        config: TabBar,
        selectedIndex: Int,
        appId: String
    ) -> UIStackView {
        let row = UIStackView()
        row.axis = .horizontal
        row.distribution = .fillEqually
        row.alignment = .fill

        for index in rowIndices {
            guard index < items.count else { continue }
            row.addArrangedSubview(
                buildCell(
                    index: index,
                    item: items[index],
                    config: config,
                    selected: items[index].cachedIndex == selectedIndex,
                    appId: appId
                )
            )
        }
        for _ in rowIndices.count..<Metrics.columns {
            row.addArrangedSubview(UIView())
        }
        return row
    }

    private func buildCell(
        index: Int,
        item: TabBarItem,
        config: TabBar,
        selected: Bool,
        appId: String
    ) -> UIView {
        let button = UIButton(type: .custom)
        button.tag = item.cachedIndex
        button.isSelected = selected
        button.accessibilityLabel = item.spokenName
        button.accessibilityValue = tabItemBadge(appId: appId, position: index)
        button.addTarget(self, action: #selector(cellTapped(_:)), for: .touchUpInside)
        button.heightAnchor.constraint(equalToConstant: Metrics.cellHeight).isActive = true

        let stack = UIStackView()
        stack.axis = .vertical
        stack.alignment = .center
        stack.spacing = 4
        stack.translatesAutoresizingMaskIntoConstraints = false
        stack.isUserInteractionEnabled = false
        button.addSubview(stack)

        let iconContainer = UIView()
        iconContainer.translatesAutoresizingMaskIntoConstraints = false
        let icon = UIImageView()
        icon.contentMode = .scaleAspectFit
        icon.translatesAutoresizingMaskIntoConstraints = false
        // Mirrors the strip: the icon is a template the panel tints, and the
        // indicator marks whatever is selected.
        let path = item.icon_path.toString()
        let template = TabBarHelper.isTemplateIcon(path)
        icon.contentMode = template ? .scaleAspectFit : .scaleAspectFill
        icon.clipsToBounds = !template
        icon.layer.cornerRadius = template ? 0 : 6
        // Without its icon the cell shows its label alone, and no indicator stays behind.
        let indicator = UIView()
        applyUIKitTabIcon(
            to: icon,
            path: path,
            tint: selected
                ? PlatformColor(argb: config.selected_color)
                : PlatformColor(argb: config.color),
            appId: appId,
            onFailure: { [weak iconContainer, weak indicator] in
                iconContainer?.isHidden = true
                indicator?.isHidden = true
            }
        )
        iconContainer.addSubview(icon)
        stack.addArrangedSubview(iconContainer)

        if let rustItem = getTabBarItem(appId, Int32(index)) {
            let badge = rustItem.badge.toString()
            if !badge.isEmpty {
                addMarker(badgeLabel(badge), to: iconContainer, inset: -6)
            } else if rustItem.has_red_dot {
                addMarker(redDot(), to: iconContainer, inset: -4)
            }
        }

        let label = UILabel()
        label.text = item.text.toString()
        label.font = UIFont.systemFont(ofSize: 10, weight: .medium)
        paintRows.append { normal, accent, pill in
            let ink = selected ? accent : normal
            label.textColor = ink
            if template { icon.tintColor = ink }
            if selected { indicator.backgroundColor = pill }
        }
        label.textAlignment = .center
        label.lineBreakMode = .byTruncatingTail
        stack.addArrangedSubview(label)

        if selected {
            indicator.layer.cornerRadius = 16
            indicator.translatesAutoresizingMaskIntoConstraints = false
            button.insertSubview(indicator, at: 0)
            NSLayoutConstraint.activate([
                indicator.centerXAnchor.constraint(equalTo: iconContainer.centerXAnchor),
                indicator.centerYAnchor.constraint(equalTo: iconContainer.centerYAnchor),
                indicator.widthAnchor.constraint(equalToConstant: 32),
                indicator.heightAnchor.constraint(equalToConstant: 32)
            ])
        }

        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: button.centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: button.centerYAnchor),
            stack.leadingAnchor.constraint(greaterThanOrEqualTo: button.leadingAnchor, constant: 4),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: button.trailingAnchor, constant: -4),
            iconContainer.widthAnchor.constraint(equalToConstant: 32),
            iconContainer.heightAnchor.constraint(equalToConstant: 32),
            icon.centerXAnchor.constraint(equalTo: iconContainer.centerXAnchor),
            icon.centerYAnchor.constraint(equalTo: iconContainer.centerYAnchor),
            icon.widthAnchor.constraint(equalToConstant: Metrics.iconSize),
            icon.heightAnchor.constraint(equalToConstant: Metrics.iconSize)
        ])
        return button
    }

    @objc private func cellTapped(_ sender: UIButton) {
        let index = sender.tag
        onPick(index)
        finishDismiss()
    }

    private func addMarker(_ marker: UIView, to container: UIView, inset: CGFloat) {
        container.addSubview(marker)
        NSLayoutConstraint.activate([
            marker.topAnchor.constraint(equalTo: container.topAnchor, constant: inset),
            marker.trailingAnchor.constraint(equalTo: container.trailingAnchor, constant: 4)
        ])
    }

    private func badgeLabel(_ text: String) -> UIView {
        let container = UIView()
        container.backgroundColor = UIColor(red: 0xFA / 255.0, green: 0x51 / 255.0, blue: 0x51 / 255.0, alpha: 1.0)
        container.layer.cornerRadius = 8
        container.translatesAutoresizingMaskIntoConstraints = false

        let label = UILabel()
        label.text = text
        label.font = UIFont.systemFont(ofSize: 10, weight: .medium)
        label.textColor = .white
        label.textAlignment = .center
        label.translatesAutoresizingMaskIntoConstraints = false
        container.addSubview(label)

        NSLayoutConstraint.activate([
            label.topAnchor.constraint(equalTo: container.topAnchor, constant: 1),
            label.bottomAnchor.constraint(equalTo: container.bottomAnchor, constant: -1),
            label.leadingAnchor.constraint(equalTo: container.leadingAnchor, constant: 5),
            label.trailingAnchor.constraint(equalTo: container.trailingAnchor, constant: -5),
            container.heightAnchor.constraint(equalToConstant: 16)
        ])
        return container
    }

    private func redDot() -> UIView {
        let dot = UIView()
        dot.backgroundColor = UIColor(red: 0xFA / 255.0, green: 0x51 / 255.0, blue: 0x51 / 255.0, alpha: 1.0)
        dot.layer.cornerRadius = 4
        dot.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            dot.widthAnchor.constraint(equalToConstant: 8),
            dot.heightAnchor.constraint(equalToConstant: 8)
        ])
        return dot
    }
}

#elseif os(macOS)
import AppKit

/// AppKit counterpart of the iOS overflow panel. The runner's WKWebView is
/// layer-backed and paints over any sibling of the strip, so this overlay is
/// installed on the window and then pinned back to the simulated screen.
@MainActor
final class LxAppTabBarOverflowPanel: NSView {
    private enum Metrics {
        static let columns = 5
        static let cornerRadius: CGFloat = 16
        static let panelPadding: CGFloat = 8
        static let horizontalInset: CGFloat = 12
        static let bottomGap: CGFloat = 8
        static let cellHeight: CGFloat = 64
        static let iconSize: CGFloat = 24
        static let iconContainer: CGFloat = 32
        static let enterDuration: TimeInterval = 0.16
        static let labelSize: CGFloat = 10
    }

    private let plate = OverflowHitView()
    private let scrim = OverflowScrimView()
    private let indices: [Int]
    private var config: TabBar
    private var paintRows: [(TabBar) -> Void] = []
    private var inkRows: [(PhoneTabInk) -> Void] = []
    private weak var currentRow: NSView?
    private let appId: String
    private let displayScale: CGFloat
    /// A simulated phone's capsule opens the phone's list over its "more" instead of the grid.
    private var popover: (capsule: PhoneTabCapsule, ink: PhoneTabInk)?
    private let onPick: (Int) -> Void
    private let onDismiss: () -> Void
    private var didDismiss = false

    init(
        items: [TabBarItem],
        indices: [Int],
        config: TabBar,
        selectedIndex: Int,
        appId: String,
        displayScale: CGFloat = 1,
        popover: (capsule: PhoneTabCapsule, ink: PhoneTabInk)? = nil,
        onPick: @escaping (Int) -> Void,
        onDismiss: @escaping () -> Void
    ) {
        self.indices = indices
        self.config = config
        self.appId = appId
        self.displayScale = min(1, max(0.4, displayScale))
        self.popover = popover
        self.onPick = onPick
        self.onDismiss = onDismiss
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        wantsLayer = true
        buildScrim()
        buildPlate(items: items, selectedIndex: selectedIndex)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    private func scaled(_ value: CGFloat) -> CGFloat {
        value * displayScale
    }

    /// Empty regions of the window overlay must not swallow runner chrome.
    override func hitTest(_ point: NSPoint) -> NSView? {
        guard frame.contains(point) else { return nil }
        let hit = super.hitTest(point)
        return hit === self ? nil : hit
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        paintPlate()
    }

    var capsule: PhoneTabCapsule? { popover?.capsule }

    /// - Parameters:
    ///   - host: the window content view, so the overlay paints above WKWebView.
    ///   - anchor: the tab strip; the card sits just above it.
    ///   - screen: the simulated phone, which the scrim and card must stay inside.
    func present(in host: NSView, above anchor: NSView, clippedTo screen: NSView) {
        host.addSubview(self, positioned: .above, relativeTo: nil)
        // Reveal from behind the strip, not from outside the device frame.
        // The window-level overlay bypasses the simulated screen's own mask.
        layer?.masksToBounds = true
        paintPlate()
        let gap = popover == nil ? Metrics.bottomGap : PopoverMetrics.gap
        let bottom = plate.bottomAnchor.constraint(
            equalTo: anchor.topAnchor,
            constant: -scaled(gap)
        )
        NSLayoutConstraint.activate(plateEdges(over: anchor) + [
            topAnchor.constraint(equalTo: screen.topAnchor),
            leadingAnchor.constraint(equalTo: screen.leadingAnchor),
            trailingAnchor.constraint(equalTo: screen.trailingAnchor),
            bottomAnchor.constraint(equalTo: anchor.topAnchor),
            scrim.topAnchor.constraint(equalTo: topAnchor),
            scrim.leadingAnchor.constraint(equalTo: leadingAnchor),
            scrim.trailingAnchor.constraint(equalTo: trailingAnchor),
            scrim.bottomAnchor.constraint(equalTo: bottomAnchor),
            bottom
        ])

        layoutSubtreeIfNeeded()
        if popover != nil {
            let height = PopoverMetrics.height(rows: indices.count, room: bounds.height / displayScale)
            plate.heightAnchor.constraint(equalToConstant: scaled(height)).isActive = true
            layoutSubtreeIfNeeded()
            if let currentRow {
                currentRow.scrollToVisible(
                    currentRow.bounds.insetBy(dx: 0, dy: -scaled(PopoverMetrics.padding)))
            }
        }
        bottom.constant = plate.frame.height
        layoutSubtreeIfNeeded()
        NSAnimationContext.runAnimationGroup { context in
            context.duration = Metrics.enterDuration
            context.allowsImplicitAnimation = true
            bottom.animator().constant = -scaled(gap)
            layoutSubtreeIfNeeded()
        }
    }

    private func plateEdges(over anchor: NSView) -> [NSLayoutConstraint] {
        guard let capsule = popover?.capsule else {
            return [
                plate.leadingAnchor.constraint(
                    equalTo: anchor.leadingAnchor,
                    constant: scaled(Metrics.horizontalInset)
                ),
                plate.trailingAnchor.constraint(
                    equalTo: anchor.trailingAnchor,
                    constant: -scaled(Metrics.horizontalInset)
                )
            ]
        }
        // Over "more", within the capsule's width.
        let width = Self.width(over: capsule)
        let room = (capsule.size.width - width) / 2
        let offset = capsule.frame(ofSlot: capsule.fold).midX - capsule.size.width / 2
        return [
            plate.widthAnchor.constraint(equalToConstant: scaled(width)),
            plate.centerXAnchor.constraint(
                equalTo: anchor.centerXAnchor, constant: scaled(min(room, max(-room, offset))))
        ]
    }

    private static func width(over capsule: PhoneTabCapsule) -> CGFloat {
        min(capsule.size.width, PopoverMetrics.maxWidth)
    }

    func dismissPanel() {
        finishDismiss()
    }

    func restyle(ink: PhoneTabInk) {
        popover?.ink = ink
        paintPlate()
        effectiveAppearance.performAsCurrentDrawingAppearance {
            inkRows.forEach { $0(ink) }
        }
    }

    func restyle(config: TabBar) {
        self.config = config
        paintPlate()
        paintRows.forEach { $0(config) }
    }

    func paintPlate() {
        let color: NSColor = popover?.ink.surface ?? (TabBarHelper.isTransparent(config.background_color)
            ? WebViewManager.overflowPanelColor(appId: appId)
            : PlatformColor(argb: config.background_color))
        effectiveAppearance.performAsCurrentDrawingAppearance {
            plate.layer?.backgroundColor = color.cgColor
            plate.layer?.borderColor = popover?.ink.hairline.cgColor
        }
    }

    private func finishDismiss() {
        guard !didDismiss else { return }
        didDismiss = true
        removeFromSuperview()
        onDismiss()
    }

    private func buildScrim() {
        scrim.translatesAutoresizingMaskIntoConstraints = false
        scrim.wantsLayer = true
        scrim.layer?.backgroundColor = NSColor.clear.cgColor
        scrim.onClick = { [weak self] in self?.finishDismiss() }
        addSubview(scrim)
    }

    private func buildPlate(items: [TabBarItem], selectedIndex: Int) {
        plate.translatesAutoresizingMaskIntoConstraints = false
        plate.wantsLayer = true
        plate.layer?.cornerRadius = scaled(popover == nil ? Metrics.cornerRadius : PopoverMetrics.cornerRadius)
        plate.layer?.borderWidth = popover == nil ? 0 : 0.5
        plate.layer?.masksToBounds = false
        plate.layer?.shadowColor = NSColor.black.cgColor
        plate.layer?.shadowOpacity = 0.16
        plate.layer?.shadowRadius = scaled(12)
        plate.layer?.shadowOffset = CGSize(width: 0, height: scaled(-4))
        paintPlate()
        addSubview(plate)

        let rows = NSView()
        rows.translatesAutoresizingMaskIntoConstraints = false
        let board: NSView = popover.map { buildBoard(over: $0.capsule) } ?? plate
        board.addSubview(rows)
        let padding = popover == nil ? Metrics.panelPadding : PopoverMetrics.padding

        // NSStackView's gravity areas can shrink these rows to their fitting
        // width. Pin every row to the plate so short rows keep all five slots.
        var previousRow: NSView?
        for chunk in indices.chunked(into: popover == nil ? Metrics.columns : 1) {
            let row = popover.map { popover in
                buildPopoverRow(
                    index: chunk[0], item: items[chunk[0]],
                    selected: items[chunk[0]].cachedIndex == selectedIndex, popover: popover)
            } ?? buildRow(chunk, items: items, selectedIndex: selectedIndex)
            rows.addSubview(row)
            NSLayoutConstraint.activate([
                row.leadingAnchor.constraint(equalTo: rows.leadingAnchor),
                row.trailingAnchor.constraint(equalTo: rows.trailingAnchor),
                row.topAnchor.constraint(equalTo: previousRow?.bottomAnchor ?? rows.topAnchor)
            ])
            previousRow = row
        }
        previousRow?.bottomAnchor.constraint(equalTo: rows.bottomAnchor).isActive = true
        if let popover { inkRows.forEach { $0(popover.ink) } }

        NSLayoutConstraint.activate([
            rows.topAnchor.constraint(equalTo: board.topAnchor, constant: scaled(padding)),
            rows.leadingAnchor.constraint(
                equalTo: board.leadingAnchor,
                constant: scaled(padding)
            ),
            rows.trailingAnchor.constraint(
                equalTo: board.trailingAnchor,
                constant: -scaled(padding)
            ),
            rows.bottomAnchor.constraint(
                equalTo: board.bottomAnchor,
                constant: -scaled(padding)
            )
        ])
    }

    /// What the phone's list lies on: it scrolls in the plate, clipped to its corners.
    private func buildBoard(over capsule: PhoneTabCapsule) -> NSView {
        let scroll = NSScrollView()
        scroll.translatesAutoresizingMaskIntoConstraints = false
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        scroll.wantsLayer = true
        scroll.layer?.cornerRadius = scaled(PopoverMetrics.cornerRadius)
        scroll.layer?.masksToBounds = true
        let board = OverflowBoardView(frame: NSRect(
            x: 0, y: 0, width: scaled(Self.width(over: capsule)),
            height: scaled(PopoverMetrics.contentHeight(rows: indices.count))))
        scroll.documentView = board
        plate.addSubview(scroll)
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: plate.topAnchor),
            scroll.bottomAnchor.constraint(equalTo: plate.bottomAnchor),
            scroll.leadingAnchor.constraint(equalTo: plate.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: plate.trailingAnchor)
        ])
        return board
    }

    private func buildPopoverRow(
        index: Int, item: TabBarItem, selected: Bool, popover: (capsule: PhoneTabCapsule, ink: PhoneTabInk)
    ) -> NSView {
        let row = OverflowCellView()
        row.translatesAutoresizingMaskIntoConstraints = false
        row.setAccessibilityElement(true)
        row.setAccessibilityRole(.button)
        row.setAccessibilityLabel(
            [item.spokenName, tabItemBadge(appId: appId, position: index)].compactMap { $0 }.joined(separator: ", "))
        row.setAccessibilitySelected(selected)
        row.onPick = { [weak self] in
            guard let self else { return }
            self.onPick(item.cachedIndex)
            self.finishDismiss()
        }
        if selected {
            currentRow = row
            let pill = NSView()
            pill.translatesAutoresizingMaskIntoConstraints = false
            pill.wantsLayer = true
            inkRows.append { pill.layer?.backgroundColor = $0.pill.cgColor }
            pill.layer?.cornerRadius = scaled(PopoverMetrics.rowHeight / 2 - PopoverMetrics.pillInset)
            row.addSubview(pill)
            NSLayoutConstraint.activate([
                pill.topAnchor.constraint(equalTo: row.topAnchor, constant: scaled(PopoverMetrics.pillInset)),
                pill.bottomAnchor.constraint(equalTo: row.bottomAnchor, constant: -scaled(PopoverMetrics.pillInset)),
                pill.leadingAnchor.constraint(equalTo: row.leadingAnchor),
                pill.trailingAnchor.constraint(equalTo: row.trailingAnchor)
            ])
        }

        var parts: [NSView] = []
        let path = item.cachedIconPath
        if !path.isEmpty, let image = findIcon(path: path) {
            let icon = NSImageView()
            icon.translatesAutoresizingMaskIntoConstraints = false
            icon.imageScaling = .scaleProportionallyUpOrDown
            icon.image = image
            if TabBarHelper.isTemplateIcon(path) {
                inkRows.append { icon.contentTintColor = selected ? $0.selected : $0.normal }
            }
            NSLayoutConstraint.activate([
                icon.widthAnchor.constraint(equalToConstant: scaled(PopoverMetrics.iconSize)),
                icon.heightAnchor.constraint(equalToConstant: scaled(PopoverMetrics.iconSize))
            ])
            parts.append(icon)
        }
        let label = NSTextField(labelWithString: item.cachedText.isEmpty ? tabItemMonogram(item) : item.cachedText)
        label.font = NSFont.systemFont(ofSize: scaled(15), weight: selected ? .semibold : .medium)
        inkRows.append { label.textColor = selected ? $0.selected : $0.normal }
        label.lineBreakMode = .byTruncatingTail
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        parts.append(label)
        if let badge = tabItemBadge(appId: appId, position: index) {
            parts.append(badgeLabel(badge))
        } else if getTabBarItem(appId, Int32(index))?.has_red_dot == true {
            parts.append(redDot())
        }

        // Mirrored by hand: the display language decides, not the Mac's.
        let mirrored = popover.capsule.rightToLeft
        let stack = NSStackView(views: mirrored ? parts.reversed() : parts)
        stack.userInterfaceLayoutDirection = .leftToRight
        stack.orientation = .horizontal
        stack.alignment = .centerY
        stack.spacing = scaled(PopoverMetrics.iconLabelSpacing)
        stack.translatesAutoresizingMaskIntoConstraints = false
        row.addSubview(stack)
        let inset = scaled(PopoverMetrics.rowInset)
        NSLayoutConstraint.activate([
            row.heightAnchor.constraint(equalToConstant: scaled(PopoverMetrics.rowHeight)),
            stack.centerYAnchor.constraint(equalTo: row.centerYAnchor),
            mirrored
                ? stack.rightAnchor.constraint(equalTo: row.rightAnchor, constant: -inset)
                : stack.leftAnchor.constraint(equalTo: row.leftAnchor, constant: inset),
            mirrored
                ? stack.leftAnchor.constraint(greaterThanOrEqualTo: row.leftAnchor, constant: inset)
                : stack.rightAnchor.constraint(lessThanOrEqualTo: row.rightAnchor, constant: -inset)
        ])
        return row
    }

    private func buildRow(
        _ rowIndices: [Int],
        items: [TabBarItem],
        selectedIndex: Int
    ) -> NSView {
        let row = NSView()
        row.translatesAutoresizingMaskIntoConstraints = false
        row.heightAnchor.constraint(equalToConstant: scaled(Metrics.cellHeight)).isActive = true

        var slots: [NSView] = []
        for index in rowIndices {
            guard index < items.count else { continue }
            slots.append(
                buildCell(
                    index: index,
                    item: items[index],
                    selected: items[index].cachedIndex == selectedIndex
                )
            )
        }
        for _ in slots.count..<Metrics.columns {
            let spacer = NSView()
            spacer.translatesAutoresizingMaskIntoConstraints = false
            slots.append(spacer)
        }

        var previous: NSView?
        for slot in slots {
            row.addSubview(slot)
            NSLayoutConstraint.activate([
                slot.topAnchor.constraint(equalTo: row.topAnchor),
                slot.bottomAnchor.constraint(equalTo: row.bottomAnchor),
                slot.widthAnchor.constraint(
                    equalTo: row.widthAnchor,
                    multiplier: 1 / CGFloat(Metrics.columns)
                ),
                slot.leadingAnchor.constraint(equalTo: previous?.trailingAnchor ?? row.leadingAnchor)
            ])
            previous = slot
        }
        previous?.trailingAnchor.constraint(equalTo: row.trailingAnchor).isActive = true
        return row
    }

    private func buildCell(index: Int, item: TabBarItem, selected: Bool) -> NSView {
        let cell = OverflowCellView()
        cell.translatesAutoresizingMaskIntoConstraints = false
        cell.toolTip = item.text.toString()
        cell.setAccessibilityElement(true)
        cell.setAccessibilityRole(.button)
        cell.setAccessibilityLabel(
            [item.spokenName, tabItemBadge(appId: appId, position: index)].compactMap { $0 }.joined(separator: ", "))
        cell.setAccessibilitySelected(selected)
        cell.heightAnchor.constraint(equalToConstant: scaled(Metrics.cellHeight)).isActive = true
        cell.onPick = { [weak self] in
            guard let self else { return }
            self.onPick(item.cachedIndex)
            self.finishDismiss()
        }

        let tint = selected
            ? PlatformColor(argb: config.selected_color)
            : PlatformColor(argb: config.color)

        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .centerX
        stack.spacing = scaled(4)
        stack.translatesAutoresizingMaskIntoConstraints = false
        cell.addSubview(stack)

        let iconContainer = NSView()
        iconContainer.translatesAutoresizingMaskIntoConstraints = false
        iconContainer.wantsLayer = true

        var marker: NSView?
        if selected {
            let indicator = NSView()
            marker = indicator
            indicator.translatesAutoresizingMaskIntoConstraints = false
            indicator.wantsLayer = true
            indicator.layer?.backgroundColor = tint
                .withAlphaComponent(TabBarMetrics.activeIndicatorOpacity).cgColor
            indicator.layer?.cornerRadius = scaled(16)
            iconContainer.addSubview(indicator)
            NSLayoutConstraint.activate([
                indicator.centerXAnchor.constraint(equalTo: iconContainer.centerXAnchor),
                indicator.centerYAnchor.constraint(equalTo: iconContainer.centerYAnchor),
                indicator.widthAnchor.constraint(equalToConstant: scaled(32)),
                indicator.heightAnchor.constraint(equalToConstant: scaled(32))
            ])
        }

        let icon = NSImageView()
        icon.translatesAutoresizingMaskIntoConstraints = false
        icon.imageScaling = .scaleProportionallyUpOrDown
        let path = item.icon_path.toString()
        let template = TabBarHelper.isTemplateIcon(path)
        icon.image = loadIcon(path: path)
        icon.contentTintColor = template ? tint : nil
        if !template {
            icon.wantsLayer = true
            icon.layer?.cornerRadius = scaled(6)
            icon.layer?.masksToBounds = true
        }
        iconContainer.addSubview(icon)
        stack.addArrangedSubview(iconContainer)

        if let rustItem = getTabBarItem(appId, Int32(index)) {
            let badge = rustItem.badge.toString()
            if !badge.isEmpty {
                addMarker(badgeLabel(badge), to: iconContainer, inset: scaled(-6))
            } else if rustItem.has_red_dot {
                addMarker(redDot(), to: iconContainer, inset: scaled(-4))
            }
        }

        let label = NSTextField(labelWithString: item.text.toString())
        label.font = NSFont.systemFont(ofSize: scaled(Metrics.labelSize), weight: .medium)
        label.textColor = tint
        paintRows.append { bar in
            let color = PlatformColor(argb: selected ? bar.selected_color : bar.color)
            label.textColor = color
            if template { icon.contentTintColor = color }
            marker?.layer?.backgroundColor = color.withAlphaComponent(TabBarMetrics.activeIndicatorOpacity).cgColor
        }
        label.alignment = .center
        label.lineBreakMode = .byTruncatingTail
        label.maximumNumberOfLines = 1
        label.usesSingleLineMode = true
        label.cell?.lineBreakMode = .byTruncatingTail
        label.cell?.truncatesLastVisibleLine = true
        label.setContentCompressionResistancePriority(.fittingSizeCompression, for: .horizontal)
        label.setContentHuggingPriority(.defaultLow, for: .horizontal)
        stack.addArrangedSubview(label)

        NSLayoutConstraint.activate([
            stack.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
            stack.leadingAnchor.constraint(equalTo: cell.leadingAnchor, constant: scaled(2)),
            stack.trailingAnchor.constraint(equalTo: cell.trailingAnchor, constant: scaled(-2)),
            label.widthAnchor.constraint(equalTo: stack.widthAnchor),
            iconContainer.widthAnchor.constraint(equalToConstant: scaled(Metrics.iconContainer)),
            iconContainer.heightAnchor.constraint(equalToConstant: scaled(Metrics.iconContainer)),
            icon.centerXAnchor.constraint(equalTo: iconContainer.centerXAnchor),
            icon.centerYAnchor.constraint(equalTo: iconContainer.centerYAnchor),
            icon.widthAnchor.constraint(equalToConstant: scaled(Metrics.iconSize)),
            icon.heightAnchor.constraint(equalToConstant: scaled(Metrics.iconSize))
        ])
        return cell
    }

    private func loadIcon(path: String) -> NSImage? {
        if let image = findIcon(path: path) { return image }
        guard !path.hasPrefix("SF:") else { return nil }
        let size = scaled(Metrics.iconSize)
        let fallback = NSImage(systemSymbolName: "circle.fill", accessibilityDescription: nil)
        fallback?.isTemplate = true
        fallback?.size = NSSize(width: size, height: size)
        return fallback
    }

    private func findIcon(path: String) -> NSImage? {
        let size = scaled(Metrics.iconSize)
        if path.hasPrefix("SF:") {
            let image = NSImage(
                systemSymbolName: String(path.dropFirst(3)),
                accessibilityDescription: nil
            )
            image?.isTemplate = true
            image?.size = NSSize(width: size, height: size)
            return image
        }
        if let image = TabBarHelper.tabIconImage(contentsOfFile: path) {
            return TabBarHelper.appKitIcon(image, path: path, size: size)
        }
        if let image = NSImage(named: path) {
            return TabBarHelper.appKitIcon(image, path: path, size: size)
        }
        let fullPath = "\(Bundle.main.resourcePath ?? "")/\(appId)/\(path)"
        if let image = TabBarHelper.tabIconImage(contentsOfFile: fullPath) {
            return TabBarHelper.appKitIcon(image, path: fullPath, size: size)
        }
        return nil
    }

    private func addMarker(_ marker: NSView, to container: NSView, inset: CGFloat) {
        container.addSubview(marker)
        NSLayoutConstraint.activate([
            marker.topAnchor.constraint(equalTo: container.topAnchor, constant: inset),
            marker.trailingAnchor.constraint(equalTo: container.trailingAnchor, constant: scaled(4))
        ])
    }

    private func badgeLabel(_ text: String) -> NSView {
        let container = NSView()
        container.translatesAutoresizingMaskIntoConstraints = false
        container.wantsLayer = true
        container.layer?.backgroundColor = NSColor(
            red: 0xFA / 255.0,
            green: 0x51 / 255.0,
            blue: 0x51 / 255.0,
            alpha: 1.0
        ).cgColor
        container.layer?.cornerRadius = scaled(8)

        let label = NSTextField(labelWithString: text)
        label.font = NSFont.systemFont(ofSize: scaled(10), weight: .medium)
        label.textColor = .white
        label.alignment = .center
        label.translatesAutoresizingMaskIntoConstraints = false
        container.addSubview(label)

        NSLayoutConstraint.activate([
            label.topAnchor.constraint(equalTo: container.topAnchor, constant: scaled(1)),
            label.bottomAnchor.constraint(equalTo: container.bottomAnchor, constant: scaled(-1)),
            label.leadingAnchor.constraint(equalTo: container.leadingAnchor, constant: scaled(5)),
            label.trailingAnchor.constraint(equalTo: container.trailingAnchor, constant: scaled(-5)),
            container.heightAnchor.constraint(equalToConstant: scaled(16))
        ])
        return container
    }

    private func redDot() -> NSView {
        let dot = NSView()
        dot.translatesAutoresizingMaskIntoConstraints = false
        dot.wantsLayer = true
        dot.layer?.backgroundColor = NSColor(
            red: 0xFA / 255.0,
            green: 0x51 / 255.0,
            blue: 0x51 / 255.0,
            alpha: 1.0
        ).cgColor
        dot.layer?.cornerRadius = scaled(4)
        NSLayoutConstraint.activate([
            dot.widthAnchor.constraint(equalToConstant: scaled(8)),
            dot.heightAnchor.constraint(equalToConstant: scaled(8))
        ])
        return dot
    }
}

/// Consumes clicks without becoming first responder, matching a UIButton.
private class OverflowHitView: NSView {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseDown(with event: NSEvent) {}
}

/// Top down, so the list opens at its first row.
private final class OverflowBoardView: OverflowHitView {
    override var isFlipped: Bool { true }
}

private final class OverflowScrimView: OverflowHitView {
    var onClick: (() -> Void)?

    override func mouseDown(with event: NSEvent) {
        onClick?()
    }
}

private final class OverflowCellView: OverflowHitView {
    var onPick: (() -> Void)?

    override func mouseDown(with event: NSEvent) {
        alphaValue = 0.55
    }

    override func mouseUp(with event: NSEvent) {
        alphaValue = 1
        let point = convert(event.locationInWindow, from: nil)
        if bounds.contains(point) {
            onPick?()
        }
    }

    override func accessibilityPerformPress() -> Bool {
        onPick?()
        return onPick != nil
    }
}
#endif

private extension Array {
    func chunked(into size: Int) -> [[Element]] {
        guard size > 0 else { return [self] }
        return stride(from: 0, to: count, by: size).map { start in
            Array(self[start..<Swift.min(start + size, count)])
        }
    }
}
