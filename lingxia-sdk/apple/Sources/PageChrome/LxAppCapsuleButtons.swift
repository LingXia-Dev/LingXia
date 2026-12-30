import SwiftUI
import Foundation
import os.log
import CLingXiaRustAPI

#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
#endif

private let capsuleLog = OSLog(subsystem: "LingXia", category: "Capsule")

/// Capsule Button management for LxApp (iOS only)
@MainActor
class LxAppCapsuleButtons {
    static let CAPSULE_BUTTON_TAG = 9999

    #if os(iOS)
    private static weak var hostCapsuleButtonView: UIView?
    private static weak var sheetCapsuleButtonView: UIView?
    static var capsuleButtonView: UIView? { sheetCapsuleButtonView ?? hostCapsuleButtonView }
    private static var capsuleTopConstraint: NSLayoutConstraint?
    private static var capsuleTrailingConstraint: NSLayoutConstraint?
    /// How far a docked side panel pushes the capsule in from the trailing edge.
    private static var trailingInset: CGFloat = 0

    static func addCapsuleButton(to viewController: UIViewController, includesStatusBar: Bool = true) {
        guard viewController.view.viewWithTag(CAPSULE_BUTTON_TAG) == nil else { return }

        let capsuleButtons = LxAppUnifiedCapsuleView(
            stateManager: (viewController as? LxAppViewController)?.navigationState ?? .shared,
            onMoreTapped: {
                // The capsule is shared across apps; resolve its target at tap time.
                guard let appId = LxAppCore.currentAppId else { return }
                LxAppCapsuleMenu.show(appId: appId)
            },
            onCloseTapped: {
                guard let appId = LxAppCore.currentAppId else { return }
                let _ = onLxappEvent(appId, LxAppEvent.capsuleClick, LxAppEvent.capsuleActionClose)
            }
        )

        let hostingController = UIHostingController(rootView: capsuleButtons)
        hostingController.view.backgroundColor = UIColor.clear
        hostingController.view.tag = CAPSULE_BUTTON_TAG
        hostingController.view.translatesAutoresizingMaskIntoConstraints = false
        if includesStatusBar {
            hostCapsuleButtonView = hostingController.view
        } else {
            sheetCapsuleButtonView = hostingController.view
        }

        viewController.view.addSubview(hostingController.view)
        viewController.addChild(hostingController)
        hostingController.didMove(toParent: viewController)

        let statusBarHeight = includesStatusBar ? LxAppTheme.getStatusBarHeight() : 0
        let topMargin = LxAppTheme.Metrics.calculateCapsuleTop(statusBarHeight: statusBarHeight)
        let topConstraint = hostingController.view.topAnchor.constraint(
            equalTo: viewController.view.topAnchor, constant: topMargin
        )
        // Keep the entire hosting view clear of a landscape cutout. Otherwise
        // SwiftUI shifts the buttons inside the frame reported to the page.
        let trailingConstraint = hostingController.view.trailingAnchor.constraint(
            equalTo: viewController.view.safeAreaLayoutGuide.trailingAnchor,
            constant: -(LxAppTheme.Metrics.capsuleTrailingMargin + (includesStatusBar ? trailingInset : 0))
        )
        if includesStatusBar {
            capsuleTopConstraint = topConstraint
            capsuleTrailingConstraint = trailingConstraint
        }

        NSLayoutConstraint.activate([
            hostingController.view.widthAnchor.constraint(equalToConstant: LxAppTheme.Metrics.capsuleButtonWidth),
            hostingController.view.heightAnchor.constraint(equalToConstant: LxAppTheme.Metrics.capsuleButtonHeight),
            trailingConstraint,
            topConstraint
        ])

        viewController.view.layoutIfNeeded()
        let frame = hostingController.view.frame
        os_log("Actual capsule frame: x=%{public}.1f, y=%{public}.1f, width=%{public}.1f, height=%{public}.1f", log: capsuleLog, type: .info, frame.origin.x, frame.origin.y, frame.width, frame.height)
        os_log("statusBarHeight=%{public}.1f, topMargin=%{public}.1f", log: capsuleLog, type: .info, statusBarHeight, topMargin)
    }

    /// Keeps the capsule on the main beside a docked side panel.
    static func setTrailingInset(_ inset: CGFloat) {
        guard trailingInset != inset else { return }
        trailingInset = inset
        guard let constraint = capsuleTrailingConstraint else { return }
        constraint.constant = -(LxAppTheme.Metrics.capsuleTrailingMargin + inset)
        capsuleButtonView?.superview?.setNeedsLayout()
        republishPageChrome()
    }

    static func syncCapsuleTop() {
        let top = LxAppTheme.Metrics.calculateCapsuleTop(
            statusBarHeight: LxAppTheme.getStatusBarHeight()
        )
        guard let constraint = capsuleTopConstraint, constraint.constant != top else { return }
        constraint.constant = top
        capsuleButtonView?.superview?.layoutIfNeeded()
        republishPageChrome()
    }

