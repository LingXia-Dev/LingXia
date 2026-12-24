#if os(macOS)
import AppKit
import CLingXiaRustAPI
import CoreText
import QuartzCore
import simd

// GPU renderer for the macOS terminal grid backed by the shared Rust
// `lingxia_terminal::gpu` (`wgpu` + WGSL) layer.
//
// CoreText shaping and glyph rasterization stay native to macOS, while the
// glyph atlas, procedural box-drawing/block/powerline sprites, instanced quad
// pipeline, and offscreen screenshot capture are shared with Windows inside
// `lingxia-terminal`.

/// Mirrors `lingxia_terminal::FrameCell`. The layout is fixed by the engine:
/// three `UInt32` colors, a `UInt32` offset into the text blob, then four
/// `UInt8`s. Changing either side without the other corrupts every frame.
struct LingXiaTerminalFrameCell {
    var fg: UInt32 = 0
    var bg: UInt32 = 0
    var underlineColor: UInt32 = 0
    var textOffset: UInt32 = 0
    var textLen: UInt8 = 0
    var attrs: UInt8 = 0
    var underline: UInt8 = 0
    var columns: UInt8 = 0
}

enum LingXiaTerminalAttr {
    static let bold: UInt8 = 1 << 0
    static let italic: UInt8 = 1 << 1
    static let underline: UInt8 = 1 << 2
    static let strike: UInt8 = 1 << 3
    static let inverse: UInt8 = 1 << 4
    static let dim: UInt8 = 1 << 5
    static let hidden: UInt8 = 1 << 6
}

/// One frame copied out of the engine's retained buffers.
struct LingXiaTerminalGPUFrame {
    var cols = 0
    var rows = 0
    var generation: UInt64 = 0
    var imageGeneration: UInt64 = 0
    var cells: [LingXiaTerminalFrameCell] = []
    var text: [UInt8] = []
    var defaultForeground: UInt32 = 0xFFFF_FFFF
    var defaultBackground: UInt32 = 0x0000_00FF
    var cursorCol = 0
    var cursorRow = 0
    var cursorVisible = false
    var cursorBlinking = false
    /// RGBA, 0 for the theme's.
    var cursorColor: UInt32 = 0
    var cursorStyle: UInt8 = 0
    var alternateScreen = false
    var scrollbarTotal: UInt64 = 0
    var scrollbarOffset: UInt64 = 0
    /// Lines that left the top of the scrollback.
    var firstLine: Int64 = 0
    var scrollbarLen: UInt64 = 0
    /// Rows of prompts whose command has ended, with RGBA colors.
    var marks: [(row: Int, color: UInt32)] = []
    var exited = false

    func cell(row: Int, col: Int) -> LingXiaTerminalFrameCell? {
        guard row >= 0, col >= 0, row < rows, col < cols else { return nil }
        let index = row * cols + col
        return index < cells.count ? cells[index] : nil
    }

    func clusterBytes(_ cell: LingXiaTerminalFrameCell) -> ArraySlice<UInt8> {
        let start = Int(cell.textOffset)
        let end = start + Int(cell.textLen)
        guard cell.textLen > 0, end <= text.count else { return ArraySlice() }
        return text[start..<end]
    }

    func clusterString(_ cell: LingXiaTerminalFrameCell) -> String {
        let bytes = clusterBytes(cell)
        guard !bytes.isEmpty else { return "" }
        return String(decoding: bytes, as: UTF8.self)
    }

    func isImagePlaceholder(_ cell: LingXiaTerminalFrameCell) -> Bool {
        clusterString(cell).unicodeScalars.first?.value == 0x10EEEE
    }

    func rowText(_ row: Int) -> String {
        guard row >= 0, row < rows else { return "" }
        var out = ""
        for col in 0..<cols {
            guard let cell = cell(row: row, col: col) else { continue }
            if cell.textLen == 0 {
                if cell.columns > 0 { out.append(" ") }
                continue
            }
            out += clusterString(cell)
        }
        return out
    }
}

enum LingXiaTerminalFrameSource {
    static func poll(sessionID: UInt64, since generation: UInt64) -> LingXiaTerminalGPUFrame? {
        assert(MemoryLayout<LingXiaTerminalFrameCell>.stride == 20, "FrameCell layout drifted from the engine")
        let handle = terminalSessionFrame(sessionID, generation)
        guard handle.changed else { return nil }
        guard handle.cells != 0, handle.cells_len > 0 else { return nil }

        var frame = LingXiaTerminalGPUFrame()
        frame.cols = Int(handle.cols)
        frame.rows = Int(handle.rows)
        frame.generation = handle.generation
        frame.imageGeneration = handle.image_generation
        let cellsPointer = UnsafeRawPointer(bitPattern: handle.cells)!
            .assumingMemoryBound(to: LingXiaTerminalFrameCell.self)
        frame.cells = Array(UnsafeBufferPointer(start: cellsPointer, count: Int(handle.cells_len)))
        if handle.text != 0, handle.text_len > 0 {
            let textPointer = UnsafeRawPointer(bitPattern: handle.text)!
                .assumingMemoryBound(to: UInt8.self)
            frame.text = Array(UnsafeBufferPointer(start: textPointer, count: Int(handle.text_len)))
        }
        frame.defaultForeground = handle.default_fg
        frame.defaultBackground = handle.default_bg
        frame.cursorCol = Int(handle.cursor_col)
        frame.cursorRow = Int(handle.cursor_row)
        frame.cursorVisible = handle.cursor_visible
        frame.cursorStyle = handle.cursor_style
        frame.cursorBlinking = handle.cursor_blinking
        frame.cursorColor = handle.cursor_color
        frame.alternateScreen = handle.alternate_screen
        frame.scrollbarTotal = handle.scrollbar_total
        frame.scrollbarOffset = handle.scrollbar_offset
        frame.firstLine = handle.first_line
        frame.scrollbarLen = handle.scrollbar_len
        frame.marks = terminalSessionMarks(sessionID).map {
            (row: Int($0 >> 32), color: UInt32(truncatingIfNeeded: $0))
        }
        frame.exited = handle.exited
        return frame
    }

    static func hasExited(sessionID: UInt64, since generation: UInt64) -> Bool {
        terminalSessionFrame(sessionID, generation).exited
    }
}

// MARK: - Composition width

/// Columns a composed character takes before the engine has seen it.
enum LingXiaTerminalCellWidth {
    /// East Asian Wide and Fullwidth blocks.
    private static let wide: [ClosedRange<UInt32>] = [
        0x1100...0x115F, 0x2E80...0x303E, 0x3041...0x33FF, 0x3400...0x4DBF, 0x4E00...0x9FFF,
        0xA000...0xA4CF, 0xA960...0xA97F, 0xAC00...0xD7A3, 0xF900...0xFAFF, 0xFE10...0xFE19,
        0xFE30...0xFE6F, 0xFF00...0xFF60, 0xFFE0...0xFFE6, 0x17000...0x18DFF, 0x1B000...0x1B2FF,
        0x20000...0x3FFFD,
    ]

