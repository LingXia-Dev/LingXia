import Foundation
#if os(macOS) || os(iOS)
import CoreGraphics
import IOSurface
import QuartzCore

/// CPU frame presenter for Apple platforms (macOS and iOS): writes what changed of premultiplied
/// BGRA8 frames into sRGB-tagged `IOSurface`s assigned to `CALayer.contents`, with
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
    /// A surface the window server still reads is looked at again this many times, waiting twice
    /// as long each time; after that it stays until the next frame.
    private static let purgeRetries = 6

    /// A box of pixels; empty when its edges meet.
    struct Area: Equatable {
        var x0 = 0, y0 = 0, x1 = 0, y1 = 0

        var isEmpty: Bool { x0 >= x1 || y0 >= y1 }
        var byteCount: Int { isEmpty ? 0 : (x1 - x0) * (y1 - y0) * 4 }

        func union(_ other: Area) -> Area {
            if isEmpty { return other }
            if other.isEmpty { return self }
            return Area(
                x0: min(x0, other.x0), y0: min(y0, other.y0),
                x1: max(x1, other.x1), y1: max(y1, other.y1))
        }
    }

    @MainActor
    private final class SurfaceSlot {
        let surface: IOSurfaceRef
        let bytesPerRow: Int
        let whole: Area
        /// Where the surface differs from the last frame presented.
        var stale: Area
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
            self.whole = Area(x1: width, y1: height)
            self.stale = self.whole
        }

        var isInUse: Bool {
            IOSurfaceIsInUse(surface)
        }

        /// A surface whose backing pages the OS reclaimed while purgeable comes back stale.
        func setPurgeable(_ purgeable: Bool) {
            if self.purgeable == purgeable { return }
            let state: UInt32 = purgeable ? IOSurfacePurgeabilityState.purgeableVolatile.rawValue : 0
            var oldState: UInt32 = 0
            IOSurfaceSetPurgeable(surface, state, &oldState)
            self.purgeable = purgeable
            if !purgeable, oldState == IOSurfacePurgeabilityState.purgeableEmpty.rawValue {
                stale = whole
            }
        }

        /// Writes `area` from `pixels`, whose first row starts at the area's corner. The surface
        /// must be locked.
        func write(_ area: Area, from pixels: UnsafeRawPointer, stride: Int) {
            guard !area.isEmpty else { return }
            let target = IOSurfaceGetBaseAddress(surface)
                .advanced(by: area.y0 * bytesPerRow + area.x0 * 4)
            let row = (area.x1 - area.x0) * 4
            if row == stride, row == bytesPerRow {
                target.copyMemory(from: pixels, byteCount: area.byteCount)
                return
            }
            for y in 0..<(area.y1 - area.y0) {
                target.advanced(by: y * bytesPerRow)
                    .copyMemory(from: pixels.advanced(by: y * stride), byteCount: row)
            }
        }

        /// Whether the surface holds the last frame presented. Purgeable contents are only known
        /// to have survived once they are not purgeable.
        func isCurrent() -> Bool {
            let purgeable = self.purgeable
            setPurgeable(false)
            setPurgeable(purgeable)
            return stale.isEmpty
        }

        /// Copies what the surface missed from `shown`, which holds the last frame presented.
        /// The surface must be locked.
        func catchUp(with shown: SurfaceSlot) -> Bool {
            let purgeable = shown.purgeable
            shown.setPurgeable(false)
            defer { shown.setPurgeable(purgeable) }
            guard shown.stale.isEmpty,
                  IOSurfaceLock(shown.surface, .readOnly, nil) == KERN_SUCCESS
            else { return false }
            let source = IOSurfaceGetBaseAddress(shown.surface)
                .advanced(by: stale.y0 * shown.bytesPerRow + stale.x0 * 4)
            write(stale, from: source, stride: shown.bytesPerRow)
            IOSurfaceUnlock(shown.surface, .readOnly, nil)
            stale = Area()
            return true
        }
    }

    private var surfaces: [SurfaceSlot] = []
    private var width = 0
    private var height = 0
    private var nextIndex = 0
    private var shownIndex: Int?
    private var spareIndex: Int?
    private var idleSince: CFTimeInterval?
    private var purgeRetry = 0
    private var idleWork: DispatchWorkItem?
    private(set) var hasPresented = false

    /// `pixels` are `area`'s premultiplied BGRA8 rows, without padding, of a `width` × `height`
    /// frame that is otherwise the one presented before it. Returns `false` when that one is no
    /// longer held: the caller sends the frame whole.
    func present(
        pixels: UnsafeRawPointer,
        length: Int,
        area: Area,
        width: Int,
        height: Int,
        on layer: CALayer
    ) -> Bool {
        guard width > 0, height > 0, length == area.byteCount,
              area.x0 >= 0, area.y0 >= 0, area.x1 <= width, area.y1 <= height
        else { return false }
        let whole = area == Area(x1: width, y1: height)
        guard whole || holdsLastFrame(width: width, height: height) else { return false }
        if area.isEmpty { return true }
        if write(pixels, area: area, whole: whole, width: width, height: height, on: layer) {
            return true
        }
        // The caller may show a whole frame another way, which leaves every surface behind.
        if whole { surfaces.forEach { $0.stale = $0.whole } }
        return false
    }

    /// The displayed surface still holds the last frame presented, of this size.
    private func holdsLastFrame(width: Int, height: Int) -> Bool {
        guard width == self.width, height == self.height,
              let index = shownIndex, index < surfaces.count
        else { return false }
        return surfaces[index].isCurrent()
    }

    private func write(
        _ pixels: UnsafeRawPointer,
        area: Area,
        whole: Bool,
        width: Int,
        height: Int,
        on layer: CALayer
    ) -> Bool {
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
        if !whole, !slot.stale.isEmpty {
            guard let shownIndex, shownIndex != index,
                  slot.catchUp(with: surfaces[shownIndex])
            else {
                IOSurfaceUnlock(slot.surface, [], nil)
                return false
            }
        }
        slot.write(area, from: pixels, stride: (area.x1 - area.x0) * 4)
        IOSurfaceUnlock(slot.surface, [], nil)
        for other in surfaces where other !== slot {
            other.stale = other.stale.union(area)
        }
        slot.stale = Area()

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
        purgeRetry = 0
        scheduleIdlePurge()
        return true
    }

    /// Marks all surfaces (including the displayed one) purgeable while hidden/minimized/off-window.
    /// Returns `true` when un-hiding if the displayed surface was reclaimed and needs a redraw.
    @discardableResult
    func setHidden(_ hidden: Bool) -> Bool {
        guard hasPresented else { return false }
        if hidden {
            purgeOffScreen()
            if let shown = shownIndex, shown < surfaces.count {
                surfaces[shown].setPurgeable(true)
            }
            return false
        }
        if let shown = shownIndex, shown < surfaces.count {
            surfaces[shown].setPurgeable(false)
            return !surfaces[shown].stale.isEmpty
        }
        return false
    }

    /// For a window ordered in. Occluded, its off-screen surfaces are purgeable at once; the
    /// displayed one stays, as AppKit also calls a window on screen occluded while its app is
    /// inactive. Returns `true` if the displayed surface was reclaimed and needs a redraw.
    @discardableResult
    func setOccluded(_ occluded: Bool) -> Bool {
        let reclaimed = setHidden(false)
        if occluded, hasPresented { purgeOffScreen() }
        return reclaimed
    }

    /// Now, but for a surface the window server still reads, which goes once it is free.
    private func purgeOffScreen() {
        cancelIdlePurge()
        idleSince = nil
        purgeRetry = 0
        makeIdlePurgeable(force: true)
        scheduleIdlePurge()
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
            wait = Self.purgeableIdleSeconds * CFTimeInterval(1 << purgeRetry)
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
        if retry, purgeRetry < Self.purgeRetries {
            purgeRetry += 1
            idleSince = now
        } else if retry || !keptSpare {
            idleSince = nil
        }
    }
}
#endif