    static func republishPageChrome() {
        guard let appId = LxAppCore.currentAppId, !appId.isEmpty else { return }
        DispatchQueue.main.async {
            _ = syncLxAppHostUI(appId)
        }
    }

    static func removeCapsuleButton(from viewController: UIViewController) {
        let capsule = viewController.view.viewWithTag(CAPSULE_BUTTON_TAG)
        capsule?.removeFromSuperview()
        if capsule === sheetCapsuleButtonView {
            sheetCapsuleButtonView = nil
        }
        if capsule === hostCapsuleButtonView {
            hostCapsuleButtonView = nil
            capsuleTopConstraint = nil
            capsuleTrailingConstraint = nil
        }
    }

    /// Capsule in the current page's coordinate space (WebView CSS pixels or View points), or nil until laid out.
    static func getMenuButtonBoundingRect() -> [String: Double]? {
        guard let capsule = capsuleButtonView,
              !capsule.isHidden,
              capsule.window != nil else { return nil }
        capsule.superview?.layoutIfNeeded()
        guard capsule.bounds.width > 0, capsule.bounds.height > 0,
              let page = LxAppCore.getCurrentPageView(),
              page.window === capsule.window else { return nil }
        let rect = capsule.convert(capsule.bounds, to: page)
        guard rect.width > 0, rect.height > 0 else { return nil }

        os_log(
            "getCapsuleRect: x=%{public}.1f y=%{public}.1f w=%{public}.1f h=%{public}.1f",
            log: capsuleLog,
            type: .info,
            rect.minX,
            rect.minY,
            rect.width,
            rect.height
        )

        return [
            "width": Double(rect.width),
            "height": Double(rect.height),
            "top": Double(rect.minY),
            "right": Double(rect.maxX),
            "bottom": Double(rect.maxY),
            "left": Double(rect.minX)
        ]
    }

    /// Get menu button bounding rect as JSON string (for FFI)
    static func getMenuButtonBoundingRectJSON() -> String {
        guard let rect = getMenuButtonBoundingRect(),
              let jsonData = try? JSONSerialization.data(withJSONObject: rect, options: []),
              let jsonString = String(data: jsonData, encoding: .utf8) else {
            return "null"
        }
        return jsonString
    }

    /// Get capsule rect with async callback pattern (for cross-platform consistency)
    nonisolated public static func getCapsuleRect(appid: RustStr, callback_id: UInt64) {
        let appId = appid.toString()
        Task { @MainActor in
            guard LxAppCore.currentAppId == appId,
                  capsuleButtonView?.isHidden == false,
                  capsuleButtonView?.window != nil else {
                let _ = onCallback(callback_id, true, "null")
                return
            }
            let jsonString = getMenuButtonBoundingRectJSON()
            let _ = onCallback(callback_id, true, jsonString)
        }
    }
    /// Currently mounted iOS tab bar, kept weak so `getImmersiveTabBarInset` can read its laid-out height.
    @MainActor
    static weak var activeTabBarView: LingXiaTabBar?

    /// What an immersive bottom tab bar covers of the page, from the window's bottom edge, in
    /// points: a strip's height (home-indicator inset included), or from a capsule's top.
    nonisolated public static func getImmersiveTabBarInset(appid: RustStr, callback_id: UInt64) {
        let appId = appid.toString()
        Task { @MainActor in
            // The keyboard hides a capsule, which then covers nothing.
            if LxAppCore.currentAppId == appId, let tabBar = activeTabBarView, tabBar.appId == appId,
               tabBar.capsuleHidden || tabBar.atTop {
                let _ = onCallback(callback_id, true, "0.00")
                return
            }
            guard LxAppCore.currentAppId == appId,
                  let tabBar = activeTabBarView,
                  tabBar.appId == appId,
                  !tabBar.isHidden,
                  tabBar.window != nil,
                  tabBar.bounds.height > 0,
                  tabBar.bounds.width > tabBar.bounds.height else {
                let _ = onCallback(callback_id, true, "null")
                return
            }
            let _ = onCallback(callback_id, true, String(format: "%.2f", Double(tabBar.bounds.height)))
        }
    }
    #endif

    #if os(macOS)
    /// Host-registered immersive bottom tab bar inset, in CSS points (nil on plain macOS hosts).
    @MainActor
    public static var immersiveTabBarInsetProvider: ((String) -> Double?)?

    nonisolated public static func getImmersiveTabBarInset(appid: RustStr, callback_id: UInt64) {
        let appId = appid.toString()
        Task { @MainActor in
            guard let inset = immersiveTabBarInsetProvider?(appId), inset.isFinite, inset >= 0 else {
                let _ = onCallback(callback_id, true, "null")
                return
            }
            let _ = onCallback(callback_id, true, String(format: "%.2f", inset))
        }
    }
    /// Host-registered capsule geometry, in the lxapp page's CSS pixel space.
    /// A plain macOS host draws no capsule and leaves this nil; the Runner's
    /// simulated phone chrome registers its floating pill here.
    @MainActor
    public static var capsuleRectProvider: ((String) -> [String: Double]?)?