    static func columns(of character: Character) -> Int {
        character.unicodeScalars.contains { scalar in
            scalar.properties.isEmojiPresentation
                || scalar.value == 0xFE0F
                || wide.contains { $0.contains(scalar.value) }
        } ? 2 : 1
    }

    static func columns(of text: String) -> Int {
        text.reduce(0) { $0 + columns(of: $1) }
    }
}

// MARK: - CoreText shaper

private struct LingXiaTerminalShapedGlyph {
    let glyph: CGGlyph
    let font: CTFont
    let column: Int
    /// Points from the column's pen position, y up: where CoreText put a combining mark.
    let offset: CGPoint
    /// Advance of the column's first glyph, in points.
    let advance: CGFloat
    /// From the configured face rather than a fallback.
    let primary: Bool

    /// A fallback's wide glyph is narrower than its two cells; center it in them.
    func centering(in cell: CGRect, span: Int) -> CGFloat {
        guard span > 1, advance > 0 else { return 0 }
        return max(0, (cell.width - advance) / 2)
    }
}

private final class LingXiaTerminalShaper {
    private struct Key: Hashable {
        let text: String
        let style: UInt8
        let ligatures: Bool
    }

    private var cache: [Key: [LingXiaTerminalShapedGlyph]] = [:]
    private var fonts: [UInt8: NSFont] = [:]
    private var plainFonts: [UInt8: NSFont] = [:]

    func reset(regular: NSFont, bold: NSFont, italic: NSFont, boldItalic: NSFont) {
        fonts = [0: regular, 1: bold, 2: italic, 3: boldItalic]
        plainFonts = fonts.mapValues(LingXiaTerminalFontVariant.withoutLigatures)
        cache.removeAll(keepingCapacity: true)
    }

    func shape(
        text: String,
        columns: [Int],
        style: UInt8,
        ligatures: Bool
    ) -> [LingXiaTerminalShapedGlyph] {
        let faces = ligatures ? fonts : plainFonts
        guard !text.isEmpty, let font = faces[style & 0x3] else { return [] }
        let key = Key(text: text, style: style & 0x3, ligatures: ligatures)
        if let cached = cache[key] {
            return remap(cached, columns: columns)
        }

        var zeroed = columns
        if let first = columns.first {
            zeroed = columns.map { $0 - first }
        }
        let attributes: [NSAttributedString.Key: Any] = [.font: font]
        let line = CTLineCreateWithAttributedString(
            NSAttributedString(string: text, attributes: attributes)
        )
        let primaryName = CTFontCopyPostScriptName(font as CTFont) as String
        var shaped: [LingXiaTerminalShapedGlyph] = []
        var columnOrigins: [Int: (x: CGFloat, advance: CGFloat)] = [:]
        for run in (CTLineGetGlyphRuns(line) as? [CTRun]) ?? [] {
            let count = CTRunGetGlyphCount(run)
            guard count > 0 else { continue }
            var glyphs = [CGGlyph](repeating: 0, count: count)
            var indices = [CFIndex](repeating: 0, count: count)
            var positions = [CGPoint](repeating: .zero, count: count)
            var advances = [CGSize](repeating: .zero, count: count)
            CTRunGetPositions(run, CFRangeMake(0, count), &positions)
            CTRunGetAdvances(run, CFRangeMake(0, count), &advances)
            CTRunGetGlyphs(run, CFRangeMake(0, count), &glyphs)
            CTRunGetStringIndices(run, CFRangeMake(0, count), &indices)
            let attributes = CTRunGetAttributes(run) as NSDictionary
            guard let runFont = attributes[kCTFontAttributeName as String] as? NSFont else { continue }
            let primary = CTFontCopyPostScriptName(runFont as CTFont) as String == primaryName
            for index in 0..<count {
                let offset = indices[index]
                let column = offset >= 0 && offset < zeroed.count ? zeroed[offset] : 0
                let position = positions[index]
                let origin = columnOrigins[column] ?? (position.x, advances[index].width)
                columnOrigins[column] = origin
                shaped.append(LingXiaTerminalShapedGlyph(
                    glyph: glyphs[index],
                    font: runFont as CTFont,
                    column: column,
                    offset: CGPoint(x: position.x - origin.x, y: position.y),
                    advance: origin.advance,
                    primary: primary
                ))
            }
        }
        if cache.count > 4096 {
            cache.removeAll(keepingCapacity: true)
        }
        cache[key] = shaped
        return remap(shaped, columns: columns)
    }

    private func remap(
        _ shaped: [LingXiaTerminalShapedGlyph],
        columns: [Int]
    ) -> [LingXiaTerminalShapedGlyph] {
        guard let origin = columns.first, origin != 0 else { return shaped }
        return shaped.map {
            LingXiaTerminalShapedGlyph(
                glyph: $0.glyph,
                font: $0.font,
                column: $0.column + origin,
                offset: $0.offset,
                advance: $0.advance,
                primary: $0.primary
            )
        }
    }
}

/// The pipeline decodes atlas and image texels as sRGB, so everything is drawn into sRGB.
private let lxTerminalSRGB = CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()

// MARK: - Shared GPU ABI records

/// Mirrors `lingxia_terminal::gpu::Quad` (64 bytes).
private struct LingXiaTerminalQuad {
    var rect: SIMD4<Float>
    var color: SIMD4<Float>
    var uv: SIMD4<Float>
    /// `x`: 1 for colored sprite/image, 0 for coverage glyph/solid.
    /// `y`: optional coverage exponent (> 0 biases alpha).
    var params: SIMD4<Float>
}

/// Mirrors `lingxia_terminal::gpu::host::FfiDrawBatch` (24 bytes).
private struct LingXiaTerminalDrawBatch {
    var start: UInt32
    var end: UInt32
    var textureId: UInt64
    var linear: UInt32
    var pad: UInt32 = 0
}

private struct UploadedImage {
    let textureId: UInt64
    let source: CGImage
    let width: Int
    let height: Int
}

private struct GlyphCacheKey: Hashable {
    let fontHash: UInt64
    let glyph: CGGlyph
}

private struct SpriteCacheKey: Hashable {
    let scalar: UInt32
    let columns: UInt8
}

private enum CachedGlyph {
    case empty
    case sprite(TerminalGpuSpriteInfo)
}

struct LingXiaTerminalRenderImagePlacement {
    let imageID: UInt32
    let rect: CGRect
    let source: CGRect
    let zIndex: Int32
}

