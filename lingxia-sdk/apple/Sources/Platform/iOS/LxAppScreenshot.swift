#if os(iOS)
import AVFoundation
import UIKit

/// Host-surface PNG for `lxdev host screenshot`.
///
/// `CALayer.render(in:)` captures WKWebView and UIImageView but skips
/// `AVPlayerLayer`. Stamp the current `AVPlayerItem` frame over each player
/// layer so a playing preview is visible without losing the rest of the UI.
enum LxAppScreenshot {
    /// The windows drawn into one image; only this needs the main thread.
    @MainActor static func image() -> UIImage? {
        let windows = captureWindows()
        guard let first = windows.first else { return nil }
        let bounds = first.windowScene?.coordinateSpace.bounds ?? first.screen.bounds
        guard bounds.width > 1, bounds.height > 1 else { return nil }

        let format = UIGraphicsImageRendererFormat()
        format.opaque = true
        format.scale = first.screen.scale
        let renderer = UIGraphicsImageRenderer(bounds: bounds, format: format)
        let image = renderer.image { ctx in
            UIColor.black.setFill()
            ctx.fill(bounds)
            for (index, window) in windows.enumerated() {
                let frame = window.convert(window.bounds, to: nil)
                ctx.cgContext.saveGState()
                ctx.cgContext.translateBy(x: frame.minX, y: frame.minY)
                if GpuPages.shows(in: window) {
                    if index > 0, let root = window.rootViewController?.view, !opaque(root) {
                        drawOverlay(window, root: root, into: ctx.cgContext)
                    } else {
                        // The on-screen snapshot includes Metal drawables, in their z-order.
                        window.drawHierarchy(in: window.bounds, afterScreenUpdates: false)
                    }
                } else {
                    window.layer.render(in: ctx.cgContext)
                }
                ctx.cgContext.restoreGState()
                overlayPlayerFrames(
                    from: window.layer,
                    into: ctx.cgContext,
                    root: window.layer,
                    windowFrame: frame
                )
            }
        }
        return image
    }

    private static func opaque(_ view: UIView) -> Bool {
        (view.backgroundColor?.cgColor.alpha ?? 0) >= 1
    }

    /// A window over others (a float) whose snapshot is opaque: paint its scrim, then its
    /// snapshot only inside its cards, so the windows under it stay visible.
    private static func drawOverlay(_ window: UIWindow, root: UIView, into context: CGContext) {
        if let scrim = root.backgroundColor {
            context.setFillColor(scrim.cgColor)
            context.fill(window.bounds)
        }
        for card in root.subviews where !card.isHidden && card.alpha > 0.01 {
            let rect = card.convert(card.bounds, to: window)
            context.saveGState()
            context.addPath(UIBezierPath(roundedRect: rect, cornerRadius: card.layer.cornerRadius).cgPath)
            context.clip()
            window.drawHierarchy(in: window.bounds, afterScreenUpdates: false)
            context.restoreGState()
        }
    }

    private static func captureWindows() -> [UIWindow] {
        var windows: [UIWindow] = []
        for scene in UIApplication.shared.connectedScenes {
            guard let windowScene = scene as? UIWindowScene else { continue }
            if scene.activationState != .foregroundActive,
               scene.activationState != .foregroundInactive {
                continue
            }
            windows.append(contentsOf: windowScene.windows)
        }
        if windows.isEmpty {
            windows = UIApplication.shared.windows
        }
        return windows
            .filter { !$0.isHidden && $0.alpha > 0.01 }
            .sorted { $0.windowLevel.rawValue < $1.windowLevel.rawValue }
    }

    private static func overlayPlayerFrames(
        from layer: CALayer,
        into context: CGContext,
        root: CALayer,
        windowFrame: CGRect
    ) {
        if let playerLayer = layer as? AVPlayerLayer {
            drawCurrentFrame(playerLayer, into: context, root: root, windowFrame: windowFrame)
        }
        for child in layer.sublayers ?? [] {
            overlayPlayerFrames(from: child, into: context, root: root, windowFrame: windowFrame)
        }
    }

    private static func drawCurrentFrame(
        _ playerLayer: AVPlayerLayer,
        into context: CGContext,
        root: CALayer,
        windowFrame: CGRect
    ) {
        guard let player = playerLayer.player, let item = player.currentItem else { return }
        guard item.status == .readyToPlay else { return }
        let time = player.currentTime()
        guard time.isValid, !time.isIndefinite else { return }

        let generator = AVAssetImageGenerator(asset: item.asset)
        generator.appliesPreferredTrackTransform = true
        generator.requestedTimeToleranceBefore = .positiveInfinity
        generator.requestedTimeToleranceAfter = .positiveInfinity
        guard let frame = try? generator.copyCGImage(at: time, actualTime: nil) else { return }

        let videoRect = playerLayer.convert(playerLayer.videoRect, to: root)
        let dest = videoRect.offsetBy(dx: windowFrame.minX, dy: windowFrame.minY)
        guard dest.width > 1, dest.height > 1 else { return }
        context.draw(frame, in: dest)
    }
}

@_cdecl("lingxia_ios_capture_app_png")
public func lingxia_ios_capture_app_png(
    outLen: UnsafeMutablePointer<Int>
) -> UnsafeMutablePointer<UInt8>? {
    let capture: @Sendable () -> UIImage? = {
        MainActor.assumeIsolated { LxAppScreenshot.image() }
    }
    let image = Thread.isMainThread ? capture() : DispatchQueue.main.sync(execute: capture)
    // Encoding a full-screen PNG takes about a second on an iPhone 11: off the main thread, the
    // page keeps presenting frames meanwhile.
    // Tokio's blocking worker has no run loop to drain UIKit's temporary pixel buffers.
    let data = autoreleasepool { image?.pngData() }
    guard let data, !data.isEmpty else {
        outLen.pointee = 0
        return nil
    }
    let pointer = UnsafeMutablePointer<UInt8>.allocate(capacity: data.count)
    data.copyBytes(to: pointer, count: data.count)
    outLen.pointee = data.count
    return pointer
}

@_cdecl("lingxia_ios_capture_app_png_free")
public func lingxia_ios_capture_app_png_free(
    ptr: UnsafeMutablePointer<UInt8>?,
    len: Int
) {
    guard let ptr, len > 0 else { return }
    ptr.deallocate()
}
#endif
