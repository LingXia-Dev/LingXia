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

/// Hosts a single lxapp inside an iOS bottom sheet (`UISheetPresentationController`)
/// while preserving the underlying host `LxAppViewController`.
@MainActor
internal final class LxAppSheetViewController: UIViewController,
    UISheetPresentationControllerDelegate,
    UIAdaptivePresentationControllerDelegate
{
    private static let log = OSLog(subsystem: "com.lingxia.sdk", category: "LxAppSheetVC")
    private static let customDetentId = UISheetPresentationController.Detent.Identifier("lxAppSheet")

    let appId: String
    let sessionId: UInt64
    var sheetOptions: LxAppSheetOptions
    let contentController: LxAppViewController

    private let onDismiss: (String, UInt64, Bool) -> Void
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
        modalPresentationStyle = .pageSheet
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
        view.backgroundColor = .systemBackground
        view.clipsToBounds = true

        addChild(contentController)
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
        configureSheetPresentation()
    }

    /// Keep the sheet aligned with the presenting host orientation so a sheet never rotates the host.
    override var supportedInterfaceOrientations: UIInterfaceOrientationMask {
        presentingViewController?.supportedInterfaceOrientations ?? .portrait
    }

    func open(path: String, pageInstanceId: String?) {
        loadViewIfNeeded()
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
        guard let sheet = sheetPresentationController else { return }
        sheet.animateChanges { configureSheetPresentation() }
    }

    func handleNavigation(path: String, pageInstanceId: String?, animationType: LxAppAnimation) {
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
            dismiss(animated: animated, completion: finish)
        } else {
            finish()
        }
    }

    private func configureSheetPresentation() {
        guard let sheet = sheetPresentationController else { return }
        sheet.delegate = self
        sheet.prefersGrabberVisible = true
        sheet.preferredCornerRadius = 16
        sheet.prefersEdgeAttachedInCompactHeight = true
        sheet.widthFollowsPreferredContentSizeWhenEdgeAttached = false

        if #available(iOS 16.0, *) {
            let ratio = sheetOptions.heightRatio
            let custom = UISheetPresentationController.Detent.custom(identifier: Self.customDetentId) {
                context in
                context.maximumDetentValue * ratio
            }
            sheet.detents = sheetOptions.expandable ? [custom, .large()] : [custom]
            sheet.selectedDetentIdentifier = Self.customDetentId
        } else {
            sheet.detents = sheetOptions.expandable ? [.medium(), .large()] : [.medium()]
            sheet.selectedDetentIdentifier = .medium
        }
    }

    // MARK: - UISheetPresentationControllerDelegate / UIAdaptivePresentationControllerDelegate

    func sheetPresentationControllerDidChangeSelectedDetentIdentifier(
        _ sheetPresentationController: UISheetPresentationController
    ) {
        // Trigger layout so both GPU View (`useEnv()`) and WebView (`window.lxPageChrome`)
        // re-measure viewport, insets, and capsule geometry after expanding to full screen.
        view.setNeedsLayout()
        contentController.view.setNeedsLayout()
    }

    /// What a tap on the dimmed area does; false while the sheet is not settled on screen,
    /// when UIKit takes no tap there either.
    func dismissByUser() -> Bool {
        guard presentingViewController != nil, !isBeingPresented, !isBeingDismissed,
              !dismissedNotified else { return false }
        guard !isModalInPresentation else { return true }
        dismiss(animated: true) { [weak self] in
            guard let self, let controller = self.presentationController else { return }
            self.presentationControllerDidDismiss(controller)
        }
        return true
    }

    func presentationControllerDidDismiss(_ presentationController: UIPresentationController) {
        guard !dismissedNotified else { return }
        dismissedNotified = true
        os_log("Sheet dismissed by user for %@", log: Self.log, type: .info, appId)
        contentController.releaseSheetHostedApp()
        onDismiss(appId, sessionId, true)
        runAfterDismiss()
    }

    private func runAfterDismiss() {
        let actions = afterDismiss
        afterDismiss.removeAll()
        actions.forEach { $0() }
    }
}
#endif