struct LingXiaTerminalRenderContext {
    var cellSize: CGSize
    var baseline: CGFloat
    var font: NSFont
    var scale: CGFloat
    var viewSize: CGSize
    /// Padding around the grid, in points, filled with the default background.
    var inset: CGFloat = 0
    var selection: [(row: Int, startCol: Int, endCol: Int)] = []
    var searchHighlights: [(row: Int, startCol: Int, endCol: Int, active: Bool)] = []
    /// Rows of the link under the pointer, underlined.
    var linkSpans: [(row: Int, startCol: Int, endCol: Int)] = []
    var selectionColor: NSColor = .selectedTextBackgroundColor
    var selectionForegroundColor: NSColor = .selectedTextColor
    var cursorColor: NSColor = .white
    var drawCursor = true
    /// The user types here; elsewhere the cursor is an outline.
    var focused = true
    var dimOpacity: CGFloat = 0.58
    var ligatures = true
    var scrollbarColor: NSColor = NSColor.lxTerminalForeground.withAlphaComponent(0.25)
    var markedText: String?
    var markedTextOrigin = LingXiaTerminalGridPoint(row: 0, col: 0)
    var markedTextColor: NSColor = .lxTerminalForeground
    var markedTextBackground: NSColor = .lxTerminalBackground
    var images: [LingXiaTerminalRenderImagePlacement] = []
}

final class LingXiaTerminalMetalRenderer {
    private var gpuHandle: UInt64 = 0
    private var isHeadlessHandle = false
    private weak var boundLayer: CAMetalLayer?
    private let shaper = LingXiaTerminalShaper()
    private var quads: [LingXiaTerminalQuad] = []
    private var batches: [LingXiaTerminalDrawBatch] = []
    private var glyphCache: [GlyphCacheKey: CachedGlyph] = [:]
    private var spriteCache: [SpriteCacheKey: TerminalGpuSpriteInfo] = [:]
    private var atlasKey: String = ""
    /// The atlas was full, so the last frame lacks glyphs that the next one can have.
    private(set) var missedGlyphs = false
    private var solidUV = SIMD4<Float>(0, 0, 0, 0)
    private var pendingImages: [UInt32: CGImage] = [:]
    private var uploadedImages: [UInt32: UploadedImage] = [:]

    init?() {
        assert(MemoryLayout<LingXiaTerminalQuad>.stride == 64, "Quad ABI drifted")
        assert(MemoryLayout<LingXiaTerminalDrawBatch>.stride == 24, "DrawBatch ABI drifted")
    }

    deinit {
        if gpuHandle != 0 {
            terminalGpuDestroy(gpuHandle)
            gpuHandle = 0
        }
    }

    func updateImages(_ images: [UInt32: CGImage]) {
        pendingImages = images
        if gpuHandle != 0 {
            syncImages()
        }
    }

    func makeLayer() -> CAMetalLayer {
        let layer = CAMetalLayer()
        layer.pixelFormat = .bgra8Unorm
        layer.framebufferOnly = true
        layer.isOpaque = true
        boundLayer = layer
        return layer
    }

    func render(frame: LingXiaTerminalGPUFrame, context: LingXiaTerminalRenderContext, in layer: CAMetalLayer) {
        let pixelWidth = UInt32(max(1, Int((context.viewSize.width * context.scale).rounded())))
        let pixelHeight = UInt32(max(1, Int((context.viewSize.height * context.scale).rounded())))
        guard ensureSurface(layer: layer, width: pixelWidth, height: pixelHeight) else { return }

        let clearRGB = buildFrame(frame: frame, context: context)
        quads.withUnsafeBufferPointer { quadBuf in
            batches.withUnsafeBufferPointer { batchBuf in
                let quadsPtr = quadBuf.baseAddress.map { UInt(bitPattern: $0) } ?? 0
                let batchesPtr = batchBuf.baseAddress.map { UInt(bitPattern: $0) } ?? 0
                _ = terminalGpuPresent(
                    gpuHandle,
                    clearRGB,
                    quadsPtr,
                    UInt(quadBuf.count),
                    batchesPtr,
                    UInt(batchBuf.count)
                )
            }
        }
    }

    /// Gives back the layer's window-sized buffers. The next `render` makes them again.
    func releaseBuffers() {
        guard gpuHandle != 0, !isHeadlessHandle else { return }
        _ = terminalGpuResize(gpuHandle, 1, 1)
    }

    func image(frame: LingXiaTerminalGPUFrame, context: LingXiaTerminalRenderContext) -> CGImage? {
        let pixelWidth = UInt32(max(1, Int((context.viewSize.width * context.scale).rounded())))
        let pixelHeight = UInt32(max(1, Int((context.viewSize.height * context.scale).rounded())))
        guard ensureOffscreenHandle() else { return nil }

        let clearRGB = buildFrame(frame: frame, context: context)
        let capture: TerminalGpuCaptureView = quads.withUnsafeBufferPointer { quadBuf in
            batches.withUnsafeBufferPointer { batchBuf in
                let quadsPtr = quadBuf.baseAddress.map { UInt(bitPattern: $0) } ?? 0
                let batchesPtr = batchBuf.baseAddress.map { UInt(bitPattern: $0) } ?? 0
                return terminalGpuCaptureBGRA(
                    gpuHandle,
                    pixelWidth,
                    pixelHeight,
                    clearRGB,
                    quadsPtr,
                    UInt(quadBuf.count),
                    batchesPtr,
                    UInt(batchBuf.count)
                )
            }
        }
        guard capture.ok, capture.ptr != 0, capture.len > 0, capture.width > 0, capture.height > 0 else {
            return nil
        }
        let raw = UnsafeRawPointer(bitPattern: capture.ptr)!
        let data = Data(bytes: raw, count: Int(capture.len))
        guard let provider = CGDataProvider(data: data as CFData) else { return nil }
        return CGImage(
            width: Int(capture.width),
            height: Int(capture.height),
            bitsPerComponent: 8,
            bitsPerPixel: 32,
            bytesPerRow: Int(capture.width) * 4,
            space: lxTerminalSRGB,
            bitmapInfo: CGBitmapInfo(
                rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue
                    | CGBitmapInfo.byteOrder32Little.rawValue
            ),
            provider: provider,
            decode: nil,
            shouldInterpolate: false,
            intent: .defaultIntent
        )
    }

    // MARK: Surface & Atlas lifecycle

    private func ensureOffscreenHandle() -> Bool {
        if gpuHandle != 0 { return true }
        let created = terminalGpuCreateHeadless()
        guard created != 0 else { return false }
        gpuHandle = created
        isHeadlessHandle = true
        refreshSolidUV()
        syncImages()
        return true
    }

    private func ensureSurface(layer: CAMetalLayer, width: UInt32, height: UInt32) -> Bool {
        if gpuHandle == 0 || isHeadlessHandle || boundLayer !== layer {
            if gpuHandle != 0 {
                terminalGpuDestroy(gpuHandle)
                gpuHandle = 0
                isHeadlessHandle = false
                uploadedImages.removeAll()
                glyphCache.removeAll(keepingCapacity: true)
                spriteCache.removeAll(keepingCapacity: true)
                atlasKey = ""
            }
            let ptr = UInt(bitPattern: Unmanaged.passUnretained(layer).toOpaque())
            let created = terminalGpuCreateMetal(ptr, width, height)
            guard created != 0 else { return false }
            gpuHandle = created
            isHeadlessHandle = false
            boundLayer = layer
            refreshSolidUV()
            syncImages()
            return true
        }
        _ = terminalGpuResize(gpuHandle, width, height)
        return true
    }

