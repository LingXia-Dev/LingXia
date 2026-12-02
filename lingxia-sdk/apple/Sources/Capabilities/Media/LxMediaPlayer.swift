import Foundation
import AVFoundation
import os.log

#if os(iOS)
import UIKit

// Lightweight media player with built-in native controls.
// Designed to be reused by native components and other media scenarios.
private final class PlayerContainerView: UIView {
    weak var overlay: UIView?

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        // Allow popups (settings menu + scrim) to receive touches first
        for subview in subviews.reversed() where subview.tag == 9998 || subview.tag == 9999 {
            let localPoint = convert(point, to: subview)
            if let hit = subview.hitTest(localPoint, with: event) {
                return hit
            }
        }

        // Check overlay for tap catching and controls
        if let overlay = overlay,
           overlay.point(inside: convert(point, to: overlay), with: event) {
            let convertedPoint = convert(point, to: overlay)
            if let hit = overlay.hitTest(convertedPoint, with: event) {
                return hit
            }
        }

        return super.hitTest(point, with: event)
    }
}

/// Custom slider that uses pan gesture to bypass WKScrollView's gesture interference
private final class DebugSlider: UISlider {
    private var panGesture: UIPanGestureRecognizer!
    private var tapGesture: UITapGestureRecognizer!
    private var initialValue: Float = 0

    /// Callback for real-time scrubbing (called during pan with throttling)
    var onScrub: ((Float) -> Void)?
    /// Callback for final seek (called on pan end or tap)
    var onSeekComplete: ((Float) -> Void)?
    /// Callback for scrub start
    var onScrubStart: (() -> Void)?
    /// Callback for scrub end
    var onScrubEnd: (() -> Void)?

    private var lastScrubTime: TimeInterval = 0

    override init(frame: CGRect) {
        super.init(frame: frame)
        setupGestures()
    }

    required init?(coder: NSCoder) {
        super.init(coder: coder)
        setupGestures()
    }

    private func setupGestures() {
        // Pan gesture for dragging
        panGesture = UIPanGestureRecognizer(target: self, action: #selector(handlePan(_:)))
        panGesture.cancelsTouchesInView = true
        panGesture.delaysTouchesBegan = false
        addGestureRecognizer(panGesture)

        // Tap gesture for jumping to position
        tapGesture = UITapGestureRecognizer(target: self, action: #selector(handleTap(_:)))
        tapGesture.require(toFail: panGesture)
        addGestureRecognizer(tapGesture)
    }

    @objc private func handleTap(_ gesture: UITapGestureRecognizer) {
        let location = gesture.location(in: self)
        let trackRect = self.trackRect(forBounds: bounds)

        // Calculate value based on tap position
        let percentage = Float((location.x - trackRect.minX) / trackRect.width)
        let newValue = min(max(percentage, 0), 1)
        value = newValue

        onScrubStart?()
        sendActions(for: .touchDown)
        sendActions(for: .valueChanged)
        onSeekComplete?(newValue)
        onScrubEnd?()
        sendActions(for: .touchUpInside)
    }

    @objc private func handlePan(_ gesture: UIPanGestureRecognizer) {
        let trackRect = self.trackRect(forBounds: bounds)

        switch gesture.state {
        case .began:
            initialValue = value
            onScrubStart?()
            sendActions(for: .touchDown)

        case .changed:
            let location = gesture.location(in: self)
            let percentage = Float((location.x - trackRect.minX) / trackRect.width)
            let newValue = min(max(percentage, 0), 1)

            if newValue != value {
                value = newValue
                sendActions(for: .valueChanged)

                // Throttled scrub callback (every 100ms)
                let now = CACurrentMediaTime()
                if now - lastScrubTime > 0.1 {
                    lastScrubTime = now
                    onScrub?(newValue)
                }
            }

        case .ended, .cancelled:
            onSeekComplete?(value)
            onScrubEnd?()
            sendActions(for: .touchUpInside)

        default:
            break
        }
    }
}

private final class TapOverlayView: UIView {
    weak var tapTarget: UIView?

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        // First, try standard UIKit hitTest - this handles UISlider correctly
        let standardHit = super.hitTest(point, with: event)

        // If we found a control (button, slider, etc.), use it
        if let hit = standardHit, hit is UIControl {
            return hit
        }

        // If standard hitTest found something other than self, use it
        if let hit = standardHit, hit !== self {
            return hit
        }

        // Fallback to tap catcher for empty areas (to show/hide controls)
        if let target = tapTarget, bounds.contains(point) {
            return target
        }

        return standardHit
    }
}

@MainActor
final class LxMediaPlayer: NSObject {
    // Routine info/debug logging stays on os_log so it never crosses the FFI
    // host-log pipeline (that carries errors/warns only).
    private static let log = OSLog(subsystem: "LingXia", category: "Media")

    /// Route through the playback session so video is audible in silent mode.
    /// `.allowAirPlay` is only valid with `.playAndRecord`; pairing it with
    /// `.playback` is OSStatus -50 on some devices. `.moviePlayback` can also
    /// be rejected — fall back to `.default` rather than log an error and
    /// leave the session untouched.
    private static func activatePlaybackAudioSession() {
        let session = AVAudioSession.sharedInstance()
        let attempts: [(AVAudioSession.Mode, AVAudioSession.CategoryOptions)] = [
            (.moviePlayback, []),
            (.default, []),
        ]
        var lastError: Error?
        for (mode, options) in attempts {
            do {
                try session.setCategory(.playback, mode: mode, options: options)
                try session.setActive(true)
                return
            } catch {
                lastError = error
            }
        }
        if let lastError {
            LXLog.warn("MediaPlayer failed to set audio session", category: "Media", error: lastError)
        }
    }

    let view: UIView
    var onScrubStateChanged: ((Bool) -> Void)?
    private let container: PlayerContainerView

    private let playerLayer = AVPlayerLayer()
    private var player: AVPlayer?
    private var timeObserver: Any?
    private var statusObserver: NSKeyValueObservation?
    private var timeControlStatusObserver: NSKeyValueObservation?
    private var videoOutput: AVPlayerItemVideoOutput?
    private var displayLink: CADisplayLink?
    private let rawEventSink: ([String: Any]) -> Void
    private let typedEventSink: ((LxMediaEvent) -> Void)?

    // Config
    private var controlsEnabled = true  // HTML5 standard: show/hide all controls
    private var showProgressBar = true  // Show/hide progress bar
    private var isLiveContent = false   // Live content hides progress and disables seek
    private var showCloseButton = false // Only show in preview mode
    private var showFullscreenButton = true // Show fullscreen button
    private var loopEnabled = false // Loop playback when video ends (or whole playlist when playlist > 1)
    /// Sequential items; len > 1 means playlist mode. Each item can carry
    /// per-item display overrides (objectFit / rotateDegrees); when nil they
    /// inherit element-level values. JS `playlist: string[]` maps to items
    /// with nil overrides — lx-video keeps the same uniform display behavior.
    private var playlist: [LxMediaPlaylistItem] = []
    private var playlistIndex: Int = 0
    /// Whether the player auto-advances to the next playlist item on
    /// Ended / Error. lx-video needs this (the whole point of a playlist
    /// element). MediaPreview drives advance from the page UI and disables
    /// this — otherwise the player would queue the next video's audio
    /// behind whatever page the user is on.
    private var playlistAutoAdvance: Bool = true
    /// Bridges visual gaps during playlist transitions; see `LxMediaTransitionOverlay`.
    private lazy var transitionOverlay = LxMediaTransitionOverlay(host: view)
    private var transitionGeneration: UInt64 = 0
    private var videoGravity: AVLayerVideoGravity = .resizeAspectFill // Default to cover for native components
    private var configuredCornerRadius: CGFloat = 0
    private var displayRotationDegrees: Int = 0

    // State
    private var shouldShowControlsOnFirstPlay = false // Show controls on first play (for preview mode)
    private var currentLoadingURL: URL? // Loading or loaded; nil after a failure so the same URL loads again
    private var loadingSequence: UInt64 = 0 // Sequence number to identify stale callbacks

    // Quality and Speed
    private var availableQualities: [LxMediaQuality] = []
    private var currentQuality: String?
    private var availablePlaybackRates: [Double] = []
    private var currentPlaybackRate: Double = 1.0
    private var pendingRestoreAfterLoad: (time: CMTime, play: Bool)?

    // UI state
    private var controlsVisible = false
    private var controlsHideWorkItem: DispatchWorkItem?
    // Note: tapRecognizer removed - using tapCatcher button instead
    private var wasPlayingBeforeBackground = false
    private var isPausedByUser = false  // Track if user explicitly paused (vs buffering)
    private var firstFrameDisplayed = false
    // Once true, poster should NEVER show again (cold start only). Only stop() resets this.
    private var hasEverRenderedFrame = false
    private var waitingForFirstFrame = false
    private var desiredPlayWhenReady = false
    private var revealVideoWorkItem: DispatchWorkItem?
    private var forceRevealAttempts = 0
    private var pendingPlayEvent = false  // Delay play event until video actually starts
    private var lastTimeForPlayEvent: Double = -1  // Track time progression for play event

    // UI
    private let overlayView = TapOverlayView()
    private let topGradient = CAGradientLayer()
    private let bottomGradient = CAGradientLayer()
    private let topBar = UIView()
    private let bottomBar = UIView()
    private let playPauseButton = UIButton(type: .system)
    private let fullscreenButton = UIButton(type: .system)
    private let backButton = UIButton(type: .system)
    private let titleLabel = UILabel()
    private let timeLabel = UILabel() // Shows remaining or total time
    private let progressSlider = DebugSlider()
    private var isScrubbing = false
    private var wasPlayingOnScrubStart = false
    private var wasEndedOnScrubStart = false
    private var lastScrubTime: TimeInterval = 0
    private var isSeeking = false  // Track JS API seek in progress
    private var suppressWaitingUntil: TimeInterval = 0
    // Use DebugSlider to bypass WKScrollView pan-gesture interference (same reason as progressSlider).
    private let volumeSlider = DebugSlider()
    private let volumeButton = UIButton(type: .system)
    private let settingsButton = UIButton(type: .system)
    private let loadingIndicator = UIActivityIndicatorView(style: .large)
    private let tapCatcher = UIButton(type: .custom)
    private let posterImageView = UIImageView()

    // Fullscreen state
    private weak var originalSuperview: UIView?
    private var originalFrame: CGRect = .zero
    private var originalTransform: CGAffineTransform = .identity
    private var originalAutoresizingMask: UIView.AutoresizingMask = []
    private var isFullscreen = false
    private var isTransitioningFullscreen = false  // Flag to ignore updates during transition
    private var fullscreenWindow: UIWindow?
    private var fullscreenViewController: FullscreenPlayerViewController?

    // Poster state
    private var posterURL: URL?
    private var posterTask: Task<Void, Never>?
    private var lastTimeForPosterHide: Double = -1  // Track time for poster hiding (like HarmonyOS)
    private var pendingPosterHide = false  // Flag to delay poster hiding until time progresses
    private var streamDecoderActive = false
    private var streamCommandHandler: ((String, [String: Any]) -> Bool)?
    private var streamVolume: Float = 1.0
    private var streamMuted = false
    private var reportedVolumeState: (volume: Float, muted: Bool)?
    private var streamIsPlaying = false
    private var streamHasEnded = false
    private var urlHasEnded = false
    // Stream intent latch for "src is empty but user pressed play" before stream source is configured.
    private var pendingStreamPlayRequest = false
    private var pendingStreamSeekedSeconds: Double?
    private var streamComponentId: String?
    private var streamProgressTimer: DispatchSourceTimer?
    private var streamPlaybackBaseOffsetSeconds: Double = 0

    // Optional duration override for playback clips (seconds).
    // Used when the underlying player/stream does not report a reliable finite duration.
    private var overrideDurationSeconds: Double?
    private var hasExternalDurationOverride = false

    init(
        eventSink: @escaping ([String: Any]) -> Void,
        typedEventSink: ((LxMediaEvent) -> Void)? = nil
    ) {
        let container = PlayerContainerView(frame: .zero)
        self.container = container
        self.view = container
        self.rawEventSink = eventSink
        self.typedEventSink = typedEventSink
        super.init()

        Self.activatePlaybackAudioSession()

        view.backgroundColor = .black
        view.clipsToBounds = true
        view.isUserInteractionEnabled = true
        view.isOpaque = false
        view.layer.zPosition = 2000

        playerLayer.videoGravity = videoGravity
        view.layer.addSublayer(playerLayer)

        // Setup poster image view (under playerLayer, above background)
        posterImageView.contentMode = .scaleAspectFill
        posterImageView.clipsToBounds = true
        posterImageView.backgroundColor = .black
        posterImageView.isHidden = true
        view.insertSubview(posterImageView, at: 0)

        setupOverlayUI()

        // Transition overlay sits above playerLayer and below the controls
        // overlayView. Hidden in lockstep with the `playerLayer.opacity = 1`
        // transition (see `revealPlayerLayer` / time-progress observer): if we
        // hid on `isReadyForDisplay` instead, the layer reports "ready" at
        // ~50 ms but `opacity` only flips to 1 once playback time advances
        // past 0.2 s — that gap is what shows up to users as a black flash
        // during item switches.
        transitionOverlay.attach(belowSubview: overlayView)
        transitionOverlay.setVideoGravity(videoGravity)

        // Note: Removed tap gesture recognizer from root view - using tapCatcher button instead
        // This prevents gesture recognizer from interfering with UISlider drag
    }

    convenience init(eventHandler: @escaping (LxMediaEvent) -> Void) {
        self.init(eventSink: { _ in }, typedEventSink: eventHandler)
    }

    // MARK: Public API

    func attach(to host: UIView) {
        host.addSubview(view)
        host.bringSubviewToFront(view)
        view.isUserInteractionEnabled = true
        overlayView.isUserInteractionEnabled = true

        // Find parent WKScrollView and configure its pan gesture to not interfere with slider
        configureParentScrollViewGestures(from: host)
    }

    func refreshGestureInterference() {
        configureParentScrollViewGestures(from: view)
    }

    /// Configure parent scroll view's gestures to allow slider interaction
    private func configureParentScrollViewGestures(from view: UIView) {
        let sliderPanGestures = [
            progressSlider.gestureRecognizers?.first(where: { $0 is UIPanGestureRecognizer }),
            volumeSlider.gestureRecognizers?.first(where: { $0 is UIPanGestureRecognizer })
        ].compactMap { $0 }
        if sliderPanGestures.isEmpty {
            LXLog.error("MediaPlayer: slider pan gestures not found", category: "Media")
            return
        }

        var current: UIView? = view
        while let parent = current?.superview {
            // Check if this is a scroll view (WKScrollView, WKChildScrollView, or UIScrollView)
            if let scrollView = parent as? UIScrollView {
                // Make scroll view's pan gesture require slider's pan gesture to fail first
                for sliderPanGesture in sliderPanGestures {
                    scrollView.panGestureRecognizer.require(toFail: sliderPanGesture)
                }
            }
            current = parent
        }
    }

