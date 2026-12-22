package com.lingxia.dialogoperator

import android.app.UiAutomation
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent

/** A finger tap: DocumentsUI routes input by tool type and ignores a tap of unknown tool. */
object Input {
    fun tap(ui: UiAutomation, x: Float, y: Float): Boolean {
        val properties = arrayOf(MotionEvent.PointerProperties().apply {
            id = 0
            toolType = MotionEvent.TOOL_TYPE_FINGER
        })
        val coords = arrayOf(MotionEvent.PointerCoords().apply {
            this.x = x
            this.y = y
            pressure = 1f
            size = 1f
        })
        val downTime = SystemClock.uptimeMillis()
        val down = MotionEvent.obtain(
            downTime, downTime, MotionEvent.ACTION_DOWN, 1, properties, coords,
            0, 0, 1f, 1f, -1, 0, InputDevice.SOURCE_TOUCHSCREEN, 0,
        )
        val pressed = ui.injectInputEvent(down, true)
        down.recycle()
        SystemClock.sleep(50)
        val up = MotionEvent.obtain(
            downTime, SystemClock.uptimeMillis(), MotionEvent.ACTION_UP, 1, properties, coords,
            0, 0, 1f, 1f, -1, 0, InputDevice.SOURCE_TOUCHSCREEN, 0,
        )
        val released = ui.injectInputEvent(up, true)
        up.recycle()
        return pressed && released
    }
}