    private func refreshSolidUV() {
        let info = terminalGpuSolidUV(gpuHandle)
        solidUV = SIMD4<Float>(info.u0, info.v0, info.u1, info.v1)
    }

    private func ensureAtlas(context: LingXiaTerminalRenderContext) {
        let key = "\(context.font.fontName)|\(context.font.pointSize)|\(context.cellSize)|\(context.scale)|\(context.baseline)"
        if key != atlasKey {
            terminalGpuResetAtlas(gpuHandle)
            glyphCache.removeAll(keepingCapacity: true)
            spriteCache.removeAll(keepingCapacity: true)
            refreshSolidUV()
            shaper.reset(
                regular: LingXiaTerminalFont.withCascade(context.font),
                bold: LingXiaTerminalFont.variant(of: context.font, traits: .boldFontMask),
                italic: LingXiaTerminalFont.variant(of: context.font, traits: .italicFontMask),
                boldItalic: LingXiaTerminalFont.variant(of: context.font, traits: [.boldFontMask, .italicFontMask])
            )
            atlasKey = key
        } else if terminalGpuPrepareFrame(gpuHandle) {
            glyphCache.removeAll(keepingCapacity: true)
            spriteCache.removeAll(keepingCapacity: true)
            refreshSolidUV()
        }
    }

    private func syncImages() {
        // Most changes only move images, or add one to many.
        for (id, old) in uploadedImages where pendingImages[id] !== old.source {
            terminalGpuRemoveTexture(gpuHandle, old.textureId)
            uploadedImages.removeValue(forKey: id)
        }
        for (id, cgImage) in pendingImages where uploadedImages[id] == nil {
            let width = cgImage.width
            let height = cgImage.height
            guard width > 0, height > 0 else { continue }
            let bytesPerRow = width * 4
            var pixels = [UInt8](repeating: 0, count: bytesPerRow * height)
            let drawn = pixels.withUnsafeMutableBytes { raw -> Bool in
                guard let ctx = CGContext(
                    data: raw.baseAddress,
                    width: width,
                    height: height,
                    bitsPerComponent: 8,
                    bytesPerRow: bytesPerRow,
                    space: lxTerminalSRGB,
                    bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue
                        | CGBitmapInfo.byteOrder32Little.rawValue
                ) else { return false }
                ctx.draw(cgImage, in: CGRect(x: 0, y: 0, width: width, height: height))
                return true
            }
            guard drawn else { continue }
            let textureId = pixels.withUnsafeBufferPointer { buf in
                terminalGpuUploadTexture(gpuHandle, UInt32(width), UInt32(height), buf, true)
            }
            if textureId != 0 {
                uploadedImages[id] = UploadedImage(
                    textureId: textureId, source: cgImage, width: width, height: height
                )
            }
        }
    }

    // MARK: Frame building

    private func buildFrame(
        frame: LingXiaTerminalGPUFrame,
        context: LingXiaTerminalRenderContext
    ) -> UInt32 {
        ensureAtlas(context: context)
        missedGlyphs = false
        quads.removeAll(keepingCapacity: true)
        batches.removeAll(keepingCapacity: true)

        let defaultBgLinear = Self.linearRGBA(frame.defaultBackground, fallbackAlpha: 1)
        let defaultFgLinear = Self.linearRGBA(frame.defaultForeground, fallbackAlpha: 1)

        appendBackgrounds(frame: frame, context: context, defaultForeground: defaultFgLinear)
        appendSearchHighlights(context: context)
        appendSelection(context: context)
        let backgroundEnd = quads.count
        if backgroundEnd > 0 {
            batches.append(LingXiaTerminalDrawBatch(
                start: 0,
                end: UInt32(backgroundEnd),
                textureId: 0,
                linear: 0
            ))
        }

        appendImages(context.images.filter { $0.zIndex < 0 }, scale: context.scale)

        let fgStart = quads.count
        appendGlyphs(
            frame: frame,
            context: context,
            defaultForeground: defaultFgLinear,
            defaultBackground: defaultBgLinear
        )
        appendLink(context: context, color: defaultFgLinear)
        appendCursor(frame: frame, context: context, defaultBackground: defaultBgLinear)
        appendMarkedText(context: context)
        appendMarks(frame: frame, context: context)
        let scrollbar = quads.count
        appendScrollbar(frame: frame, context: context)
        let scrollbarEnd = quads.count
        if quads.count > fgStart {
            batches.append(LingXiaTerminalDrawBatch(
                start: UInt32(fgStart),
                end: UInt32(quads.count),
                textureId: 0,
                linear: 0
            ))
        }

        appendImages(context.images.filter { $0.zIndex >= 0 }, scale: context.scale)
        // Grid content is laid out from the origin; the scrollbar already hugs the view edge.
        let pad = Float((context.inset * context.scale).rounded())
        if pad > 0 {
            for index in quads.indices where !(scrollbar..<scrollbarEnd).contains(index) {
                quads[index].rect.x += pad
                quads[index].rect.y += pad
            }
        }
        return frame.defaultBackground >> 8
    }

    private func appendImages(_ placements: [LingXiaTerminalRenderImagePlacement], scale: CGFloat) {
        let s = Float(scale)
        for placement in placements {
            guard let uploaded = uploadedImages[placement.imageID],
                  placement.rect.width > 0, placement.rect.height > 0 else { continue }
            let texW = CGFloat(uploaded.width)
            let texH = CGFloat(uploaded.height)
            let src = placement.source.intersection(CGRect(x: 0, y: 0, width: texW, height: texH))
            guard !src.isEmpty else { continue }
            let start = UInt32(quads.count)
            quads.append(LingXiaTerminalQuad(
                rect: SIMD4<Float>(
                    Float(placement.rect.minX) * s,
                    Float(placement.rect.minY) * s,
                    Float(placement.rect.width) * s,
                    Float(placement.rect.height) * s
                ),
                color: SIMD4<Float>(1, 1, 1, 1),
                uv: SIMD4<Float>(
                    Float(src.minX / texW),
                    Float(src.minY / texH),
                    Float(src.maxX / texW),
                    Float(src.maxY / texH)
                ),
                params: SIMD4<Float>(1, 0, 0, 0)
            ))
            batches.append(LingXiaTerminalDrawBatch(
                start: start,
                end: start + 1,
                textureId: uploaded.textureId,
                linear: 1
            ))
        }
    }

