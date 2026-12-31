package com.lingxia.lxapp.chrome

import com.lingxia.lxapp.R

import com.lingxia.app.Lingxia
import com.lingxia.app.NativeApi
import com.lingxia.lxapp.LxAppInfo

import android.app.Activity
import android.content.Context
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
import com.lingxia.lxapp.ActivityInsets
import com.lingxia.lxapp.CoverLayout
import org.json.JSONObject
import java.io.File
import java.lang.ref.WeakReference

/**
 * Bottom sheet menu that appears when clicking the capsule menu (3-dots) button.
 * Shows LxApp info and action options in horizontal layout.
 */
internal object CapsuleMenuBottomSheet {
    private data class ReleaseBadge(
        val text: String,
        val textColor: Int,
        val backgroundColor: Int
    )


    private data class MenuItem(
        val iconResId: Int? = null,
        val iconPath: String? = null,
        val title: String,
        val action: String,
        val color: Int = Color.parseColor("#333333")
    )

    /** The open menu, tagged with its lxapp. */
    private var shown: WeakReference<View>? = null
    private var shownPalette: OverlayPalette? = null

    private fun palette(activity: Activity, appId: String) =
        com.lingxia.lxapp.LxApp.appearanceDarkFor(appId)?.let { OverlayPalette.forScheme(it) }
            ?: OverlayPalette.of(activity)

    /** An open menu takes the colors in effect now. */
    fun refresh(force: Boolean = false) {
        val container = shown?.get()?.takeIf { it.isAttachedToWindow } ?: return
        val activity = container.context as Activity
        val appId = container.tag as String
        if (!force && shownPalette == palette(activity, appId)) return
        (container.parent as ViewGroup).removeView(container)
        show(activity, appId)
    }

    /** Back closes the menu before the page behind it; false when [activity] shows none. */
    fun handleBack(activity: Activity): Boolean {
        val container = shown?.get() ?: return false
        if (!container.isAttachedToWindow || container.rootView !== activity.window.decorView) return false
        (container.parent as ViewGroup).removeView(container)
        return true
    }

    fun show(activity: Activity, appId: String) {
        val lxappInfo = NativeApi.getLxAppInfo(appId) ?: return
        show(activity, appId, lxappInfo, NativeApi.getLxAppMoreActions(appId))
    }

    fun show(activity: Activity, appId: String, lxappInfo: LxAppInfo, moreActions: String) {
        val palette = palette(activity, appId)
        shownPalette = palette
        val items = listOf(
            MenuItem(
                iconResId = R.drawable.icon_clean_cache,
                title = Lingxia.localizedString(activity, R.string.lx_capsule_clean_cache),
                action = NativeApi.CAPSULE_ACTION_CLEAN_CACHE_RESTART,
                color = palette.action
            ),
            MenuItem(
                iconResId = R.drawable.icon_restart,
                title = Lingxia.localizedString(activity, R.string.lx_capsule_restart),
                action = NativeApi.CAPSULE_ACTION_RESTART,
                color = palette.action
            ),
            MenuItem(
                iconResId = R.drawable.icon_uninstall,
                title = Lingxia.localizedString(activity, R.string.lx_capsule_uninstall),
                action = NativeApi.CAPSULE_ACTION_UNINSTALL,
                color = palette.action
            )
        ) + parseMoreActions(moreActions, palette.action)

        val rootView = activity.window.decorView as ViewGroup
        val container = CoverLayout(activity).apply {
            tag = appId
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
        }

        // Create mask (semi-transparent overlay)
        val mask = createMaskView(activity, palette) {
            // Dismiss on mask click
            rootView.removeView(container)
        }
        container.addView(mask)

        // Create menu content
        val menuView = createMenuView(activity, lxappInfo, items, palette) { action ->
            rootView.removeView(container)
            NativeApi.onLxappEvent(appId, NativeApi.UI_EVENT_CAPSULE_CLICK, action)
        }
        container.addView(menuView)

        rootView.addView(container)
        shown = WeakReference(container)
    }

