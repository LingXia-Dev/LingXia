package com.lingxia.lxapp

import android.widget.FrameLayout
import com.lingxia.app.NativeApi
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], shadows = [LxAppCloseTest.Core::class], instrumentedPackages = ["com.lingxia.app"])
class LxAppCloseTest {
    @Implements(NativeApi::class)
    class Core {
        companion object {
            var answer = 0
            val reports = mutableListOf<String>()

            @JvmStatic
            @Implementation
            fun onLxAppClosed(appId: String, sessionId: Long): Int {
                reports.add("$appId $sessionId")
                return answer
            }
        }
    }

    @Test fun aLateCloseCannotReachTheReplacementPaneOrOverrideAStaleAnswer() {
        val activity = Robolectric.buildActivity(LxAppActivity::class.java).get()
        val pane = LxAppPane(activity, FrameLayout(activity))
        pane.appId = "guest"
        pane.currentSessionId = 7
        Core.answer = 2
        assertTrue(pane.notifyLxAppClosed(7))
        pane.appId = ""
        assertFalse(pane.notifyLxAppClosed(7))
        pane.appId = "guest"
        pane.currentSessionId = 8
        assertFalse(pane.notifyLxAppClosed(7))
        Core.answer = 0
        assertFalse(pane.notifyLxAppClosed(8))
        assertEquals(listOf("guest 7", "guest 8"), Core.reports)
    }
}