    private func appendBackgrounds(
        frame: LingXiaTerminalGPUFrame,
        context: LingXiaTerminalRenderContext,
        defaultForeground: SIMD4<Float>
    ) {
        for row in 0..<frame.rows {
            var col = 0
            while col < frame.cols {
                guard let cell = frame.cell(row: row, col: col) else { break }
                let span = max(Int(cell.columns), 1)
                let inverse = cell.attrs & LingXiaTerminalAttr.inverse != 0
                let hasBackground = (cell.bg & 0xFF) != 0
                if inverse || hasBackground {
                    let color = inverse
                        ? (cell.fg & 0xFF) != 0 ? Self.linearRGBA(cell.fg, fallbackAlpha: 1) : defaultForeground
                        : Self.linearRGBA(cell.bg, fallbackAlpha: 1)
                    quads.append(solid(
                        rect: Self.cellRect(row: row, col: col, span: span, context: context),
                        color: color,
                        scale: context.scale
                    ))
                }
                col += span
            }
        }
    }

    private func appendSelection(context: LingXiaTerminalRenderContext) {
        guard !context.selection.isEmpty else { return }
        let color = Self.linearColor(context.selectionColor)
        for span in context.selection where span.endCol > span.startCol {
            let rect = Self.cellRect(
                row: span.row,
                col: span.startCol,
                span: span.endCol - span.startCol,
                context: context
            )
            quads.append(solid(rect: rect, color: color, scale: context.scale))
        }
    }

    /// In the margin, beside the prompts.
    private func appendMarks(frame: LingXiaTerminalGPUFrame, context: LingXiaTerminalRenderContext) {
        let width: CGFloat = 3
        for mark in frame.marks {
            let row = Self.cellRect(row: mark.row, col: 0, span: 1, context: context)
            let height = (row.height * 0.6).rounded()
            quads.append(solid(
                rect: CGRect(
                    x: -((context.inset + width) / 2).rounded(),
                    y: row.minY + ((row.height - height) / 2).rounded(.down),
                    width: width,
                    height: height
                ),
                color: Self.linearRGBA(mark.color, fallbackAlpha: 1),
                scale: context.scale
            ))
        }
    }

    private func appendLink(context: LingXiaTerminalRenderContext, color: SIMD4<Float>) {
        for span in context.linkSpans where span.endCol > span.startCol {
            let rect = Self.cellRect(
                row: span.row,
                col: span.startCol,
                span: span.endCol - span.startCol,
                context: context
            )
            quads.append(contentsOf: underlineQuads(style: 1, rect: rect, context: context, color: color))
        }
    }

    private func appendSearchHighlights(context: LingXiaTerminalRenderContext) {
        for span in context.searchHighlights where span.endCol > span.startCol {
            let base = span.active ? NSColor.systemOrange : NSColor.systemYellow
            let color = Self.linearColor(base.withAlphaComponent(span.active ? 0.52 : 0.25))
            let rect = Self.cellRect(
                row: span.row,
                col: span.startCol,
                span: span.endCol - span.startCol,
                context: context
            )
            quads.append(solid(rect: rect, color: color, scale: context.scale))
        }
    }

    private func appendGlyphs(
        frame: LingXiaTerminalGPUFrame,
        context: LingXiaTerminalRenderContext,
        defaultForeground: SIMD4<Float>,
        defaultBackground: SIMD4<Float>
    ) {
        var runText = ""
        var runColumns: [Int] = []
        var runStyle: UInt8 = 0
        var runColor = SIMD4<Float>()
        var runBackground = SIMD4<Float>()
        var runOpen = false

        func flushRun(row: Int) {
            defer {
                runText.removeAll(keepingCapacity: true)
                runColumns.removeAll(keepingCapacity: true)
                runOpen = false
            }
            guard runOpen, !runText.isEmpty else { return }
            let exponent = Self.coverageExponent(text: runColor, background: runBackground)
            for shaped in shaper.shape(
                text: runText,
                columns: runColumns,
                style: runStyle,
                ligatures: context.ligatures
            ) {
                guard let sprite = lookupOrRasterizeGlyph(
                    shaped,
                    context: context
                ) else { continue }
                let span = max(Int(frame.cell(row: row, col: shaped.column)?.columns ?? 1), 1)
                let cell = Self.cellRect(row: row, col: shaped.column, span: span, context: context)
                let inset = shaped.centering(in: cell, span: span)
                appendSprite(
                    sprite,
                    penPx: CGPoint(
                        x: ((cell.minX + inset + shaped.offset.x) * context.scale).rounded(),
                        y: ((cell.minY + context.baselineFromTop - shaped.offset.y) * context.scale).rounded()
                    ),
                    color: runColor,
                    exponent: exponent
                )
            }
        }

        for row in 0..<frame.rows {
            var col = 0
            while col < frame.cols {
                guard let cell = frame.cell(row: row, col: col) else { break }
                let span = max(Int(cell.columns), 1)
                defer { col += span }

                if cell.textLen == 0 || cell.attrs & LingXiaTerminalAttr.hidden != 0 {
                    flushRun(row: row)
                    continue
                }
                if frame.isImagePlaceholder(cell) {
                    flushRun(row: row)
                    continue
                }

                let inverse = cell.attrs & LingXiaTerminalAttr.inverse != 0
                var color = inverse
                    ? (cell.bg & 0xFF) != 0 ? Self.linearRGBA(cell.bg, fallbackAlpha: 1) : defaultBackground
                    : (cell.fg & 0xFF) != 0 ? Self.linearRGBA(cell.fg, fallbackAlpha: 1) : defaultForeground
                if cell.attrs & LingXiaTerminalAttr.dim != 0 {
                    color = Self.scaleAlpha(color, Float(context.dimOpacity))
                }
                var background = inverse
                    ? (cell.fg & 0xFF) != 0 ? Self.linearRGBA(cell.fg, fallbackAlpha: 1) : defaultForeground
                    : (cell.bg & 0xFF) != 0 ? Self.linearRGBA(cell.bg, fallbackAlpha: 1) : defaultBackground
                if Self.isSelected(row: row, col: col, span: span, context: context) {
                    color = Self.linearColor(context.selectionForegroundColor)
                    background = Self.linearColor(context.selectionColor)
                }

                let cluster = frame.clusterString(cell)
                if Self.proceduralScalar(cluster) != nil {
                    flushRun(row: row)
                    let rect = Self.cellRect(row: row, col: col, span: span, context: context)
                    if appendProcedural(cluster, at: rect, span: span, color: color, context: context) {
                        continue
                    }
                }

                let style = Self.faceStyle(cell)
                if runOpen, style != runStyle || color != runColor || background != runBackground {
                    flushRun(row: row)
                }
                if !runOpen {
                    runStyle = style
                    runColor = color
                    runBackground = background
                    runOpen = true
                }
                runText += cluster
                runColumns.append(contentsOf: repeatElement(col, count: cluster.utf16.count))
            }
            flushRun(row: row)
        }

        appendDecorations(
            frame: frame,
            context: context,
            defaultForeground: defaultForeground,
            defaultBackground: defaultBackground
        )
    }

