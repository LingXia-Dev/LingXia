#if os(macOS)
import IOSurface
import QuartzCore
import XCTest
@testable import lingxia

@MainActor
final class GpuCpuSurfacePresenterTests: XCTestCase {
    private typealias Area = GpuCpuSurfacePresenter.Area
    private static let side = 8

    func testAPartialFrameRestsOnTheOneShownWhicheverSurfaceTakesIt() {
        let presenter = GpuCpuSurfacePresenter()
        let layer = CALayer()
        let corner = Area(x1: 1, y1: 1)
        XCTAssertFalse(present(1, corner, presenter, layer), "no frame is shown yet")
        XCTAssertTrue(present(1, Area(x1: Self.side, y1: Self.side), presenter, layer))

        // What is on screen is in use, so each frame takes the other surface.
        let first = shown(layer)
        IOSurfaceIncrementUseCount(first)
        XCTAssertTrue(present(2, Area(x0: 1, y0: 1, x1: 3, y1: 2), presenter, layer))
        let second = shown(layer)
        XCTAssertNotEqual(IOSurfaceGetID(first), IOSurfaceGetID(second))
        XCTAssertEqual(pixels(second, [(0, 0), (1, 1), (2, 1), (3, 1), (1, 2)]), [1, 2, 2, 1, 1])
        IOSurfaceDecrementUseCount(first)
        IOSurfaceIncrementUseCount(second)
        XCTAssertTrue(present(3, Area(x0: 6, y0: 5, x1: 8, y1: 8), presenter, layer))
        IOSurfaceDecrementUseCount(second)
        XCTAssertEqual(
            pixels(shown(layer), [(0, 0), (2, 1), (5, 5), (6, 5), (7, 7)]), [1, 2, 1, 3, 3])

        XCTAssertTrue(present(0, Area(), presenter, layer), "nothing changed")
        presenter.release(layer: layer)
        XCTAssertFalse(present(4, corner, presenter, layer), "the frame it rests on is gone")
    }

    func testOnlyAHiddenPageGivesUpTheSurfaceItShows() {
        let presenter = GpuCpuSurfacePresenter()
        let layer = CALayer()
        let whole = Area(x1: Self.side, y1: Self.side)
        XCTAssertTrue(present(1, whole, presenter, layer))
        let first = shown(layer)
        IOSurfaceIncrementUseCount(first)
        XCTAssertTrue(present(2, whole, presenter, layer))
        IOSurfaceDecrementUseCount(first)
        let second = shown(layer)

        XCTAssertFalse(presenter.setOccluded(true))
        XCTAssertTrue(isVolatile(first), "nothing shows it")
        XCTAssertFalse(isVolatile(second), "an inactive app's window may still be on screen")
        presenter.setHidden(true)
        XCTAssertTrue(isVolatile(second))
        presenter.setHidden(false)
        XCTAssertFalse(isVolatile(second))
        presenter.release(layer: layer)
    }

    private func isVolatile(_ surface: IOSurfaceRef) -> Bool {
        var state: UInt32 = 0
        IOSurfaceSetPurgeable(
            surface, IOSurfacePurgeabilityState.purgeableKeepCurrent.rawValue, &state)
        return state == IOSurfacePurgeabilityState.purgeableVolatile.rawValue
    }

    /// Presents `area` filled with `value`.
    private func present(
        _ value: UInt8, _ area: Area, _ presenter: GpuCpuSurfacePresenter, _ layer: CALayer
    ) -> Bool {
        [UInt8](repeating: value, count: max(area.byteCount, 1)).withUnsafeBytes { bytes in
            presenter.present(
                pixels: bytes.baseAddress!, length: area.byteCount, area: area,
                width: Self.side, height: Self.side, on: layer)
        }
    }

    private func shown(_ layer: CALayer) -> IOSurfaceRef {
        layer.contents as! IOSurfaceRef
    }

    /// The first byte of each pixel `(x, y)`.
    private func pixels(_ surface: IOSurfaceRef, _ points: [(Int, Int)]) -> [UInt8] {
        IOSurfaceLock(surface, .readOnly, nil)
        defer { IOSurfaceUnlock(surface, .readOnly, nil) }
        let base = IOSurfaceGetBaseAddress(surface)
        let stride = IOSurfaceGetBytesPerRow(surface)
        return points.map { x, y in base.load(fromByteOffset: y * stride + x * 4, as: UInt8.self) }
    }
}
#endif
