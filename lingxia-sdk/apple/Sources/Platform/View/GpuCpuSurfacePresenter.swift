import Foundation
#if os(macOS) || os(iOS)
import CoreGraphics
import IOSurface
import QuartzCore

/// Zero-copy CPU frame presenter for Apple platforms (macOS and iOS): copies premultiplied BGRA8
/// frames directly into sRGB-tagged `IOSurface`s assigned to `CALayer.contents`, with
/// triple-buffering and `IOSurfaceSetPurgeable` idle/background reclamation so off-screen,
/// backgrounded, and tray pages keep minimal physical memory footprint.
@MainActor
final class GpuCpuSurfacePresenter {
    private static let pixelFormatBGRA: UInt32 = 0x4247_5241 // 'BGRA'
    private static let maxSurfaces = 3
    private static let surfaceWaitSeconds: CFTimeInterval = 0.004
    /// Off-screen surfaces become purgeable after 100 ms idle (longer than a frame, shorter than
    /// a caret blink); the spare surface becomes purgeable after 2 s idle.
    private static let purgeableIdleSeconds: CFTimeInterval = 0.1
    private static let spareIdleSeconds: CFTimeInterval = 2.0

    @MainActor
    private final class SurfaceSlot {
        let surface: IOSurfaceRef
        let bytesPerRow: Int
        var purgeable = false

        init?(width: Int, height: Int) {
            let props: [CFString: Any] = [
                kIOSurfaceWidth: width,
                kIOSurfaceHeight: height,
                kIOSurfaceBytesPerElement: 4,
                kIOSurfacePixelFormat: GpuCpuSurfacePresenter.pixelFormatBGRA,
            ]
            guard let surface = IOSurfaceCreate(props as CFDictionary) else { return nil }
            // Tag as sRGB so wide-gamut (Display P3) Apple displays do not oversaturate CPU frames.
            IOSurfaceSetValue(surface, kIOSurfaceColorSpace, CGColorSpace.sRGB)
            self.surface = surface
            self.bytesPerRow = IOSurfaceGetBytesPerRow(surface)
        }

        var isInUse: Bool {
            IOSurfaceIsInUse(surface)
        }

        /// Returns `true` if the OS reclaimed the surface's backing pages while purgeable.
        @discardableResult
        func setPurgeable(_ purgeable: Bool) -> Bool {
            if self.purgeable == purgeable { return false }
            let state: UInt32 = purgeable ? IOSurfacePurgeabilityState.purgeableVolatile.rawValue : 0
            var oldState: UInt32 = 0
            IOSurfaceSetPurgeable(surface, state, &oldState)
            self.purgeable = purgeable
            return !purgeable && oldState == IOSurfacePurgeabilityState.purgeableEmpty.rawValue
        }
    }

    private var surfaces: [SurfaceSlot] = []
    private var width = 0
    private var height = 0
    private var nextIndex = 0
    private var shownIndex: Int?
    private var spareIndex: Int?
    private var idleSince: CFTimeInterval?
    private var idleWork: DispatchWorkItem?
    private(set) var hasPresented = false

    /// `pixels` must be premultiplied BGRA8 (`width * height * 4` bytes).
    func present(
        pixels: UnsafeRawPointer,
        length: Int,
        width: Int,
        height: Int,
        on layer: CALayer
    ) -> Bool {
        guard width > 0, height > 0, length == width * height * 4 else { return false }
        if width != self.width || height != self.height {
            self.width = width
            self.height = height
            surfaces.removeAll()
            nextIndex = 0
            shownIndex = nil
            spareIndex = nil
        }

        guard let index = acquireSurface() else { return false }
        let slot = surfaces[index]
        slot.setPurgeable(false)

        guard IOSurfaceLock(slot.surface, [], nil) == KERN_SUCCESS else {
            removeSurface(at: index)
            return false
        }
        let base = IOSurfaceGetBaseAddress(slot.surface)
        let srcStride = width * 4
        let dstStride = slot.bytesPerRow
        if dstStride == srcStride {
            base.copyMemory(from: pixels, byteCount: length)
        } else {
            for y in 0..<height {
                base.advanced(by: y * dstStride)
                    .copyMemory(from: pixels.advanced(by: y * srcStride), byteCount: srcStride)
            }
        }
        IOSurfaceUnlock(slot.surface, [], nil)

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        // Clearing contents before re-assigning ensures CoreAnimation commits the updated surface
        // even when the same IOSurface object is reused.
        layer.contents = nil
        layer.contents = slot.surface
        CATransaction.commit()

        hasPresented = true
        if let previous = shownIndex, previous != index {
            spareIndex = previous
        }
        shownIndex = index
        idleSince = CACurrentMediaTime()
        scheduleIdlePurge()
        return true
    }

