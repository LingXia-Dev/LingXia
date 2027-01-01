#if !LINGXIA_NO_WEBVIEW
import WebKit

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

/// Going back in a browser tab.
///
/// WebKit gives neither a failed load nor the error page an entry. Over the error page the page
/// before is therefore still the current entry, unless that is the one that failed.
extension WKWebView {
    static func errorPageCovers(entry: String?, failed: String?) -> Bool {
        guard let entry, let failed else { return false }
        return entry != failed
    }

    private func errorPageCoversEntry(inTab tabId: String) -> Bool {
        Self.errorPageCovers(
            entry: backForwardList.currentItem?.url.absoluteString,
            failed: browserTabFailedUrl(tabId)?.toString())
    }

    func canGoBack(inTab tabId: String) -> Bool {
        canGoBack || errorPageCoversEntry(inTab: tabId)
    }

    func goBack(inTab tabId: String) {
        goBack(failed: browserTabFailedUrl(tabId)?.toString())
    }

    /// `failed` is the address the error page stands for. The WebView runtime calls this by name,
    /// so that automation goes back as the button does.
    @objc(lingxiaGoBackFromErrorPageOf:)
    func goBack(failed: String?) {
        let entry = backForwardList.currentItem
        if let entry, Self.errorPageCovers(entry: entry.url.absoluteString, failed: failed) {
            go(to: entry)
        } else if canGoBack {
            goBack()
        }
    }

    /// WebKit's own swipe between pages, which would pass over the page before the error page.
    func swipesBetweenPages(_ wanted: Bool, inTab tabId: String) {
        let swipes = wanted && !errorPageCoversEntry(inTab: tabId)
        if allowsBackForwardNavigationGestures != swipes {
            allowsBackForwardNavigationGestures = swipes
        }
    }
}
#endif
