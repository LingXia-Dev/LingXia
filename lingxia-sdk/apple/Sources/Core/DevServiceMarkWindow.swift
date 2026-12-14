import Foundation

@_silgen_name("lingxia_dev_mark")
private func lingxiaDevMark(_ compact: Int32, _ out: UnsafeMutablePointer<UInt8>?, _ outLen: Int32) -> Int32

@_silgen_name("lingxia_dev_pairing_status")
private func lingxiaDevPairingStatus() -> Int32

/// Touch-through dev mark. `nil` keeps it hidden.
/// `compact` is the phone tab: a session port replaces `DEV`.
private func devMark(compact: Bool) -> String? {
    let needed = lingxiaDevMark(compact ? 1 : 0, nil, 0)
    guard needed > 0 else { return nil }
    var buffer = [UInt8](repeating: 0, count: Int(needed))
    let written = lingxiaDevMark(compact ? 1 : 0, &buffer, needed)
    guard written == needed else { return nil }
    return String(bytes: buffer, encoding: .utf8)
}

/// A dev session or dev service drives this process: lxapp code and automation ask for its
/// windows, not only the user.
enum DevSession {
    static var attached: Bool { devMark(compact: false) != nil }
}

#if os(iOS)
import UIKit

/// Touch-through dev mark. Guest lxapps and the auth sheet live in
/// the app window (and some host surfaces sit at `.alert + 1`), so the chip
/// is its own window above those. It does not become key and does not take
/// touches.
@MainActor
enum DevServiceMarkWindow {
    private static var windows: [ObjectIdentifier: UIWindow] = [:]
    private static var watching = false

    static func attachIfNeeded() {
        guard devMark(compact: true) != nil || lingxiaDevPairingStatus() > 0 else { return }
        watchScenes()
        for scene in UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }) {
            attach(to: scene)
        }
    }

    private static func watchScenes() {
        guard !watching else { return }
        watching = true
        let center = NotificationCenter.default
        center.addObserver(forName: UIScene.didActivateNotification, object: nil, queue: .main) { note in
            guard let scene = note.object as? UIWindowScene else { return }
            Task { @MainActor in attach(to: scene) }
        }
        center.addObserver(forName: UIScene.didDisconnectNotification, object: nil, queue: .main) { note in
            guard let scene = note.object as? UIWindowScene else { return }
            Task { @MainActor in
                if let win = windows.removeValue(forKey: ObjectIdentifier(scene)) {
                    (win.rootViewController as? DevServiceMarkViewController)?.invalidateWatchers()
                    win.isHidden = true
                }
            }
        }
    }

    private static func attach(to scene: UIWindowScene) {
        let id = ObjectIdentifier(scene)
        guard windows[id] == nil else { return }
        let mark = PassThroughWindow(windowScene: scene)
        mark.windowLevel = .alert + 2
        mark.backgroundColor = .clear
        mark.isUserInteractionEnabled = true
        mark.rootViewController = DevServiceMarkViewController()
        mark.isHidden = false
        windows[id] = mark
    }

    /// The app's controllers changed their status-bar wishes: the mark answers for them.
    static func statusBarChanged() {
        for window in windows.values {
            window.rootViewController?.setNeedsStatusBarAppearanceUpdate()
        }
    }
}

private final class PassThroughWindow: UIWindow {
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        guard let vc = rootViewController as? DevServiceMarkViewController,
              vc.isPairingInteractive else {
            return nil
        }
        let converted = convert(point, to: vc.chipView)
        return vc.chipView.bounds.contains(converted) ? vc.chipView : nil
    }
}

private final class DevServiceMarkViewController: UIViewController {
    let chipView = UIView()
    private let dotView = UIView()
    private let labelView = UILabel()
    private var chipHeightConstraint: NSLayoutConstraint?
    private var dotTopConstraint: NSLayoutConstraint?
    private var dotCenterYConstraint: NSLayoutConstraint?
    private var lastPairingStatus: Int32 = -1
    private var statusObserver: NSObjectProtocol?
    private var statusTimer: Timer?

