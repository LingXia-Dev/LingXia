#if os(macOS)
import AppKit

extension NSEvent {
    /// `INJECTED_EVENT` in `apple/mouse.rs`.
    static let injectedNumber = 0x4C58

    /// A mouse event automation made. The number alone is not proof: the system counts a person's
    /// clicks through every 16-bit number, but those do not come from this process.
    var isInjected: Bool {
        eventNumber == Self.injectedNumber
            && cgEvent?.getIntegerValueField(.eventSourceUnixProcessID) == Int64(getpid())
    }
}

/// AppKit raises a window for a left press in it. One automation made puts this window back under
/// the window the person works in; a person's click raises it as usual.
@_spi(Runner) open class PlacedWindow: NSWindow {
    /// The press minimized the window or changed its full screen: ordering it would undo that.
    private var moved = false

    open override func sendEvent(_ event: NSEvent) {
        moved = false
        deliverKeepingPlace(event, { super.sendEvent($0) }, unless: { moved })
    }

    open override func miniaturize(_ sender: Any?) {
        moved = true
        super.miniaturize(sender)
    }

    open override func toggleFullScreen(_ sender: Any?) {
        moved = true
        super.toggleFullScreen(sender)
    }
}

extension NSWindow {
    /// `PlacedWindow` for a panel: call it from `sendEvent`.
    func deliverKeepingPlace(
        _ event: NSEvent, _ deliver: (NSEvent) -> Void, unless moved: () -> Bool = { false }
    ) {
        guard event.type == .leftMouseDown, event.isInjected, isOnActiveSpace else { return deliver(event) }
        let (root, above) = (familyRoot, windowsAbove())
        deliver(event)
        // A child the press closed was raised with its parent, which stays.
        let target = isVisible ? self : root
        guard !above.isEmpty, target.isVisible, !moved() else { return }
        // One that closed meanwhile is no place to go back to: AppKit would put the window last.
        let shown = Set(Self.listed([.optionOnScreenOnly], relativeTo: 0).map(\.number))
        if let nearest = above.last(where: shown.contains) { target.order(.below, relativeTo: nearest) }
    }

    /// The windows over this one that do not move with it, the nearest last.
    private func windowsAbove() -> [Int] {
        let family = familyRoot.family()
        return Self.listed([.optionOnScreenAboveWindow], relativeTo: windowNumber)
            .filter { $0.layer == level.rawValue && !family.contains($0.number) }
            .map(\.number)
    }

    private var familyRoot: NSWindow {
        var root = self
        while let parent = root.parent ?? root.sheetParent { root = parent }
        return root
    }

    private func family() -> Set<Int> {
        ((childWindows ?? []) + sheets).reduce(into: [windowNumber]) { $0.formUnion($1.family()) }
    }

    /// The window server's list, front to back.
    private static func listed(
        _ option: CGWindowListOption, relativeTo window: Int
    ) -> [(number: Int, layer: Int)] {
        let list = CGWindowListCopyWindowInfo(option.union(.excludeDesktopElements), CGWindowID(window))
        return (list as? [[String: Any]] ?? []).compactMap { info in
            guard let number = info[kCGWindowNumber as String] as? Int,
                  let layer = info[kCGWindowLayer as String] as? Int else { return nil }
            return (number, layer)
        }
    }
}
#endif
