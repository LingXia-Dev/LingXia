import Foundation

extension Locale {
    /// The user's preferred languages, `,`-joined, most preferred first, as the runtime reads them.
    static var lingxiaPreferredLanguages: String {
        let list = Locale.preferredLanguages
        return list.isEmpty ? Locale.current.identifier : list.joined(separator: ",")
    }
}

/// Localization helper for LingXia SDK. `string(_:)`/`.localized` are
/// SDK-internal — the full internal key space is not a public contract.
/// Host apps building native chrome get a curated surface via `L10n.AppMenu`
/// instead. Usage: L10n.string("lx_ui_back") or "lx_ui_back".localized
public enum L10n {
    /// Where the language comes from; a test answers it itself.
    nonisolated(unsafe) static var askLanguage: () -> String = { Lingxia.displayLanguage }

    private static var localizedBundle: Bundle {
        let locale = askLanguage().replacingOccurrences(of: "_", with: "-")
        // The host has narrowed it to a product language; the bundle picks the nearest .lproj.
        let localization = Bundle.preferredLocalizations(
            from: Bundle.lingxiaResources.localizations,
            forPreferences: [locale]
        ).first ?? "en"
        guard let path = Bundle.lingxiaResources.path(
            forResource: localization,
            ofType: "lproj"
        ), let bundle = Bundle(path: path) else {
            return Bundle.lingxiaResources
        }
        return bundle
    }

    /// Get localized string from LingXia SDK bundle
    static func string(_ key: String) -> String {
        return NSLocalizedString(key, bundle: localizedBundle, comment: "")
    }

    /// Get localized string with format arguments
    static func string(_ key: String, _ arguments: CVarArg...) -> String {
        return string(key, arguments: arguments)
    }

    static func string(_ key: String, arguments: [CVarArg]) -> String {
        let format = NSLocalizedString(key, bundle: localizedBundle, comment: "")
        return String(format: format, arguments: arguments)
    }

    /// Curated native-chrome strings. `Lingxia.quickStart()` builds the
    /// default macOS menu bar from them; a host that builds its own menu bar
    /// uses them too. This is the supported public surface — it does not
    /// expose the SDK's full internal key space, so internal key renames don't
    /// become host-app breakage.
    public enum AppMenu {
        /// The product name in the app's display language. Info.plist's own
        /// value follows the system language, so read the bundle's localized
        /// InfoPlist.strings for the in-app choice first.
        static var hostAppName: String {
            let locale = Lingxia.displayLanguage.replacingOccurrences(of: "_", with: "-")
            if let localization = Bundle.preferredLocalizations(
                from: Bundle.main.localizations,
                forPreferences: [locale]
            ).first,
                let url = Bundle.main.url(
                    forResource: "InfoPlist",
                    withExtension: "strings",
                    subdirectory: nil,
                    localization: localization
                ),
                let strings = NSDictionary(contentsOf: url),
                let name = (strings["CFBundleDisplayName"] ?? strings["CFBundleName"]) as? String,
                !name.isEmpty
            {
                return name
            }
            return Bundle.main.object(forInfoDictionaryKey: "CFBundleName") as? String
                ?? ProcessInfo.processInfo.processName
        }

        public static var about: String { L10n.string("lx_app_about", hostAppName) }
        static var services: String { L10n.string("lx_app_services") }
        static var hide: String { L10n.string("lx_app_hide", hostAppName) }
        static var hideOthers: String { L10n.string("lx_app_hide_others") }
        static var showAll: String { L10n.string("lx_app_show_all") }
        public static var quit: String { L10n.string("lx_app_quit", hostAppName) }
        public static var edit: String { L10n.string("lx_app_edit") }
        public static var window: String { L10n.string("lx_app_window") }
        public static var minimize: String { L10n.string("lx_app_minimize") }
        public static var zoom: String { L10n.string("lx_app_zoom") }
        static var enterFullScreen: String { L10n.string("lx_app_enter_full_screen") }
        static var exitFullScreen: String { L10n.string("lx_app_exit_full_screen") }
        public static var bringAllToFront: String { L10n.string("lx_app_bring_all_to_front") }
        public static var undo: String { L10n.string("lx_app_undo") }
        public static var redo: String { L10n.string("lx_app_redo") }
        public static var cut: String { L10n.string("lx_menu_cut") }
        public static var copy: String { L10n.string("lx_menu_copy") }
        public static var paste: String { L10n.string("lx_menu_paste") }
        public static var selectAll: String { L10n.string("lx_menu_select_all") }
    }

    /// Curated strings for host-owned browser chrome.
    public enum Browser {
        public static var addressPlaceholder: String {
            L10n.string("lx_browser_address_placeholder")
        }
    }
}

extension String {
    /// Localize string using LingXia SDK bundle
    var localized: String {
        return L10n.string(self)
    }

    /// Localize string with format arguments
    func localized(_ arguments: CVarArg...) -> String {
        return L10n.string(self, arguments: arguments)
    }
}
