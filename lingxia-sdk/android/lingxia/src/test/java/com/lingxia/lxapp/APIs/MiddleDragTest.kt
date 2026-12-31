package com.lingxia.lxapp.APIs

import android.view.InputDevice
import android.view.MotionEvent
import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31])
class MiddleDragTest {
    @Test fun windowGetsMouseCoordinatesAndTheButtonUntilUp() {
        val actions = mutableListOf<Int>()
        val buttons = mutableListOf<Int>()
        val xs = mutableListOf<Float>()
        LxAppGesture.middleDrag(JSONArray("[[1,2,0],[3,4,0]]"), Triple(10f, 20f, 2f)) { event ->
            try {
                assertEquals(InputDevice.SOURCE_MOUSE, event.source)
                assertEquals(MotionEvent.TOOL_TYPE_MOUSE, event.getToolType(0))
                actions.add(event.actionMasked)
                buttons.add(event.buttonState)
                xs.add(event.x)
            } finally {
                event.recycle()
            }
        }
        assertEquals(listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP), actions)
        assertEquals(listOf(MotionEvent.BUTTON_TERTIARY, MotionEvent.BUTTON_TERTIARY, 0), buttons)
        assertEquals(listOf(12f, 16f, 16f), xs)
    }
}
