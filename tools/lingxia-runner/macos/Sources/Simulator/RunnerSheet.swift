import AppKit

/// A sheet's presentation, decoded from the runtime's `{"heightRatio","expandable","dismissible"}`.
struct RunnerSheetOptions: Equatable {
    static let defaultHeightRatio: CGFloat = 0.7

    var heightRatio: CGFloat = defaultHeightRatio
    var expandable = true
    var dismissible = true

    static func parse(_ wireJson: String) -> RunnerSheetOptions {
        var options = RunnerSheetOptions()
        guard let data = wireJson.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        else { return options }
        if let ratio = object["heightRatio"] as? Double {
            options.heightRatio = min(max(CGFloat(ratio), 0.4), 0.9)
        }
        options.expandable = object["expandable"] as? Bool ?? true
        options.dismissible = object["dismissible"] as? Bool ?? true
        return options
    }
}

enum RunnerSheetDrag {
    case began
    /// Pointer travel since `began`, in screen points; positive is up.
    case changed(CGFloat)
    /// Final travel and the release velocity in points per second; positive is up.
    case ended(CGFloat, CGFloat)
}

/// The sheet's own window: borderless, a child of the phone window so it moves with it.
final class RunnerSheetWindow: NSWindow {
    init() {
        super.init(contentRect: .zero, styleMask: [.borderless], backing: .buffered, defer: false)
        isOpaque = false
        backgroundColor = .clear
        hasShadow = false
        isMovableByWindowBackground = false
        isReleasedWhenClosed = false
        title = "LingXia Sheet"
    }

    // Typing into the sheet's page needs key status.
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }
}

/// The sheet's surface: rounded top corners, bottom corners following the device screen.
final class RunnerSheetSurfaceView: NSView {
    static let topRadius: CGFloat = 12
    var bottomRadius: CGFloat = 0 { didSet { needsLayout = true } }

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
    }

    required init?(coder: NSCoder) { nil }

    override func layout() {
        super.layout()
        let rect = bounds
        let top = min(Self.topRadius, rect.height / 2, rect.width / 2)
        let bottom = min(bottomRadius, rect.height / 2, rect.width / 2)
        // Layer space is y-up here (the view is not flipped).
        let path = CGMutablePath()
        path.move(to: CGPoint(x: rect.minX, y: rect.minY + bottom))
        path.addArc(tangent1End: CGPoint(x: rect.minX, y: rect.minY),
                    tangent2End: CGPoint(x: rect.minX + bottom, y: rect.minY), radius: bottom)
        path.addArc(tangent1End: CGPoint(x: rect.maxX, y: rect.minY),
                    tangent2End: CGPoint(x: rect.maxX, y: rect.minY + bottom), radius: bottom)
        path.addArc(tangent1End: CGPoint(x: rect.maxX, y: rect.maxY),
                    tangent2End: CGPoint(x: rect.maxX - top, y: rect.maxY), radius: top)
        path.addArc(tangent1End: CGPoint(x: rect.minX, y: rect.maxY),
                    tangent2End: CGPoint(x: rect.minX, y: rect.maxY - top), radius: top)
        path.closeSubpath()
        let mask = (layer?.mask as? CAShapeLayer) ?? CAShapeLayer()
        mask.frame = rect
        mask.path = path
        layer?.mask = mask
    }
}

/// Turns a press-drag-release into `RunnerSheetDrag` phases in screen space, so the
/// window resizing under the pointer does not feed back into the travel.
struct RunnerSheetDragTracker {
    private static func screenY(_ event: NSEvent) -> CGFloat {
        guard let window = event.window else { return NSEvent.mouseLocation.y }
        return window.convertPoint(toScreen: event.locationInWindow).y
    }

    private var start: CGFloat = 0
    private var samples: [(y: CGFloat, t: TimeInterval)] = []

    mutating func began(_ event: NSEvent) -> RunnerSheetDrag {
        start = Self.screenY(event)
        samples = [(start, event.timestamp)]
        return .began
    }

    mutating func changed(_ event: NSEvent) -> RunnerSheetDrag {
        let y = Self.screenY(event)
        samples.append((y, event.timestamp))
        if samples.count > 5 { samples.removeFirst(samples.count - 5) }
        return .changed(y - start)
    }

    mutating func ended(_ event: NSEvent) -> RunnerSheetDrag {
        let y = Self.screenY(event)
        var velocity: CGFloat = 0
        if let first = samples.first, event.timestamp - first.t > 0.001 {
            velocity = (y - first.y) / CGFloat(event.timestamp - first.t)
        }
        samples.removeAll()
        return .ended(y - start, velocity)
    }
}

/// The strip at the top of the sheet with its drag handle.
final class RunnerSheetGrabberView: NSView {
    var onDrag: ((RunnerSheetDrag) -> Void)?
    private let handle = NSView()
    private var tracker = RunnerSheetDragTracker()

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        handle.wantsLayer = true
        handle.translatesAutoresizingMaskIntoConstraints = false
        addSubview(handle)
        NSLayoutConstraint.activate([
            handle.centerXAnchor.constraint(equalTo: centerXAnchor),
            handle.centerYAnchor.constraint(equalTo: centerYAnchor),
            handle.widthAnchor.constraint(equalToConstant: 36),
            handle.heightAnchor.constraint(equalToConstant: 5),
        ])
        setAccessibilityElement(true)
        setAccessibilityRole(.handle)
        setAccessibilityLabel("Sheet grabber")
        updateColors()
    }

    required init?(coder: NSCoder) { nil }

    override func layout() {
        super.layout()
        handle.layer?.cornerRadius = handle.bounds.height / 2
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        updateColors()
    }

    private func updateColors() {
        let dark = effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        handle.layer?.backgroundColor = (dark ? NSColor.white : NSColor.black).withAlphaComponent(0.25).cgColor
    }

    // The handle is drawing only: the whole strip takes the drag, on the first click too.
    override func hitTest(_ point: NSPoint) -> NSView? {
        super.hitTest(point) == nil ? nil : self
    }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseDown(with event: NSEvent) { onDrag?(tracker.began(event)) }
    override func mouseDragged(with event: NSEvent) { onDrag?(tracker.changed(event)) }
    override func mouseUp(with event: NSEvent) { onDrag?(tracker.ended(event)) }
}

/// The dim over the opener while a sheet is up; a click on it asks the sheet to close.
final class RunnerSheetBackdropView: NSView {
    var onTap: (() -> Void)?

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.backgroundColor = NSColor.black.withAlphaComponent(0.4).cgColor
    }

    required init?(coder: NSCoder) { nil }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseDown(with event: NSEvent) { onTap?() }
    override func rightMouseDown(with event: NSEvent) {}
    // The opener under the dim takes no input, as under a sheet on a phone.
    override func scrollWheel(with event: NSEvent) {}
}
