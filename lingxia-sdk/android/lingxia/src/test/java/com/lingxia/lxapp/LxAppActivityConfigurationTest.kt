package com.lingxia.lxapp

import android.content.Intent
import android.content.res.Configuration
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.TextView
import com.lingxia.app.CurrentLxApp
import com.lingxia.lxapp.chrome.NavigationBar
import com.lingxia.lxapp.chrome.TabBar
import com.lingxia.lxapp.chrome.TabBarItem
import com.lingxia.lxapp.chrome.TabBarState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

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
