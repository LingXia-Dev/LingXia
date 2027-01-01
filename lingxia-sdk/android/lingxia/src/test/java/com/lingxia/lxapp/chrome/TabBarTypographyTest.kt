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

    @Test fun oneCapsuleTurnsWithItsSelectionAndKeepsItsFrameWhileTyping() {
        val bar = TabBar(RuntimeEnvironment.getApplication())
        val density = bar.resources.displayMetrics.density
        fun dp(value: Int) = (value * density).toInt()
        fun measure(width: Int, height: Int) {
            bar.measure(View.MeasureSpec.makeMeasureSpec(dp(width), View.MeasureSpec.EXACTLY),
                View.MeasureSpec.makeMeasureSpec(dp(height), View.MeasureSpec.EXACTLY))
            bar.layout(0, 0, bar.measuredWidth, bar.measuredHeight)
        }
        val state = TabBarState(backgroundColor = Color.TRANSPARENT, position = TabBarState.Position.LEFT,
            list = listOf(TabBarItem(0, "a", "First", "", badge = "3"), TabBarItem(1, "b", "Second", "")))
        bar.setTheme(TabBar.Theme(Color.WHITE, Color.GRAY, Color.BLUE, Color.BLACK, Color.BLACK))
        bar.setConfig(state, TabBarShape.FLOATING, 52)
        bar.setPadding(dp(8), dp(8), dp(8), dp(8))
        measure(88, 128)
        val strip = bar.getChildAt(0) as ViewGroup
        assertEquals(dp(8), strip.top)
        assertEquals(dp(8), bar.height - strip.bottom)
        val first = strip.getChildAt(0)
        val second = strip.getChildAt(1)
        assertTrue(first.width >= dp(48) && first.height >= dp(48))
        assertEquals("First, 3", first.contentDescription)
        assertEquals(first.id, second.accessibilityTraversalAfter)
        val start = bar.materialShape()!!
        assertEquals(dp(72).toFloat(), start[2], 1f)
        bar.setSelectedIndex(1, notifyListener = false)
        val end = bar.materialShape(kept = true)!!
        assertEquals(start[5], end[5], 0f)
        assertEquals(dp(52).toFloat(), end[6] - start[6], 1f)
        assertTrue(bar.setKeyboardUp(true))
        assertFalse(bar.setKeyboardUp(true))
        measure(88, 128)
        assertNull(bar.materialShape())
        assertEquals(View.INVISIBLE, strip.visibility)
        assertArrayEquals(end, bar.materialShape(kept = true)!!, 0f)
        bar.setKeyboardUp(false)
        bar.setConfig(state.copy(position = TabBarState.Position.BOTTOM), TabBarShape.FLOATING, 80)
        bar.setPadding(0, 0, 0, 0)
        measure(600, 64)
        assertSame(strip, bar.getChildAt(0))
        val lying = bar.materialShape()!!
        bar.setSelectedIndex(1, notifyListener = false)
        val moved = bar.materialShape(kept = true)!!
        assertEquals(lying[6], moved[6], 0f)
        assertEquals(dp(80).toFloat(), moved[5] - lying[5], 1f)
        val cell = strip.getChildAt(0)
        bar.visibility = View.GONE
        bar.setConfig(state.copy(position = TabBarState.Position.BOTTOM, selectedIndex = 1), TabBarShape.FLOATING, 72)
        measure(560, 64)
        assertSame(cell, strip.getChildAt(0))
        assertEquals(dp(72), cell.width)
        assertEquals(View.VISIBLE, bar.visibility)
        assertFalse(bar.solid)
        bar.setConfig(state.copy(backgroundColor = Color.WHITE, position = TabBarState.Position.BOTTOM), TabBarShape.FLOATING, 72)
        measure(560, 64)
        assertTrue(bar.solid)
        assertEquals("a solid plate slides its own selection", 5, bar.materialShape()!!.size)
        bar.setConfig(state.copy(backgroundColor = Color.WHITE, position = TabBarState.Position.BOTTOM), TabBarShape.STRIP)
        assertNull(bar.materialShape())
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
