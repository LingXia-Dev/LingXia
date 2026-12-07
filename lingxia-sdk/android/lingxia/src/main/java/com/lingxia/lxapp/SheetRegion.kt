package com.lingxia.lxapp

import android.animation.ValueAnimator
import android.graphics.Outline
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.ViewOutlineProvider
import android.view.animation.PathInterpolator
import android.widget.FrameLayout
import com.lingxia.app.NativeApi
import com.lingxia.lxapp.chrome.OverlayPalette
import org.json.JSONObject
import kotlin.math.roundToInt

/**
 * Hosts at most one mobile bottom-sheet lxapp (default 70% viewport height) inside
 * [LxAppActivity] by reusing [LxAppPane] for both GPU View and WebView pages.
 */
internal class SheetRegion(private val activity: LxAppActivity) {
    data class Options(
        val heightRatio: Float = DEFAULT_HEIGHT_RATIO,
        val expandable: Boolean = true,
        val dismissible: Boolean = true,
    ) {
        companion object {
            const val DEFAULT_HEIGHT_RATIO = 0.7f
            const val MIN_HEIGHT_RATIO = 0.4f
            const val MAX_HEIGHT_RATIO = 0.9f

            fun parse(wireJson: String): Options {
                if (wireJson.isBlank()) return Options()
                return try {
                    val obj = JSONObject(wireJson)
                    val ratio = obj.optDouble("heightRatio", DEFAULT_HEIGHT_RATIO.toDouble())
                        .toFloat()
                        .coerceIn(MIN_HEIGHT_RATIO, MAX_HEIGHT_RATIO)
                    Options(
                        heightRatio = ratio,
                        expandable = obj.optBoolean("expandable", true),
                        dismissible = obj.optBoolean("dismissible", true),
                    )
                } catch (_: Throwable) {
                    Options()
                }
            }
        }
    }

    private val overlay = FrameLayout(activity).apply {
        visibility = View.GONE
        elevation = dp(16f).toFloat()
    }
    private val backdrop = View(activity)
    private val sheetCard = FrameLayout(activity).apply {
        clipToOutline = true
        clipChildren = true
        clipToPadding = true
    }
    private val grabberBar = FrameLayout(activity)
    private val grabberPill = View(activity)
    private val paneHost = FrameLayout(activity)

    internal var activePane: LxAppPane? = null
        private set
    private var activeAppId: String? = null
    private var activeSessionId: Long = 0L
    private var options: Options = Options()
    private var expanded: Boolean = false

    private var dragStartRawY = 0f
    private var dragDeltaY = 0f

    /** The pane of a sheet sliding out: the runtime has let it go, the screen not yet. */
    private var exitingPane: LxAppPane? = null

