import SwiftUI
import Foundation

#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
#endif

/// Unified theme system for LxApp components
struct LxAppTheme {

    public struct Colors {
        public static let background = Color(LxAppPlatformColor.lxSystemBackground)
        public static let text = Color(LxAppPlatformColor.lxLabel)
    }

    public struct Metrics {
        // Capsule buttons
        public static let capsuleButtonWidth: CGFloat = platformCapsuleWidth
        public static let capsuleButtonHeight: CGFloat = platformCapsuleHeight
        public static let capsuleCornerRadius: CGFloat = platformCapsuleHeight / 2
        public static let capsuleTopMargin: CGFloat = 2
        public static let capsuleTrailingMargin: CGFloat = platformTrailingMargin

        // Navigation bar
        public static let navigationBarHeight: CGFloat = platformNavigationHeight

        // Tab bar
        #if os(iOS)
        public static let tabBarHeight: CGFloat = 50
        #else
        public static let tabBarHeight: CGFloat = 64
        #endif
        public static let tabIconSize: CGFloat = 24

        // Spacing
        public static let standardSpacing: CGFloat = 8
        public static let largeSpacing: CGFloat = 16
        public static let smallSpacing: CGFloat = 4

        // Platform-specific values
        private static var platformCapsuleHeight: CGFloat {
            #if os(iOS)
            return 32
            #else
            return 28
            #endif
        }

        private static var platformCapsuleWidth: CGFloat {
            #if os(iOS)
            return 84.5
            #else
            return 87
            #endif
        }

        private static var platformTrailingMargin: CGFloat {
            #if os(iOS)
            return 12
            #else
            return 7
            #endif
        }

        private static var platformNavigationHeight: CGFloat {
            #if os(iOS)
            return 44
            #else
            return 32
            #endif
        }

        /// Capsule centerY matches the navbar title centerY:
        /// `top = statusBar + (navBarContentHeight - capsuleHeight) / 2`.
        public static func calculateCapsuleTop(statusBarHeight: CGFloat) -> CGFloat {
            return statusBarHeight + (platformNavigationHeight - platformCapsuleHeight) / 2
        }
    }

    @MainActor
    public static func getStatusBarHeight() -> CGFloat {
        #if os(iOS)
        if let windowScene = UIApplication.shared.connectedScenes.first as? UIWindowScene,
           let window = windowScene.windows.first {
            let safeAreaTop = window.safeAreaInsets.top
            if safeAreaTop > 0 {
                return safeAreaTop
            }
        }
        if let windowScene = UIApplication.shared.connectedScenes.first as? UIWindowScene {
            let height = windowScene.statusBarManager?.statusBarFrame.height ?? 44
            return height
        }
        return 44
        #else
        return 0
        #endif
    }

    public struct Typography {
        #if os(iOS)
        /// 17 pt at the default text size; the bar caps its growth.
        public static let navigationTitle = Font.system(.headline).weight(.medium)
        #else
        public static let navigationTitle = Font.system(size: 17, weight: .medium)
        #endif
        public static let tabTitle = Font.system(size: 12, weight: .medium)

    }
}

#if os(iOS)
typealias LxAppPlatformColor = UIColor
typealias PlatformColor = UIColor
#else
typealias LxAppPlatformColor = NSColor
typealias PlatformColor = NSColor
#endif

/// Unified color utilities
struct LxAppColorUtils {
    /// Parse color string to UInt32 ARGB
    static func parseColorString(_ colorStr: String, defaultColor: UInt32 = 0xFF000000) -> UInt32 {
        if colorStr.lowercased() == "transparent" {
            return 0x00000000
        }

        if colorStr.hasPrefix("#") {
            let hex = String(colorStr.dropFirst())
            if hex.count == 6, let rgb = UInt32(hex, radix: 16) {
                return 0xFF000000 | rgb // Add full alpha
            }
        }

        return defaultColor
    }

    /// Check if color is transparent
    static func isTransparent(_ colorValue: UInt32) -> Bool {
        return (colorValue >> 24) & 0xFF == 0
    }

    /// Create platform color from ARGB value
    static func platformColor(from argb: UInt32) -> PlatformColor {
        return PlatformColor(argb: argb)
    }

    /// Convert platform color to ARGB value
    static func argbValue(from color: PlatformColor) -> UInt32 {
        return color.toARGB()
    }
}

extension PlatformColor {
    /// Initialize color from a UInt32 ARGB value
    convenience init(argb: UInt32) {
        let alpha = CGFloat((argb >> 24) & 0xFF) / 255.0
        let red = CGFloat((argb >> 16) & 0xFF) / 255.0
        let green = CGFloat((argb >> 8) & 0xFF) / 255.0
        let blue = CGFloat(argb & 0xFF) / 255.0

        self.init(red: red, green: green, blue: blue, alpha: alpha)
    }

    /// Convert color to UInt32 ARGB value - unified implementation
    func toARGB() -> UInt32 {
        var red: CGFloat = 0
        var green: CGFloat = 0
        var blue: CGFloat = 0
        var alpha: CGFloat = 0

        // Both iOS and macOS use the same method
        self.getRed(&red, green: &green, blue: &blue, alpha: &alpha)

        let a = UInt32(alpha * 255) & 0xFF
        let r = UInt32(red * 255) & 0xFF
        let g = UInt32(green * 255) & 0xFF
        let b = UInt32(blue * 255) & 0xFF

        return (a << 24) | (r << 16) | (g << 8) | b
    }
}

extension LxAppPlatformColor {
    #if os(iOS)
    static var lxSystemBackground: UIColor { UIColor.systemBackground }
    static var lxLabel: UIColor { UIColor.label }

    #else
    static var lxSystemBackground: NSColor { NSColor.windowBackgroundColor }
    static var lxLabel: NSColor { NSColor.labelColor }
    #endif
}
