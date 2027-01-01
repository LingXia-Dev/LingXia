package com.lingxia.lxapp.chrome

import android.app.Activity
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import com.lingxia.app.NativeApi
import com.lingxia.lxapp.CoverLayout

internal object TabBarOverflowSheet {
    private const val COLUMNS = 5
    private const val PANEL_CORNER_RADIUS_DP = 16f
    private const val PANEL_HORIZONTAL_MARGIN_DP = 12
    private const val PANEL_BOTTOM_GAP_DP = 8
    private const val PANEL_PADDING_DP = 8
    private const val CELL_VERTICAL_PADDING_DP = 6
    private const val CELL_ICON_SIZE_DP = 24
    private const val CELL_ICON_TEXT_SPACING_DP = 4
    private const val CELL_TEXT_SIZE_SP = 10f
    private const val ENTER_DURATION_MS = 160L
    private const val CELL_INDICATOR_ALPHA = 0x33
    private var activeAnchor: View? = null
    private var activeDismiss: (() -> Unit)? = null
    private var activeRefresh: ((TabBarState, List<Int>, Popover?) -> Unit)? = null

    private const val POPOVER_RADIUS_DP = 24f
    private const val POPOVER_PADDING_DP = 4
    private const val POPOVER_GAP_DP = 8
    private const val POPOVER_MAX_WIDTH_DP = 232
    private const val ROW_HEIGHT_DP = 48
    private const val ROW_PILL_RADIUS_DP = 20f
    private const val ROW_SIDE_PADDING_DP = 14
    private const val ROW_ICON_GAP_DP = 12
    private const val ROW_TEXT_SIZE_SP = 15f

    data class Popover(
        val capsule: android.graphics.Rect,
        val position: TabBarState.Position,
        val anchorX: Int,
        val anchorY: Int,
        val plate: Int,
        val ink: Int,
        val selected: Int,
    )

    private data class Ink(val plate: Int, val normal: Int, val accent: Int) {
        fun item(selected: Boolean) = if (selected) accent else normal
    }

    private class PanelColors(var ink: Ink) {
        private val paints = mutableListOf<(Ink) -> Unit>()

        fun bind(paint: (Ink) -> Unit) {
            paints.add(paint)
            paint(ink)
        }

        fun update(next: Ink) {
            if (next == ink) return
            ink = next
            paints.forEach { it(next) }
        }
    }

    fun refresh(anchor: View, state: TabBarState, indices: List<Int>, popover: Popover? = null) {
        if (activeAnchor === anchor) {
            activeRefresh?.invoke(state, indices, popover)
        }
    }

    fun dismiss(anchor: View) {
        if (activeAnchor === anchor) {
            activeDismiss?.invoke()
        }
    }

    /** Back closes the panel before the page behind it; false when [activity] shows none. */
    fun handleBack(activity: Activity): Boolean {
        val dismiss = activeDismiss ?: return false
        if (activeAnchor?.rootView !== activity.window.decorView) return false
        dismiss()
        return true
    }

