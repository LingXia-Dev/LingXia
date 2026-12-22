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
}

/// Host-owned overflow label follows the product display language.
fileprivate func tabBarMoreLabel() -> String {
    L10n.string("lx_tabbar_more")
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

    init(
        appId: String,
        config: TabBar,
        selectedIndex: Binding<Int>,
        compact: Bool = true,
        displayScale: CGFloat = 1,
        overflowPresented: Bool = false,
        onMoreRequested: @escaping () -> Void = {},
        onTabSelected: @escaping (Int, String) -> Void
    ) {
        self.appId = appId
        self.config = config
        self._selectedIndex = selectedIndex
        self.compact = compact
        self.displayScale = displayScale
        self.overflowPresented = overflowPresented
        self.onMoreRequested = onMoreRequested
        self.onTabSelected = onTabSelected
    }

    var body: some View {
        let items = getTabBar(appId)?.getItems(appId: appId) ?? config.getItems(appId: appId)

        Group {
            switch config.positionEnum {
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
        .background(getTabBarBackgroundColor())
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
        .accessibilityLabel(item.cachedText)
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
                }
                let callbacks = pendingSVG.removeValue(forKey: path) ?? []
                callbacks.forEach { $0(image) }
            }
        }
        return nil
    }
}

@MainActor
func applyUIKitTabIcon(
    to imageView: UIImageView,
    path: String,
    tint: UIColor,
    fallback: String = "circle.fill"
) {
    let template = TabBarHelper.isTemplateIcon(path)
    let apply: (UIImage?) -> Void = { [weak imageView] image in
        guard let imageView else { return }
        imageView.image = (image ?? UIImage(systemName: fallback))?
            .withRenderingMode(template ? .alwaysTemplate : .alwaysOriginal)
        imageView.tintColor = template ? tint : nil
    }
    if let image = UIKitTabIconLoader.load(path: path, completion: apply) {
        apply(image)
    } else if path.hasPrefix("/"),
              (path as NSString).pathExtension.lowercased() == "svg" {
        // Avoid flashing the old generic circle while the local SVG is being
        // rasterized. The completion installs either the real image or the
        // fallback if Quick Look rejects the file.
        imageView.image = nil
        imageView.tintColor = tint
    } else {
        apply(nil)
    }
}

