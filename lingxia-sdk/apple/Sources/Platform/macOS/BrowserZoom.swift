#if !LINGXIA_NO_WEBVIEW
#if os(macOS)
import AppKit
import WebKit

/// The zoom of a browser tab by the keys any browser has: ⌘+, ⌘- and ⌘0.
enum BrowserZoom: Equatable {
    case larger
    case smaller
    case actual

    static let steps: [CGFloat] = [0.5, 0.75, 0.85, 1, 1.15, 1.25, 1.5, 1.75, 2, 2.5, 3]

    init?(_ event: NSEvent) {
        guard event.type == .keyDown else { return nil }
        self.init(key: event.charactersIgnoringModifiers, flags: event.modifierFlags)
    }

    /// Shift only decides which character a key is: ⌘+ needs it on some keyboards, ⌘0 on others.
    init?(key: String?, flags: NSEvent.ModifierFlags) {
        let held = flags.intersection([.command, .shift, .option, .control])
        guard held.subtracting(.shift) == .command else { return nil }
        switch key {
        case "+": self = .larger
        case "=" where !held.contains(.shift): self = .larger
        case "-": self = .smaller
        case "0": self = .actual
        default: return nil
        }
    }

    func from(_ zoom: CGFloat) -> CGFloat {
        switch self {
        case .larger: Self.steps.first { $0 > zoom + 0.001 } ?? Self.steps.last!
        case .smaller: Self.steps.last { $0 < zoom - 0.001 } ?? Self.steps.first!
        case .actual: 1
        }
    }
}

/// Kept per tab: a tab freed to save memory comes back with a new web view.
@MainActor
enum BrowserTabZoom {
    private static var kept: [String: CGFloat] = [:]

    static func apply(_ step: BrowserZoom, to webView: WKWebView) {
        webView.pageZoom = step.from(webView.pageZoom)
        if step == .actual { webView.magnification = 1 }
        if let tab = webView.currentPath { kept[tab] = webView.pageZoom == 1 ? nil : webView.pageZoom }
    }

    /// Called for each web view a tab gets. The pinch is WebKit's own.
    static func restore(_ webView: WKWebView) {
        webView.allowsMagnification = true
        if let zoom = webView.currentPath.flatMap({ kept[$0] }) { webView.pageZoom = zoom }
    }
}
#endif
#endif
