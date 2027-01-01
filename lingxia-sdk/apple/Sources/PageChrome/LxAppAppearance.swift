import Foundation
#if !LINGXIA_NO_WEBVIEW
import WebKit
#endif

#if os(iOS)
import UIKit
#elseif os(macOS)
import AppKit
#endif

@MainActor
enum LxAppAppearanceRegistry {
    private static var schemes: [String: Bool] = [:]
    #if !LINGXIA_NO_WEBVIEW
    private static var webViews: [String: NSHashTable<WKWebView>] = [:]
    #endif
    private static var hostLocaleObserver: NSObjectProtocol?
    private static var hostRegionObservers: [NSObjectProtocol] = []
    /// Product pin (`light`/`dark`); `nil` follows the system. Overlay chrome
    /// and `hostIsDark()` read this so iOS matches Android's night-mode pin.
    private static var hostPin: Bool?
    #if os(macOS)
    private static var hostAppearanceObserver: NSKeyValueObservation?
    #endif

    static func hostIsDark() -> Bool {
        observeHostLocale()
        if let hostPin {
            return hostPin
        }
        #if os(iOS)
        return UIScreen.main.traitCollection.userInterfaceStyle == .dark
        #else
        if hostAppearanceObserver == nil {
            hostAppearanceObserver = NSApp.observe(\.effectiveAppearance, options: [.new]) { _, _ in
                Task { @MainActor in onHostAppearanceChanged() }
            }
        }
        return NSApp.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        #endif
    }

    /// Pin the host's own chrome to a scheme, or hand it back to the system.
    /// Every lxapp still resolving `auto` follows through the runtime.
    static func setHostColorMode(dark: Bool?) {
        hostPin = dark
        #if os(macOS)
        // Read once so the effectiveAppearance observer is installed before the
        // assignment that will fire it.
        _ = hostIsDark()
        if let dark {
            NSApp.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        } else {
            NSApp.appearance = nil
        }
        onHostAppearanceChanged()
        #else
        applyHostPinToWindows()
        #endif
    }

    #if os(iOS)
    private static func applyHostPinToWindows() {
        let style: UIUserInterfaceStyle
        switch hostPin {
        case true: style = .dark
        case false: style = .light
        case nil: style = .unspecified
        }
        for scene in UIApplication.shared.connectedScenes {
            guard let windowScene = scene as? UIWindowScene else { continue }
            for window in windowScene.windows {
                window.overrideUserInterfaceStyle = style
            }
        }
    }
    #endif

    private static func pushHostRegion() {
        let tz = TimeZone.current.identifier
        let format = DateFormatter.dateFormat(fromTemplate: "j", options: 0, locale: Locale.current) ?? ""
        let hourCycle = format.contains("a") ? "h12" : "h23"
        let firstWeekday = UInt8(Calendar.current.firstWeekday)
        onHostRegionChanged(tz, hourCycle, firstWeekday)
    }

    static func observeHostLocale() {
        guard hostLocaleObserver == nil else { return }
        pushHostRegion()
        let center = NotificationCenter.default
        hostLocaleObserver = center.addObserver(
            forName: NSLocale.currentLocaleDidChangeNotification,
            object: nil,
            queue: .main
        ) { _ in
            Task { @MainActor in
                onHostLocaleChanged(Locale.lingxiaPreferredLanguages)
                pushHostRegion()
            }
        }
        hostRegionObservers.append(center.addObserver(
            forName: .NSSystemTimeZoneDidChange,
            object: nil,
            queue: .main
        ) { _ in
            Task { @MainActor in
                NSTimeZone.resetSystemTimeZone()
                pushHostRegion()
            }
        })
        #if os(iOS)
        hostRegionObservers.append(center.addObserver(
            forName: UIApplication.significantTimeChangeNotification,
            object: nil,
            queue: .main
        ) { _ in
            Task { @MainActor in
                NSTimeZone.resetSystemTimeZone()
                pushHostRegion()
            }
        })
        #elseif os(macOS)
        hostRegionObservers.append(center.addObserver(
            forName: .NSSystemClockDidChange,
            object: nil,
            queue: .main
        ) { _ in
            Task { @MainActor in
                NSTimeZone.resetSystemTimeZone()
                pushHostRegion()
            }
        })
        #endif
    }

    /// The lxapp's applied scheme, if one has been resolved yet.
    static func resolvedDark(appId: String) -> Bool? {
        schemes[appId]
    }

    /// Scheme for chrome that belongs to no single lxapp — modals, action
    /// sheets and friends. They sit above the current lxapp, so they follow
    /// its scheme first and the host's only as a fallback.
    static func overlayIsDark() -> Bool {
        if let appId = LxAppCore.currentAppId, let dark = schemes[appId] {
            return dark
        }
        return hostIsDark()
    }

