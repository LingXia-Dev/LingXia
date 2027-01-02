import Foundation
import OSLog

#if os(iOS)
import UIKit

private let splashLog = OSLog(subsystem: "LingXia", category: "Splash")

/// Runtime half of the launch screen: covers the screen from the home app's
/// cold start until its page first renders, drawing the same composition the
/// generated launch storyboard just handed over — the bundled art that suits the
/// window, else the icon, on the brand ground — so there is nothing to see at the handoff. Dismissed by
/// the runtime's onHomeFirstReady signal, or handed to the host's campaign
/// screen first, with a timeout fallback so a broken page never leaves it
/// stuck.
///
/// It lives in its own window above the app's: the host swaps the app
/// window's `rootViewController` (and may present the lxapp manager modally)
/// right after startup, either of which would bury a plain subview overlay.
///
/// Assets are looked up by the names the CLI generates
/// (`LingXiaSplashBackground` color, `LingXiaSplash` upright and
/// `LingXiaSplashLandscape` landscape art, `LingXiaSplashMark` icon). Without them the window background stays until first draw.
///
/// The art is one face in every appearance; the ground is its edge colour, or
/// without art the host theme's canvas for the appearance the OS frame drew.
@MainActor
enum LingXiaSplashOverlay {
    private static let timeoutSeconds: TimeInterval = 6
    /// The lift, and the campaign's fade-in. Both match Android and Harmony
    /// to the millisecond: one launch experience, three renderers.
    private static let liftSeconds: TimeInterval = 0.3
    private static let campaignFadeSeconds: TimeInterval = 0.2

    private static var splashWindow: UIWindow?
    private static var plainBackground = false
    private static var shownThisProcess = false
    private static var homeReadySeen = false
    private static var shownAt: CFAbsoluteTime = 0
    /// True from the campaign's first frame until the layer lifts — the
    /// countdown's own guard, and what tells the launch watchdog to stand down.
    private static var campaignActive = false

    /// Cover the screen at host startup, resolving the active scene's window.
    /// Idempotent — safe to call from every plausible cold-start entry point.
    static func attachIfNeeded() {
        guard !shownThisProcess, !homeReadySeen else { return }
        let window = UIApplication.shared.connectedScenes
            .compactMap { $0 as? UIWindowScene }
            .first?
            .windows
            .first
        guard let window else {
            os_log("splash skipped: no window yet", log: splashLog, type: .info)
            return
        }
        attachIfNeeded(to: window)
    }

    /// Cover the cold start until the first page draws.
    private static func attachIfNeeded(to window: UIWindow) {
        guard !shownThisProcess, !homeReadySeen else { return }
        guard let scene = window.windowScene else {
            os_log("splash skipped: no window scene", log: splashLog, type: .info)
            return
        }
        // The appearance the launch frame is already showing. Everything below
        // resolves against this one value, so the art, the mark and the ground
        // can never come from different schemes — and the frame this replaces
        // came from the same one. The runtime is told which won, so a campaign
        // can match it.
        let background = resolveBackground()
        plainBackground = background == nil
        if let background {
            LxAppCore.registerNativeHostAddonOnce()
            splashMarkLaunchFace(window.traitCollection.userInterfaceStyle == .dark)
            window.backgroundColor = background
        }

        let host = UIViewController()
        host.view.backgroundColor = background ?? window.backgroundColor ?? .systemBackground
        if !plainBackground {
            // The launch face, fully opaque from the very first frame — the
            // launch frame's handoff is the only transition onto it. Any fade
            // here would cross-blend the art with what sits beneath, a beat
            // the other platforms never show. Build-time art, deliberately:
            // nothing chosen at runtime can match a frame the OS composed
            // before this process existed.
            let face = LaunchFaceView(frame: host.view.bounds)
            face.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            host.view.addSubview(face)
        }

        let splash = UIWindow(windowScene: scene)
        splash.windowLevel = .normal + 100
        splash.rootViewController = host
        splash.isHidden = false

        splashWindow = splash
        shownThisProcess = true
        shownAt = CFAbsoluteTimeGetCurrent()
        os_log("splash shown", log: splashLog, type: .info)

        DispatchQueue.main.asyncAfter(deadline: .now() + timeoutSeconds) {
            // A campaign is on screen with a countdown of its own; the
            // watchdog exists for a boot that never finished, not for this.
            guard !campaignActive else { return }
            if splashWindow != nil {
                os_log("splash dismissed by timeout", log: splashLog, type: .error)
            }
            dismiss()
        }
    }

