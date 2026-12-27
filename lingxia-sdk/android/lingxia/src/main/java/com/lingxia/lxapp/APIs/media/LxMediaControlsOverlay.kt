package com.lingxia.lxapp.APIs.media

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.LayerDrawable
import android.graphics.drawable.ShapeDrawable
import android.graphics.drawable.shapes.OvalShape
import android.os.Handler
import android.os.Looper
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.SeekBar
import android.widget.TextView
import com.lingxia.app.Lingxia
import com.lingxia.lxapp.R
import kotlin.math.abs

private const val TAG = "LxMediaControls"

/**
 * Custom video controls overlay for LxMediaPlayer.
 */
internal class LxMediaControlsOverlay(
    private val context: Context,
    private val player: LxMediaPlayer
) {
    val view: FrameLayout = FrameLayout(context).apply {
        layoutParams = FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT
        )
    }

    init {
        view.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(v: View) = Unit
            override fun onViewDetachedFromWindow(v: View) {
                cancelAutoHide()
                cancelResumeAfterSeek()
            }
        })
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private var hideControlsRunnable: Runnable? = null
    private var controlsVisible = false
    private var isEnabled = true
    private var suppressAutoShow = false  // Suppress automatic control showing (for preview mode)
    private var isSeeking = false
    private var lockedSeekSeconds: Double? = null
    private var pendingResumeAfterSeekRunnable: Runnable? = null

    companion object {
        val ACCENT_BLUE = Color.rgb(0, 122, 255)
        val TRACK_BG = Color.argb(77, 255, 255, 255)
    }

    private lateinit var topGradient: View
    private lateinit var bottomGradient: View
    private lateinit var bottomBar: FrameLayout
    private lateinit var progressRow: LinearLayout
    private lateinit var progressSeekBar: SeekBar
    private lateinit var timeLabel: TextView
    private lateinit var playPauseButton: ImageButton
    private lateinit var volumeButton: ImageButton
    private lateinit var volumeSeekBar: SeekBar
    private var currentDurationSeconds: Double = 0.0
    private var timeLabelWide = false

    init {
        setupUI()
        setControlsVisible(false)
    }

    private fun setupUI() {
        // Use a GestureDetector to distinguish single tap from other gestures
        // This prevents accidental triggers during scrolling or quick touches
        val gestureDetector = android.view.GestureDetector(context, object : android.view.GestureDetector.SimpleOnGestureListener() {
            override fun onSingleTapConfirmed(e: android.view.MotionEvent): Boolean {
                toggleControls()
                return true
            }
        })

        val tapLayer = View(context).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
            isClickable = true
            isFocusable = true
            setOnTouchListener { _, event ->
                gestureDetector.onTouchEvent(event)
                true
            }
        }
        view.addView(tapLayer)

        topGradient = View(context).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(100)
            ).apply { gravity = Gravity.TOP }
            background = GradientDrawable(
                GradientDrawable.Orientation.TOP_BOTTOM,
                intArrayOf(Color.parseColor("#B3000000"), Color.TRANSPARENT)
            )
            alpha = 0f
        }
        view.addView(topGradient)

        bottomGradient = View(context).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(140)
            ).apply { gravity = Gravity.BOTTOM }
            background = GradientDrawable(
                GradientDrawable.Orientation.BOTTOM_TOP,
                intArrayOf(Color.parseColor("#B3000000"), Color.TRANSPARENT)
            )
            alpha = 0f
        }
        view.addView(bottomGradient)

        bottomBar = createBottomBar()
        view.addView(bottomBar)
    }

    private fun createBottomBar(): FrameLayout {
        val bar = FrameLayout(context).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                dp(100),
                Gravity.BOTTOM
            )
            alpha = 0f
        }

        val padding = dp(12)  // Reduced from 16
        val buttonWidth = dp(40)  // Reduced from 44
        val progressTop = dp(6)
        val progressRowHeight = dp(44)

        progressRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                progressRowHeight,
                Gravity.TOP
            ).apply {
                leftMargin = padding
                rightMargin = padding
                topMargin = progressTop
            }
        }

        progressSeekBar = SeekBar(context).apply {
            layoutParams = LinearLayout.LayoutParams(0, dp(32), 1f).apply {
                rightMargin = -dp(8)  // Negative margin to extend into time label space
            }
            max = 1000
            progress = 0
            elevation = dp(4).toFloat()
            // Add right padding to prevent thumb clipping at max position (half of thumb size)
            setPadding(paddingLeft, paddingTop, dp(7), paddingBottom)
            thumb = createThumbDrawable()
            progressDrawable = createProgressDrawable()
        }
        progressSeekBar.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            private var pausedPlaybackForScrub = false
            private var seekProgress = 0

            override fun onProgressChanged(seekBar: SeekBar?, progress: Int, fromUser: Boolean) {
                if (fromUser) {
                    seekProgress = progress
                    val durationSeconds = effectiveDurationSeconds() ?: return
                    val positionSeconds = progress.toDouble() / 1000.0 * durationSeconds
                    val remaining = durationSeconds - positionSeconds
                    timeLabel.text = "-" + formatTime((remaining * 1000).toLong().coerceAtLeast(0))
                    // Update UI currentTime during drag to keep progress bar in sync
                    if (isSeeking) {
                        updateProgressUI(positionSeconds, durationSeconds)
                    }
                }
            }

            override fun onStartTrackingTouch(seekBar: SeekBar?) {
                cancelResumeAfterSeek()
                isSeeking = true
                lockedSeekSeconds = null
                // Pause during drag to prevent slider jumping
                pausedPlaybackForScrub = player.isPlaying()
                seekProgress = seekBar?.progress ?: 0
                if (pausedPlaybackForScrub) player.pause()
                cancelAutoHide()
            }

            override fun onStopTrackingTouch(seekBar: SeekBar?) {
                val durationSeconds = effectiveDurationSeconds() ?: currentDurationSeconds.takeIf { it > 0 }
                if (durationSeconds != null && durationSeconds > 0) {
                    val positionSeconds = (seekProgress.toDouble() / 1000.0 * durationSeconds)
                    lockedSeekSeconds = positionSeconds
                    isSeeking = true
                    updateProgressUI(positionSeconds, durationSeconds)
                    player.seek(positionSeconds)
                    // Defer play until the seek has been issued.
                    if (pausedPlaybackForScrub) {
                        scheduleResumeAfterSeek()
                    }
                } else {
                    isSeeking = false
                }
                scheduleAutoHide()
            }
        })

        timeLabel = TextView(context).apply {
            layoutParams = LinearLayout.LayoutParams(dp(48), dp(32))  // Reduced width
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            typeface = Typeface.MONOSPACE
            gravity = Gravity.END or Gravity.CENTER_VERTICAL
            setSingleLine(true)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            text = "-0:00"
            setShadowLayer(dp(2).toFloat(), 0f, dp(1).toFloat(), Color.argb(128, 0, 0, 0))
            // Add padding to prevent text from being too close to edge
            setPadding(0, 0, dp(2), 0)
        }

        progressRow.addView(progressSeekBar)
        progressRow.addView(timeLabel)
        bar.addView(progressRow)

        val controlY = dp(50)
        val spacing = dp(12)
        val volumeSliderWidth = dp(80)

        val leftControls = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                buttonWidth
            ).apply {
                gravity = Gravity.START or Gravity.TOP
                leftMargin = padding
                topMargin = controlY
            }
        }

        playPauseButton = ImageButton(context).apply {
            layoutParams = LinearLayout.LayoutParams(buttonWidth, buttonWidth)
            setBackgroundColor(Color.TRANSPARENT)
            setImageResource(R.drawable.icon_play)
            setColorFilter(Color.WHITE)
            scaleType = ImageView.ScaleType.CENTER_INSIDE
            setPadding(dp(8), dp(8), dp(8), dp(8))
            setOnClickListener { onPlayPauseClick() }
        }
        leftControls.addView(playPauseButton)

        volumeButton = ImageButton(context).apply {
            layoutParams = LinearLayout.LayoutParams(buttonWidth, buttonWidth).apply {
                marginStart = spacing
            }
            setBackgroundColor(Color.TRANSPARENT)
            setImageResource(R.drawable.icon_volume_on)
            setColorFilter(Color.WHITE)
            scaleType = ImageView.ScaleType.CENTER_INSIDE
            setPadding(dp(8), dp(8), dp(8), dp(8))
            setOnClickListener { onVolumeClick() }
        }
        leftControls.addView(volumeButton)

        volumeSeekBar = SeekBar(context).apply {
            layoutParams = LinearLayout.LayoutParams(volumeSliderWidth, dp(28)).apply {
                marginStart = dp(4)
                gravity = Gravity.CENTER_VERTICAL
            }
            max = 100
            progress = 100
            // Add horizontal padding to prevent thumb clipping at min/max
            val thumbPadding = dp(6)
            setPadding(thumbPadding, 0, thumbPadding, 0)
            thumb = createVolumeThumbDrawable()
            progressDrawable = createVolumeProgressDrawable()
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(seekBar: SeekBar?, progress: Int, fromUser: Boolean) {
                    if (fromUser) onVolumeSliderChanged(progress)
                }
                override fun onStartTrackingTouch(seekBar: SeekBar?) { cancelAutoHide() }
                override fun onStopTrackingTouch(seekBar: SeekBar?) { scheduleAutoHide() }
            })
        }
        leftControls.addView(volumeSeekBar)

        bar.addView(leftControls)
        return bar
    }

    fun setVisible(visible: Boolean) {
        isEnabled = visible
        if (!visible) setControlsVisible(false)
    }

    fun updatePlayPauseButton() {
        val shouldShowPause = player.shouldShowPauseIconForUi()
        playPauseButton.setImageResource(if (shouldShowPause) R.drawable.icon_pause else R.drawable.icon_play)
    }

    fun showCenterPlayButton(show: Boolean) {
        if (show && !suppressAutoShow) {
            setControlsVisible(true)
        }
    }

    fun updateProgress(currentTime: Double, duration: Double) {
        currentDurationSeconds = if (duration > 0) duration else 0.0
        updateTimeLabelWidth(duration)
        lockedSeekSeconds?.let { target ->
            if (abs(currentTime - target) > 0.5) return
            lockedSeekSeconds = null
            isSeeking = false
        }
        if (isSeeking) return
        if (duration > 0) {
            val progress = (currentTime / duration * 1000).toInt()
            progressSeekBar.progress = progress
        }
        val remaining = duration - currentTime
        timeLabel.text = "-" + formatTime((remaining * 1000).toLong().coerceAtLeast(0))
    }

    private fun toggleControls() {
        if (!isEnabled) return
        setControlsVisible(!controlsVisible)
    }

    private fun setControlsVisible(visible: Boolean) {
        val changed = controlsVisible != visible
        controlsVisible = visible
        val targetAlpha = if (visible) 1f else 0f
        val duration = 300L

        topGradient.animate().alpha(targetAlpha).setDuration(duration).start()
        bottomGradient.animate().alpha(targetAlpha).setDuration(duration).start()
        bottomBar.animate().alpha(targetAlpha).setDuration(duration).start()

        // Disable interaction when controls are hidden to prevent accidental clicks
        // on invisible buttons (e.g. the progress bar)
        setControlsInteractionEnabled(visible)

        if (visible) {
            scheduleAutoHide()
        } else {
            cancelAutoHide()
        }

        if (changed) {
            visibilityListener?.invoke(visible)
        }
    }

    /// Notified whenever the controls overlay transitions between shown and
    /// hidden. Used by the preview overlay to gate its own top-right close
    /// button so it tracks the same tap-to-reveal affordance as the inline
    /// player controls — never sticking around as a persistent overlay.
    var visibilityListener: ((Boolean) -> Unit)? = null

    /// Whether the overlay is currently in its visible (shown) state. Exposed
    /// so external code (preview close button) can pull the value when first
    /// binding before any toggle has fired.
    val isControlsVisible: Boolean
        get() = controlsVisible

    fun setSuppressAutoShow(suppress: Boolean) {
        suppressAutoShow = suppress
    }

    internal fun cancelPendingDeferredActions() {
        cancelAutoHide()
        cancelResumeAfterSeek()
    }

    private fun setControlsInteractionEnabled(enabled: Boolean) {
        progressSeekBar.isEnabled = enabled
        playPauseButton.isEnabled = enabled
        playPauseButton.isClickable = enabled
        volumeButton.isEnabled = enabled
        volumeButton.isClickable = enabled
        volumeSeekBar.isEnabled = enabled
    }

    private fun scheduleAutoHide() {
        cancelAutoHide()
        hideControlsRunnable = Runnable { setControlsVisible(false) }
        mainHandler.postDelayed(hideControlsRunnable!!, 3000L)
    }

    private fun cancelAutoHide() {
        hideControlsRunnable?.let { mainHandler.removeCallbacks(it) }
        hideControlsRunnable = null
    }

    private fun onPlayPauseClick() {
        cancelResumeAfterSeek()
        if (player.isPlaying()) player.pause() else player.play()
        scheduleAutoHide()
    }

    private fun onVolumeClick() {
        val muted = player.isMuted()
        player.setMuted(!muted)
        updateVolumeButton(!muted)
        scheduleAutoHide()
    }

    private fun onVolumeSliderChanged(value: Int) {
        val volume = value / 100.0
        player.setMuted(false)
        player.setVolume(volume)
        updateVolumeButton(false)
    }

    private fun scheduleResumeAfterSeek() {
        cancelResumeAfterSeek()
        val task = Runnable {
            pendingResumeAfterSeekRunnable = null
            player.play()
        }
        pendingResumeAfterSeekRunnable = task
        mainHandler.postDelayed(task, 100)
    }

    private fun cancelResumeAfterSeek() {
        pendingResumeAfterSeekRunnable?.let { mainHandler.removeCallbacks(it) }
        pendingResumeAfterSeekRunnable = null
    }

    internal fun updateVolumeButton(isMuted: Boolean) {
        volumeButton.setImageResource(if (isMuted) R.drawable.icon_volume_off else R.drawable.icon_volume_on)
    }

    internal fun updateVolumeState(isMuted: Boolean, volume: Double) {
        updateVolumeButton(isMuted)
        volumeSeekBar.progress = (volume * 100).toInt().coerceIn(0, 100)
    }

    private fun updateProgressUI(currentSeconds: Double, durationSeconds: Double) {
        currentDurationSeconds = durationSeconds
        updateTimeLabelWidth(durationSeconds)
        if (durationSeconds > 0) {
            val progress = (currentSeconds / durationSeconds * 1000).toInt()
            progressSeekBar.progress = progress
        }
        val remaining = durationSeconds - currentSeconds
        timeLabel.text = "-" + formatTime((remaining * 1000).toLong().coerceAtLeast(0))
    }

    private fun updateTimeLabelWidth(durationSeconds: Double) {
        if (!::timeLabel.isInitialized) return
        val wide = durationSeconds >= 3600.0
        if (wide == timeLabelWide) return
        timeLabelWide = wide
        val lp = (timeLabel.layoutParams as? LinearLayout.LayoutParams) ?: return
        lp.width = dp(if (wide) 72 else 48)
        timeLabel.layoutParams = lp
        timeLabel.requestLayout()
    }

    private fun effectiveDurationSeconds(): Double? {
        val durationMs = player.getDuration()
        return when {
            currentDurationSeconds > 0 -> currentDurationSeconds
            durationMs > 0 -> durationMs.toDouble() / 1000.0
            else -> null
        }
    }

    private fun formatTime(ms: Long): String {
        val totalSeconds = (ms / 1000).coerceAtLeast(0)
        val minutes = totalSeconds / 60
        val seconds = totalSeconds % 60
        if (minutes >= 60) {
            val hours = minutes / 60
            val remMinutes = minutes % 60
            return "%d:%02d:%02d".format(Lingxia.displayLocale(), hours, remMinutes, seconds)
        }
        return "%d:%02d".format(Lingxia.displayLocale(), minutes, seconds)
    }

    private fun dp(value: Int): Int = TypedValue.applyDimension(
        TypedValue.COMPLEX_UNIT_DIP,
        value.toFloat(),
        context.resources.displayMetrics
    ).toInt()

    private fun createThumbDrawable(): Drawable {
        val size = dp(12)
        return object : ShapeDrawable(OvalShape()) {
            init {
                intrinsicWidth = size
                intrinsicHeight = size
                paint.color = Color.WHITE
                paint.isAntiAlias = true
                paint.setShadowLayer(dp(2).toFloat(), 0f, dp(1).toFloat(), Color.argb(77, 0, 0, 0))
            }

            override fun draw(canvas: Canvas) {
                canvas.save()
                super.draw(canvas)
                canvas.restore()
            }
        }
    }

    private fun createProgressDrawable(): Drawable {
        val trackHeight = dp(3)
        val cornerRadius = dp(2).toFloat()

        val background = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            this.cornerRadius = cornerRadius
            setColor(TRACK_BG)
            setSize(-1, trackHeight)
        }
        val progress = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            this.cornerRadius = cornerRadius
            setColor(ACCENT_BLUE)
            setSize(-1, trackHeight)
        }

        val clipProgress = android.graphics.drawable.ClipDrawable(
            progress,
            Gravity.START,
            android.graphics.drawable.ClipDrawable.HORIZONTAL
        )

        return LayerDrawable(arrayOf(background, clipProgress)).apply {
            setId(0, android.R.id.background)
            setId(1, android.R.id.progress)
            // Center the thin track in the SeekBar touch area
            val inset = dp(12)
            setLayerInset(0, 0, inset, 0, inset)
            setLayerInset(1, 0, inset, 0, inset)
        }
    }

    private fun createVolumeThumbDrawable(): Drawable {
        val thumbSize = dp(12)
        return object : GradientDrawable() {
            init {
                shape = OVAL
                setColor(Color.WHITE)
                setSize(thumbSize, thumbSize)
                // Add subtle shadow effect
                setStroke(dp(1), Color.argb(30, 0, 0, 0))
            }
        }
    }

    private fun createVolumeProgressDrawable(): Drawable {
        val trackHeight = dp(3)  // Slim track
        val cornerRadius = dp(2).toFloat()

        val background = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            this.cornerRadius = cornerRadius
            setColor(Color.argb(80, 255, 255, 255))  // Semi-transparent white
            setSize(-1, trackHeight)
        }
        val progress = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            this.cornerRadius = cornerRadius
            setColor(Color.WHITE)
            setSize(-1, trackHeight)
        }

        val clipProgress = android.graphics.drawable.ClipDrawable(
            progress,
            Gravity.START,
            android.graphics.drawable.ClipDrawable.HORIZONTAL
        )

        return LayerDrawable(arrayOf(background, clipProgress)).apply {
            setId(0, android.R.id.background)
            setId(1, android.R.id.progress)
            // Center the thin track vertically
            val inset = dp(10)
            setLayerInset(0, 0, inset, 0, inset)
            setLayerInset(1, 0, inset, 0, inset)
        }
    }

}
