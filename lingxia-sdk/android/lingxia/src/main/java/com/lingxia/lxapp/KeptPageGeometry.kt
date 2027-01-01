package com.lingxia.lxapp

import com.lingxia.lxapp.chrome.TabBarState

/** GPU pages fill the pane. WebViews reserve native margins for chrome outside the page. */
internal object KeptPageGeometry {
    /** Page container parent margins for one page's chrome. */
    data class Margins(val top: Int, val bottom: Int, val left: Int, val right: Int)

    /** The bars a page shows when current. */
    data class Chrome(
        val navigationBar: Boolean,
        val tabBar: Boolean,
        val fullscreen: Boolean,
        val gpu: Boolean = false,
    )

    /**
     * Bar sizes in the current window. They change with configuration (a three-button
     * navigation bar moves to the side in landscape), so kept pages are framed from these,
     * never from margins recorded under another configuration.
     */
    data class Bars(
        val navigationBar: Int,
        val tabBarHeight: Int,
        val tabBarWidth: Int,
        val tabBarTransparent: Boolean,
        val position: TabBarState.Position?,
        val systemBottom: Int,
    )

    /** Size, and the offset from where the parent's current margins place a child. */
    data class Frame(val width: Int, val height: Int, val translationX: Float, val translationY: Float)

    /**
     * The page the container is framed for: the one arriving when a transition measures before
     * it becomes current, else the current one.
     */
    fun <T> framedPage(current: T?, incoming: T?): T? = incoming ?: current

    fun margins(chrome: Chrome, bars: Bars, ime: Int = 0): Margins {
        if (chrome.gpu) return Margins(0, 0, 0, 0)
        val position = bars.position.takeIf { chrome.tabBar }
        val bottom = when {
            position == TabBarState.Position.BOTTOM -> if (bars.tabBarTransparent) 0 else bars.tabBarHeight
            chrome.fullscreen -> 0
            else -> bars.systemBottom
        }
        return Margins(
            top = if (chrome.navigationBar) bars.navigationBar else 0,
            bottom = maxOf(bottom, ime),
            left = if (position == TabBarState.Position.LEFT) bars.tabBarWidth else 0,
            right = if (position == TabBarState.Position.RIGHT) bars.tabBarWidth else 0,
        )
    }

    /** Chrome overlap a page reports as insets: left, right, bottom. */
    data class Overlap(val left: Int, val right: Int, val bottom: Int)

    /** Edges in root coordinates. */
    data class Box(val left: Int, val top: Int, val right: Int, val bottom: Int)

    /** The strip inside the page's measured bounds, regardless of presentation. */
    fun overlap(page: Box, bar: Box, chrome: Chrome, position: TabBarState.Position?): Overlap {
        if (!chrome.tabBar) return Overlap(0, 0, 0)
        if (minOf(page.right, bar.right) <= maxOf(page.left, bar.left) ||
            minOf(page.bottom, bar.bottom) <= maxOf(page.top, bar.top)) return Overlap(0, 0, 0)
        return when (position) {
            TabBarState.Position.BOTTOM -> Overlap(0, 0, page.bottom - bar.top)
            TabBarState.Position.LEFT -> Overlap(bar.right - page.left, 0, 0)
            TabBarState.Position.RIGHT -> Overlap(0, page.right - bar.left, 0)
            null -> Overlap(0, 0, 0)
        }
    }

    /** [parentWidth] × [parentHeight] is the area before margins; [own] the page's margins when shown. */
    fun frame(parentWidth: Int, parentHeight: Int, own: Margins, current: Margins) = Frame(
        width = parentWidth - own.left - own.right,
        height = parentHeight - own.top - own.bottom,
        translationX = (own.left - current.left).toFloat(),
        translationY = (own.top - current.top).toFloat(),
    )
}