    /// Runtime signal (via `LxApp.onHomeFirstReady`): home page rendered its first frame.
    static func notifyHomeReady() {
        homeReadySeen = true
        dismiss()
    }

    /// Runtime signal (via `LxApp.showSplashCampaign`): the home page is ready
    /// and the host has a screen of its own to show first. The launch layer
    /// stays up and takes the campaign's art with a skippable countdown, so
    /// there is never a gap between the two.
    static func showCampaign(path: String, durationMs: UInt32) {
        homeReadySeen = true
        guard let splash = splashWindow, let host = splash.rootViewController,
              let art = UIImage(contentsOfFile: path)
        else {
            // Unreadable art is not worth a stuck launch.
            dismiss()
            return
        }

        let view = UIImageView(image: art)
        view.frame = host.view.bounds
        view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.contentMode = .scaleAspectFill
        view.clipsToBounds = true
        view.alpha = 0
        host.view.addSubview(view)

        let skip = SplashSkipButton(seconds: Int(ceil(Double(durationMs) / 1000)))
        skip.alpha = 0
        skip.onTap = { dismiss() }
        host.view.addSubview(skip)
        skip.pin(toTopTrailingOf: host.view)

        // Fades in, unlike the launch face: this beat is content arriving, and
        // a cut here would read as the launch stuttering.
        UIView.animate(withDuration: campaignFadeSeconds) {
            view.alpha = 1
            skip.alpha = 1
        }
        campaignActive = true
        scheduleCampaignTick(skip)
        DispatchQueue.main.asyncAfter(
            deadline: .now() + TimeInterval(durationMs) / 1000
        ) {
            guard campaignActive else { return }
            dismiss()
        }
    }

    /// One second at a time rather than a repeating timer: the tick has to run
    /// on the main actor, and re-arming from inside it keeps the whole
    /// countdown there without handing a timer across isolation.
    private static func scheduleCampaignTick(_ skip: SplashSkipButton) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
            MainActor.assumeIsolated {
                guard campaignActive else { return }
                if skip.seconds > 1 {
                    skip.tick()
                    scheduleCampaignTick(skip)
                }
            }
        }
    }

    private static func dismiss() {
        campaignActive = false
        guard let splash = splashWindow else { return }
        splashWindow = nil
        if plainBackground {
            splash.isHidden = true
            return
        }
        os_log("splash dismissed after %{public}.2fs", log: splashLog, type: .info,
               CFAbsoluteTimeGetCurrent() - shownAt)
        // The face lifts away: a slight zoom under the fade reads as depth —
        // the home page is beneath it, not after it.
        UIView.animate(
            withDuration: liftSeconds,
            delay: 0,
            options: .curveEaseOut,
            animations: {
                splash.alpha = 0
                splash.rootViewController?.view.transform =
                    CGAffineTransform(scaleX: 1.06, y: 1.06)
            },
            completion: { _ in splash.isHidden = true }
        )
    }

    /// The ground from Info.plist (the art's edge, else the host theme's
    /// canvas, light and dark), else the asset-catalog colour.
    /// Dynamic, so it is the ground the OS launch frame drew in this appearance.
    private static func resolveBackground() -> UIColor? {
        let info = Bundle.main
        if let lightHex = info.object(forInfoDictionaryKey: "LingXiaSplashBackground") as? String,
           let light = UIColor(lingXiaHex: lightHex) {
            let dark = (info.object(forInfoDictionaryKey: "LingXiaSplashBackgroundDark") as? String)
                .flatMap { UIColor(lingXiaHex: $0) } ?? light
            return UIColor { traits in traits.userInterfaceStyle == .dark ? dark : light }
        }
        return UIColor(named: "LingXiaSplashBackground")
    }
}

/// The bundled art that suits the view's size, else the icon. Chooses again when
/// the window turns.
@MainActor
private final class LaunchFaceView: UIView {
    private let upright = LaunchFaceView.bundleImage("LingXiaSplash")
    private let landscape = LaunchFaceView.bundleImage("LingXiaSplashLandscape")
    private let picture = UIImageView()
    private var face: LaunchFace?

