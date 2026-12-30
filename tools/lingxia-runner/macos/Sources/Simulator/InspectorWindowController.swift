import AppKit
@_spi(Runner) import lingxia

/// Standalone resizable desktop window hosting the shared GPU LingXia Inspector.
/// Reuses and focuses the existing window on repeat clicks and remembers window geometry.
@MainActor
final class InspectorWindowController: NSWindowController, NSWindowDelegate {
    static let shared = InspectorWindowController()

    private static let autosaveName = NSWindow.FrameAutosaveName("LingXiaRunnerInspector")
    private var token: Int64 = 0

    private init() {
        super.init(window: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) is unavailable")
    }

    func show() {
        if let existing = window {
            if existing.isMiniaturized {
                existing.deminiaturize(nil)
            }
            existing.makeKeyAndOrderFront(nil)
            NSApp.activate(ignoringOtherApps: true)
            return
        }

        let newToken = GpuPages.openInspectorToken()
        guard newToken != 0 else { return }
        token = newToken

        let initialRect = NSRect(x: 0, y: 0, width: 1040, height: 680)
        let win = InspectorWindow(
            contentRect: initialRect,
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        win.title = "LingXia Inspector"
        // `is_tool_window` in `lingxia-platform`: automation presses in the simulated app instead.
        win.identifier = NSUserInterfaceItemIdentifier("lingxia.tool")
        win.minSize = NSSize(width: 720, height: 440)
        win.isReleasedWhenClosed = false
        win.delegate = self

        let contentView = GpuPages.makeStandaloneView(token: newToken)
        contentView.frame = win.contentLayoutRect
        contentView.autoresizingMask = [.width, .height]
        win.contentView = contentView

        if !win.setFrameUsingName(Self.autosaveName) {
            win.center()
        }
        win.setFrameAutosaveName(Self.autosaveName)

        self.window = win
        win.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    func windowWillClose(_ notification: Notification) {
        let closingToken = token
        token = 0
        window?.delegate = nil
        window = nil
        if closingToken != 0 {
            GpuPages.closeInspector(token: closingToken)
        }
    }
}

/// The Runner has no Window menu whose Close item would take ⌘W.
private final class InspectorWindow: NSWindow {
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let modifiers = event.modifierFlags.intersection([.command, .option, .control, .shift])
        if modifiers == .command, event.charactersIgnoringModifiers == "w" {
            performClose(nil)
            return true
        }
        return super.performKeyEquivalent(with: event)
    }
}
