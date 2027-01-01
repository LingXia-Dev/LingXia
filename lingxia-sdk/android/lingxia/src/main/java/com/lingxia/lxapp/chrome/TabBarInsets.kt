package com.lingxia.lxapp.chrome

import android.os.Build
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsCompat.Type
import com.lingxia.view.GpuFoldAdapter
import kotlin.math.roundToInt

// Gesture navigation may reserve a tap zone even when the navigation bar has zero height.
internal object TabBarInsets {
    const val GESTURE_ZONE_OVERLAP_DP = 6
    /** Cap for the systemGestures fallback so a swipe-edge inset cannot grow the strip by half a screen. */
    const val MAX_GESTURE_EXTRA_DP = 48

    /** [contentBottomPx] of a window's insets. */
    fun contentBottomPx(insets: WindowInsetsCompat): Int = contentBottomPx(
        navVisible = insets.isVisible(Type.navigationBars()),
        navBottom = insets.getInsets(Type.navigationBars()).bottom,
        systemBarsBottom = insets.getInsets(Type.systemBars()).bottom,
        mandatoryGesturesBottom = if (knowsGestures) insets.getInsets(Type.mandatorySystemGestures()).bottom else 0,
        systemGesturesBottom = if (knowsGestures) insets.getInsets(Type.systemGestures()).bottom else 0,
    )

    /** What is tapped at the bottom edge: the three buttons, not the gesture handle. */
    fun tappableBottomPx(insets: WindowInsetsCompat): Int =
        insets.getInsets(if (knowsGestures) Type.tappableElement() else Type.navigationBars()).bottom

    /** Before Android 10 the gesture and tappable insets are the whole bottom inset, keyboard included. */
    private val knowsGestures get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q

    /**
     * How far above the physical bottom chrome and sheets should sit.
     *
     * Prefer the visible navigation bar when it actually occupies space;
     * otherwise the mandatory gesture zone. `systemGestures` is a last resort
     * — some OEMs leave `mandatorySystemGestures` at 0.
     */
    fun contentBottomPx(
        navVisible: Boolean,
        navBottom: Int,
        systemBarsBottom: Int,
        mandatoryGesturesBottom: Int,
        systemGesturesBottom: Int = 0,
    ): Int {
        val visibleNav = maxOf(navBottom, systemBarsBottom)
        if (navVisible && visibleNav > 0) {
            return visibleNav
        }
        if (mandatoryGesturesBottom > 0) {
            return mandatoryGesturesBottom
        }
        return systemGesturesBottom.coerceAtLeast(0)
    }

    /**
     * Extra pixels a horizontal TabBar grows (opaque) or lifts (transparent).
     *
     * Only opaque bars have the visible navigation strip reserved by root
     * padding. Transparent bars must lift by its full height, without the
     * gesture overlap or cap.
     */
    fun extraBottomPx(
        contentInsetPx: Int,
        navHasBottomInset: Boolean,
        density: Float,
        transparent: Boolean,
    ): Int {
        if (contentInsetPx <= 0) {
            return 0
        }
        if (navHasBottomInset) {
            return if (transparent) contentInsetPx else 0
        }
        val overlap = (GESTURE_ZONE_OVERLAP_DP * density).roundToInt()
        val extra = (contentInsetPx - overlap).coerceAtLeast(0)
        val cap = (MAX_GESTURE_EXTRA_DP * density).roundToInt()
        return extra.coerceAtMost(cap)
    }

    /**
     * A floating bar's gap to the screen's bottom edge. Under gesture navigation it overlaps the
     * system area but keeps [HANDLE_CLEARANCE_DP] above the handle, drawn centred in that area;
     * three buttons are tapped, not swiped, so it stands clear above them.
     */
    fun capsuleBottomGapPx(contentInsetPx: Int, tappableBottomPx: Int, marginPx: Int, density: Float): Int {
        val clearance = (HANDLE_CLEARANCE_DP * density).roundToInt()
        if (tappableBottomPx > 0) return tappableBottomPx + clearance
        if (contentInsetPx <= 0) return marginPx
        val handleTop = contentInsetPx / 2 + (HANDLE_HALF_HEIGHT_DP * density).roundToInt()
        return maxOf(marginPx, handleTop + clearance)
    }

    /** Top and bottom padding that centres a standing capsule on the window, clear of both ends. */
    fun standingEndsPx(window: Int, capsule: Int, top: Int, bottom: Int): Pair<Int, Int> {
        if (window - top - bottom < capsule) return top to bottom
        val at = ((window - capsule) / 2).coerceIn(top, window - bottom - capsule)
        return at to window - capsule - at
    }

    const val STANDING_WIDTH_DP = 72
    const val STANDING_GAP_DP = 8
    const val STANDING_STRIP_DP = STANDING_WIDTH_DP + 2 * STANDING_GAP_DP
    private const val MIN_PITCH_DP = 52
    private const val PITCH_DP = 64

    data class Fit(
        val shape: TabBarShape,
        val position: TabBarState.Position,
        val cellDp: Int,
        val overflowStart: Int,
        val regularWindow: Boolean,
    )

    /** Only the window chooses the axis. The available span limits how many cells it can hold. */
    fun fit(
        windowWidthDp: Float,
        windowHeightDp: Float,
        smallestWidthDp: Int,
        previousRegular: Boolean,
        items: Int,
        fontScale: Float,
        rtl: Boolean,
        mainWidthDp: Int = windowWidthDp.toInt(),
        freeHeightDp: Int = windowHeightDp.toInt(),
        immersive: Boolean = false,
        overflowStart: Int = -1,
    ): Fit {
        val regular = GpuFoldAdapter.resolveSizeClass(
            if (previousRegular) "regular" else "compact", windowWidthDp,
        ) == "regular"
        val adaptive = regular && smallestWidthDp >= GpuFoldAdapter.COMPACT_MAX_DP
        if (!adaptive && !immersive) {
            return Fit(TabBarShape.STRIP, TabBarState.Position.BOTTOM, MAX_CAPSULE_CELL_DP, overflowStart, regular)
        }
        val standing = adaptive && windowWidthDp > windowHeightDp
        val edge = when {
            !standing -> TabBarState.Position.BOTTOM
            rtl -> TabBarState.Position.RIGHT
            else -> TabBarState.Position.LEFT
        }
        val span = if (standing) freeHeightDp - 2 * STANDING_GAP_DP else mainWidthDp - 2 * TabBar.CAPSULE_SIDE_MARGIN_DP
        val room = span - 2 * TabBar.CAPSULE_PADDING_DP
        val minCell = if (standing) MIN_PITCH_DP else MIN_CAPSULE_CELL_DP
        val maxCell = if (standing) PITCH_DP else MAX_CAPSULE_CELL_DP
        val target = if (standing) minCell.toFloat() else
            (minCell * fontScale.coerceAtLeast(1f)).coerceAtMost(maxCell.toFloat())
        val slots = if (!adaptive && overflowStart in 0 until items) overflowStart + 1 else items
        val fits = (room / target).toInt().coerceAtLeast(if (standing) 1 else 2)
        val shown = minOf(slots, fits).coerceAtLeast(1)
        return Fit(
            TabBarShape.FLOATING, edge, (room / shown).coerceIn(minCell, maxCell),
            if (shown < items) shown - 1 else -1, regular,
        )
    }

    const val MIN_CAPSULE_CELL_DP = 56
    const val MAX_CAPSULE_CELL_DP = 96
    const val HANDLE_CLEARANCE_DP = 8
    private const val HANDLE_HALF_HEIGHT_DP = 2
}
