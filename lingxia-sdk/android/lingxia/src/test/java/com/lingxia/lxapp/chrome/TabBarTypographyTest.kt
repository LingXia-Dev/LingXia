package com.lingxia.lxapp.chrome

import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Rect
import android.view.View
import android.view.ViewGroup
import android.widget.TextView
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(manifest = Config.NONE, sdk = [31])
@org.robolectric.annotation.GraphicsMode(org.robolectric.annotation.GraphicsMode.Mode.NATIVE)
class TabBarTypographyTest {
    private fun labels(view: View): List<TextView> = when (view) {
        is TextView -> listOf(view)
        is ViewGroup -> (0 until view.childCount).flatMap { labels(view.getChildAt(it)) }
        else -> emptyList()
    }

    @Test fun latePageColorsMatchFreshTabsWithoutReplacingLabels() {
        val state = TabBarState(list = listOf(
            TabBarItem(0, "home", "Home", ""), TabBarItem(1, "device", "Device", "")
        ))
        val initial = TabBar.Theme(Color.WHITE, Color.GRAY, Color.BLUE, Color.BLACK, Color.BLACK)
        val changed = TabBar.Theme(Color.BLACK, Color.LTGRAY, Color.YELLOW, Color.GRAY, Color.WHITE)
        fun bar(theme: TabBar.Theme) = TabBar(RuntimeEnvironment.getApplication()).apply {
            setTheme(theme)
            setConfig(state)
        }
        val live = bar(initial)
        val original = labels(live)
        assertEquals(Color.BLUE, original.first().currentTextColor)
        live.setTheme(changed)
        val fresh = bar(changed)
        assertEquals(original, labels(live))
        assertEquals(fresh.themedConfig, live.themedConfig)
        assertEquals(labels(fresh).map { it.currentTextColor }, original.map { it.currentTextColor })
    }

    @Test fun aCapsuleLabelIsCentredEvenWhenAFrameIsDrawnBeforeItsLayout() {
        val bar = TabBar(RuntimeEnvironment.getApplication())
        // "More" has an icon without an asset, so its label sits under one.
        bar.setConfig(TabBarState(overflowStartIndex = 1, list = listOf(
            TabBarItem(0, "home", "Home", ""), TabBarItem(1, "device", "Device", "")
        )), newShape = TabBarShape.FLOATING)
        val label = labels(bar).last()
        val width = (72 * bar.resources.displayMetrics.density).toInt()
        val exactly = View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.EXACTLY)
        label.measure(exactly, View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED))
        label.viewTreeObserver.dispatchOnPreDraw()
        label.layout(0, 0, width, label.measuredHeight)
        val line = label.layout
        val middle = label.totalPaddingLeft - label.scrollX + (line.getLineLeft(0) + line.getLineRight(0)) / 2
        assertEquals(width / 2f, middle, 1f)
    }

    @Test fun largeSystemLabelsFitInsideOpaqueAndTransparentBars() {
        val base = RuntimeEnvironment.getApplication()
        for (fontScale in listOf(1f, 2f)) for (color in listOf(Color.WHITE, Color.TRANSPARENT)) {
            val configuration = Configuration(base.resources.configuration).apply { this.fontScale = fontScale }
            val context = base.createConfigurationContext(configuration)
            val bar = TabBar(context)
            bar.setConfig(TabBarState(backgroundColor = color, list = listOf(
                TabBarItem(0, "home", "Home", ""), TabBarItem(1, "device", "Device", "")
            )))
            val density = context.resources.displayMetrics.density
            val height = bar.calculatedThicknessPx()
            if (fontScale == 1f) assertEquals((64 * density).toInt(), height)
            else assertTrue(height > (64 * density).toInt())
            val width = (360 * density).toInt()
            bar.measure(View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.EXACTLY),
                View.MeasureSpec.makeMeasureSpec(height, View.MeasureSpec.EXACTLY))
            bar.layout(0, 0, width, height)
            assertEquals(2, labels(bar).size)
            for (label in labels(bar)) {
                val bounds = Rect()
                label.getDrawingRect(bounds)
                bar.offsetDescendantRectToMyCoords(label, bounds)
                assertTrue(bounds.top >= 0 && bounds.bottom <= height)
                assertTrue(label.layout.getLineBottom(0) <= label.height)
            }
        }
    }
}
