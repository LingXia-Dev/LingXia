import Foundation

struct IconCacheKey: Hashable {
    let name: String
    let width: CGFloat
    let height: CGFloat
    let scale: CGFloat

    init(name: String, size: CGSize?, scale: CGFloat) {
        self.name = name
        width = size?.width ?? 0
        height = size?.height ?? 0
        self.scale = scale
    }
}

/// Icons keyed by name, size and scale. Template images take their tint at draw time, so
/// appearance is not part of the key.
final class IconCache<Image: AnyObject>: @unchecked Sendable {
    private let lock = NSLock()
    private var images: [IconCacheKey: Image] = [:]

    func image(for key: IconCacheKey) -> Image? {
        lock.lock()
        defer { lock.unlock() }
        return images[key]
    }

    func store(_ image: Image, for key: IconCacheKey) -> Image {
        lock.lock()
        defer { lock.unlock() }
        if let existing = images[key] { return existing }
        images[key] = image
        return image
    }
}

#if os(iOS)
import UIKit

/// Icon loader for LingXia SDK - loads icons from generated assets (PDF from SVG)
enum LxIcon {
    /// Load control icon by name from SDK bundle, optionally scaled to a specific size
    /// Icons are stored as PDF files generated from SVG sources
    /// The same request returns the same image object, so setting an unchanged icon on a view
    /// is a no-op; a fresh render each call would invalidate its layout every pass.
    static func image(named name: String, size: CGSize? = nil) -> UIImage? {
        let key = IconCacheKey(name: name, size: size, scale: UIScreen.main.scale)
        if let cached = cache.image(for: key) { return cached }
        guard let baseImage = loadImage(named: name) else { return nil }

        // If no size specified, return the base image
        guard let targetSize = size else { return cache.store(baseImage, for: key) }

        // Scale to target size
        let renderer = UIGraphicsImageRenderer(size: targetSize)
        let scaledImage = renderer.image { _ in
            baseImage.draw(in: CGRect(origin: .zero, size: targetSize))
        }
        return cache.store(scaledImage.withRenderingMode(.alwaysTemplate), for: key)
    }

    private static let cache = IconCache<UIImage>()

    private static func loadImage(named name: String) -> UIImage? {
        #if SWIFT_PACKAGE
        let bundle = Bundle.lingxiaResources
        #else
        let bundle = Bundle(for: MediaBundleToken.self)
        #endif

        if let image = UIImage(named: name, in: bundle, compatibleWith: nil) {
            return image
        }

        // loading PDF from icons subdirectory (Resources/icons)
        if let pdfURL = bundle.url(forResource: name, withExtension: "pdf", subdirectory: "icons") {
            return renderPDF(at: pdfURL)
        }

        return nil
    }

    private static func renderPDF(at url: URL) -> UIImage? {
        guard
            let dataProvider = CGDataProvider(url: url as CFURL),
            let document = CGPDFDocument(dataProvider),
            let page = document.page(at: 1)
        else {
            return nil
        }

        let rect = page.getBoxRect(.mediaBox)
        let scale = UIScreen.main.scale
        let size = CGSize(width: rect.width * scale, height: rect.height * scale)

        UIGraphicsBeginImageContextWithOptions(CGSize(width: rect.width, height: rect.height), false, scale)
        defer { UIGraphicsEndImageContext() }

        guard let ctx = UIGraphicsGetCurrentContext() else { return nil }
        ctx.setFillColor(UIColor.clear.cgColor)
        ctx.fill(CGRect(origin: .zero, size: size))

        ctx.translateBy(x: 0, y: rect.height)
        ctx.scaleBy(x: 1, y: -1)
        ctx.drawPDFPage(page)

        return UIGraphicsGetImageFromCurrentImageContext()?.withRenderingMode(.alwaysTemplate)
    }
}

private class MediaBundleToken {}

#elseif os(macOS)
import AppKit