    /// Configure whether to show close button (for preview scenarios)
    func setShowCloseButton(_ show: Bool) {
        showCloseButton = show
        updateCloseButtonVisibility()
    }

    func setShowFullscreenButton(_ show: Bool) {
        showFullscreenButton = show
        updateFullscreenButtonVisibility()
    }

    /// Mark the player as being in fullscreen mode (for external fullscreen management)
    /// This is used when the player is displayed in a fullscreen window/controller
    /// managed externally (e.g., MediaPreview)
    func setFullscreenMode(_ fullscreen: Bool) {
        isFullscreen = fullscreen
        applyDisplayRotationTransform()
        applyCornerRadius()
        layoutOverlay()
        updateEndedPosterVisibility()
    }

    func setFrame(_ frame: CGRect) {
        // Ignore frame updates during fullscreen transition
        // The saved originalFrame will be restored after exit
        if isTransitioningFullscreen {
            os_log("%@", log: Self.log, type: .debug, "MediaPlayer setFrame ignored during fullscreen transition")
            return
        }

        if view.frame.equalTo(frame) {
            return
        }

        view.frame = frame
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        playerLayer.frame = view.bounds
        CATransaction.commit()
        applyDisplayRotationTransform()
        layoutOverlay()
    }

    func update(config: LxMediaPlayerConfig) {
        // Loop flag - only update if explicitly set in config
        if let loop = config.loop {
            loopEnabled = loop
        }

        if !hasExternalDurationOverride,
           let duration = config.duration,
           duration.isFinite,
           duration > 0 {
            overrideDurationSeconds = duration
        }

        // Poster
        if let poster = config.poster {
            loadPoster(urlString: poster.absoluteString)
        }

        // Source
        // Playlist takes priority. When the URL list changes, reset to the first
        // item and reload; if it's just the same list re-sent (props update),
        // do nothing so we don't restart playback mid-stream.
        if let nextPlaylist = config.playlist, !nextPlaylist.isEmpty {
            // JS-facing playlist is `[URL]` — wrap in items with nil
            // overrides so element-level objectFit / rotateDegrees keep
            // applying uniformly (lx-video behavior preserved). Routing
            // through applyPlaylist also resets `playlistAutoAdvance` to
            // the default `true`, so a prior in-process call with
            // autoAdvance=false doesn't leak into JS's default semantics.
            let nextItems = nextPlaylist.map { LxMediaPlaylistItem(url: $0) }
            applyPlaylist(nextItems)
        } else if let source = config.source {
            switch source {
            case .url(let url):
                applySingleSource(url: url)
            case .file(let path):
                applySingleSource(url: URL(fileURLWithPath: path))
            }
        } else if let src = config.src {
            applySingleSource(url: src)
        }

        // Always use .pause to receive end notification, handle loop in videoDidEnd
        player?.actionAtItemEnd = .pause

        // Volume first: a muted autoplay must never report audible playback.
        if let muted = config.muted {
            if streamDecoderActive {
                streamMuted = muted
                streamCommandHandler?("setMuted", ["muted": muted])
                updateVolumeIcon(volume: muted ? 0 : streamVolume)
            } else {
                player?.isMuted = muted
                if muted {
                    updateVolumeIcon(volume: 0)
                } else if let vol = player?.volume {
                    updateVolumeIcon(volume: vol)
                }
            }
        }

        if let vol = config.volume {
            let volume = Float(vol)
            if streamDecoderActive {
                streamVolume = volume
                streamMuted = config.muted ?? (volume == 0)
                streamCommandHandler?("setVolume", ["volume": Double(volume)])
                streamCommandHandler?("setMuted", ["muted": streamMuted])
            } else {
                player?.volume = volume
            }
            volumeSlider.value = volume
            updateVolumeIcon(volume: volume)
        }
        reportVolumeState()

        // Playback flags
        if let autoplay = config.autoplay, autoplay {
            play()
        } else {
            updatePlayPauseUI(isPlaying: false)
        }

        var shouldUpdateControlsVisibility = false
        if let controls = config.controls {
            controlsEnabled = controls
            shouldUpdateControlsVisibility = true
        }
        if let live = config.live {
            isLiveContent = live
            shouldUpdateControlsVisibility = true
        }
        if let progressBar = config.progressBar {
            showProgressBar = progressBar
            shouldUpdateControlsVisibility = true
        }
        if shouldUpdateControlsVisibility {
            updateControlsVisibility()
        }

        if let radius = config.cornerRadius {
            let r = CGFloat(radius)
            configuredCornerRadius = r
            applyCornerRadius()
        }

        // Quality and Speed configuration
        if let qualities = config.qualities {
            availableQualities = qualities
            let labels = qualities.map { $0.label }
            if let existing = currentQuality, labels.contains(existing) {
                currentQuality = existing
            } else if let first = labels.first {
                currentQuality = first
            } else {
                currentQuality = nil
            }
        }

        if let speeds = config.speeds {
            availablePlaybackRates = speeds
            if let current = speeds.first {
                currentPlaybackRate = current
            } else {
                currentPlaybackRate = 1.0
            }
        }

        if let showControls = config.showControlsOnInit {
            shouldShowControlsOnFirstPlay = showControls
        }

        let clearProps = config.clearProps ?? []

        // Video display mode: cover/contain/fill/fit
        if clearProps.contains("objectFit") {
            applyObjectFit(.cover)
        } else if let objectFit = config.objectFit {
            applyObjectFit(objectFit)
        }

        if clearProps.contains("rotate") {
            setDisplayRotationDegrees(nil)
        } else if let rotateDegrees = config.rotateDegrees {
            setDisplayRotationDegrees(rotateDegrees)
        }

        updateSettingsMenu()
        refreshProgressControls()
    }

    private func setDisplayRotationDegrees(_ degrees: Int?) {
        let normalized = degrees.map(normalizeRotation)
        if let normalized,
           normalized != 0 && normalized != 90 && normalized != 180 && normalized != 270 {
            return
        }
        displayRotationDegrees = normalized ?? 0
        applyDisplayRotationTransform()
    }

    /// Single source of truth for translating LxMediaObjectFit into AVPlayer
    /// videoGravity + UIImageView contentMode + transition overlay state.
    /// Used by the element-level config path AND the per-item playlist path.
    @MainActor
    private func applyObjectFit(_ fit: LxMediaObjectFit) {
        switch fit {
        case .cover:
            videoGravity = .resizeAspectFill
            posterImageView.contentMode = .scaleAspectFill
        case .contain, .fit:
            videoGravity = .resizeAspect
            posterImageView.contentMode = .scaleAspectFit
        case .fill:
            videoGravity = .resize
            posterImageView.contentMode = .scaleToFill
        }
        playerLayer.videoGravity = videoGravity
        transitionOverlay.setVideoGravity(videoGravity)
        applyDisplayRotationTransform()
    }

    private func normalizeRotation(_ rotation: Int) -> Int {
        var normalized = rotation % 360
        if normalized < 0 {
            normalized += 360
        }
        return normalized
    }

    private func rotationScale(for degrees: Int) -> (x: CGFloat, y: CGFloat) {
        guard degrees == 90 || degrees == 270 else {
            return (1, 1)
        }
        let width = view.bounds.width
        let height = view.bounds.height
        guard width > 0, height > 0 else {
            return (1, 1)
        }
        let ratio1 = width / height
        let ratio2 = height / width
        switch videoGravity {
        case .resizeAspectFill:
            let scale = max(ratio1, ratio2)
            return (scale, scale)
        case .resize:
            // `fill` should remain full-bleed after 90/270 rotation.
            return (ratio1, ratio2)
        default:
            let scale = min(ratio1, ratio2)
            return (scale, scale)
        }
    }

    private func applyDisplayRotationTransform() {
        let angle = CGFloat(displayRotationDegrees) * (.pi / 180)
        let scale = rotationScale(for: displayRotationDegrees)
        let transform = CGAffineTransform(rotationAngle: angle).scaledBy(x: scale.x, y: scale.y)

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        playerLayer.frame = view.bounds
        playerLayer.setAffineTransform(transform)
        CATransaction.commit()

        posterImageView.frame = view.bounds
        posterImageView.transform = transform
    }

    private func applyCornerRadius() {
        let radius = isFullscreen ? 0 : configuredCornerRadius
        view.layer.cornerRadius = radius
        view.layer.masksToBounds = radius > 0
        playerLayer.cornerRadius = radius
    }

    func setExternalDurationSeconds(_ seconds: Double?) {
        if let seconds, seconds.isFinite, seconds > 0 {
            overrideDurationSeconds = seconds
            hasExternalDurationOverride = true
        } else {
            overrideDurationSeconds = nil
            hasExternalDurationOverride = false
        }
        streamPlaybackBaseOffsetSeconds = 0
        refreshProgressControls()
    }

    func handle(command: LxMediaCommand) {
        switch command {
        case .play: play()
        case .pause: pause()
        case .stop: stop()
        case .seek(let time): seek(to: time)
        case .setVolume(let volume):
            let vol = Float(volume)
            if streamDecoderActive {
                streamVolume = vol
                streamMuted = vol == 0
                streamCommandHandler?("setVolume", ["volume": Double(vol)])
                streamCommandHandler?("setMuted", ["muted": streamMuted])
            } else {
                player?.volume = vol
            }
            volumeSlider.value = vol
            updateVolumeIcon(volume: vol)
            reportVolumeState()
        case .setMuted(let muted):
            if streamDecoderActive {
                streamMuted = muted
                streamCommandHandler?("setMuted", ["muted": muted])
                updateVolumeIcon(volume: muted ? 0 : streamVolume)
            } else {
                player?.isMuted = muted
                if muted {
                    updateVolumeIcon(volume: 0)
                } else if let vol = player?.volume {
                    updateVolumeIcon(volume: vol)
                }
            }
            reportVolumeState()
        case .setPlaybackRate(let rate):
            setPlaybackRate(rate)
        case .enterFullscreen:
            enterFullscreen()
        case .exitFullscreen:
            exitFullscreen()
        case .playlistNext:
            goToPlaylistIndex(playlistIndex + 1, reason: "manual")
        case .playlistPrevious:
            goToPlaylistIndex(playlistIndex - 1, reason: "manual")
        case .playlistGoToIndex(let target):
            goToPlaylistIndex(target, reason: "manual")
        }
    }

    /// Direct Swift entry point for in-process callers (e.g. MediaPreview)
    /// that need to feed a playlist with per-item display overrides — a
    /// richer shape than the JS-facing `LxMediaPlayerConfig.playlist: [URL]`.
    /// Equivalent to `update(config: ...)` with `config.playlist=...` for
    /// the cases JS needs, but skips the rest of the config dance and
    /// accepts the typed item form.
    ///
    /// - Parameters:
    ///   - autoAdvance: When `true` (default) the player advances on
    ///     Ended / Error — the lx-video element behavior. Set to `false`
    ///     for scenarios that drive navigation externally (e.g.
    ///     MediaPreview, where the page UI is the source of truth) so the
    ///     player doesn't queue up the next video's audio behind a UI
    ///     change the consumer hasn't made yet.
    ///   - startingIndex: Where playback should begin on the *initial*
    ///     apply. Defaults to 0; callers opening on a non-zero item should
    ///     pass it here so the player doesn't first load item 0 only to
    ///     immediately seek away. Ignored when `items` is structurally
    ///     unchanged from the previous apply — use `playlistGoToIndex(_:)`
    ///     to move within an already-applied playlist.
    @MainActor
    func applyPlaylist(
        _ items: [LxMediaPlaylistItem],
        autoAdvance: Bool = true,
        startingIndex: Int = 0
    ) {
        playlistAutoAdvance = autoAdvance
        guard !items.isEmpty else {
            self.playlist = []
            self.playlistIndex = 0
            transitionOverlay.hide()
            return
        }
        if items == self.playlist { return }
        self.playlist = items
        self.playlistIndex = max(0, min(startingIndex, items.count - 1))
        transitionGeneration += 1
        let first = items[self.playlistIndex]
        applyItemDisplay(first)
        showOverlayForUrl(first.url)
        prefetchUpcomingFrame(after: self.playlistIndex)
        loadVideo(url: first.url)
    }

    /// Switch playlist position; no-op when not in playlist mode or already there.
    @MainActor
    func playlistGoToIndex(_ index: Int) {
        goToPlaylistIndex(index, reason: "manual")
    }

    /// Navigate to a playlist position. Wraps around when `loop` is set; otherwise clamps
    /// out-of-range targets and treats the no-op case (same index) silently. Used both by
    /// natural advance/error recovery and by the imperative playlist commands.
    @MainActor
    private func goToPlaylistIndex(_ target: Int, reason: String) {
        guard playlist.count > 1 else { return }
        let lastIdx = playlist.count - 1
        let resolved: Int
        if loopEnabled {
            let n = playlist.count
            resolved = ((target % n) + n) % n
        } else {
            resolved = max(0, min(target, lastIdx))
        }
        if resolved == playlistIndex { return }
        playlistIndex = resolved
        transitionGeneration += 1
        let item = playlist[resolved]
        urlHasEnded = false
        // Apply per-item display overrides BEFORE loadVideo so the new
        // frame, when it arrives, is laid out correctly from the first paint.
        // Nil fields preserve element-level values (lx-video path).
        applyItemDisplay(item)
        // Show overlay BEFORE loadVideo so the brief codec init gap doesn't
        // show black; the readyForDisplay KVO observer hides it on first frame.
        showOverlayForUrl(item.url)
        send(.playlistChange(index: resolved, url: item.url.absoluteString, reason: reason))
        loadVideo(url: item.url)
        play()
        // Warm next-next so further jumps stay smooth.
        prefetchUpcomingFrame(after: resolved)
    }

    /// Apply per-item display overrides. Nil fields are no-ops so element-level
    /// values from the previous `update(config)` keep applying.
    @MainActor
    private func applyItemDisplay(_ item: LxMediaPlaylistItem) {
        if let fit = item.objectFit { applyObjectFit(fit) }
        if let degrees = item.rotateDegrees { setDisplayRotationDegrees(degrees) }
    }

    /// A props update re-sends the source it already carries; loading it again
    /// would restart the clip and drop a pending play().
    @MainActor
    private func applySingleSource(url: URL) {
        let alreadyCurrent = playlist.isEmpty
            && !streamDecoderActive
            && url == currentLoadingURL
            && player?.currentItem != nil
        playlist = []
        if alreadyCurrent { return }
        beginSingleSourceColdStart(url: url)
    }