    #if os(iOS)
    /// Colors for host overlays (capsule sheet, action sheet), light and dark; the overlay
    /// takes its scheme from `overlayIsDark()`.
    struct OverlayColors {
        let scrim: UIColor
        let surface: UIColor
        let title: UIColor
        let secondary: UIColor
        let separator: UIColor
        let icon: UIColor
    }

    static func surfaceLine(appId: String) -> CGColor {
        let dark = resolvedDark(appId: appId) ?? overlayIsDark()
        let traits = UITraitCollection(userInterfaceStyle: dark ? .dark : .light)
        return overlayColors.separator.resolvedColor(with: traits).cgColor
    }

    static let overlayColors = OverlayColors(
        scrim: HostRole.color(
            "scrim", light: .black.withAlphaComponent(0.4), dark: .black.withAlphaComponent(0.55)),
        surface: HostRole.color(
            "surface-overlay", light: .white, dark: UIColor(red: 0.11, green: 0.11, blue: 0.12, alpha: 1)),
        title: HostRole.color("text", light: .black, dark: .white),
        secondary: HostRole.color(
            "text-muted", light: UIColor(white: 0.60, alpha: 1), dark: UIColor(white: 0.63, alpha: 1)),
        separator: HostRole.color(
            "line-on-overlay", light: UIColor(red: 0.93, green: 0.93, blue: 0.93, alpha: 1),
            dark: UIColor(white: 1, alpha: 0.12)),
        icon: HostRole.color(
            "text", light: UIColor(white: 0.20, alpha: 1), dark: UIColor(white: 0.90, alpha: 1))
    )
    #endif

    #if !LINGXIA_NO_WEBVIEW
    static func register(_ webView: WKWebView, appId: String) {
        let table = webViews[appId] ?? NSHashTable<WKWebView>.weakObjects()
        table.add(webView)
        webViews[appId] = table
        if let dark = schemes[appId] {
            apply(dark, to: webView)
        }
    }
    #endif

    static func set(appId: String, dark: Bool) {
        schemes[appId] = dark
        #if !LINGXIA_NO_WEBVIEW
        for webView in webViews[appId]?.allObjects ?? [] {
            apply(dark, to: webView)
        }
        #endif
        GpuPages.schemeChanged(appId: appId)
        #if os(macOS)
        LxAppSurface.schemeChanged(appId: appId)
        #endif
        NotificationCenter.default.post(name: .navBarStateChanged, object: appId)
        NotificationCenter.default.post(name: .tabBarStateChanged, object: appId)
    }

    /// The theme or the contrast changed: the ground under every web page follows.
    static func layFloors() {
        #if os(macOS)
        WebViewManager.restylePagePlaceholders()
        #endif
        #if !LINGXIA_NO_WEBVIEW
        for (appId, table) in webViews {
            guard let dark = schemes[appId] else { continue }
            for webView in table.allObjects { apply(dark, to: webView) }
        }
        #endif
    }

    /// Forget an app whose session ended; its next session applies afresh.
    static func clear(appId: String) {
        schemes.removeValue(forKey: appId)
        #if !LINGXIA_NO_WEBVIEW
        webViews.removeValue(forKey: appId)
        #endif
    }

    #if !LINGXIA_NO_WEBVIEW
    static func apply(_ dark: Bool, to webView: WKWebView) {
        #if os(iOS)
        webView.overrideUserInterfaceStyle = dark ? .dark : .light
        // Setup froze light-resolved cgColors on the webview/scroll layers,
        // and the overscroll canvas never follows page CSS — re-resolve both
        // so rubber-banding shows the scheme's background, not white.
        let floor = webView.drawsTransparentCanvas ? nil : WebViewManager.pageFloor(webView)
        guard webView.isOpaque || floor != nil else { return }
        let traits = UITraitCollection(userInterfaceStyle: dark ? .dark : .light)
        let background = floor ?? UIColor.systemBackground.resolvedColor(with: traits)
        webView.underPageBackgroundColor = background
        webView.backgroundColor = background
        webView.layer.backgroundColor = background.cgColor
        webView.scrollView.backgroundColor = background
        webView.scrollView.layer.backgroundColor = background.cgColor
        #else
        webView.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        // The ground under the page follows, or a dark page flashes light on load and resize.
        if !webView.drawsTransparentCanvas {
            let floor = WebViewManager.pageFloor(webView)
                ?? WebViewManager.opaquePageStyle(appId: webView.appId).color
            webView.underPageBackgroundColor = floor
            webView.layer?.backgroundColor = floor.cgColor
        }
        #endif
    }
    #endif
}