/// Icon loader for LingXia SDK - loads icons from generated assets
enum LxIcon {
    /// Load control icon by name from SDK bundle, optionally scaled to a specific size
    /// Icons are stored as PDF files generated from SVG sources
    /// The same request returns the same image object, so setting an unchanged icon on a view
    /// is a no-op. Callers must not resize or retint the returned image.
    static func image(named name: String, size: CGSize? = nil) -> NSImage? {
        let targetSize = normalizedSize(size)
        let key = IconCacheKey(name: name, size: targetSize, scale: 1)
        if let cached = cache.image(for: key) { return cached }
        guard let baseImage = loadImage(named: name) else { return nil }
        guard let targetSize else { return cache.store(baseImage, for: key) }

        if let copiedImage = baseImage.copy() as? NSImage {
            copiedImage.size = targetSize
            copiedImage.isTemplate = true
            return cache.store(copiedImage, for: key)
        }

        baseImage.size = targetSize
        baseImage.isTemplate = true
        return cache.store(baseImage, for: key)
    }

    private static let cache = IconCache<NSImage>()

    private static func loadImage(named name: String) -> NSImage? {
        #if SWIFT_PACKAGE
        let bundle = Bundle.lingxiaResources
        #else
        let bundle = Bundle(for: MacOSBundleToken.self)
        #endif

        if let image = bundle.image(forResource: name) {
            image.isTemplate = true
            return image
        }

        if let pdfURL = bundle.url(forResource: name, withExtension: "pdf", subdirectory: "icons"),
           let image = NSImage(contentsOf: pdfURL) {
            image.isTemplate = true
            return image
        }

        return nil
    }

    private static func normalizedSize(_ size: CGSize?) -> CGSize? {
        guard let size else { return nil }
        guard size.width > 0, size.height > 0 else { return nil }
        return size
    }

    /// The running host product's icon — Downloads/Settings, the home lxapp
    /// row, and other chrome that should read as this app, not the SDK mark.
    ///
    /// Prefers `icons/host-chrome.png` (full-bleed source from `lingxia icon`
    /// / the macOS pack step). `NSApp.applicationIconImage` is the Dock
    /// catalog: at 16pt AppKit picks the inset 16×16 slot, which reads as a
    /// tiny glyph next to an lxapp tile.
    @MainActor
    static func hostAppImage() -> NSImage? {
        if let cachedHostAppImage { return cachedHostAppImage }
        let image = hostChromeImage()
            ?? NSApp.applicationIconImage.map(tightenOpaqueBounds)
        cachedHostAppImage = image
        return image
    }

    private static func hostChromeImage() -> NSImage? {
        let bundles = [Bundle.main] + Bundle.allBundles
        for bundle in bundles {
            if let url = bundle.url(
                forResource: "host-chrome", withExtension: "png", subdirectory: "icons"
            ) ?? bundle.url(forResource: "host-chrome", withExtension: "png"),
               let image = NSImage(contentsOf: url)
            {
                return image
            }
            guard let root = bundle.resourceURL else { continue }
            for rel in ["icons/host-chrome.png", "Resources/icons/host-chrome.png"] {
                let url = root.appendingPathComponent(rel)
                if let image = NSImage(contentsOf: url) {
                    return image
                }
            }
        }
        return nil
    }

    @MainActor
    private static var cachedHostAppImage: NSImage?

    /// Bundled LingXia mark: the last resort, when neither the registry nor
    /// the host product has artwork.
    @MainActor
    static func defaultLxappMark() -> NSImage? {
        defaultLxappMarkImage
    }

    @MainActor
    private static let defaultLxappMarkImage: NSImage? = Bundle.lingxiaResources.url(
        forResource: "lxapp_default",
        withExtension: "png",
        subdirectory: "icons"
    ).flatMap { NSImage(contentsOf: $0) }

