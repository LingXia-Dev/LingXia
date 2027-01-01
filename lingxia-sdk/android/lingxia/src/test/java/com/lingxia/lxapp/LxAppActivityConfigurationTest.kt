package com.lingxia.lxapp

import android.content.Intent
import android.content.res.Configuration
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.TextView
import com.lingxia.app.CurrentLxApp
import com.lingxia.app.NativeApi
import com.lingxia.lxapp.chrome.NavigationBar
import com.lingxia.lxapp.chrome.TabBar
import com.lingxia.lxapp.chrome.TabBarItem
import com.lingxia.lxapp.chrome.TabBarState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.util.ReflectionHelpers

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class LxAppActivityConfigurationTest {
    @Test
    fun onlyRecreationFollowsTheLiveStackInsteadOfTheLaunchIntent() {
        val launch = Intent().putExtra(LxAppActivity.EXTRA_APP_ID, "first")
            .putExtra(LxAppActivity.EXTRA_PATH, "index")
            .putExtra(LxAppActivity.EXTRA_SESSION_ID, 2L)
        val front = CurrentLxApp("second", "detail", 7L)
        assertEquals(front, activityEntry(launch, true, front) { error("launch session is irrelevant") })
        assertEquals(CurrentLxApp("first", "index", 5L), activityEntry(launch, false, front) { 5L })
        assertNull(activityEntry(launch, true, null) { 0L })
    }

    @Implements(NativeApi::class)
    class Viewport {
        companion object {
            val widths = mutableListOf<Double>()

            @JvmStatic
            @Implementation
            fun setSurfaceViewport(appId: String, width: Double, height: Double): Boolean = widths.add(width)
        }
    }

    @Test
    @Config(qualifiers = "mdpi", shadows = [Viewport::class], instrumentedPackages = ["com.lingxia.app"])
    fun aWebViewAndItsDetailReportTheSameMainWidth() {
        val activity = Robolectric.buildActivity(LxAppActivity::class.java).get()
        val root = FrameLayout(activity)
        ReflectionHelpers.setField(activity, "rootContainer", FrameLayout(activity))
        val pane = LxAppPane(activity, root)
        pane.appId = "main"
        pane.webViewContainer = FrameLayout(activity)
        root.layout(0, 0, 640, 480)
        for (left in listOf(88, 0)) {
            pane.webViewContainer.layout(left, 0, 640, 480)
            pane.reportSurfaceWidthIfNeeded()
        }
        assertEquals(listOf(640.0), Viewport.widths)
    }

    @Test
    fun aRaisedPageHoldsTouchesWithoutBecomingAButton() {
        val activity = Robolectric.buildActivity(LxAppActivity::class.java).get()
        val pane = LxAppPane(activity, FrameLayout(activity))
        pane.webViewContainer = FrameLayout(activity)
        val down = MotionEvent.obtain(0, 0, MotionEvent.ACTION_DOWN, 1f, 1f, 0)
        for (up in listOf(true, false)) {
            pane.raiseGpuPage(up)
            assertEquals(up, pane.webViewContainer.dispatchTouchEvent(down))
            assertFalse(pane.webViewContainer.isClickable)
        }
        down.recycle()
    }

    @Test
    fun unchangedTabDeclarationTakesNewSystemTextAndDisplaySizes() {
        val base = RuntimeEnvironment.getApplication().resources.configuration
        val context = RuntimeEnvironment.getApplication().createConfigurationContext(Configuration(base))
        val state = TabBarState(list = listOf(TabBarItem(0, "index", "Index", "")))
        val bar = TabBar(context).apply { setConfig(state) }
        fun label(view: View): TextView? = when (view) {
            is TextView -> view
            is ViewGroup -> (0 until view.childCount).firstNotNullOfOrNull { label(view.getChildAt(it)) }
            else -> null
        }
        val original = label(bar)!!.textSize
        val next = Configuration(base).apply {
            fontScale = 1.5f
            densityDpi *= 2
        }
        @Suppress("DEPRECATION")
        context.resources.updateConfiguration(next, null)
        bar.invalidateLayout()
        bar.setConfig(state)
        val fresh = TabBar(context).apply { setConfig(state) }
        assertTrue(label(bar)!!.textSize > original)
        assertEquals(label(fresh)!!.textSize, label(bar)!!.textSize, 0f)
        assertEquals(fresh.getChildAt(0).layoutParams.height, bar.getChildAt(0).layoutParams.height)
    }

    @Test
    fun theNavigationBarFollowsAStatusBarHeightThatArrivesLate() {
        val bar = NavigationBar(RuntimeEnvironment.getApplication())
        bar.layoutParams = FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0)
        val content = bar.getCalculatedContentHeightPx()
        for (statusInset in listOf(96, 48)) {
            bar.fitStatusInset(statusInset)
            assertEquals(statusInset, bar.paddingTop)
            assertEquals(content + statusInset, bar.layoutParams.height)
        }
    }
}