    private static func faceStyle(_ cell: LingXiaTerminalFrameCell) -> UInt8 {
        var style: UInt8 = 0
        if cell.attrs & LingXiaTerminalAttr.bold != 0 { style |= 1 }
        if cell.attrs & LingXiaTerminalAttr.italic != 0 { style |= 2 }
        return style
    }

    /// The scalar of a cluster the shared pipeline draws from the cell's geometry.
    private static func proceduralScalar(_ cluster: String) -> UInt32? {
        guard let scalar = cluster.unicodeScalars.first?.value,
              cluster.unicodeScalars.count == 1,
              terminalGpuSpriteHandles(scalar) else { return nil }
        return scalar
    }

    /// Draw box, block and powerline characters to the cell; `false` leaves them to the font.
    private func appendProcedural(
        _ cluster: String,
        at rect: CGRect,
        span: Int,
        color: SIMD4<Float>,
        context: LingXiaTerminalRenderContext
    ) -> Bool {
        guard let scalar = Self.proceduralScalar(cluster) else { return false }
        let cols = UInt8(min(max(span, 1), 8))
        let key = SpriteCacheKey(scalar: scalar, columns: cols)
        let sprite: TerminalGpuSpriteInfo
        if let cached = spriteCache[key] {
            sprite = cached
        } else {
            sprite = terminalGpuSprite(
                gpuHandle,
                scalar,
                cols,
                Float(context.cellSize.width * context.scale),
                Float(context.cellSize.height * context.scale),
                Float(context.baselineFromTop * context.scale)
            )
            guard sprite.status == 1 else {
                missedGlyphs = missedGlyphs || sprite.status == 0
                return false
            }
            spriteCache[key] = sprite
        }
        appendSprite(
            sprite,
            penPx: CGPoint(
                x: (rect.minX * context.scale).rounded(),
                y: ((rect.minY + context.baselineFromTop) * context.scale).rounded()
            ),
            color: color,
            exponent: 0
        )
        return true
    }

    private func lookupOrRasterizeGlyph(
        _ shaped: LingXiaTerminalShapedGlyph,
        context: LingXiaTerminalRenderContext
    ) -> TerminalGpuSpriteInfo? {
        let glyph = shaped.glyph
        let font = shaped.font
        // The slant of a synthesized italic is not reliably part of the font's hash.
        let slant = Double(CTFontGetMatrix(font).c).bitPattern
        let fontHash = UInt64(CFHash(font)) ^ slant
        let cacheKey = GlyphCacheKey(fontHash: fontHash, glyph: glyph)
        if let local = glyphCache[cacheKey] {
            switch local {
            case .empty: return nil
            case .sprite(let sprite): return sprite
            }
        }

        var subject = glyph
        var ink = CGRect.zero
        CTFontGetBoundingRectsForGlyphs(font, .default, &subject, &ink, 1)
        guard ink.width > 0, ink.height > 0, !ink.isNull, !ink.isInfinite else {
            glyphCache[cacheKey] = .empty
            return nil
        }

        var factor: CGFloat = 1
        let box = CGSize(width: context.cellSize.width * 2, height: context.cellSize.height)
        // Only fallbacks are fitted: a ligature in the configured face legitimately inks 3+ cells.
        if !shaped.primary, ink.height > box.height || ink.width > box.width {
            factor = min(box.height / ink.height, box.width / ink.width)
        }

        let scale = context.scale
        let padPixels = (2.0 * scale).rounded()
        let unit = factor * scale
        // The pen sits on a whole pixel of the bitmap, so every glyph lands on the same baseline;
        // hanging it from the ink's own edge would shift each one by its rounding remainder.
        let penX = (padPixels - ink.minX * unit).rounded(.up)
        let penY = (padPixels - ink.minY * unit).rounded(.up)
        let pixelWidth = Int(penX + (ink.maxX * unit).rounded(.up) + padPixels)
        let pixelHeight = Int(penY + (ink.maxY * unit).rounded(.up) + padPixels)
        guard pixelWidth > 0, pixelHeight > 0 else {
            glyphCache[cacheKey] = .empty
            return nil
        }

        let bytesPerRow = pixelWidth * 4
        var pixels = [UInt8](repeating: 0, count: bytesPerRow * pixelHeight)
        let drawn = pixels.withUnsafeMutableBytes { raw -> Bool in
            guard let cg = CGContext(
                data: raw.baseAddress,
                width: pixelWidth,
                height: pixelHeight,
                bitsPerComponent: 8,
                bytesPerRow: bytesPerRow,
                space: lxTerminalSRGB,
                bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue
                    | CGBitmapInfo.byteOrder32Little.rawValue
            ) else { return false }
            cg.translateBy(x: penX, y: penY)
            cg.scaleBy(x: unit, y: unit)
            cg.setAllowsAntialiasing(true)
            cg.setShouldAntialias(true)
            cg.setShouldSmoothFonts(false)
            cg.setAllowsFontSubpixelPositioning(false)
            cg.setShouldSubpixelPositionFonts(false)
            cg.setShouldSubpixelQuantizeFonts(true)
            cg.setFillColor(CGColor(gray: 1, alpha: 1))
            var position = CGPoint.zero
            CTFontDrawGlyphs(font, &subject, &position, 1, cg)
            return true
        }
        guard drawn else { return nil }

        let leftPx = -Int32(penX)
        let topPx = Int32(penY) - Int32(pixelHeight)
        // Per glyph: a color font may also carry plain ones, which come out in the white fill
        // and must still take the text color.
        let isColor = CTFontGetSymbolicTraits(font).contains(.traitColorGlyphs)
            && stride(from: 0, to: pixels.count, by: 4).contains { index in
                let alpha = pixels[index + 3]
                return pixels[index] != alpha || pixels[index + 1] != alpha || pixels[index + 2] != alpha
            }
        let inserted = pixels.withUnsafeBufferPointer { buf in
            terminalGpuInsertGlyph(
                gpuHandle,
                fontHash,
                glyph,
                UInt32(pixelWidth),
                UInt32(pixelHeight),
                leftPx,
                topPx,
                isColor,
                buf
            )
        }
        if inserted.status == 1 {
            glyphCache[cacheKey] = .sprite(inserted)
            return inserted
        }
        missedGlyphs = missedGlyphs || inserted.status == 0
        return nil
    }

    private func appendSprite(
        _ sprite: TerminalGpuSpriteInfo,
        penPx: CGPoint,
        color: SIMD4<Float>,
        exponent: Float
    ) {
        quads.append(LingXiaTerminalQuad(
            rect: SIMD4<Float>(
                (Float(penPx.x) + sprite.left).rounded(),
                (Float(penPx.y) + sprite.top).rounded(),
                sprite.width,
                sprite.height
            ),
            color: color,
            uv: SIMD4<Float>(sprite.u0, sprite.v0, sprite.u1, sprite.v1),
            // 2 = premultiplied-sRGB color glyph in Bgra8Unorm atlas; 0 = coverage glyph.
            params: SIMD4<Float>(sprite.colored ? 2 : 0, sprite.colored ? 0 : exponent, 0, 0)
        ))
    }

