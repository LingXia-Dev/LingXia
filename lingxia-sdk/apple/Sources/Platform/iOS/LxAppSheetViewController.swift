#if os(iOS)
import UIKit
import os.log

/// Wire-decoded sheet configuration for `LxAppOpenMode::Sheet` (70% bottom sheet by default).
internal struct LxAppSheetOptions {
    static let defaultHeightRatio: CGFloat = 0.7
    static let minHeightRatio: CGFloat = 0.4
    static let maxHeightRatio: CGFloat = 0.9

    let heightRatio: CGFloat
    let expandable: Bool
    let dismissible: Bool

    static let `default` = LxAppSheetOptions(
        heightRatio: defaultHeightRatio,
        expandable: true,
        dismissible: true
    )

    static func parse(from wireJson: String) -> LxAppSheetOptions {
        guard !wireJson.isEmpty,
              let data = wireJson.data(using: .utf8),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .default
        }
        let rawRatio = (obj["heightRatio"] as? Double).map { CGFloat($0) } ?? defaultHeightRatio
        let clamped = min(max(rawRatio, minHeightRatio), maxHeightRatio)
        let expandable = obj["expandable"] as? Bool ?? true
        let dismissible = obj["dismissible"] as? Bool ?? true
        return LxAppSheetOptions(
            heightRatio: clamped,
            expandable: expandable,
            dismissible: dismissible
        )
    }
}

