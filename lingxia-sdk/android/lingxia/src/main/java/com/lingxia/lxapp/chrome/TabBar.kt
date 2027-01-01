package com.lingxia.lxapp.chrome

import com.lingxia.lxapp.R

import android.content.Context
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.util.Log
import com.lingxia.app.LxLog
import android.util.TypedValue
import android.widget.FrameLayout
import com.lingxia.app.Lingxia

internal data class TabBarState(
    val backgroundColor: Int = Color.WHITE,          // Background color, default white
    val selectedColor: Int = 0xFF1677FF.toInt(),     // Selected item color, default tech blue
    val color: Int = 0xFF666666.toInt(),             // Unselected item color, default gray
    val borderStyle: Int = 0xFFF0F0F0.toInt(),       // Top border color, default light gray
    val dimension: Int = 64,
    val position: Position = Position.BOTTOM,
    val list: List<TabBarItem> = emptyList(),
    val visible: Boolean = true,
    val selectedIndex: Int = 0,                      // Selected tab index managed by Rust
    // First item Rust wants folded into the overflow menu, or -1 when the strip
    // shows every item. The slot it vacates becomes the "more" affordance.
    val overflowStartIndex: Int = -1
) {
    fun isBackgroundTransparent(): Boolean = backgroundColor ushr 24 == 0

    enum class Position { BOTTOM, LEFT, RIGHT }
}

internal enum class TabBarShape { STRIP, FLOATING }

internal data class TabBarItem(
    // Index in lxapp.json, which selection and clicks key on. Only the items
    // this host shows are sent, so this is not the item's position in the list.
    val index: Int,
    val pagePath: String,                 // Page path to navigate to
    val text: String?,                    // Tab text label (optional, null means no text)
    val iconPath: String,                 // Absolute path to the icon file
    val selected: Boolean = false,        // Whether this tab is selected
    val badge: String? = null,            // Badge text (optional)
    val hasRedDot: Boolean = false        // Whether to show red dot indicator
)

internal class TabBar(context: Context) : LinearLayout(context) {
    companion object {
        private const val TAG = "LingXia.TabBar"
        private const val HORIZONTAL_ITEM_ICON_SIZE_DP = 24
        private const val HORIZONTAL_ITEM_TEXT_SIZE_SP = 10f
        private const val ITEM_TEXT_TOP_MARGIN_DP = 2  // More space between icon and text
        private const val ITEM_TEXT_BOTTOM_MARGIN_DP = 2  // More bottom margin
        private const val ITEM_BORDER_THICKNESS_DP = 1f

        // Circle drawn behind the icon of a selected item that ships only one
        // icon, standing in for the selected artwork it does not have.
        private const val ACTIVE_INDICATOR_SIZE_DP = 36
        private const val ACTIVE_INDICATOR_ALPHA = 0x33
        private const val TAG_WRAPPER = "lx_tab_wrapper"
        private const val TAG_ICON = "lx_tab_icon"
        private const val TAG_LABEL = "lx_tab_label"

        const val CAPSULE_HEIGHT_DP = 64
        const val CAPSULE_PADDING_DP = 4
        const val CAPSULE_SIDE_MARGIN_DP = 16
        /** Page above a capsule that a GPU page's inset still keeps clear. */
        const val CAPSULE_TOP_MARGIN_DP = 12
        private const val CAPSULE_LABEL_SP = 11f
        private const val CAPSULE_LABEL_GAP_DP = 3
        private const val LABEL_ONLY_SP = 13f
        private const val MONOGRAM_SP = 20f
        /** The selected cell's pill, concentric with the capsule's corners. */
        private const val PILL_RADIUS_DP = 28f
        private const val PILL_INSET_DP = 4
        const val PILL_ALPHA_LIGHT = 0x1F
        const val PILL_ALPHA_DARK = 0x3D
        const val HAIRLINE_ALPHA = 0x14
        const val SHADOW_ELEVATION_DP = 8f
        /** Spot shadow tint: with the theme's spot alpha it lands near 10%. */
        const val SHADOW_SPOT_COLOR = 0x86000000.toInt()

        fun withAlpha(color: Int, alpha: Int): Int = (color and 0x00FFFFFF) or (alpha shl 24)

        /** The selection pill for items inked in [ink], a shade of the glass as the system's is. */
        fun pillColor(ink: Int): Int =
            if (androidx.core.graphics.ColorUtils.calculateLuminance(ink or (0xFF shl 24)) > 0.5)
                withAlpha(Color.BLACK, PILL_ALPHA_DARK) else withAlpha(ink, PILL_ALPHA_LIGHT)

        fun medium(): Typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)

        fun semibold(): Typeface =
            if (android.os.Build.VERSION.SDK_INT >= 28) Typeface.create(Typeface.DEFAULT, 600, false)
            else Typeface.DEFAULT_BOLD