    private func appendDecorations(
        frame: LingXiaTerminalGPUFrame,
        context: LingXiaTerminalRenderContext,
        defaultForeground: SIMD4<Float>,
        defaultBackground: SIMD4<Float>
    ) {
        for row in 0..<frame.rows {
            var col = 0
            while col < frame.cols {
                guard let cell = frame.cell(row: row, col: col) else { break }
                let span = max(Int(cell.columns), 1)
                defer { col += span }
                let decorated = cell.underline != 0 || cell.attrs & LingXiaTerminalAttr.strike != 0
                guard decorated, !frame.isImagePlaceholder(cell) else { continue }

                let inverse = cell.attrs & LingXiaTerminalAttr.inverse != 0
                var color = inverse
                    ? (cell.bg & 0xFF) != 0 ? Self.linearRGBA(cell.bg, fallbackAlpha: 1) : defaultBackground
                    : (cell.fg & 0xFF) != 0 ? Self.linearRGBA(cell.fg, fallbackAlpha: 1) : defaultForeground
                if cell.attrs & LingXiaTerminalAttr.dim != 0 {
                    color = Self.scaleAlpha(color, Float(context.dimOpacity))
                }
                if Self.isSelected(row: row, col: col, span: span, context: context) {
                    color = Self.linearColor(context.selectionForegroundColor)
                }
                let rect = Self.cellRect(row: row, col: col, span: span, context: context)
                if cell.underline != 0 {
                    let underlineColor = (cell.underlineColor & 0xFF) != 0
                        ? Self.linearRGBA(cell.underlineColor, fallbackAlpha: 1)
                        : color
                    quads.append(contentsOf: underlineQuads(
                        style: cell.underline,
                        rect: rect,
                        context: context,
                        color: underlineColor
                    ))
                }
                if cell.attrs & LingXiaTerminalAttr.strike != 0 {
                    let thickness = context.stroke(14)
                    quads.append(solid(
                        rect: CGRect(
                            x: rect.minX,
                            y: rect.minY + context.baselineFromTop * 0.62,
                            width: rect.width,
                            height: thickness
                        ),
                        color: color,
                        scale: context.scale
                    ))
                }
            }
        }
    }

    private func underlineQuads(
        style: UInt8,
        rect: CGRect,
        context: LingXiaTerminalRenderContext,
        color: SIMD4<Float>
    ) -> [LingXiaTerminalQuad] {
        let thickness = context.stroke(14)
        let y = rect.minY + context.baselineFromTop + thickness
        switch style {
        case 2:
            return [
                solid(rect: CGRect(x: rect.minX, y: y, width: rect.width, height: thickness), color: color, scale: context.scale),
                solid(rect: CGRect(x: rect.minX, y: y + thickness * 2, width: rect.width, height: thickness), color: color, scale: context.scale),
            ]
        case 3:
            // One wave per column, a quad per pixel column, so it joins up across cells.
            let pixel = 1 / context.scale
            let middle = min(y + thickness, rect.maxY - thickness * 2)
            return stride(from: rect.minX, to: rect.maxX - pixel / 2, by: pixel).map { x in
                let phase = (x + pixel / 2) / context.cellSize.width * 2 * .pi
                return solid(
                    rect: CGRect(x: x, y: middle + sin(phase) * thickness, width: pixel, height: thickness),
                    color: color,
                    scale: context.scale
                )
            }
        case 4, 5:
            let step = style == 4 ? thickness * 2 : thickness * 4
            var dashes: [LingXiaTerminalQuad] = []
            var x = rect.minX
            while x < rect.maxX {
                let width = min(step, rect.maxX - x)
                dashes.append(solid(rect: CGRect(x: x, y: y, width: width, height: thickness), color: color, scale: context.scale))
                x += step * 2
            }
            return dashes
        default:
            return [solid(rect: CGRect(x: rect.minX, y: y, width: rect.width, height: thickness), color: color, scale: context.scale)]
        }
    }

    private func appendCursor(
        frame: LingXiaTerminalGPUFrame,
        context: LingXiaTerminalRenderContext,
        defaultBackground: SIMD4<Float>
    ) {
        guard context.drawCursor, frame.cursorVisible else { return }
        let span = max(Int(frame.cell(row: frame.cursorRow, col: frame.cursorCol)?.columns ?? 1), 1)
        let rect = Self.cellRect(row: frame.cursorRow, col: frame.cursorCol, span: span, context: context)
        let color = frame.cursorColor == 0
            ? Self.linearColor(context.cursorColor) : Self.linearRGBA(frame.cursorColor, fallbackAlpha: 1)
        let thickness = context.stroke(12)
        switch context.focused ? frame.cursorStyle : 3 {
        case 1:
            quads.append(solid(rect: CGRect(x: rect.minX, y: rect.minY, width: thickness, height: rect.height), color: color, scale: context.scale))
        case 2:
            quads.append(solid(rect: CGRect(x: rect.minX, y: rect.maxY - thickness, width: rect.width, height: thickness), color: color, scale: context.scale))
        case 3:
            quads.append(solid(rect: CGRect(x: rect.minX, y: rect.minY, width: rect.width, height: thickness), color: color, scale: context.scale))
            quads.append(solid(rect: CGRect(x: rect.minX, y: rect.maxY - thickness, width: rect.width, height: thickness), color: color, scale: context.scale))
            quads.append(solid(rect: CGRect(x: rect.minX, y: rect.minY, width: thickness, height: rect.height), color: color, scale: context.scale))
            quads.append(solid(rect: CGRect(x: rect.maxX - thickness, y: rect.minY, width: thickness, height: rect.height), color: color, scale: context.scale))
        default:
            quads.append(solid(rect: rect, color: color, scale: context.scale))
            if let cell = frame.cell(row: frame.cursorRow, col: frame.cursorCol), cell.textLen > 0,
               cell.attrs & LingXiaTerminalAttr.hidden == 0, !frame.isImagePlaceholder(cell) {
                let cluster = frame.clusterString(cell)
                if !appendProcedural(cluster, at: rect, span: span, color: defaultBackground, context: context) {
                    appendText(
                        cluster,
                        at: rect,
                        color: defaultBackground,
                        style: Self.faceStyle(cell),
                        exponent: Self.coverageExponent(text: defaultBackground, background: color),
                        context: context
                    )
                }
            }
        }
    }

    private func appendText(
        _ text: String,
        at rect: CGRect,
        color: SIMD4<Float>,
        style: UInt8 = 0,
        exponent: Float = 0,
        context: LingXiaTerminalRenderContext
    ) {
        guard !text.isEmpty else { return }
        let columns = Array(repeating: 0, count: text.utf16.count)
        for shaped in shaper.shape(text: text, columns: columns, style: style, ligatures: false) {
            guard let sprite = lookupOrRasterizeGlyph(shaped, context: context) else {
                continue
            }
            let inset = shaped.centering(in: rect, span: Int((rect.width / context.cellSize.width).rounded()))
            appendSprite(
                sprite,
                penPx: CGPoint(
                    x: ((rect.minX + inset + shaped.offset.x) * context.scale).rounded(),
                    y: ((rect.minY + context.baselineFromTop - shaped.offset.y) * context.scale).rounded()
                ),
                color: color,
                exponent: exponent
            )
        }
    }