/// Hosts a single lxapp inside an edge-attached bottom sheet
/// (`LxAppSheetPresentationController`) while preserving the underlying host `LxAppViewController`.
@MainActor
internal final class LxAppSheetViewController: UIViewController,
    UIViewControllerTransitioningDelegate
{
    private static let log = OSLog(subsystem: "com.lingxia.sdk", category: "LxAppSheetVC")

    let appId: String
    let sessionId: UInt64
    var sheetOptions: LxAppSheetOptions
    let contentController: LxAppViewController

    private let line = CALayer()
    private let onDismiss: (String, UInt64, Bool) -> Void
    /// The instance id of the page it shows; empty for the one its lxapp shows.
    private var shownPage = ""
    private var dismissedNotified = false
    /// Set as soon as a dismissal starts, before UIKit reports `isBeingDismissed`.
    var isDismissing: Bool { dismissedNotified }
    private var afterDismiss: [() -> Void] = []

    /// Run `action` once this sheet has left the screen; a replacement sheet presented
    /// while this one animates out would be dropped by UIKit.
    func whenDismissed(_ action: @escaping () -> Void) {
        if presentingViewController == nil && dismissedNotified {
            action()
        } else {
            afterDismiss.append(action)
        }
    }

    init(
        appId: String,
        sessionId: UInt64,
        options: LxAppSheetOptions,
        onDismiss: @escaping (String, UInt64, Bool) -> Void
    ) {
        self.appId = appId
        self.sessionId = sessionId
        self.sheetOptions = options
        self.contentController = LxAppViewController()
        self.onDismiss = onDismiss
        super.init(nibName: nil, bundle: nil)
        modalPresentationStyle = .custom
        transitioningDelegate = self
        isModalInPresentation = !options.dismissible
        contentController.sheetDismissHandler = { [weak self] closedAppId, _, notifyRuntime in
            guard let self, closedAppId == self.appId else { return }
            self.dismissSheet(notifyRuntime: notifyRuntime)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        updateFloor()
        NotificationCenter.default.addObserver(
            self, selector: #selector(updateFloor), name: .tabBarStateChanged, object: nil)
        registerForTraitChanges([UITraitUserInterfaceStyle.self, HostRolesTrait.self]) {
            (controller: LxAppSheetViewController, _) in controller.updateFloor()
        }
        addChild(contentController)
        // Only the inner view clips, so the shadow can extend above the sheet.
        for layer in [view.layer, contentController.view.layer] {
            layer.cornerRadius = LxAppSheetMetrics.cornerRadius
            layer.cornerCurve = .continuous
            layer.maskedCorners = [.layerMinXMinYCorner, .layerMaxXMinYCorner]
        }
        view.layer.shadowOpacity = 0.18
        view.layer.shadowRadius = 16
        view.layer.shadowOffset = .zero
        contentController.view.translatesAutoresizingMaskIntoConstraints = false
        contentController.view.clipsToBounds = true
        view.addSubview(contentController.view)
        NSLayoutConstraint.activate([
            contentController.view.topAnchor.constraint(equalTo: view.topAnchor),
            contentController.view.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            contentController.view.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            contentController.view.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        contentController.didMove(toParent: self)
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        guard let container = view.superview else { return }
        let corners = FloatCorners(region: container.bounds, card: view.frame, clip: nil)
        corners.placeLine(line, on: view.layer, scale: traitCollection.displayScale)
    }

    /// The sheet is the floor of the page it shows, seen until that draws.
    @objc private func updateFloor() {
        line.borderColor = LxAppAppearanceRegistry.surfaceLine(appId: appId)
        view.backgroundColor = WebViewManager.floor(appId: appId, shown: shownPage)
            ?? LxAppAppearanceRegistry.overlayColors.surface
    }

    /// Keep the sheet aligned with the presenting host orientation so a sheet never rotates the host.
    override var supportedInterfaceOrientations: UIInterfaceOrientationMask {
        presentingViewController?.supportedInterfaceOrientations ?? .portrait
    }

    func open(path: String, pageInstanceId: String?) {
        shownPage = pageInstanceId ?? ""
        loadViewIfNeeded()
        updateFloor()
        contentController.openLxApp(
            appId: appId,
            path: path,
            pageInstanceId: pageInstanceId,
            sessionId: sessionId
        )
    }

    /// Opened again while showing: the new call's options take effect.
    func apply(options: LxAppSheetOptions) {
        sheetOptions = options
        isModalInPresentation = !options.dismissible
        (presentationController as? LxAppSheetPresentationController)?.optionsDidChange()
    }

    func handleNavigation(path: String, pageInstanceId: String?, animationType: LxAppAnimation) {
        shownPage = pageInstanceId ?? ""
        updateFloor()
        contentController.handleNavigation(
            appId: appId,
            path: path,
            pageInstanceId: pageInstanceId,
            animationType: animationType
        )
    }

    func dismissSheet(notifyRuntime: Bool, animated: Bool = true) {
        guard !dismissedNotified else { return }
        dismissedNotified = true
        let finish = { [weak self] in
            guard let self else { return }
            self.contentController.releaseSheetHostedApp()
            self.onDismiss(self.appId, self.sessionId, notifyRuntime)
            self.runAfterDismiss()
        }
        if presentingViewController != nil {
            // Dismissing the sheet takes a picker shown over it down too, telling no delegate.
            SystemPickerGate.abandon(presentedBy: self)
            dismiss(animated: animated, completion: finish)
        } else {
            finish()
        }
    }

    // MARK: - UIViewControllerTransitioningDelegate

    func presentationController(
        forPresented presented: UIViewController,
        presenting: UIViewController?,
        source: UIViewController
    ) -> UIPresentationController? {
        LxAppSheetPresentationController(presentedViewController: presented, presenting: presenting)
    }

    func animationController(
        forPresented presented: UIViewController,
        presenting: UIViewController,
        source: UIViewController
    ) -> UIViewControllerAnimatedTransitioning? {
        LxAppSheetTransition(presenting: true)
    }

    func animationController(forDismissed dismissed: UIViewController)
        -> UIViewControllerAnimatedTransitioning?
    {
        LxAppSheetTransition(presenting: false)
    }

    /// Expanded or collapsed: GPU View (`useEnv()`) and WebView (`window.lxPageChrome`)
    /// re-measure viewport, insets, and capsule geometry.
    func detentDidChange() {
        view.setNeedsLayout()
        contentController.view.setNeedsLayout()
    }

    override func accessibilityPerformEscape() -> Bool {
        dismissByUser()
    }

    /// The user dismisses the sheet (a tap on the dim, a drag down, the escape gesture);
    /// false while it is not settled on screen. Closed at once, as the runtime's close is:
    /// a reopen during the slide-out gets a sheet of its own.
    func dismissByUser() -> Bool {
        guard presentingViewController != nil, !isBeingPresented, !isBeingDismissed,
              !dismissedNotified else { return false }
        guard !isModalInPresentation else { return true }
        os_log("Sheet dismissed by user for %@", log: Self.log, type: .info, appId)
        if iOSLxApp.activeSheetController === self {
            iOSLxApp.closeLxApp(appId: appId, sessionId: sessionId, notifyRuntime: true)
        } else {
            dismissSheet(notifyRuntime: true)
        }
        return true
    }

    private func runAfterDismiss() {
        let actions = afterDismiss
        afterDismiss.removeAll()
        actions.forEach { $0() }
    }
}
#endif