    /// Single-source cold start. Mirrors the playlist transition path so any
    /// consumer that swaps the player's URL via `update(config:)` (notably the
    /// per-page video preview) gets the same gap-filling behavior — the
    /// overlay covers the AVPlayer's ~50-200 ms codec init that would
    /// otherwise show as a black flash on the player's own black background.
    @MainActor
    private func beginSingleSourceColdStart(url: URL) {
        // Bump generation so any in-flight async frame load from a previous
        // URL is suppressed by the guard inside the load callback.
        transitionGeneration &+= 1
        showOverlayForUrl(url)
        loadVideo(url: url)
    }

    /// Show transition overlay using a cached or freshly-extracted first frame
    /// for `url`. No-op for non-local URLs — the AVPlayerLayer's last frame is
    /// retained naturally during the brief item-switch gap.
    @MainActor
    private func showOverlayForUrl(_ url: URL) {
        if let cached = LxMediaFrameCache.shared.peek(for: url) {
            transitionOverlay.show(cached)
            return
        }
        let target = playlistIndex
        let generation = transitionGeneration
        LxMediaFrameCache.shared.load(url) { [weak self] image in
            guard let self = self, let image = image else { return }
            // Suppress if we've moved on or the layer already rendered the new item.
            guard self.transitionGeneration == generation else { return }
            guard self.playlistIndex == target else { return }
            guard !self.playerLayer.isReadyForDisplay else { return }
            self.transitionOverlay.show(image)
        }
    }

    /// Prefetch first frames for the upcoming item (current+1) so subsequent
    /// transitions can show the overlay synchronously.
    @MainActor
    private func prefetchUpcomingFrame(after index: Int) {
        let n = playlist.count
        guard n > 1 else { return }
        let next = loopEnabled ? (index + 1) % n : index + 1
        guard next < n else { return }
        LxMediaFrameCache.shared.prefetch(playlist[next].url)
    }

    func setStreamDecoderActive(
        _ active: Bool,
        componentId: String?,
        commandHandler: ((String, [String: Any]) -> Bool)?
    ) {
        streamDecoderActive = active
        streamCommandHandler = commandHandler
        streamComponentId = componentId
        if !active {
            streamIsPlaying = false
            streamPlaybackBaseOffsetSeconds = 0
            overrideDurationSeconds = nil
            hasExternalDurationOverride = false
            stopStreamProgressTimer()
        }
        if active {
            // Keep poster visible until the first rendered stream frame arrives.
            firstFrameDisplayed = false
            pendingPosterHide = false
            playerLayer.opacity = 0
            // Only show poster if we've never rendered a frame (cold start only)
            showPosterIfAvailable()

            streamPlaybackBaseOffsetSeconds = 0
            if !hasExternalDurationOverride {
                // Avoid leaking a previous (props-based) override into stream-decoder mode.
                overrideDurationSeconds = nil
            }
            streamVolume = volumeSlider.value
            streamMuted = (player?.isMuted ?? false) || streamVolume == 0
            streamCommandHandler?("setVolume", ["volume": Double(streamVolume)])
            streamCommandHandler?("setMuted", ["muted": streamMuted])
            updateVolumeIcon(volume: streamMuted ? 0 : streamVolume)
        } else if let vol = player?.volume {
            updateVolumeIcon(volume: vol)
        }
        reportVolumeState()
        refreshProgressControls()
    }

    func handleStreamDecoderEvent(_ event: String) {
        guard streamDecoderActive else { return }
        switch event {
        case "waiting":
            if streamHasEnded {
                // Some stream pipelines can emit transient waiting/buffering after EOS while tearing down.
                // Don't re-enter loading once ended unless a new play/seek intent resets the state.
                return
            }
            if !isPausedByUser {
                loadingIndicator.startAnimating()
            }
            streamIsPlaying = false
            stopStreamProgressTimer()
            // Only show poster on cold start (never rendered a frame)
            showPosterIfAvailable()
        case "playing":
            loadingIndicator.stopAnimating()
            streamIsPlaying = true
            let wasEnded = streamHasEnded
            streamHasEnded = false
            restoreFromEndedStateIfNeeded(wasEnded)
            markFirstFrameRendered()
            updatePlayPauseUI(isPlaying: true)
            startStreamProgressTimerIfNeeded()
            if let sought = pendingStreamSeekedSeconds {
                pendingStreamSeekedSeconds = nil
                send(.seeked(time: sought))
            }
        case "pause":
            loadingIndicator.stopAnimating()
            streamIsPlaying = false
            // Only update play button if not already ended (ended state handles its own UI)
            if !streamHasEnded {
                updatePlayPauseUI(isPlaying: false)
            }
            stopStreamProgressTimer()
        case "stop":
            loadingIndicator.stopAnimating()
            streamIsPlaying = false
            streamHasEnded = false
            pendingStreamSeekedSeconds = nil
            updatePlayPauseUI(isPlaying: false)
            stopStreamProgressTimer()
            // Stop resets to cold start state - allow poster to show
            firstFrameDisplayed = false
            hasEverRenderedFrame = false
            showPosterIfAvailable()
        case "ended":
            // Stream ended naturally from decoder - handle ended state
            // Last frame stays visible (decoder keeps it displayed)
            loadingIndicator.stopAnimating()
            streamHasEnded = true
            streamIsPlaying = false
            stopStreamProgressTimer()
            updatePlayPauseUI(isPlaying: false)
            // Keep firstFrameDisplayed true and poster hidden to preserve last frame
            markFirstFrameRendered()
            updateEndedPosterVisibility()
            send(.ended)
            showControlsTemporarily()
        default:
            break
        }
    }

    func detach() {
        stop()
        stopStreamProgressTimer()
        timeObserver.flatMap { player?.removeTimeObserver($0) }
        timeObserver = nil
        statusObserver?.invalidate()
        statusObserver = nil
        timeControlStatusObserver?.invalidate()
        timeControlStatusObserver = nil
        stopDisplayLink()
        videoOutput = nil
        posterTask?.cancel()
        posterTask = nil
        revealVideoWorkItem?.cancel()
        revealVideoWorkItem = nil
        NotificationCenter.default.removeObserver(self)
        transitionOverlay.detach()
        player = nil
        view.removeFromSuperview()
    }

    // MARK: - Poster State Management

    private func showPosterView() {
        posterImageView.isHidden = false
        posterImageView.alpha = 1
    }

    private func hidePosterView() {
        posterImageView.isHidden = true
        posterImageView.alpha = 1
    }

    private func showPosterIfAvailable() {
        guard let image = posterImageView.image, !image.size.equalTo(.zero) else { return }
        if !hasEverRenderedFrame {
            showPosterView()
        }
    }

    private func isEndedForPoster() -> Bool {
        return streamDecoderActive ? streamHasEnded : urlHasEnded
    }

    private func updateEndedPosterVisibility() {
        guard isEndedForPoster() else { return }
        guard let image = posterImageView.image, !image.size.equalTo(.zero) else { return }

        if isFullscreen {
            showPosterView()
            playerLayer.opacity = 0
        } else {
            hidePosterView()
            playerLayer.opacity = 1
        }
    }

    private func restoreFromEndedStateIfNeeded(_ wasEnded: Bool) {
        guard wasEnded else { return }
        playerLayer.opacity = 1
        playerLayer.isHidden = false
        if hasEverRenderedFrame {
            hidePosterView()
        }
    }
    
    /// Mark first frame as rendered - centralized poster state management.
    /// Call this when video first renders. Poster will never show again until stop() resets.
    private func markFirstFrameRendered() {
        guard !hasEverRenderedFrame else { return }  // Already marked
        hasEverRenderedFrame = true
        firstFrameDisplayed = true
        hidePosterView()
    }

    private func revealRenderableVideoFrame() {
        pendingPosterHide = false
        markFirstFrameRendered()
        loadingIndicator.stopAnimating()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        playerLayer.opacity = 1
        playerLayer.isHidden = false
        CATransaction.commit()
        transitionOverlay.hide()
    }

    // MARK: Player core

    private func loadPoster(urlString: String) {
        guard let url = URL(string: urlString) else { return }
        if posterURL == url {
            if posterImageView.image != nil || posterTask != nil {
                return
            }
        }
        posterURL = url

        // Cancel previous task
        posterTask?.cancel()

        // Download and display poster image
        posterTask = Task { @MainActor in
            defer { self.posterTask = nil }
            do {
                let (data, _) = try await URLSession.shared.data(from: url)
                guard !Task.isCancelled, let image = UIImage(data: data) else { return }
                posterImageView.image = image
                self.updateEndedPosterVisibility()
                // Only show poster if we've never rendered a frame (cold start only)
                showPosterIfAvailable()
                os_log("%@", log: Self.log, type: .info, "MediaPlayer loaded poster")
            } catch {
                if (error as? URLError)?.code == .cancelled || error is CancellationError { return }
                LXLog.error("MediaPlayer failed to load poster: \(error.localizedDescription)", category: "Media")
            }
        }
    }

    private func loadVideo(url: URL) {
        // Increment sequence number for this load operation
        loadingSequence &+= 1
        let currentSequence = loadingSequence
        currentLoadingURL = url
        urlHasEnded = false

        os_log("%@", log: Self.log, type: .info, "MediaPlayer loadVideo seq=\(currentSequence) url=\(url.absoluteString)")

        // Cancel any pending reveal work from previous loads
        revealVideoWorkItem?.cancel()
        revealVideoWorkItem = nil
        forceRevealAttempts = 0
        desiredPlayWhenReady = false

        // Clean up observers from previous loads
        timeObserver.flatMap { player?.removeTimeObserver($0) }
        timeObserver = nil
        statusObserver?.invalidate()
        statusObserver = nil
        timeControlStatusObserver?.invalidate()
        timeControlStatusObserver = nil

        // Keep overlay (controls) and loading indicator above everything
        view.bringSubviewToFront(overlayView)
        overlayView.bringSubviewToFront(loadingIndicator)
        loadingIndicator.startAnimating()

        // DON'T hide old video or show poster yet - keep current frame visible
        // This prevents black screen during switching
        // Only show poster on cold start (never rendered a frame)
        showPosterIfAvailable()

        waitingForFirstFrame = true
        firstFrameDisplayed = false

        // Set playerLayer to opacity 0 to pre-render in background
        // This allows AVPlayer to render frames without showing them
        // Old video stays visible until crossfade
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        playerLayer.opacity = 0
        playerLayer.isHidden = false
        CATransaction.commit()

        let item = AVPlayerItem(url: url)
        // Preserve pitch when changing playback speed
        if #available(iOS 15.0, *) {
            item.audioTimePitchAlgorithm = .timeDomain
        } else {
            item.audioTimePitchAlgorithm = .lowQualityZeroLatency
        }
        item.preferredForwardBufferDuration = 2

        // Setup AVPlayerItemVideoOutput for reliable frame detection
        // This is the GOLD STANDARD for knowing when actual pixel data is available
        let pixelBufferAttributes: [String: Any] = [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA
        ]
        let output = AVPlayerItemVideoOutput(pixelBufferAttributes: pixelBufferAttributes)
        item.add(output)
        videoOutput = output

        let activePlayer: AVPlayer
        if let existing = player {
            existing.replaceCurrentItem(with: item)
            activePlayer = existing
        } else {
            activePlayer = AVPlayer(playerItem: item)
            player = activePlayer
        }

        // Always use .pause so we get end callback and can restart manually
        activePlayer.actionAtItemEnd = .pause
        activePlayer.rate = 0
        activePlayer.automaticallyWaitsToMinimizeStalling = true
        playerLayer.player = activePlayer
        os_log("%@", log: Self.log, type: .info, "MediaPlayer load url=\(url.absoluteString)")

        // Observe player item status - buffering ready
        statusObserver = item.observe(\.status, options: [.new]) { [weak self] item, _ in
            Task { @MainActor [weak self] in
                guard let self = self else { return }
                guard currentSequence == self.loadingSequence else {
                    os_log("%@", log: Self.log, type: .debug, "MediaPlayer IGNORE stale statusObserver seq=\(currentSequence) (current=\(self.loadingSequence))")
                    return
                }
                switch item.status {
                case .readyToPlay:
                    os_log("%@", log: Self.log, type: .info, "MediaPlayer item ready to play seq=\(currentSequence)")
                    self.refreshProgressControls()

                    // Send loadedmetadata event
                    let duration = item.duration.seconds
                    let size = item.presentationSize
                    if duration.isFinite && size.width > 0 {
                         self.send(.loadedMetadata(width: size.width, height: size.height, duration: duration))
                    }

                    if let pending = self.pendingRestoreAfterLoad {
                        self.pendingRestoreAfterLoad = nil
                        self.player?.seek(to: pending.time, toleranceBefore: .zero, toleranceAfter: .zero) { [weak self] _ in
                            guard pending.play else { return }
                            self?.play()
                        }
                    }

                    // Start frame detection now that item is ready
                    if self.waitingForFirstFrame {
                        self.startDisplayLink(sequence: currentSequence)
                        self.scheduleRevealTimeout(sequence: currentSequence)
                        // Lightweight fallback: trigger one manual check
                        // In case displayLink fails on some devices/iOS versions
                        self.checkPixelBufferAvailability(sequence: currentSequence)
                    }
                case .failed:
                    let msg = item.error?.localizedDescription ?? "unknown error"
                    LXLog.error("MediaPlayer item failed seq=\(currentSequence) error=\(msg)", category: "Media")
                    self.currentLoadingURL = nil
                    self.send(.error(code: "load_failed", message: msg))
                    self.stopDisplayLink()
                    self.revealVideoWorkItem?.cancel()
                    self.waitingForFirstFrame = false
                    self.firstFrameDisplayed = false
                    self.loadingIndicator.stopAnimating()
                    // Only show poster on cold start (never rendered a frame)
                    self.showPosterIfAvailable()
                    self.advancePlaylistAfterError()
                default:
                    break
                }
            }
        }

        // Observe player timeControlStatus for play/pause/buffering state changes
        timeControlStatusObserver = player?.observe(\.timeControlStatus, options: [.new, .old]) { [weak self] player, change in
            Task { @MainActor [weak self] in
                guard let self = self else { return }
                guard currentSequence == self.loadingSequence else { return }

                switch player.timeControlStatus {
                case .playing:
                    // Video is playing - stop loading indicator and send play event
                    self.loadingIndicator.stopAnimating()
                    self.updatePlayPauseUI(isPlaying: true)
                    self.suppressWaitingUntil = 0

                case .paused:
                    // Don't send pause event here - it's sent explicitly in pause() method
                    self.updatePlayPauseUI(isPlaying: false)

                case .waitingToPlayAtSpecifiedRate:
                    // Buffering - show loading indicator only if user didn't pause
                    if !self.isPausedByUser {
                        self.loadingIndicator.startAnimating()
                        // During user scrub/seek buffering we keep status as "playing" (no waiting event),
                        // but still show the native loading indicator.
                        if !self.isScrubbing && CACurrentMediaTime() >= self.suppressWaitingUntil {
                            self.send(.waiting)
                        }
                    }

                @unknown default:
                    break
                }
            }
        }

