#if os(macOS)
import Foundation

/// A press on the menu bar item, an entry of its menu or a banner, or a link: none of them brings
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

    /// The lxapp in the main area, and whether it is news: it came there while the user was in
    /// another app. An open mounts its page before it asks to come in front.
    private var main: String?
    private var mainIsNews = false

    mutating func mounts(_ appId: String, appActive: Bool) {
        if appId != main { mainIsNews = !appActive }
        main = appId
    }

    mutating func seen() { mainIsNews = false }

    /// Whether the window comes in front for something the app opened: as the answer to the user,
    /// or in the app the user is in. The lxapp `opened` as the main never comes over another
    /// program when it is `shown` already, there is nothing new to see. Otherwise one that is `putAway`, in the Dock or closed, stays
    /// there, and one that is up stays where it is while a dev session drives the app.
    /// A `float` never comes over another program by itself, it would take what is typed there.
    mutating func bringsForward(
        putAway: Bool, appActive: Bool, driven: Bool,
        opened: String? = nil, shown: Bool = false, float: Bool = false,
        now: TimeInterval = ProcessInfo.processInfo.systemUptime
    ) -> Bool {
        if float { return take(now: now) || appActive }
        let nothingNew = shown && !mainIsNews
        main = opened ?? main
        seen()
        return take(now: now) || appActive || !(putAway || driven || nothingNew)
    }
}
#endif
