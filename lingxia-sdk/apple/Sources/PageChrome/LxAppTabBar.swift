import SwiftUI
import Foundation
import CLingXiaRustAPI
import os.log

#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
#endif

extension Notification.Name {
    static let tabBarStateChanged = Notification.Name("TabBarDataChanged")
    static let navBarStateChanged = Notification.Name("NavBarDataChanged")
    #if os(macOS)
    static let sidebarNeedsRefresh = Notification.Name("SidebarNeedsRefresh")
    #endif
}

/// Extensions for TabBar
extension TabBar {
    /// On a phone this bar floats over the page as a capsule.
    var floatsOnPhone: Bool { position == 0 && presentation == 1 }

    var positionEnum: TabBarPosition {
        switch position {
        case 1: return .left
        case 2: return .right
        default: return .bottom
        }
    }

    func getItems(appId: String) -> [TabBarItem] {
        var items: [TabBarItem] = []
        for i in 0..<items_count {
            if let item = getTabBarItem(appId, i) {
                items.append(item)
            }
        }
        return items
    }
}

/// A palette change leaves the strip's cells and its open overflow in place.
private struct TabContents: Equatable {
    private struct Item: Equatable {
        let index: Int
        let path, text, icon, badge: String
        let dot: Bool
    }

    private let items: [Item]
    private let position, presentation, dimension, overflow, selection: Int32
    private let visible, transparent: Bool

    init(_ bar: TabBar, _ tabs: [TabBarItem]) {
        position = bar.position
        presentation = bar.presentation
        dimension = bar.dimension
        overflow = bar.overflow_start_index
        selection = bar.selected_index
        visible = bar.is_visible
        transparent = TabBarHelper.isTransparent(bar.background_color)
        items = tabs.map {
            Item(index: $0.cachedIndex, path: $0.cachedPagePath, text: $0.cachedText,
                 icon: $0.cachedIconPath, badge: $0.badge.toString(), dot: $0.has_red_dot)
        }
    }
}

enum TabBarPosition {
    case bottom, left, right
}

// Shared TabBar Helper Functions
fileprivate struct TabBarHelpers {
    @ViewBuilder
    static func buildBadge(text: String) -> some View {
        Text(text)
            .font(.system(size: 10, weight: .medium))
            .foregroundColor(.white)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(Capsule().fill(lxBadgeRed))
            .zIndex(1)
    }

    @ViewBuilder
    static func buildRedDot() -> some View {
        Circle()
            .fill(lxBadgeRed)
            .frame(width: 8, height: 8)
            .zIndex(1)
    }
}

/// Extensions for TabBarItem
extension TabBarItem {
    /// Declaration index, widened once for the call sites that compare it.
    var cachedIndex: Int { Int(index) }
    var cachedPagePath: String { page_path.toString() }
    var cachedText: String { text.toString() }
    var cachedIconPath: String { icon_path.toString() }
    /// What assistive technology calls the tab.
    var spokenName: String { cachedText.isEmpty ? cachedPagePath : cachedText }
}

/// A first-letter stand-in for an item with neither icon nor label.
func tabItemMonogram(_ item: TabBarItem) -> String {
    let parts = item.cachedPagePath.split(separator: "/").map { String($0) }
        .map { ($0 as NSString).deletingPathExtension }
        .filter { !$0.isEmpty && $0 != "index" }
    return parts.last?.first.map { String($0).uppercased() } ?? String(item.cachedIndex + 1)
}

/// The badge a tab shows, or nil. A bare red dot has no wording of its own.
func tabItemBadge(appId: String, position: Int) -> String? {
    guard let badge = getTabBarItem(appId, Int32(position))?.badge.toString(), !badge.isEmpty else { return nil }
    return badge
}

/// "More" speaks for the folded tabs from `start` on: the selected one, then every badged one.
fileprivate func tabOverflowValue(appId: String, items: [TabBarItem], from start: Int, selected: Int) -> String? {
    guard start >= 0, start < items.count else { return nil }
    var current: [String] = []
    var badged: [String] = []
    for position in start..<items.count {
        let item = items[position]
        let badge = tabItemBadge(appId: appId, position: position)
        let spoken = [item.spokenName, badge].compactMap { $0 }.joined(separator: ", ")
        if item.cachedIndex == selected { current.append(spoken) } else if badge != nil { badged.append(spoken) }
    }
    let parts = current + badged
    return parts.isEmpty ? nil : parts.joined(separator: ", ")
}

/// Host-owned overflow label follows the product display language.
fileprivate func tabBarMoreLabel() -> String {
    L10n.string("lx_tabbar_more")
}

/// The selection pill's spring from one cell to the next, on the clock Core Animation runs it by.
struct TabPillSlide {
    static let damping: CGFloat = 0.86
    static let frequency: CGFloat = 28.7

    let from: CGRect
    let to: CGRect
    /// Lengths of the slide per second at its start, carried over from the slide it replaces.
    var velocity: CGFloat = 0

    func progress(at time: CFTimeInterval) -> CGFloat {
        guard time > 0 else { return 0 }
        let t = CGFloat(time), decay = Self.damping * Self.frequency
        let turn = Self.frequency * (1 - Self.damping * Self.damping).squareRoot()
        return 1 + exp(-decay * t) * ((velocity - decay) / turn * sin(turn * t) - cos(turn * t))
    }

    func frame(at time: CFTimeInterval) -> CGRect {
        let p = progress(at: time)
        func mix(_ a: CGFloat, _ b: CGFloat) -> CGFloat { a + (b - a) * p }
        return CGRect(x: mix(from.minX, to.minX), y: mix(from.minY, to.minY),
                      width: mix(from.width, to.width), height: mix(from.height, to.height))
    }

    /// Points per second across.
    func speed(at time: CFTimeInterval) -> CGFloat {
        let step = 0.001
        return (frame(at: time + step).midX - frame(at: max(0, time - step)).midX)
            / CGFloat(time + step - max(0, time - step))
    }
}

/// TabBar styling helpers
/// Circle drawn behind the icon of a selected item that ships only one icon,
/// standing in for the selected artwork it does not have.
enum TabBarMetrics {
    static let activeIndicatorSize: CGFloat = 36
    static let activeIndicatorOpacity: CGFloat = 0.2
    /// UIKit item: the slot (and selected circle) around a 24pt icon, and the
    /// gap to its label. Slot + gap + label stays near 42pt so it fits the
    /// 50pt iOS band with room above the icon.
    static let uikitIconSlot: CGFloat = 28
    static let uikitIconLabelSpacing: CGFloat = 2
    /// A bottom strip pins items below its top edge rather than centering
    /// them: the 24pt icon starts 11pt down (about half its height, as in
    /// WeChat), and the label may reach into the home-indicator inset.
    static let uikitStripItemTopInset: CGFloat = 9
    /// A phone's immersive bottom bar: a centred capsule of cells inside the full-width strip.
    static let capsuleHeight: CGFloat = 64
    static let capsulePadding: CGFloat = 4
    static let capsuleMinCell: CGFloat = 56
    static let capsuleMaxCell: CGFloat = 96
    static let capsuleSideMargin: CGFloat = 16
    static let capsuleIconSize: CGFloat = 24
    static let capsuleIconLabelSpacing: CGFloat = 3
    static let capsuleLabelSize: CGFloat = 10
    /// A cell without an icon shows its label alone, larger.
    static let capsuleLabelOnlySize: CGFloat = 13
    /// The lower part of the home-indicator inset that holds the indicator, with 8 pt clear above it.
    static let capsuleHomeOverlap: CGFloat = 13
    /// A regular-width window's top capsule: a navigation row tall, icon and label side by side,
    /// each cell as wide as the longest label needs.
    static let topBarHeight: CGFloat = 44
    static let topBarLabelSize: CGFloat = 13
    static let topBarIconLabelSpacing: CGFloat = 6
    static let topBarCellPadding: CGFloat = 14
    static let topBarMinCell: CGFloat = 72
    static let topBarMaxCell: CGFloat = 176

    /// `capsuleCells` for the top capsule, whose cells want `natural` points each.
    static func topBarCells(width: CGFloat, items: Int, overflowStart: Int, natural: CGFloat) -> (cell: CGFloat, fold: Int) {
        let room = width - 2 * capsuleSideMargin - 2 * capsulePadding
        let slots = overflowStart >= 0 && overflowStart < items ? overflowStart + 1 : items
        let cell = min(topBarMaxCell, max(topBarMinCell, natural.rounded(.up)))
        let fits = max(2, Int(room / cell))
        if slots > fits { return (cell, fits - 1) }
        return (cell, slots < items ? overflowStart : -1)
    }

    /// The selection shades the glass, as the system bar's does, and the accent marks the item.
    static func capsulePill(text: PlatformColor, dark: Bool) -> PlatformColor {
        dark ? PlatformColor.black.withAlphaComponent(0x3D / 255) : text.withAlphaComponent(0x1F / 255)
    }

    /// The capsule's gap to the screen's bottom edge.
    static func capsuleBottomGap(safeBottom: CGFloat) -> CGFloat {
        max(capsuleSideMargin, safeBottom - capsuleHomeOverlap)
    }

    /// The bar's height with a capsule: from the capsule's top to the screen's bottom edge.
    static func capsuleBarHeight(safeBottom: CGFloat) -> CGFloat {
        capsuleHeight + capsuleBottomGap(safeBottom: safeBottom)
    }

    /// Cell width and first folded item of a capsule on a screen `width` wide: cells shrink to
    /// the minimum, then fewer show and "more" takes the rest. `overflowStart` is the runtime's
    /// fold, -1 for none.
    static func capsuleCells(width: CGFloat, items: Int, overflowStart: Int, textScale: CGFloat = 1) -> (cell: CGFloat, fold: Int) {
        let room = width - 2 * capsuleSideMargin - 2 * capsulePadding
        let slots = overflowStart >= 0 && overflowStart < items ? overflowStart + 1 : items
        let fits = max(2, Int(room / min(capsuleMaxCell, capsuleMinCell * max(1, textScale))))
        // A fold shows as many slots as fit, "more" included, which then share the room.
        let shown = max(1, min(slots, fits))
        let cell = min(capsuleMaxCell, max(capsuleMinCell, (room / CGFloat(shown)).rounded(.down)))
        if slots > fits { return (cell, fits - 1) }
        return (cell, slots < items ? overflowStart : -1)
    }
}

/// A simulated phone's floating bar, in the phone's points.
struct PhoneTabCapsule: Equatable {
    /// The phone it floats on, `bottomGap` above the screen's bottom edge.
    struct Screen: Equatable {
        let width: CGFloat
        let bottomGap: CGFloat
    }

    let bottomGap: CGFloat
    let cell: CGFloat
    /// The first folded item, which "more" and the rest share a cell with; -1 for none.
    let fold: Int
    let slots: Int
    let textScale: CGFloat
    let rightToLeft: Bool

    init(screen: Screen, items: Int, overflowStart: Int, textScale: CGFloat = 1, rightToLeft: Bool = false) {
        // Labels stop growing at 16 points, and the cells with them.
        let text = min(textScale, 16 / TabBarMetrics.capsuleLabelSize)
        let layout = TabBarMetrics.capsuleCells(
            width: screen.width, items: items, overflowStart: overflowStart, textScale: text)
        bottomGap = screen.bottomGap
        (cell, fold) = layout
        slots = fold >= 0 ? fold + 1 : items
        self.textScale = text
        self.rightToLeft = rightToLeft
    }

    var size: CGSize {
        CGSize(width: CGFloat(slots) * cell + 2 * TabBarMetrics.capsulePadding, height: TabBarMetrics.capsuleHeight)
    }

    /// The cell that stands for the item at `position`.
    func slot(ofItem position: Int) -> Int { fold >= 0 ? min(position, fold) : position }

    /// A cell in the capsule.
    func frame(ofSlot slot: Int) -> CGRect {
        let padding = TabBarMetrics.capsulePadding
        let column = rightToLeft ? slots - 1 - slot : slot
        return CGRect(x: padding + CGFloat(column) * cell, y: padding,
                      width: cell, height: TabBarMetrics.capsuleHeight - 2 * padding)
    }

    /// Whether a point in the capsule's box is on it and not past its round ends.
    func contains(_ point: CGPoint) -> Bool {
        let radius = size.height / 2
        let past = max(0, abs(point.x - size.width / 2) - size.width / 2 + radius)
        return hypot(past, point.y - radius) <= radius
    }

    /// The capsule on a page `page` in size, whose bottom edge is the screen's.
    func frame(in page: CGSize) -> CGRect {
        CGRect(x: (page.width - size.width) / 2, y: page.height - bottomGap - size.height,
               width: size.width, height: size.height)
    }
}

/// What `PhoneTabCapsule` is painted with.
struct PhoneTabInk {
    let normal, selected, pill: PlatformColor
    let surface, line, hairline: PlatformColor
    /// No page draws a material under the bar, so the bar brings a solid plate.
    let plated: Bool
}

#if os(iOS)
enum LxAppTabBarOverflowChrome {
    /// Sibling of the page root on the view controller's view. Hits pass
    /// through while empty (`isUserInteractionEnabled = false`).
    static let hostTag = 0x4F10
    static let stripStackTag = 0x4F11
}
#endif

struct TabBarHelper {
    static func isTransparent(_ colorValue: UInt32) -> Bool {
        return (colorValue >> 24) & 0xFF == 0
    }

