#if os(macOS)
import Foundation

/// A press on the menu bar item, an entry of its menu or a banner: none of them brings
/// the window back by itself. The app's own code answers it, and an open made after an `await`
/// cannot be told from one of its own accord: so the first open within `limit` counts as the
/// answer and comes in front.
struct ActOutside {
    /// The time a click in a browser tab has too, and long enough for an lxapp that has to start.
    static let limit: TimeInterval = 10

    private var made: TimeInterval?

    mutating func mark(now: TimeInterval = ProcessInfo.processInfo.systemUptime) { made = now }

    mutating func take(now: TimeInterval = ProcessInfo.processInfo.systemUptime) -> Bool {
        defer { made = nil }
        return made.map { now - $0 < Self.limit } ?? false
    }

    /// Whether the window comes in front for something the app opened: as the answer to the user,
    /// or in the app the user is in. With `nothingNew`, a main or an aside the window shows
    /// already, it never comes over another program. Otherwise one that is `putAway`, in the Dock or closed, stays
    /// there, and one that is up stays where it is while a dev session drives the app.
    /// A `float` never comes over another program by itself, it would take what is typed there.
    mutating func bringsForward(
        putAway: Bool, appActive: Bool, driven: Bool,
        nothingNew: Bool = false, float: Bool = false,
        now: TimeInterval = ProcessInfo.processInfo.systemUptime
    ) -> Bool {
        if float { return take(now: now) || appActive }
        return take(now: now) || appActive || !(putAway || driven || nothingNew)
    }
}

extension LxAppShell {
    /// A synchronous answer can finish without opening anything.
    static func answerNow(_ answer: () -> Void) {
        actOutside.mark()
        defer { _ = actOutside.take() }
        answer()
    }
}
#endif
