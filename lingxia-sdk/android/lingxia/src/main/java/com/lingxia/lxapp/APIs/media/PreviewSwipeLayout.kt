package com.lingxia.lxapp.APIs.media

import android.content.Context
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import com.lingxia.lxapp.CoverLayout
import kotlin.math.abs

/**
 * Hands a sideways drag to [pager] when it starts on a view covering it. The preview's one
 * player lies over the pager, not in a page, and its controls take every touch, so a video
 * could not be swiped away. Taps stay with the controls, and so does a drag they claim
 * (`requestDisallowInterceptTouchEvent`), as the seek bar does.
 */
internal class PreviewSwipeLayout(context: Context) : CoverLayout(context) {
    var pager: View? = null

    /** Whether a drag that starts now is for the pager. Off a video the pager has it already. */
    var takesDrags: () -> Boolean = { false }

    private val slop = ViewConfiguration.get(context).scaledPagingTouchSlop
    private var down: MotionEvent? = null
    private var dragging = false

    override fun onInterceptTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                forget()
                if (takesDrags()) down = MotionEvent.obtain(event)
            }
            // A second finger is no swipe.
            MotionEvent.ACTION_POINTER_DOWN,
            MotionEvent.ACTION_UP,
            MotionEvent.ACTION_CANCEL -> forget()
            MotionEvent.ACTION_MOVE -> {
                val start = down ?: return false
                val dx = abs(event.x - start.x)
                if (dx > slop && dx > abs(event.y - start.y)) {
                    dragging = true
                    pager?.dispatchTouchEvent(start)
                    pager?.dispatchTouchEvent(event)
                    return true
                }
            }
        }
        return false
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (!dragging) return super.onTouchEvent(event)
        pager?.dispatchTouchEvent(event)
        if (event.actionMasked == MotionEvent.ACTION_UP ||
            event.actionMasked == MotionEvent.ACTION_CANCEL
        ) forget()
        return true
    }

    override fun onDetachedFromWindow() {
        forget()
        super.onDetachedFromWindow()
    }

    private fun forget() {
        down?.recycle()
        down = null
        dragging = false
    }
}
