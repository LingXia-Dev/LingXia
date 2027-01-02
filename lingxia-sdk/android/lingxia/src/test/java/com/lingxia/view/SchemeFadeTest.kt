package com.lingxia.view

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Rect
import android.graphics.drawable.BitmapDrawable
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.ViewGroup
import android.view.Window
import android.widget.ImageView
import com.lingxia.lxapp.SchemeFade
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements

/** The picture that hides a scheme change never outlives what it is a picture of. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29], shadows = [SchemeFadeTest.Copies::class])
class SchemeFadeTest {
    /** Window copies that answer when the test says so. */
    @Implements(PixelCopy::class)
    class Copies {
        companion object {
            val waiting = ArrayDeque<(Int) -> Unit>()

            @JvmStatic
            @Implementation
            fun request(
                source: Window, area: Rect, into: Bitmap,
                done: PixelCopy.OnPixelCopyFinishedListener, handler: Handler,
            ) {
                waiting.add(done::onPixelCopyFinished)
            }
        }
    }

    private val views = mutableListOf<GpuView>()
    private val applied = mutableListOf<String>()

    @Before
    fun load() {
        GpuNative.load()
        Copies.waiting.clear()
    }

    @After
    fun clear() {
        shadowOf(Looper.getMainLooper()).idle()
        views.forEach { it.dispose() }
    }

    @Test
    fun aPictureGoesOnceThePagesShowTheNewScheme() {
        val activity = activity()
        begin(activity, "dark")
        assertEquals("not before the picture is taken", emptyList<String>(), applied)
        copied()
        assertEquals(listOf("dark"), applied)
        val picture = activity.pictures.single()
        shadowOf(Looper.getMainLooper()).idle()
        assertEquals(emptyList<Bitmap>(), activity.pictures)
        assertTrue(picture.isRecycled)
    }

    @Test
    fun anAppSwitchTakesEveryPictureAway() {
        val activity = activity()
        begin(activity, "dark")
        copied()
        begin(activity, "light")
        copied()
        val pictures = activity.pictures
        assertEquals("the first is still fading", 2, pictures.size)
        begin(activity, "dark again")

        SchemeFade.cancel(activity)
        assertEquals(emptyList<Bitmap>(), activity.pictures)
        assertTrue(pictures.all { it.isRecycled })
        copied()
        assertEquals("the one under way never shows", emptyList<Bitmap>(), activity.pictures)
        assertEquals(listOf("dark", "light"), applied)
    }

    @Test
    fun aLaterChangeReplacesOneStillWaiting() {
        val activity = activity()
        begin(activity, "dark")
        begin(activity, "light")
        copied()
        copied()
        assertEquals(listOf("light"), applied)
        assertEquals(1, activity.pictures.size)
    }

    @Test
    fun aFailedCopyChangesTheSchemeAtOnceAndLeavesOtherActivitiesAlone() {
        val one = activity()
        val other = activity()
        begin(one, "one")
        begin(other, "other")
        copied(PixelCopy.ERROR_SOURCE_NO_DATA)
        copied()
        assertEquals(listOf("one", "other"), applied)
        assertEquals(emptyList<Bitmap>(), one.pictures)
        val picture = other.pictures.single()

        SchemeFade.cancel(one)
        assertFalse(picture.isRecycled)
        SchemeFade.cancel(other)
        assertEquals(emptyList<Bitmap>(), other.pictures)
        assertTrue(picture.isRecycled)
    }

    private fun begin(activity: Activity, name: String) = SchemeFade.begin(activity) { applied += name }

    private fun copied(result: Int = PixelCopy.SUCCESS) = Copies.waiting.removeFirst().invoke(result)

    private fun activity(): Activity {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        activity.setContentView(GpuView(activity, "", "test:fade:${views.size}", null).also { views += it })
        shadowOf(Looper.getMainLooper()).idle()
        return activity
    }

    private val Activity.pictures: List<Bitmap>
        get() {
            val column = findViewById<ViewGroup>(android.R.id.content)
            return (0 until column.childCount).map(column::getChildAt).filterIsInstance<ImageView>()
                .map { (it.drawable as BitmapDrawable).bitmap }
        }
}
