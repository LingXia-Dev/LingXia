import Foundation
import os.log

#if os(iOS)
import UIKit
#elseif os(macOS)
import AppKit
#endif

#if os(iOS)
/// The scrim of an open menu; it and the menu on it follow the current lxapp's scheme.
@MainActor
private final class CapsuleMenuBackdrop: UIView {
    override init(frame: CGRect) {
        super.init(frame: frame)
        applyScheme()
        NotificationCenter.default.addObserver(
            self, selector: #selector(applyScheme), name: .navBarStateChanged, object: nil)
    }

    required init?(coder: NSCoder) { nil }

    @objc private func applyScheme() {
        overrideUserInterfaceStyle = LxAppAppearanceRegistry.overlayIsDark() ? .dark : .light
    }
}
#endif

/// Capsule Menu Bottom Sheet
/// Shows LxApp info and action buttons when clicking the 3-dots capsule button
class LxAppCapsuleMenu {

    private static let log = OSLog(subsystem: "LingXia", category: "CapsuleMenu")

    private static let sheetContainerTag = 1001

    #if os(iOS)
    /// Show capsule menu for an LxApp
    static func show(appId: String) {
        let appInfo = getLxAppInfo(appId)
        if appInfo.app_name.toString().isEmpty {
            LXLog.error("Failed to get LxApp info for: \(appId)", category: "CapsuleMenu", appId: appId)
            return
        }

        DispatchQueue.main.async {
            showIOSCapsuleMenu(appId: appId, appInfo: appInfo)
        }
    }
    @MainActor
    private static func showIOSCapsuleMenu(appId: String, appInfo: LxAppInfo) {
        guard let windowScene = UIApplication.shared.connectedScenes.first as? UIWindowScene,
              let window = windowScene.windows.first(where: { $0.isKeyWindow }) ?? windowScene.windows.first
        else {
            LXLog.error("Could not find a window", category: "CapsuleMenu", appId: appId)
            return
        }

        // Over the whole window, as Android and Harmony draw it: over an lxapp sheet too,
        // whose own view is shorter than the screen.
        let menuView = createCapsuleMenuView(appId: appId, appInfo: appInfo)
        presentCapsuleMenu(menuView, in: window)
    }