    var isPairingInteractive: Bool {
        lingxiaDevPairingStatus() > 0 && DevPairingManager.shared.isAvailable
    }

    func invalidateWatchers() {
        statusTimer?.invalidate()
        statusTimer = nil
        if let obs = statusObserver {
            NotificationCenter.default.removeObserver(obs)
            statusObserver = nil
        }
    }

    // The topmost full-screen window decides the status bar, and this one sits above the app's:
    // it passes on what the app window's visible controller asks for.
    private var app: UIViewController? {
        let window = view.window?.windowScene?.windows.first {
            !($0 is PassThroughWindow) && !$0.isHidden && $0.windowLevel == .normal
        }
        var controller = window?.rootViewController
        while let next = controller?.presentedViewController ?? controller?.childForStatusBarStyle {
            controller = next
        }
        return controller
    }

    override var preferredStatusBarStyle: UIStatusBarStyle { app?.preferredStatusBarStyle ?? .default }
    override var prefersStatusBarHidden: Bool { app?.prefersStatusBarHidden ?? false }
    override var preferredStatusBarUpdateAnimation: UIStatusBarAnimation { .fade }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .clear

        chipView.translatesAutoresizingMaskIntoConstraints = false
        chipView.layer.cornerRadius = 12
        chipView.layer.maskedCorners = [.layerMaxXMinYCorner, .layerMaxXMaxYCorner]
        let tap = UITapGestureRecognizer(target: self, action: #selector(chipTapped))
        chipView.addGestureRecognizer(tap)

        dotView.translatesAutoresizingMaskIntoConstraints = false
        dotView.layer.cornerRadius = 3.5
        dotView.isUserInteractionEnabled = false

        labelView.translatesAutoresizingMaskIntoConstraints = false
        labelView.font = .systemFont(ofSize: 11, weight: .medium)
        labelView.textColor = .white
        labelView.textAlignment = .center
        labelView.transform = CGAffineTransform(rotationAngle: -.pi / 2)
        labelView.isUserInteractionEnabled = false

        chipView.addSubview(dotView)
        chipView.addSubview(labelView)
        view.addSubview(chipView)

        let heightConstraint = chipView.heightAnchor.constraint(equalToConstant: 60)
        chipHeightConstraint = heightConstraint
        let topConstraint = dotView.topAnchor.constraint(equalTo: chipView.topAnchor, constant: 8)
        let centerYConstraint = dotView.centerYAnchor.constraint(equalTo: chipView.centerYAnchor)
        dotTopConstraint = topConstraint
        dotCenterYConstraint = centerYConstraint
        NSLayoutConstraint.activate([
            chipView.widthAnchor.constraint(equalToConstant: 24),
            heightConstraint,
            dotView.widthAnchor.constraint(equalToConstant: 7),
            dotView.heightAnchor.constraint(equalToConstant: 7),
            dotView.centerXAnchor.constraint(equalTo: chipView.centerXAnchor),
            topConstraint,
            labelView.widthAnchor.constraint(equalToConstant: 44),
            labelView.heightAnchor.constraint(equalToConstant: 16),
            labelView.centerXAnchor.constraint(equalTo: chipView.centerXAnchor),
            labelView.centerYAnchor.constraint(equalTo: chipView.centerYAnchor, constant: 7),
            chipView.leftAnchor.constraint(equalTo: view.leftAnchor),
            chipView.centerYAnchor.constraint(equalTo: view.centerYAnchor),
        ])

        applyCurrentState()
        statusObserver = NotificationCenter.default.addObserver(
            forName: .lingxiaDevPairingStatusDidChange,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in self?.applyCurrentState() }
        }
        if DevPairingManager.shared.isAvailable {
            statusTimer = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
                Task { @MainActor in self?.applyCurrentState() }
            }
        }
    }

    @objc private func chipTapped() {
        guard isPairingInteractive else { return }
        DevPairingManager.shared.presentPairingPanel(from: nil)
    }

    private func applyCurrentState() {
        let pairingStatus = lingxiaDevPairingStatus()
        guard pairingStatus != lastPairingStatus else { return }
        lastPairingStatus = pairingStatus
        let dotOnly = pairingStatus == 2 || pairingStatus == 3
        dotTopConstraint?.isActive = !dotOnly
        dotCenterYConstraint?.isActive = dotOnly
        switch pairingStatus {
        case 1: // Unpaired -> PAIR (clickable)
            chipView.backgroundColor = UIColor(red: 217.0 / 255.0, green: 119.0 / 255.0, blue: 6.0 / 255.0, alpha: 0.95)
            dotView.backgroundColor = .white
            labelView.text = "PAIR"
            labelView.isHidden = false
            chipHeightConstraint?.constant = 64
        case 2: // Disconnected -> red dot (clickable)
            chipView.backgroundColor = UIColor(white: 0.12, alpha: 0.85)
            dotView.backgroundColor = UIColor(red: 239.0 / 255.0, green: 68.0 / 255.0, blue: 68.0 / 255.0, alpha: 1)
            labelView.text = nil
            labelView.isHidden = true
            chipHeightConstraint?.constant = 24
        case 3: // Connected -> green dot (clickable)
            chipView.backgroundColor = UIColor(white: 0.12, alpha: 0.85)
            dotView.backgroundColor = UIColor(red: 34.0 / 255.0, green: 197.0 / 255.0, blue: 94.0 / 255.0, alpha: 1)
            labelView.text = nil
            labelView.isHidden = true
            chipHeightConstraint?.constant = 24
        default: // Disabled -> non-clickable DEV / port mark
            chipView.backgroundColor = UIColor(red: 198.0 / 255.0, green: 40.0 / 255.0, blue: 40.0 / 255.0, alpha: 1)
            dotView.backgroundColor = .white
            let text = devMark(compact: true) ?? "DEV"
            labelView.text = text
            labelView.isHidden = false
            chipHeightConstraint?.constant = text.count <= 3 ? 60 : CGFloat(text.count * 8 + 32)
        }
    }
}
#endif

