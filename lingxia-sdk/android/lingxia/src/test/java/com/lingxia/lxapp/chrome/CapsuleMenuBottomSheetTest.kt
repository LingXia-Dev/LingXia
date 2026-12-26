package com.lingxia.lxapp.chrome

import android.view.ViewGroup
import androidx.activity.ComponentActivity
import com.lingxia.lxapp.LxAppInfo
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
class CapsuleMenuBottomSheetTest {
    @Test
    fun backClosesTheOpenMenuOnceAndOnlyInItsOwnWindow() {
        Robolectric.buildActivity(ComponentActivity::class.java).setup().use { controller ->
            Robolectric.buildActivity(ComponentActivity::class.java).setup().use { other ->
                val activity = controller.get()
                val decor = activity.window.decorView as ViewGroup
                val before = decor.childCount

                assertFalse(CapsuleMenuBottomSheet.handleBack(activity))
                CapsuleMenuBottomSheet.show(activity, "app", LxAppInfo("App", "1.0.0", "release", ""), "{}")
                assertEquals(before + 1, decor.childCount)

                assertFalse(CapsuleMenuBottomSheet.handleBack(other.get()))
                assertEquals(before + 1, decor.childCount)

                assertTrue(CapsuleMenuBottomSheet.handleBack(activity))
                assertEquals(before, decor.childCount)
                assertFalse(CapsuleMenuBottomSheet.handleBack(activity))
            }
        }
    }
}