/// UIKit TabBar implementation for iOS
@MainActor
class iOSTabBarWrapper: UIView, TabBarProtocol {
    private var tabBarConfig: TabBar?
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
        didSet { if chrome != oldValue { refreshLayout() } }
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
    }

    /// Map any tap in the strip to the slot that owns that x, so a leftover
    /// content-sized button (or padding) cannot leave the right of "more" dead.
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        guard isUserInteractionEnabled, !isHidden, alpha > 0.01, bounds.contains(point) else {
            return super.hitTest(point, with: event)
        }
        if let stack = viewWithTag(LxAppTabBarOverflowChrome.stripStackTag) as? UIStackView,
           !stack.arrangedSubviews.isEmpty {
            let count = stack.arrangedSubviews.count
            let index = min(count - 1, max(0, Int(point.x / bounds.width * CGFloat(count))))
            let slot = stack.arrangedSubviews[index]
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

        if previousIndex != index, let config = tabBarConfig {
            setupUIKitLayout(items: config.getItems(appId: appId), config: config)
        }

        if notifyListener, let callback = onTabSelectedCallback, let config = tabBarConfig {
            let items = config.getItems(appId: appId)
            if let item = items.first(where: { $0.cachedIndex == index }) {
                callback(index, item.page_path.toString())
            }
        }
    }

    func refreshLayout() {
        // Get fresh config from Rust instead of using cached tabBarConfig
        guard var freshConfig = getTabBar(appId) else {
            dismissOverflowPanel()
            // If no config exists, hide the view.
            self.isHidden = true
            return
        }

        if let chrome {
            // An immersive bar stays see-through; the page draws its plate.
            if (freshConfig.background_color >> 24) & 0xFF == 0xFF { freshConfig.background_color = chrome.bar.toARGB() }
            freshConfig.color = chrome.contentMuted.toARGB()
            freshConfig.selected_color = chrome.accent.toARGB()
            freshConfig.border_style = chrome.barLine.toARGB()
        }
        // Update cached config with fresh data
        self.tabBarConfig = freshConfig

        // Update selected index from fresh config
        self.selectedIndex = Int(freshConfig.selected_index)

        let bgColor = PlatformColor(argb: freshConfig.background_color)
        self.backgroundColor = bgColor
        self.layer.backgroundColor = bgColor.cgColor
        self.isOpaque = ((freshConfig.background_color >> 24) & 0xFF) == 0xFF

        let items = freshConfig.getItems(appId: appId)
        if overflowStart(itemCount: items.count, config: freshConfig) < 0 {
            dismissOverflowPanel()
        }

        // Always recreate layout to ensure fresh badge/red dot data.
        // Do not dismiss an open overflow card here: switchTab chrome sync
        // (and the new page's onShow) would close a card the user just opened.
        setupUIKitLayout(items: items, config: freshConfig)

        // Apply visibility state
        self.isHidden = !freshConfig.is_visible
        self.alpha = freshConfig.is_visible ? 1.0 : 0.0
        if !freshConfig.is_visible {
            dismissOverflowPanel()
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
        subviews.forEach { $0.removeFromSuperview() }

        let containerView = UIView()
        // Keep container clear so parent background shows through
        containerView.backgroundColor = UIColor.clear
        containerView.translatesAutoresizingMaskIntoConstraints = false
        addSubview(containerView)

        let isVertical = config.position == 1 || config.position == 2

        if isVertical {
            setupVerticalLayout(items: items, config: config, containerView: containerView)
        } else {
            setupHorizontalLayout(items: items, config: config, containerView: containerView)
        }

        // A bottom bar's items stay above the home indicator; its background runs under it.
        NSLayoutConstraint.activate([
            containerView.topAnchor.constraint(equalTo: topAnchor),
            containerView.leadingAnchor.constraint(equalTo: leadingAnchor),
            containerView.trailingAnchor.constraint(equalTo: trailingAnchor),
            containerView.bottomAnchor.constraint(
                equalTo: isVertical ? bottomAnchor : safeAreaLayoutGuide.bottomAnchor)
        ])
        // A GPU page's bottom bar meets the page with its bar line, as the navigation bar does.
        if chrome != nil, !isVertical, isOpaque {
            let line = UIView()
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
        let containerView = UIView()
        containerView.translatesAutoresizingMaskIntoConstraints = false
        containerView.setContentHuggingPriority(.defaultLow, for: .horizontal)

        let button = UIButton(type: .custom)
        button.translatesAutoresizingMaskIntoConstraints = false
        button.backgroundColor = .clear
        button.tag = item.cachedIndex
        button.setContentHuggingPriority(.defaultLow, for: .horizontal)
        button.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        let stackView = UIStackView()
        stackView.axis = .vertical
        stackView.alignment = .center
        stackView.spacing = TabBarMetrics.uikitIconLabelSpacing
        stackView.translatesAutoresizingMaskIntoConstraints = false
        stackView.isUserInteractionEnabled = false

        let isSelected = !morePresented && item.cachedIndex == selectedIndex
        let isVerticalRail = config.position == 1 || config.position == 2
        // VoiceOver and automation read the selected tab from the control's own state.
        button.isSelected = isSelected
        button.accessibilityLabel = item.text.toString()

        if !item.icon_path.toString().isEmpty {
            let iconView = createUIKitIcon(item: item, index: index, isSelected: isSelected)
            stackView.addArrangedSubview(iconView)
        }

        if !item.text.toString().isEmpty {
            let textLabel = UILabel()
            textLabel.text = item.text.toString()
            textLabel.font = UIFont.systemFont(ofSize: 10, weight: .medium)
            // Use config colors instead of system colors for better visibility
            textLabel.textColor = isSelected ?
                PlatformColor(argb: config.selected_color) :
                PlatformColor(argb: config.color)
            textLabel.textAlignment = .center
            textLabel.translatesAutoresizingMaskIntoConstraints = false
            stackView.addArrangedSubview(textLabel)
            textLabel.widthAnchor.constraint(equalTo: stackView.widthAnchor).isActive = true
        }

        button.addSubview(stackView)
        containerView.addSubview(button)
        button.addTarget(self, action: #selector(uikitTabButtonTapped(_:)), for: .touchUpInside)

        if isSelected, !item.icon_path.toString().isEmpty,
           let iconContainer = stackView.arrangedSubviews.first {
            let indicator = UIView()
            indicator.backgroundColor = PlatformColor(argb: config.selected_color)
                .withAlphaComponent(TabBarMetrics.activeIndicatorOpacity)
            indicator.layer.cornerRadius = TabBarMetrics.uikitIconSlot / 2
            // Decoration only: inside the button it would take the tap on the icon.
            indicator.isUserInteractionEnabled = false
            indicator.translatesAutoresizingMaskIntoConstraints = false
            button.insertSubview(indicator, at: 0)
            NSLayoutConstraint.activate([
                indicator.centerXAnchor.constraint(equalTo: iconContainer.centerXAnchor),
                indicator.centerYAnchor.constraint(equalTo: iconContainer.centerYAnchor),
                indicator.widthAnchor.constraint(equalToConstant: TabBarMetrics.uikitIconSlot),
                indicator.heightAnchor.constraint(equalToConstant: TabBarMetrics.uikitIconSlot)
            ])
        }

        NSLayoutConstraint.activate([
            stackView.centerXAnchor.constraint(equalTo: button.centerXAnchor),
            isVerticalRail
                ? stackView.centerYAnchor.constraint(equalTo: button.centerYAnchor)
                : stackView.topAnchor.constraint(
                    equalTo: button.topAnchor, constant: TabBarMetrics.uikitStripItemTopInset),
            stackView.leadingAnchor.constraint(greaterThanOrEqualTo: button.leadingAnchor, constant: 2),
            stackView.trailingAnchor.constraint(lessThanOrEqualTo: button.trailingAnchor, constant: -2),

            button.topAnchor.constraint(equalTo: containerView.topAnchor),
            button.leadingAnchor.constraint(equalTo: containerView.leadingAnchor),
            button.trailingAnchor.constraint(equalTo: containerView.trailingAnchor),
            button.bottomAnchor.constraint(equalTo: containerView.bottomAnchor)
        ])
        // A horizontal slot gets its width from the equal-width strip, not
        // from the icon/button dimensions used by the vertical rail.
        if isVerticalRail {
            button.widthAnchor.constraint(equalToConstant: 60).isActive = true
            button.heightAnchor.constraint(equalToConstant: 60).isActive = true
        }

        return containerView
    }

    private func createUIKitIcon(item: TabBarItem, index: Int, isSelected: Bool) -> UIView {
        // Create container view for icon + badge/red dot
        let iconContainer = UIView()
        iconContainer.translatesAutoresizingMaskIntoConstraints = false

        let iconView = UIImageView()
        iconView.contentMode = .scaleAspectFit
        iconView.translatesAutoresizingMaskIntoConstraints = false

        let iconPath = item.icon_path.toString()
        let iconColor = isSelected
            ? PlatformColor(argb: tabBarConfig?.selected_color ?? 0)
            : PlatformColor(argb: tabBarConfig?.color ?? 0)
        let template = TabBarHelper.isTemplateIcon(iconPath)
        iconView.contentMode = template ? .scaleAspectFit : .scaleAspectFill
        iconView.clipsToBounds = !template
        iconView.layer.cornerRadius = template ? 0 : 6
        applyUIKitTabIcon(to: iconView, path: iconPath, tint: iconColor)

        iconContainer.addSubview(iconView)

        // Get badge and red dot data from Rust
        if let rustItem = getTabBarItem(appId, Int32(index)) {
            let badgeText = rustItem.badge.toString()
            let hasRedDot = rustItem.has_red_dot

            // Add badge if present
            if !badgeText.isEmpty {
                let badgeView = createBadgeView(text: badgeText)
                iconContainer.addSubview(badgeView)

                NSLayoutConstraint.activate([
                    badgeView.topAnchor.constraint(equalTo: iconContainer.topAnchor, constant: -6),
                    badgeView.trailingAnchor.constraint(equalTo: iconContainer.trailingAnchor, constant: 4)
                ])
            }
            // Add red dot if no badge and red dot is enabled
            else if hasRedDot {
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

        NSLayoutConstraint.activate([
            iconContainer.widthAnchor.constraint(equalToConstant: TabBarMetrics.uikitIconSlot),
            iconContainer.heightAnchor.constraint(equalToConstant: TabBarMetrics.uikitIconSlot),

            iconView.centerXAnchor.constraint(equalTo: iconContainer.centerXAnchor),
            iconView.centerYAnchor.constraint(equalTo: iconContainer.centerYAnchor),
            iconView.widthAnchor.constraint(equalToConstant: 24),
            iconView.heightAnchor.constraint(equalToConstant: 24)
        ])

        return iconContainer
    }

    @objc private func uikitTabButtonTapped(_ sender: UIButton) {
        setSelectedIndex(sender.tag, notifyListener: true)
    }

    /// First folded item index, or -1 when every item has its own slot.
    private func overflowStart(itemCount: Int, config: TabBar) -> Int {
        let start = Int(config.overflow_start_index)
        return (start >= 0 && start < itemCount) ? start : -1
    }

    /// The overflow slot stands in for the folded items, selection included.
    private func createUIKitMoreItem(
        items: [TabBarItem],
        config: TabBar,
        overflowStart: Int
    ) -> UIView {
        let containerView = UIView()
        containerView.translatesAutoresizingMaskIntoConstraints = false
        containerView.setContentHuggingPriority(.defaultLow, for: .horizontal)

        let button = UIButton(type: .custom)
        button.translatesAutoresizingMaskIntoConstraints = false
        button.backgroundColor = .clear
        button.setContentHuggingPriority(.defaultLow, for: .horizontal)
        button.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        button.addTarget(self, action: #selector(moreButtonTapped), for: .touchUpInside)

        let isSelected = morePresented || items[overflowStart...].contains {
            $0.cachedIndex == selectedIndex
        }
        let tint = isSelected
            ? PlatformColor(argb: config.selected_color)
            : PlatformColor(argb: config.color)

        let stackView = UIStackView()
        stackView.axis = .vertical
        stackView.alignment = .center
        stackView.spacing = TabBarMetrics.uikitIconLabelSpacing
        stackView.translatesAutoresizingMaskIntoConstraints = false
        stackView.isUserInteractionEnabled = false

        let iconContainer = UIView()
        iconContainer.translatesAutoresizingMaskIntoConstraints = false
        let iconView = UIImageView(image: UIImage(systemName: "ellipsis"))
        iconView.contentMode = .scaleAspectFit
        iconView.tintColor = tint
        iconView.translatesAutoresizingMaskIntoConstraints = false
        iconContainer.addSubview(iconView)
        stackView.addArrangedSubview(iconContainer)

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

        let textLabel = UILabel()
        textLabel.text = tabBarMoreLabel()
        textLabel.font = UIFont.systemFont(ofSize: 10, weight: .medium)
        textLabel.textColor = tint
        textLabel.textAlignment = .center
        textLabel.translatesAutoresizingMaskIntoConstraints = false
        stackView.addArrangedSubview(textLabel)

        button.addSubview(stackView)
        containerView.addSubview(button)

        if isSelected {
            let indicator = UIView()
            indicator.backgroundColor = PlatformColor(argb: config.selected_color)
                .withAlphaComponent(TabBarMetrics.activeIndicatorOpacity)
            indicator.layer.cornerRadius = TabBarMetrics.uikitIconSlot / 2
            // Decoration only: inside the button it would take the tap on the icon.
            indicator.isUserInteractionEnabled = false
            indicator.translatesAutoresizingMaskIntoConstraints = false
            button.insertSubview(indicator, at: 0)
            NSLayoutConstraint.activate([
                indicator.centerXAnchor.constraint(equalTo: iconContainer.centerXAnchor),
                indicator.centerYAnchor.constraint(equalTo: iconContainer.centerYAnchor),
                indicator.widthAnchor.constraint(equalToConstant: TabBarMetrics.uikitIconSlot),
                indicator.heightAnchor.constraint(equalToConstant: TabBarMetrics.uikitIconSlot)
            ])
        }

        NSLayoutConstraint.activate([
            stackView.centerXAnchor.constraint(equalTo: button.centerXAnchor),
            stackView.topAnchor.constraint(
                equalTo: button.topAnchor, constant: TabBarMetrics.uikitStripItemTopInset),
            stackView.leadingAnchor.constraint(greaterThanOrEqualTo: button.leadingAnchor, constant: 2),
            stackView.trailingAnchor.constraint(lessThanOrEqualTo: button.trailingAnchor, constant: -2),

            iconContainer.widthAnchor.constraint(equalToConstant: TabBarMetrics.uikitIconSlot),
            iconContainer.heightAnchor.constraint(equalToConstant: TabBarMetrics.uikitIconSlot),
            iconView.centerXAnchor.constraint(equalTo: iconContainer.centerXAnchor),
            iconView.centerYAnchor.constraint(equalTo: iconContainer.centerYAnchor),
            iconView.widthAnchor.constraint(equalToConstant: 24),
            iconView.heightAnchor.constraint(equalToConstant: 24),

            button.topAnchor.constraint(equalTo: containerView.topAnchor),
            button.leadingAnchor.constraint(equalTo: containerView.leadingAnchor),
            button.trailingAnchor.constraint(equalTo: containerView.trailingAnchor),
            button.bottomAnchor.constraint(equalTo: containerView.bottomAnchor)
        ])

        return containerView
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
            dismissOverflowPanel()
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
            onPick: { [weak self] index in
                self?.setSelectedIndex(index, notifyListener: true)
            },
            onDismiss: { [weak self] in
                guard let self else { return }
                self.morePresented = false
                self.overflowPanel = nil
                if let config = self.tabBarConfig {
                    self.setupUIKitLayout(items: config.getItems(appId: self.appId), config: config)
                }
            }
        )
        panel.present(in: host, above: self)
        overflowPanel = panel
        host.isUserInteractionEnabled = true
        host.superview?.bringSubviewToFront(host)
        host.bringSubviewToFront(panel)
        setupUIKitLayout(items: items, config: config)
    }

    private func dismissOverflowPanel() {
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

    var config: TabBar? {
        return tabBarConfig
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
            callback(index, item.page_path.toString())
            return
        }

        // The binding redraws selection immediately. A Rust state-change
        // notification refreshes config after a user click; rebuilding the
        // hosting controller here would replace its root view inside the
        // SwiftUI Button action and briefly restore the stale Rust selection.
        selectedIndex = index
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
        let start = Int(config.overflow_start_index)
        guard start >= 0, start < items.count else { return }
        morePresented = true

        let panel = LxAppTabBarOverflowPanel(
            items: items,
            indices: Array(start..<items.count),
            config: config,
            selectedIndex: selectedIndex,
            appId: appId,
            displayScale: displayScale,
            onPick: { [weak self] index in
                self?.setSelectedIndex(index, notifyListener: true)
            },
            onDismiss: { [weak self] in
                guard let self else { return }
                self.morePresented = false
                self.overflowPanel = nil
            }
        )
        panel.present(in: host, above: self, clippedTo: screen)
        overflowPanel = panel
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        overflowPanel?.paintPlate()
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
        // The panel lists items from the config about to be replaced, and it
        // hangs off a strip that is about to be re-laid out: an open panel
        // cannot survive the rebuild intact.
        dismissOverflowPanel()

        // Get fresh config from Rust instead of using cached tabBarConfig
        guard let freshConfig = getTabBar(appId) else {
            // If no config exists, hide the view.
            self.isHidden = true
            return
        }

        // Update cached config with fresh data
        self.tabBarConfig = freshConfig

        // Update selected index from fresh config
        self.selectedIndex = Int(freshConfig.selected_index)

        // Item labels live in `config`, which is not @Published. A reload
        // that keeps the same selected tab would otherwise leave the SwiftUI
        // strip on the previous items.
        objectWillChange.send()
        updateSwiftUIView()

        // Apply visibility state
        self.isHidden = !freshConfig.is_visible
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
                onMoreRequested: { wrapper.toggleOverflowPanel() }
            ) { index, path in
                wrapper.setSelectedIndex(index, notifyListener: true)
            }
        }
    }
}

typealias LingXiaTabBar = macOSTabBarWrapper
#endif
