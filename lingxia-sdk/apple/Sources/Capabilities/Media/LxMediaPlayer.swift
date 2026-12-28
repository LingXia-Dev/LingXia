import Foundation
import AVFoundation
import os.log

#if os(iOS)
import UIKit

// AVPlayer with built-in controls, used by full-screen media preview.
private final class PlayerContainerView: UIView {
    weak var overlay: UIView?

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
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
    private func activatePlaybackAudioSession(_ mode: AVAudioSession.Mode = .moviePlayback) {
        LxAudioSession.owner.claim(nil, AudioSessionSetup(category: .playback, mode: mode)) { result in
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                if case .failure(let error) = result {
                    if mode != .default { return self.activatePlaybackAudioSession(.default) }
                    LXLog.warn("MediaPlayer failed to set audio session", category: "Media", error: error)
                }
                self.sessionAnswered = true
                if self.playWhenSessionAnswers {
                    self.playWhenSessionAnswers = false
                    self.startPlaybackNow()
                }
            }
        }
    }

    /// Playback starts only once the audio session answered.
    private var sessionAnswered = false
    private var playWhenSessionAnswers = false

    let view: UIView
    var onScrubStateChanged: ((Bool) -> Void)?
    /// Tells a host that draws its own controls over the player when to show them.
    var onControlsVisibleChanged: ((Bool) -> Void)?
    private let container: PlayerContainerView

    private let playerLayer = AVPlayerLayer()
    private var player: AVPlayer?
    private var timeObserver: Any?
    private var statusObserver: NSKeyValueObservation?
    private var timeControlStatusObserver: NSKeyValueObservation?
    private var videoOutput: AVPlayerItemVideoOutput?
    private var displayLink: CADisplayLink?
    private let eventHandler: (LxMediaEvent) -> Void

    // Config
    private var controlsEnabled = true  // HTML5 standard: show/hide all controls
    private var loopEnabled = false
    /// Covers the codec-init gap of a cold start; see `LxMediaTransitionOverlay`.
    private lazy var transitionOverlay = LxMediaTransitionOverlay(host: view)
    private var transitionGeneration: UInt64 = 0
    private var videoGravity: AVLayerVideoGravity = .resizeAspectFill
    private var displayRotationDegrees: Int = 0

    // State
    private var shouldShowControlsOnFirstPlay = false // Show controls on first play (for preview mode)
    private var currentLoadingURL: URL? // Loading or loaded; nil after a failure so the same URL loads again
    private var loadingSequence: UInt64 = 0 // Sequence number to identify stale callbacks

    // UI state
    private var controlsVisible = false {
        didSet {
            if controlsVisible != oldValue { onControlsVisibleChanged?(controlsVisible) }
        }
    }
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
    private let timeLabel = UILabel() // Shows remaining or total time
    private let progressSlider = DebugSlider()
    private var isScrubbing = false
    private var wasPlayingOnScrubStart = false
    private var lastScrubTime: TimeInterval = 0
    private var isSeeking = false  // A programmatic seek is in flight
    private var suppressWaitingUntil: TimeInterval = 0
    // Use DebugSlider to bypass WKScrollView pan-gesture interference (same reason as progressSlider).
    private let volumeSlider = DebugSlider()
    private let volumeButton = UIButton(type: .system)
    private let loadingIndicator = UIActivityIndicatorView(style: .large)
    private let tapCatcher = UIButton(type: .custom)
    private let posterImageView = UIImageView()

    // Poster state
    private var posterURL: URL?
    private var posterTask: Task<Void, Never>?
    private var lastTimeForPosterHide: Double = -1  // Track time for poster hiding (like HarmonyOS)
    private var pendingPosterHide = false  // Flag to delay poster hiding until time progresses
    private var urlHasEnded = false

    init(eventHandler: @escaping (LxMediaEvent) -> Void) {
        let container = PlayerContainerView(frame: .zero)
        self.container = container
        self.view = container
        self.eventHandler = eventHandler
        super.init()

        activatePlaybackAudioSession()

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

    func setFrame(_ frame: CGRect) {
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
        if let loop = config.loop {
            loopEnabled = loop
        }

        if let poster = config.poster {
            loadPoster(urlString: poster.absoluteString)
        }

        if let src = config.src {
            applySingleSource(url: src)
        }

        // Always use .pause to receive end notification, handle loop in videoDidEnd
        player?.actionAtItemEnd = .pause

        if let autoplay = config.autoplay, autoplay {
            play()
        } else {
            updatePlayPauseUI(isPlaying: false)
        }

        if let controls = config.controls {
            controlsEnabled = controls
            updateControlsVisibility()
        }

        if let showControls = config.showControlsOnInit {
            shouldShowControlsOnFirstPlay = showControls
        }

        if let objectFit = config.objectFit {
            applyObjectFit(objectFit)
        }

        if let rotateDegrees = config.rotateDegrees {
            setDisplayRotationDegrees(rotateDegrees)
        }

        refreshProgressControls()
    }

    private func setDisplayRotationDegrees(_ degrees: Int) {
        let normalized = normalizeRotation(degrees)
        if normalized != 0 && normalized != 90 && normalized != 180 && normalized != 270 {
            return
        }
        displayRotationDegrees = normalized
        applyDisplayRotationTransform()
    }

    /// Maps the fit onto the player layer, the poster and the transition overlay.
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

    func handle(command: LxMediaCommand) {
        switch command {
        case .play: play()
        case .pause: pause()
        case .stop: stop()
        }
    }

    /// Re-sending the current source must not restart the clip or drop a pending play().
    @MainActor
    private func applySingleSource(url: URL) {
        if url == currentLoadingURL && player?.currentItem != nil { return }
        beginSingleSourceColdStart(url: url)
    }

    /// The overlay covers AVPlayer's ~50-200 ms codec init, which would otherwise flash black.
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
        let generation = transitionGeneration
        LxMediaFrameCache.shared.load(url) { [weak self] image in
            guard let self = self, let image = image else { return }
            // Suppress if we've moved on or the layer already rendered the new item.
            guard self.transitionGeneration == generation else { return }
            guard !self.playerLayer.isReadyForDisplay else { return }
            self.transitionOverlay.show(image)
        }
    }

    func detach() {
        stop()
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
        return urlHasEnded
    }

    private func updateEndedPosterVisibility() {
        guard isEndedForPoster() else { return }
        guard let image = posterImageView.image, !image.size.equalTo(.zero) else { return }

        hidePosterView()
        playerLayer.opacity = 1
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
                LXLog.error("MediaPlayer failed to load poster: \((error as NSError).code)", category: "Media")
            }
        }
    }

    private func loadVideo(url: URL) {
        // Increment sequence number for this load operation
        loadingSequence &+= 1
        let currentSequence = loadingSequence
        currentLoadingURL = url
        urlHasEnded = false

        os_log("%@", log: Self.log, type: .info, "MediaPlayer loadVideo seq=\(currentSequence) url=\(LXLog.loggableURL(url.absoluteString))")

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
        os_log("%@", log: Self.log, type: .info, "MediaPlayer load url=\(LXLog.loggableURL(url.absoluteString))")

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
                    LXLog.error("MediaPlayer item failed seq=\(currentSequence)", category: "Media")
                    self.currentLoadingURL = nil
                    self.send(.error(code: "load_failed", message: msg))
                    self.stopDisplayLink()
                    self.revealVideoWorkItem?.cancel()
                    self.waitingForFirstFrame = false
                    self.firstFrameDisplayed = false
                    self.loadingIndicator.stopAnimating()
                    // Only show poster on cold start (never rendered a frame)
                    self.showPosterIfAvailable()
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
            LXLog.error("MediaPlayer item failed to play to end seq=\(currentSequence)", category: "Media")
            self.currentLoadingURL = nil
            self.send(.error(code: "play_failed", message: error))
            self.stopDisplayLink()
            self.revealVideoWorkItem?.cancel()
            self.waitingForFirstFrame = false
            self.firstFrameDisplayed = false
            self.loadingIndicator.stopAnimating()
            // Only show poster on cold start (never rendered a frame)
            self.showPosterIfAvailable()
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

    @objc private func videoDidEnd() {
        Task { @MainActor in
            os_log("%@", log: Self.log, type: .info, "MediaPlayer video ended (loop=\(String(loopEnabled)))")

            // Cancel pending play event on end
            pendingPlayEvent = false

            if loopEnabled {
                urlHasEnded = false
                // Loop: restart from beginning and continue playing without spinner
                waitingForFirstFrame = false
                markFirstFrameRendered()
                pendingPosterHide = false
                playerLayer.opacity = 1
                playerLayer.isHidden = false
                hidePosterView()

                player?.seek(to: .zero, toleranceBefore: .zero, toleranceAfter: .zero) { [weak self] finished in
                    guard let self = self, finished, self.loopEnabled else { return }
                    DispatchQueue.main.async {
                        self.player?.playImmediately(atRate: 1)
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
        }
    }

    private func play() {
        let wasEnded = urlHasEnded
        urlHasEnded = false
        restoreFromEndedStateIfNeeded(wasEnded)

        guard player != nil else { return }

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
        guard sessionAnswered else {
            playWhenSessionAnswers = true
            return
        }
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
                    player.playImmediately(atRate: 1)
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
        player.playImmediately(atRate: 1)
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
        isPausedByUser = true  // User explicitly paused
        player?.pause()
        // Cancel pending play event if pause is called before video started
        pendingPlayEvent = false
        desiredPlayWhenReady = false
        playWhenSessionAnswers = false
        // Always stop loading indicator when user explicitly pauses
        loadingIndicator.stopAnimating()
        send(.pause)
        updatePlayPauseUI(isPlaying: false)
        showControlsTemporarily()
    }

    private func stop() {
        isPausedByUser = true // Stopped by user
        urlHasEnded = false
        player?.pause()
        player?.seek(to: .zero)
        // Cancel pending play event on stop
        pendingPlayEvent = false
        desiredPlayWhenReady = false
        playWhenSessionAnswers = false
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
        eventHandler(event)
    }

    private func logStateEvent(_ event: LxMediaEvent) {
        switch event {
        case .play, .playing, .pause, .waiting, .ended, .stop:
            os_log("%@", log: Self.log, type: .info, "MediaPlayer event: \(event.name)")
        case .seeked(let time):
            os_log("%@", log: Self.log, type: .info, "MediaPlayer event: seeked time=\(time)")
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

        let safeTop: CGFloat = 0
        let safeBottom: CGFloat = 0
        let safeLeading: CGFloat = 0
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

        // Row 2: Controls (Play + Volume + Volume Slider)
        let controlY: CGFloat = 36  // Reduced from 45
        let spacing: CGFloat = 8  // Reduced from 12
        let volumeSliderWidth: CGFloat = 60  // Reduced from 80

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

    private func updateSeekability() {
        let canSeek = effectiveDurationSeconds() != nil && controlsEnabled
        progressSlider.isEnabled = canSeek
        progressSlider.isUserInteractionEnabled = canSeek
    }

    private func refreshProgressControls() {
        updateSeekability()
        updateProgressBarVisibility()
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
        let hideProgress = !controlsEnabled
        progressSlider.isHidden = hideProgress
        timeLabel.isHidden = hideProgress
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
        wasPlayingBeforeBackground = (player?.timeControlStatus == .playing) || ((player?.rate ?? 0) > 0.01)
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
        let isPlaying = (player?.timeControlStatus == .playing) || ((player?.rate ?? 0) > 0.01)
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

    @objc private func handleSliderTouchDown() {
        isScrubbing = true
        onScrubStateChanged?(true)
        suppressWaitingUntil = .greatestFiniteMagnitude
        wasPlayingOnScrubStart = player?.timeControlStatus == .playing
        player?.pause()
        controlsHideWorkItem?.cancel()
    }

    @objc private func handleSliderChange() {
        controlsHideWorkItem?.cancel()

        // Real-time scrubbing - seek while dragging with throttling
        guard isScrubbing, let durationSeconds = effectiveDurationSeconds() else { return }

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

        // Resume playback only if it was playing before the scrub started.
        let shouldAutoPlay = wasPlayingOnScrubStart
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
        wasPlayingOnScrubStart = player?.timeControlStatus == .playing
        player?.pause()
    }

    private func handleSliderScrub(value: Float) {
        guard let durationSeconds = effectiveDurationSeconds() else { return }
        let target = Double(value) * durationSeconds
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

        // Resume playback only if it was playing before the scrub started.
        if wasPlayingOnScrubStart {
            play()
        } else {
            updatePlayPauseUI(isPlaying: false)
        }

        // Hide controls after delay
        showControlsTemporarily()
    }

    @objc private func handleVolumeTap() {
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
        showControlsTemporarily()
    }

    @objc private func handleVolumeChange(sender: UISlider) {
        let vol = sender.value
        player?.volume = vol
        if vol > 0 {
            player?.isMuted = false
        }
        updateVolumeIcon(volume: vol)
    }

    private func updateVolumeIcon(volume: Float) {
        let iconName = volume == 0 ? "icon_volume_off" : "icon_volume_on"
        volumeButton.setImage(LxIcon.image(named: iconName), for: .normal)
    }

}

#endif
