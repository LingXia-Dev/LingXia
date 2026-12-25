package com.lingxia.lxapp.chrome

import android.view.View
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
    fun backClosesTheOpenPanelOnceAndOnlyInItsOwnWindow() {
        Robolectric.buildActivity(ComponentActivity::class.java).setup().use { controller ->
            Robolectric.buildActivity(ComponentActivity::class.java).setup().use { other ->
                val activity = controller.get()
                val anchor = View(activity)
                activity.setContentView(FrameLayout(activity).apply { addView(anchor) })
                val decor = activity.window.decorView as FrameLayout
                val before = decor.childCount
                var dismissals = 0

                assertFalse(TabBarOverflowSheet.handleBack(activity))
                TabBarOverflowSheet.show(
                    activity, "app", anchor, TabBarState(), listOf(0),
                    onPick = {}, onDismiss = { dismissals++ },
                )
                assertEquals(before + 1, decor.childCount)

                assertFalse(TabBarOverflowSheet.handleBack(other.get()))
                assertEquals(0, dismissals)

                assertTrue(TabBarOverflowSheet.handleBack(activity))
                assertEquals(before, decor.childCount)
                assertEquals(1, dismissals)
                assertFalse(TabBarOverflowSheet.handleBack(activity))
            }
        }
    }
}