    /// Artwork for an lxapp anywhere the shell lists one (sidebar, pins, tab
    /// strips), ranked by Rust: the icon the app set for itself, the host
    /// product icon for home, or registry artwork. Without any, the host icon
    /// — inside a branded product an lxapp still reads as that product (as on
    /// Windows) — and the SDK mark only when the host has none.
    @MainActor
    static func lxappImage(appId: String) -> NSImage? {
        let icon = getLxAppDisplayIcon(appId)
        let file = image(at: icon.path.toString())
        if icon.product {
            return hostAppImage() ?? file ?? defaultLxappMark()
        }
        return file ?? hostAppImage() ?? defaultLxappMark()
    }

    /// Decoded lxapp artwork by path + file stamp. Sidebar rows, pins, and the
    /// rail all ask for the same file on every refresh.
    @MainActor
    private static var lxappImageCache: [String: NSImage] = [:]

    @MainActor
    private static func image(at path: String) -> NSImage? {
        guard !path.isEmpty else { return nil }
        let key = "\(path)|\(TabBarHelper.fileStamp(path))"
        if let cached = lxappImageCache[key] { return cached }
        guard let image = TabBarHelper.chromeIconImage(contentsOfFile: path) else { return nil }
        lxappImageCache[key] = image
        return image
    }

    /// Square-crop to the opaque plate. Transparent Apple-grid padding is
    /// dropped; artwork that already fills the canvas is left alone.
    private static func tightenOpaqueBounds(_ image: NSImage) -> NSImage {
        guard let tiff = image.tiffRepresentation,
              let rep = NSBitmapImageRep(data: tiff),
              let data = rep.bitmapData,
              rep.hasAlpha,
              rep.samplesPerPixel >= 4
        else { return image }

        let width = rep.pixelsWide
        let height = rep.pixelsHigh
        guard width > 0, height > 0 else { return image }

        let spp = rep.samplesPerPixel
        let alphaIndex = spp - 1
        let bytesPerRow = rep.bytesPerRow
        let threshold: UInt8 = 16

        var minX = width
        var minY = height
        var maxX = 0
        var maxY = 0
        var found = false
        for y in 0..<height {
            let row = data.advanced(by: y * bytesPerRow)
            for x in 0..<width {
                if row[x * spp + alphaIndex] < threshold { continue }
                found = true
                minX = min(minX, x)
                minY = min(minY, y)
                maxX = max(maxX, x)
                maxY = max(maxY, y)
            }
        }
        guard found else { return image }

        let content = max(maxX - minX + 1, maxY - minY + 1)
        // Already full-bleed (less than ~5% inset) — do not re-crop.
        if content * 20 >= max(width, height) * 19 {
            return image
        }

        var startX = (minX + maxX + 1 - content) / 2
        var startY = (minY + maxY + 1 - content) / 2
        startX = max(0, min(startX, width - content))
        startY = max(0, min(startY, height - content))
        let crop = CGRect(x: startX, y: startY, width: content, height: content)
        guard let cropped = rep.cgImage?.cropping(to: crop) else { return image }
        return NSImage(cgImage: cropped, size: NSSize(width: content, height: content))
    }

    /// 16pt menu glyph from `design/icons/svg` (the same PDF iOS capsule
    /// loads via `LxIcon.image(named:)`). No SF Symbol stand-in — missing
    /// names stay empty so platforms cannot drift apart.
    static func menuSymbol(_ name: String) -> NSImage? {
        image(named: name, size: CGSize(width: 16, height: 16))
    }

    /// Lxapp More-action artwork for `NSMenuItem`: 16pt, template when the
    /// source is an SVG so it tints with the menu instead of sitting oversized.
    static func menuImage(fromPath path: String) -> NSImage? {
        guard !path.isEmpty, let source = TabBarHelper.chromeIconImage(contentsOfFile: path) else {
            return nil
        }
        return TabBarHelper.appKitIcon(source, path: path, size: 16)
    }
}

private class MacOSBundleToken {}
#endif