    /// SVG and SF Symbols are tinted glyphs. Raster files keep their own colour
    /// so a brand mark is not flattened into a solid square.
    static func isTemplateIcon(_ path: String) -> Bool {
        if path.hasPrefix("SF:") { return true }
        let ext = (path as NSString).pathExtension.lowercased()
        return ext == "svg" || ext.isEmpty
    }

    /// Corner ratio for a square app tile (`AppIcon.png`). The shell clips;
    /// the file is not required to be pre-rounded.
    static let appTileCornerRatio: CGFloat = 0.22

    /// Cache-key stamp for an icon file: size and mtime, so a rewritten
    /// registry/lxapp icon at the same path is decoded again. Non-file paths
    /// (SF symbols, bundle names) stamp as empty.
    static func fileStamp(_ path: String) -> String {
        guard path.hasPrefix("/"),
              let attrs = try? FileManager.default.attributesOfItem(atPath: path)
        else { return "" }
        let size = (attrs[.size] as? NSNumber)?.int64Value ?? 0
        let modified = (attrs[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
        return "\(size):\(modified)"
    }

    #if os(iOS)
    typealias PlatformImage = UIImage
    #else
    typealias PlatformImage = NSImage
    #endif

    /// A tab icon file's image: one per path, decoded again only when the file changes. The tab
    /// bar asks on every SwiftUI body pass, and each new image's decoder stays in the view graph.
    @MainActor
    static func tabIconImage(contentsOfFile path: String) -> PlatformImage? {
        let stamp = fileStamp(path)
        if let cached = tabIcons[path], cached.stamp == stamp { return cached.image }
        guard let image = PlatformImage(contentsOfFile: path) else {
            tabIcons[path] = nil
            return nil
        }
        tabIcons[path] = (stamp, image)
        return image
    }

    @MainActor
    private static var tabIcons: [String: (stamp: String, image: PlatformImage)] = [:]

    #if os(macOS)
    /// Load icon artwork for native chrome, decoding raster files already
    /// downsampled. Drawing a photo-sized JPEG (a 3000x2000 brand mark, say)
    /// into a 16–20pt tile makes ImageIO take its hardware JPEG decoder on
    /// every redraw; on Intel Macs that decoder's AppleVPA worker thread can
    /// take the whole process down (EXC_BAD_ACCESS off the main thread while
    /// the sidebar rebuilds). A bounded thumbnail decode stays in software
    /// and costs a fraction of the draw. Vector and unreadable files load as
    /// they did.
    static func chromeIconImage(contentsOfFile path: String, maxPixelSize: Int = 256) -> NSImage? {
        // Decode from the bytes: a brand logo is often WebP behind a `.png`
        // URL, and a URL source lets ImageIO take the suffix as a type hint.
        guard let data = FileManager.default.contents(atPath: path) else { return nil }
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              CGImageSourceGetCount(source) > 0,
              let type = CGImageSourceGetType(source) as String?,
              type != "com.adobe.pdf",
              !type.contains("svg") else {
            // Vector files keep the suffix-driven loader that tints SVG glyphs.
            return NSImage(contentsOfFile: path)
        }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true,
            kCGImageSourceThumbnailMaxPixelSize: maxPixelSize,
        ]
        guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else {
            return NSImage(data: data)
        }
        return NSImage(cgImage: image, size: NSSize(width: image.width, height: image.height))
    }

    /// `chromeIconImage(contentsOfFile:)` for a file URL; other URLs load as before.
    static func chromeIconImage(contentsOf url: URL) -> NSImage? {
        url.isFileURL ? chromeIconImage(contentsOfFile: url.path) : NSImage(contentsOf: url)
    }

    /// Raster lxapp artwork as a rounded tile. Favicons and template glyphs
    /// must not go through this — they stay square / tintable.
    static func appTileIcon(_ image: NSImage, size: CGFloat) -> NSImage {
        appKitIcon(image, path: "AppIcon.png", size: size)
    }
    #endif

    @ViewBuilder
    static func styledIcon(
        _ image: Image,
        path: String,
        size: CGFloat,
        tint: Color
    ) -> some View {
        if isTemplateIcon(path) {
            image
                .renderingMode(.template)
                .resizable()
                .frame(width: size, height: size)
                .foregroundColor(tint)
        } else {
            image
                .resizable()
                .scaledToFill()
                .frame(width: size, height: size)
                .clipShape(RoundedRectangle(cornerRadius: size * appTileCornerRatio, style: .continuous))
        }
    }

    #if os(macOS)
    /// AppKit does not have SwiftUI's `scaledToFill`, so crop raster artwork to
    /// a square before assigning it to a fixed native-chrome image view.
    static func appKitIcon(_ image: NSImage, path: String, size: CGFloat) -> NSImage {
        let targetSize = NSSize(width: size, height: size)
        if isTemplateIcon(path) {
            let copy = image.copy() as? NSImage ?? image
            copy.size = targetSize
            copy.isTemplate = true
            return copy
        }

        let sourceSize = image.size
        guard sourceSize.width > 0, sourceSize.height > 0 else { return image }
        let edge = min(sourceSize.width, sourceSize.height)
        let sourceRect = NSRect(
            x: (sourceSize.width - edge) / 2,
            y: (sourceSize.height - edge) / 2,
            width: edge,
            height: edge
        )
        let result = NSImage(size: targetSize)
        result.lockFocus()
        NSGraphicsContext.current?.imageInterpolation = .high
        NSBezierPath(
            roundedRect: NSRect(origin: .zero, size: targetSize),
            xRadius: size * appTileCornerRatio,
            yRadius: size * appTileCornerRatio
        ).addClip()
        image.draw(
            in: NSRect(origin: .zero, size: targetSize),
            from: sourceRect,
            operation: .copy,
            fraction: 1
        )
        result.unlockFocus()
        result.isTemplate = false
        return result
    }
    #endif
}

/// Badge / red-dot red, unified across iOS, Android, and Harmony (#FA5151).
let lxBadgeRed = Color(red: 0xFA / 255.0, green: 0x51 / 255.0, blue: 0x51 / 255.0)

/// macOS TabBar that accepts external state manager
struct MacOSLxAppTabBar: View {
    let appId: String
    let config: TabBar
    @Binding var selectedIndex: Int
    let onTabSelected: (Int, String) -> Void
    /// A phone-shaped host, where the strip has room for five slots. Roomier
    /// hosts (desktop, tablet) lay every item out and never fold.
    let compact: Bool
    /// Ask the host to present the folded items. The panel belongs to the host
    /// view so it can sit above the strip inside the simulated screen, rather
    /// than floating out of the window as a desktop popover would.
    let onMoreRequested: () -> Void
    /// While the panel is open, it owns selection instead of the prior tab.
    let overflowPresented: Bool
    /// Runner shrinks tall device frames to fit the current display. Native
    /// chrome must shrink with the simulated device or it no longer matches iOS.
    let displayScale: CGFloat
    /// The floating bar of a simulated phone, its ink and its selection pill, in place of the strip.
    let capsule: (layout: PhoneTabCapsule, ink: PhoneTabInk, pill: CGRect?)?

    init(
        appId: String,
        config: TabBar,
        selectedIndex: Binding<Int>,
        compact: Bool = true,
        displayScale: CGFloat = 1,
        overflowPresented: Bool = false,
        capsule: (layout: PhoneTabCapsule, ink: PhoneTabInk, pill: CGRect?)? = nil,
        onMoreRequested: @escaping () -> Void = {},
        onTabSelected: @escaping (Int, String) -> Void
    ) {
        self.appId = appId
        self.config = config
        self._selectedIndex = selectedIndex
        self.compact = compact
        self.displayScale = displayScale
        self.overflowPresented = overflowPresented
        self.capsule = capsule
        self.onMoreRequested = onMoreRequested
        self.onTabSelected = onTabSelected
    }