    private func appendMarkedText(context: LingXiaTerminalRenderContext) {
        guard let marked = context.markedText, !marked.isEmpty else { return }
        let color = Self.linearColor(context.markedTextColor)
        let bg = Self.linearColor(context.markedTextBackground)
        let cols = Int((context.viewSize.width - 2 * context.inset) / context.cellSize.width)
        let rows = Int((context.viewSize.height - 2 * context.inset) / context.cellSize.height)
        var col = context.markedTextOrigin.col
        var row = context.markedTextOrigin.row
        let placed = marked.map { character in
            let columns = LingXiaTerminalCellWidth.columns(of: character)
            if col > 0, col + columns > cols {
                col = 0
                row += 1
            }
            defer { col += columns }
            return (cluster: String(character), row: row, col: col, columns: columns)
        }
        // At the bottom of the screen the text grows upwards, so that its end stays in view.
        let lift = max(0, row - max(0, rows - 1))
        let thickness = context.stroke(14)
        for (cluster, row, col, columns) in placed where row >= lift {
            let rect = Self.cellRect(row: row - lift, col: col, span: columns, context: context)
            quads.append(solid(rect: rect, color: bg, scale: context.scale))
            appendText(cluster, at: rect, color: color, context: context)
            quads.append(solid(
                rect: CGRect(x: rect.minX, y: rect.maxY - thickness, width: rect.width, height: thickness),
                color: color,
                scale: context.scale
            ))
        }
    }

    private func appendScrollbar(frame: LingXiaTerminalGPUFrame, context: LingXiaTerminalRenderContext) {
        guard frame.scrollbarTotal > UInt64(frame.rows), frame.scrollbarLen > 0 else { return }
        let width: CGFloat = 4
        let total = CGFloat(frame.scrollbarTotal)
        let height = max(context.viewSize.height * CGFloat(frame.scrollbarLen) / total, 24)
        let travel = max(context.viewSize.height - height, 0)
        let progress = total > CGFloat(frame.scrollbarLen)
            ? CGFloat(frame.scrollbarOffset) / (total - CGFloat(frame.scrollbarLen))
            : 0
        quads.append(solid(
            rect: CGRect(
                x: context.viewSize.width - width - 2,
                y: travel * min(max(progress, 0), 1),
                width: width,
                height: height
            ),
            color: Self.linearColor(context.scrollbarColor),
            scale: context.scale
        ))
    }

    // MARK: Geometry & color helpers

    private func solid(rect: CGRect, color: SIMD4<Float>, scale: CGFloat) -> LingXiaTerminalQuad {
        let s = Float(scale)
        return LingXiaTerminalQuad(
            rect: SIMD4<Float>(
                (Float(rect.minX) * s).rounded(),
                (Float(rect.minY) * s).rounded(),
                max((Float(rect.width) * s).rounded(), 1),
                max((Float(rect.height) * s).rounded(), 1)
            ),
            color: color,
            uv: solidUV,
            params: SIMD4<Float>(0, 0, 0, 0)
        )
    }

    private static func isSelected(
        row: Int,
        col: Int,
        span: Int,
        context: LingXiaTerminalRenderContext
    ) -> Bool {
        context.selection.contains {
            $0.row == row && col < $0.endCol && col + span > $0.startCol
        }
    }

    private static func cellRect(
        row: Int,
        col: Int,
        span: Int,
        context: LingXiaTerminalRenderContext
    ) -> CGRect {
        let scale = context.scale
        let left = snap(CGFloat(col) * context.cellSize.width, scale)
        let right = snap(CGFloat(col + max(span, 1)) * context.cellSize.width, scale)
        let top = snap(CGFloat(row) * context.cellSize.height, scale)
        let bottom = snap(CGFloat(row + 1) * context.cellSize.height, scale)
        return CGRect(x: left, y: top, width: right - left, height: bottom - top)
    }

    private static func snap(_ value: CGFloat, _ scale: CGFloat) -> CGFloat {
        (value * scale).rounded() / scale
    }

    /// The target blends in linear light, which already fattens light-on-dark edges and thins
    /// dark-on-light ones; the exponent leans the other way (> 1 thins).
    private static func coverageExponent(text: SIMD4<Float>, background: SIMD4<Float>) -> Float {
        luminance(text) >= luminance(background) ? 1.15 : 1 / 1.15
    }

    /// Of the straight color: dimming scales the premultiplied channels, not the hue's lightness.
    private static func luminance(_ color: SIMD4<Float>) -> Float {
        guard color.w > 0 else { return 0 }
        return (0.2126 * color.x + 0.7152 * color.y + 0.0722 * color.z) / color.w
    }

    private static func srgbChannelToLinear(_ v: Float) -> Float {
        v <= 0.04045 ? (v / 12.92) : pow((v + 0.055) / 1.055, 2.4)
    }

    private static func scaleAlpha(_ color: SIMD4<Float>, _ factor: Float) -> SIMD4<Float> {
        SIMD4<Float>(color.x * factor, color.y * factor, color.z * factor, color.w * factor)
    }

    private static func linearRGBA(_ rgba: UInt32, fallbackAlpha: Float) -> SIMD4<Float> {
        let rawAlpha = Float(rgba & 0xFF) / 255
        let a = rawAlpha == 0 ? fallbackAlpha : rawAlpha
        let r = srgbChannelToLinear(Float((rgba >> 24) & 0xFF) / 255) * a
        let g = srgbChannelToLinear(Float((rgba >> 16) & 0xFF) / 255) * a
        let b = srgbChannelToLinear(Float((rgba >> 8) & 0xFF) / 255) * a
        return SIMD4<Float>(r, g, b, a)
    }

    private static func linearColor(_ color: NSColor) -> SIMD4<Float> {
        let rgb = color.usingColorSpace(.sRGB) ?? color
        let a = Float(rgb.alphaComponent)
        let r = srgbChannelToLinear(Float(rgb.redComponent)) * a
        let g = srgbChannelToLinear(Float(rgb.greenComponent)) * a
        let b = srgbChannelToLinear(Float(rgb.blueComponent)) * a
        return SIMD4<Float>(r, g, b, a)
    }
}

extension LingXiaTerminalRenderContext {
    var baselineFromTop: CGFloat { cellSize.height - baseline }

    /// A line `1/divisor` of the cell high, in whole device pixels.
    func stroke(_ divisor: CGFloat) -> CGFloat {
        max(1, (cellSize.height * scale / divisor).rounded()) / scale
    }
}
#endif