#if os(macOS)
import AppKit

/// Touch-through dev mark. One chip per top-level window, ordered
/// above that window's sheets and floats. It moves with the window and does
/// not take clicks, so it never sits over another app.
@MainActor
enum DevServiceMarkWindow {
    private static var marks: [ObjectIdentifier: NSPanel] = [:]
    private static var watching = false

    static func attachIfNeeded() {
        guard devMark(compact: false) != nil else { return }
        watch()
        guard let app = NSApp else { return }
        for window in app.windows {
            attach(to: window)
        }
    }

    /// A sheet or float was just stacked on `window`. Keep the chip above it.
    static func noteChildWindow(of window: NSWindow?) {
        guard let window else { return }
        attachIfNeeded()
        raise(on: root(of: window))
    }

    private static func watch() {
        guard !watching else { return }
        watching = true
        let center = NotificationCenter.default
        for name in [
            NSWindow.didBecomeKeyNotification,
            NSWindow.didResizeNotification,
            NSWindow.didMoveNotification,
            NSWindow.willCloseNotification,
        ] {
            center.addObserver(forName: name, object: nil, queue: .main) { note in
                guard let window = note.object as? NSWindow else { return }
                let closing = name == NSWindow.willCloseNotification
                Task { @MainActor in
                    if window.contentView as? ChipView != nil { return }
                    if closing {
                        detach(window)
                        return
                    }
                    let host = root(of: window)
                    attach(to: host)
                    raise(on: host)
                }
            }
        }
    }

