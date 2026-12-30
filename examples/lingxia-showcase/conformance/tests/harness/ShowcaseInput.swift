import XCTest

final class ShowcaseInput: XCTestCase {
    @MainActor func testShowcase() throws {
        let app = XCUIApplication(bundleIdentifier: "app.lingxia.example.lxapp.dev")
        let device = XCUIDevice.shared
        // The full catalogue includes portrait canvases taller than a landscape
        // phone. Rotation cases return to this baseline between measurements.
        let original = device.orientation
        defer {
            if original.isPortrait || original.isLandscape { device.orientation = original }
        }
        device.orientation = .portrait
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("showcase-input.txt")
        try? FileManager.default.removeItem(at: file)
        func signal(_ value: String) {
            print("SHOWCASE-TEST " + value)
            fflush(stdout)
        }
        signal("ready")
        let deadline = ProcessInfo.processInfo.systemUptime + 3600
        var last: UInt64 = 0
        while ProcessInfo.processInfo.systemUptime < deadline {
            guard let raw = try? String(contentsOf: file, encoding: .utf8), raw.hasSuffix("\n") else {
                Thread.sleep(forTimeInterval: 0.1)
                continue
            }
            let parts = raw.split(whereSeparator: { $0.isWhitespace })
            guard parts.count == 2, let sequence = UInt64(parts[0]) else { return XCTFail("Invalid request") }
            // devicectl can still be checking the destination after we see it.
            guard sequence > last else {
                Thread.sleep(forTimeInterval: 0.1)
                continue
            }
            last = sequence
            if parts[1] == "end" {
                signal("\(sequence) done")
                return
            }
            guard app.state == .runningForeground else { return XCTFail("Showcase lost the foreground") }
            switch parts[1] {
            case "portrait", "landscape":
                device.orientation = parts[1] == "portrait" ? .portrait : .landscapeLeft
            case "restore":
                device.orientation = .portrait
            case "home", "api":
                let labels = parts[1] == "home" ? ["Home", "首页"] : ["API", "接口"]
                let frame = app.frame
                let candidates = app.buttons.allElementsBoundByIndex.filter {
                    $0.frame.midY > frame.maxY * 0.8 && !$0.frame.isEmpty && frame.contains($0.frame)
                }
                let buttons = candidates.filter { labels.contains($0.label) && $0.frame.height < 30 }
                guard buttons.count == 1 else {
                    signal("\(sequence) missing")
                    continue
                }
                // The accessible label can be inside a passthrough view. Hit the
                // label's actual position through the system, as a finger would.
                let box = buttons[0].frame
                let origin = app.coordinate(withNormalizedOffset: .zero)
                origin.withOffset(CGVector(dx: box.midX - app.frame.minX, dy: box.midY - app.frame.minY)).tap()
            case "pull":
                let start = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.22))
                let end = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.75))
                start.press(forDuration: 0.1, thenDragTo: end)
            default: return XCTFail("Unexpected action")
            }
            signal("\(sequence) done")
        }
    }
}