    /** Folded positions index the filtered list. Picks need the original declaration index. */
    fun show(
        activity: Activity,
        appId: String,
        anchor: View,
        state: TabBarState,
        indices: List<Int>,
        onPick: (Int) -> Unit,
        onDismiss: () -> Unit,
        popover: Popover? = null,
    ) {
        if (indices.isEmpty()) {
            onDismiss()
            return
        }
        fun colors(bar: TabBarState, style: Popover?): Ink = if (style != null) {
            Ink(style.plate, style.ink, style.selected)
        } else {
            Ink(panelSurface(activity, appId, OverlayPalette.of(activity), bar), bar.color, bar.selectedColor)
        }
        val rootView = activity.window.decorView as ViewGroup
        // Leave bottom tabs tappable. A standing strip spans the entire height.
        val gapBelowAnchor = if (popover == null || popover.position == TabBarState.Position.BOTTOM)
            gapBelowAnchorTop(rootView, anchor) else 0

        val container = CoverLayout(activity).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            ).apply { bottomMargin = gapBelowAnchor }
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            isFocusableInTouchMode = true
        }
        var dismissed = false
        val dismiss = {
            if (!dismissed) {
                dismissed = true
                rootView.removeView(container)
                if (activeAnchor === anchor) {
                    activeAnchor = null
                    activeDismiss = null
                    activeRefresh = null
                }
                onDismiss()
            }
        }
        activeDismiss?.invoke()
        activeAnchor = anchor
        activeDismiss = dismiss

        var closing = false
        fun close() {
            if (dismissed || closing) return
            val visible = container.getChildAt(1)
            if (popover == null || visible == null || !visible.isLaidOut) {
                dismiss()
                return
            }
            closing = true
            visible.animate().cancel()
            visible.animate().alpha(0f).scaleX(0.94f).scaleY(0.94f).setDuration(140L)
                .withEndAction { dismiss() }.start()
        }

        container.addView(View(activity).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            setBackgroundColor(Color.TRANSPARENT)
            setOnClickListener { close() }
        })

        val pick = { index: Int ->
            if (!closing && !dismissed) {
                onPick(index)
                dismiss()
            }
        }
        var paints = PanelColors(colors(state, popover))
        var shown = state
        var slots = indices
        var placement = popover
        var panel = if (popover != null) buildPopover(activity, state, indices, paints, pick)
            else buildPanel(activity, paints, state, indices, pick)
        panel.layoutParams = if (popover != null) popoverParams(activity, rootView, popover) else FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply {
            gravity = Gravity.BOTTOM
            val density = activity.resources.displayMetrics.density
            leftMargin = (PANEL_HORIZONTAL_MARGIN_DP * density).toInt()
            rightMargin = (PANEL_HORIZONTAL_MARGIN_DP * density).toInt()
            bottomMargin = (PANEL_BOTTOM_GAP_DP * density).toInt()
        }
        container.addView(panel)
        activeRefresh = { nextState, nextIndices, nextPopover ->
            if (closing || !nextState.visible || nextIndices.isEmpty() || (popover != null) != (nextPopover != null)) {
                dismiss()
            } else if (slots == nextIndices && shown.list == nextState.list &&
                shown.selectedIndex == nextState.selectedIndex &&
                placement?.anchorX == nextPopover?.anchorX && placement?.anchorY == nextPopover?.anchorY &&
                placement?.capsule == nextPopover?.capsule) {
                paints.update(colors(nextState, nextPopover))
            } else {
                shown = nextState
                slots = nextIndices
                placement = nextPopover
                paints = PanelColors(colors(nextState, nextPopover))
                val replacement = if (nextPopover != null) buildPopover(activity, nextState, nextIndices, paints, pick)
                    else buildPanel(activity, paints, nextState, nextIndices, pick)
                replacement.layoutParams = if (nextPopover != null) popoverParams(activity, rootView, nextPopover)
                    else panel.layoutParams
                panel.animate().cancel()
                container.removeView(panel)
                container.addView(replacement)
                panel = replacement
            }
        }

        rootView.addView(container)
        container.requestFocus()

        // The slide-up offset needs a measured height, so the panel stays hidden
        // for the layout pass that produces one.
        val enteringPanel = panel
        enteringPanel.alpha = 0f
        enteringPanel.post {
            if (!dismissed && !closing && panel === enteringPanel) {
                if (popover != null) {
                    enteringPanel.pivotX = (popover.anchorX - enteringPanel.left).coerceIn(0, enteringPanel.width).toFloat()
                    enteringPanel.pivotY = (popover.anchorY - enteringPanel.top).coerceIn(0, enteringPanel.height).toFloat()
                    enteringPanel.scaleX = 0.94f
                    enteringPanel.scaleY = 0.94f
                    enteringPanel.animate().alpha(1f).scaleX(1f).scaleY(1f).setDuration(ENTER_DURATION_MS).start()
                } else {
                    enteringPanel.alpha = 1f
                    enteringPanel.translationY = enteringPanel.height.toFloat()
                    enteringPanel.animate().translationY(0f).setDuration(ENTER_DURATION_MS).start()
                }
            }
        }
    }

    /** Height of the strip plus whatever sits below it, in root coordinates. */
    private fun gapBelowAnchorTop(rootView: ViewGroup, anchor: View): Int {
        val anchorLocation = IntArray(2)
        val rootLocation = IntArray(2)
        anchor.getLocationOnScreen(anchorLocation)
        rootView.getLocationOnScreen(rootLocation)
        return (rootLocation[1] + rootView.height - anchorLocation[1]).coerceAtLeast(0)
    }

    /**
     * The plate behind the folded items.
     *
     * The bar itself is drawn with the lxapp's declared colour, so the panel has
     * to follow it or the two disagree whenever the app and the system do — a
     * light bar with a dark panel over it. Where the bar is transparent there is
     * nothing to follow and the panel floats over the page, so the page's own
     * colour is what makes it read as one surface; the overlay palette is the
     * last resort, for a host that declares neither.
     */
    private fun panelSurface(
        activity: Activity,
        appId: String,
        palette: OverlayPalette,
        state: TabBarState
    ): Int {
        if (!state.isBackgroundTransparent()) return state.backgroundColor
        NativeApi.floorColor(appId, "")?.let { return it }
        val dark = com.lingxia.lxapp.LxApp.appearanceDarkFor(appId)
            ?: ((activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
                Configuration.UI_MODE_NIGHT_YES)
        NativeApi.themeColor(appId, "canvas", dark)?.let { return it }
        return palette.surface
    }

    private fun buildPanel(
        activity: Activity,
        paints: PanelColors,
        state: TabBarState,
        indices: List<Int>,
        onPick: (Int) -> Unit
    ): LinearLayout {
        val density = activity.resources.displayMetrics.density
        return LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            background = GradientDrawable().apply {
                paints.bind { setColor(it.plate) }
                val radius = PANEL_CORNER_RADIUS_DP * density
                cornerRadius = radius
            }
            elevation = 8f * density
            val padding = (PANEL_PADDING_DP * density).toInt()
            setPadding(padding, padding, padding, padding)
            // The panel is the modal surface; taps must not fall through to the scrim.
            isClickable = true

            indices.chunked(COLUMNS).forEach { row ->
                addView(buildRow(activity, state, row, paints, onPick))
            }
        }
    }

    /**
     * A short final row keeps the column width of a full one, so cells stay
     * aligned in a grid instead of spreading across the panel.
     */
    private fun buildRow(
        activity: Activity,
        state: TabBarState,
        indices: List<Int>,
        paints: PanelColors,
        onPick: (Int) -> Unit
    ): LinearLayout = LinearLayout(activity).apply {
        orientation = LinearLayout.HORIZONTAL
        layoutParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT
        )
        indices.forEach { index ->
            state.list.getOrNull(index)?.let { item ->
                val selected = item.index == state.selectedIndex
                addView(buildCell(activity, paints, item, selected) {
                    onPick(item.index)
                })
            }
        }
        repeat(COLUMNS - indices.size) {
            addView(View(activity).apply {
                layoutParams = LinearLayout.LayoutParams(0, 1, 1f)
            })
        }
    }

    private fun buildCell(
        activity: Activity,
        paints: PanelColors,
        item: TabBarItem,
        selected: Boolean,
        onClick: () -> Unit
    ): LinearLayout {
        val density = activity.resources.displayMetrics.density
        return LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            layoutParams = LinearLayout.LayoutParams(
                0,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                1f
            )
            clipChildren = false
            clipToPadding = false
            isSelected = selected
            setOnClickListener { onClick() }
            val cellInset = (2 * density).toInt()
            setPadding(cellInset, cellInset, cellInset, cellInset)

            val vertical = (CELL_VERTICAL_PADDING_DP * density).toInt()
            val content = LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER_HORIZONTAL
                layoutParams = LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.WRAP_CONTENT
                )
                setPadding(0, vertical, 0, vertical)
                clipChildren = false
                clipToPadding = false

                val iconSize = (CELL_ICON_SIZE_DP * density).toInt()
                val badgeSpace = (8 * density).toInt()
                val iconWrapper = FrameLayout(activity).apply {
                    layoutParams = LinearLayout.LayoutParams(
                        iconSize + badgeSpace,
                        iconSize + badgeSpace
                    )
                    clipChildren = false
                    clipToPadding = false
                    if (selected) {
                        background = GradientDrawable().apply {
                            shape = GradientDrawable.OVAL
                            paints.bind { setColor((it.accent and 0x00FFFFFF) or (CELL_INDICATOR_ALPHA shl 24)) }
                        }
                    }
                }
                val icon = ChromeIcon.loadOrNull(activity, item.iconPath, paints.ink.item(selected))
                // A missing icon leaves its label alone, never a placeholder.
                if (icon != null) iconWrapper.addView(ImageView(activity).apply {
                    layoutParams = FrameLayout.LayoutParams(iconSize, iconSize).apply {
                        gravity = Gravity.CENTER
                    }
                    ChromeIcon.applyTo(this, item.iconPath)
                    setImageDrawable(icon)
                    if (ChromeIcon.isTemplateGlyph(item.iconPath)) paints.bind { icon.setTint(it.item(selected)) }
                })
                if (!item.badge.isNullOrBlank()) {
                    iconWrapper.addView(badgeView(activity, item.badge, density))
                } else if (item.hasRedDot) {
                    iconWrapper.addView(redDotView(activity, density))
                }
                addView(iconWrapper)

                if (!item.text.isNullOrBlank()) {
                    addView(TextView(activity).apply {
                        text = item.text
                        paints.bind { setTextColor(it.item(selected)) }
                        setTextSize(android.util.TypedValue.COMPLEX_UNIT_SP, CELL_TEXT_SIZE_SP)
                        gravity = Gravity.CENTER
                        includeFontPadding = false
                        isSingleLine = true
                        ellipsize = android.text.TextUtils.TruncateAt.END
                        layoutParams = LinearLayout.LayoutParams(
                            ViewGroup.LayoutParams.MATCH_PARENT,
                            ViewGroup.LayoutParams.WRAP_CONTENT
                        ).apply {
                            topMargin = (CELL_ICON_TEXT_SPACING_DP * density).toInt()
                        }
                    })
                }
            }
            addView(content)
        }
    }

    /** Screen coordinates already include RTL mirroring. */
    private fun popoverParams(activity: Activity, rootView: ViewGroup, popover: Popover): FrameLayout.LayoutParams {
        val density = activity.resources.displayMetrics.density
        val gap = (POPOVER_GAP_DP * density).toInt()
        val safe = android.graphics.Rect().also { rootView.getWindowVisibleDisplayFrame(it) }
        val origin = IntArray(2).also(rootView::getLocationOnScreen)
        safe.offset(-origin[0], -origin[1])
        if (!safe.intersect(0, 0, rootView.width, rootView.height)) safe.set(0, 0, rootView.width, rootView.height)
        safe.inset(gap, gap)
        val capsule = popover.capsule
        val maxWidth = (POPOVER_MAX_WIDTH_DP * density).toInt()
        val standing = popover.position != TabBarState.Position.BOTTOM
        val width = minOf(maxWidth, safe.width(), if (standing) maxWidth else capsule.width())
        return FrameLayout.LayoutParams(width, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            gravity = Gravity.BOTTOM or Gravity.LEFT
            val x = when (popover.position) {
                TabBarState.Position.LEFT -> capsule.right + gap
                TabBarState.Position.RIGHT -> capsule.left - gap - width
                TabBarState.Position.BOTTOM -> (popover.anchorX - width / 2).coerceIn(capsule.left, capsule.right - width)
            }
            leftMargin = x.coerceIn(safe.left, safe.right - width)
            topMargin = safe.top
            val bottom = if (standing) popover.anchorY + (ROW_HEIGHT_DP * density / 2).toInt() else capsule.top - gap
            bottomMargin = rootView.height - bottom.coerceAtMost(safe.bottom)
        }
    }

    private fun buildPopover(
        activity: Activity,
        state: TabBarState,
        indices: List<Int>,
        paints: PanelColors,
        onPick: (Int) -> Unit,
    ): android.widget.ScrollView {
        val density = activity.resources.displayMetrics.density
        return android.widget.ScrollView(activity).apply {
            clipToOutline = true
            background = GradientDrawable().apply {
                paints.bind {
                    setColor(it.plate)
                    setStroke(maxOf(1, density.toInt()), TabBar.withAlpha(it.normal, TabBar.HAIRLINE_ALPHA))
                }
                cornerRadius = POPOVER_RADIUS_DP * density
            }
            TabBar.applyChromeShadow(this)
            val padding = (POPOVER_PADDING_DP * density).toInt()
            setPadding(padding, padding, padding, padding)
            isClickable = true
            val rows = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
            addView(rows, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
            indices.forEach { index ->
                state.list.getOrNull(index)?.let { item ->
                    rows.addView(buildPopoverRow(activity, item, item.index == state.selectedIndex, paints) {
                        onPick(item.index)
                    })
                }
            }
            post {
                for (i in 0 until rows.childCount) {
                    val row = rows.getChildAt(i)
                    if (row.isSelected) {
                        scrollTo(0, (row.bottom + paddingBottom + paddingTop - height).coerceAtLeast(0))
                        break
                    }
                }
            }
        }
    }

    private fun buildPopoverRow(
        activity: Activity,
        item: TabBarItem,
        selected: Boolean,
        paints: PanelColors,
        onClick: () -> Unit,
    ): LinearLayout {
        val density = activity.resources.displayMetrics.density
        val ink = paints.ink.item(selected)
        return LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, (ROW_HEIGHT_DP * density).toInt(),
            )
            val side = (ROW_SIDE_PADDING_DP * density).toInt()
            setPadding(side, 0, side, 0)
            isSelected = selected
            contentDescription = listOfNotNull(item.text?.takeIf { it.isNotBlank() } ?: item.pagePath,
                item.badge?.takeIf { it.isNotBlank() }).joinToString(", ")
            if (selected) background = GradientDrawable().apply {
                cornerRadius = ROW_PILL_RADIUS_DP * density
                paints.bind { setColor(TabBar.pillColor(it.normal)) }
            }
            setOnClickListener { onClick() }
            val iconSize = (CELL_ICON_SIZE_DP * density).toInt()
            ChromeIcon.loadOrNull(activity, item.iconPath, ink)?.let { icon ->
                addView(ImageView(activity).apply {
                    layoutParams = LinearLayout.LayoutParams(iconSize, iconSize).apply {
                        marginEnd = (ROW_ICON_GAP_DP * density).toInt()
                    }
                    ChromeIcon.applyTo(this, item.iconPath)
                    setImageDrawable(icon)
                    if (ChromeIcon.isTemplateGlyph(item.iconPath)) paints.bind { icon.setTint(it.item(selected)) }
                })
            }
            addView(TextView(activity).apply {
                text = item.text?.takeIf { it.isNotBlank() } ?: item.pagePath.substringAfterLast('/')
                paints.bind { setTextColor(it.item(selected)) }
                typeface = if (selected) TabBar.semibold() else TabBar.medium()
                setTextSize(android.util.TypedValue.COMPLEX_UNIT_SP, ROW_TEXT_SIZE_SP)
                setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX, minOf(textSize, 24f * density))
                includeFontPadding = false
                isSingleLine = true
                ellipsize = android.text.TextUtils.TruncateAt.END
                layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
            })
            if (!item.badge.isNullOrBlank()) {
                addView(badgeView(activity, item.badge, density).apply {
                    layoutParams = LinearLayout.LayoutParams(
                        ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
                    )
                })
            } else if (item.hasRedDot) {
                addView(redDotView(activity, density).apply {
                    val size = (6 * density).toInt()
                    layoutParams = LinearLayout.LayoutParams(size, size)
                })
            }
        }
    }

    private fun badgeView(activity: Activity, text: String, density: Float): TextView =
        TextView(activity).apply {
            this.text = text
            setTextColor(Color.WHITE)
            setTextSize(android.util.TypedValue.COMPLEX_UNIT_SP, 7f)
            gravity = Gravity.CENTER
            isSingleLine = true
            includeFontPadding = false
            background = GradientDrawable().apply {
                shape = GradientDrawable.RECTANGLE
                setColor(0xFFFA5151.toInt())  // Badge red, unified across platforms
                cornerRadius = 6 * density
            }
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            ).apply {
                gravity = Gravity.TOP or Gravity.END
                setMargins(0, (2 * density).toInt(), (2 * density).toInt(), 0)
            }
            setPadding((3 * density).toInt(), (1 * density).toInt(), (3 * density).toInt(), (1 * density).toInt())
            minWidth = (12 * density).toInt()
            minHeight = (12 * density).toInt()
        }

    private fun redDotView(activity: Activity, density: Float): View = View(activity).apply {
        background = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            setColor(0xFFFA5151.toInt())  // Badge red, unified across platforms
        }
        val size = (6 * density).toInt()
        layoutParams = FrameLayout.LayoutParams(size, size).apply {
            gravity = Gravity.TOP or Gravity.END
            setMargins(0, (3 * density).toInt(), (3 * density).toInt(), 0)
        }
    }
}
