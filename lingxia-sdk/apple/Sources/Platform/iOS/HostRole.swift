#if os(iOS)
import UIKit

/// Counts the changes of the host's theme and contrast: UIKit resolves dynamic colors again when
/// it moves, as it does for a new appearance.
struct HostRolesTrait: UITraitDefinition {
    static let defaultValue = 0
    static let affectsColorAppearance = true
}

/// Product chrome colors: a role of the host's theme, or the SDK's own color when the product
/// ships no theme. With `appId`, a role of the theme that lxapp renders with.
enum HostRole {
    static func color(_ role: String, of appId: String = "", _ fallback: UIColor) -> UIColor {
        UIColor { traits in
            let dark = traits.userInterfaceStyle == .dark
            return NativeComponentColorStyle.parseColor(themeRole(appId, role, dark).toString())
                ?? fallback.resolvedColor(with: traits)
        }
    }

    static func color(
        _ role: String, of appId: String = "", light: UIColor, dark: UIColor
    ) -> UIColor {
        color(role, of: appId, UIColor { $0.userInterfaceStyle == .dark ? dark : light })
    }

    @MainActor private static var revision = 0

    /// The host's theme or the contrast changed: every window reads its colors again.
    @MainActor static func reapplyEverywhere() {
        revision += 1
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            for window in scene.windows {
                window.traitOverrides[HostRolesTrait.self] = revision
            }
        }
    }
}
#endif