    @MainActor
    private static func createCapsuleMenuView(appId: String, appInfo: LxAppInfo) -> UIView {
        // Extract info strings
        let appName = appInfo.app_name.toString()
        let version = appInfo.version.toString()
        let releaseType = appInfo.release_type.toString()

        let palette = LxAppAppearanceRegistry.overlayColors
        let backgroundView = CapsuleMenuBackdrop(frame: UIScreen.main.bounds)
        backgroundView.backgroundColor = palette.scrim
        backgroundView.alpha = 0

        let containerView = UIView()
        containerView.tag = sheetContainerTag
        containerView.backgroundColor = palette.surface
        containerView.layer.cornerRadius = 16
        containerView.layer.maskedCorners = [.layerMinXMinYCorner, .layerMaxXMinYCorner]
        containerView.translatesAutoresizingMaskIntoConstraints = false

        // Header: App name and version on one line
        let headerView = createHeaderView(
            appName: appName, version: version, releaseType: releaseType, palette: palette)
        containerView.addSubview(headerView)

        // Separator
        let separator = createSeparator(palette: palette)
        containerView.addSubview(separator)

        // Action grid
        let buttonsGrid = createButtonsGrid(
            appId: appId, backgroundView: backgroundView, palette: palette)
        containerView.addSubview(buttonsGrid)

        // Full-screen dismiss area behind the bottom sheet.
        let dismissControl = UIControl()
        dismissControl.translatesAutoresizingMaskIntoConstraints = false
        backgroundView.addSubview(dismissControl)

        // Layout
        NSLayoutConstraint.activate([
            dismissControl.topAnchor.constraint(equalTo: backgroundView.topAnchor),
            dismissControl.leadingAnchor.constraint(equalTo: backgroundView.leadingAnchor),
            dismissControl.trailingAnchor.constraint(equalTo: backgroundView.trailingAnchor),
            dismissControl.bottomAnchor.constraint(equalTo: backgroundView.bottomAnchor),

            headerView.topAnchor.constraint(equalTo: containerView.topAnchor, constant: 16),
            headerView.leadingAnchor.constraint(equalTo: containerView.leadingAnchor, constant: 20),
            headerView.trailingAnchor.constraint(equalTo: containerView.trailingAnchor, constant: -20),

            separator.topAnchor.constraint(equalTo: headerView.bottomAnchor, constant: 12),
            separator.leadingAnchor.constraint(equalTo: containerView.leadingAnchor),
            separator.trailingAnchor.constraint(equalTo: containerView.trailingAnchor),
            separator.heightAnchor.constraint(equalToConstant: 1),

            buttonsGrid.topAnchor.constraint(equalTo: separator.bottomAnchor, constant: 12),
            buttonsGrid.leadingAnchor.constraint(equalTo: containerView.leadingAnchor, constant: 20),
            buttonsGrid.trailingAnchor.constraint(equalTo: containerView.trailingAnchor, constant: -20),
            // Clear of the home indicator: the menu runs to the bottom edge.
            buttonsGrid.bottomAnchor.constraint(
                equalTo: containerView.safeAreaLayoutGuide.bottomAnchor, constant: -16)
        ])

        let dismissAction = ActionWrapper {
            dismissCapsuleMenu(backgroundView) {}
        }
        objc_setAssociatedObject(
            dismissControl,
            &AssociatedKeys.dismissActionKey,
            dismissAction,
            .OBJC_ASSOCIATION_RETAIN_NONATOMIC
        )
        dismissControl.addTarget(
            dismissAction,
            action: #selector(ActionWrapper.execute),
            for: .touchUpInside
        )

        backgroundView.addSubview(containerView)

        return backgroundView
    }

    @MainActor
    private static func createHeaderView(
        appName: String,
        version: String,
        releaseType: String,
        palette: LxAppAppearanceRegistry.OverlayColors
    ) -> UIView {
        let headerView = UIView()
        headerView.translatesAutoresizingMaskIntoConstraints = false
        headerView.clipsToBounds = false

        // App name truncates first so the version and badge stay on one line.
        let nameLabel = UILabel()
        nameLabel.text = appName
        nameLabel.font = .boldSystemFont(ofSize: 16)
        nameLabel.textColor = palette.title
        nameLabel.lineBreakMode = .byTruncatingTail
        nameLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        nameLabel.translatesAutoresizingMaskIntoConstraints = false

        // Separator (·)
        let dotLabel = UILabel()
        dotLabel.text = " · "
        dotLabel.font = .systemFont(ofSize: 16)
        dotLabel.textColor = palette.secondary
        dotLabel.setContentCompressionResistancePriority(.required, for: .horizontal)
        dotLabel.translatesAutoresizingMaskIntoConstraints = false

        // Version
        let versionLabel = UILabel()
        versionLabel.text = version
        versionLabel.font = .systemFont(ofSize: 14)
        versionLabel.textColor = palette.secondary
        versionLabel.setContentCompressionResistancePriority(.required, for: .horizontal)
        versionLabel.translatesAutoresizingMaskIntoConstraints = false

        headerView.addSubview(nameLabel)
        headerView.addSubview(dotLabel)
        headerView.addSubview(versionLabel)

        var constraints: [NSLayoutConstraint] = [
            nameLabel.leadingAnchor.constraint(equalTo: headerView.leadingAnchor),
            nameLabel.centerYAnchor.constraint(equalTo: headerView.centerYAnchor),

            dotLabel.leadingAnchor.constraint(equalTo: nameLabel.trailingAnchor),
            dotLabel.centerYAnchor.constraint(equalTo: headerView.centerYAnchor),

            versionLabel.leadingAnchor.constraint(equalTo: dotLabel.trailingAnchor),
            versionLabel.centerYAnchor.constraint(equalTo: headerView.centerYAnchor),
            versionLabel.trailingAnchor.constraint(lessThanOrEqualTo: headerView.trailingAnchor),

            headerView.heightAnchor.constraint(equalToConstant: 24)
        ]

        if let badge = releaseBadge(for: releaseType) {
            let badgeLabel = UILabel()
            badgeLabel.text = badge.text
            badgeLabel.font = .systemFont(ofSize: 10, weight: .semibold)
            badgeLabel.textColor = badge.textColor
            badgeLabel.backgroundColor = badge.backgroundColor
            badgeLabel.textAlignment = .center
            badgeLabel.layer.cornerRadius = 8
            badgeLabel.layer.masksToBounds = true
            badgeLabel.translatesAutoresizingMaskIntoConstraints = false

            headerView.addSubview(badgeLabel)

            badgeLabel.setContentCompressionResistancePriority(.required, for: .horizontal)
            constraints.append(contentsOf: [
                badgeLabel.leadingAnchor.constraint(equalTo: versionLabel.trailingAnchor, constant: 4),
                badgeLabel.centerYAnchor.constraint(equalTo: versionLabel.centerYAnchor),
                badgeLabel.heightAnchor.constraint(equalToConstant: 16),
                badgeLabel.trailingAnchor.constraint(lessThanOrEqualTo: headerView.trailingAnchor),
                badgeLabel.widthAnchor.constraint(greaterThanOrEqualToConstant: 34)
            ])
        }

        NSLayoutConstraint.activate(constraints)

        return headerView
    }