    var body: some View {
        let items = getTabBar(appId)?.getItems(appId: appId) ?? config.getItems(appId: appId)

        Group {
            switch config.positionEnum {
            case .bottom where capsule != nil:
                if let capsule { buildCapsule(capsule.layout, ink: capsule.ink, pill: capsule.pill, items: items) }

            case .bottom:
                // Items keep the top band of a bar grown through a system strip below them.
                buildHorizontalTabBar(items: items)
                    .frame(height: config.dimensionPoints * displayScale)
                    .frame(maxHeight: .infinity, alignment: .top)

            case .left, .right:
                buildVerticalTabBar(items: items)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .background(capsule == nil ? getTabBarBackgroundColor() : .clear)
    }

    /// The bar's top is the capsule's; what is left below it is the gap to the screen's edge.
    private func buildCapsule(
        _ layout: PhoneTabCapsule, ink: PhoneTabInk, pill: CGRect?, items: [TabBarItem]
    ) -> some View {
        let size = layout.size
        return ZStack(alignment: .topLeading) {
            if ink.plated {
                Capsule().fill(Color(ink.surface))
                    .shadow(color: .black.opacity(0.10), radius: 8 * displayScale, y: 4 * displayScale)
                    .shadow(color: .black.opacity(0.06), radius: displayScale, y: displayScale)
                Capsule().strokeBorder(Color(ink.line), lineWidth: 0.5)
            }
            if let pill {
                Capsule().fill(Color(ink.pill))
                    .overlay(Capsule().strokeBorder(Color.white.opacity(0.18), lineWidth: displayScale / 3))
                    .frame(width: pill.width * displayScale, height: pill.height * displayScale)
                    .offset(x: pill.minX * displayScale, y: pill.minY * displayScale)
            }
            ForEach(0..<layout.slots, id: \.self) { slot in
                let cell = layout.frame(ofSlot: slot)
                Group {
                    if slot == layout.fold {
                        buildCapsuleMore(layout, ink: ink, items: items)
                    } else if slot < items.count {
                        buildCapsuleItem(layout, ink: ink, item: items[slot], index: slot)
                    }
                }
                .frame(width: cell.width * displayScale, height: cell.height * displayScale)
                .offset(x: cell.minX * displayScale, y: cell.minY * displayScale)
            }
        }
        // `PhoneTabCapsule` mirrors the cells itself.
        .environment(\.layoutDirection, .leftToRight)
        .frame(width: size.width * displayScale, height: size.height * displayScale, alignment: .topLeading)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }

    private func buildCapsuleItem(
        _ layout: PhoneTabCapsule, ink: PhoneTabInk, item: TabBarItem, index: Int
    ) -> some View {
        let selected = !overflowPresented && item.cachedIndex == selectedIndex
        let badge = tabItemBadge(appId: appId, position: index)
        let hasIcon = tabIconLoads(item.cachedIconPath)
        let label = item.cachedText.isEmpty && !hasIcon ? tabItemMonogram(item) : item.cachedText
        return buildCapsuleCell(
            layout, ink: ink, label: label, selected: selected, badge: badge,
            dot: getTabBarItem(appId, Int32(index))?.has_red_dot == true,
            icon: !hasIcon ? nil : { AnyView(buildTabIcon(item: item, isSelected: selected, forceColor: $0)) },
            action: { onTabSelected(item.cachedIndex, item.cachedPagePath) }
        )
        .accessibilityLabel(item.spokenName)
        .accessibilityValue(badge ?? "")
    }

    private func buildCapsuleMore(_ layout: PhoneTabCapsule, ink: PhoneTabInk, items: [TabBarItem]) -> some View {
        let selected = overflowPresented || items[layout.fold...].contains { $0.cachedIndex == selectedIndex }
        return buildCapsuleCell(
            layout, ink: ink, label: tabBarMoreLabel(), selected: selected, badge: nil,
            dot: overflowHasNotification(from: layout.fold, itemCount: items.count),
            icon: { AnyView(Image(systemName: "ellipsis").resizable().aspectRatio(contentMode: .fit).foregroundColor($0)) },
            action: onMoreRequested
        )
        .accessibilityLabel(tabBarMoreLabel())
        .accessibilityValue(
            tabOverflowValue(appId: appId, items: items, from: layout.fold, selected: selectedIndex) ?? "")
    }

    private func buildCapsuleCell(
        _ layout: PhoneTabCapsule, ink: PhoneTabInk, label: String, selected: Bool, badge: String?, dot: Bool,
        icon: ((Color) -> AnyView)?, action: @escaping () -> Void
    ) -> some View {
        let color = Color(selected ? ink.selected : ink.normal)
        let side = TabBarMetrics.capsuleIconSize * displayScale
        let text = icon == nil ? TabBarMetrics.capsuleLabelOnlySize : TabBarMetrics.capsuleLabelSize
        return Button(action: action) {
            VStack(spacing: TabBarMetrics.capsuleIconLabelSpacing * displayScale) {
                if let icon {
                    icon(color)
                        .frame(width: side, height: side)
                        .overlay(alignment: .topTrailing) { buildCapsuleMark(badge: badge, dot: dot) }
                }
                if !label.isEmpty {
                    Text(label)
                        .font(.system(size: text * layout.textScale * displayScale, weight: selected ? .semibold : .medium))
                        .foregroundColor(color)
                        .lineLimit(1)
                        .overlay(alignment: .topTrailing) {
                            if icon == nil {
                                // At the end of the label, not over its last letters.
                                buildCapsuleMark(badge: badge, dot: dot)
                                    .alignmentGuide(.trailing) { $0[.leading] + 8 * displayScale }
                            }
                        }
                        .frame(maxWidth: (layout.cell - 8) * displayScale)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .contentShape(Rectangle())
        }
        .buttonStyle(PlainButtonStyle())
        .accessibilityAddTraits(selected ? .isSelected : [])
        .hostChrome(label, role: "tab", selected: selected, press: action)
    }

    @ViewBuilder
    private func buildCapsuleMark(badge: String?, dot: Bool) -> some View {
        if let badge {
            TabBarHelpers.buildBadge(text: badge)
                .fixedSize()
                .scaleEffect(displayScale, anchor: .topTrailing)
                .offset(x: 4 * displayScale, y: -6 * displayScale)
        } else if dot {
            TabBarHelpers.buildRedDot()
                .scaleEffect(displayScale, anchor: .topTrailing)
                .offset(x: 4 * displayScale, y: -4 * displayScale)
        }
    }

    @ViewBuilder
    private func buildTabItem(item: TabBarItem, index: Int) -> some View {
        let isSelected = !overflowPresented && item.cachedIndex == selectedIndex
        // Get state directly from Rust
        let rustItem = getTabBarItem(appId, Int32(index))

        let forceColor = isSelected ?
            Color(PlatformColor(argb: config.selected_color)) :
            Color(PlatformColor(argb: config.color))

        Button(action: {
            // Always trigger callback - let parent decide if action is needed
            onTabSelected(item.cachedIndex, item.cachedPagePath)
        }) {
            VStack(spacing: LxAppTheme.Metrics.smallSpacing * displayScale) {
                // Tab icon with badge and red dot overlay
                ZStack {
                    if isSelected {
                        Circle()
                            .fill(Color(PlatformColor(argb: config.selected_color))
                                .opacity(TabBarMetrics.activeIndicatorOpacity))
                            .frame(width: 32 * displayScale, height: 32 * displayScale)
                    }
                    if !item.cachedIconPath.isEmpty {
                        buildTabIcon(item: item, isSelected: isSelected, forceColor: forceColor)
                    }

                    // Badge overlay (from Rust state)
                    if let rustItem = rustItem, !rustItem.badge.toString().isEmpty {
                        TabBarHelpers.buildBadge(text: rustItem.badge.toString())
                            .scaleEffect(displayScale)
                            .offset(x: 16 * displayScale, y: -6 * displayScale)
                    }
                    // Red dot overlay (only show if no badge)
                    else if let rustItem = rustItem, rustItem.has_red_dot {
                        TabBarHelpers.buildRedDot()
                            .scaleEffect(displayScale)
                            .offset(x: 16 * displayScale, y: -4 * displayScale)
                    }
                }
                .frame(width: 32 * displayScale, height: 32 * displayScale)

                // Tab title
                if !item.cachedText.isEmpty {
                    Text(item.cachedText)
                        .font(.system(size: 10 * displayScale, weight: .medium))
                        .foregroundColor(forceColor)
                        .lineLimit(1)
                }
            }
            .padding(.vertical, LxAppTheme.Metrics.smallSpacing * displayScale)
            .padding(.horizontal, 2 * displayScale)
            .contentShape(Rectangle())
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .contentShape(Rectangle())
        .buttonStyle(PlainButtonStyle())
        .accessibilityLabel(item.spokenName)
        .accessibilityValue(tabItemBadge(appId: appId, position: index) ?? "")
        .accessibilityAddTraits(isSelected ? .isSelected : [])
        .hostChrome(item.cachedText, role: "tab", selected: isSelected) {
            onTabSelected(item.cachedIndex, item.cachedPagePath)
        }
    }

    /// First folded item index, or -1 when every item has its own slot.
    private func overflowStart(itemCount: Int) -> Int {
        guard compact else { return -1 }
        let start = Int(config.overflow_start_index)
        return (start >= 0 && start < itemCount) ? start : -1
    }

    @ViewBuilder
    private func buildHorizontalTabBar(items: [TabBarItem]) -> some View {
        // Rust caps how many items a compact strip shows; past that the last
        // slot becomes the overflow affordance and stands in for the rest.
        let start = overflowStart(itemCount: items.count)
        let stripCount = start >= 0 ? start : items.count

        HStack(spacing: LxAppTheme.Metrics.standardSpacing * displayScale) {
            ForEach(0..<stripCount, id: \.self) { index in
                buildTabItem(item: items[index], index: index)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            if start >= 0 {
                buildMoreItem(items: items, overflowStart: start)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .padding(.horizontal, LxAppTheme.Metrics.standardSpacing * displayScale)
        .contentShape(Rectangle())
    }

    /// The overflow slot stands in for the folded items, selection included.
    @ViewBuilder
    private func buildMoreItem(items: [TabBarItem], overflowStart: Int) -> some View {
        let isSelected = overflowPresented || items[overflowStart...].contains {
            $0.cachedIndex == selectedIndex
        }
        let forceColor = isSelected ?
            Color(PlatformColor(argb: config.selected_color)) :
            Color(PlatformColor(argb: config.color))

        Button(action: onMoreRequested) {
            VStack(spacing: LxAppTheme.Metrics.smallSpacing * displayScale) {
                ZStack {
                    if isSelected {
                        Circle()
                            .fill(Color(PlatformColor(argb: config.selected_color))
                                .opacity(TabBarMetrics.activeIndicatorOpacity))
                            .frame(width: 32 * displayScale, height: 32 * displayScale)
                    }
                    Image(systemName: "ellipsis")
                        .resizable()
                        .aspectRatio(contentMode: .fit)
                        .frame(width: 24 * displayScale, height: 24 * displayScale)
                        .foregroundColor(forceColor)

                    // Folded badges still have to surface, so "more" aggregates
                    // them to a dot.
                    if overflowHasNotification(from: overflowStart, itemCount: items.count) {
                        TabBarHelpers.buildRedDot()
                            .scaleEffect(displayScale)
                            .offset(x: 16 * displayScale, y: -4 * displayScale)
                    }
                }
                .frame(width: 32 * displayScale, height: 32 * displayScale)
                Text(tabBarMoreLabel())
                    .font(.system(size: 10 * displayScale, weight: .medium))
                    .foregroundColor(forceColor)
                    .lineLimit(1)
            }
            .padding(.vertical, LxAppTheme.Metrics.smallSpacing * displayScale)
            .padding(.horizontal, 2 * displayScale)
            .contentShape(Rectangle())
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .contentShape(Rectangle())
        .buttonStyle(PlainButtonStyle())
        .accessibilityLabel(tabBarMoreLabel())
        .accessibilityValue(
            tabOverflowValue(appId: appId, items: items, from: overflowStart, selected: selectedIndex) ?? "")
        .accessibilityAddTraits(isSelected ? .isSelected : [])
        .hostChrome(tabBarMoreLabel(), role: "tab", selected: isSelected, press: onMoreRequested)
    }

    private func overflowHasNotification(from start: Int, itemCount: Int) -> Bool {
        for index in start..<itemCount {
            guard let rustItem = getTabBarItem(appId, Int32(index)) else { continue }
            if rustItem.has_red_dot || !rustItem.badge.toString().isEmpty {
                return true
            }
        }
        return false
    }

    @ViewBuilder
    private func buildVerticalTabBar(items: [TabBarItem]) -> some View {
        VStack(spacing: LxAppTheme.Metrics.standardSpacing) {
            ForEach(Array(items.enumerated()), id: \.offset) { index, item in
                buildTabItem(item: item, index: index)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .padding(.vertical, LxAppTheme.Metrics.largeSpacing)
        .contentShape(Rectangle())
    }

    @ViewBuilder
    private func buildTabIcon(item: TabBarItem, isSelected: Bool, forceColor: Color) -> some View {
        let iconPath = item.cachedIconPath

        let iconColor = forceColor

        let size = LxAppTheme.Metrics.tabIconSize * displayScale
        if iconPath.hasPrefix("SF:") {
            let symbolName = String(iconPath.dropFirst(3))
            Image(systemName: symbolName)
                .font(.system(size: size))
                .foregroundColor(iconColor)
        } else if iconPath.hasPrefix("/") {
            if let image = loadPlatformImage(from: iconPath) {
                TabBarHelper.styledIcon(image, path: iconPath, size: size, tint: iconColor)
            }
        } else if let bundleImage = loadBundleImage(named: iconPath) {
            TabBarHelper.styledIcon(bundleImage, path: iconPath, size: size, tint: iconColor)
        } else {
            let resourcesPath = getResourcesPath()
            let fullPath = "\(resourcesPath)/\(appId)/\(iconPath)"
            if let resourceImage = loadPlatformImage(from: fullPath) {
                TabBarHelper.styledIcon(resourceImage, path: fullPath, size: size, tint: iconColor)
            }
        }
    }

    /// Whether `buildTabIcon` has something to draw for `path`.
    private func tabIconLoads(_ path: String) -> Bool {
        if path.isEmpty { return false }
        if path.hasPrefix("SF:") {
            let symbol = String(path.dropFirst(3))
            #if os(iOS)
            return UIImage(systemName: symbol) != nil
            #else
            return NSImage(systemSymbolName: symbol, accessibilityDescription: nil) != nil
            #endif
        }
        if path.hasPrefix("/") { return loadPlatformImage(from: path) != nil }
        return loadBundleImage(named: path) != nil
            || loadPlatformImage(from: "\(getResourcesPath())/\(appId)/\(path)") != nil
    }

    private func getResourcesPath() -> String {
        return Bundle.main.resourcePath ?? ""
    }

    private func loadPlatformImage(from path: String) -> Image? {
        guard let image = TabBarHelper.tabIconImage(contentsOfFile: path) else { return nil }
        #if os(iOS)
        return Image(uiImage: image)
        #else
        return Image(nsImage: image)
        #endif
    }

    private func loadBundleImage(named name: String) -> Image? {
        #if os(iOS)
        if let uiImage = UIImage(named: name) {
            return Image(uiImage: uiImage)
        }
        #else
        if let nsImage = NSImage(named: name) {
            return Image(nsImage: nsImage)
        }
        #endif
        return nil
    }

    private func getTabBarBackgroundColor() -> Color {
        let platformColor = PlatformColor(argb: config.background_color)
        return Color(platformColor)
    }
}

/// Protocol for tab bar implementations
extension TabBar {
    /// Configured bar thickness in points (height when horizontal, width when
    /// vertical), excluding any safe-area inset. Rust guarantees a positive
    /// default; the theme constant is a last-resort fallback so a malformed
    /// config can't collapse the bar.
    var dimensionPoints: CGFloat {
        dimension > 0 ? CGFloat(dimension) : LxAppTheme.Metrics.tabBarHeight
    }
}

@MainActor
protocol TabBarProtocol: AnyObject {
    var config: TabBar? { get }
    var appId: String { get set }
    func setOnTabSelectedListener(_ listener: @escaping (Int, String) -> Void)
    func setSelectedIndex(_ index: Int, notifyListener: Bool)
    func refreshLayout()
}

#if os(iOS)
import UIKit
import QuickLookThumbnailing

@MainActor
fileprivate enum UIKitTabIconLoader {
    private static var cachedSVG: [String: UIImage] = [:]
    private static var pendingSVG: [String: [(UIImage?) -> Void]] = [:]
    /// Remembered so a rebuilt bar falls back at once instead of rasterizing again.
    private static var failedSVG: Set<String> = []

    static func hasFailed(path: String) -> Bool {
        path.hasPrefix("/") && (failedSVG.contains(path) || !FileManager.default.fileExists(atPath: path))
    }

    static func load(path: String, completion: @escaping (UIImage?) -> Void) -> UIImage? {
        if path.hasPrefix("SF:") {
            return UIImage(systemName: String(path.dropFirst(3)))
        }
        if !path.hasPrefix("/") {
            return UIImage(named: path)
        }
        guard (path as NSString).pathExtension.lowercased() == "svg" else {
            return UIImage(contentsOfFile: path)
        }
        if let cached = cachedSVG[path] {
            return cached
        }
        if pendingSVG[path] != nil {
            pendingSVG[path]?.append(completion)
            return nil
        }

        pendingSVG[path] = [completion]
        let request = QLThumbnailGenerator.Request(
            fileAt: URL(fileURLWithPath: path),
            size: CGSize(width: 72, height: 72),
            scale: UIScreen.main.scale,
            representationTypes: [.thumbnail]
        )
        QLThumbnailGenerator.shared.generateBestRepresentation(for: request) { representation, _ in
            let image = representation?.uiImage
            Task { @MainActor in
                if let image {
                    cachedSVG[path] = image
                } else {
                    failedSVG.insert(path)
                }
                let callbacks = pendingSVG.removeValue(forKey: path) ?? []
                callbacks.forEach { $0(image) }
            }
        }
        return nil
    }
}

/// Loads a tab icon into `imageView`. A missing or undecodable icon draws nothing: the view
/// hides and `onFailure` lets the item show its label alone instead.
@MainActor
func applyUIKitTabIcon(
    to imageView: UIImageView,
    path: String,
    tint: UIColor,
    appId: String = "",
    onFailure: (() -> Void)? = nil
) {
    let template = TabBarHelper.isTemplateIcon(path)
    imageView.tintColor = template ? tint : nil
    let apply: (UIImage?) -> Void = { [weak imageView] image in
        guard let imageView else { return }
        guard let image else {
            #if DEBUG
            LXLog.warn(
                "Tab icon failed to load: \(path) exists=\(FileManager.default.fileExists(atPath: path))",
                category: "LxAppTabBar",
                appId: appId
            )
            #endif
            imageView.image = nil
            imageView.isHidden = true
            onFailure?()
            return
        }
        imageView.image = image.withRenderingMode(template ? .alwaysTemplate : .alwaysOriginal)
    }
    if UIKitTabIconLoader.hasFailed(path: path) {
        apply(nil)
    } else if let image = UIKitTabIconLoader.load(path: path, completion: apply) {
        apply(image)
    } else if path.hasPrefix("/"),
              (path as NSString).pathExtension.lowercased() == "svg" {
        // Rasterizing: the completion installs the image or falls back to the label.
        imageView.image = nil
        imageView.tintColor = tint
    } else {
        apply(nil)
    }
}

/// The selection pill behind a whole item: always as round as it is tall.
final class TabItemPill: UIView {
    override func layoutSubviews() {
        super.layoutSubviews()
        layer.cornerRadius = bounds.height / 2
    }
}

private extension TabPillSlide {
    func animations() -> [CASpringAnimation] {
        [("position", NSValue(cgPoint: CGPoint(x: from.midX, y: from.midY)), NSValue(cgPoint: CGPoint(x: to.midX, y: to.midY))),
         ("bounds.size", NSValue(cgSize: from.size), NSValue(cgSize: to.size))].map { path, start, end in
            let spring = CASpringAnimation(keyPath: path)
            spring.mass = 1
            spring.stiffness = Self.frequency * Self.frequency
            spring.damping = 2 * Self.damping * Self.frequency
            spring.initialVelocity = velocity
            spring.fromValue = start
            spring.toValue = end
            spring.duration = spring.settlingDuration
            return spring
        }
    }
}

private final class CapsuleTabButton: UIButton {
    weak var caption: UILabel?
    weak var glyph: UIImageView?
    weak var iconBox: UIView?
    var overflow = false
    override var isHighlighted: Bool {
        didSet {
            let down = isHighlighted
            let reduced = UIAccessibility.isReduceMotionEnabled
            UIView.animate(withDuration: reduced ? 0 : (down ? 0.09 : 0.17), delay: 0,
                           options: [.allowUserInteraction, .beginFromCurrentState]) {
                self.transform = down && !reduced ? CGAffineTransform(scaleX: 1.045, y: 1.045) : .identity
                self.alpha = down ? 0.82 : 1
            }
        }
    }
}

/// UIKit TabBar implementation for iOS
@MainActor
class iOSTabBarWrapper: UIView, TabBarProtocol {
    private var tabBarConfig: TabBar?
    private var contents: TabContents?
    var appId: String = ""
    private var selectedIndex: Int = 0
    private var onTabSelectedCallback: ((Int, String) -> Void)?
    // Strong while open: a leftover panel can stay alive via host constraints
    // after removeFromSuperview, and a weak check then treats the next more
    // tap as "toggle closed" — which is a no-op because it is already gone.
    private var overflowPanel: LxAppTabBarOverflowPanel?
    private var morePresented = false

    // Public accessor for tabBarConfig
    var config: TabBar? {
        return tabBarConfig
    }

    /// A GPU page's palette; while that page is on screen it paints the bar in place of the configured colours.
    var chrome: GpuHostChrome? {
        didSet {
            guard chrome != oldValue else { return }
            if chrome != nil, oldValue != nil { restyle() } else { refreshLayout() }
        }
    }
    /// The GPU page under the bar has no frame on screen yet, so no material under the capsule.
    var awaitingFrame = false {
        didSet { if awaitingFrame != oldValue, capsule { refreshLayout() } }
    }
    /// The theme's text, for items over the page's glass, which is guarded for it. The selected
    /// one takes the accent, over the indicator plate.
    private var glassInk: UIColor?
    private var paintItems: [(ItemInk) -> Void] = []
    private weak var barLine: UIView?
    private weak var plateContact: UIView?

    /// Immersive horizontal bars share the same capsule in both size classes.
    static func usesCapsule(_ config: TabBar) -> Bool {
        let idiom = UIDevice.current.userInterfaceIdiom
        return (idiom == .phone || idiom == .pad) && config.floatsOnPhone
    }
    var isCapsule: Bool { tabBarConfig.map(Self.usesCapsule) ?? false }
    private var capsule: Bool { isCapsule }
    private var sideBySide: Bool { capsule && atTop }
    private let lens = TabItemPill()
    private var lensLink: CADisplayLink?
    private var slide: TabPillSlide?
    private static let slideKey = "slide.position"
    /// How long until a page's frame drawn from now is on screen, four refreshes as measured. The
    /// pill itself moves at once, so a page told where it is now draws its glass a cell behind.
    private var pageLead: CFTimeInterval {
        let refresh = lensLink?.duration ?? 0
        return 4 * (refresh > 0 ? refresh : 1.0 / 60)
    }

    /// Where a page's next frame finds the selection pill.
    var selectionFrame: CGRect? {
        guard capsule, !lens.isHidden, lens.superview != nil else { return nil }
        guard let slide, lensLink != nil else { return lens.frame }
        return slide.frame(at: slideTime() + pageLead)
    }

    /// How far into its slide the pill is on screen.
    private func slideTime() -> CFTimeInterval {
        // Core Animation fills in the start once it has committed the animation.
        guard let begin = lens.layer.animation(forKey: Self.slideKey)?.beginTime, begin > 0 else { return 0 }
        return max(0, lens.layer.convertTime(CACurrentMediaTime(), from: nil) - begin)
    }

    @objc private func sampleLens() {
        guard window != nil, capsule, chrome != nil, !isHidden else {
            stopSamplingLens()
            return
        }
        guard let cell = selectionFrame else { return }
        for case let page as GpuPageView in superview?.subviews ?? [] where !page.isHidden && page.alpha > 0 {
            page.reportLens(cell)
        }
    }

    private func stopSamplingLens() {
        lensLink?.invalidate()
        lensLink = nil
        slide = nil
    }
    private weak var capsuleStack: UIStackView?
    private weak var moreButton: UIButton?
    private var keyboardUp = false
    private weak var capsuleView: UIView?
    /// Only the bottom placement yields to the keyboard.
    var atTop = false {
        didSet {
            guard atTop != oldValue else { return }
            dismissOverflowPanel()
            previewSlot = nil
            refreshLayout()
            reportedCapsule = .null
            setNeedsLayout()
            LxAppCapsuleButtons.republishPageChrome()
        }
    }
    var capsuleHidden: Bool { capsule && keyboardUp && !atTop }
    /// The capsule's frame and corner radius in this view, or nil for a strip.
    var capsuleShape: (frame: CGRect, radius: CGFloat)? {
        guard capsule, !capsuleHidden, let capsuleView else { return nil }
        // A page samples before the bar's next layout pass: a stale frame would misplace the material.
        layoutIfNeeded()
        return (capsuleView.convert(capsuleView.bounds, to: self), capsuleView.layer.cornerRadius)
    }

    /// Each state's ink and the selection pill's fill. Without a pill the selected icon keeps
    /// the standard bar's indicator.
    private struct ItemInk {
        let normal: UIColor
        let selected: UIColor
        let pill: UIColor?
    }

    private func itemInk(config: TabBar) -> ItemInk {
        let dark = chrome?.dark ?? WebViewManager.resolvedDarkAppearance(appId: appId)
        let pill = { (text: UIColor) in TabBarMetrics.capsulePill(text: text, dark: dark) }
        if let glassInk {
            return ItemInk(normal: glassInk, selected: chrome?.accent ?? glassInk, pill: pill(glassInk))
        }
        if capsule {
            let text = WebViewManager.declaredRoleColor(appId: appId, role: "text", dark: dark) ?? .label
            let accent = WebViewManager.declaredRoleColor(appId: appId, role: "accent", dark: dark)
                ?? PlatformColor(argb: config.selected_color)
            return ItemInk(normal: text, selected: accent, pill: pill(text))
        }
        return ItemInk(
            normal: PlatformColor(argb: config.color),
            selected: PlatformColor(argb: config.selected_color),
            pill: nil
        )
    }

    private func itemColor(selected: Bool, config: TabBar) -> UIColor {
        let ink = itemInk(config: config)
        return selected ? ink.selected : ink.normal
    }

    private func itemFont(selected: Bool, labelOnly: Bool = false) -> UIFont {
        let size = labelOnly ? TabBarMetrics.capsuleLabelOnlySize
            : sideBySide ? TabBarMetrics.topBarLabelSize : TabBarMetrics.capsuleLabelSize
        guard glassInk != nil || capsule else { return UIFont.systemFont(ofSize: size, weight: .medium) }
        let font = UIFont.systemFont(ofSize: size, weight: selected ? .semibold : .medium)
        return capsule ? UIFontMetrics(forTextStyle: .caption2).scaledFont(for: font, maximumPointSize: labelOnly ? 22 : sideBySide ? 20 : 16, compatibleWith: traitCollection) : font
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        setupView()
    }

    required init?(coder: NSCoder) {
        super.init(coder: coder)
        setupView()
    }

    private func setupView() {
        backgroundColor = UIColor.clear
        clipsToBounds = false
        isUserInteractionEnabled = true
        accessibilityTraits = .tabBar
        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(fontChanged), name: UIContentSizeCategory.didChangeNotification, object: nil)
        center.addObserver(self, selector: #selector(keyboardShown), name: UIResponder.keyboardWillShowNotification, object: nil)
        center.addObserver(self, selector: #selector(keyboardHidden), name: UIResponder.keyboardWillHideNotification, object: nil)
    }

    @objc private func fontChanged() {
        guard capsule else { return }
        dismissOverflowPanel()
        refreshLayout()
    }

    private var reportedCapsule: CGRect = .null
    private var capsuleLaidWidth: CGFloat = 0

    /// A GPU page reads the capsule's laid-out frame as its tab bar shape.
    override func layoutSubviews() {
        super.layoutSubviews()
        // A turned phone gives the capsule another width: its cells and fold follow.
        if capsule, bounds.width > 0, bounds.width != capsuleLaidWidth {
            if overflowPanel != nil { dismissOverflowPanel() }
            capsuleLaidWidth = bounds.width
            refreshLayout()
            return
        }
        positionLens(animated: false)
        let frame = capsuleShape?.frame ?? .null
        guard frame != reportedCapsule else { return }
        reportedCapsule = frame
        NotificationCenter.default.post(name: GpuHostChrome.barChanged, object: self)
        if capsule, !frame.isNull { LxAppCapsuleButtons.republishPageChrome() }
    }

    /// Only a keyboard on screen hides the capsule: a hardware keyboard's bar sits off it.
    @objc private func keyboardShown(_ note: Notification) {
        guard let end = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
        let screen = window?.screen.bounds ?? UIScreen.main.bounds
        setKeyboardUp(end.height > 0 && end.minY < screen.maxY)
    }
    @objc private func keyboardHidden() { setKeyboardUp(false) }

    private func setKeyboardUp(_ up: Bool) {
        guard keyboardUp != up else { return }
        let wasHidden = capsuleHidden
        keyboardUp = up
        guard capsuleHidden != wasHidden else { return }
        refreshLayout()
        // A WebView page pads by what the capsule covers.
        LxAppCapsuleButtons.republishPageChrome()
    }

    /// Map any tap in the strip to the slot that owns that x, so a leftover
    /// content-sized button (or padding) cannot leave the right of "more" dead.
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        guard isUserInteractionEnabled, !isHidden, alpha > 0.01, bounds.contains(point) else {
            return super.hitTest(point, with: event)
        }
        if let stack = viewWithTag(LxAppTabBarOverflowChrome.stripStackTag) as? UIStackView,
           !stack.arrangedSubviews.isEmpty {
            let at = convert(point, to: stack)
            // The top capsule's padding takes touches too: its cells alone are under 44 pt tall.
            let slack = sideBySide ? TabBarMetrics.capsulePadding : 0
            if capsule && !stack.bounds.insetBy(dx: -slack, dy: -slack).contains(at) { return nil }
            // UIKit mirrors the physical frames, not arrangedSubviews.
            guard let slot = stack.arrangedSubviews.min(by: {
                abs($0.frame.midX - at.x) < abs($1.frame.midX - at.x)
            }) else { return nil }
            let local = convert(point, to: slot)
            if let hit = slot.hitTest(local, with: event) {
                return hit
            }
            if let button = slot as? UIButton {
                return button
            }
            if let button = slot.subviews.compactMap({ $0 as? UIButton }).first {
                return button
            }
            return slot
        }
        return super.hitTest(point, with: event)
    }

    /// The overflow panel is parented off the strip (overflow host on the
    /// page chrome). Dismiss first or a leftover card sits on the next lxapp.
    override func willMove(toSuperview newSuperview: UIView?) {
        if newSuperview == nil {
            previewSlot = nil
            paintCapsuleCells()
            stopSamplingLens()
            dismissOverflowPanel()
        }
        super.willMove(toSuperview: newSuperview)
    }

    func setOnTabSelectedListener(_ listener: @escaping (Int, String) -> Void) {
        self.onTabSelectedCallback = listener
    }

    /// Initialize TabBar with config and appId
    func initialize(config: TabBar, appId: String) {
        self.tabBarConfig = config
        self.appId = appId

        // Initialize local selection from Rust state so UI reflects correct tab on first render
        self.selectedIndex = Int(config.selected_index)
        refreshLayout()
    }

    /// `index` is a declaration index, not a position in the shipped list.
    func setSelectedIndex(_ index: Int, notifyListener: Bool) {
        // Strip clicks while the panel is open must close it. A pick from the
        // panel dismisses itself; calling dismiss here too is idempotent.
        dismissOverflowPanel()
        let previousIndex = selectedIndex
        self.selectedIndex = index

        if previousIndex != index, let config = tabBarConfig, !updateCapsuleSelection(config) {
            setupUIKitLayout(items: config.getItems(appId: appId), config: config)
        }

        if notifyListener, let callback = onTabSelectedCallback, let config = tabBarConfig {
            let items = config.getItems(appId: appId)
            if let item = items.first(where: { $0.cachedIndex == index }) {
                callback(index, item.page_path.toString())
            }
        }
    }

    func restyle() {
        refreshLayout(colorsOnly: true)
    }

    func refreshLayout() {
        refreshLayout(colorsOnly: false)
    }

    private func refreshLayout(colorsOnly: Bool) {
        // Get fresh config from Rust instead of using cached tabBarConfig
        guard var freshConfig = getTabBar(appId) else {
            dismissOverflowPanel()
            // If no config exists, hide the view.
            self.isHidden = true
            return
        }

        glassInk = chrome.flatMap { chrome in
            (freshConfig.background_color >> 24) & 0xFF == 0 && freshConfig.position == 0 ? chrome.content : nil
        }
        if let chrome {
            // An immersive bar stays see-through; the page draws its plate.
            if (freshConfig.background_color >> 24) & 0xFF == 0xFF { freshConfig.background_color = chrome.bar.toARGB() }
            freshConfig.color = chrome.contentMuted.toARGB()
            freshConfig.selected_color = chrome.accent.toARGB()
            freshConfig.border_style = chrome.barLine.toARGB()
        }
        let items = freshConfig.getItems(appId: appId)
        let next = TabContents(freshConfig, items)
        let repaint = colorsOnly && contents == next && selectedIndex == Int(freshConfig.selected_index)
        self.tabBarConfig = freshConfig

        // Update selected index from fresh config
        self.selectedIndex = Int(freshConfig.selected_index)

        let bgColor = PlatformColor(argb: freshConfig.background_color)
        self.backgroundColor = bgColor
        self.layer.backgroundColor = bgColor.cgColor
        self.isOpaque = ((freshConfig.background_color >> 24) & 0xFF) == 0xFF

        if repaint {
            barLine?.backgroundColor = PlatformColor(argb: freshConfig.border_style)
            let ink = itemInk(config: freshConfig)
            paintItems.forEach { $0(ink) }
            if capsule, let capsuleView {
                paintCapsulePlate(capsuleView)
                lens.backgroundColor = ink.pill
                paintCapsuleCells()
            }
            overflowPanel?.restyle(config: freshConfig, appId: appId, popover: capsulePopover(config: freshConfig))
            NotificationCenter.default.post(name: GpuHostChrome.barChanged, object: self)
            return
        }
        if capsuleHidden || overflowStart(itemCount: items.count, config: freshConfig) < 0 {
            dismissOverflowPanel()
        }

        // Do not dismiss an open overflow card here: switchTab chrome sync
        // (and the new page's onShow) would close a card the user just opened.
        setupUIKitLayout(items: items, config: freshConfig)

        // During the rebuild's own layout pass the cells have no width yet: place the lens once they do.
        layoutIfNeeded()
        positionLens(animated: false)

        // Apply visibility state
        self.isHidden = !freshConfig.is_visible || capsuleHidden
        self.alpha = freshConfig.is_visible && !capsuleHidden ? 1.0 : 0.0
        if !freshConfig.is_visible {
            dismissOverflowPanel()
        } else {
            overflowPanel?.restyle(config: freshConfig, appId: appId, popover: capsulePopover(config: freshConfig))
        }
    }

    private func createRedDotView() -> UIView {
        let redDot = UIView()
        redDot.backgroundColor = UIColor(red: 0xFA / 255.0, green: 0x51 / 255.0, blue: 0x51 / 255.0, alpha: 1.0)
        redDot.layer.cornerRadius = 4
        redDot.translatesAutoresizingMaskIntoConstraints = false
        return redDot
    }

    private func setupUIKitLayout(items: [TabBarItem], config: TabBar) {
        contents = TabContents(config, items)
        paintItems.removeAll()
        subviews.forEach { $0.removeFromSuperview() }

        let containerView = UIView()
        // Keep container clear so parent background shows through
        containerView.backgroundColor = UIColor.clear
        containerView.translatesAutoresizingMaskIntoConstraints = false
        addSubview(containerView)

        let isVertical = config.position == 1 || config.position == 2

        if isVertical {
            setupVerticalLayout(items: items, config: config, containerView: containerView)
        } else if capsule {
            setupCapsuleLayout(items: items, config: config, containerView: containerView)
        } else {
            setupHorizontalLayout(items: items, config: config, containerView: containerView)
        }

        // A bottom bar's items stay above the home indicator; its background runs under it.
        NSLayoutConstraint.activate([
            containerView.topAnchor.constraint(equalTo: topAnchor),
            containerView.leadingAnchor.constraint(equalTo: leadingAnchor),
            containerView.trailingAnchor.constraint(equalTo: trailingAnchor),
            containerView.bottomAnchor.constraint(
                equalTo: isVertical || capsule ? bottomAnchor : safeAreaLayoutGuide.bottomAnchor)
        ])
        // A GPU page's bottom bar meets the page with its bar line, as the navigation bar does.
        if chrome != nil, !isVertical, isOpaque {
            let line = UIView()
            barLine = line
            line.backgroundColor = PlatformColor(argb: config.border_style)
            line.translatesAutoresizingMaskIntoConstraints = false
            addSubview(line)
            NSLayoutConstraint.activate([
                line.topAnchor.constraint(equalTo: topAnchor),
                line.leadingAnchor.constraint(equalTo: leadingAnchor),
                line.trailingAnchor.constraint(equalTo: trailingAnchor),
                line.heightAnchor.constraint(equalToConstant: 0.5)
            ])
        }
        NotificationCenter.default.post(name: GpuHostChrome.barChanged, object: self)
    }

    private func setupVerticalLayout(items: [TabBarItem], config: TabBar, containerView: UIView) {
        let stackView = UIStackView()
        stackView.axis = .vertical
        stackView.distribution = .fillEqually
        stackView.alignment = .center
        stackView.spacing = 8
        stackView.translatesAutoresizingMaskIntoConstraints = false
        containerView.addSubview(stackView)

        for (index, item) in items.enumerated() {
            let tabView = createUIKitTabItem(item: item, index: index, config: config)
            stackView.addArrangedSubview(tabView)
        }

        NSLayoutConstraint.activate([
            stackView.topAnchor.constraint(equalTo: containerView.topAnchor, constant: 8),
            stackView.leadingAnchor.constraint(equalTo: containerView.leadingAnchor, constant: 8),
            stackView.trailingAnchor.constraint(equalTo: containerView.trailingAnchor, constant: -8),
            stackView.bottomAnchor.constraint(equalTo: containerView.bottomAnchor, constant: -8)
        ])
    }

    private func capsuleLayout(itemCount: Int, config: TabBar) -> (cell: CGFloat, fold: Int) {
        let width = bounds.width > 0 ? bounds.width : UIScreen.main.bounds.width
        if sideBySide { return topBarLayout(itemCount: itemCount, config: config, width: width) }
        return TabBarMetrics.capsuleCells(width: width, items: itemCount, overflowStart: Int(config.overflow_start_index),
            textScale: itemFont(selected: false).pointSize / TabBarMetrics.capsuleLabelSize)
    }

    private func topBarLayout(itemCount: Int, config: TabBar, width: CGFloat) -> (cell: CGFloat, fold: Int) {
        let font = UIFontMetrics(forTextStyle: .caption2).scaledFont(
            for: UIFont.systemFont(ofSize: TabBarMetrics.topBarLabelSize, weight: .semibold),
            maximumPointSize: 20, compatibleWith: traitCollection)
        let natural = { (text: String, icon: Bool) -> CGFloat in
            (text as NSString).size(withAttributes: [.font: font]).width + 2 * TabBarMetrics.topBarCellPadding
                + (icon ? TabBarMetrics.capsuleIconSize + TabBarMetrics.topBarIconLabelSpacing : 0)
        }
        let start = Int(config.overflow_start_index)
        let widest = config.getItems(appId: appId)
            .map { natural($0.cachedText, !$0.cachedIconPath.isEmpty) }.max() ?? 0
        let layout = TabBarMetrics.topBarCells(width: width, items: itemCount, overflowStart: start, natural: widest)
        guard layout.fold >= 0 else { return layout }
        return TabBarMetrics.topBarCells(
            width: width, items: itemCount, overflowStart: start, natural: max(widest, natural(tabBarMoreLabel(), true)))
    }

    /// How wide the top capsule stands in a window `width` wide.
    func topBarWidth(in width: CGFloat) -> CGFloat {
        guard let config = tabBarConfig else { return 0 }
        let count = config.getItems(appId: appId).count
        let layout = topBarLayout(itemCount: count, config: config, width: width)
        return CGFloat(layout.fold >= 0 ? layout.fold + 1 : count) * layout.cell + 2 * TabBarMetrics.capsulePadding
    }

    private var previewSlot: UIView?
    private let feedback = UISelectionFeedbackGenerator()

    @objc private func scrub(_ pan: UIPanGestureRecognizer) {
        guard let stack = capsuleStack, let plate = stack.superview, plate === pan.view else { return }
        let point = pan.location(in: stack)
        if pan.state == .began {
            let v = pan.velocity(in: stack)
            guard abs(v.x) > abs(v.y), !lens.isHidden else { return }
            stopSamplingLens()
            lens.layer.removeAllAnimations()
            feedback.prepare()
        } else if previewSlot == nil { return }
        guard let slot = stack.arrangedSubviews.min(by: {
            abs($0.frame.midX - point.x) < abs($1.frame.midX - point.x)
        }) else { return }
        guard pan.state == .began || pan.state == .changed else {
            let button = slot.subviews.first as? UIButton
            previewSlot = nil
            if pan.state == .ended, stack.bounds.insetBy(dx: -12, dy: -12).contains(point) {
                button?.sendActions(for: .touchUpInside)
            }
            paintCapsuleCells()
            positionLens(animated: true)
            return
        }
        if previewSlot !== slot {
            if previewSlot != nil { feedback.selectionChanged() }
            previewSlot = slot
            paintCapsuleCells()
        }
        var frame = slot.frame
        if !UIAccessibility.isReduceMotionEnabled {
            frame.origin.x = max(0, min(stack.bounds.width - frame.width, point.x - frame.width / 2))
            frame = frame.insetBy(dx: -1, dy: -1)
        }
        lens.frame = stack.convert(frame, to: plate)
        sampleLens()
    }

    private func positionLens(animated: Bool) {
        guard previewSlot == nil else { return }
        guard capsule, let stack = capsuleStack, let plate = stack.superview else { return }
        plate.layoutIfNeeded()
        guard let slot = stack.arrangedSubviews.first(where: {
            ($0.subviews.first as? CapsuleTabButton)?.isSelected == true
        }) else {
            stopSamplingLens()
            if !lens.isHidden {
                lens.isHidden = true
                NotificationCenter.default.post(name: GpuHostChrome.barChanged, object: self)
            }
            return
        }
        let target = stack.convert(slot.frame, to: plate)
        guard target.width > 0 else { return }
        let slide = animated && !lens.isHidden && !lens.bounds.isEmpty && !UIAccessibility.isReduceMotionEnabled
        guard lens.isHidden || lens.frame != target else { return }
        lens.isHidden = false
        let shown = lens.layer.presentation()?.frame ?? lens.frame
        let speed = self.slide?.speed(at: slideTime()) ?? 0
        stopSamplingLens()
        guard slide else {
            lens.layer.removeAllAnimations()
            lens.frame = target
            NotificationCenter.default.post(name: GpuHostChrome.barChanged, object: self)
            return
        }
        if chrome != nil {
            let link = CADisplayLink(target: self, selector: #selector(sampleLens))
            lensLink = link
            link.add(to: .main, forMode: .common)
        }
        let activeLink = lensLink
        let across = target.midX - shown.midX
        let next = TabPillSlide(from: shown, to: target, velocity: abs(across) < 1 ? 0 : speed / across)
        self.slide = next
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        CATransaction.setCompletionBlock { [weak self] in
            guard let self, let activeLink, self.lensLink === activeLink else { return }
            self.stopSamplingLens()
            self.sampleLens()
        }
        lens.frame = target
        for (key, spring) in zip([Self.slideKey, "slide.size"], next.animations()) {
            lens.layer.add(spring, forKey: key)
        }
        CATransaction.commit()
    }

    /// The selected ink and weight go to the slot a scrub previews, else to the selected one.
    private func paintCapsuleCells() {
        guard capsule, let config = tabBarConfig, let stack = capsuleStack else { return }
        let ink = itemInk(config: config)
        for slot in stack.arrangedSubviews {
            guard let button = slot.subviews.first as? CapsuleTabButton else { continue }
            let lit = previewSlot.map { $0 === slot } ?? button.isSelected
            let color = lit ? ink.selected : ink.normal
            button.caption?.textColor = color
            button.caption?.font = itemFont(selected: lit, labelOnly: button.iconBox?.isHidden != false)
            button.glyph?.tintColor = color
        }
    }

    private func updateCapsuleSelection(_ config: TabBar) -> Bool {
        guard capsule, let stack = capsuleStack else { return false }
        let buttons = stack.arrangedSubviews.compactMap { $0.subviews.first as? CapsuleTabButton }
        guard buttons.count == stack.arrangedSubviews.count else { return false }
        let direct = buttons.contains { !$0.overflow && $0.tag == selectedIndex }
        let items = config.getItems(appId: appId)
        let selected = direct ? nil : items.first(where: { $0.cachedIndex == selectedIndex })
        for button in buttons {
            button.isSelected = button.overflow ? (morePresented || selected != nil) : (!morePresented && button.tag == selectedIndex)
            if button.overflow {
                button.accessibilityValue = tabOverflowValue(
                    appId: appId, items: items, from: buttons.count - 1, selected: selectedIndex)
            }
        }
        paintCapsuleCells()
        positionLens(animated: true)
        return true
    }

    private func paintCapsulePlate(_ plate: UIView) {
        if glassInk == nil {
            let dark = chrome?.dark ?? WebViewManager.resolvedDarkAppearance(appId: appId)
            let surface = WebViewManager.declaredRoleColor(appId: appId, role: "surface", dark: dark)
                ?? .systemBackground
            plate.backgroundColor = surface
            plateContact?.backgroundColor = surface
            plate.layer.borderColor = (WebViewManager.declaredRoleColor(appId: appId, role: "line", dark: dark)
                ?? .separator).cgColor
        } else if awaitingFrame, let chrome {
            plate.backgroundColor = chrome.bar.withAlphaComponent(1)
        }
    }

    private func setupCapsuleLayout(items: [TabBarItem], config: TabBar, containerView: UIView) {
        let layout = capsuleLayout(itemCount: items.count, config: config)
        let slots = layout.fold >= 0 ? layout.fold + 1 : items.count
        let width = CGFloat(slots) * layout.cell + 2 * TabBarMetrics.capsulePadding
        let height = sideBySide ? TabBarMetrics.topBarHeight : TabBarMetrics.capsuleHeight
        let plate = UIView()
        plate.translatesAutoresizingMaskIntoConstraints = false
        plate.layer.cornerRadius = height / 2
        var contact: UIView?
        paintCapsulePlate(plate)
        if glassInk == nil, let surface = plate.backgroundColor {
            plate.layer.borderWidth = 0.5
            Self.applyPlateShadow(ambient: plate, contact: &contact, surface: surface, in: containerView)
            plateContact = contact
        }
        containerView.addSubview(plate)
        capsuleView = plate

        let stackView = UIStackView()
        stackView.axis = .horizontal
        stackView.distribution = .fillEqually
        stackView.alignment = .fill
        stackView.tag = LxAppTabBarOverflowChrome.stripStackTag
        stackView.translatesAutoresizingMaskIntoConstraints = false
        lens.isUserInteractionEnabled = false
        lens.backgroundColor = itemInk(config: config).pill
        lens.layer.borderWidth = 1 / UIScreen.main.scale
        lens.layer.borderColor = UIColor.white.withAlphaComponent(0.18).cgColor
        plate.addSubview(lens)
        previewSlot = nil
        let pan = UIPanGestureRecognizer(target: self, action: #selector(scrub(_:)))
        pan.maximumNumberOfTouches = 1
        plate.addGestureRecognizer(pan)
        capsuleStack = stackView
        plate.addSubview(stackView)
        let stripCount = layout.fold >= 0 ? layout.fold : items.count
        for index in 0..<stripCount {
            stackView.addArrangedSubview(createUIKitTabItem(item: items[index], index: index, config: config))
        }
        if layout.fold >= 0 {
            stackView.addArrangedSubview(createUIKitMoreItem(items: items, config: config, overflowStart: layout.fold))
        }
        let padding = TabBarMetrics.capsulePadding
        NSLayoutConstraint.activate([
            plate.centerXAnchor.constraint(equalTo: containerView.centerXAnchor),
            plate.topAnchor.constraint(equalTo: containerView.topAnchor),
            plate.widthAnchor.constraint(equalToConstant: width),
            plate.heightAnchor.constraint(equalToConstant: height),
            stackView.topAnchor.constraint(equalTo: plate.topAnchor, constant: padding),
            stackView.bottomAnchor.constraint(equalTo: plate.bottomAnchor, constant: -padding),
            stackView.leadingAnchor.constraint(equalTo: plate.leadingAnchor, constant: padding),
            stackView.trailingAnchor.constraint(equalTo: plate.trailingAnchor, constant: -padding)
        ])
        if let contact {
            NSLayoutConstraint.activate([
                contact.topAnchor.constraint(equalTo: plate.topAnchor),
                contact.bottomAnchor.constraint(equalTo: plate.bottomAnchor),
                contact.leadingAnchor.constraint(equalTo: plate.leadingAnchor),
                contact.trailingAnchor.constraint(equalTo: plate.trailingAnchor)
            ])
        }
    }

    /// A solid plate's two shadows: an ambient one (y 4, blur 16, 10%) on `ambient`, a contact
    /// one (y 1, blur 2, 6%) on a twin added under it.
    static func applyPlateShadow(ambient: UIView, contact: inout UIView?, surface: UIColor, in parent: UIView) {
        ambient.layer.shadowColor = UIColor.black.cgColor
        ambient.layer.shadowOpacity = 0.10
        ambient.layer.shadowRadius = 8
        ambient.layer.shadowOffset = CGSize(width: 0, height: 4)
        let twin = UIView()
        twin.translatesAutoresizingMaskIntoConstraints = false
        twin.isUserInteractionEnabled = false
        twin.backgroundColor = surface
        twin.layer.cornerRadius = ambient.layer.cornerRadius
        twin.layer.shadowColor = UIColor.black.cgColor
        twin.layer.shadowOpacity = 0.06
        twin.layer.shadowRadius = 1
        twin.layer.shadowOffset = CGSize(width: 0, height: 1)
        parent.addSubview(twin)
        contact = twin
    }

    private func setupHorizontalLayout(items: [TabBarItem], config: TabBar, containerView: UIView) {
        let stackView = UIStackView()
        stackView.axis = .horizontal
        stackView.distribution = .fillEqually
        stackView.alignment = .fill
        stackView.spacing = 0
        stackView.tag = LxAppTabBarOverflowChrome.stripStackTag
        stackView.translatesAutoresizingMaskIntoConstraints = false
        containerView.addSubview(stackView)

        // Rust caps how many items a compact strip shows; past that the last
        // slot becomes the overflow affordance and stands in for the rest.
        let overflowStart = overflowStart(itemCount: items.count, config: config)
        let stripCount = overflowStart >= 0 ? overflowStart : items.count
        for index in 0..<stripCount {
            let tabView = createUIKitTabItem(item: items[index], index: index, config: config)
            stackView.addArrangedSubview(tabView)
        }
        if overflowStart >= 0 {
            stackView.addArrangedSubview(
                createUIKitMoreItem(items: items, config: config, overflowStart: overflowStart)
            )
        }

        NSLayoutConstraint.activate([
            stackView.topAnchor.constraint(equalTo: containerView.topAnchor),
            stackView.leadingAnchor.constraint(equalTo: containerView.leadingAnchor),
            stackView.trailingAnchor.constraint(equalTo: containerView.trailingAnchor),
            // Items stay clear of the home indicator; the bar itself runs under it.
            stackView.bottomAnchor.constraint(equalTo: containerView.safeAreaLayoutGuide.bottomAnchor)
        ])
    }

    private func createUIKitTabItem(item: TabBarItem, index: Int, config: TabBar) -> UIView {
        let button: UIButton = capsule ? CapsuleTabButton(frame: .zero) : UIButton(type: .custom)
        button.tag = item.cachedIndex
        button.addTarget(self, action: #selector(uikitTabButtonTapped(_:)), for: .touchUpInside)
        let isSelected = !morePresented && item.cachedIndex == selectedIndex
        // VoiceOver and automation read the selected tab from the control's own state.
        button.isSelected = isSelected
        button.accessibilityLabel = item.spokenName
        button.accessibilityValue = tabItemBadge(appId: appId, position: index)

        let path = item.icon_path.toString()
        var iconView: UIImageView?
        var iconContainer: UIView?
        if !path.isEmpty {
            let icon = createUIKitIcon(item: item, index: index, isSelected: isSelected)
            iconContainer = icon.container
            iconView = icon.image
        }
        let fallBack = layoutItem(
            in: button,
            iconContainer: iconContainer,
            glyph: TabBarHelper.isTemplateIcon(path) ? iconView : nil,
            text: item.text.toString(),
            monogram: tabItemMonogram(item),
            selected: isSelected,
            config: config
        )
        (button as? CapsuleTabButton)?.glyph = iconView
        if let iconView {
            applyUIKitTabIcon(
                to: iconView,
                path: path,
                tint: itemColor(selected: isSelected, config: config),
                appId: appId,
                onFailure: fallBack
            )
        }
        return wrapItem(button, config: config)
    }

    /// Lays out an icon over a label in `button`, behind them the selection pill (or the
    /// standard bar's indicator under the icon). Returns what turns the item label-only.
    private func layoutItem(
        in button: UIButton,
        iconContainer: UIView?,
        glyph: UIImageView?,
        text: String,
        monogram: String,
        selected: Bool,
        config: TabBar
    ) -> () -> Void {
        button.translatesAutoresizingMaskIntoConstraints = false
        button.backgroundColor = .clear
        button.setContentHuggingPriority(.defaultLow, for: .horizontal)
        button.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let rail = config.position == 1 || config.position == 2
        let ink = itemInk(config: config)

        let stackView = UIStackView()
        stackView.axis = sideBySide ? .horizontal : .vertical
        stackView.alignment = .center
        stackView.spacing = sideBySide ? TabBarMetrics.topBarIconLabelSpacing
            : capsule ? TabBarMetrics.capsuleIconLabelSpacing : TabBarMetrics.uikitIconLabelSpacing
        stackView.translatesAutoresizingMaskIntoConstraints = false
        stackView.isUserInteractionEnabled = false
        if let iconContainer { stackView.addArrangedSubview(iconContainer) }

        let label = UILabel()
        if let cell = button as? CapsuleTabButton {
            cell.caption = label
            cell.iconBox = iconContainer
            cell.showsLargeContentViewer = true
            cell.largeContentTitle = button.accessibilityLabel
            cell.addInteraction(UILargeContentViewerInteraction())
        }
        label.text = text.isEmpty ? monogram : text
        label.font = itemFont(selected: selected, labelOnly: iconContainer == nil)
        label.textColor = selected ? ink.selected : ink.normal
        label.textAlignment = .center
        label.lineBreakMode = .byTruncatingTail
        label.numberOfLines = 1
        label.isHidden = text.isEmpty && iconContainer != nil
        stackView.addArrangedSubview(label)
        button.addSubview(stackView)
        label.widthAnchor.constraint(lessThanOrEqualTo: button.widthAnchor, constant: -8).isActive = true

        // A pill sits behind the whole item; the standard indicator only behind its icon.
        var indicator: UIView?
        if selected && !capsule {
            if let pillColor = ink.pill {
                let pill = TabItemPill()
                pill.backgroundColor = pillColor
                paintItems.append { [weak pill] in pill?.backgroundColor = $0.pill }
                pill.isUserInteractionEnabled = false
                pill.translatesAutoresizingMaskIntoConstraints = false
                button.insertSubview(pill, at: 0)
                let inset: CGFloat = capsule ? 0 : 4
                NSLayoutConstraint.activate([
                    pill.topAnchor.constraint(equalTo: button.topAnchor, constant: inset),
                    pill.bottomAnchor.constraint(equalTo: button.bottomAnchor, constant: -inset),
                    pill.leadingAnchor.constraint(equalTo: button.leadingAnchor, constant: inset),
                    pill.trailingAnchor.constraint(equalTo: button.trailingAnchor, constant: -inset)
                ])
            } else if let iconContainer {
                let disc = UIView()
                disc.backgroundColor = ink.selected.withAlphaComponent(TabBarMetrics.activeIndicatorOpacity)
                disc.layer.cornerRadius = TabBarMetrics.uikitIconSlot / 2
                // Decoration only: inside the button it would take the tap on the icon.
                disc.isUserInteractionEnabled = false
                disc.translatesAutoresizingMaskIntoConstraints = false
                button.insertSubview(disc, at: 0)
                NSLayoutConstraint.activate([
                    disc.centerXAnchor.constraint(equalTo: iconContainer.centerXAnchor),
                    disc.centerYAnchor.constraint(equalTo: iconContainer.centerYAnchor),
                    disc.widthAnchor.constraint(equalToConstant: TabBarMetrics.uikitIconSlot),
                    disc.heightAnchor.constraint(equalToConstant: TabBarMetrics.uikitIconSlot)
                ])
                indicator = disc
            }
        }

        if !capsule {
            paintItems.append { [weak label, weak glyph, weak indicator] colors in
                let color = selected ? colors.selected : colors.normal
                label?.textColor = color
                glyph?.tintColor = color
                indicator?.backgroundColor = colors.selected.withAlphaComponent(TabBarMetrics.activeIndicatorOpacity)
            }
        }

        // A strip pins its items under its top edge; a capsule, a rail and a label alone centre them.
        let centred = stackView.centerYAnchor.constraint(equalTo: button.centerYAnchor)
        let pinned = stackView.topAnchor.constraint(
            equalTo: button.topAnchor, constant: TabBarMetrics.uikitStripItemTopInset)
        let centre = capsule || rail || iconContainer == nil
        let side: CGFloat = sideBySide ? 10 : 2
        NSLayoutConstraint.activate([
            centre ? centred : pinned,
            stackView.centerXAnchor.constraint(equalTo: button.centerXAnchor),
            stackView.leadingAnchor.constraint(greaterThanOrEqualTo: button.leadingAnchor, constant: side),
            stackView.trailingAnchor.constraint(lessThanOrEqualTo: button.trailingAnchor, constant: -side)
        ])
        if rail {
            button.widthAnchor.constraint(equalToConstant: 60).isActive = true
            button.heightAnchor.constraint(equalToConstant: 60).isActive = true
        }

        return { [weak self, weak iconContainer, weak label, weak indicator, weak button] in
            guard let self, let label else { return }
            iconContainer?.isHidden = true
            label.isHidden = false
            label.text = text.isEmpty ? monogram : text
            label.font = self.itemFont(selected: button?.isSelected ?? selected, labelOnly: true)
            pinned.isActive = false
            centred.isActive = true
            // Without its icon a selected standard item marks the whole cell instead.
            if let indicator, let button {
                indicator.removeFromSuperview()
                let pill = TabItemPill()
                pill.backgroundColor = label.textColor.withAlphaComponent(TabBarMetrics.activeIndicatorOpacity)
                self.paintItems.append { [weak pill] in
                    pill?.backgroundColor = $0.selected.withAlphaComponent(TabBarMetrics.activeIndicatorOpacity)
                }
                pill.isUserInteractionEnabled = false
                pill.translatesAutoresizingMaskIntoConstraints = false
                button.insertSubview(pill, at: 0)
                NSLayoutConstraint.activate([
                    pill.topAnchor.constraint(equalTo: button.topAnchor, constant: 4),
                    pill.bottomAnchor.constraint(equalTo: button.bottomAnchor, constant: -4),
                    pill.leadingAnchor.constraint(equalTo: button.leadingAnchor, constant: 4),
                    pill.trailingAnchor.constraint(equalTo: button.trailingAnchor, constant: -4)
                ])
            }
        }
    }

    private func wrapItem(_ button: UIButton, config: TabBar) -> UIView {
        let containerView = UIView()
        containerView.translatesAutoresizingMaskIntoConstraints = false
        containerView.setContentHuggingPriority(.defaultLow, for: .horizontal)
        containerView.addSubview(button)
        NSLayoutConstraint.activate([
            button.topAnchor.constraint(equalTo: containerView.topAnchor),
            button.leadingAnchor.constraint(equalTo: containerView.leadingAnchor),
            button.trailingAnchor.constraint(equalTo: containerView.trailingAnchor),
            button.bottomAnchor.constraint(equalTo: containerView.bottomAnchor)
        ])
        return containerView
    }

    private func createUIKitIcon(item: TabBarItem, index: Int, isSelected: Bool) -> (container: UIView, image: UIImageView) {
        let iconContainer = UIView()
        iconContainer.translatesAutoresizingMaskIntoConstraints = false

        let iconView = UIImageView()
        iconView.translatesAutoresizingMaskIntoConstraints = false
        let template = TabBarHelper.isTemplateIcon(item.icon_path.toString())
        iconView.contentMode = template ? .scaleAspectFit : .scaleAspectFill
        iconView.clipsToBounds = !template
        iconView.layer.cornerRadius = template ? 0 : 6
        iconContainer.addSubview(iconView)
        addMarkers(to: iconContainer, index: index)

        let slot = capsule ? TabBarMetrics.capsuleIconSize : TabBarMetrics.uikitIconSlot
        NSLayoutConstraint.activate([
            iconContainer.widthAnchor.constraint(equalToConstant: slot),
            iconContainer.heightAnchor.constraint(equalToConstant: slot),
            iconView.centerXAnchor.constraint(equalTo: iconContainer.centerXAnchor),
            iconView.centerYAnchor.constraint(equalTo: iconContainer.centerYAnchor),
            iconView.widthAnchor.constraint(equalToConstant: 24),
            iconView.heightAnchor.constraint(equalToConstant: 24)
        ])
        return (iconContainer, iconView)
    }

    /// The item's badge, or its red dot when it has no badge.
    private func addMarkers(to iconContainer: UIView, index: Int) {
        guard let rustItem = getTabBarItem(appId, Int32(index)) else { return }
        let badgeText = rustItem.badge.toString()
        if !badgeText.isEmpty {
            let badgeView = createBadgeView(text: badgeText)
            iconContainer.addSubview(badgeView)
            NSLayoutConstraint.activate([
                badgeView.topAnchor.constraint(equalTo: iconContainer.topAnchor, constant: -6),
                badgeView.trailingAnchor.constraint(equalTo: iconContainer.trailingAnchor, constant: 4)
            ])
        } else if rustItem.has_red_dot {
            let redDotView = createRedDotView()
            iconContainer.addSubview(redDotView)
            NSLayoutConstraint.activate([
                redDotView.topAnchor.constraint(equalTo: iconContainer.topAnchor, constant: -4),
                redDotView.trailingAnchor.constraint(equalTo: iconContainer.trailingAnchor, constant: 4),
                redDotView.widthAnchor.constraint(equalToConstant: 8),
                redDotView.heightAnchor.constraint(equalToConstant: 8)
            ])
        }
    }

    @objc private func uikitTabButtonTapped(_ sender: UIButton) {
        setSelectedIndex(sender.tag, notifyListener: true)
    }

    /// First folded item index, or -1 when every item has its own slot.
    private func overflowStart(itemCount: Int, config: TabBar) -> Int {
        let start = Self.usesCapsule(config) ? capsuleLayout(itemCount: itemCount, config: config).fold
            : Int(config.overflow_start_index)
        return (start >= 0 && start < itemCount) ? start : -1
    }

    /// The overflow slot stands in for the folded items, selection included.
    private func createUIKitMoreItem(
        items: [TabBarItem],
        config: TabBar,
        overflowStart: Int
    ) -> UIView {
        let button: UIButton = capsule ? CapsuleTabButton(frame: .zero) : UIButton(type: .custom)
        button.addTarget(self, action: #selector(moreButtonTapped), for: .touchUpInside)
        let isSelected = morePresented || items[overflowStart...].contains {
            $0.cachedIndex == selectedIndex
        }
        button.accessibilityLabel = tabBarMoreLabel()
        button.isSelected = isSelected
        button.accessibilityValue = tabOverflowValue(
            appId: appId, items: items, from: overflowStart, selected: selectedIndex)
        (button as? CapsuleTabButton)?.overflow = true
        moreButton = button

        let iconContainer = UIView()
        iconContainer.translatesAutoresizingMaskIntoConstraints = false
        let iconView = UIImageView(image: UIImage(systemName: "ellipsis"))
        iconView.contentMode = .scaleAspectFit
        (button as? CapsuleTabButton)?.glyph = iconView
        iconView.tintColor = itemColor(selected: isSelected, config: config)
        iconView.translatesAutoresizingMaskIntoConstraints = false
        iconContainer.addSubview(iconView)

        // Folded badges still have to surface, so "more" aggregates them to a dot.
        if overflowHasNotification(from: overflowStart, config: config) {
            let dot = createRedDotView()
            iconContainer.addSubview(dot)
            NSLayoutConstraint.activate([
                dot.topAnchor.constraint(equalTo: iconContainer.topAnchor, constant: -4),
                dot.trailingAnchor.constraint(equalTo: iconContainer.trailingAnchor, constant: 4),
                dot.widthAnchor.constraint(equalToConstant: 8),
                dot.heightAnchor.constraint(equalToConstant: 8)
            ])
        }
        let slot = capsule ? TabBarMetrics.capsuleIconSize : TabBarMetrics.uikitIconSlot
        NSLayoutConstraint.activate([
            iconContainer.widthAnchor.constraint(equalToConstant: slot),
            iconContainer.heightAnchor.constraint(equalToConstant: slot),
            iconView.centerXAnchor.constraint(equalTo: iconContainer.centerXAnchor),
            iconView.centerYAnchor.constraint(equalTo: iconContainer.centerYAnchor),
            iconView.widthAnchor.constraint(equalToConstant: 24),
            iconView.heightAnchor.constraint(equalToConstant: 24)
        ])
        _ = layoutItem(
            in: button,
            iconContainer: iconContainer,
            glyph: iconView,
            text: tabBarMoreLabel(),
            monogram: "",
            selected: isSelected,
            config: config
        )
        return wrapItem(button, config: config)
    }

    private func overflowHasNotification(from start: Int, config: TabBar) -> Bool {
        for index in start..<Int(config.items_count) {
            guard let item = getTabBarItem(appId, Int32(index)) else { continue }
            if item.has_red_dot || !item.badge.toString().isEmpty {
                return true
            }
        }
        return false
    }

    @objc private func moreButtonTapped() {
        // A leftover card that is no longer in the tree must not count as
        // open: dismissing it is a no-op and the button looks dead.
        if morePresented, overflowPanel?.superview != nil {
            overflowPanel?.closeFromAnchor()
            return
        }
        presentOverflowPanel()
    }

    /// Dedicated host on the view controller's view (sibling of the page
    /// root). Do not parent to `UIWindow`: adding and removing a window
    /// subview is what made the second more tap miss the strip.
    private func overflowHost() -> UIView? {
        var node: UIView? = self
        while let current = node {
            if current.tag == LxAppTabBarOverflowChrome.hostTag {
                return current
            }
            if let host = current.subviews.first(where: { $0.tag == LxAppTabBarOverflowChrome.hostTag }) {
                return host
            }
            node = current.superview
        }
        return superview
    }

    func bringOverflowToFront() {
        guard let panel = overflowPanel, let host = panel.superview else { return }
        host.bringSubviewToFront(panel)
        host.superview?.bringSubviewToFront(host)
        host.isUserInteractionEnabled = true
    }

    private func presentOverflowPanel() {
        morePresented = false
        overflowPanel?.dismissPanel()
        overflowPanel = nil

        guard let config = tabBarConfig, let host = overflowHost() else { return }
        let items = config.getItems(appId: appId)
        let start = overflowStart(itemCount: items.count, config: config)
        guard start >= 0 else { return }

        host.subviews
            .compactMap { $0 as? LxAppTabBarOverflowPanel }
            .forEach { $0.dismissPanel() }

        morePresented = true
        let panel = LxAppTabBarOverflowPanel(
            items: items,
            indices: Array(start..<items.count),
            config: config,
            selectedIndex: selectedIndex,
            appId: appId,
            popover: capsulePopover(config: config),
            onPick: { [weak self] index in
                self?.setSelectedIndex(index, notifyListener: true)
            },
            onDismiss: { [weak self] in
                guard let self else { return }
                self.morePresented = false
                self.overflowPanel = nil
                if let config = self.tabBarConfig, !self.updateCapsuleSelection(config) {
                    self.setupUIKitLayout(items: config.getItems(appId: self.appId), config: config)
                }
            }
        )
        panel.present(in: host, above: self)
        overflowPanel = panel
        host.isUserInteractionEnabled = true
        host.superview?.bringSubviewToFront(host)
        host.bringSubviewToFront(panel)
        if !updateCapsuleSelection(config) { setupUIKitLayout(items: items, config: config) }
    }

    /// The capsule's "more" popover takes the bar's ink on the bar's solid plate.
    private func capsulePopover(config: TabBar) -> LxAppTabBarOverflowPanel.Popover? {
        guard capsule, let capsuleView else { return nil }
        let ink = itemInk(config: config)
        let dark = chrome?.dark ?? WebViewManager.resolvedDarkAppearance(appId: appId)
        let text = glassInk ?? WebViewManager.declaredRoleColor(appId: appId, role: "text", dark: dark) ?? .label
        return LxAppTabBarOverflowPanel.Popover(
            capsule: capsuleView,
            anchor: moreButton,
            normal: ink.normal,
            selected: ink.selected,
            pill: ink.pill ?? text.withAlphaComponent(0x1F / 255),
            surface: chrome?.bar ?? WebViewManager.declaredRoleColor(appId: appId, role: "surface", dark: dark) ?? .systemBackground,
            hairline: text.withAlphaComponent(0x14 / 255)
        )
    }

    func dismissOverflowPanel() {
        morePresented = false
        let panel = overflowPanel
        overflowPanel = nil
        panel?.dismissPanel()
        superview?.bringSubviewToFront(self)
    }

    private func createBadgeView(text: String) -> UIView {
        let badgeView = UIView()
        badgeView.backgroundColor = UIColor(red: 0xFA / 255.0, green: 0x51 / 255.0, blue: 0x51 / 255.0, alpha: 1.0)
        badgeView.layer.cornerRadius = 8
        badgeView.translatesAutoresizingMaskIntoConstraints = false

        let badgeLabel = UILabel()
        badgeLabel.text = text
        badgeLabel.textColor = UIColor.white
        badgeLabel.font = UIFont.systemFont(ofSize: 10, weight: .medium)
        badgeLabel.textAlignment = .center
        badgeLabel.translatesAutoresizingMaskIntoConstraints = false

        badgeView.addSubview(badgeLabel)

        NSLayoutConstraint.activate([
            badgeLabel.centerXAnchor.constraint(equalTo: badgeView.centerXAnchor),
            badgeLabel.centerYAnchor.constraint(equalTo: badgeView.centerYAnchor),
            badgeLabel.leadingAnchor.constraint(greaterThanOrEqualTo: badgeView.leadingAnchor, constant: 4),
            badgeLabel.trailingAnchor.constraint(lessThanOrEqualTo: badgeView.trailingAnchor, constant: -4),

            badgeView.widthAnchor.constraint(greaterThanOrEqualToConstant: 16),
            badgeView.heightAnchor.constraint(equalToConstant: 16)
        ])

        return badgeView
    }
}

typealias LingXiaTabBar = iOSTabBarWrapper
#elseif os(macOS)
import AppKit
import SwiftUI

/// NSView wrapper for SwiftUI LxAppTabBar on macOS
@MainActor
class macOSTabBarWrapper: NSView, TabBarProtocol, ObservableObject {
    private var hostingController: NSHostingController<AnyView>?
    private var tabBarConfig: TabBar?
    private var contents: TabContents?
    var appId: String = ""
    @Published private var selectedIndex: Int = 0
    /// Phone-shaped host; see `MacOSLxAppTabBar.compact`. Republished so a
    /// simulated device change re-lays the strip.
    @Published private var compact: Bool = true
    @Published private var displayScale: CGFloat = 1
    @Published private var morePresented = false
    private var onTabSelectedCallback: ((Int, String) -> Void)?
    /// Panel above the strip listing the folded items, while it is open.
    private weak var overflowPanel: LxAppTabBarOverflowPanel?
    /// The simulated phone an immersive bar floats on; nil draws every bar as a strip.
    private var phone: PhoneTabCapsule.Screen?
    /// The GPU page under the floating bar: it draws the material and gives the ink.
    private weak var page: GpuPageView?
    /// The selection pill in the capsule, at its cell or on the way there.
    @Published private var pill: CGRect?
    private struct PillSlide {
        let path: TabPillSlide
        let capsule: PhoneTabCapsule
        let start: CFTimeInterval
        let timer: Timer
    }
    private var slide: PillSlide?

    var config: TabBar? {
        return tabBarConfig
    }

    private var capsule: PhoneTabCapsule? {
        guard let phone, let config = tabBarConfig, config.floatsOnPhone else { return nil }
        return PhoneTabCapsule(
            screen: phone, items: config.getItems(appId: appId).count,
            overflowStart: Int(config.overflow_start_index), textScale: GpuPages.simulatedTextScale ?? 1,
            rightToLeft: Lingxia.displayRightToLeft)
    }

    /// Float an immersive bar as `phone` does, over `page` when a GPU page is under it.
    func setPhone(_ phone: PhoneTabCapsule.Screen, page: GpuPageView?) {
        guard self.phone != phone || self.page !== page else { return placePill(animated: false) }
        if let old = self.page { NotificationCenter.default.removeObserver(self, name: GpuHostChrome.changed, object: old) }
        self.phone = phone
        self.page = page
        if let page {
            NotificationCenter.default.addObserver(
                self, selector: #selector(pageInkChanged), name: GpuHostChrome.changed, object: page)
        }
        dismissOverflowPanel()
        // A page arriving while the pill slides takes the bar's shape at once.
        showPill(pill, in: capsule)
        placePill(animated: false)
        updateSwiftUIView()
    }

    @objc private func pageInkChanged() {
        guard capsule != nil else { return }
        objectWillChange.send()
        refreshOverflowPanel()
    }

    /// Gives the open panel the bar's colours as they are now, and closes the list of a capsule
    /// that has changed.
    private func refreshOverflowPanel() {
        guard let panel = overflowPanel, let config = tabBarConfig else { return }
        if panel.capsule != capsule {
            dismissOverflowPanel()
        } else if capsule != nil {
            panel.restyle(ink: ink(config: config))
        } else {
            panel.restyle(config: config)
        }
    }

    private func ink(config: TabBar) -> PhoneTabInk {
        let chrome = page?.chrome
        let dark = chrome?.dark ?? WebViewManager.resolvedDarkAppearance(appId: appId)
        let role = { WebViewManager.declaredRoleColor(appId: self.appId, role: $0, dark: dark) }
        let text = chrome?.content ?? role("text") ?? .labelColor
        return PhoneTabInk(
            normal: text,
            selected: chrome?.accent ?? role("accent") ?? PlatformColor(argb: config.selected_color),
            pill: TabBarMetrics.capsulePill(text: text, dark: dark),
            surface: chrome?.bar ?? role("surface") ?? .windowBackgroundColor,
            line: role("line") ?? .separatorColor,
            hairline: text.withAlphaComponent(0x14 / 255),
            plated: chrome == nil)
    }

    /// Puts the pill on the selected cell, or sets it off there; the page follows it.
    private func placePill(animated: Bool) {
        let capsule = self.capsule
        let target = capsule.flatMap { capsule -> CGRect? in
            if morePresented, capsule.fold >= 0 { return capsule.frame(ofSlot: capsule.fold) }
            return tabBarConfig?.getItems(appId: appId).firstIndex { $0.cachedIndex == selectedIndex }
                .map { capsule.frame(ofSlot: capsule.slot(ofItem: $0)) }
        }
        // The runtime confirms a tab switch while the pill is still on its way.
        if let slide, slide.path.to == target, slide.capsule == capsule { return }
        endSlide()
        guard animated, let capsule, let target, let from = pill, from != target,
              !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        else { return showPill(target, in: capsule) }
        let timer = Timer(timeInterval: 1.0 / 60, repeats: true) { [weak self] timer in
            guard self != nil else { return timer.invalidate() }
            MainActor.assumeIsolated { self?.movePill() }
        }
        slide = PillSlide(
            path: TabPillSlide(from: from, to: target), capsule: capsule, start: CACurrentMediaTime(), timer: timer)
        RunLoop.main.add(timer, forMode: .common)
    }

    private func showPill(_ rect: CGRect?, in capsule: PhoneTabCapsule?) {
        if pill != rect { pill = rect }
        page?.tabCapsule = capsule.map { GpuPageView.TabCapsule(layout: $0, pill: rect) }
    }

    private func movePill() {
        guard let slide else { return }
        let time = CACurrentMediaTime() - slide.start
        let landed = time > 0.45
        if landed { endSlide() }
        showPill(landed ? slide.path.to : slide.path.frame(at: time), in: slide.capsule)
    }

    private func endSlide() {
        slide?.timer.invalidate()
        slide = nil
    }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        setupView()
    }

    required init?(coder: NSCoder) {
        super.init(coder: coder)
        setupView()
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        guard let config = tabBarConfig,
              config.is_visible,
              !isHidden,
              alphaValue > 0.01,
              frame.contains(point) else {
            return nil
        }
        // The page beside a capsule takes its own clicks.
        if let capsule {
            let size = capsule.size.applying(.init(scaleX: displayScale, y: displayScale))
            let at = convert(point, from: superview)
            guard capsule.contains(CGPoint(
                x: (at.x - bounds.midX + size.width / 2) / displayScale,
                y: (isFlipped ? at.y : bounds.height - at.y) / displayScale))
            else { return nil }
        }

        return super.hitTest(point) ?? self
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        true
    }

    override func mouseDown(with event: NSEvent) {}

    private func setupView() {
        wantsLayer = true
        layer?.backgroundColor = NSColor.clear.cgColor
    }

    func setOnTabSelectedListener(_ listener: @escaping (Int, String) -> Void) {
        self.onTabSelectedCallback = listener
    }

    /// Initialize TabBar with config and appId
    func initialize(config: TabBar, appId: String) {
        self.tabBarConfig = config
        self.appId = appId

        // Initialize local selection from Rust state so UI reflects correct tab on first render
        self.selectedIndex = Int(config.selected_index)
        refreshLayout()
    }

    func setSelectedIndex(_ index: Int, notifyListener: Bool) {
        // A pick from the overflow panel is a tab switch; the panel has done
        // its job either way. Strip clicks while the panel is open take the
        // same path so the card cannot outlive the selection it stood in for.
        dismissOverflowPanel()
        if notifyListener, let callback = onTabSelectedCallback, let config = tabBarConfig {
            let items = config.getItems(appId: appId)
            guard let item = items.first(where: { $0.cachedIndex == index }) else { return }
            selectedIndex = index
            placePill(animated: true)
            callback(index, item.page_path.toString())
            return
        }

        // The binding redraws selection immediately. A Rust state-change
        // notification refreshes config after a user click; rebuilding the
        // hosting controller here would replace its root view inside the
        // SwiftUI Button action and briefly restore the stale Rust selection.
        selectedIndex = index
        placePill(animated: false)
    }

    /// The folded items, shown as a floating card above the strip. A desktop
    /// popover would float outside the simulated screen, so the panel is an
    /// ordinary subview of the same window instead — the phone hosts do the same.
    fileprivate func toggleOverflowPanel() {
        if overflowPanel != nil {
            dismissOverflowPanel()
            return
        }
        // Hosted in the window, because a WKWebView sibling draws over anything
        // placed beside it whatever the subview order says. The *scrim* is what
        // gets confined to the strip's own parent below: a runner window also
        // holds a toolbar and the device frame, and a click-catcher spanning
        // those would swallow clicks that never belonged to the panel.
        guard let host = window?.contentView, let config = tabBarConfig else { return }
        let screen = superview ?? host
        let items = config.getItems(appId: appId)
        let capsule = self.capsule
        let start = capsule?.fold ?? Int(config.overflow_start_index)
        guard start >= 0, start < items.count else { return }
        morePresented = true
        placePill(animated: true)

        let panel = LxAppTabBarOverflowPanel(
            items: items,
            indices: Array(start..<items.count),
            config: config,
            selectedIndex: selectedIndex,
            appId: appId,
            displayScale: displayScale,
            popover: capsule.map { ($0, ink(config: config)) },
            onPick: { [weak self] index in
                self?.setSelectedIndex(index, notifyListener: true)
            },
            onDismiss: { [weak self] in
                guard let self else { return }
                self.morePresented = false
                self.overflowPanel = nil
                self.placePill(animated: true)
            }
        )
        panel.present(in: host, above: self, clippedTo: screen)
        overflowPanel = panel
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        if capsule != nil {
            pageInkChanged()
        } else if !appId.isEmpty, let fresh = getTabBar(appId), let old = tabBarConfig,
           old.background_color != fresh.background_color || old.color != fresh.color
            || old.selected_color != fresh.selected_color || old.border_style != fresh.border_style {
            refreshLayout()
        } else {
            overflowPanel?.paintPlate()
        }
    }

    /// Same orphan as iOS: the panel lives on the window, not the strip.
    /// Removing the bar (Runner `updateTabBar`) must drop the card too.
    override func viewWillMove(toWindow newWindow: NSWindow?) {
        if newWindow == nil {
            dismissOverflowPanel()
        }
        super.viewWillMove(toWindow: newWindow)
    }

    private func dismissOverflowPanel() {
        overflowPanel?.dismissPanel()
        overflowPanel = nil
        morePresented = false
    }

    /// Follow the host's size class: a phone-shaped runner folds extra items
    /// behind "more", a desktop or tablet one lays them all out.
    func setCompact(_ value: Bool) {
        guard compact != value else { return }
        compact = value
        updateSwiftUIView()
    }

    /// Keep SDK-owned chrome proportional to a Runner device frame that was
    /// reduced to fit the current display.
    func setDisplayScale(_ value: CGFloat) {
        let normalized = min(1, max(0.4, value))
        guard abs(displayScale - normalized) > 0.001 else { return }
        dismissOverflowPanel()
        displayScale = normalized
        updateSwiftUIView()
    }

    func refreshLayout() {
        guard let freshConfig = getTabBar(appId) else {
            dismissOverflowPanel()
            self.isHidden = true
            return
        }
        let next = TabContents(freshConfig, freshConfig.getItems(appId: appId))
        // Update cached config with fresh data
        self.tabBarConfig = freshConfig
        if contents == next {
            refreshOverflowPanel()
        } else {
            dismissOverflowPanel()
        }
        contents = next

        // Update selected index from fresh config
        self.selectedIndex = Int(freshConfig.selected_index)

        // Item labels live in `config`, which is not @Published. A reload
        // that keeps the same selected tab would otherwise leave the SwiftUI
        // strip on the previous items.
        objectWillChange.send()
        placePill(animated: false)
        updateSwiftUIView()

        // Apply visibility state
        self.isHidden = !freshConfig.is_visible || page?.topLayerOpen == true
        self.alphaValue = freshConfig.is_visible ? 1.0 : 0.0
    }

    private func updateSwiftUIView() {
        guard let config = tabBarConfig else { return }

        let wrapperView = TabBarWrapperView(
            wrapper: self,
            appId: appId,
            config: config
        )

        if let existingController = hostingController {
            // Update existing controller's root view instead of recreating
            existingController.rootView = AnyView(wrapperView)
            return
        }

        // Create hosting controller
        let controller = NSHostingController(rootView: AnyView(wrapperView))
        hostingController = controller

        // Add to view hierarchy
        addSubview(controller.view)
        controller.view.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            controller.view.topAnchor.constraint(equalTo: topAnchor),
            controller.view.leadingAnchor.constraint(equalTo: leadingAnchor),
            controller.view.trailingAnchor.constraint(equalTo: trailingAnchor),
            controller.view.bottomAnchor.constraint(equalTo: bottomAnchor)
        ])
    }

    // Helper SwiftUI view that observes the wrapper
    private struct TabBarWrapperView: View {
        @ObservedObject var wrapper: macOSTabBarWrapper
        let appId: String
        let config: TabBar

        var body: some View {
            MacOSLxAppTabBar(
                appId: appId,
                config: config,
                selectedIndex: $wrapper.selectedIndex,
                compact: wrapper.compact,
                displayScale: wrapper.displayScale,
                overflowPresented: wrapper.morePresented,
                capsule: wrapper.capsule.map { ($0, wrapper.ink(config: config), wrapper.pill) },
                onMoreRequested: { wrapper.toggleOverflowPanel() }
            ) { index, path in
                wrapper.setSelectedIndex(index, notifyListener: true)
            }
        }
    }
}

typealias LingXiaTabBar = macOSTabBarWrapper
#endif
