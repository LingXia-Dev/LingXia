package com.lingxia.lxapp.APIs

import android.view.Gravity
import android.widget.FrameLayout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** A window 2000 high, with a keyboard of 800 or without one. */
class FloatVerticalTest {
    private fun FloatVertical.top(windowHeight: Int): Int =
        if (gravity == Gravity.BOTTOM && height != FrameLayout.LayoutParams.MATCH_PARENT) {
            windowHeight - bottomMargin - height
        } else {
            topMargin
        }

    private fun at(position: SurfacePosition, height: Int?, keyboard: Int) =
        FloatVertical.of(position, height, 2000 - keyboard, keyboard, 40)

    @Test fun withoutAKeyboardADialogAndADrawerAreCentred() {
        for (position in listOf(SurfacePosition.CENTER, SurfacePosition.LEFT, SurfacePosition.RIGHT)) {
            assertEquals(500, at(position, 1000, 0).top(2000))
            assertEquals(0, at(position, 2000, 0).top(2000))
        }
    }

    @Test fun nothingOfADocumentLiesUnderTheKeyboard() {
        for (position in SurfacePosition.values()) {
            for (height in listOf(600, 1100)) {
                val top = at(position, height, 800).top(2000)
                assertTrue("$position $height starts at $top", top >= 0 && top + height <= 1200)
            }
            assertEquals("$position", 800, at(position, null, 800).bottomMargin)
        }
    }

    @Test fun aSheetStandsOnTheKeyboard() = assertEquals(600, at(SurfacePosition.BOTTOM, 600, 800).top(2000))
}
