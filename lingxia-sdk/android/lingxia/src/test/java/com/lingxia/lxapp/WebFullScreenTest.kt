package com.lingxia.lxapp

import android.app.Activity
import android.content.pm.ActivityInfo
import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf

@RunWith(RobolectricTestRunner::class)
class WebFullScreenTest {
    private val controller = Robolectric.buildActivity(Activity::class.java).setup()
    private val activity: Activity = controller.get()
    private val decor = activity.window.decorView as ViewGroup
    private val host = FrameLayout(activity)

    // As in the app: a page's own context knows no activity.
    private val page = View(RuntimeEnvironment.getApplication())
    private val video = View(activity)
    private var ends = 0

    @Before
    fun attach() {
        activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        activity.setContentView(host)
        host.addView(page)
        shadowOf(Looper.getMainLooper()).idle()
    }

    @After
    fun close() {
        WebFullScreen.end()
        controller.pause().stop().destroy()
    }

    private fun show(content: View = video) = WebFullScreen.show(page, content) { ends++ }

    @Test
    fun itLiesOverTheWindowAndTurnsWithThePhone() {
        assertTrue(show())
        assertSame(decor.getChildAt(decor.childCount - 1), video.parent)
        assertEquals(ActivityInfo.SCREEN_ORIENTATION_FULL_USER, activity.requestedOrientation)
        assertEquals(0, ends)
    }

    @Test
    fun theEndGivesTheWindowBackAndIsToldOnce() {
        val before = decor.childCount
        show()
        assertTrue(WebFullScreen.end())
        assertFalse(WebFullScreen.end())
        WebViews.endFullScreen(page)
        assertNull(video.parent)
        assertEquals(before, decor.childCount)
        assertEquals(ActivityInfo.SCREEN_ORIENTATION_PORTRAIT, activity.requestedOrientation)
        assertEquals(1, ends)
    }

    @Test
    fun itEndsWithItsPage() {
        show()
        host.removeView(page)
        shadowOf(Looper.getMainLooper()).idle()
        assertNull(video.parent)
        assertEquals(1, ends)
    }

    @Test
    fun anotherPageDoesNotEndIt() {
        show()
        WebViews.endFullScreen(View(activity))
        assertEquals(0, ends)
    }

    @Test
    fun theNextOneTakesItsPlace() {
        show()
        val next = View(activity)
        assertTrue(show(next))
        assertNull(video.parent)
        assertEquals(1, ends)
        WebFullScreen.end()
        assertEquals(ActivityInfo.SCREEN_ORIENTATION_PORTRAIT, activity.requestedOrientation)
        assertEquals(2, ends)
    }

    @Test
    fun aPageNotOnTheScreenShowsNothing() {
        host.removeView(page)
        assertFalse(show())
        assertNull(video.parent)
        assertEquals(0, ends)
    }
}