    private fun parseMoreActions(json: String, color: Int): List<MenuItem> {
        return try {
            val root = JSONObject(json)
            val generation = root.optLong("generation", 0)
            val items = root.optJSONArray("items") ?: return emptyList()
            buildList {
                for (index in 0 until minOf(items.length(), 7)) {
                    val item = items.optJSONObject(index) ?: continue
                    val label = item.optString("label").trim()
                    val iconPath = item.optString("iconPath").trim()
                    // A missing icon file arrives as "": keep the row, iconless.
                    if (generation > 0 && label.isNotEmpty()) {
                        add(
                            MenuItem(
                                iconPath = iconPath.ifEmpty { null },
                                title = label,
                                action = "more:$generation:$index",
                                color = color
                            )
                        )
                    }
                }
            }
        } catch (_: Exception) {
            emptyList()
        }
    }

    private fun createMaskView(context: Context, palette: OverlayPalette, onClick: () -> Unit): FrameLayout {
        return FrameLayout(context).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
            setBackgroundColor(palette.scrim)
            setOnClickListener { onClick() }
        }
    }

    private fun createMenuView(
        context: Context,
        lxappInfo: LxAppInfo,
        items: List<MenuItem>,
        palette: OverlayPalette,
        onItemClick: (String) -> Unit
    ): FrameLayout {
        val density = context.resources.displayMetrics.density

        val menuContainer = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            background = createMenuBackground(context, palette)
            clipChildren = false
            clipToPadding = false
        }

        // Add header with app info
        val headerView = createHeaderView(context, lxappInfo, palette)
        menuContainer.addView(headerView)

        // Add separator
        menuContainer.addView(createSeparatorView(context, palette))

        // Add the five-column action grid.
        val buttonsGrid = createButtonsGrid(context, items, onItemClick)
        menuContainer.addView(buttonsGrid)

        // Apply bottom inset for safe area
        val bottomInset = ActivityInsets.contentBottomInset()
        menuContainer.setPadding(
            (20 * density).toInt(),
            (16 * density).toInt(),
            (20 * density).toInt(),
            (16 * density + bottomInset).toInt()
        )

        // Wrap in FrameLayout for positioning
        return FrameLayout(context).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM
            )
            clipChildren = false
            clipToPadding = false
            addView(menuContainer)
        }
    }

    private fun createHeaderView(
        context: Context,
        lxappInfo: LxAppInfo,
        palette: OverlayPalette
    ): LinearLayout {
        val density = context.resources.displayMetrics.density
        val dark = (context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
            Configuration.UI_MODE_NIGHT_YES
        val badge = releaseBadgeFor(lxappInfo.releaseType, dark)

        val nameView = TextView(context).apply {
            text = lxappInfo.appName
            textSize = 16f
            setTextColor(palette.title)
            typeface = android.graphics.Typeface.DEFAULT_BOLD
            isSingleLine = true
            ellipsize = android.text.TextUtils.TruncateAt.END
        }
        val dotView = TextView(context).apply {
            text = " · "
            textSize = 16f
            setTextColor(palette.body)
            isSingleLine = true
        }
        val versionRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            clipChildren = false
            clipToPadding = false
            addView(TextView(context).apply {
                text = lxappInfo.version
                textSize = 14f
                setTextColor(palette.body)
                isSingleLine = true
            })
            badge?.let { style ->
                addView(TextView(context).apply {
                    text = style.text
                    textSize = 10f
                    setTextColor(style.textColor)
                    typeface = android.graphics.Typeface.DEFAULT_BOLD
                    gravity = Gravity.CENTER
                    includeFontPadding = false
                    minWidth = (34 * density).toInt()
                    setPadding((6 * density).toInt(), 0, (6 * density).toInt(), 0)
                    layoutParams = LinearLayout.LayoutParams(
                        ViewGroup.LayoutParams.WRAP_CONTENT,
                        (16 * density).toInt(),
                    ).apply { marginStart = (4 * density).toInt() }
                    background = GradientDrawable().apply {
                        shape = GradientDrawable.RECTANGLE
                        cornerRadius = 8f * density
                        setColor(style.backgroundColor)
                    }
                })
            }
        }

        // The name keeps what the dot and version leave, so it ellipsizes beside them
        // rather than pushing them out.
        return object : LinearLayout(context) {
            override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
                if (View.MeasureSpec.getMode(widthMeasureSpec) != View.MeasureSpec.UNSPECIFIED) {
                    val unspecified = View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED)
                    dotView.measure(unspecified, unspecified)
                    versionRow.measure(unspecified, unspecified)
                    val max = (View.MeasureSpec.getSize(widthMeasureSpec) - paddingLeft - paddingRight -
                        dotView.measuredWidth - versionRow.measuredWidth).coerceAtLeast(0)
                    if (nameView.maxWidth != max) nameView.maxWidth = max
                }
                super.onMeasure(widthMeasureSpec, heightMeasureSpec)
            }
        }.apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            clipChildren = false
            clipToPadding = false
            setPadding(0, 0, 0, (12 * density).toInt())
            addView(nameView)
            addView(dotView)
            addView(versionRow)
        }
    }

    private fun releaseBadgeFor(releaseType: String, dark: Boolean): ReleaseBadge? {
        return when (releaseType.lowercase()) {
            "draft" -> ReleaseBadge(
                text = "DFT",
                textColor = Color.parseColor(if (dark) "#93C5FD" else "#1D4ED8"),
                backgroundColor = Color.parseColor(if (dark) "#1E3A5F" else "#DBEAFE")
            )

            else -> null
        }
    }

    private fun createButtonsGrid(
        context: Context,
        items: List<MenuItem>,
        onClick: (String) -> Unit
    ): LinearLayout {
        val density = context.resources.displayMetrics.density

        return LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            )
            setPadding(
                0,
                (12 * density).toInt(),
                0,
                0
            )

            items.chunked(5).forEach { rowItems ->
                addView(LinearLayout(context).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                    layoutParams = LinearLayout.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT,
                        ViewGroup.LayoutParams.WRAP_CONTENT
                    )
                    rowItems.forEach { item ->
                        addView(createButtonView(context, item) { onClick(item.action) })
                    }
                })
            }
        }
    }

    private fun createButtonView(
        context: Context,
        item: MenuItem,
        onClick: () -> Unit
    ): LinearLayout {
        val density = context.resources.displayMetrics.density

        return LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            layoutParams = LinearLayout.LayoutParams(
                0,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                1f
            )
            setPadding(
                (4 * density).toInt(),
                (12 * density).toInt(),
                (4 * density).toInt(),
                (12 * density).toInt()
            )
            minimumHeight = (88 * density).toInt()
            setOnClickListener { onClick() }

            // Ripple effect on click
            val outValue = android.util.TypedValue()
            context.theme.resolveAttribute(
                android.R.attr.selectableItemBackground,
                outValue,
                true
            )
            setBackgroundResource(outValue.resourceId)

            // Icon
            addView(ImageView(context).apply {
                layoutParams = LinearLayout.LayoutParams(
                    (24 * density).toInt(),
                    (24 * density).toInt()
                ).apply {
                    bottomMargin = (6 * density).toInt()
                }
                val customDrawable = item.iconPath
                    ?.let(::File)
                    ?.takeIf(File::exists)
                    ?.absolutePath
                    ?.let { android.graphics.drawable.Drawable.createFromPath(it) }
                if (customDrawable != null) {
                    setImageDrawable(customDrawable.mutate())
                    setColorFilter(item.color)
                } else if (item.iconResId != null) {
                    setImageResource(item.iconResId)
                    setColorFilter(item.color)
                }
            })

            // Title
            addView(TextView(context).apply {
                text = item.title
                textSize = 13f
                setTextColor(item.color)
                gravity = Gravity.CENTER
                maxLines = 2
                if (android.os.Build.VERSION.SDK_INT >= 23) breakStrategy = android.text.Layout.BREAK_STRATEGY_SIMPLE
            })
        }
    }

    private fun createSeparatorView(context: Context, palette: OverlayPalette): android.view.View {
        val density = context.resources.displayMetrics.density
        return android.view.View(context).apply {
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                maxOf(1, density.toInt())
            )
            setBackgroundColor(palette.separator)
        }
    }

    private fun createMenuBackground(context: Context, palette: OverlayPalette): GradientDrawable {
        val density = context.resources.displayMetrics.density
        val radius = 16f * density
        return GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            setColor(palette.surface)
            // Round only top corners
            cornerRadii = floatArrayOf(
                radius, radius, // top-left
                radius, radius, // top-right
                0f, 0f,         // bottom-right
                0f, 0f          // bottom-left
            )
        }
    }
}