    @MainActor
    private static func releaseBadge(for releaseType: String) -> (text: String, textColor: UIColor, backgroundColor: UIColor)? {
        switch releaseType.lowercased() {
        case "draft":
            // The lxapp's scheme, as the rest of the menu's palette, not the system's.
            if LxAppAppearanceRegistry.overlayIsDark() {
                return ("DFT", UIColor(red: 0.58, green: 0.77, blue: 0.99, alpha: 1.0),
                        UIColor(red: 0.12, green: 0.23, blue: 0.37, alpha: 1.0))
            }
            return ("DFT", UIColor(red: 0.11, green: 0.31, blue: 0.85, alpha: 1.0),
                    UIColor(red: 0.86, green: 0.92, blue: 0.99, alpha: 1.0))
        default:
            return nil
        }
    }

    @MainActor
    private static func createButtonsGrid(
        appId: String,
        backgroundView: UIView,
        palette: LxAppAppearanceRegistry.OverlayColors
    ) -> UIView {
        typealias Action = (iconName: String?, iconPath: String?, title: String, token: String, isDestructive: Bool)
        let snapshot = LxAppMoreActionSnapshot.load(appId: appId)
        let customActions: [Action] = snapshot.items.enumerated().map { index, item in
            (nil, item.iconPath.isEmpty ? String?.none : item.iconPath, item.label, snapshot.token(at: index), false)
        }
        let systemActions: [Action] = [
            ("icon_clean_cache", nil, L10n.string("lx_capsule_clean_cache"), "clean_cache_restart", false),
            ("icon_restart", nil, L10n.string("lx_capsule_restart"), "restart", false),
            ("icon_uninstall", nil, L10n.string("lx_capsule_uninstall"), "uninstall", false)
        ]

        let grid = UIStackView()
        grid.axis = .vertical
        grid.distribution = .fill
        grid.spacing = 8
        grid.translatesAutoresizingMaskIntoConstraints = false

        let actions = systemActions + customActions
        for rowStart in stride(from: 0, to: actions.count, by: 5) {
            let row = UIStackView()
            row.axis = .horizontal
            row.distribution = .fillEqually
            row.spacing = 0

            for action in actions[rowStart..<min(rowStart + 5, actions.count)] {
                let button = createActionButton(
                    appId: appId,
                    iconName: action.iconName,
                    iconPath: action.iconPath,
                    title: action.title,
                    isDestructive: action.isDestructive,
                    palette: palette
                ) {
                    dismissCapsuleMenu(backgroundView) {
                        _ = onLxappEvent(appId, LxAppEvent.capsuleClick, action.token)
                    }
                }
                row.addArrangedSubview(button)
            }
            row.heightAnchor.constraint(equalToConstant: 88).isActive = true
            grid.addArrangedSubview(row)
        }
        return grid
    }