        /** Elevation shadows with the bar's softer tint. */
        fun applyChromeShadow(view: View) {
            view.elevation = SHADOW_ELEVATION_DP * view.resources.displayMetrics.density
            if (android.os.Build.VERSION.SDK_INT >= 28) view.outlineSpotShadowColor = SHADOW_SPOT_COLOR
        }
        /** An immersive bar lets more of the page through, never so much that labels lose their plate. */
        const val IMMERSIVE_PLATE_ALPHA = 217
    }

    /** One rendered strip slot: a declared tab, or the overflow affordance. */
    private sealed class Slot {
        data class Tab(val itemIndex: Int) : Slot()
        object More : Slot()
    }

    internal var config = TabBarState()
    internal var shape = TabBarShape.STRIP
        private set
    internal val standing get() = floating && config.position != TabBarState.Position.BOTTOM
    internal var cellDp = TabBarInsets.MAX_CAPSULE_CELL_DP
        private set
    internal fun standingLengthPx(): Int {
        val cells = if (config.overflowStartIndex in config.list.indices) config.overflowStartIndex + 1 else config.list.size
        val density = resources.displayMetrics.density
        return cells * (cellDp * density).toInt() + 2 * (CAPSULE_PADDING_DP * density).toInt()
    }
    private var keyboardUp = false
    internal val floating get() = shape == TabBarShape.FLOATING
    /** The solid plate and edge a centred capsule shows over a WebView page, which draws no material. */
    internal var webPlate: Int? = null
    internal var webEdge: Int? = null
    /** The page theme's `text` and `accent`, which ink a capsule on that plate. */
    internal var webInk: Int? = null
    internal var webAccent: Int? = null
    private var items = listOf<TabBarItem>()
    private var tabViews = mutableListOf<LinearLayout>()
    /** Parallel to [tabViews]: what each rendered slot stands for. */
    private var slots = listOf<Slot>()
    private var itemsContainer: LinearLayout? = null
    private var onTabSelectedListener: ((Int, String) -> Unit)? = null
    private var onMoreRequestedListener: ((List<Int>) -> Unit)? = null
    private var moreOpen = false

    /** Keep labels inside the strip when the system enlarges text. */
    fun calculatedThicknessPx(state: TabBarState = config): Int {
        val density = resources.displayMetrics.density
        val configured = (state.dimension * density).toInt()
        val hasLabel = state.list.any { !it.text.isNullOrBlank() } || state.overflowStartIndex >= 0
        val labelHeight = if (hasLabel) {
            val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                textSize = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP,
                    HORIZONTAL_ITEM_TEXT_SIZE_SP, resources.displayMetrics)
            }
            paint.fontMetricsInt.descent - paint.fontMetricsInt.ascent
        } else 0
        val iconAndBadge = ((HORIZONTAL_ITEM_ICON_SIZE_DP + 8) * density).toInt()
        val contentPadding = 2 * (4 * density).toInt()
        val slotMargins = 2 * (2 * density).toInt()
        val labelMargins = if (hasLabel) (ITEM_TEXT_TOP_MARGIN_DP * density).toInt() +
            (ITEM_TEXT_BOTTOM_MARGIN_DP * density).toInt() else 0
        val border = if (state.isBackgroundTransparent()) 0 else (ITEM_BORDER_THICKNESS_DP * density).toInt()
        return maxOf(configured, iconAndBadge + contentPadding + slotMargins + labelHeight + labelMargins + border)
    }


    init {
        orientation = VERTICAL
        visibility = View.GONE

        // Ensure TabBar doesn't clip badge views
        clipChildren = false
        clipToPadding = false

        itemsContainer = TabStrip(context).apply {
            // Ensure items container also doesn't clip
            clipChildren = false
            clipToPadding = false
        }
        updateItemsContainerLayoutOnly(this.config)
        performLayoutForPosition()
    }

    /** One moving plate, below the cells. The glyphs and hit targets never slide. */
    private inner class TabStrip(context: android.content.Context) : LinearLayout(context) {
        private var lens: Drawable? = null
        private var offset = 0f
        private var target = -1
        private var slide: android.animation.ValueAnimator? = null

        /** The lens where it is, or where it comes to rest when [settled]. */
        fun selectionRect(settled: Boolean): FloatArray? = lens?.bounds?.let {
            val at = if (settled && target >= 0) target.toFloat() else offset
            floatArrayOf(if (standing) it.left.toFloat() else at, if (standing) at else it.top.toFloat(),
                it.width().toFloat(), it.height().toFloat())
        }

        private fun along(x: Float, y: Float) = if (standing) y else x
        private fun start(cell: View) = if (standing) cell.top else cell.left
        private fun extent(cell: View) = if (standing) cell.height else cell.width

        private val slop = android.view.ViewConfiguration.get(context).scaledTouchSlop
        private var downX = 0f
        private var downY = 0f
        private var tracking = false
        private var preview: View? = null
        private var smooth = false

        fun cancelPreview() {
            tracking = false
            if (preview == null) return
            preview = null
            inkPreview(null)
            parent?.requestDisallowInterceptTouchEvent(false)
            syncLens()
        }

        override fun dispatchTouchEvent(event: MotionEvent): Boolean {
            val action = event.actionMasked
            if (action == MotionEvent.ACTION_DOWN) {
                cancelPreview()
                tracking = lens != null
                downX = event.x
                downY = event.y
            }
            if (tracking && action == MotionEvent.ACTION_MOVE && preview == null) {
                val dx = kotlin.math.abs(event.x - downX)
                val dy = kotlin.math.abs(event.y - downY)
                val travel = along(dx, dy)
                val across = along(dy, dx)
                if (across > slop && across >= travel) tracking = false
                if (travel > slop && travel > across && tabViews.isNotEmpty()) {
                    // End the child's click before taking ownership of the stream.
                    val cancel = MotionEvent.obtain(event)
                    cancel.action = MotionEvent.ACTION_CANCEL
                    super.dispatchTouchEvent(cancel)
                    cancel.recycle()
                    parent?.requestDisallowInterceptTouchEvent(true)
                    slide?.cancel()
                    smooth = motionEnabled()
                    preview = nearest(along(downX, downY)).also { inkPreview(it) }
                }
            }
            if (preview == null) {
                if (action == MotionEvent.ACTION_POINTER_DOWN) tracking = false
                return super.dispatchTouchEvent(event)
            }
            if (action == MotionEvent.ACTION_MOVE) {
                val cell = nearest(along(event.x, event.y))
                if (preview !== cell) {
                    performHapticFeedback(android.view.HapticFeedbackConstants.CLOCK_TICK)
                    inkPreview(cell)
                }
                preview = cell
                offset = if (smooth) (along(event.x, event.y) - extent(cell) / 2f)
                    .coerceIn(0f, (extent(this) - extent(cell)).coerceAtLeast(0).toFloat()) else start(cell).toFloat()
                invalidate()
            } else {
                val commit = action == MotionEvent.ACTION_UP && isShown &&
                    event.x in -slop.toFloat()..(width + slop).toFloat() &&
                    event.y in -slop.toFloat()..(height + slop).toFloat()
                val cell = if (commit) nearest(along(event.x, event.y)) else null
                cancelPreview()
                cell?.performClick()
            }
            return true
        }

        private fun nearest(at: Float) = tabViews.minByOrNull {
            kotlin.math.abs(at - start(it) - extent(it) / 2f)
        }!!

        fun syncLens() {
            if (preview != null) return
            val cell = tabViews.firstOrNull { it.isSelected }
            if (!floating || !neutralSelection() || cell == null || cell.width == 0) {
                slide?.cancel()
                target = -1
                lens = null
                invalidate()
                return
            }
            lens = selectionPill().also {
                if (standing) it.setBounds(cell.left, 0, cell.right, cell.height)
                else it.setBounds(0, cell.top, cell.width, cell.bottom)
            }
            val to = start(cell)
            if (target != to || (slide?.isRunning != true && offset != to.toFloat())) {
                slide?.cancel()
                val animate = target >= 0 && isShown && motionEnabled()
                target = to
                if (animate) {
                    slide = android.animation.ValueAnimator.ofFloat(offset, to.toFloat()).apply {
                        duration = 230
                        interpolator = android.view.animation.DecelerateInterpolator(1.7f)
                        addUpdateListener {
                            offset = it.animatedValue as Float
                            invalidate()
                        }
                        start()
                    }
                } else offset = to.toFloat()
            }
            invalidate()
        }

        override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
            super.onLayout(changed, l, t, r, b)
            if (changed) {
                target = -1
                cancelPreview()
            }
            syncLens()
        }

        override fun dispatchDraw(canvas: Canvas) {
            lens?.let {
                val saved = canvas.save()
                if (standing) canvas.translate(0f, offset) else canvas.translate(offset, 0f)
                it.draw(canvas)
                canvas.restoreToCount(saved)
            }
            super.dispatchDraw(canvas)
        }

        override fun onDetachedFromWindow() {
            cancelPreview()
            slide?.cancel()
            target = -1
            super.onDetachedFromWindow()
        }
    }

    private fun motionEnabled() = android.provider.Settings.Global.getFloat(
        context.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f,
    ) > 0f

    private fun paintItemsContainer(currentConfig: TabBarState) {
        itemsContainer?.apply {
            if (floating) {
                background = floatingPill(currentConfig)
                if (!glassInk) applyChromeShadow(this) else elevation = 0f
            } else {
                elevation = 0f
                setBackgroundColor(currentConfig.backgroundColor)
            }
        }
    }

    private fun updateItemsContainerLayoutOnly(currentConfig: TabBarState) {
        gravity = if (floating) Gravity.CENTER else Gravity.TOP or Gravity.START
        val density = resources.displayMetrics.density
        val pad = if (floating) (CAPSULE_PADDING_DP * density).toInt() else 0
        itemsContainer?.apply {
            orientation = if (standing) VERTICAL else HORIZONTAL
            gravity = Gravity.CENTER
            setPadding(pad, pad, pad, pad)
            layoutParams = when {
                standing -> LayoutParams((TabBarInsets.STANDING_WIDTH_DP * density).toInt(), ViewGroup.LayoutParams.WRAP_CONTENT)
                floating -> LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, (CAPSULE_HEIGHT_DP * density).toInt())
                else -> LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    calculatedThicknessPx(currentConfig) -
                        if (currentConfig.isBackgroundTransparent()) 0 else (ITEM_BORDER_THICKNESS_DP * density).toInt(),
                )
            }
        }
    }

    /** The see-through plate behind an immersive bar's labels, in the page theme's bar colour. */
    private fun immersivePlate(): Int =
        ((theme?.background ?: Color.WHITE) and 0x00FFFFFF) or (IMMERSIVE_PLATE_ALPHA shl 24)

    /** A `standard` bar's own plate is opaque: the page draws no material under it. */
    internal val solid get() = !config.isBackgroundTransparent()

    /** Kept pages take the lens at rest so a slide redraws only the visible page. */
    internal fun materialShape(kept: Boolean = false): FloatArray? {
        if ((!floating && !glassInk) || (capsuleHidden() && !kept)) return null
        return when (shape) {
            TabBarShape.FLOATING -> itemsContainer?.takeIf { it.width > 0 && it.height > 0 }?.let {
                val plate = floatArrayOf(it.left.toFloat(), it.top.toFloat(), it.width.toFloat(), it.height.toFloat(), floatingRadius())
                val cell = if (solid) null else (it as? TabStrip)?.selectionRect(settled = kept)
                if (cell == null) plate else plate + cell
            }
            TabBarShape.STRIP -> floatArrayOf(0f, 0f, width.toFloat(), height.toFloat(), 0f)
        }
    }

    private fun floatingRadius(): Float =
        (if (standing) TabBarInsets.STANDING_WIDTH_DP else CAPSULE_HEIGHT_DP) * resources.displayMetrics.density / 2f

    private fun floatingPill(state: TabBarState): Drawable = GradientDrawable().apply {
        cornerRadius = floatingRadius()
        val density = resources.displayMetrics.density
        val immersive = state.isBackgroundTransparent()
        // Over a GPU page the page draws the pill's plate itself, blurred, in this shape.
        setColor(when {
            // Until the page's first frame draws the material, the pill stands on a solid plate.
            immersive && theme != null -> if (awaitingFrame) theme!!.background or (0xFF shl 24) else Color.TRANSPARENT
            immersive -> webPlate ?: (immersivePlate() or (0xFF shl 24))
            else -> state.backgroundColor or (0xFF shl 24)
        })
        if (state.borderStyle != 0) setStroke(maxOf(1, density.toInt()), state.borderStyle)
        // A solid plate over a same-coloured card would vanish without an edge.
        else if (webCapsule(state)) webEdge?.let { setStroke(maxOf(1, density.toInt()), it) }
    }

    private fun webCapsule(state: TabBarState) = state.isBackgroundTransparent() && floating && theme == null

    private fun performLayoutForPosition() {
        // A selection patch can rebuild the cells mid-slide. Detaching their strip
        // would cancel its animator and snap both the highlight and optics.
        if (floating && childCount == 1 && getChildAt(0) === itemsContainer) return
        removeAllViews()

        if (!floating && !config.isBackgroundTransparent()) {
            addView(View(context).apply {
                setBackgroundColor(config.borderStyle)
                layoutParams = LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    (ITEM_BORDER_THICKNESS_DP * resources.displayMetrics.density).toInt(),
                )
            })
        }
        addView(itemsContainer)
    }

    override fun onDetachedFromWindow() {
        TabBarOverflowSheet.dismiss(this)
        super.onDetachedFromWindow()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        // The open "more" is placed for the window as it was before the turn.
        if (oldw > 0 && (w != oldw || h != oldh)) post { TabBarOverflowSheet.dismiss(this) }
    }

    /** Colours a GPU page's theme gives the bar; layout, items and transparency stay the config's. */
    internal data class Theme(val background: Int, val color: Int, val selected: Int, val border: Int, val content: Int)
    private var theme: Theme? = null
    /**
     * Items over the page's glass take the theme's text, which the glass is guarded for, and the
     * selected one its accent.
     */
    private var glassInk = false
    private var indicatorColor = config.selectedColor
    /** The bar's colours before glass ink, for what stands on its own plate: overflow sheet, aside tongue. */
    internal var themedConfig = config
        private set
    private var rawConfig: TabBarState? = null

    internal fun invalidateLayout() {
        // The same declaration now needs new pixel sizes and a newly translated overflow cell.
        rawConfig = null
        TabBarOverflowSheet.dismiss(this)
    }

    fun setTheme(newTheme: Theme?) {
        if (theme == newTheme) return
        theme = newTheme
        rawConfig?.let { setConfig(it.copy(selectedIndex = config.selectedIndex, visible = visibility == View.VISIBLE)) }
    }

    fun setConfig(
        newConfig: TabBarState,
        newShape: TabBarShape = shape,
        newCellDp: Int = cellDp,
    ) {
        if (!isValidConfig(newConfig)) {
            Log.w(TAG, "Invalid TabBar config provided")
            return
        }

        val previous = config
        val resized = cellDp != newCellDp
        val sameLayout = rawConfig != null && shape == newShape && previous.position == newConfig.position
        if (!sameLayout || resized) TabBarOverflowSheet.dismiss(this)
        rawConfig = newConfig
        shape = newShape
        cellDp = newCellDp
        glassInk = theme != null && newConfig.isBackgroundTransparent()
        config = theme?.let { t ->
            newConfig.copy(
                backgroundColor = if (newConfig.isBackgroundTransparent()) newConfig.backgroundColor else t.background,
                color = if (glassInk || floating) t.content else t.color,
                selectedColor = t.selected,
                borderStyle = t.border,
            )
        } ?: newConfig
        if (floating && theme == null) config = config.copy(
            color = webInk ?: config.color,
            selectedColor = webAccent ?: config.selectedColor,
        )
        indicatorColor = theme?.selected ?: config.selectedColor
        themedConfig = theme?.let { config.copy(color = it.color, selectedColor = it.selected) } ?: config

        if (sameLayout && floating && resized && previous == config) {
            val span = (cellDp * resources.displayMetrics.density).toInt()
            tabViews.forEach { cell ->
                cell.layoutParams = cell.layoutParams.apply {
                    if (standing) height = span else width = span
                }
            }
            visibility = if (config.visible) View.VISIBLE else View.INVISIBLE
            return
        }

        val isBackgroundTransparent = config.isBackgroundTransparent()

        val tabBarBackgroundColor = when {
            floating -> Color.TRANSPARENT
            isBackgroundTransparent && theme == null -> immersivePlate()
            else -> config.backgroundColor
        }

        setBackgroundColor(tabBarBackgroundColor)
        elevation = if (isBackgroundTransparent || shape != TabBarShape.STRIP) 0f
            else 8f * resources.displayMetrics.density

        val repaint = sameLayout && !resized && previous.isBackgroundTransparent() == isBackgroundTransparent &&
            previous.copy(backgroundColor = config.backgroundColor, color = config.color,
                selectedColor = config.selectedColor, borderStyle = config.borderStyle) == config
        paintItemsContainer(config)
        if (repaint) {
            if (!floating && !isBackgroundTransparent) {
                getChildAt(0).setBackgroundColor(config.borderStyle)
            }
            repaintSlots()
        } else {
            updateItemsContainerLayoutOnly(config)
            performLayoutForPosition()
            setItems(config.list)
        }

        // Kept tab pages need the current frame even when a detail page hides the bar.
        visibility = if (config.visible) View.VISIBLE else View.INVISIBLE
        applyCapsuleHidden()
        TabBarOverflowSheet.refresh(this, themedConfig, overflowItemIndices(), popover(rootView))
    }

    private var awaitingFrame = false

    /** A GPU page that has shown no frame yet draws no material under the pill. */
    fun setAwaitingFrame(awaiting: Boolean) {
        if (awaitingFrame == awaiting) return
        awaitingFrame = awaiting
        if (floating) itemsContainer?.background = floatingPill(config)
    }

    /** Whether this hid or showed the capsule. */
    fun setKeyboardUp(up: Boolean): Boolean {
        if (keyboardUp == up) return false
        keyboardUp = up
        if (capsuleHidden()) TabBarOverflowSheet.dismiss(this)
        applyCapsuleHidden()
        return floating
    }

    internal fun capsuleHidden(): Boolean = keyboardUp && floating

    /** A capsule's "more" popover: the capsule's frame in [root] and its solid plate's colours. */
    internal fun popover(root: View): TabBarOverflowSheet.Popover? {
        if (!floating) return null
        val capsule = itemsContainer?.takeIf { it.width > 0 && it.height > 0 } ?: return null
        val at = IntArray(2).also(capsule::getLocationOnScreen)
        val origin = IntArray(2).also(root::getLocationOnScreen)
        val left = at[0] - origin[0]
        val top = at[1] - origin[1]
        val more = tabViews.getOrNull(slots.indexOf(Slot.More))
        val anchorX = if (more != null) left + more.left + more.width / 2 else left + capsule.width / 2
        return TabBarOverflowSheet.Popover(
            position = config.position,
            anchorX = anchorX,
            anchorY = top + (more?.let { it.top + it.height / 2 } ?: capsule.height / 2),
            capsule = android.graphics.Rect(left, top, left + capsule.width, top + capsule.height),
            plate = theme?.background?.let { it or (0xFF shl 24) } ?: webPlate ?: Color.WHITE,
            ink = theme?.content ?: webInk ?: config.selectedColor,
            selected = theme?.selected ?: webAccent ?: config.selectedColor,
        )
    }

    /** The see-through margin above a capsule, which the page's reservation leaves out. */
    internal fun floatingMarginPx(): Int =
        if (floating && !standing) (CAPSULE_TOP_MARGIN_DP * resources.displayMetrics.density).toInt() else 0

    private fun applyCapsuleHidden() {
        itemsContainer?.visibility = if (capsuleHidden()) View.INVISIBLE else View.VISIBLE
    }

    internal fun standingSpan(height: Int): Pair<Float, Float>? {
        val strip = itemsContainer ?: return null
        if (!standing || visibility != View.VISIBLE || capsuleHidden()) return null
        val span = strip.paddingTop + strip.paddingBottom + tabViews.sumOf { it.layoutParams.height }
        val top = paddingTop + (height - paddingTop - paddingBottom - span) / 2f
        return top to top + span
    }

    fun setItems(newItems: List<TabBarItem>) {
        items = newItems  // Use all items from configuration
        slots = buildSlots()
        if (Slot.More !in slots) {
            moreOpen = false
        }

        itemsContainer?.let { container ->
            (container as? TabStrip)?.cancelPreview()
            container.removeAllViews()
            tabViews.clear()

            slots.forEach { slot ->
                createSlotView(slot).also { view ->
                    if (standing && android.os.Build.VERSION.SDK_INT >= 22) {
                        view.id = View.generateViewId()
                        tabViews.lastOrNull()?.let { view.accessibilityTraversalAfter = it.id }
                    }
                    tabViews.add(view)
                    container.addView(view)
                }
            }
        }
    }

    private fun buildSlots(): List<Slot> {
        val start = overflowStart()
        if (start < 0) {
            return items.indices.map { Slot.Tab(it) }
        }
        return (0 until start).map { Slot.Tab(it) } + Slot.More
    }

    /** First folded item index, or -1 when every item has its own slot. */
    private fun overflowStart(): Int =
        config.overflowStartIndex.takeIf { it in 0 until items.size } ?: -1

    /** Positions in [items] that only the overflow menu can reach. */
    internal fun overflowItemIndices(): List<Int> {
        val start = overflowStart()
        return if (start < 0) emptyList() else (start until items.size).toList()
    }

    private fun isSlotSelected(slot: Slot): Boolean = when (slot) {
        is Slot.Tab -> !moreOpen && items[slot.itemIndex].index == config.selectedIndex
        // Any folded item being active lights "more".
        Slot.More -> moreOpen || overflowItemIndices().any { items[it].index == config.selectedIndex }
    }

    /** While the panel is open it, rather than the previous tab, owns selection. */
    internal fun setMoreOpen(open: Boolean) {
        if (moreOpen == open) {
            return
        }
        moreOpen = open
        repaintSlots()
    }

    private fun repaintSlots() {
        tabViews.forEachIndexed { slotIndex, tabView ->
            slots.getOrNull(slotIndex)?.let { slot ->
                updateTabState(tabView, slot, isSlotSelected(slot))
            }
        }
        (itemsContainer as? TabStrip)?.syncLens()
    }

    /** [index] is a declaration index, not a position in [items]. */
    fun setSelectedIndex(index: Int, notifyListener: Boolean = true) {
        val position = items.indexOfFirst { it.index == index }
        if (position < 0) {
            return
        }

        if (index != config.selectedIndex) {
            config = config.copy(selectedIndex = index)

            // Update UI state for every slot; a folded selection lights "more".
            tabViews.forEachIndexed { slotIndex, tabView ->
                slots.getOrNull(slotIndex)?.let { slot ->
                    updateTabState(tabView, slot, isSlotSelected(slot))
                }
            }

            (itemsContainer as? TabStrip)?.syncLens()

            // Notify listener
            if (notifyListener) {
                onTabSelectedListener?.invoke(index, items[position].pagePath)
            }
        }
    }

    fun setOnTabSelectedListener(listener: (Int, String) -> Unit) {
        onTabSelectedListener = listener
    }

    /** Invoked with the folded item indices when the "more" slot is tapped. */
    fun setOnMoreRequestedListener(listener: (List<Int>) -> Unit) {
        onMoreRequestedListener = listener
    }

    /** Label a slot renders: the item's own text, or the overflow label. */
    private fun slotText(slot: Slot): String? = when (slot) {
        is Slot.Tab -> items[slot.itemIndex].text
        Slot.More -> moreLabel()
    }

    /** Host-owned overflow label follows the product display language. */
    private fun moreLabel(): String = Lingxia.localizedString(context, R.string.lx_tabbar_more)

    private fun slotBadge(slot: Slot): String? = when (slot) {
        is Slot.Tab -> items[slot.itemIndex].badge
        // A folded badge count would misread on a slot that stands for many items.
        Slot.More -> null
    }

    /** Folded badges still have to surface, so "more" aggregates them to a dot. */
    private fun slotHasRedDot(slot: Slot): Boolean = when (slot) {
        is Slot.Tab -> items[slot.itemIndex].hasRedDot
        Slot.More -> overflowItemIndices().any { index ->
            items[index].hasRedDot || !items[index].badge.isNullOrBlank()
        }
    }

    /**
     * The active indicator belongs to the bar, not to an item's artwork, so
     * every slot draws it when selected — a strip must not show two different
     * selected states. Labels remain outside the circular icon background.
     */
    private fun activeIndicatorDrawable(): Drawable = GradientDrawable().apply {
        shape = GradientDrawable.OVAL
        setColor((indicatorColor and 0x00FFFFFF) or (ACTIVE_INDICATOR_ALPHA shl 24))
    }

    /** Selection is a neutral pill behind the whole cell wherever the bar has no style of its own. */
    private fun neutralSelection(): Boolean = glassInk || floating

    private fun labelTypeface(selected: Boolean): Typeface = when {
        neutralSelection() -> if (selected) semibold() else medium()
        else -> Typeface.DEFAULT
    }

    private fun ink(selected: Boolean): Int = if (selected) config.selectedColor else config.color

    private fun selectionPill(): Drawable {
        val density = resources.displayMetrics.density
        val pill = GradientDrawable().apply {
            cornerRadius = PILL_RADIUS_DP * density
            if (floating) setStroke(1, 0x2EFFFFFF)
            setColor(pillColor(theme?.content ?: webInk ?: config.selectedColor))
        }
        // The capsule's padding already makes a cell's pill concentric with it.
        if (floating) return pill
        val inset = (PILL_INSET_DP * density).toInt()
        return android.graphics.drawable.InsetDrawable(pill, inset)
    }

    /** A tab's own icon, or null when it has none or it does not load. */
    private fun loadedIcon(slot: Slot, selected: Boolean): Drawable? = when (slot) {
        is Slot.Tab -> {
            val item = items[slot.itemIndex]
            ChromeIcon.loadOrNull(context, item.iconPath, ink(selected))
        }
        Slot.More -> EllipsisDrawable(ink(selected), resources.displayMetrics.density)
    }

    private fun describeSlot(view: View, slot: Slot) {
        val folded = if (slot == Slot.More) overflowItemIndices()
            .map { items[it] }.firstOrNull { it.index == config.selectedIndex } else null
        val name = slotText(slot)?.takeIf { it.isNotBlank() }
            ?: if (slot is Slot.Tab) items[slot.itemIndex].pagePath else moreLabel()
        // "More" speaks for its folded tabs: the selected one, then every badged one.
        val badged = if (slot == Slot.More) overflowItemIndices().map { items[it] }
            .filter { it !== folded && !it.badge.isNullOrBlank() }.map { spoken(it) } else emptyList()
        view.contentDescription = (listOfNotNull(name, folded?.let { spoken(it) }, slotBadge(slot)?.takeIf { it.isNotBlank() }) + badged)
            .joinToString(", ")
    }

    private fun spoken(item: TabBarItem): String =
        listOfNotNull(item.text?.takeIf { it.isNotBlank() } ?: item.pagePath, item.badge?.takeIf { it.isNotBlank() })
            .joinToString(", ")

    private fun createSlotView(slot: Slot): LinearLayout {
        val isSelected = isSlotSelected(slot)
        val density = resources.displayMetrics.density
        val neutral = neutralSelection()

        val cell = object : LinearLayout(context) {
            override fun setPressed(pressed: Boolean) {
                if (isPressed == pressed) return
                super.setPressed(pressed)
                if (!floating) return
                val scale = if (pressed && motionEnabled()) 1.045f else 1f
                animate().scaleX(scale).scaleY(scale).alpha(if (pressed) 0.82f else 1f)
                    .setDuration(if (pressed) 90L else 170L).start()
            }
        }
        return cell.apply {
            orientation = VERTICAL
            gravity = Gravity.CENTER
            this.isSelected = isSelected
            describeSlot(this, slot)
            val padV = if (floating) 0 else (4 * density).toInt()

            val span = (cellDp * density).toInt()
            layoutParams = if (standing) {
                LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, span)
            } else if (floating) {
                LayoutParams(span, ViewGroup.LayoutParams.MATCH_PARENT)
            } else {
                LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f).apply {
                    val padding = (2 * density).toInt()
                    setMargins(padding, padding, padding, padding)
                }
            }
            if (!floating && neutral && isSelected) background = selectionPill()

            val label = slotText(slot)
            val icon = loadedIcon(slot, isSelected)
            val iconSize = (HORIZONTAL_ITEM_ICON_SIZE_DP * density).toInt()
            val content = LinearLayout(context).apply {
                orientation = VERTICAL
                gravity = Gravity.CENTER_HORIZONTAL
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
                setPadding(0, padV, 0, padV)
                layoutParams = LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.WRAP_CONTENT
                )
                clipChildren = false
                clipToPadding = false
            }

            // Without its icon a cell never shows a placeholder: its label alone, larger, or a monogram.
            val iconWrapper = FrameLayout(context).apply {
                tag = TAG_WRAPPER
                val badgeSpace = (8 * density).toInt()
                // A capsule's badge overhangs the icon rather than padding the cell.
                val height = if (icon == null) ViewGroup.LayoutParams.WRAP_CONTENT
                    else if (floating) iconSize else iconSize + badgeSpace
                layoutParams = LayoutParams(
                    if (icon == null) ViewGroup.LayoutParams.WRAP_CONTENT else iconSize + badgeSpace,
                    height,
                ).apply { gravity = Gravity.CENTER_HORIZONTAL }
                clipChildren = false
                clipToPadding = false
                if (isSelected && !neutral && icon != null) background = activeIndicatorDrawable()
            }
            if (icon != null) {
                iconWrapper.addView(ImageView(context).apply {
                    tag = TAG_ICON
                    layoutParams = FrameLayout.LayoutParams(iconSize, iconSize).apply { gravity = Gravity.CENTER }
                    if (slot is Slot.Tab) ChromeIcon.applyTo(this, items[slot.itemIndex].iconPath)
                    setImageDrawable(icon)
                })
            } else {
                val text = label?.takeIf { it.isNotBlank() }
                iconWrapper.addView(TextView(context).apply {
                    tag = TAG_LABEL
                    this.text = text ?: monogram(slot)
                    setTextColor(ink(isSelected))
                    typeface = if (isSelected) semibold() else medium()
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, if (text == null) MONOGRAM_SP else LABEL_ONLY_SP)
                    if (floating) setTextSize(TypedValue.COMPLEX_UNIT_PX, minOf(textSize, 22f * density))
                    includeFontPadding = false
                    maxLines = 1
                    ellipsize = android.text.TextUtils.TruncateAt.END
                    gravity = Gravity.CENTER
                    val side = (4 * density).toInt()
                    setPadding(side, 0, side, 0)
                    layoutParams = FrameLayout.LayoutParams(
                        ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
                    ).apply { gravity = Gravity.CENTER }
                })
            }
            val badge = slotBadge(slot)
            if (!badge.isNullOrBlank()) iconWrapper.addView(createBadgeView(badge))
            if (slotHasRedDot(slot)) iconWrapper.addView(createRedDotView())
            content.addView(iconWrapper)

            if (icon != null && !label.isNullOrBlank()) {
                content.addView(TextView(context).apply {
                    tag = TAG_LABEL
                    text = label
                    setTextColor(ink(isSelected))
                    typeface = labelTypeface(isSelected)
                    setTextSize(
                        TypedValue.COMPLEX_UNIT_SP,
                        when {
                            floating -> CAPSULE_LABEL_SP
                            else -> HORIZONTAL_ITEM_TEXT_SIZE_SP
                        }
                    )
                    layoutParams = LayoutParams(
                        if (floating) ViewGroup.LayoutParams.MATCH_PARENT else ViewGroup.LayoutParams.WRAP_CONTENT,
                        ViewGroup.LayoutParams.WRAP_CONTENT
                    ).apply {
                        topMargin = ((if (floating) CAPSULE_LABEL_GAP_DP else ITEM_TEXT_TOP_MARGIN_DP) * density).toInt()
                        bottomMargin = if (floating) 0 else (ITEM_TEXT_BOTTOM_MARGIN_DP * density).toInt()
                    }
                    gravity = Gravity.CENTER
                    includeFontPadding = false
                    maxLines = 1
                    ellipsize = android.text.TextUtils.TruncateAt.END
                    if (floating) {
                        setTextSize(TypedValue.COMPLEX_UNIT_PX, minOf(textSize, 16f * density))
                        val side = (4 * density).toInt()
                        setPadding(side, 0, side, 0)
                    } else {
                        minWidth = (40 * density).toInt()
                    }
                })
            }
            addView(content)

            setOnClickListener {
                when (slot) {
                    is Slot.Tab -> {
                        if (moreOpen) {
                            TabBarOverflowSheet.dismiss(this@TabBar)
                        }
                        onTabSelectedListener?.invoke(
                            items[slot.itemIndex].index,
                            items[slot.itemIndex].pagePath
                        )
                    }
                    Slot.More -> {
                        if (moreOpen) {
                            TabBarOverflowSheet.dismiss(this@TabBar)
                        } else {
                            onMoreRequestedListener?.let { listener ->
                                val indices = overflowItemIndices()
                                if (indices.isNotEmpty()) {
                                    setMoreOpen(true)
                                    listener(indices)
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /** First letter of a tab with neither icon nor label: its page's name. */
    private fun monogram(slot: Slot): String {
        val path = (slot as? Slot.Tab)?.let { items[it.itemIndex].pagePath }.orEmpty()
        val name = path.trimEnd('/').substringBeforeLast("/index").substringAfterLast('/')
        return name.firstOrNull { it.isLetterOrDigit() }?.uppercaseChar()?.toString()
            ?: ((slot as? Slot.Tab)?.itemIndex?.plus(1) ?: 0).toString()
    }

    private fun updateTabState(tabView: LinearLayout, slot: Slot, selected: Boolean) {
        // Accessibility and automation read the selection off the cell.
        tabView.isSelected = selected
        describeSlot(tabView, slot)
        val neutral = neutralSelection()
        tabView.background = if (!floating && neutral && selected) selectionPill() else null
        val wrapper = tabView.findViewWithTag<FrameLayout>(TAG_WRAPPER)
        val icon = tabView.findViewWithTag<ImageView>(TAG_ICON)
        if (wrapper != null && icon != null) {
            wrapper.background = if (selected && !neutral) activeIndicatorDrawable() else null
        }
        inkSlot(tabView, slot, selected)
    }

    /** While a scrub previews [cell], it alone takes the selected ink and weight; null puts them back. */
    private fun inkPreview(cell: View?) = tabViews.forEachIndexed { index, view ->
        slots.getOrNull(index)?.let { inkSlot(view, it, if (cell == null) view.isSelected else view === cell) }
    }

    private fun inkSlot(tabView: LinearLayout, slot: Slot, selected: Boolean) {
        val icon = tabView.findViewWithTag<ImageView>(TAG_ICON)
        icon?.let {
            val current = it.drawable
            // Selection only retints: reloading re-parses and re-rasterizes every SVG glyph.
            if (slot is Slot.Tab && current != null) {
                if (ChromeIcon.isTemplateGlyph(items[slot.itemIndex].iconPath)) current.setTint(ink(selected))
            } else {
                loadedIcon(slot, selected)?.let(it::setImageDrawable)
            }
        }
        tabView.findViewWithTag<TextView>(TAG_LABEL)?.apply {
            setTextColor(ink(selected))
            typeface = if (icon != null) labelTypeface(selected) else if (selected) semibold() else medium()
        }
    }

    /** Three dots drawn in the strip's own tint - no per-density asset needed. */
    private class EllipsisDrawable(tint: Int, private val density: Float) : Drawable() {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = tint }

        override fun draw(canvas: Canvas) {
            val radius = 2f * density
            val gap = 6f * density
            val centerY = bounds.exactCenterY()
            val centerX = bounds.exactCenterX()
            for (offset in -1..1) {
                canvas.drawCircle(centerX + offset * gap, centerY, radius, paint)
            }
        }

        override fun setAlpha(alpha: Int) {
            paint.alpha = alpha
        }

        override fun setColorFilter(colorFilter: ColorFilter?) {
            paint.colorFilter = colorFilter
        }

        @Deprecated("Drawable.getOpacity is deprecated but still abstract")
        override fun getOpacity(): Int = PixelFormat.TRANSLUCENT
    }

    private fun isValidConfig(config: TabBarState): Boolean {
        return config.list.isNotEmpty()
    }

    /**
     * Create a badge view with text - compact design
     */
    private fun createBadgeView(badgeText: String): TextView {
        return TextView(context).apply {
            text = badgeText
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 7f)  // Even smaller text
            gravity = Gravity.CENTER
            maxLines = 1
            includeFontPadding = false  // Remove extra font padding

            // Create very compact rounded background
            background = GradientDrawable().apply {
                shape = GradientDrawable.RECTANGLE
                setColor(0xFFFA5151.toInt())  // Badge red, unified across platforms
                cornerRadius = (6 * resources.displayMetrics.density)  // Smaller radius
            }

            // Position at top-right within wrapper bounds
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            ).apply {
                gravity = Gravity.TOP or Gravity.END
                // Use small positive margins to keep badge fully visible
                val margin = (2 * resources.displayMetrics.density).toInt()
                setMargins(0, margin, margin, 0)
            }

            // Very minimal padding for ultra-compact appearance
            val horizontalPadding = (3 * resources.displayMetrics.density).toInt()
            val verticalPadding = (1 * resources.displayMetrics.density).toInt()
            setPadding(horizontalPadding, verticalPadding, horizontalPadding, verticalPadding)

            // Very small minimum size
            minWidth = (12 * resources.displayMetrics.density).toInt()
            minHeight = (12 * resources.displayMetrics.density).toInt()
        }
    }

    /**
     * Create a red dot indicator - small and positioned outside icon
     */
    private fun createRedDotView(): View {
        return View(context).apply {
            // Create small red circle
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(0xFFFA5151.toInt())  // Badge red, unified across platforms
            }

            // Position at top-right within wrapper bounds
            val dotSize = (6 * resources.displayMetrics.density).toInt()
            layoutParams = FrameLayout.LayoutParams(dotSize, dotSize).apply {
                gravity = Gravity.TOP or Gravity.END
                // Use small positive margins to keep dot fully visible
                val margin = (3 * resources.displayMetrics.density).toInt()
                setMargins(0, margin, margin, 0)
            }
        }
    }
}
