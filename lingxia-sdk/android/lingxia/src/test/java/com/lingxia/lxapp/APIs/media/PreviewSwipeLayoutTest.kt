package com.lingxia.lxapp.APIs.media

import android.app.Activity
import android.content.Context
import android.view.MotionEvent
import android.view.View
import android.widget.FrameLayout
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class PreviewSwipeLayoutTest {
    /** Takes every touch, as a pager's page or a player's controls do. */
    private class Taker(
        context: Context,
        val claims: Boolean = false,
        val onTouch: () -> Unit = {},
    ) : View(context) {
        val seen = mutableListOf<Int>()
        override fun dispatchTouchEvent(event: MotionEvent): Boolean {
            seen += event.actionMasked
            onTouch()
            if (claims) parent.requestDisallowInterceptTouchEvent(true)
            return true
        }
    }

    private val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
    private lateinit var pager: Taker
    /** The fragment hides the player as soon as the pager moves. */
    private var hides = false

    private fun layout(controls: Taker, video: Boolean = true) = PreviewSwipeLayout(activity).also {
        pager = Taker(activity, onTouch = { if (hides) controls.visibility = View.INVISIBLE })
        it.pager = pager
        it.takesDrags = { video }
        for (child in listOf(pager, controls)) it.addView(child, FrameLayout.LayoutParams(1000, 600))
        it.measure(
            View.MeasureSpec.makeMeasureSpec(1000, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(600, View.MeasureSpec.EXACTLY),
        )
        it.layout(0, 0, 1000, 600)
    }

    private fun PreviewSwipeLayout.touch(vararg points: Pair<Float, Float>) {
        points.forEachIndexed { i, (x, y) ->
            val action = when (i) {
                0 -> MotionEvent.ACTION_DOWN
                points.lastIndex -> MotionEvent.ACTION_UP
                else -> MotionEvent.ACTION_MOVE
            }
            val event = MotionEvent.obtain(0L, i * 16L, action, x, y, 0)
            dispatchTouchEvent(event)
            event.recycle()
        }
    }

    private val sideways = arrayOf(800f to 300f, 600f to 310f, 400f to 310f, 400f to 310f)

    @Test
    fun aSidewaysDragOverTheVideoGoesToThePagerFromItsStart() {
        val controls = Taker(activity)
        layout(controls).touch(*sideways)
        assertEquals(
            listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE, MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP),
            pager.seen,
        )
        assertEquals(listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_CANCEL), controls.seen)
    }

    @Test
    fun theDragGoesOnWhenTheVideoHidesUnderTheFinger() {
        hides = true
        val controls = Taker(activity)
        layout(controls).touch(*sideways)
        assertEquals(View.INVISIBLE, controls.visibility)
        assertEquals(4, pager.seen.size)
        assertEquals(MotionEvent.ACTION_UP, pager.seen.last())
    }

    @Test
    fun tapsVerticalDragsAndClaimedDragsStayWithTheControls() {
        val vertical = arrayOf(500f to 100f, 510f to 300f, 510f to 500f, 510f to 500f)
        val tap = arrayOf(500f to 300f, 501f to 300f, 501f to 300f)
        for ((points, claims) in listOf(tap to false, vertical to false, sideways to true)) {
            val controls = Taker(activity, claims)
            layout(controls).touch(*points)
            assertEquals(emptyList<Int>(), pager.seen)
            assertEquals(points.size, controls.seen.size)
        }
    }

    @Test
    fun withoutSwipingTheControlsKeepADrag() {
        val controls = Taker(activity)
        layout(controls, video = false).touch(*sideways)
        assertEquals(emptyList<Int>(), pager.seen)
        assertEquals(4, controls.seen.size)
    }
}