    /// Marks all surfaces (including the displayed one) purgeable while hidden/minimized/off-window.
    /// Returns `true` when un-hiding if the displayed surface was reclaimed and needs a redraw.
    @discardableResult
    func setHidden(_ hidden: Bool) -> Bool {
        guard hasPresented else { return false }
        if hidden {
            cancelIdlePurge()
            idleSince = nil
            makeIdlePurgeable(force: true)
            if let shown = shownIndex, shown < surfaces.count {
                surfaces[shown].setPurgeable(true)
            }
            return false
        }
        if let shown = shownIndex, shown < surfaces.count {
            return surfaces[shown].setPurgeable(false)
        }
        return false
    }

    /// Marks off-screen surfaces (and the displayed surface) purgeable while occluded.
    /// Returns `true` when becoming visible if the displayed surface was reclaimed.
    @discardableResult
    func setOccluded(_ occluded: Bool) -> Bool {
        guard hasPresented else { return false }
        if occluded {
            cancelIdlePurge()
            idleSince = nil
            makeIdlePurgeable(force: true)
        }
        if let shown = shownIndex, shown < surfaces.count {
            return surfaces[shown].setPurgeable(occluded)
        }
        return false
    }

    /// Releases all IOSurfaces and clears `layer.contents` if this presenter owns it.
    func release(layer: CALayer?) {
        cancelIdlePurge()
        idleSince = nil
        if hasPresented {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            layer?.contents = nil
            CATransaction.commit()
            hasPresented = false
        }
        surfaces.removeAll()
        width = 0
        height = 0
        nextIndex = 0
        shownIndex = nil
        spareIndex = nil
    }

    private func acquireSurface() -> Int? {
        if surfaces.allSatisfy(\.isInUse) {
            if surfaces.count < Self.maxSurfaces {
                if let created = SurfaceSlot(width: width, height: height) {
                    surfaces.append(created)
                } else if surfaces.isEmpty {
                    return nil
                } else {
                    waitForFreeSurface()
                }
            } else {
                waitForFreeSurface()
            }
        }
        let count = surfaces.count
        guard count > 0 else { return nil }
        if let spare = spareIndex, spare < count, !surfaces[spare].isInUse {
            nextIndex = (spare + 1) % count
            return spare
        }
        for offset in 0..<count {
            let candidate = (nextIndex + offset) % count
            if !surfaces[candidate].isInUse {
                nextIndex = (candidate + 1) % count
                return candidate
            }
        }
        return nil
    }

    private func waitForFreeSurface() {
        let deadline = CACurrentMediaTime() + Self.surfaceWaitSeconds
        while surfaces.allSatisfy(\.isInUse) && CACurrentMediaTime() < deadline {
            usleep(100)
        }
    }

    private func removeSurface(at index: Int) {
        surfaces.remove(at: index)
        func adjust(_ value: Int?) -> Int? {
            guard let v = value else { return nil }
            if v == index { return nil }
            return v > index ? v - 1 : v
        }
        shownIndex = adjust(shownIndex)
        spareIndex = adjust(spareIndex)
        nextIndex = 0
    }

    private func cancelIdlePurge() {
        idleWork?.cancel()
        idleWork = nil
    }

    private func scheduleIdlePurge() {
        cancelIdlePurge()
        guard let delay = nextPurgeDelay() else { return }
        let work = DispatchWorkItem { [weak self] in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.idleWork = nil
                self.makeIdlePurgeable(force: false)
                self.scheduleIdlePurge()
            }
        }
        idleWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: work)
    }

    private func nextPurgeDelay() -> CFTimeInterval? {
        guard let idleSince else { return nil }
        var hasOtherPending = false
        var hasSparePending = false
        for (idx, slot) in surfaces.enumerated() where idx != shownIndex && !slot.purgeable {
            if idx == spareIndex {
                hasSparePending = true
            } else {
                hasOtherPending = true
            }
        }
        let wait: CFTimeInterval
        if hasOtherPending {
            wait = Self.purgeableIdleSeconds
        } else if hasSparePending {
            wait = Self.spareIdleSeconds
        } else {
            return nil
        }
        return max(0, (idleSince + wait) - CACurrentMediaTime())
    }

    private func makeIdlePurgeable(force: Bool) {
        let now = CACurrentMediaTime()
        let elapsed = idleSince.map { now - $0 }
        if !force, let elapsed, elapsed < Self.purgeableIdleSeconds {
            return
        }
        var retry = false
        var keptSpare = false
        for (idx, slot) in surfaces.enumerated() where idx != shownIndex && !slot.purgeable {
            if !force, idx == spareIndex, let elapsed, elapsed < Self.spareIdleSeconds {
                keptSpare = true
            } else if slot.isInUse {
                retry = true
            } else {
                slot.setPurgeable(true)
            }
        }
        if retry {
            idleSince = now
        } else if !keptSpare {
            idleSince = nil
        }
    }
}
#endif
