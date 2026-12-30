package com.lingxia.lxapp.chrome

import android.graphics.Color
import android.view.View
import android.widget.TextView
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 35], manifest = Config.NONE)
class TabBarOverflowSheetTest {
    @Test
    fun openPanelTakesTheSameAccentAsAFreshPanel() {
        Robolectric.buildActivity(ComponentActivity::class.java).setup().use { controller ->
            val activity = controller.get()
            val anchor = View(activity)
            activity.setContentView(anchor)
            val initial = TabBarState(selectedColor = Color.RED, list = listOf(TabBarItem(0, "a", "Alpha", "")))
            val changed = initial.copy(selectedColor = Color.BLUE)
            fun label(): TextView {
                val found = arrayListOf<View>()
                activity.window.decorView.findViewsWithText(found, "Alpha", View.FIND_VIEWS_WITH_TEXT)
                return found.single() as TextView
            }
            fun show(state: TabBarState) {
                TabBarOverflowSheet.show(activity, "app", anchor, state, listOf(0), onPick = {}, onDismiss = {})
            }
            show(initial)
            val live = label()
            assertEquals(Color.RED, live.currentTextColor)
            TabBarOverflowSheet.refresh(anchor, changed, listOf(0))
            assertSame(live, label())
            TabBarOverflowSheet.dismiss(anchor)
            show(changed)
            assertEquals(label().currentTextColor, live.currentTextColor)
            TabBarOverflowSheet.dismiss(anchor)
        }
    }

    @Test
    fun backClosesTheOpenPanelOnceAndOnlyInItsOwnWindow() {
        Robolectric.buildActivity(ComponentActivity::class.java).setup().use { controller ->
            Robolectric.buildActivity(ComponentActivity::class.java).setup().use { other ->
                val activity = controller.get()
                val anchor = View(activity)
                activity.setContentView(FrameLayout(activity).apply { addView(anchor) })
                val decor = activity.window.decorView as FrameLayout
                val before = decor.childCount
                var page = anchor
                while (page.parent !== decor) page = page.parent as View
                page.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_YES
                var dismissals = 0

                assertFalse(TabBarOverflowSheet.handleBack(activity))
                TabBarOverflowSheet.show(
                    activity, "app", anchor, TabBarState(), listOf(0),
                    onPick = {}, onDismiss = { dismissals++ },
                )
                assertEquals(before + 1, decor.childCount)
                assertEquals(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS, page.importantForAccessibility)
                assertEquals(View.IMPORTANT_FOR_ACCESSIBILITY_NO, decor.getChildAt(before).importantForAccessibility)

                assertFalse(TabBarOverflowSheet.handleBack(other.get()))
                assertEquals(0, dismissals)

                assertTrue(TabBarOverflowSheet.handleBack(activity))
                assertEquals(before, decor.childCount)
                assertEquals(View.IMPORTANT_FOR_ACCESSIBILITY_YES, page.importantForAccessibility)
                assertEquals(1, dismissals)
                assertFalse(TabBarOverflowSheet.handleBack(activity))
            }
        }
    }
}
