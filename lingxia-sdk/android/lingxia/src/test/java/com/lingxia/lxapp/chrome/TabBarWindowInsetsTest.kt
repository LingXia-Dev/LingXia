package com.lingxia.lxapp.chrome

import android.app.Activity
import androidx.core.graphics.Insets
import androidx.core.view.WindowInsetsCompat
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
class TabBarWindowInsetsTest {
    /** What a window with no navigation bar hears while the keyboard is open. */
    @Suppress("DEPRECATION")
    private fun keyboard(): WindowInsetsCompat {
        val window = Robolectric.buildActivity(Activity::class.java).setup().get().window.decorView
        val insets = WindowInsetsCompat.Builder()
            .setSystemWindowInsets(Insets.of(0, 0, 0, 900))
            .setStableInsets(Insets.NONE)
            .build()
        return WindowInsetsCompat.toWindowInsetsCompat(insets.toWindowInsets()!!, window)
    }

    @Test
    @Config(sdk = [28], manifest = Config.NONE)
    fun theKeyboardIsNoGestureAreaBeforeAndroid10() {
        val keyboard = keyboard()
        assertEquals(900, keyboard.getInsets(WindowInsetsCompat.Type.mandatorySystemGestures()).bottom)
        assertEquals(0, TabBarInsets.contentBottomPx(keyboard))
        assertEquals(0, TabBarInsets.tappableBottomPx(keyboard))
    }
}