    private static func attach(to window: NSWindow) {
        guard let label = devMark(compact: false) else { return }
        guard hostsMark(window) else { return }
        let id = ObjectIdentifier(window)
        if marks[id] != nil {
            raise(on: window)
            return
        }
        // Size the panel to the chip: a content view is resized to its
        // panel, so a fixed rect would clip a long label such as a port.
        let chip = ChipView(label: label)
        let panel = NSPanel(
            contentRect: NSRect(origin: .zero, size: chip.frame.size),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        panel.title = "LingXia Dev"
        panel.isFloatingPanel = false
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false
        panel.ignoresMouseEvents = true
        panel.hidesOnDeactivate = false
        panel.becomesKeyOnlyIfNeeded = true
        panel.animationBehavior = .none
        panel.collectionBehavior = [.fullScreenAuxiliary, .ignoresCycle]
        panel.isMovable = false
        panel.contentView = chip
        marks[id] = panel
        window.addChildWindow(panel, ordered: .above)
        place(panel, on: window)
        NSLog("LingXia.DevMark: dev service mark shown")
    }

    private static func raise(on window: NSWindow) {
        guard let panel = marks[ObjectIdentifier(window)] else { return }
        // Re-adding an existing child does not reorder it above siblings
        // added later, such as a float. Remove it first.
        if window.childWindows?.last !== panel {
            window.removeChildWindow(panel)
            window.addChildWindow(panel, ordered: .above)
        }
        place(panel, on: window)
    }

    private static func detach(_ window: NSWindow) {
        guard let panel = marks.removeValue(forKey: ObjectIdentifier(window)) else { return }
        window.removeChildWindow(panel)
        panel.orderOut(nil)
    }

    private static func place(_ panel: NSPanel, on window: NSWindow) {
        let size = panel.frame.size
        let frame = window.frame
        let origin = NSPoint(
            x: frame.maxX - size.width - 16,
            y: frame.minY + 16
        )
        if panel.frame.origin == origin { return }
        panel.setFrameOrigin(origin)
    }

    private static func hostsMark(_ window: NSWindow) -> Bool {
        // A sheet's host is its `sheetParent`, not `parent`: a chip of its own would cover its buttons.
        guard window.parent == nil, window.sheetParent == nil, !window.isSheet else { return false }
        guard window.isVisible else { return false }
        guard window.level == .normal else { return false }
        guard (window.contentView as? ChipView) == nil else { return false }
        guard window.frame.width >= 200, window.frame.height >= 200 else { return false }
        return window.styleMask.contains(.titled) || window.styleMask.contains(.resizable)
    }

    private static func root(of window: NSWindow) -> NSWindow {
        var current = window
        while let parent = current.parent ?? current.sheetParent {
            current = parent
        }
        return current
    }
}

private final class ChipView: NSView {
    private let label: NSTextField

    init(label text: String) {
        label = NSTextField(labelWithString: text)
        super.init(frame: NSRect(x: 0, y: 0, width: 64, height: 22))
        wantsLayer = true
        layer?.backgroundColor = CGColor(red: 198.0 / 255.0, green: 40.0 / 255.0, blue: 40.0 / 255.0, alpha: 1)
        layer?.cornerRadius = 10

        let dot = NSView(frame: NSRect(x: 8, y: 8, width: 6, height: 6))
        dot.wantsLayer = true
        dot.layer?.backgroundColor = NSColor.white.cgColor
        dot.layer?.cornerRadius = 3
        addSubview(dot)

        label.font = .systemFont(ofSize: 11, weight: .medium)
        label.textColor = .white
        label.drawsBackground = false
        label.isBezeled = false
        label.isEditable = false
        label.isSelectable = false
        label.sizeToFit()
        label.frame.origin = NSPoint(x: 18, y: (22 - label.frame.height) / 2)
        addSubview(label)

        let width = 8 + 6 + 4 + label.frame.width + 8
        frame.size = NSSize(width: width, height: 22)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}
#endif
