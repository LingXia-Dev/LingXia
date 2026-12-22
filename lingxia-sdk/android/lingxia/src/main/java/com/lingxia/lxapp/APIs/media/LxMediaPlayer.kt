package com.lingxia.lxapp.APIs.media

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.view.Gravity
import android.view.SurfaceView
import android.view.TextureView
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import com.lingxia.app.Lingxia
import com.lingxia.app.LxLog
import com.lingxia.app.NativeApi
import com.lingxia.app.media.UrlPlayerEngine
import com.lingxia.app.media.UrlPlayerEngineFactory
import com.lingxia.app.media.UrlPlayerEngineRequest
import com.lingxia.app.media.UrlPlayerOutput
import com.lingxia.app.media.UrlPlayerOutputKind
import com.lingxia.lxapp.LxApp
import com.lingxia.lxapp.LxAppActivity
import com.lingxia.lxapp.APIs.media.player.DisplayTransform
import com.lingxia.lxapp.APIs.media.player.HostUrlEngineAdapter
import com.lingxia.lxapp.APIs.media.player.JsEventMapper
import com.lingxia.lxapp.APIs.media.player.PlayerCore
import com.lingxia.lxapp.APIs.media.player.PlayerEngine
import com.lingxia.lxapp.APIs.media.player.PlayerEvent as CorePlayerEvent
import com.lingxia.lxapp.APIs.media.player.PlayerSource as CorePlayerSource
import com.lingxia.lxapp.APIs.media.player.SurfaceHost
import com.lingxia.lxapp.APIs.media.player.UrlEngine
import com.lingxia.lxapp.APIs.media.player.UrlOutputPlanner
import java.io.File

private const val TAG = "LxMediaPlayer"

// Object fit modes
internal enum class LxMediaObjectFit {
    COVER, CONTAIN, FILL, FIT;

    companion object {
        fun fromString(value: String?): LxMediaObjectFit = when (value?.lowercase()) {
            "cover" -> COVER
            "contain" -> CONTAIN
            "fill" -> FILL
            "fit" -> FIT
            else -> COVER
        }
    }
}

internal data class LxMediaPlayerConfig(
    var loop: Boolean? = null,
    var controls: Boolean? = null,
)

// Typed events emitted by the player
sealed class LxMediaEvent {
    object Play : LxMediaEvent()
    object Pause : LxMediaEvent()
    object Stop : LxMediaEvent()
    object Ended : LxMediaEvent()
    object Waiting : LxMediaEvent()
    data class Seeked(val time: Double) : LxMediaEvent()
    data class TimeUpdate(val currentTime: Double, val duration: Double) : LxMediaEvent()
    data class RateChange(val rate: Double) : LxMediaEvent()
    data class VolumeChange(val volume: Double) : LxMediaEvent()
    data class LoadedMetadata(val width: Double, val height: Double, val duration: Double) : LxMediaEvent()
    data class Error(val code: String, val message: String) : LxMediaEvent()
}

/**
 * The video player behind `lx.media.preview`, with built-in controls.
 */
