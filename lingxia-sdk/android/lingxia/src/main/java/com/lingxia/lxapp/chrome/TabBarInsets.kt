package com.lingxia.lxapp.chrome

import kotlin.math.roundToInt

/**
 * Bottom inset math shared by [com.lingxia.lxapp.LxAppActivity] and overlays.
 *
 * A 3-button navigation bar is a reserved strip (`systemBars.bottom`). Gesture
 * navigation reports that strip as 0 and instead carves a tap-eating zone
 * (`mandatorySystemGestures`). The TabBar must grow or lift into that zone —
 * returning 0 (the old "keep content flush" path) parked the strip under the
 * home indicator, and `FLAG_LAYOUT_NO_LIMITS` then clipped it.
 *
 * Matches Harmony `tabBarBottomPadding` / `tabBarExtraBottomHeight`: the
 * gesture zone only eats taps in its lower part, so a small overlap keeps the
 * bar visually snug to the screen bottom.
 */
internal object TabBarInsets {
    const val GESTURE_ZONE_OVERLAP_DP = 6
    /** Cap for the systemGestures fallback so a swipe-edge inset cannot grow the strip by half a screen. */
    const val MAX_GESTURE_EXTRA_DP = 48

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

    /**
     * Cell width and first folded item of a floating bar in a window [windowDp] wide: cells
     * share the room between the side margins, within [MIN_CAPSULE_CELL_DP]..[MAX_CAPSULE_CELL_DP];
     * below the minimum fewer show and "more" takes the rest. [overflowStart] is the runtime's
     * fold, -1 for none.
     */
    fun capsuleCells(windowDp: Int, items: Int, overflowStart: Int, fontScale: Float = 1f): Pair<Int, Int> {
        val room = windowDp - 2 * TabBar.CAPSULE_SIDE_MARGIN_DP - 2 * TabBar.CAPSULE_PADDING_DP
        val slots = if (overflowStart in 0 until items) overflowStart + 1 else items
        val minCell = (MIN_CAPSULE_CELL_DP * fontScale.coerceAtLeast(1f)).coerceAtMost(MAX_CAPSULE_CELL_DP.toFloat())
        val fits = (room / minCell).toInt().coerceAtLeast(2)
        val shown = minOf(slots, fits).coerceAtLeast(1)
        val cell = (room / shown).coerceIn(MIN_CAPSULE_CELL_DP, MAX_CAPSULE_CELL_DP)
        val fold = if (slots > fits) fits - 1 else if (slots < items) overflowStart else -1
        return cell to fold
    }

    const val MIN_CAPSULE_CELL_DP = 56
    const val MAX_CAPSULE_CELL_DP = 96
    const val HANDLE_CLEARANCE_DP = 8
    private const val HANDLE_HALF_HEIGHT_DP = 2
}