        // Listen for video end notification
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(videoDidEnd),
            name: .AVPlayerItemDidPlayToEndTime,
            object: item
        )
        NotificationCenter.default.addObserver(
            forName: .AVPlayerItemFailedToPlayToEndTime,
            object: item,
            queue: .main
        ) { [weak self] notification in
            guard let self = self else { return }
            guard currentSequence == self.loadingSequence else { return }
            let error = (notification.userInfo?[AVPlayerItemFailedToPlayToEndTimeErrorKey] as? NSError)?.localizedDescription ?? "unknown error"
            LXLog.error("MediaPlayer item failed to play to end seq=\(currentSequence) error=\(error)", category: "Media")
            self.currentLoadingURL = nil
            self.send(.error(code: "play_failed", message: error))
            self.stopDisplayLink()
            self.revealVideoWorkItem?.cancel()
            self.waitingForFirstFrame = false
            self.firstFrameDisplayed = false
            self.loadingIndicator.stopAnimating()
            // Only show poster on cold start (never rendered a frame)
            self.showPosterIfAvailable()
            self.advancePlaylistAfterError()
        }

        // timeupdate event triggers every 250ms
        let interval = CMTime(seconds: 0.25, preferredTimescale: 600)
        timeObserver = player?.addPeriodicTimeObserver(forInterval: interval, queue: .main) { [weak self] time in
            guard let self = self else { return }
            Task { @MainActor [weak self] in
                guard let self = self else { return }
                guard currentSequence == self.loadingSequence else { return }

                self.refreshProgressControls()
                self.sendProgress(time: time)
                self.updateProgressUI(time: time)
            }
        }

    }

    @MainActor
    private func advancePlaylistAfterError() {
        guard playlist.count > 1, playlistAutoAdvance else { return }
        let isLast = playlistIndex >= playlist.count - 1
        if isLast && !loopEnabled {
            send(.playlistEnd(index: playlistIndex, url: playlist[playlistIndex].url.absoluteString))
            return
        }
        goToPlaylistIndex(playlistIndex + 1, reason: "error")
    }

    @objc private func videoDidEnd() {
        Task { @MainActor in
            os_log("%@", log: Self.log, type: .info, "MediaPlayer video ended (loop=\(String(loopEnabled)))")

            // Cancel pending play event on end
            pendingPlayEvent = false

            // Playlist mode: advance to next item if possible. For the last item with
            // no loop, fall through to the natural ended UI sequence below and append
            // a playlistEnd event after. Skipped when the host disabled auto-advance
            // (preview-style scenarios drive navigation externally).
            let isPlaylist = playlist.count > 1
            let isLastInPlaylist = isPlaylist && playlistIndex >= playlist.count - 1
            if isPlaylist && playlistAutoAdvance && !(isLastInPlaylist && !loopEnabled) {
                send(.ended)
                goToPlaylistIndex(playlistIndex + 1, reason: "ended")
                return
            }

            if loopEnabled && !isPlaylist {
                urlHasEnded = false
                // Loop: restart from beginning and continue playing without spinner
                waitingForFirstFrame = false
                markFirstFrameRendered()
                pendingPosterHide = false
                playerLayer.opacity = 1
                playerLayer.isHidden = false
                hidePosterView()

                let rate = Float(currentPlaybackRate)
                player?.seek(to: .zero, toleranceBefore: .zero, toleranceAfter: .zero) { [weak self] finished in
                    guard let self = self, finished, self.loopEnabled else { return }
                    DispatchQueue.main.async {
                        self.player?.playImmediately(atRate: rate)
                    }
                }
                send(.ended) // still emit ended per semantics
                return
            }

            // Show play button (pause state) while keeping the last rendered frame visible.
            updatePlayPauseUI(isPlaying: false)

            // Don't show poster on ended; keep the last frame
            waitingForFirstFrame = false
            markFirstFrameRendered()
            pendingPosterHide = false
            playerLayer.opacity = 1
            playerLayer.isHidden = false
            hidePosterView()

            urlHasEnded = true
            updateEndedPosterVisibility()
            send(.ended)

            // Emit playlistEnd as the closing signal when we reached this
            // block by exhausting an auto-advancing playlist. When auto-advance
            // is disabled the consumer drives navigation and is responsible
            // for any "playlist done" signal — keeping the controller silent
            // matches Android / Harmony.
            if isLastInPlaylist && playlistAutoAdvance {
                send(.playlistEnd(index: playlistIndex, url: playlist[playlistIndex].url.absoluteString))
            }
        }
    }

    private func play() {
        if streamDecoderActive {
            isPausedByUser = false
            let wasEnded = streamHasEnded
            if streamHasEnded {
                // Always reset progress bar when replaying from ended state
                progressSlider.value = 0
                streamPlaybackBaseOffsetSeconds = 0
                seek(to: 0)
            } else if let durationSeconds = effectiveDurationSeconds(),
                      let componentId = streamComponentId,
                      durationSeconds > 0,
                      let relativeSeconds = StreamDecoderRegistry.shared.playbackPositionSeconds(componentId: componentId)
            {
                let current = streamPlaybackBaseOffsetSeconds + relativeSeconds
                if current >= durationSeconds - 0.25 {
                    progressSlider.value = 0
                    streamPlaybackBaseOffsetSeconds = 0
                    seek(to: 0)
                }
            }
            streamHasEnded = false
            restoreFromEndedStateIfNeeded(wasEnded)
            send(.play)
            _ = streamCommandHandler?("play", [:])
            // Re-apply stream volume/mute on resume; iOS audio output can get muted after pause/resume
            // when AVAudioSession route changes.
            _ = streamCommandHandler?("setVolume", ["volume": Double(streamVolume)])
            _ = streamCommandHandler?("setMuted", ["muted": streamMuted])
            updatePlayPauseUI(isPlaying: true)
            showControlsTemporarily()
            return
        }

        let wasEnded = urlHasEnded
        urlHasEnded = false
        restoreFromEndedStateIfNeeded(wasEnded)

        // No AVPlayer item yet (src empty). Emit play intent so JS can lazily call setStreamSource().
        if player == nil {
            if pendingStreamPlayRequest {
                return
            }
            isPausedByUser = false
            desiredPlayWhenReady = false
            pendingPlayEvent = false
            pendingStreamPlayRequest = true
            loadingIndicator.startAnimating()
            updatePlayPauseUI(isPlaying: true)
            showControlsTemporarily()
            send(.raw(name: "playrequest", data: [:]))
            send(.waiting)
            return
        }

        isPausedByUser = false  // User wants to play
        if waitingForFirstFrame {
            desiredPlayWhenReady = true
            return
        }
        startPlaybackNow()
    }

    private func startPlaybackNow() {
        guard let player = player else { return }
        desiredPlayWhenReady = false
        if #available(iOS 15.0, *) {
            player.currentItem?.audioTimePitchAlgorithm = .timeDomain
        } else {
            player.currentItem?.audioTimePitchAlgorithm = .lowQualityZeroLatency
        }
        player.currentItem?.preferredForwardBufferDuration = 2
        player.automaticallyWaitsToMinimizeStalling = true

        // Ensure playerLayer is visible (may be hidden from screen lock)
        playerLayer.isHidden = false

        let durationSeconds = player.currentItem?.duration.seconds ?? 0
        let currentSeconds = player.currentTime().seconds
        let shouldRestartFromBeginning =
            durationSeconds.isFinite && durationSeconds > 0 &&
            currentSeconds.isFinite && currentSeconds >= durationSeconds - 0.25
        if shouldRestartFromBeginning {
            // Replay: seek to start then play (AVPlayer won't restart automatically at end).
            progressSlider.value = 0
            updatePlayPauseUI(isPlaying: true)
            player.seek(to: .zero, toleranceBefore: .zero, toleranceAfter: .zero) { [weak self] finished in
                guard let self else { return }
                guard finished else { return }
                DispatchQueue.main.async {
                    player.playImmediately(atRate: Float(self.currentPlaybackRate))
                    self.pendingPlayEvent = true
                    self.lastTimeForPlayEvent = -1
                }
            }
            return
        }

        // Keep opacity at 0 - poster will be hidden when time actually progresses (like HarmonyOS)
        if !firstFrameDisplayed {
            playerLayer.opacity = 0
            pendingPosterHide = true
            lastTimeForPosterHide = -1
        }
        updatePlayPauseUI(isPlaying: true)

        send(.play)
        player.playImmediately(atRate: Float(currentPlaybackRate))
        // Delay play event until video actually starts playing (time progresses in timeObserver)
        pendingPlayEvent = true
        lastTimeForPlayEvent = -1
        // Emit waiting event if we're waiting for first frame (buffering)
        if !firstFrameDisplayed {
            send(.waiting)
        }
        // Show controls on first play if configured (e.g., preview mode with autoplay)
        if shouldShowControlsOnFirstPlay {
            shouldShowControlsOnFirstPlay = false  // Only show once
            showControlsTemporarily()
        }
    }

    private func pause() {
        if streamDecoderActive {
            isPausedByUser = true
            streamIsPlaying = false
            var params: [String: Any] = [:]
            if let componentId = streamComponentId,
               let relativeSeconds = StreamDecoderRegistry.shared.playbackPositionSeconds(componentId: componentId)
            {
                let currentSeconds = streamPlaybackBaseOffsetSeconds + relativeSeconds
                if currentSeconds.isFinite, currentSeconds >= 0 {
                    params["currentTime"] = currentSeconds
                }
            }
            _ = streamCommandHandler?("pause", params)
            loadingIndicator.stopAnimating()
            updatePlayPauseUI(isPlaying: false)
            showControlsTemporarily()
            send(.pause)
            return
        }
        pendingStreamPlayRequest = false
        isPausedByUser = true  // User explicitly paused
        player?.pause()
        // Cancel pending play event if pause is called before video started
        pendingPlayEvent = false
        desiredPlayWhenReady = false
        // Always stop loading indicator when user explicitly pauses
        loadingIndicator.stopAnimating()
        send(.pause)
        updatePlayPauseUI(isPlaying: false)
        showControlsTemporarily()
    }

    private func stop() {
        if streamDecoderActive {
            isPausedByUser = true
            streamIsPlaying = false
            streamPlaybackBaseOffsetSeconds = 0
            _ = streamCommandHandler?("pause", [:])
            _ = streamCommandHandler?("resetStream", ["hard": true])
            loadingIndicator.stopAnimating()
            updatePlayPauseUI(isPlaying: false)
            showControlsTemporarily()
            send(.stop)

            // Show poster image on stop and reset progress (cold start state)
            // Hide playerLayer to reveal poster underneath
            playerLayer.opacity = 0
            showPosterView()
            progressSlider.value = 0
            firstFrameDisplayed = false
            hasEverRenderedFrame = false
            return
        }
        pendingStreamPlayRequest = false
        isPausedByUser = true // Stopped by user
        urlHasEnded = false
        player?.pause()
        player?.seek(to: .zero)
        // Cancel pending play event on stop
        pendingPlayEvent = false
        desiredPlayWhenReady = false
        send(.stop)
        updatePlayPauseUI(isPlaying: false)
        showControlsTemporarily()

        // Show poster image on stop and reset progress (cold start state)
        // Hide playerLayer to reveal poster underneath
        playerLayer.opacity = 0
        showPosterView()
        progressSlider.value = 0
        firstFrameDisplayed = false
        hasEverRenderedFrame = false
    }

    private func seek(to seconds: Double) {
        guard !isLiveContent else { return }

        if streamDecoderActive {
            guard let duration = effectiveDurationSeconds() else { return }
            let clampedSeconds = max(0, min(seconds, duration))
            isSeeking = true
            pendingStreamSeekedSeconds = clampedSeconds
            let wasEnded = streamHasEnded
            if clampedSeconds < max(0, duration - 0.25) {
                streamHasEnded = false
            }
            restoreFromEndedStateIfNeeded(wasEnded)

            // Update UI immediately; actual seek is handled by Rust stream session (via seeked event).
            let remaining = duration - clampedSeconds
            timeLabel.text = "-" + formatTime(remaining)
            progressSlider.value = Float(clampedSeconds / duration)
            streamPlaybackBaseOffsetSeconds = clampedSeconds

            // Reset decoder timeline before seeking the provider session; after a reconnect,
            // stream timestamps typically restart from 0, and without a reset iOS may not emit
            // a new `play` event to clear loading/progress state.
            _ = streamCommandHandler?("resetStream", ["hard": false])

            // Avoid spinning forever when seeking while paused.
            if !isPausedByUser {
                loadingIndicator.startAnimating()
            } else {
                loadingIndicator.stopAnimating()
            }
            send(.raw(name: "seeking", data: ["time": clampedSeconds]))
            if isPausedByUser {
                pendingStreamSeekedSeconds = nil
                send(.seeked(time: clampedSeconds))
            }

            DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [weak self] in
                self?.isSeeking = false
            }
            return
        }

        guard let player = player else { return }
        guard let duration = effectiveDurationSeconds() else { return }

        let clampedSeconds = max(0, min(seconds, duration))
        let time = CMTime(seconds: clampedSeconds, preferredTimescale: 600)

        let wasEnded = urlHasEnded
        urlHasEnded = false
        restoreFromEndedStateIfNeeded(wasEnded)

        isSeeking = true
        suppressWaitingUntil = CACurrentMediaTime() + 1.5

        // Update slider immediately to target position (prevents visual bounce)
        progressSlider.value = Float(clampedSeconds / duration)

        // Use precise seeking with zero tolerance for accurate positioning
        player.seek(to: time, toleranceBefore: .zero, toleranceAfter: .zero) { [weak self] finished in
            guard let self = self else { return }
            DispatchQueue.main.async {
                // Keep isSeeking true briefly to let time observer settle
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) {
                    self.isSeeking = false
                }

                guard finished else { return }
                self.send(.seeked(time: clampedSeconds))
            }
        }
    }

    private func setPlaybackRate(_ rate: Double) {
        guard let player = player else { return }

        currentPlaybackRate = rate

        // Improve audio quality when speeding up
        if #available(iOS 15.0, *) {
            player.currentItem?.audioTimePitchAlgorithm = .timeDomain
        } else {
            player.currentItem?.audioTimePitchAlgorithm = .lowQualityZeroLatency
        }
        player.currentItem?.preferredForwardBufferDuration = 2
        player.automaticallyWaitsToMinimizeStalling = true

        let floatRate = Float(rate)
        if waitingForFirstFrame {
            desiredPlayWhenReady = true
        } else {
            player.playImmediately(atRate: floatRate)
        }

        // Verify if it actually worked (some sources may not support it)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) { [weak self] in
            guard let self = self, let player = self.player else { return }
            let actualRate = Double(player.rate)
            if abs(actualRate - rate) > 0.01 {
                self.currentPlaybackRate = actualRate
                self.send(.error(code: "RATE_NOT_SUPPORTED", message: "Current source does not support this playback rate"))
            } else {
                self.currentPlaybackRate = actualRate
                self.send(.rateChange(rate: actualRate))
                self.updateSettingsMenu()
            }
        }
    }

    private func sendProgress(time: CMTime) {
        guard let duration = player?.currentItem?.duration.seconds,
              duration.isFinite, duration > 0 else { return }
        let currentTime = CMTimeGetSeconds(time)

        // Hide poster when video is actually rendering frames
        // This prevents black screen flash by waiting for time to progress
        if pendingPosterHide {
            let timeAdvanced = lastTimeForPosterHide >= 0 && currentTime > lastTimeForPosterHide
            if currentTime > 0.2 && timeAdvanced {
                revealRenderableVideoFrame()

                // Crossfade poster to video (if poster was visible)
                if !posterImageView.isHidden {
                    UIView.animate(withDuration: 0.2, delay: 0, options: [.curveEaseOut]) {
                        self.posterImageView.alpha = 0
                    } completion: { _ in
                        self.posterImageView.isHidden = true
                        self.posterImageView.alpha = 1
                    }
                }
            }
            lastTimeForPosterHide = currentTime
        }

        // Emit play event when video actually starts playing (time progresses)
        if pendingPlayEvent {
            let timeAdvanced = lastTimeForPlayEvent >= 0 && currentTime > lastTimeForPlayEvent
            if currentTime > 0 && timeAdvanced {
                os_log("%@", log: Self.log, type: .info, "MediaPlayer emitting delayed play event, currentTime=\(currentTime), lastTime=\(lastTimeForPlayEvent)")
                pendingPlayEvent = false
                send(.playing)
            }
            lastTimeForPlayEvent = currentTime
        }

        send(.timeUpdate(currentTime: currentTime, duration: duration))
    }

    private func send(_ event: LxMediaEvent) {
        logStateEvent(event)
        rawEventSink(event.rawPayload)
        typedEventSink?(event)
    }

    private func logStateEvent(_ event: LxMediaEvent) {
        switch event {
        case .play, .playing, .pause, .waiting, .ended, .stop:
            os_log("%@", log: Self.log, type: .info, "MediaPlayer event: \(event.rawName)")
        case .seeked(let time):
            os_log("%@", log: Self.log, type: .info, "MediaPlayer event: seeked time=\(time)")
        case .raw(let name, _):
            if name == "playrequest" || name == "seeking" {
                os_log("%@", log: Self.log, type: .info, "MediaPlayer event: \(name)")
            }
        default:
            break
        }
    }

    // MARK: Overlay UI

    private func setupOverlayUI() {
        overlayView.frame = view.bounds
        overlayView.backgroundColor = UIColor.clear
        overlayView.isUserInteractionEnabled = true
        view.addSubview(overlayView)
        container.overlay = overlayView

        // Tap catcher for empty areas
        tapCatcher.backgroundColor = .clear
        tapCatcher.addTarget(self, action: #selector(handleTap), for: .touchUpInside)
        tapCatcher.isUserInteractionEnabled = true
        tapCatcher.showsTouchWhenHighlighted = false
        overlayView.addSubview(tapCatcher)
        overlayView.tapTarget = tapCatcher

        // Top gradient
        topGradient.colors = [
            UIColor.black.withAlphaComponent(0.6).cgColor,
            UIColor.clear.cgColor
        ]
        overlayView.layer.addSublayer(topGradient)

        // Bottom gradient
        bottomGradient.colors = [
            UIColor.clear.cgColor,
            UIColor.black.withAlphaComponent(0.7).cgColor
        ]
        overlayView.layer.addSublayer(bottomGradient)

        // Top bar
        topBar.backgroundColor = .clear
        overlayView.addSubview(topBar)

        // Close/Back button (controlled by showCloseButton config)
        backButton.setImage(LxIcon.image(named: "icon_close"), for: .normal)
        backButton.tintColor = .white
        backButton.addTarget(self, action: #selector(handleBackTap), for: .touchUpInside)
        backButton.contentEdgeInsets = UIEdgeInsets(top: 8, left: 8, bottom: 8, right: 8)
        backButton.isHidden = true // Will be shown based on config
        topBar.addSubview(backButton)

        // Title
        titleLabel.textColor = .white
        titleLabel.font = UIFont.systemFont(ofSize: 16, weight: .semibold)
        titleLabel.text = ""
        topBar.addSubview(titleLabel)

        // Bottom bar
        bottomBar.backgroundColor = .clear
        overlayView.addSubview(bottomBar)

        // Progress slider
        progressSlider.minimumTrackTintColor = UIColor(red: 0.0, green: 0.48, blue: 1.0, alpha: 1.0)
        progressSlider.maximumTrackTintColor = UIColor.white.withAlphaComponent(0.3)
        let sliderThumbImage = createThumbImage()
        progressSlider.setThumbImage(sliderThumbImage, for: .normal)
        progressSlider.setThumbImage(sliderThumbImage, for: .highlighted)
        progressSlider.setThumbImage(sliderThumbImage, for: .disabled)
        progressSlider.isEnabled = true
        progressSlider.isUserInteractionEnabled = true
        progressSlider.addTarget(self, action: #selector(handleSliderTouchDown), for: .touchDown)
        progressSlider.addTarget(self, action: #selector(handleSliderChange), for: .valueChanged)
        progressSlider.addTarget(self, action: #selector(handleSliderTouchUp), for: [.touchUpInside, .touchUpOutside, .touchCancel])

        // Setup direct scrub callbacks for DebugSlider (bypasses target-action for faster response)
        progressSlider.onScrubStart = { [weak self] in
            self?.handleSliderScrubStart()
        }
        progressSlider.onScrub = { [weak self] value in
            self?.handleSliderScrub(value: value)
        }
        progressSlider.onSeekComplete = { [weak self] value in
            self?.handleSliderSeekComplete(value: value)
        }
        progressSlider.onScrubEnd = { [weak self] in
            self?.handleSliderScrubEnd()
        }

        bottomBar.addSubview(progressSlider)

        // Time label (shows remaining time)
        timeLabel.textColor = .white
        timeLabel.font = UIFont.monospacedDigitSystemFont(ofSize: 12, weight: .semibold)
        timeLabel.text = "0:00"
        timeLabel.textAlignment = .center
        timeLabel.layer.shadowColor = UIColor.black.cgColor
        timeLabel.layer.shadowOffset = CGSize(width: 0, height: 1)
        timeLabel.layer.shadowOpacity = 0.5
        timeLabel.layer.shadowRadius = 2
        bottomBar.addSubview(timeLabel)

        // Play/Pause button
        playPauseButton.setImage(LxIcon.image(named: "icon_play"), for: .normal)
        playPauseButton.tintColor = .white
        playPauseButton.addTarget(self, action: #selector(handlePlayPauseTap), for: .touchUpInside)
        playPauseButton.contentEdgeInsets = UIEdgeInsets(top: 8, left: 8, bottom: 8, right: 8)
        bottomBar.addSubview(playPauseButton)

        // Volume button
        volumeButton.setImage(LxIcon.image(named: "icon_volume_on"), for: .normal)
        volumeButton.tintColor = .white
        volumeButton.addTarget(self, action: #selector(handleVolumeTap), for: .touchUpInside)
        volumeButton.contentEdgeInsets = UIEdgeInsets(top: 8, left: 8, bottom: 8, right: 8)
        bottomBar.addSubview(volumeButton)

        // Volume slider
        volumeSlider.minimumValue = 0
        volumeSlider.maximumValue = 1
        volumeSlider.value = 1
        volumeSlider.minimumTrackTintColor = .white
        volumeSlider.maximumTrackTintColor = UIColor.white.withAlphaComponent(0.3)
        volumeSlider.setThumbImage(createThumbImage(), for: .normal)
        volumeSlider.addTarget(self, action: #selector(handleVolumeChange), for: .valueChanged)
        bottomBar.addSubview(volumeSlider)

        // Settings button (collapsed menu for quality/speed)
        settingsButton.setImage(UIImage(systemName: "gearshape"), for: .normal)
        settingsButton.tintColor = .white
        settingsButton.backgroundColor = .clear
        settingsButton.isHidden = true
        settingsButton.isUserInteractionEnabled = true
        settingsButton.contentEdgeInsets = UIEdgeInsets(top: 8, left: 8, bottom: 8, right: 8)
        settingsButton.addTarget(self, action: #selector(handleSettingsTap), for: .touchUpInside)
        bottomBar.addSubview(settingsButton)

        // Fullscreen button
        fullscreenButton.setImage(LxIcon.image(named: "icon_fullscreen_enter"), for: .normal)
        fullscreenButton.tintColor = .white
        fullscreenButton.addTarget(self, action: #selector(handleFullscreenTap), for: .touchUpInside)
        fullscreenButton.contentEdgeInsets = UIEdgeInsets(top: 8, left: 8, bottom: 8, right: 8)
        bottomBar.addSubview(fullscreenButton)

        // Loading indicator
        loadingIndicator.color = .white
        loadingIndicator.hidesWhenStopped = true
        overlayView.addSubview(loadingIndicator)

        // Note: Using tapCatcher button instead of gesture recognizer
        // This prevents interference with UISlider drag operations

        // Initial state - hide controls
        topBar.alpha = 0
        bottomBar.alpha = 0
        topBar.isUserInteractionEnabled = false
        bottomBar.isUserInteractionEnabled = false
        topGradient.opacity = 0
        bottomGradient.opacity = 0
        controlsVisible = false

        // Set initial button visibility based on config
        updateFullscreenButtonVisibility()

        // App lifecycle observers (pause/resume UI sync)
        NotificationCenter.default.addObserver(self, selector: #selector(handleAppWillResignActive), name: UIApplication.willResignActiveNotification, object: nil)
        NotificationCenter.default.addObserver(self, selector: #selector(handleAppDidBecomeActive), name: UIApplication.didBecomeActiveNotification, object: nil)
    }

    private func createThumbImage() -> UIImage {
        let size = CGSize(width: 16, height: 16)
        let renderer = UIGraphicsImageRenderer(size: size)
        return renderer.image { ctx in
            ctx.cgContext.setFillColor(UIColor.white.cgColor)
            ctx.cgContext.addEllipse(in: CGRect(origin: .zero, size: size))
            ctx.cgContext.fillPath()

            ctx.cgContext.setShadow(offset: CGSize(width: 0, height: 1), blur: 2, color: UIColor.black.withAlphaComponent(0.3).cgColor)
        }
    }

    private func layoutOverlay() {
        let bounds = view.bounds
        overlayView.frame = bounds
        tapCatcher.frame = bounds
        posterImageView.frame = bounds

        // In fullscreen with transform rotation, manually calculate safe areas
        let safeTop: CGFloat = 0
        let safeBottom: CGFloat = 0
        let safeLeading: CGFloat = isFullscreen ? 44 : 0  // Notch area when rotated
        let safeTrailing: CGFloat = 0

        // Top gradient
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        topGradient.frame = CGRect(x: 0, y: 0, width: bounds.width, height: 100)
        bottomGradient.frame = CGRect(x: 0, y: bounds.height - 120, width: bounds.width, height: 120)
        CATransaction.commit()

        // Top bar layout
        let topBarHeight: CGFloat = 50
        topBar.frame = CGRect(x: 0, y: safeTop, width: bounds.width, height: topBarHeight)

        backButton.frame = CGRect(x: 8 + safeLeading, y: 5, width: 44, height: 40)
        titleLabel.frame = CGRect(x: 60 + safeLeading, y: 5, width: bounds.width - 120 - safeLeading - safeTrailing, height: 40)

        // Bottom bar layout - compact 2 rows like HarmonyOS
        let bottomBarHeight: CGFloat = 80  // Reduced from 100
        bottomBar.frame = CGRect(x: 0, y: bounds.height - bottomBarHeight - safeBottom, width: bounds.width, height: bottomBarHeight)

        let padding: CGFloat = 12 + safeLeading  // Reduced from 16
        let buttonWidth: CGFloat = 40  // Reduced from 44

        // Row 1: Progress slider + Time label
        let progressY: CGFloat = 10
        timeLabel.sizeToFit()
        let timeLabelWidth: CGFloat = 50
        let timeLabelPadding: CGFloat = 8  // Small padding from edge

        // Time label on the right side - closer to edge
        timeLabel.frame = CGRect(
            x: bounds.width - timeLabelPadding - safeTrailing - timeLabelWidth,
            y: progressY + 1,
            width: timeLabelWidth,
            height: 20
        )

        // Progress slider - smaller gap to time label (4px instead of 8)
        progressSlider.frame = CGRect(
            x: padding,
            y: progressY,
            width: bounds.width - padding - safeTrailing - timeLabelWidth - timeLabelPadding - 4,
            height: 20
        )

        // Row 2: Controls (Play + Volume + Volume Slider ... Settings + Fullscreen)
        let controlY: CGFloat = 36  // Reduced from 45
        let spacing: CGFloat = 8  // Reduced from 12
        let volumeSliderWidth: CGFloat = 60  // Reduced from 80
        let settingsSize: CGFloat = 32  // Reduced from 36

        // Left side: Play + Volume + Volume Slider
        var leftX = padding

        // Play/Pause button
        playPauseButton.frame = CGRect(x: leftX, y: controlY, width: buttonWidth, height: buttonWidth)
        leftX += buttonWidth + spacing

        // Volume button
        if !volumeButton.isHidden {
            volumeButton.frame = CGRect(x: leftX, y: controlY, width: buttonWidth, height: buttonWidth)
            leftX += buttonWidth + 4
        } else {
            volumeButton.frame = .zero
        }

        // Volume slider (horizontal, next to volume button)
        if !volumeSlider.isHidden {
            volumeSlider.frame = CGRect(
                x: leftX,
                y: controlY + (buttonWidth - 20) / 2,
                width: volumeSliderWidth,
                height: 20
            )
        } else {
            volumeSlider.frame = .zero
        }

        // Right side: Fullscreen + Settings (from right to left)
        var trailingX = bounds.width - padding - safeTrailing

        // Fullscreen button (rightmost if visible)
        if !fullscreenButton.isHidden {
            trailingX -= buttonWidth
            fullscreenButton.frame = CGRect(
                x: trailingX,
                y: controlY,
                width: buttonWidth,
                height: buttonWidth
            )
            trailingX -= spacing
        } else {
            fullscreenButton.frame = .zero
        }

        // Settings button (left of fullscreen)
        if !settingsButton.isHidden {
            trailingX -= settingsSize
            settingsButton.frame = CGRect(
                x: trailingX,
                y: controlY + (buttonWidth - settingsSize) / 2,
                width: settingsSize,
                height: settingsSize
            )
            trailingX -= spacing
        } else {
            settingsButton.frame = .zero
        }

        // Loading indicator and center play button centered
        let centerSize: CGFloat = 80
        let centerFrame = CGRect(
            x: (bounds.width - centerSize) / 2,
            y: (bounds.height - centerSize) / 2,
            width: centerSize,
            height: centerSize
        )
        loadingIndicator.frame = centerFrame
    }

    private func updatePlayPauseUI(isPlaying: Bool) {
        let iconName = isPlaying ? "icon_pause" : "icon_play"
        playPauseButton.setImage(LxIcon.image(named: iconName), for: .normal)
    }

    private func effectiveDurationSeconds() -> Double? {
        // For standard URL/AVPlayer playback, prefer the timeline extracted by AVPlayer itself.
        // Only fall back to an override when AVPlayer duration is not yet available/finite.
        if !streamDecoderActive {
            if let seconds = player?.currentItem?.duration.seconds,
               seconds.isFinite,
               seconds > 0 {
                return seconds
            }
            if let override = overrideDurationSeconds, override.isFinite, override > 0 {
                return override
            }
            return nil
        }

        // For stream-decoder mode, duration is external metadata (playback segment duration).
        if let override = overrideDurationSeconds, override.isFinite, override > 0 {
            return override
        }
        guard let seconds = player?.currentItem?.duration.seconds,
              seconds.isFinite,
              seconds > 0 else {
            return nil
        }
        return seconds
    }

    private func updateProgressUI(time: CMTime) {
        // If controls are disabled, no need to update UI
        guard controlsEnabled else { return }
        // Skip slider update during scrubbing or seeking to avoid overwriting position
        guard !isScrubbing, !isSeeking else { return }
        guard let durationSeconds = effectiveDurationSeconds() else { return }
        let current = min(max(0, CMTimeGetSeconds(time)), durationSeconds)
        let remaining = durationSeconds - current
        // Show remaining time with minus sign
        timeLabel.text = "-" + formatTime(remaining)
        progressSlider.value = Float(current / durationSeconds)
    }

    private func canShowProgress(hasDuration: Bool) -> Bool {
        if isLiveContent {
            return false
        }
        let isLiveStream = streamDecoderActive && !hasDuration
        return (showProgressBar && !isLiveStream) || (streamDecoderActive && hasDuration)
    }

    private func updateSeekability() {
        let hasDuration = effectiveDurationSeconds() != nil
        let canShowProgress = canShowProgress(hasDuration: hasDuration)
        let canSeek = hasDuration && controlsEnabled && canShowProgress
        progressSlider.isEnabled = canSeek
        progressSlider.isUserInteractionEnabled = canSeek
    }

    private func refreshProgressControls() {
        updateSeekability()
        updateProgressBarVisibility()
        startStreamProgressTimerIfNeeded()
    }

    private func startStreamProgressTimerIfNeeded() {
        guard streamDecoderActive else {
            stopStreamProgressTimer()
            return
        }
        guard streamIsPlaying else {
            stopStreamProgressTimer()
            return
        }
        let hasDuration = effectiveDurationSeconds() != nil
        let canShowProgress = canShowProgress(hasDuration: hasDuration)
        guard controlsEnabled, canShowProgress, hasDuration else {
            stopStreamProgressTimer()
            return
        }
        guard streamProgressTimer == nil else { return }

        let timer = DispatchSource.makeTimerSource(queue: .main)
        timer.schedule(deadline: .now(), repeating: .milliseconds(250))
        timer.setEventHandler { [weak self] in
            self?.tickStreamProgress()
        }
        streamProgressTimer = timer
        timer.resume()
    }

    private func stopStreamProgressTimer() {
        streamProgressTimer?.cancel()
        streamProgressTimer = nil
    }

    private func tickStreamProgress() {
        guard streamDecoderActive else { return }
        guard !isScrubbing, !isSeeking else { return }
        guard let componentId = streamComponentId else { return }
        guard let durationSeconds = effectiveDurationSeconds() else { return }
        guard let relativeSeconds = StreamDecoderRegistry.shared.playbackPositionSeconds(componentId: componentId) else {
            return
        }
        let currentSeconds = streamPlaybackBaseOffsetSeconds + relativeSeconds
        let endEpsilonSeconds = 0.5  // Increased tolerance for end detection
        let current = min(max(0, currentSeconds), durationSeconds)
        
        // Check for end-of-stream (either while playing OR if we've reached the end while paused)
        let reachedEnd = currentSeconds >= durationSeconds - endEpsilonSeconds
        if !loopEnabled && reachedEnd && !streamHasEnded {
            streamHasEnded = true
            streamIsPlaying = false
            stopStreamProgressTimer()
            updatePlayPauseUI(isPlaying: false)
            // Stop decoding without emitting a pause event; ended is the public signal.
            // The decoder should keep the last frame visible (pause doesn't clear the frame).
            _ = streamCommandHandler?("pause", ["currentTime": durationSeconds, "reason": "ended", "emitEvent": false])
            // Keep firstFrameDisplayed true and poster hidden to preserve last frame
            markFirstFrameRendered()
            send(.ended)
            showControlsTemporarily()
            return
        }
        let remaining = durationSeconds - current
        timeLabel.text = "-" + formatTime(remaining)
        if streamIsPlaying && !streamHasEnded && durationSeconds > 0 {
            progressSlider.value = Float(min(current, max(0, durationSeconds - endEpsilonSeconds)) / durationSeconds)
        } else {
            progressSlider.value = Float(current / durationSeconds)
        }
        send(.timeUpdate(currentTime: current, duration: durationSeconds))
    }

    private func formatTime(_ seconds: Double) -> String {
        let intVal = Int(seconds)
        let m = intVal / 60
        let s = intVal % 60
        if m >= 60 {
            let h = m / 60
            let m = m % 60
            return String(format: "%d:%02d:%02d", h, m, s)
        }
        return String(format: "%d:%02d", m, s)
    }

    private func updateControlsVisibility() {
        // HTML5 controls: when disabled, hide ALL control UI elements
        let hideControls = !controlsEnabled
        topBar.isHidden = hideControls
        bottomBar.isHidden = hideControls
        updateProgressBarVisibility()
    }

    private func updateProgressBarVisibility() {
        let hasDuration = effectiveDurationSeconds() != nil
        // Hide progress in live mode; otherwise use existing stream-duration rules.
        let canShowProgress = canShowProgress(hasDuration: hasDuration)
        let hideProgress = !controlsEnabled || !canShowProgress
        progressSlider.isHidden = hideProgress
        timeLabel.isHidden = hideProgress
    }

    private func updateCloseButtonVisibility() {
        // Show close button only if configured (for preview mode)
        // In fullscreen, never show it (use system back gesture instead)
        backButton.isHidden = !showCloseButton || isFullscreen
    }

    private func updateFullscreenButtonVisibility() {
        // Fullscreen button hidden if disabled or already in fullscreen
        fullscreenButton.isHidden = !showFullscreenButton || isFullscreen
    }

    private func showControlsTemporarily() {
        controlsHideWorkItem?.cancel()

        UIView.animate(withDuration: 0.3, delay: 0, options: [.curveEaseOut], animations: {
            self.topBar.alpha = 1
            self.bottomBar.alpha = 1
            self.topGradient.opacity = 1
            self.bottomGradient.opacity = 1
        })

        topBar.isUserInteractionEnabled = true
        bottomBar.isUserInteractionEnabled = true
        controlsVisible = true

        let work = DispatchWorkItem { [weak self] in
            guard let self = self else { return }
            self.controlsVisible = false
            UIView.animate(withDuration: 0.3, delay: 0, options: [.curveEaseIn], animations: {
                self.topBar.alpha = 0
                self.bottomBar.alpha = 0
                self.topGradient.opacity = 0
                self.bottomGradient.opacity = 0
            }, completion: { _ in
                // Only disable interaction after animation completes
                self.topBar.isUserInteractionEnabled = false
                self.bottomBar.isUserInteractionEnabled = false
            })
        }
        controlsHideWorkItem = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 3, execute: work)
    }

    // MARK: Settings (Quality & Speed)

    private func updateSettingsMenu() {

        // Initialize defaults if needed
        if let firstLabel = availableQualities.first?.label, currentQuality == nil {
            currentQuality = firstLabel
        }
        if !availablePlaybackRates.isEmpty,
           !availablePlaybackRates.contains(currentPlaybackRate) {
            currentPlaybackRate = availablePlaybackRates.first ?? 1.0
        }

        var menuSections: [UIMenu] = []

        // Quality section
        if !availableQualities.isEmpty {
            let qualityActions = availableQualities.enumerated().map { index, quality -> UIAction in
                let label = quality.label
                let state: UIMenuElement.State = (label == currentQuality) ? .on : .off
                let icon = state == .on ? UIImage(systemName: "checkmark") : nil
                return UIAction(title: label, image: icon, state: state) { [weak self] _ in
                    self?.handleQualitySelection(label: label)
                }
            }
            let qualitySection = UIMenu(
                title: L10n.string("lx_video_quality"),
                image: UIImage(systemName: "video.fill"),
                options: [.singleSelection],
                children: qualityActions
            )
            menuSections.append(qualitySection)
        }

        // Speed section
        if !availablePlaybackRates.isEmpty {
            let speedActions = availablePlaybackRates.map { rate -> UIAction in
                let state: UIMenuElement.State = rate == currentPlaybackRate ? .on : .off
                let icon = state == .on ? UIImage(systemName: "checkmark") : nil
                return UIAction(title: formattedRate(rate), image: icon, state: state) { [weak self] _ in
                    self?.handleSpeedSelection(rate: rate)
                }
            }
            let speedSection = UIMenu(
                title: L10n.string("lx_video_speed"),
                image: UIImage(systemName: "gauge.with.dots.needle.50percent"),
                options: [.singleSelection],
                children: speedActions
            )
            menuSections.append(speedSection)
        }

        // Update settings button - always use custom popup for consistency
        if menuSections.isEmpty {
            settingsButton.isHidden = true
            settingsButton.isEnabled = false
        } else {
            settingsButton.isHidden = false
            settingsButton.isEnabled = true
            // Ensure it's above other bottom controls
            bottomBar.bringSubviewToFront(settingsButton)
        }

        // No UIMenu - always use custom popup via handleSettingsTap
        settingsButton.menu = nil
        settingsButton.showsMenuAsPrimaryAction = false

        // Relayout to ensure the settings button is positioned correctly
        DispatchQueue.main.async { [weak self] in
            self?.layoutOverlay()
        }
    }

    private func handleQualitySelection(label: String) {
        currentQuality = label
        os_log("%@", log: Self.log, type: .info, "MediaPlayer quality selected: \(label)")

        let selectedQuality = availableQualities.first(where: { $0.label == label })
        let switchedUrl = selectedQuality?.url?.absoluteString

        if streamDecoderActive {
            send(.qualityChange(quality: label, url: switchedUrl))
            updateSettingsMenu()
            return
        }

        if let url = selectedQuality?.url, let player {
            os_log("%@", log: Self.log, type: .info, "MediaPlayer switching to internal URL: \(url.absoluteString)")
            pendingRestoreAfterLoad = (player.currentTime(), player.rate > 0)
            loadVideo(url: url)
        }

        send(.qualityChange(quality: label, url: switchedUrl))
        updateSettingsMenu()
    }

    private func handleSpeedSelection(rate: Double) {
        // Just set the rate - setPlaybackRate handles the logic and event emission
        setPlaybackRate(rate)
        // Note: setPlaybackRate emits .rateChange
    }

    private func formattedRate(_ rate: Double) -> String {
        if rate.truncatingRemainder(dividingBy: 1) == 0 {
            return String(format: "%.0fx", rate)
        }
        // Use %g to remove trailing zeros (1.5x instead of 1.50x)
        return String(format: "%gx", rate)
    }

    private func revealVideoIfReady(progressTime: Double? = nil, reason: String, sequence: UInt64) {
        guard waitingForFirstFrame else { return }
        guard sequence == loadingSequence else {
            os_log("%@", log: Self.log, type: .debug, "MediaPlayer IGNORE stale revealVideoIfReady seq=\(sequence) (current=\(loadingSequence))")
            return
        }

        // Only reveal when we have pixel buffer - THE RELIABLE SIGNAL
        guard reason == "pixelBuffer" else {
            return
        }

        performRevealVideo(reason: reason, sequence: sequence)
    }

    private func forceRevealVideo(sequence: UInt64) {
        guard waitingForFirstFrame else { return }
        guard sequence == loadingSequence else {
            os_log("%@", log: Self.log, type: .debug, "MediaPlayer IGNORE stale forceRevealVideo seq=\(sequence) (current=\(loadingSequence))")
            return
        }

        // Safety check: verify layer readiness; retry a few times before forcing reveal
        if !playerLayer.isReadyForDisplay {
            if forceRevealAttempts < 3 {
                forceRevealAttempts += 1
                let delay = 0.2 * Double(forceRevealAttempts)
                os_log("%@", log: Self.log, type: .info, "MediaPlayer timeout but layer not ready, retry \(forceRevealAttempts) after \(delay)s")
                DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
                    self?.forceRevealVideo(sequence: sequence)
                }
                return
            } else {
                LXLog.error("MediaPlayer still not ready after \(forceRevealAttempts) retries; keep waiting", category: "Media")
                // Only show poster on cold start (never rendered a frame)
                showPosterIfAvailable()
                scheduleRevealTimeout(sequence: sequence, delay: 1.0)
                return
            }
        }
        forceRevealAttempts = 0

        performRevealVideo(reason: "timeout", sequence: sequence)
    }

    private func performRevealVideo(reason: String, sequence: UInt64) {
        guard sequence == loadingSequence else {
            os_log("%@", log: Self.log, type: .debug, "MediaPlayer IGNORE stale performRevealVideo seq=\(sequence) (current=\(loadingSequence))")
            return
        }
        // Stop all frame detection mechanisms
        revealVideoWorkItem?.cancel()
        revealVideoWorkItem = nil
        stopDisplayLink()

        os_log("%@", log: Self.log, type: .info, "MediaPlayer reveal video seq=\(sequence) (reason=\(reason))")

        waitingForFirstFrame = false
        revealRenderableVideoFrame()

        let shouldPlay = desiredPlayWhenReady
        if shouldPlay {
            startPlaybackNow()
        } else {
            updatePlayPauseUI(isPlaying: false)
        }
    }

    @objc private func handleAppWillResignActive() {
        wasPlayingBeforeBackground = (player?.timeControlStatus == .playing) || ((player?.rate ?? 0) > 0.01) || (streamDecoderActive && streamIsPlaying)
        if wasPlayingBeforeBackground {
            pause()
        } else {
            updatePlayPauseUI(isPlaying: false)
        }
        // Do NOT reset firstFrameDisplayed or show poster on app background.
        // Poster should only show on cold start (before any playback).
        // Keep the last rendered frame visible when returning from background.
        desiredPlayWhenReady = wasPlayingBeforeBackground
    }

    @objc private func handleAppDidBecomeActive() {
        let isPlaying = (player?.timeControlStatus == .playing) || ((player?.rate ?? 0) > 0.01) || (streamDecoderActive && streamIsPlaying)
        updatePlayPauseUI(isPlaying: isPlaying)

        // Auto-resume playback if it was playing before background
        if wasPlayingBeforeBackground {
            wasPlayingBeforeBackground = false
            play()
        }
    }

    // MARK: - Frame Detection (Reliable Signal)

    @objc private func displayLinkDidRefresh() {
        guard waitingForFirstFrame else {
            stopDisplayLink()
            return
        }

        checkPixelBufferAvailability(sequence: loadingSequence)
    }

    private func checkPixelBufferAvailability(sequence: UInt64) {
        guard waitingForFirstFrame else { return }
        guard let output = videoOutput else { return }

        let itemTime = output.itemTime(forHostTime: CACurrentMediaTime())

        // This is THE reliable signal: actual pixel buffer is available
        if output.hasNewPixelBuffer(forItemTime: itemTime) {
            os_log("%@", log: Self.log, type: .info, "MediaPlayer FIRST FRAME DETECTED via videoOutput seq=\(sequence)")
            stopDisplayLink()
            revealVideoIfReady(progressTime: itemTime.seconds, reason: "pixelBuffer", sequence: sequence)
        }
    }

    private func stopDisplayLink() {
        displayLink?.invalidate()
        displayLink = nil
    }

    private func scheduleRevealTimeout(sequence: UInt64, delay: TimeInterval = 1.5) {
        revealVideoWorkItem?.cancel()
        let work = DispatchWorkItem { [weak self] in
            guard let self = self else { return }
            guard sequence == self.loadingSequence else {
                os_log("%@", log: Self.log, type: .debug, "MediaPlayer IGNORE stale timeout seq=\(sequence) (current=\(self.loadingSequence))")
                return
            }
            if self.waitingForFirstFrame {
                os_log("%@", log: Self.log, type: .info, "MediaPlayer force reveal after timeout seq=\(sequence)")
                self.forceRevealVideo(sequence: sequence)
            }
        }
        revealVideoWorkItem = work
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: work)
    }

    private func armFrameDetection(sequence: UInt64) {
        if waitingForFirstFrame {
            // Already armed for this sequence
            return
        }
        waitingForFirstFrame = true
        startDisplayLink(sequence: sequence)
        scheduleRevealTimeout(sequence: sequence)
        loadingIndicator.startAnimating()
        overlayView.bringSubviewToFront(loadingIndicator)
    }

    private func startDisplayLink(sequence: UInt64) {
        stopDisplayLink()
        let link = CADisplayLink(target: self, selector: #selector(displayLinkDidRefresh))
        link.add(to: .main, forMode: .common)
        displayLink = link
        os_log("%@", log: Self.log, type: .debug, "MediaPlayer started displayLink for frame detection seq=\(sequence)")
    }

    // MARK: - UI actions
    @objc private func handleTap() {
        if controlsVisible {
            controlsHideWorkItem?.cancel()
            controlsVisible = false
            UIView.animate(withDuration: 0.3, animations: {
                self.topBar.alpha = 0
                self.bottomBar.alpha = 0
                self.topGradient.opacity = 0
                self.bottomGradient.opacity = 0
            }, completion: { _ in
                // Only disable interaction after animation completes
                self.topBar.isUserInteractionEnabled = false
                self.bottomBar.isUserInteractionEnabled = false
            })
        } else {
            showControlsTemporarily()
        }
    }

    @objc private func handlePlayPauseTap() {
        if streamDecoderActive {
            if streamIsPlaying {
                pause()
            } else {
                // Stream-mode play intent: allow JS/Rust to lazily start/resume the stream session.
                send(.raw(name: "playrequest", data: [:]))
                play()
            }
            return
        }

        // Stream-mode placeholder: src is empty so AVPlayer isn't created yet. Treat tap as a
        // play request intent and allow toggling (tap again cancels).
        if player == nil, pendingStreamPlayRequest {
            pause()
            return
        }

        if player?.timeControlStatus == .playing {
            pause()
            return
        }

        // User explicitly tapped play - always allow playback
        // Reset waiting state if player has valid item loaded
        if player?.currentItem != nil {
            waitingForFirstFrame = false
        }

        // Check if video ended (at the end position)
        if let duration = player?.currentItem?.duration,
           let currentTime = player?.currentTime(),
           duration.isValid && !duration.isIndefinite,
           abs(CMTimeGetSeconds(currentTime) - CMTimeGetSeconds(duration)) < 0.5 {
            // Video ended, restart from beginning
            player?.seek(to: .zero)
        }
        play()
    }

    @objc private func handleFullscreenTap() {
        // Fullscreen is always allowed unless controls are disabled
        if isFullscreen {
            exitFullscreen()
        } else {
            enterFullscreen()
        }
        showControlsTemporarily()
    }

    @objc private func handleBackTap() {
        if isFullscreen {
            exitFullscreen()
        }
    }

    @objc private func handleSettingsTap() {
        guard !availableQualities.isEmpty || !availablePlaybackRates.isEmpty else { return }

        // Toggle: if already showing, dismiss it
        if view.subviews.contains(where: { $0.tag == 9998 }) {
            dismissSettingsPopup()
            return
        }

        // Show custom beautiful popup (consistent experience)
        showSettingsPopup()
        showControlsTemporarily()
    }

    private func showSettingsPopup() {
        // Prevent duplicate popups
        if view.subviews.contains(where: { $0.tag == 9998 }) {
            return
        }

        var yOffset: CGFloat = 8
        let menuWidth: CGFloat = 180

        let hasQuality = !availableQualities.isEmpty
        let hasSpeed = !availablePlaybackRates.isEmpty

        // Create popup with solid background (simpler and more reliable for touch)
        let popup = UIView()
        popup.backgroundColor = UIColor(white: 0.18, alpha: 0.97)  // Dark semi-transparent
        popup.layer.cornerRadius = 13
        popup.clipsToBounds = true

        // Add subtle border and shadow for depth
        popup.layer.borderColor = UIColor.white.withAlphaComponent(0.15).cgColor
        popup.layer.borderWidth = 0.5
        popup.layer.shadowColor = UIColor.black.cgColor
        popup.layer.shadowOffset = CGSize(width: 0, height: 4)
        popup.layer.shadowRadius = 12
        popup.layer.shadowOpacity = 0.4

        // Quality option
        if hasQuality {
            let currentQualityText = currentQuality ?? "Auto"
            let button = createMainMenuButton(
                title: L10n.string("lx_video_quality"),
                subtitle: currentQualityText,
                action: #selector(handleShowQualitySubmenu)
            )
            button.frame = CGRect(x: 8, y: yOffset, width: menuWidth - 16, height: 44)
            popup.addSubview(button)
            yOffset += 44
        }

        // Speed option
        if hasSpeed {
            let button = createMainMenuButton(
                title: L10n.string("lx_video_speed"),
                subtitle: formattedRate(currentPlaybackRate),
                action: #selector(handleShowSpeedSubmenu)
            )
            button.frame = CGRect(x: 8, y: yOffset, width: menuWidth - 16, height: 44)
            popup.addSubview(button)
            yOffset += 44
        }

        yOffset += 8

        // Size popup
        popup.frame = CGRect(x: 0, y: 0, width: menuWidth, height: yOffset)

        // Position near settings button
        let settingsFrame = settingsButton.convert(settingsButton.bounds, to: view)
        var popupX: CGFloat
        var popupY: CGFloat

        if isFullscreen {
            // In fullscreen (landscape), show to the left of settings button
            popupX = settingsFrame.minX - menuWidth - 16
            popupY = max(20, min(settingsFrame.midY - popup.frame.height / 2, view.bounds.height - popup.frame.height - 20))
        } else {
            // In normal mode (portrait), show above settings button
            popupX = max(16, min(settingsFrame.midX - menuWidth / 2, view.bounds.width - menuWidth - 16))
            popupY = settingsFrame.minY - popup.frame.height - 12
        }
        popupX = max(12, min(popupX, view.bounds.width - menuWidth - 12))
        popupY = max(12, min(popupY, view.bounds.height - popup.frame.height - 12))
        popup.frame.origin = CGPoint(x: popupX, y: popupY)

        // Add to view with tap-to-dismiss overlay
        let overlay = UIButton(type: .custom)
        overlay.frame = view.bounds
        overlay.backgroundColor = UIColor.black.withAlphaComponent(0.3)
        overlay.tag = 9999
        overlay.addTarget(self, action: #selector(dismissSettingsPopup), for: .touchUpInside)

        // Add overlay and popup
        view.addSubview(overlay)
        view.addSubview(popup)
        popup.tag = 9998

        // Beautiful spring animation
        let initialTransform: CGAffineTransform
        if isFullscreen {
            initialTransform = CGAffineTransform(scaleX: 0.8, y: 0.8).concatenating(CGAffineTransform(translationX: 40, y: 0))
        } else {
            initialTransform = CGAffineTransform(scaleX: 0.8, y: 0.8).concatenating(CGAffineTransform(translationX: 0, y: 20))
        }
        popup.transform = initialTransform
        popup.alpha = 0
        overlay.alpha = 0

        UIView.animate(withDuration: 0.4, delay: 0, usingSpringWithDamping: 0.8, initialSpringVelocity: 0.5, options: [.curveEaseOut]) {
            popup.transform = .identity
            popup.alpha = 1
            overlay.alpha = 1
        }
    }

    private func createMainMenuButton(title: String, subtitle: String, action: Selector) -> UIButton {
        let button = UIButton(type: .custom)
        button.addTarget(self, action: action, for: .touchUpInside)
        button.backgroundColor = UIColor.white.withAlphaComponent(0.08)
        button.layer.cornerRadius = 10

        // Title
        let titleLabel = UILabel()
        titleLabel.text = title
        titleLabel.font = UIFont.systemFont(ofSize: 15, weight: .medium)
        titleLabel.textColor = .white
        titleLabel.frame = CGRect(x: 12, y: 8, width: 100, height: 18)
        titleLabel.isUserInteractionEnabled = false
        button.addSubview(titleLabel)

        // Subtitle (current value)
        let subtitleLabel = UILabel()
        subtitleLabel.text = subtitle
        subtitleLabel.font = UIFont.systemFont(ofSize: 12, weight: .regular)
        subtitleLabel.textColor = UIColor.white.withAlphaComponent(0.6)
        subtitleLabel.frame = CGRect(x: 12, y: 24, width: 100, height: 14)
        subtitleLabel.isUserInteractionEnabled = false
        button.addSubview(subtitleLabel)

        // Chevron
        let chevron = UIImageView(image: UIImage(systemName: "chevron.right", withConfiguration: UIImage.SymbolConfiguration(pointSize: 12, weight: .semibold)))
        chevron.tintColor = UIColor.white.withAlphaComponent(0.4)
        chevron.frame = CGRect(x: 144, y: 16, width: 12, height: 12)
        chevron.isUserInteractionEnabled = false
        button.addSubview(chevron)

        return button
    }

    private func createCompactMenuButton(title: String, isSelected: Bool, tag: Int, action: Selector) -> UIButton {
        let button = UIButton(type: .system)
        button.tag = tag
        button.addTarget(self, action: action, for: .touchUpInside)

        // Background for selected state
        if isSelected {
            button.backgroundColor = UIColor.systemBlue.withAlphaComponent(0.2)
            button.layer.cornerRadius = 8
        }

        // Title
        button.setTitle(title, for: .normal)
        button.setTitleColor(.white, for: .normal)
        button.titleLabel?.font = UIFont.systemFont(ofSize: 15, weight: isSelected ? .medium : .regular)
        button.contentHorizontalAlignment = .left
        button.titleEdgeInsets = UIEdgeInsets(top: 0, left: 12, bottom: 0, right: 32)

        // Checkmark for selected
        if isSelected {
            let checkmark = UIImageView(image: UIImage(systemName: "checkmark", withConfiguration: UIImage.SymbolConfiguration(pointSize: 13, weight: .semibold)))
            checkmark.translatesAutoresizingMaskIntoConstraints = false
            checkmark.tintColor = .systemBlue
            button.addSubview(checkmark)
            NSLayoutConstraint.activate([
                checkmark.centerYAnchor.constraint(equalTo: button.centerYAnchor),
                checkmark.trailingAnchor.constraint(equalTo: button.trailingAnchor, constant: -12),
                checkmark.widthAnchor.constraint(equalToConstant: 16),
                checkmark.heightAnchor.constraint(equalToConstant: 16)
            ])
        }

        return button
    }

    @objc private func dismissSettingsPopup() {
        let overlay = view.subviews.first(where: { $0.tag == 9999 })
        let popup = view.subviews.first(where: { $0.tag == 9998 })

        guard overlay != nil || popup != nil else { return }

        // Elegant fade-out animation
        UIView.animate(withDuration: 0.2, animations: {
            popup?.alpha = 0
            overlay?.alpha = 0
            popup?.transform = CGAffineTransform(scaleX: 0.9, y: 0.9)
        }) { _ in
            overlay?.removeFromSuperview()
            popup?.removeFromSuperview()
        }
    }

    @objc private func handleShowQualitySubmenu() {
        dismissSettingsPopup()
        showSubmenu(type: .quality)
    }

    @objc private func handleShowSpeedSubmenu() {
        dismissSettingsPopup()
        showSubmenu(type: .speed)
    }

    private enum SubmenuType {
        case quality
        case speed
    }

    private func showSubmenu(type: SubmenuType) {
        var yOffset: CGFloat = 8
        let menuWidth: CGFloat = 200

        // Create popup with solid background (simpler and more reliable for touch)
        let popup = UIView()
        popup.backgroundColor = UIColor(white: 0.18, alpha: 0.97)  // Dark semi-transparent
        popup.layer.cornerRadius = 13
        popup.clipsToBounds = true

        // Add subtle border and shadow for depth
        popup.layer.borderColor = UIColor.white.withAlphaComponent(0.15).cgColor
        popup.layer.borderWidth = 0.5
        popup.layer.shadowColor = UIColor.black.cgColor
        popup.layer.shadowOffset = CGSize(width: 0, height: 4)
        popup.layer.shadowRadius = 12
        popup.layer.shadowOpacity = 0.4

        switch type {
        case .quality:
            for (index, quality) in availableQualities.enumerated() {
                let label = quality.label
                let isSelected = (label == currentQuality)
                let button = createCompactMenuButton(title: label, isSelected: isSelected, tag: 1000 + index, action: #selector(handlePopupQualityTap(_:)))
                button.frame = CGRect(x: 8, y: yOffset, width: menuWidth - 16, height: 36)
                popup.addSubview(button)
                yOffset += 36
            }

        case .speed:
            for (index, rate) in availablePlaybackRates.enumerated() {
                let isSelected = (rate == currentPlaybackRate)
                let button = createCompactMenuButton(title: formattedRate(rate), isSelected: isSelected, tag: 2000 + index, action: #selector(handlePopupSpeedTap(_:)))
                button.frame = CGRect(x: 8, y: yOffset, width: menuWidth - 16, height: 36)
                popup.addSubview(button)
                yOffset += 36
            }
        }

        yOffset += 8
        popup.frame = CGRect(x: 0, y: 0, width: menuWidth, height: yOffset)

        // Position
        let settingsFrame = settingsButton.convert(settingsButton.bounds, to: view)
        var popupX: CGFloat
        var popupY: CGFloat

        if isFullscreen {
            popupX = settingsFrame.minX - menuWidth - 16
            popupY = max(20, min(settingsFrame.midY - popup.frame.height / 2, view.bounds.height - popup.frame.height - 20))
        } else {
            popupX = max(16, min(settingsFrame.midX - menuWidth / 2, view.bounds.width - menuWidth - 16))
            popupY = settingsFrame.minY - popup.frame.height - 12
        }
        popup.frame.origin = CGPoint(x: popupX, y: popupY)

        // Overlay
        let overlay = UIButton(type: .custom)
        overlay.frame = view.bounds
        overlay.backgroundColor = UIColor.black.withAlphaComponent(0.3)
        overlay.tag = 9999
        overlay.addTarget(self, action: #selector(dismissSettingsPopup), for: .touchUpInside)

        // Add overlay and popup
        view.addSubview(overlay)
        view.addSubview(popup)
        popup.tag = 9998

        // Animation
        let initialTransform: CGAffineTransform
        if isFullscreen {
            initialTransform = CGAffineTransform(scaleX: 0.8, y: 0.8).concatenating(CGAffineTransform(translationX: 40, y: 0))
        } else {
            initialTransform = CGAffineTransform(scaleX: 0.8, y: 0.8).concatenating(CGAffineTransform(translationX: 0, y: 20))
        }
        popup.transform = initialTransform
        popup.alpha = 0
        overlay.alpha = 0

        UIView.animate(withDuration: 0.3, delay: 0, usingSpringWithDamping: 0.8, initialSpringVelocity: 0.5, options: [.curveEaseOut]) {
            popup.transform = .identity
            popup.alpha = 1
            overlay.alpha = 1
        }
    }

    @objc private func handlePopupQualityTap(_ sender: UIButton) {
        let index = sender.tag - 1000
        if index >= 0 && index < availableQualities.count {
            let label = availableQualities[index].label
            handleQualitySelection(label: label)
        }
        dismissSettingsPopup()
    }

    @objc private func handlePopupSpeedTap(_ sender: UIButton) {
        let index = sender.tag - 2000
        if index >= 0 && index < availablePlaybackRates.count {
            let rate = availablePlaybackRates[index]
            handleSpeedSelection(rate: rate)
        }
        dismissSettingsPopup()
    }

    private func enterFullscreen() {
        guard !isFullscreen, let windowScene = view.window?.windowScene else { return }

        isFullscreen = true
        applyCornerRadius()

        // Save original state
        originalSuperview = view.superview
        originalFrame = view.frame
        originalTransform = view.transform
        originalAutoresizingMask = view.autoresizingMask

        // Create dedicated fullscreen window (like MediaPreview)
        let window = UIWindow(windowScene: windowScene)
        window.windowLevel = .statusBar + 1  // Above status bar but don't affect main app
        window.backgroundColor = .black

        // Create fullscreen view controller with status bar hidden
        let viewController = FullscreenPlayerViewController()
        viewController.playerView = view
        // Set callback to update player layers when ViewController layouts
        viewController.onLayoutChanged = { [weak self] in
            guard let self = self else { return }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            self.playerLayer.frame = self.view.bounds
            CATransaction.commit()
            self.applyDisplayRotationTransform()
            self.layoutOverlay()
        }
        window.rootViewController = viewController

        // Keep references
        fullscreenWindow = window
        fullscreenViewController = viewController

        // Remove from current parent
        view.removeFromSuperview()

        // Show fullscreen window
        window.makeKeyAndVisible()

        // Rotate the view content to landscape using transform
        let screenBounds = UIScreen.main.bounds
        DispatchQueue.main.async { [weak self] in
            guard let self = self else { return }

            // Rotate view 90 degrees
            self.view.transform = CGAffineTransform(rotationAngle: .pi / 2)
            // Swap width and height to fit landscape
            self.view.frame = CGRect(x: 0, y: 0, width: screenBounds.height, height: screenBounds.width)

            // Update layers
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            self.playerLayer.frame = self.view.bounds
            CATransaction.commit()
            self.applyDisplayRotationTransform()
            self.layoutOverlay()
        }

        // Update UI
        fullscreenButton.setImage(LxIcon.image(named: "icon_fullscreen_exit"), for: .normal)
        updateCloseButtonVisibility()
        updateEndedPosterVisibility()
        send(.fullscreenChange(fullScreen: true, direction: "horizontal"))

        os_log("%@", log: Self.log, type: .info, "MediaPlayer entered fullscreen")
    }

    private func exitFullscreen() {
        guard isFullscreen,
              let originalSuperview = originalSuperview else {
            LXLog.error("MediaPlayer exitFullscreen failed: no original superview", category: "Media")
            return
        }

        os_log("%@", log: Self.log, type: .info, "MediaPlayer exitFullscreen: originalFrame=\(NSCoder.string(for: originalFrame))")

        isFullscreen = false
        isTransitioningFullscreen = true  // Block external updates during transition

        // Save original window
        let originalWindow = originalSuperview.window

        // Remove from fullscreen window without animation
        view.removeFromSuperview()

        // Restore all original properties BEFORE adding back to parent
        // This prevents any intermediate layout/animation
        view.transform = originalTransform
        view.autoresizingMask = originalAutoresizingMask
        view.frame = originalFrame

        // Disable animations during restoration
        CATransaction.begin()
        CATransaction.setDisableActions(true)

        // Add back to original parent
        originalSuperview.addSubview(view)

        // Force frame to stay at original position
        view.frame = originalFrame

        CATransaction.commit()

        // Update player layers immediately
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        playerLayer.frame = view.bounds
        CATransaction.commit()
        applyDisplayRotationTransform()
        applyCornerRadius()
        layoutOverlay()

        // Clean up fullscreen window AFTER view is restored
        // Just hide the window, system will automatically restore the original key window
        fullscreenWindow?.isHidden = true
        fullscreenWindow?.rootViewController = nil
        fullscreenWindow = nil
        fullscreenViewController = nil

        // No need to explicitly call makeKey or rotate device
        // Transform is already restored to identity in the restoration code above

        // Update UI
        fullscreenButton.setImage(LxIcon.image(named: "icon_fullscreen_enter"), for: .normal)
        updateCloseButtonVisibility()
        updateEndedPosterVisibility()
        send(.fullscreenChange(fullScreen: false, direction: "vertical"))

        os_log("%@", log: Self.log, type: .info, "MediaPlayer exited fullscreen")

        // Clear transition flag after a delay to allow JS side to settle
        // This prevents the JS side's component.update from overriding our restored frame
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in
            self?.isTransitioningFullscreen = false
            os_log("%@", log: Self.log, type: .info, "MediaPlayer fullscreen transition complete")
        }
    }

    @objc private func handleSliderTouchDown() {
        isScrubbing = true
        onScrubStateChanged?(true)
        suppressWaitingUntil = .greatestFiniteMagnitude
        wasPlayingOnScrubStart = streamDecoderActive ? streamIsPlaying : (player?.timeControlStatus == .playing)
        wasEndedOnScrubStart = streamDecoderActive ? streamHasEnded : false
        if !streamDecoderActive {
            player?.pause()
        }
        controlsHideWorkItem?.cancel()
    }

    @objc private func handleSliderChange() {
        controlsHideWorkItem?.cancel()

        // Real-time scrubbing - seek while dragging with throttling
        guard isScrubbing, let durationSeconds = effectiveDurationSeconds() else { return }

        if streamDecoderActive {
            let target = Double(progressSlider.value) * durationSeconds
            let remaining = durationSeconds - target
            timeLabel.text = "-" + formatTime(max(0, remaining))
            return
        }
        guard let player = player else { return }

        let now = CACurrentMediaTime()
        // Throttle seeks to every 100ms to avoid overwhelming AVPlayer
        guard now - lastScrubTime > 0.1 else { return }
        lastScrubTime = now

        let target = Double(progressSlider.value) * durationSeconds
        let time = CMTime(seconds: target, preferredTimescale: 600)
        // Use toleranceBefore/After for faster scrubbing (not frame-accurate)
        player.seek(to: time, toleranceBefore: CMTime(seconds: 0.5, preferredTimescale: 600),
                    toleranceAfter: CMTime(seconds: 0.5, preferredTimescale: 600))
    }

    @objc private func handleSliderTouchUp() {
        guard isScrubbing else { return }
        isScrubbing = false
        onScrubStateChanged?(false)
        suppressWaitingUntil = CACurrentMediaTime() + 1.5

        guard let durationSeconds = effectiveDurationSeconds() else { return }
        let target = Double(progressSlider.value) * durationSeconds

        // Final precise seek on release
        seek(to: target)

        // Resume playback only if it was playing before the scrub started, or if we scrubbed from ended state.
        let shouldAutoPlay = wasPlayingOnScrubStart || wasEndedOnScrubStart
        if shouldAutoPlay {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { [weak self] in
                self?.play()
            }
        } else {
            updatePlayPauseUI(isPlaying: false)
        }
        showControlsTemporarily()
    }

    // MARK: - Direct Slider Scrub Callbacks (from DebugSlider pan gesture)

    private func handleSliderScrubStart() {
        isScrubbing = true
        onScrubStateChanged?(true)
        suppressWaitingUntil = .greatestFiniteMagnitude
        controlsHideWorkItem?.cancel()
        wasPlayingOnScrubStart = streamDecoderActive ? streamIsPlaying : (player?.timeControlStatus == .playing)
        wasEndedOnScrubStart = streamDecoderActive ? streamHasEnded : false
        
        // Pause playback during scrub for both AVPlayer and stream modes
        if streamDecoderActive {
            if streamIsPlaying {
                _ = streamCommandHandler?("pause", ["reason": "scrub", "emitEvent": false])
                // Don't update streamIsPlaying here - we'll restore it on scrub end
            }
        } else {
            player?.pause()
        }
    }

    private func handleSliderScrub(value: Float) {
        guard let durationSeconds = effectiveDurationSeconds() else { return }
        let target = Double(value) * durationSeconds
        if streamDecoderActive {
            let remaining = durationSeconds - target
            timeLabel.text = "-" + formatTime(max(0, remaining))
            return
        }
        guard let player = player else { return }

        let time = CMTime(seconds: target, preferredTimescale: 600)
        // Use toleranceBefore/After for faster scrubbing
        player.seek(to: time, toleranceBefore: CMTime(seconds: 0.5, preferredTimescale: 600),
                    toleranceAfter: CMTime(seconds: 0.5, preferredTimescale: 600))
    }

    private func handleSliderSeekComplete(value: Float) {
        guard let durationSeconds = effectiveDurationSeconds() else { return }
        let target = Double(value) * durationSeconds
        // Final precise seek
        seek(to: target)
    }

    private func handleSliderScrubEnd() {
        isScrubbing = false
        onScrubStateChanged?(false)
        suppressWaitingUntil = CACurrentMediaTime() + 1.5

        // Resume playback only if it was playing before the scrub started, or if we scrubbed from ended state.
        if wasPlayingOnScrubStart || wasEndedOnScrubStart {
            play()
        } else {
            updatePlayPauseUI(isPlaying: false)
        }

        // Hide controls after delay
        showControlsTemporarily()
    }

    @objc private func handleVolumeTap() {
        if streamDecoderActive {
            streamMuted.toggle()
            if !streamMuted && streamVolume < 0.1 {
                streamVolume = 0.7
                volumeSlider.value = 0.7
            }
            streamCommandHandler?("setMuted", ["muted": streamMuted])
            streamCommandHandler?("setVolume", ["volume": Double(streamVolume)])
            updateVolumeIcon(volume: streamMuted ? 0 : streamVolume)
            reportVolumeState()
            showControlsTemporarily()
            return
        }

        guard let player = player else { return }

        let wasMuted = player.isMuted
        player.isMuted = !wasMuted

        if player.isMuted {
            updateVolumeIcon(volume: 0)
        } else {
            if player.volume < 0.1 {
                player.volume = 0.7
                volumeSlider.value = 0.7
            }
            updateVolumeIcon(volume: player.volume)
        }

        reportVolumeState()
        showControlsTemporarily()
    }

    @objc private func handleVolumeChange(sender: UISlider) {
        let vol = sender.value
        if streamDecoderActive {
            streamVolume = vol
            streamMuted = vol == 0
            streamCommandHandler?("setMuted", ["muted": streamMuted])
            streamCommandHandler?("setVolume", ["volume": Double(vol)])
            updateVolumeIcon(volume: vol)
            reportVolumeState()
            return
        }

        player?.volume = vol
        if vol > 0 {
            player?.isMuted = false
        }
        updateVolumeIcon(volume: vol)
        reportVolumeState()
    }

    /// One `volumechange` per actual change; audio focus treats muted or zero volume as inaudible.
    private func reportVolumeState() {
        let volume = streamDecoderActive ? streamVolume : (player?.volume ?? volumeSlider.value)
        let muted = streamDecoderActive ? streamMuted : (player?.isMuted ?? false)
        if let last = reportedVolumeState, last.volume == volume, last.muted == muted { return }
        reportedVolumeState = (volume, muted)
        send(.volumeChange(volume: Double(volume), muted: muted))
    }

    private func updateVolumeIcon(volume: Float) {
        let iconName = volume == 0 ? "icon_volume_off" : "icon_volume_on"
        volumeButton.setImage(LxIcon.image(named: iconName), for: .normal)
    }

}

// MARK: - Fullscreen ViewController
private final class FullscreenPlayerViewController: UIViewController {
    weak var playerView: UIView?
    var onLayoutChanged: (() -> Void)?

    override var prefersStatusBarHidden: Bool { true }
    override var preferredStatusBarStyle: UIStatusBarStyle { .lightContent }
    override var supportedInterfaceOrientations: UIInterfaceOrientationMask {
        .portrait
    }
    override var shouldAutorotate: Bool { false }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black

        if let playerView = playerView {
            playerView.translatesAutoresizingMaskIntoConstraints = true
            playerView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            playerView.frame = view.bounds
            view.addSubview(playerView)
        }
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        playerView?.frame = view.bounds
        onLayoutChanged?()
    }
}

#endif
