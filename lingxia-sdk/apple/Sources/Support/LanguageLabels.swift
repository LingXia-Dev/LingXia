import Foundation
import ObjectiveC

/// Observes for as long as the object it is attached to lives.
private final class LanguageFollower {
    nonisolated(unsafe) static var key: UInt8 = 0
    private let token: NSObjectProtocol

    init(_ apply: @escaping @MainActor () -> Void) {
        // No queue: it is posted on the main thread, and a label must not wait a turn.
        token = NotificationCenter.default.addObserver(
            forName: Lingxia.displayLanguageDidChangeNotification, object: nil, queue: nil
        ) { _ in MainActor.assumeIsolated { apply() } }
    }

    deinit { NotificationCenter.default.removeObserver(token) }
}

@MainActor
extension NSObjectProtocol where Self: NSObject {
    /// Runs `apply` at every change of the app's language. One per object: a second call replaces the first.
    func onLanguageChange(_ apply: @escaping @MainActor (Self) -> Void) {
        let follower = LanguageFollower { [weak self] in
            if let self { apply(self) }
        }
        objc_setAssociatedObject(self, &LanguageFollower.key, follower, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }

    /// Runs `apply` now too: for the texts of something that outlives a change of the language.
    func followLanguage(_ apply: @escaping @MainActor (Self) -> Void) {
        apply(self)
        onLanguageChange(apply)
    }
}

#if os(macOS)
import AppKit

extension NSButton {
    /// The name a screen reader says for a button that shows only a picture.
    func setAccessibleName(_ name: String) {
        setAccessibilityLabel(name)
    }

    /// Names the button with one of the SDK's strings, in the app's language from now on.
    func followName(_ key: String, toolTip shows: Bool = false) {
        followLanguage {
            let name = L10n.string(key)
            $0.setAccessibleName(name)
            if shows { $0.toolTip = name }
        }
    }
}
#endif
