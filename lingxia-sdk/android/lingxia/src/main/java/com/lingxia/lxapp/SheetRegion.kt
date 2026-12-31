package com.lingxia.lxapp

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.content.res.Configuration
import android.graphics.Outline
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.ViewOutlineProvider
import android.view.animation.LinearInterpolator
import android.view.animation.PathInterpolator
import android.widget.FrameLayout
import com.lingxia.app.Lingxia
import com.lingxia.app.NativeApi
import com.lingxia.lxapp.chrome.OverlayPalette
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * Hosts at most one mobile bottom-sheet lxapp (default 70% viewport height) inside
 * [LxAppActivity] by reusing [LxAppPane] for both GPU View and WebView pages.
 *
 * Geometry and motion match the iOS (`LxAppSheetMetrics`), Harmony and Runner sheets.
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

    private val overlay = CoverLayout(activity).apply {
        visibility = View.GONE
        elevation = dp(16f).toFloat()
    }
    private val backdrop = View(activity)
    private val sheetCard = SheetCard().apply {
        elevation = dp(12f).toFloat()
        foreground = SurfaceLine(this, dp(CORNER_RADIUS_DP).toFloat(), seated = true)
        clipToOutline = true
        clipChildren = true
        clipToPadding = true
    }
    private val grabberPill = View(activity)
    private val paneHost = FrameLayout(activity)

    internal var activePane: LxAppPane? = null
        private set
    private var activeAppId: String? = null
    private var activeSessionId: Long = 0L
    /** Reports the rising sheet presented, once: when its rise ends or something cuts it short. */
    private var presentedReport: (() -> Unit)? = null
    private var options: Options = Options()
    private var expanded: Boolean = false

    /** Sheet top (in [overlay]) and finger at the start of a drag; NaN when not dragging. */
    private var dragStartTop = Float.NaN
    private var dragStartRawY = 0f
    private var settleAnimator: ValueAnimator? = null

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
            if (options.dismissible && isSettled()) {
                closeActive(notifyRuntime = true)
            }
        }

        grabberPill.background = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(GRABBER_HEIGHT_DP / 2).toFloat()
        }
        // Drawing only for touch; for TalkBack a button that changes the detent.
        grabberPill.isClickable = false
        grabberPill.isFocusable = false

        // The page runs to the sheet's top edge; the grabber only marks its drag band.
        sheetCard.addView(
            paneHost,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
        sheetCard.addView(
            grabberPill,
            FrameLayout.LayoutParams(
                dp(GRABBER_WIDTH_DP),
                dp(GRABBER_HEIGHT_DP),
                Gravity.CENTER_HORIZONTAL or Gravity.TOP,
            ).apply { topMargin = dp(GRABBER_TOP_DP) },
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
            if (bottom - top != oldBottom - oldTop && isShowing() && dragStartTop.isNaN() &&
                settleAnimator == null && exitingPane == null
            ) {
                sheetCard.translationY = 0f
                layoutSheet()
            }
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
            // Opened again: it stays up and moves to the new call's presentation.
            cancelDrag()
            options = nextOptions
            if (!options.expandable) expanded = false
            activeSessionId = sessionId
            activePane?.openLxApp(appId, sessionId)
            layoutSheet(resize = false)
            settleTo(expanded, velocityY = 0f, notify = true)
            NativeApi.onLxAppSheetPresented(appId, sessionId)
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

        overlay.covers = true
        overlay.visibility = View.VISIBLE
        overlay.bringToFront()
        layoutSheet()
        updateGrabberAccessibility()
        pane.openLxApp(appId, sessionId)

        // Rise with the scrim; a replacement keeps the scrim that is already down.
        val compact = compactHeightPx().toFloat()
        sheetCard.translationY = compact
        backdrop.alpha = if (replacing) 1f else 0f
        // `opened` settles on this: the sheet laid out and done rising, not the open taken.
        presentedReport = { NativeApi.onLxAppSheetPresented(appId, sessionId) }
        sheetCard.animate()
            .translationY(0f)
            .setInterpolator(ENTER)
            .setDuration(ENTER_MS)
            .setUpdateListener(
                if (replacing) null else ValueAnimator.AnimatorUpdateListener { trackBackdrop() },
            )
            // Also runs when a drag or a close cancels the rise; later animations find it spent.
            .setListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(animation: Animator) {
                    presentedReport?.also { presentedReport = null }?.invoke()
                }
            })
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

    /** A field focused in a compact sheet leaves little room above the keyboard. */
    fun onKeyboardChanged(visible: Boolean) {
        val pane = activePane ?: return
        pane.updateLayoutMargins()
        if (visible && options.expandable && !expanded && isSettled() && dragStartTop.isNaN()) {
            settleTo(true, velocityY = 0f, notify = true)
        }
    }

    /** Up and not moving under a finger or sliding out. */
    private fun isSettled(): Boolean =
        activePane != null && exitingPane == null && overlay.visibility == View.VISIBLE

    private fun closeActive(notifyRuntime: Boolean, velocityY: Float = 0f) {
        val pane = activePane ?: return
        val appId = activeAppId
        val sessionId = activeSessionId
        activePane = null
        activeAppId = null
        activeSessionId = 0L
        expanded = false
        cancelDrag()
        settleAnimator?.cancel()
        settleAnimator = null
        pane.holdsSurfaceReports = false

        if (notifyRuntime && appId != null && sessionId > 0L) {
            NativeApi.onLxAppClosed(appId, sessionId)
        }
        // Slide out from wherever it is (a drag may have moved it), then let the pane go.
        exitingPane = pane
        overlay.covers = false
        backdrop.isClickable = false
        val height = sheetCard.height.coerceAtLeast(1)
        val remaining = (height - sheetCard.translationY).coerceAtLeast(0f)
        val flung = velocityY > 0f
        var durationMs = EXIT_MS * remaining / height
        if (flung) durationMs = minOf(durationMs, remaining / velocityY * 1000f)
        sheetCard.animate()
            .translationY(height.toFloat())
            .setInterpolator(if (flung) LINEAR else EXIT)
            .setDuration(durationMs.toLong().coerceIn(MIN_EXIT_MS, EXIT_MS))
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

    fun refreshChrome() {
        overlay.elevation = dp(16f).toFloat()
        sheetCard.elevation = dp(12f).toFloat()
        sheetCard.foreground = SurfaceLine(sheetCard, dp(CORNER_RADIUS_DP).toFloat(), seated = true)
        grabberPill.layoutParams = (grabberPill.layoutParams as FrameLayout.LayoutParams).apply {
            width = dp(GRABBER_WIDTH_DP)
            height = dp(GRABBER_HEIGHT_DP)
            topMargin = dp(GRABBER_TOP_DP)
        }
        (grabberPill.background as GradientDrawable).cornerRadius = dp(GRABBER_HEIGHT_DP / 2).toFloat()
        activePane?.refreshChrome()
        if (isShowing()) layoutSheet()
    }

    /** The sheet on screen takes the colors in effect now. */
    fun restyle() {
        if (!isShowing()) return
        layoutSheet(resize = false)
        activePane?.restyle()
    }

    /** Colors and corners; with [resize], also the resting height. */
    private fun layoutSheet(resize: Boolean = true) {
        if (resize) {
            val heightPx = sheetHeightPx()
            val lp = sheetCard.layoutParams as FrameLayout.LayoutParams
            if (lp.height != heightPx) {
                lp.height = heightPx
                sheetCard.layoutParams = lp
            }
        }
        val dark = activeAppId?.let(LxApp::appearanceDarkFor)
            ?: ((activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
                Configuration.UI_MODE_NIGHT_YES)
        // The page's own floor, so the card and the page on it are one surface.
        sheetCard.setBackgroundColor(
            activeAppId?.let { NativeApi.floorColor(it, activePane?.getCurrentPageWebTag().orEmpty()) }
                ?: if (dark) SURFACE_DARK else SURFACE_LIGHT)
        backdrop.setBackgroundColor(
            NativeApi.themeColor("", "scrim", dark) ?: if (dark) SCRIM_DARK else SCRIM_LIGHT)
        (grabberPill.background as GradientDrawable).setColor(
            NativeApi.themeColor("", "line-strong-on-overlay", dark)
                ?: if (dark) GRABBER_DARK else GRABBER_LIGHT)
        (sheetCard.foreground as SurfaceLine).setStroke(1, OverlayPalette.forScheme(dark).separator)
        val cornerPx = dp(CORNER_RADIUS_DP).toFloat()
        sheetCard.outlineProvider = object : ViewOutlineProvider() {
            override fun getOutline(view: View, outline: Outline) {
                outline.setRoundRect(0, 0, view.width, view.height + cornerPx.roundToInt(), cornerPx)
            }
        }
        sheetCard.invalidateOutline()
    }

    private fun updateGrabberAccessibility() {
        if (!options.expandable) {
            grabberPill.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            return
        }
        grabberPill.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_YES
        grabberPill.nameWhenAsked(press = {
            (options.expandable && isSettled()).also { may ->
                if (may) {
                    cancelDrag()
                    settleTo(!expanded, velocityY = 0f, notify = true)
                }
            }
        }) {
            Lingxia.localizedString(activity, if (expanded) R.string.lx_sheet_collapse else R.string.lx_sheet_expand)
        }
    }

    private fun parentHeightPx(): Int =
        overlay.height.takeIf { it > 0 }
            ?: activity.contentRoot().height.takeIf { it > 0 }
            ?: activity.resources.displayMetrics.heightPixels

    /** Expanded height: below the status bar with a gap, so the opener still shows above. */
    private fun maxHeightPx(): Int =
        parentHeightPx() - LxAppActivity.getStatusBarHeight(activity) - dp(EXPANDED_TOP_GAP_DP)

    private fun compactHeightPx(): Int {
        val max = maxHeightPx()
        return (max * options.heightRatio).roundToInt().coerceAtLeast(dp(MIN_COMPACT_DP)).coerceAtMost(max)
    }

    private fun sheetHeightPx(): Int = if (expanded) maxHeightPx() else compactHeightPx()

    /** The sheet's top edge in [overlay], following any drag offset. */
    private fun currentTop(): Float =
        parentHeightPx() - sheetCard.layoutParams.height + sheetCard.translationY

    /**
     * Places the sheet's top at [top]: above the compact detent it grows to the bottom
     * edge, below it it keeps the compact height and slides down.
     */
    private fun placeTop(top: Float) {
        val parent = parentHeightPx()
        val compact = compactHeightPx()
        val compactTop = (parent - compact).toFloat()
        val lp = sheetCard.layoutParams as FrameLayout.LayoutParams
        val height = if (top < compactTop) (parent - top).roundToInt() else compact
        if (lp.height != height) {
            lp.height = height
            sheetCard.layoutParams = lp
        }
        sheetCard.translationY = (top - compactTop).coerceAtLeast(0f)
        backdrop.alpha = (1f - sheetCard.translationY / compact).coerceIn(0f, 1f)
    }

    private fun beginDrag(rawY: Float): Boolean {
        if (!isSettled()) return false
        settleAnimator?.cancel()
        settleAnimator = null
        sheetCard.animate().cancel()
        dragStartTop = currentTop()
        dragStartRawY = rawY
        activePane?.holdsSurfaceReports = true
        return true
    }

    private fun dragTo(rawY: Float) {
        if (dragStartTop.isNaN()) return
        val parent = parentHeightPx()
        val compactTop = (parent - compactHeightPx()).toFloat()
        val highest = (parent - if (options.expandable) maxHeightPx() else compactHeightPx()).toFloat()
        var top = dragStartTop + rawY - dragStartRawY
        if (top < highest) top = highest - rubberBand(highest - top)
        if (!options.dismissible && top > compactTop) top = compactTop + rubberBand(top - compactTop)
        placeTop(top)
    }

    /** Settles on the detent nearest where the fling would carry the sheet. */
    private fun endDrag(velocityY: Float) {
        if (dragStartTop.isNaN()) return
        dragStartTop = Float.NaN
        val parent = parentHeightPx().toFloat()
        val projected = currentTop() + velocityY * FLING_PROJECTION_S
        val stops = buildList {
            add(parent - compactHeightPx() to Detent.COMPACT)
            if (options.expandable) add(parent - maxHeightPx() to Detent.EXPANDED)
            if (options.dismissible) add(parent to Detent.DISMISSED)
        }
        val target = stops.minByOrNull { abs(it.first - projected) }?.second ?: Detent.COMPACT
        if (target == Detent.DISMISSED) {
            closeActive(notifyRuntime = true, velocityY = velocityY)
            return
        }
        val expand = target == Detent.EXPANDED
        settleTo(expand, velocityY, notify = expand != expanded)
    }

    /** Ends a drag where it is, without a fling; the caller settles the sheet. */
    private fun cancelDrag() {
        sheetCard.cancelDrag()
        dragStartTop = Float.NaN
    }

    private fun settleTo(expand: Boolean, velocityY: Float, notify: Boolean) {
        expanded = expand
        // A rise still in flight hands over from where it is.
        sheetCard.animate().cancel()
        val from = currentTop()
        val to = (parentHeightPx() - sheetHeightPx()).toFloat()
        val distance = abs(to - from)
        val towardTarget = if (to > from) velocityY else -velocityY
        // A release moving toward the detent arrives at about its own speed.
        val durationMs = if (towardTarget > 0f && distance > 0f) {
            (2f * distance / towardTarget * 1000f).toLong().coerceIn(MIN_SETTLE_MS, SETTLE_MS)
        } else {
            SETTLE_MS
        }
        settleAnimator?.cancel()
        val pane = activePane
        pane?.holdsSurfaceReports = true
        settleAnimator = ValueAnimator.ofFloat(from, to).apply {
            duration = durationMs
            interpolator = ENTER
            addUpdateListener { placeTop(it.animatedValue as Float) }
            addListener(object : AnimatorListenerAdapter() {
                private var cancelled = false
                override fun onAnimationCancel(animation: Animator) {
                    cancelled = true
                }

                override fun onAnimationEnd(animation: Animator) {
                    if (cancelled || settleAnimator !== animation) return
                    settleAnimator = null
                    if (activePane !== pane) return
                    pane?.holdsSurfaceReports = false
                    if (notify) pane?.updateLayoutMargins()
                }
            })
            start()
        }
        updateGrabberAccessibility()
    }

    private fun rubberBand(distance: Float): Float = distance / (1f + distance / dp(RUBBER_BAND_DP))

    private enum class Detent { COMPACT, EXPANDED, DISMISSED }

    /**
     * Drags from its top band once a vertical move passes touch slop, leaving taps there
     * to the bar's buttons; takes every touch its children leave, so none reaches the scrim.
     */
    private inner class SheetCard : FrameLayout(activity) {
        private val touchSlop get() = ViewConfiguration.get(activity).scaledTouchSlop
        private var velocity: VelocityTracker? = null
        private var downX = 0f
        private var downY = 0f
        private var inBand = false
        private var dragging = false

        /** The drag in progress, if any, stops following this touch sequence. */
        fun cancelDrag() {
            dragging = false
            inBand = false
        }

        override fun dispatchTouchEvent(ev: MotionEvent): Boolean {
            val action = ev.actionMasked
            if (action == MotionEvent.ACTION_DOWN) {
                velocity?.recycle()
                velocity = VelocityTracker.obtain()
                downX = ev.rawX
                downY = ev.rawY
                inBand = ev.y <= dp(DRAG_BAND_DP) && isSettled()
                dragging = false
            }
            // Raw coordinates: the sheet itself moves under the finger.
            val dx = ev.rawX - ev.x
            val dy = ev.rawY - ev.y
            ev.offsetLocation(dx, dy)
            velocity?.addMovement(ev)
            ev.offsetLocation(-dx, -dy)
            val handled = super.dispatchTouchEvent(ev)
            if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
                velocity?.recycle()
                velocity = null
            }
            return handled
        }

        override fun onInterceptTouchEvent(ev: MotionEvent): Boolean =
            ev.actionMasked == MotionEvent.ACTION_MOVE && startDragIfVertical(ev)

        override fun onTouchEvent(ev: MotionEvent): Boolean {
            when (ev.actionMasked) {
                MotionEvent.ACTION_MOVE -> if (dragging || startDragIfVertical(ev)) dragTo(ev.rawY)
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    if (dragging) {
                        // A sequence the system took away carries no intent.
                        val fling = if (ev.actionMasked == MotionEvent.ACTION_UP) {
                            velocity?.let {
                                it.computeCurrentVelocity(1000)
                                it.yVelocity
                            } ?: 0f
                        } else {
                            0f
                        }
                        endDrag(fling)
                    }
                    dragging = false
                }
            }
            return true
        }

        private fun startDragIfVertical(ev: MotionEvent): Boolean {
            if (dragging) return true
            if (!inBand) return false
            val dy = ev.rawY - downY
            if (abs(dy) <= touchSlop || abs(dy) <= abs(ev.rawX - downX)) return false
            if (!beginDrag(downY)) {
                inBand = false
                return false
            }
            dragging = true
            parent?.requestDisallowInterceptTouchEvent(true)
            return true
        }
    }

    private fun dp(value: Float): Int =
        (value * activity.resources.displayMetrics.density).roundToInt()

    companion object {
        private const val CORNER_RADIUS_DP = 16f
        private const val GRABBER_WIDTH_DP = 36f
        private const val GRABBER_HEIGHT_DP = 5f
        private const val GRABBER_TOP_DP = 5f
        /** Top band that drags the sheet; the grabber and the nav bar. */
        private const val DRAG_BAND_DP = 48f
        private const val EXPANDED_TOP_GAP_DP = 10f
        private const val MIN_COMPACT_DP = 240f
        private const val RUBBER_BAND_DP = 120f
        private const val FLING_PROJECTION_S = 0.2f
        private const val ENTER_MS = 300L
        private const val EXIT_MS = 220L
        private const val MIN_EXIT_MS = 80L
        private const val SETTLE_MS = 260L
        private const val MIN_SETTLE_MS = 120L
        private const val SCRIM_LIGHT = 0x66000000
        private const val SCRIM_DARK = 0x99000000.toInt()
        private const val SURFACE_LIGHT = 0xFFFFFFFF.toInt()
        private const val SURFACE_DARK = 0xFF1C1C1E.toInt()
        private const val GRABBER_LIGHT = 0x4D3C3C43
        private const val GRABBER_DARK = 0x4DEBEBF5
        // Material's emphasized decelerate and accelerate curves.
        private val ENTER = PathInterpolator(0.05f, 0.7f, 0.1f, 1f)
        private val EXIT = PathInterpolator(0.3f, 0f, 0.8f, 0.15f)
        private val LINEAR = LinearInterpolator()
    }
}
