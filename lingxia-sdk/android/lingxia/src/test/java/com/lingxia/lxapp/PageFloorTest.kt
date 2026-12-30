package com.lingxia.lxapp

import android.app.Activity
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.view.MotionEvent
import android.view.View
import android.widget.FrameLayout
import com.lingxia.app.NativeApi
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], shadows = [PageFloorTest.Core::class])
class PageFloorTest {
    /** The core's answers, by what it is asked for. */
    @Implements(NativeApi::class)
    class Core {
        companion object {
            var floors = mapOf<String, String>()

            @JvmStatic
            @Implementation
            fun floorOf(appId: String, shown: String): String = floors["$appId $shown"].orEmpty()
        }
    }

    private class Page(activity: Activity) : View(activity), WebPage {
        override fun getAppId() = "app"
        override fun getCurrentPath() = "pages/home"
        override fun getWebTag() = "app:pages/home#one#1"
        override fun allowsNativeComponentBridge() = false
        override fun pause() = Unit
        override fun personGoes() = Unit
        override fun resume() = Unit
        override fun stepBack() = 0
        override fun openInNewWindow(url: String) = Unit
        override fun download(url: String) = Unit
        override fun layFloor() = WebViews.layFloor(this, this)
        override var pullToRefreshCallback: ((MotionEvent) -> Boolean)? = null
        val floor get() = (background as ColorDrawable).color
    }

    @Test
    fun aWebPageLiesOnTheFloorTheCoreNamesAndFollowsIt() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val page = Page(activity)
        val root = FrameLayout(activity).apply { addView(FrameLayout(activity).apply { addView(page) }) }
        Core.floors = mapOf("app app:pages/home#one#1" to "#2e3544")
        page.layFloor()
        assertEquals(Color.parseColor("#2e3544"), page.floor)
        Core.floors = mapOf("app app:pages/home#one#1" to "#0f131a")
        page.visibility = View.GONE
        WebViews.layFloors(root)
        val fresh = Page(activity).apply { layFloor() }
        assertEquals(fresh.floor, page.floor)
        assertEquals(Color.parseColor("#0f131a"), page.floor)
    }

    @Test
    fun aFloatAsksForItsOwnFloor() {
        Core.floors = mapOf("app sheet-1" to "#2e3544")
        assertEquals(Color.parseColor("#2e3544"), NativeApi.floorColor("app", "sheet-1"))
        assertEquals(null, NativeApi.floorColor("app", "gone"))
    }
}