internal class LxMediaPlayer(
    private val context: Context,
    private val eventSink: (Map<String, Any>) -> Unit,
    private val typedEventSink: ((LxMediaEvent) -> Unit)? = null,
) {
    private companion object {
        private const val URL_PLAYER_LOG_TAG = "LingXia.UrlPlayer"
    }

    val view: FrameLayout = FrameLayout(context).apply {
        setBackgroundColor(Color.BLACK)
        clipToOutline = true
    }

    private val ownerKey: String = "preview/${System.identityHashCode(this).toString(16)}"

    private val urlFactory: UrlPlayerEngineFactory? = Lingxia.urlPlayerEngineFactory()

    private var surfaceHost: SurfaceHost? = null
    private var playerCore: PlayerCore? = null
    private var activeUrlEngine: PlayerEngine? = null
    private var pendingUrlEngine: UrlPlayerEngine? = null

    private var urlOutputContainer: FrameLayout? = null
    private var urlOutputView: View? = null
    private var lastHostCreateThrew = false
    private var controlsOverlay: LxMediaControlsOverlay? = null

    // Config state
    private var controlsEnabled = true
    private var loopEnabled = false
    private var currentVolume = 1.0
    private var isMuted = false
    private var objectFit = LxMediaObjectFit.COVER
    private var displayRotationDegrees = 0

    // State
    private var currentSource: Uri? = null
    private var isPausedByUser = false  // Track if user explicitly paused (vs buffering)
    private var isBufferingForUi = false
    private var videoWidth = 0.0
    private var videoHeight = 0.0
    private var videoRotationDegrees = 0

    // The controller drives advance / overlay / prefetch; the player exposes
    // the surface it needs (parseUri / loadSource / play).
    private val transitionOverlay = VideoTransitionOverlay(view)
    private val playlistHostImpl = object : LxMediaPlaylistController.PlaylistHost {
        override val context: Context get() = this@LxMediaPlayer.context
        override val isLoopEnabled: Boolean get() = loopEnabled
        override fun parseUri(src: String): Uri? = this@LxMediaPlayer.parseUri(src)
        override fun loadSourceForPlaylist(uri: Uri) { loadSource(uri) }
        override fun playFromPlaylist() { play() }
        override fun applyItemDisplay(item: LxMediaPlaylistItem) {
            item.objectFit?.let { setObjectFit(it) }
            item.rotateDegrees?.let { setDisplayRotationDegrees(it) }
        }
    }
    private val playlistController = LxMediaPlaylistController(playlistHostImpl)

    init {
        setupUI()
        setupCore()

        view.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
            applyInlineDisplayRotationTransform()
        }
    }

    private fun setupCore() {
        val output = urlOutputView ?: return
        surfaceHost = SurfaceHost(ownerKey = ownerKey, urlOutputView = output)
        playerCore = PlayerCore(
            createUrlEngine = { createUrlEngine() },
            emit = ::handleCoreEvent,
        )
    }

    private fun setupUI() {
        val container = FrameLayout(context).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
            setBackgroundColor(Color.BLACK)
        }
        urlOutputContainer = container

        val preferred = preferredUrlOutputKind()
        val resolved = UrlOutputPlanner.resolve(
            preferred = preferred,
            sdkInt = Build.VERSION.SDK_INT,
        )
        if (resolved.forceReason != null) {
            LxLog.w(URL_PLAYER_LOG_TAG, "Forcing TextureView reason=${resolved.forceReason}")
        }
        installUrlOutputView(resolved.kind)

        if (UrlOutputPlanner.shouldEagerCreate(resolved.kind)) {
            val created = createHostEngineOrNull()
            if (created == null) {
                replaceUrlOutputWithTextureView()
            } else {
                pendingUrlEngine = created
            }
        }

        view.addView(container)

        // Transition overlay sits above the player surface, below the controls
        // overlay. Shown only during item transitions (see LxMediaPlaylistController).
        transitionOverlay.attach()
        playlistController.bindOverlay(transitionOverlay)

        controlsOverlay = LxMediaControlsOverlay(context, this).also {
            view.addView(it.view)
        }
    }

    internal fun urlOutputHonorsAlpha(): Boolean = urlOutputView is TextureView

    internal fun urlOutputViewForTest(): View? = urlOutputView

    internal fun pendingUrlEngineForTest(): UrlPlayerEngine? = pendingUrlEngine

    internal fun urlFactorySnapshotForTest(): UrlPlayerEngineFactory? = urlFactory

    private fun preferredUrlOutputKind(): UrlPlayerOutputKind {
        val factory = urlFactory ?: return UrlPlayerOutputKind.TEXTURE_VIEW
        return try {
            factory.preferredOutput()
        } catch (t: Throwable) {
            LxLog.e(URL_PLAYER_LOG_TAG, "preferredOutput threw; using TextureView", t)
            UrlPlayerOutputKind.TEXTURE_VIEW
        }
    }

    private fun installUrlOutputView(kind: UrlPlayerOutputKind) {
        val container = urlOutputContainer ?: return
        val output = when (kind) {
            UrlPlayerOutputKind.TEXTURE_VIEW -> TextureView(context)
            UrlPlayerOutputKind.SURFACE_VIEW -> SurfaceView(context).apply {
                setZOrderOnTop(false)
                setZOrderMediaOverlay(false)
            }
        }
        output.layoutParams = FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT,
            Gravity.CENTER,
        )
        container.removeAllViews()
        container.addView(output)
        urlOutputView = output
        surfaceHost?.replaceUrlTokenFor(output)
    }

    private fun replaceUrlOutputWithTextureView() {
        if (urlOutputView is TextureView) return
        installUrlOutputView(UrlPlayerOutputKind.TEXTURE_VIEW)
    }

    private fun currentUrlOutput(): UrlPlayerOutput? {
        return when (val output = urlOutputView) {
            is TextureView -> UrlPlayerOutput.Texture(output)
            is SurfaceView -> UrlPlayerOutput.Surface(output)
            else -> null
        }
    }

    private fun engineRequest(): UrlPlayerEngineRequest? {
        val output = currentUrlOutput() ?: return null
        return UrlPlayerEngineRequest(
            context = context.applicationContext,
            ownerKey = ownerKey,
            output = output,
        )
    }

    private fun createHostEngineOrNull(): UrlPlayerEngine? {
        val factory = urlFactory ?: return null
        val request = engineRequest() ?: return null
        lastHostCreateThrew = false
        return try {
            factory.create(request)
        } catch (t: Throwable) {
            lastHostCreateThrew = true
            LxLog.e(URL_PLAYER_LOG_TAG, "create() threw; falling back to ExoPlayer", t)
            null
        }
    }

    private fun logUrlEngineResolve(engineClass: String, reason: String) {
        LxLog.i(URL_PLAYER_LOG_TAG, "engineClass=$engineClass reason=$reason")
    }

    private fun createUrlEngine(): PlayerEngine {
        val pending = pendingUrlEngine
        if (pending != null) {
            pendingUrlEngine = null
            logUrlEngineResolve(pending.javaClass.name, "host")
            return wrapHostEngine(pending)
        }

        val factory = urlFactory
        if (factory == null) {
            logUrlEngineResolve(UrlEngine::class.java.name, "null-factory")
            return createDefaultUrlEngine()
        }

        val created = createHostEngineOrNull()
        if (created != null) {
            logUrlEngineResolve(created.javaClass.name, "host")
            return wrapHostEngine(created)
        }

        val reason = when {
            lastHostCreateThrew -> "throw-fallback"
            else -> "null-create"
        }
        logUrlEngineResolve(UrlEngine::class.java.name, reason)
        return createDefaultUrlEngine()
    }

    private fun wrapHostEngine(engine: UrlPlayerEngine): PlayerEngine {
        val output = currentUrlOutput() ?: error("URL output view missing")
        val token = surfaceHost?.stableUrlToken() ?: error("URL surface token missing")
        return HostUrlEngineAdapter(
            host = engine,
            output = output,
            expectedToken = token,
        ).also { adapter ->
            activeUrlEngine = adapter
            adapter.setLoopEnabled(loopEnabled && !playlistController.isActive)
        }
    }

    private fun createDefaultUrlEngine(): PlayerEngine {
        if (urlOutputView is SurfaceView) {
            replaceUrlOutputWithTextureView()
            surfaceHost?.stableUrlToken()?.let { token ->
                playerCore?.setSurfaceToken(token)
            }
        }
        val texture = urlOutputView as? TextureView
            ?: TextureView(context).also { installed ->
                urlOutputView = installed
                urlOutputContainer?.removeAllViews()
                urlOutputContainer?.addView(installed)
                surfaceHost?.replaceUrlTokenFor(installed)
            }
        return UrlEngine(
            context = context.applicationContext,
            textureView = texture,
        ).also { engine ->
            activeUrlEngine = engine
            engine.setLoopEnabled(loopEnabled && !playlistController.isActive)
        }
    }

    private fun releasePendingUrlEngine() {
        val pending = pendingUrlEngine ?: return
        pendingUrlEngine = null
        try {
            pending.setListener(null)
            pending.release()
        } catch (_: Throwable) {
        }
    }

    private fun applyInnerObjectFitLayout() {
        val inner = urlOutputView ?: return
        val container = urlOutputContainer ?: return
        val cW = container.width
        val cH = container.height
        val (srcW, srcH) = getDisplayVideoSize()
        val layout = DisplayTransform.innerLayout(objectFit, cW, cH, srcW, srcH) ?: return
        val lp = FrameLayout.LayoutParams(layout.width, layout.height, layout.gravity)
        if (inner.layoutParams?.width != lp.width ||
            inner.layoutParams?.height != lp.height ||
            (inner.layoutParams as? FrameLayout.LayoutParams)?.gravity != lp.gravity
        ) {
            inner.layoutParams = lp
        }
    }

    fun update(config: LxMediaPlayerConfig) {
        config.loop?.let {
            loopEnabled = it
            activeUrlEngine?.setLoopEnabled(it && !playlistController.isActive)
        }
        config.controls?.let { controlsEnabled = it; controlsOverlay?.setVisible(it) }
        applyInlineDisplayRotationTransform()
    }

    /**
     * Feed a playlist with per-item display overrides. No-op if the item
     * list is unchanged.
     *
     * The controller never advances on Ended / Error: the preview's pager is
     * the source of truth for what plays next.
     *
     * @param startingIndex Where playback should begin on the *initial*
     *   apply, so the controller doesn't first load item 0 only to
     *   immediately seek away. Ignored when [items] is structurally
     *   unchanged from the previous apply — use [playlistGoToIndex] to
     *   move within an already-applied playlist.
     */
    fun applyPlaylist(items: List<LxMediaPlaylistItem>, startingIndex: Int = 0) {
        if (items.isEmpty()) {
            playlistController.deactivate()
            return
        }
        playlistController.apply(items, startingIndex)
    }

    /** Switch playlist position; no-op when not in playlist mode or already there. */
    fun playlistGoToIndex(index: Int) {
        playlistController.goToIndex(index)
    }

    fun snapshotCurrentPlaybackFrame(): Bitmap? {
        val textureView = urlOutputView as? TextureView ?: return null
        if (!textureView.isAvailable || textureView.width <= 0 || textureView.height <= 0) {
            return null
        }
        return try {
            textureView.getBitmap(textureView.width, textureView.height)
        } catch (_: OutOfMemoryError) {
            null
        } catch (_: Exception) {
            null
        }
    }

    fun attach(to: ViewGroup) {
        if (view.parent != to) {
            (view.parent as? ViewGroup)?.removeView(view)
            to.addView(view)
        }
    }

    fun detach() {
        controlsOverlay?.cancelPendingDeferredActions()
        playlistController.release()
        transitionOverlay.detach()
        playerCore?.release()
        playerCore = null
        activeUrlEngine = null
        releasePendingUrlEngine()
        (view.parent as? ViewGroup)?.removeView(view)
    }

    fun play() {
        isPausedByUser = false
        isBufferingForUi = true
        playerCore?.play()
    }

    fun pause() {
        isPausedByUser = true  // User explicitly paused
        isBufferingForUi = false
        controlsOverlay?.cancelPendingDeferredActions()
        playerCore?.pause()
    }

    fun seek(time: Double) {
        playerCore?.seek((time * 1000).toLong())
    }

    fun setVolume(volume: Double) {
        currentVolume = volume.coerceIn(0.0, 1.0)
        playerCore?.setVolume(currentVolume.toFloat())
    }

    fun setMuted(muted: Boolean) {
        isMuted = muted
        playerCore?.setMuted(muted)
    }

    fun setSuppressAutoShowControls(suppress: Boolean) {
        controlsOverlay?.setSuppressAutoShow(suppress)
    }

    /// Subscribe to controls visibility transitions. Fires only on actual
    /// shown ↔ hidden flips. Used by the preview fragment to mirror its own
    /// close button visibility against the inline tap-to-reveal affordance.
    fun setOnControlsVisibilityChanged(listener: ((Boolean) -> Unit)?) {
        controlsOverlay?.visibilityListener = listener
    }

    fun isControlsVisible(): Boolean = controlsOverlay?.isControlsVisible == true

    private fun loadSource(uri: Uri) {
        if (uri == currentSource) return
        currentSource = uri
        val core = playerCore ?: return
        val urlToken = surfaceHost?.stableUrlToken()
        if (urlToken != null && core.getSurfaceToken() !== urlToken) {
            core.setSurfaceToken(urlToken)
        }
        core.setSource(CorePlayerSource.Url(url = uri.toString()))
    }

    private fun setObjectFit(fit: LxMediaObjectFit) {
        objectFit = fit
        applyInnerObjectFitLayout()
        transitionOverlay.setObjectFit(fit)
    }

    private fun setDisplayRotationDegrees(degrees: Int) {
        val normalized = normalizeRotation(degrees)
        if (normalized != 0 && normalized != 90 && normalized != 180 && normalized != 270) {
            LxLog.w(TAG, "Ignoring invalid rotate value: input=$degrees normalized=$normalized")
            return
        }
        displayRotationDegrees = normalized
        applyInlineDisplayRotationTransform()
    }

    private fun applyInlineDisplayRotationTransform() {
        val degrees = displayRotationDegrees
        val containerW = view.width.toFloat()
        val containerH = view.height.toFloat()
        if (containerW <= 0f || containerH <= 0f) return

        val (sourceW, sourceH) = getDisplayVideoSize()
        val (scaleX, scaleY) = DisplayTransform.wrapperRotationScales(
            degrees = degrees,
            objectFit = objectFit,
            containerW = containerW,
            containerH = containerH,
            sourceW = sourceW,
            sourceH = sourceH,
        )
        if (scaleX.isNaN() || scaleY.isNaN()) {
            // Video size not in yet — defer the whole apply until LoadedMetadata
            // re-triggers us via updatePreferredOrientation.
            return
        }

        urlOutputContainer?.let { v ->
            v.pivotX = v.width / 2f
            v.pivotY = v.height / 2f
            v.rotation = degrees.toFloat()
            v.scaleX = scaleX
            v.scaleY = scaleY
        }
        urlOutputView?.let { v ->
            v.rotation = 0f
            v.scaleX = 1f
            v.scaleY = 1f
        }
        applyInnerObjectFitLayout()
        transitionOverlay.applyInlineTransform(degrees, scaleX, scaleY)
    }

    private fun parseUri(src: String): Uri? {
        return try {
            val resolved = resolveSandboxUri(src) ?: return null
            val uri = Uri.parse(resolved)
            if (uri.scheme.isNullOrEmpty() && resolved.startsWith("/")) {
                Uri.fromFile(File(resolved))
            } else {
                uri
            }
        } catch (e: Exception) {
            null
        }
    }

    private fun resolveSandboxUri(value: String): String? {
        val raw = value.trim()
        if (raw.isEmpty()) return null

        if (raw.startsWith("http://") || raw.startsWith("https://")) return raw

        val appId = (context as? LxAppActivity)?.getAppId()
            ?: LxApp.getCurrentActivity()?.getAppId()
            ?: return null

        return NativeApi.resolveLxUri(appId, raw)
    }

    private fun updatePreferredOrientation(width: Double, height: Double, rotationDegrees: Int) {
        if (width <= 0 || height <= 0) return
        val rotation = normalizeRotation(rotationDegrees)
        val changed = videoWidth != width || videoHeight != height || videoRotationDegrees != rotation
        videoWidth = width
        videoHeight = height
        videoRotationDegrees = rotation
        if (changed) {
            applyInlineDisplayRotationTransform()
        }
    }

    private fun handleCoreEvent(event: CorePlayerEvent) {
        when (event) {
            CorePlayerEvent.Play -> {
                isBufferingForUi = false
                controlsOverlay?.updatePlayPauseButton()
            }
            is CorePlayerEvent.Waiting -> {
                isBufferingForUi = !isPausedByUser
                controlsOverlay?.updatePlayPauseButton()
            }
            is CorePlayerEvent.Playing -> {
                isBufferingForUi = false
                controlsOverlay?.updatePlayPauseButton()
            }
            CorePlayerEvent.FirstFrameRendered -> {
                isBufferingForUi = false
            }
            is CorePlayerEvent.Pause -> {
                isBufferingForUi = false
                controlsOverlay?.updatePlayPauseButton()
            }
            is CorePlayerEvent.Seeking -> {
                if (!isPausedByUser) {
                    isBufferingForUi = true
                }
                controlsOverlay?.updatePlayPauseButton()
            }
            is CorePlayerEvent.Seeked -> {
                isBufferingForUi = false
                val durationMs = playerCore?.getLastKnownDurationMs()
                val durationSeconds = (durationMs ?: 0L).toDouble() / 1000.0
                controlsOverlay?.updateProgress(event.currentTimeMs.toDouble() / 1000.0, durationSeconds)
            }
            is CorePlayerEvent.TimeUpdate -> {
                val currentSeconds = event.currentTimeMs.toDouble() / 1000.0
                val durationSeconds = ((event.durationMs ?: 0L).toDouble() / 1000.0)
                controlsOverlay?.updateProgress(currentSeconds, durationSeconds)
            }
            is CorePlayerEvent.LoadedMetadata -> {
                val pixelRatio = event.pixelWidthHeightRatio.takeIf { it.isFinite() && it > 0f } ?: 1f
                // Apply pixel shape before the display rotation swaps the axes.
                val width = event.width.toDouble() * pixelRatio
                val height = event.height.toDouble()
                updatePreferredOrientation(width, height, event.rotation)
                applyInlineDisplayRotationTransform()
            }
            is CorePlayerEvent.Ended,
            is CorePlayerEvent.Error,
            is CorePlayerEvent.Stop -> {
                isBufferingForUi = false
                // With controls off, showCenterPlayButton would bypass the
                // overlay's enabled gate and leave a stuck play button.
                if (controlsEnabled) {
                    controlsOverlay?.showCenterPlayButton(true)
                    controlsOverlay?.updatePlayPauseButton()
                }
            }
            is CorePlayerEvent.RateChange -> Unit
            is CorePlayerEvent.VolumeChange -> {
                controlsOverlay?.updateVolumeState(event.muted, event.volume.toDouble())
            }
        }

        eventSink(JsEventMapper.toPayload(event))
        mapCoreEventToTypedEvent(event)?.let { typedEventSink?.invoke(it) }

        // Runs after the sinks so `ended`/`error` for the finished item is
        // observed first. Also hides the transition overlay on first frame.
        playlistController.onCoreEvent(event)
    }

    private fun mapCoreEventToTypedEvent(event: CorePlayerEvent): LxMediaEvent? {
        return when (event) {
            CorePlayerEvent.Play,
            is CorePlayerEvent.Playing -> LxMediaEvent.Play
            CorePlayerEvent.FirstFrameRendered -> null
            is CorePlayerEvent.Pause -> LxMediaEvent.Pause
            is CorePlayerEvent.Waiting -> LxMediaEvent.Waiting
            is CorePlayerEvent.Seeking -> null
            is CorePlayerEvent.Seeked -> LxMediaEvent.Seeked(event.currentTimeMs.toDouble() / 1000.0)
            is CorePlayerEvent.TimeUpdate -> LxMediaEvent.TimeUpdate(
                currentTime = event.currentTimeMs.toDouble() / 1000.0,
                duration = (event.durationMs ?: 0L).toDouble() / 1000.0
            )
            is CorePlayerEvent.LoadedMetadata -> LxMediaEvent.LoadedMetadata(
                width = event.width.toDouble(),
                height = event.height.toDouble(),
                duration = (event.durationMs ?: 0L).toDouble() / 1000.0
            )
            is CorePlayerEvent.Ended -> LxMediaEvent.Ended
            is CorePlayerEvent.Error -> LxMediaEvent.Error(
                code = event.code.value,
                message = event.message
            )
            is CorePlayerEvent.RateChange -> LxMediaEvent.RateChange(event.rate.toDouble())
            is CorePlayerEvent.VolumeChange -> LxMediaEvent.VolumeChange(event.volume.toDouble())
            is CorePlayerEvent.Stop -> LxMediaEvent.Stop
        }
    }

    internal fun isPlaying(): Boolean = activeUrlEngine?.isPlaying() == true

    internal fun shouldShowPauseIconForUi(): Boolean {
        return isPlaying() || (!isPausedByUser && isBufferingForUi)
    }

    internal fun getCurrentPosition(): Long =
        playerCore?.getLastKnownTimeMs() ?: 0L

    internal fun getDuration(): Long =
        playerCore?.getLastKnownDurationMs() ?: 0L

    internal fun isMuted(): Boolean = isMuted

    private fun getDisplayVideoSize(): Pair<Double, Double> {
        val rotation = normalizeRotation(videoRotationDegrees)
        val swap = rotation == 90 || rotation == 270
        return if (swap) Pair(videoHeight, videoWidth) else Pair(videoWidth, videoHeight)
    }

    private fun normalizeRotation(rotation: Int): Int {
        var normalized = rotation % 360
        if (normalized < 0) normalized += 360
        return normalized
    }
}