    @MainActor
    private static func createActionButton(
        appId: String,
        iconName: String?,
        iconPath: String?,
        title: String,
        isDestructive: Bool,
        palette: LxAppAppearanceRegistry.OverlayColors,
        action: @escaping () -> Void
    ) -> UIView {
        let containerView = UIControl()
        containerView.translatesAutoresizingMaskIntoConstraints = false

        // Icon
        let iconView = UIImageView()
        if let iconPath {
            let resolved = resolveLxUri(appId, iconPath)?.toString() ?? iconPath
            let filePath = URL(string: resolved).flatMap { url in
                url.isFileURL ? url.path : nil
            } ?? resolved
            if let icon = UIImage(contentsOfFile: filePath) {
                iconView.image = icon.withRenderingMode(.alwaysTemplate)
            } else {
                let exists = FileManager.default.fileExists(atPath: filePath)
                let size = (try? FileManager.default.attributesOfItem(atPath: filePath)[.size]) ?? "unknown"
                LXLog.warn(
                    "More action icon failed to load: source=\(iconPath) resolved=\(resolved) path=\(filePath) exists=\(exists) size=\(size)",
                    category: "LxAppCapsuleMenu",
                    appId: appId
                )
            }
        } else if let iconName, let icon = LxIcon.image(named: iconName) {
            iconView.image = icon.withRenderingMode(.alwaysTemplate)
        }
        iconView.contentMode = .scaleAspectFit
        iconView.tintColor = isDestructive
            ? UIColor(red: 1.0, green: 0.23, blue: 0.19, alpha: 1)
            : palette.icon
        iconView.translatesAutoresizingMaskIntoConstraints = false

        // Title
        let titleLabel = UILabel()
        titleLabel.text = title
        titleLabel.font = .systemFont(ofSize: 13)
        titleLabel.textColor = isDestructive
            ? UIColor(red: 1.0, green: 0.23, blue: 0.19, alpha: 1)
            : palette.icon
        titleLabel.textAlignment = .center
        titleLabel.numberOfLines = 2
        titleLabel.lineBreakMode = .byWordWrapping
        titleLabel.translatesAutoresizingMaskIntoConstraints = false

        containerView.addSubview(iconView)
        containerView.addSubview(titleLabel)

        NSLayoutConstraint.activate([
            iconView.topAnchor.constraint(equalTo: containerView.topAnchor, constant: 12),
            iconView.centerXAnchor.constraint(equalTo: containerView.centerXAnchor),
            iconView.widthAnchor.constraint(equalToConstant: 24),
            iconView.heightAnchor.constraint(equalToConstant: 24),

            titleLabel.topAnchor.constraint(equalTo: iconView.bottomAnchor, constant: 6),
            titleLabel.leadingAnchor.constraint(equalTo: containerView.leadingAnchor, constant: 4),
            titleLabel.trailingAnchor.constraint(equalTo: containerView.trailingAnchor, constant: -4),
            titleLabel.bottomAnchor.constraint(equalTo: containerView.bottomAnchor, constant: -12)
        ])

        // Store action in a wrapper
        let actionWrapper = ActionWrapper(action: action)
        objc_setAssociatedObject(
            containerView,
            &AssociatedKeys.actionKey,
            actionWrapper,
            .OBJC_ASSOCIATION_RETAIN_NONATOMIC
        )
        containerView.addTarget(
            actionWrapper,
            action: #selector(ActionWrapper.execute),
            for: .touchUpInside
        )

        return containerView
    }

    @MainActor
    private static func createSeparator(palette: LxAppAppearanceRegistry.OverlayColors) -> UIView {
        let separator = UIView()
        separator.backgroundColor = palette.separator
        separator.translatesAutoresizingMaskIntoConstraints = false
        return separator
    }