    /// Get capsule rect with async callback pattern (macOS: answered by the
    /// host's provider — the capsule is host chrome, only the host can measure it)
    nonisolated public static func getCapsuleRect(appid: RustStr, callback_id: UInt64) {
        let appId = appid.toString()
        Task { @MainActor in
            guard let rect = capsuleRectProvider?(appId),
                  let jsonData = try? JSONSerialization.data(withJSONObject: rect, options: []),
                  let jsonString = String(data: jsonData, encoding: .utf8) else {
                let _ = onCallback(callback_id, true, "null")
                return
            }
            let _ = onCallback(callback_id, true, jsonString)
        }
    }
    #endif
}

// MARK: - iOS Capsule UI

#if os(iOS)
private enum CapsuleMetrics {
    static let height: CGFloat = 32
    static let buttonWidth: CGFloat = 38
    static let dividerWidth: CGFloat = 0.5
    static let dividerHeight: CGFloat = 20
    static let iconMaxWidth: CGFloat = 28
    static let iconMaxHeight: CGFloat = 20
    static let edgePadding: CGFloat = 4
    static let totalWidth: CGFloat =
        buttonWidth * 2 + dividerWidth + edgePadding * 2
}

private struct CapsuleIcon: View {
    let name: String
    let foregroundColor: Color

    var body: some View {
        if let image = LxIcon.image(named: name) {
            Image(uiImage: image.withRenderingMode(.alwaysTemplate))
                .resizable()
                .aspectRatio(contentMode: .fit)
                .frame(
                    maxWidth: CapsuleMetrics.iconMaxWidth,
                    maxHeight: CapsuleMetrics.iconMaxHeight
                )
                .foregroundColor(foregroundColor)
        }
    }
}

private struct CapsuleInteractionButtonStyle: ButtonStyle {
    let interactionColor: Color

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .background(configuration.isPressed ? interactionColor : Color.clear)
    }
}

struct LxAppUnifiedCapsuleView: View {
    let onMoreTapped: () -> Void
    let onCloseTapped: () -> Void
    @ObservedObject private var stateManager: NavigationBarStateManager

    init(stateManager: NavigationBarStateManager = .shared, onMoreTapped: @escaping () -> Void, onCloseTapped: @escaping () -> Void) {
        self.stateManager = stateManager
        self.onMoreTapped = onMoreTapped
        self.onCloseTapped = onCloseTapped
    }

    var body: some View {
        HStack(spacing: 0) {
            // More button
            Button(action: onMoreTapped) {
                CapsuleIcon(name: "icon_capsule_menu", foregroundColor: foregroundColor)
            }
            .accessibilityLabel(L10n.string("lx_capsule_more"))
            .frame(width: CapsuleMetrics.buttonWidth, height: CapsuleMetrics.height)
            .contentShape(Rectangle())
            .buttonStyle(CapsuleInteractionButtonStyle(interactionColor: interactionColor))
            .hostChrome("More", press: onMoreTapped)

            // Separator
            Rectangle()
                .fill(dividerColor)
                .frame(width: CapsuleMetrics.dividerWidth, height: CapsuleMetrics.dividerHeight)

            // Close button
            Button(action: onCloseTapped) {
                CapsuleIcon(name: "icon_capsule_close", foregroundColor: foregroundColor)
            }
            .accessibilityLabel(L10n.string("lx_common_close"))
            .frame(width: CapsuleMetrics.buttonWidth, height: CapsuleMetrics.height)
            .contentShape(Rectangle())
            .buttonStyle(CapsuleInteractionButtonStyle(interactionColor: interactionColor))
            .hostChrome("Close", press: onCloseTapped)
        }
        .padding(.horizontal, CapsuleMetrics.edgePadding)
        .frame(width: CapsuleMetrics.totalWidth, height: CapsuleMetrics.height)
        .background(
            Capsule().fill(backgroundColor)
        )
        .clipShape(Capsule())
        .overlay(
            Capsule().stroke(dividerColor, lineWidth: 0.5)
        )
        .shadow(color: .black.opacity(0.1), radius: 2, x: 0, y: 1)
    }

    private var backgroundColor: Color {
        Color(PlatformColor(argb: stateManager.currentState?.capsule_background_color ?? 0xFFFFFFFF))
    }

    private var foregroundColor: Color {
        Color(PlatformColor(argb: stateManager.currentState?.capsule_foreground_color ?? 0xFF000000))
    }

    private var dividerColor: Color {
        Color(PlatformColor(argb: stateManager.currentState?.capsule_divider_color ?? 0xFFD1D1D6))
    }

    private var interactionColor: Color {
        Color(PlatformColor(argb: stateManager.currentState?.capsule_interaction_color ?? 0xFFE5E5EA))
    }
}
#endif
