/// What going back means in the iPhone's browser, as on the other phones.
enum BrowserBack: Equatable {
    case closesMenu
    case goesBackInPage
    case leavesBrowser

    /// A browser in the side panel's place is left at once; its bar has a button for the history.
    init(menuOpen: Bool, aside: Bool, startPageShown: Bool, canGoBack: Bool) {
        if menuOpen {
            self = .closesMenu
        } else if canGoBack, !aside, !startPageShown {
            self = .goesBackInPage
        } else {
            self = .leavesBrowser
        }
    }
}