    @MainActor
    private static func presentCapsuleMenu(_ menuView: UIView, in host: UIView) {
        guard let containerView = menuView.subviews.first(where: { $0.tag == sheetContainerTag }) else { return }

        host.addSubview(menuView)

        // Pinned to the host's edges, not the screen-sized frame it was made with.
        menuView.translatesAutoresizingMaskIntoConstraints = false
        containerView.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            menuView.topAnchor.constraint(equalTo: host.topAnchor),
            menuView.leadingAnchor.constraint(equalTo: host.leadingAnchor),
            menuView.trailingAnchor.constraint(equalTo: host.trailingAnchor),
            menuView.bottomAnchor.constraint(equalTo: host.bottomAnchor),

            containerView.leadingAnchor.constraint(equalTo: menuView.leadingAnchor),
            containerView.trailingAnchor.constraint(equalTo: menuView.trailingAnchor),
            containerView.bottomAnchor.constraint(equalTo: menuView.bottomAnchor)
        ])

        menuView.layoutIfNeeded()
        let offset = max(containerView.bounds.height, 1)

        // Initial position (offscreen)
        containerView.transform = CGAffineTransform(translationX: 0, y: offset)

        UIView.animate(withDuration: 0.3, delay: 0, options: .curveEaseOut) {
            menuView.alpha = 1
            containerView.transform = .identity
        }
    }

    @MainActor
    private static func dismissCapsuleMenu(_ menuView: UIView, completion: @escaping () -> Void) {
        guard let containerView = menuView.subviews.first(where: { $0.tag == sheetContainerTag }) else {
            completion()
            return
        }

        menuView.layoutIfNeeded()
        let offset = max(containerView.bounds.height, 1)

        UIView.animate(withDuration: 0.25, delay: 0, options: .curveEaseIn, animations: {
            menuView.alpha = 0
            containerView.transform = CGAffineTransform(translationX: 0, y: offset)
        }) { _ in
            menuView.removeFromSuperview()
            completion()
        }
    }
    #elseif os(macOS)
    /// Show capsule menu for an LxApp on macOS.
    /// Pops up a native NSMenu near the mouse cursor with the same actions as iOS.
    static func show(appId: String) {
        let appInfo = getLxAppInfo(appId)
        if appInfo.app_name.toString().isEmpty {
            LXLog.error("Failed to get LxApp info for: \(appId)", category: "CapsuleMenu", appId: appId)
            return
        }

        DispatchQueue.main.async {
            showMacOSCapsuleMenu(appId: appId, appInfo: appInfo)
        }
    }

    @MainActor
    private static func showMacOSCapsuleMenu(appId: String, appInfo: LxAppInfo) {
        let menu = buildMacOSCapsuleMenu(appId: appId, appInfo: appInfo)

        // Anchor the menu near the mouse location in the key window.
        guard let window = NSApp.keyWindow ?? NSApp.mainWindow,
              let contentView = window.contentView else {
            LXLog.error("Could not find active window/content view for capsule menu", category: "CapsuleMenu", appId: appId)
            return
        }

        let mouseInWindow = window.mouseLocationOutsideOfEventStream
        let mouseInView = contentView.convert(mouseInWindow, from: nil)
        menu.popUp(positioning: nil, at: mouseInView, in: contentView)
    }

    @MainActor
    private static func buildMacOSCapsuleMenu(appId: String, appInfo: LxAppInfo) -> NSMenu {
        let menu = NSMenu()
        menu.autoenablesItems = false

        // Header: app name + version + release badge.
        let appName = appInfo.app_name.toString()
        let version = appInfo.version.toString()
        let releaseType = appInfo.release_type.toString()

        var headerTitle = "\(appName) · v\(version)"
        switch releaseType.lowercased() {
        case "draft": headerTitle += "  [DRAFT]"
        default: break
        }

        let headerItem = NSMenuItem(title: headerTitle, action: nil, keyEquivalent: "")
        headerItem.isEnabled = false
        menu.addItem(headerItem)
        menu.addItem(NSMenuItem.separator())

        let target = MacCapsuleMenuTarget(appId: appId)
        // Retain the target on the menu so it outlives the popup.
        objc_setAssociatedObject(
            menu,
            &AssociatedKeys.macTargetKey,
            target,
            .OBJC_ASSOCIATION_RETAIN_NONATOMIC
        )

        // Clean Cache & Restart
        let cleanItem = NSMenuItem(
            title: L10n.string("lx_capsule_clean_cache"),
            action: #selector(MacCapsuleMenuTarget.cleanCacheClicked),
            keyEquivalent: ""
        )
        cleanItem.image = LxIcon.menuSymbol("icon_clean_cache")
        cleanItem.target = target
        menu.addItem(cleanItem)

        // Restart
        let restartItem = NSMenuItem(
            title: L10n.string("lx_capsule_restart"),
            action: #selector(MacCapsuleMenuTarget.restartClicked),
            keyEquivalent: ""
        )
        restartItem.image = LxIcon.menuSymbol("icon_restart")
        restartItem.target = target
        menu.addItem(restartItem)

        // Uninstall (only for non-home lxapps)
        if !LxAppCore.isHomeLxApp(appId) {
            menu.addItem(NSMenuItem.separator())
            let uninstallItem = NSMenuItem(
                title: L10n.string("lx_capsule_uninstall"),
                action: #selector(MacCapsuleMenuTarget.uninstallClicked),
                keyEquivalent: ""
            )
            uninstallItem.image = LxIcon.menuSymbol("icon_uninstall")
            uninstallItem.target = target
            menu.addItem(uninstallItem)
        }

        let snapshot = LxAppMoreActionSnapshot.load(appId: appId)
        if !snapshot.items.isEmpty {
            menu.addItem(NSMenuItem.separator())
            for (index, item) in snapshot.items.enumerated() {
                let customItem = NSMenuItem(
                    title: item.label,
                    action: #selector(MacCapsuleMenuTarget.moreActionClicked(_:)),
                    keyEquivalent: ""
                )
                customItem.image = LxIcon.menuImage(fromPath: item.iconPath)
                customItem.representedObject = snapshot.token(at: index)
                customItem.target = target
                menu.addItem(customItem)
            }
        }

        return menu
    }
    #else
    public static func show(appId: String) {
        os_log("%@", log: Self.log, type: .info, "Capsule menu is not implemented on this platform for \(appId)")
    }
    #endif
}