    init {
        overlay.addView(
            backdrop,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
        backdrop.setOnClickListener {
            if (options.dismissible && activePane != null) {
                closeActive(notifyRuntime = true)
            }
        }

        val grabberHeight = dp(GRABBER_BAR_DP)
        grabberPill.background = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(2f).toFloat()
        }
        grabberBar.addView(
            grabberPill,
            FrameLayout.LayoutParams(dp(36f), dp(4f), Gravity.CENTER_HORIZONTAL or Gravity.TOP)
                .apply { topMargin = dp(6f) },
        )
        grabberBar.setOnTouchListener { _, event -> handleGrabberTouch(event) }

        // The page runs to the sheet's top edge; the grabber floats over its bar, narrow
        // enough to leave the bar's back button and capsule their touches.
        sheetCard.addView(
            paneHost,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
        sheetCard.addView(
            grabberBar,
            FrameLayout.LayoutParams(dp(GRABBER_TOUCH_WIDTH_DP), grabberHeight, Gravity.TOP or Gravity.CENTER_HORIZONTAL),
        )
        overlay.addView(
            sheetCard,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
                Gravity.BOTTOM,
            ),
        )
        // Rotation and window resizes change the height the ratio applies to.
        activity.contentRoot().addOnLayoutChangeListener { _, _, top, _, bottom, _, oldTop, _, oldBottom ->
            if (bottom - top != oldBottom - oldTop && isShowing()) layoutSheet()
        }
        activity.contentRoot().addView(
            overlay,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
    }

    fun isShowing(): Boolean = activePane != null && overlay.visibility == View.VISIBLE

    fun paneOf(appId: String): LxAppPane? = if (activeAppId == appId) activePane else null

    fun open(appId: String, sessionId: Long, wirePayload: String) {
        val nextOptions = Options.parse(wirePayload)
        if (activeAppId == appId && activePane != null) {
            // Opened again: it stays up and takes the new call's presentation.
            val from = sheetHeightPx()
            options = nextOptions
            if (!options.expandable) expanded = false
            activeSessionId = sessionId
            activePane?.openLxApp(appId, sessionId)
            resizeSheet(from)
            return
        }
        // A sheet sliding out, or one this replaces, leaves at once: a new one rises alone.
        val replacing = activePane != null || exitingPane != null
        if (activePane != null) {
            closeActive(notifyRuntime = true)
        }
        finishExit()

        options = nextOptions
        expanded = false
        activeAppId = appId
        activeSessionId = sessionId

        val root = FrameLayout(activity)
        val pane = LxAppPane(activity, root, isMain = false, hasCapsule = true)
        pane.appId = appId
        pane.currentSessionId = sessionId
        pane.setupWebViewContainer()
        pane.createNavBar()
        pane.observeGpuChromeInsets()
        paneHost.removeAllViews()
        paneHost.addView(
            root,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
        activePane = pane

        overlay.visibility = View.VISIBLE
        overlay.bringToFront()
        layoutSheet()
        pane.openLxApp(appId, sessionId)

        // Rise with the scrim; a replacement keeps the scrim that is already down.
        sheetCard.translationY = sheetHeightPx().toFloat()
        backdrop.alpha = if (replacing) 1f else 0f
        sheetCard.animate()
            .translationY(0f)
            .setInterpolator(ENTER)
            .setDuration(ENTER_MS)
            .setUpdateListener(if (replacing) null else ValueAnimator.AnimatorUpdateListener { trackBackdrop() })
            .start()
    }

    fun close(appId: String, sessionId: Long, notifyRuntime: Boolean = true): Boolean {
        if (activeAppId != appId) return false
        if (sessionId > 0L && activeSessionId != sessionId) return false
        closeActive(notifyRuntime)
        return true
    }

    fun handleBackPress(): Boolean {
        val appId = activeAppId ?: return false
        if (com.lingxia.view.GpuView.closeRequest(activity)) {
            return true
        }
        NativeApi.onLxappEvent(appId, NativeApi.UI_EVENT_BACK_PRESS, "")
        return true
    }

    fun onHostPaused(paused: Boolean) {
        val pane = activePane ?: return
        if (overlay.visibility != View.VISIBLE) return
        if (paused) pane.currentWebView?.pause() else pane.currentWebView?.resume()
    }

    private fun closeActive(notifyRuntime: Boolean) {
        val pane = activePane ?: return
        val appId = activeAppId
        val sessionId = activeSessionId
        activePane = null
        activeAppId = null
        activeSessionId = 0L
        expanded = false

        if (notifyRuntime && appId != null && sessionId > 0L) {
            NativeApi.onLxAppClosed(appId, sessionId)
        }
        // Slide out from wherever it is (a drag may have moved it), then let the pane go.
        exitingPane = pane
        backdrop.isClickable = false
        val remaining = (sheetCard.height - sheetCard.translationY).coerceAtLeast(0f)
        val duration = (EXIT_MS * remaining / sheetCard.height.coerceAtLeast(1)).toLong()
            .coerceIn(80L, EXIT_MS)
        sheetCard.animate()
            .translationY(sheetCard.height.toFloat())
            .setInterpolator(EXIT)
            .setDuration(duration)
            .setUpdateListener { trackBackdrop() }
            .withEndAction { if (exitingPane === pane) finishExit() }
            .start()
    }

    /** Ends a slide-out now. */
    private fun finishExit() {
        val pane = exitingPane ?: return
        exitingPane = null
        sheetCard.animate().cancel()
        pane.detach()
        paneHost.removeAllViews()
        overlay.visibility = View.GONE
        sheetCard.translationY = 0f
        backdrop.alpha = 1f
        backdrop.isClickable = true
    }

    /** The scrim fades with how much of the sheet is up. */
    private fun trackBackdrop() {
        val height = sheetCard.height.takeIf { it > 0 } ?: sheetHeightPx()
        backdrop.alpha = (1f - sheetCard.translationY / height).coerceIn(0f, 1f)
    }

    /**
     * Moves the sheet from [fromHeight] to its current height without a jump: it grows from
     * below its old top, or slides down to the new height before it shrinks.
     */
    private fun resizeSheet(fromHeight: Int) {
        val to = sheetHeightPx()
        sheetCard.animate().cancel()
        if (!sheetCard.isLaidOut || to == fromHeight) {
            sheetCard.translationY = 0f
            layoutSheet()
            return
        }
        if (to > fromHeight) {
            layoutSheet()
            sheetCard.translationY = (to - fromHeight).toFloat()
            sheetCard.animate().translationY(0f).setInterpolator(ENTER).setDuration(RESIZE_MS)
                .setUpdateListener(null).start()
        } else {
            sheetCard.animate().translationY((fromHeight - to).toFloat()).setInterpolator(ENTER)
                .setDuration(RESIZE_MS).setUpdateListener(null)
                .withEndAction {
                    sheetCard.translationY = 0f
                    layoutSheet()
                }
                .start()
        }
    }

    private fun expandToFullScreen() {
        if (expanded || !options.expandable) return
        val from = sheetHeightPx()
        expanded = true
        resizeSheet(from)
        activePane?.reportSurfaceWidthIfNeeded()
        activePane?.updateLayoutMargins()
    }

    private fun layoutSheet() {
        val heightPx = sheetHeightPx()
        val cornerPx = if (expanded) 0f else dp(CORNER_RADIUS_DP).toFloat()
        val lp = sheetCard.layoutParams as FrameLayout.LayoutParams
        if (lp.height != heightPx) {
            lp.height = heightPx
            sheetCard.layoutParams = lp
        }
        val palette = OverlayPalette.of(activity)
        sheetCard.setBackgroundColor(palette.surface)
        backdrop.setBackgroundColor(palette.scrim)
        (grabberPill.background as GradientDrawable).setColor(
            (palette.body and 0x00FFFFFF) or (0x66 shl 24),
        )
        sheetCard.outlineProvider = object : ViewOutlineProvider() {
            override fun getOutline(view: View, outline: Outline) {
                if (cornerPx <= 0f) {
                    outline.setRect(0, 0, view.width, view.height)
                } else {
                    outline.setRoundRect(
                        0,
                        0,
                        view.width,
                        view.height + cornerPx.roundToInt(),
                        cornerPx,
                    )
                }
            }
        }
        sheetCard.invalidateOutline()
        grabberBar.visibility = if (expanded) View.GONE else View.VISIBLE
    }

    private fun sheetHeightPx(): Int {
        val parentHeight = activity.contentRoot().height.takeIf { it > 0 }
            ?: activity.resources.displayMetrics.heightPixels
        if (expanded) return parentHeight
        return (parentHeight * options.heightRatio).roundToInt().coerceAtLeast(dp(240f))
    }

    private fun handleGrabberTouch(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                dragStartRawY = event.rawY
                dragDeltaY = 0f
                return true
            }
            MotionEvent.ACTION_MOVE -> {
                dragDeltaY = event.rawY - dragStartRawY
                if (dragDeltaY > 0f && options.dismissible) {
                    sheetCard.animate().cancel()
                    sheetCard.translationY = dragDeltaY
                    trackBackdrop()
                }
                return true
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                val threshold = dp(DRAG_THRESHOLD_DP).toFloat()
                if (dragDeltaY > threshold && options.dismissible) {
                    closeActive(notifyRuntime = true)
                } else if (dragDeltaY < -threshold && options.expandable && !expanded) {
                    sheetCard.translationY = 0f
                    expandToFullScreen()
                } else {
                    sheetCard.animate().translationY(0f).setInterpolator(ENTER)
                        .setDuration(SETTLE_MS).setUpdateListener { trackBackdrop() }.start()
                }
                return true
            }
        }
        return false
    }

    private fun dp(value: Float): Int =
        (value * activity.resources.displayMetrics.density).roundToInt()

    companion object {
        private const val CORNER_RADIUS_DP = 16f
        private const val GRABBER_BAR_DP = 24f
        private const val GRABBER_TOUCH_WIDTH_DP = 120f
        private const val DRAG_THRESHOLD_DP = 84f
        private const val ENTER_MS = 320L
        private const val EXIT_MS = 220L
        private const val RESIZE_MS = 260L
        private const val SETTLE_MS = 180L
        // Material's emphasized decelerate and accelerate curves.
        private val ENTER = PathInterpolator(0.05f, 0.7f, 0.1f, 1f)
        private val EXIT = PathInterpolator(0.3f, 0f, 0.8f, 0.15f)
    }
}