    override init(frame: CGRect) {
        super.init(frame: frame)
        picture.clipsToBounds = true
        addSubview(picture)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.width > 0, bounds.height > 0 else { return }
        let scale = max(traitCollection.displayScale, 1)
        let next = LaunchFace.choose(
            width: Int((bounds.width * scale).rounded()),
            height: Int((bounds.height * scale).rounded()),
            scale: scale,
            image: upright.map { (width: Int($0.size.width), height: Int($0.size.height)) },
            hasLandscape: landscape != nil
        )
        if next != face {
            face = next
            picture.contentMode = next == .icon ? .scaleAspectFit : .scaleAspectFill
            picture.image = switch next {
            case .image: upright
            case .landscape: landscape
            case .icon: Self.bundleImage("LingXiaSplashMark")
            }
        }
        guard next == .icon, let icon = picture.image else {
            picture.frame = bounds
            return
        }
        // Three pixels to a point, as the launch storyboard draws it.
        let size = CGSize(width: icon.size.width / 3, height: icon.size.height / 3)
        picture.frame = CGRect(
            x: (bounds.width - size.width) / 2,
            y: (bounds.height - size.height) / 2,
            width: size.width,
            height: size.height
        )
    }

    /// Plain bundle resources, deliberately not the catalog: `actool` is an
    /// external tool that can fail and leave the compiled catalog out of the
    /// app, and the overlay must not lose its images when it does.
    private static func bundleImage(_ name: String) -> UIImage? {
        guard let url = Bundle.main.url(forResource: name, withExtension: "png") else {
            return nil
        }
        return UIImage(contentsOfFile: url.path)
    }
}

/// The campaign's countdown, and the only way past it. A skip control that is
/// hard to hit is the same as no skip control, so it is a full pill with a
/// generous tap target, clear of the status bar.
@MainActor
private final class SplashSkipButton: UIControl {
    private(set) var seconds: Int
    private let label = UILabel()
    var onTap: (() -> Void)?

    init(seconds: Int) {
        self.seconds = max(1, seconds)
        super.init(frame: .zero)
        backgroundColor = UIColor(white: 0, alpha: 0.4)
        layer.cornerRadius = 14
        label.textColor = .white
        label.font = .systemFont(ofSize: 13)
        label.textAlignment = .center
        label.translatesAutoresizingMaskIntoConstraints = false
        addSubview(label)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12),
            label.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12),
            label.topAnchor.constraint(equalTo: topAnchor, constant: 6),
            label.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -6),
        ])
        addTarget(self, action: #selector(tapped), for: .touchUpInside)
        render()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    func tick() {
        seconds -= 1
        render()
    }

    private func render() {
        let skip = L10n.string("lx_splash_skip")
        label.text = "\(skip) \(max(0, seconds))"
    }

    @objc private func tapped() {
        onTap?()
    }

    func pin(toTopTrailingOf parent: UIView) {
        translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            trailingAnchor.constraint(equalTo: parent.safeAreaLayoutGuide.trailingAnchor, constant: -16),
            topAnchor.constraint(equalTo: parent.safeAreaLayoutGuide.topAnchor, constant: 12),
        ])
    }
}

extension UIColor {
    /// Parse `#RRGGBB` as the CLI writes it — into Info.plist for the splash
    /// ground, and into `app.json` for the host theme the page canvas reads.
    convenience init?(lingXiaHex hex: String) {
        var value = hex.trimmingCharacters(in: .whitespacesAndNewlines)
        if value.hasPrefix("#") { value.removeFirst() }
        guard value.count == 6, let rgb = UInt32(value, radix: 16) else { return nil }
        self.init(
            red: CGFloat((rgb >> 16) & 0xFF) / 255,
            green: CGFloat((rgb >> 8) & 0xFF) / 255,
            blue: CGFloat(rgb & 0xFF) / 255,
            alpha: 1
        )
    }
}

#else

/// Both signals reveal the first window once its page or cover has drawn.
@MainActor
enum LingXiaSplashOverlay {
    static var homeReadySeen = false

    static func notifyHomeReady() {
        homeReadySeen = true
        LxAppActiveHost.activeShell?.launchRevealed()
    }

    static func showCampaign(path: String, durationMs: UInt32) { notifyHomeReady() }
}

#endif