#if os(macOS)
/// Target object for macOS capsule menu items.
/// Held by the menu via associated object to stay alive during popup.
private final class MacCapsuleMenuTarget: NSObject {
    let appId: String

    init(appId: String) {
        self.appId = appId
    }

    @objc func cleanCacheClicked() {
        _ = onLxappEvent(appId, LxAppEvent.capsuleClick, "clean_cache_restart")
    }

    @objc func restartClicked() {
        _ = onLxappEvent(appId, LxAppEvent.capsuleClick, "restart")
    }

    @objc func uninstallClicked() {
        _ = onLxappEvent(appId, LxAppEvent.capsuleClick, "uninstall")
    }

    @objc func moreActionClicked(_ sender: NSMenuItem) {
        guard let token = sender.representedObject as? String else { return }
        DispatchQueue.main.async { [appId] in
            _ = onLxappEvent(appId, LxAppEvent.capsuleClick, token)
        }
    }
}
#endif

// MARK: - Helper Classes

#if os(iOS)
private class ActionWrapper {
    let action: () -> Void

    init(action: @escaping () -> Void) {
        self.action = action
    }

    @objc func execute() {
        action()
    }
}
#endif

@MainActor
private struct AssociatedKeys {
    #if os(iOS)
    static var actionKey: UInt8 = 0
    static var dismissActionKey: UInt8 = 0
    #endif
    #if os(macOS)
    static var macTargetKey: UInt8 = 0
    #endif
}
