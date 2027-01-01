#if !LINGXIA_NO_WEBVIEW
import ObjectiveC
import WebKit

extension WKWebView {
    /// WebKit counts a paint only when it has content; `load` stands in for a page of colour alone.
    private static let painted = """
        if (['about:', 'lx:', 'lingxia:'].includes(location.protocol)) return false;
        if (document.readyState === 'complete' || performance.getEntriesByType('paint').length) return true;
        return new Promise((resolve) => {
            addEventListener('load', () => resolve(true), { once: true });
            new PerformanceObserver(() => resolve(true)).observe({ type: 'paint', buffered: true });
        });
        """
    private nonisolated(unsafe) static var paintWatchKey: UInt8 = 0

    /// Calls `then` once, as soon as a web document in the view has painted. Not when it is parsed:
    /// a stylesheet in its head holds back the paint alone, and a dark page would flash.
    func whenDocumentHasPainted(_ then: @escaping @MainActor (WKWebView) -> Void) {
        // Each document is asked anew: the question goes with the document it was put to.
        let watch = observe(\.estimatedProgress, options: [.initial, .new]) { webView, _ in
            MainActor.assumeIsolated {
                webView.callAsyncJavaScript(Self.painted, arguments: [:], in: nil, in: .defaultClient) {
                    [weak webView] result in
                    guard let webView, case .success(let painted) = result, painted as? Bool == true,
                        objc_getAssociatedObject(webView, &Self.paintWatchKey) != nil
                    else { return }
                    objc_setAssociatedObject(webView, &Self.paintWatchKey, nil, .OBJC_ASSOCIATION_RETAIN)
                    then(webView)
                }
            }
        }
        objc_setAssociatedObject(self, &Self.paintWatchKey, watch, .OBJC_ASSOCIATION_RETAIN)
    }
}
#endif
