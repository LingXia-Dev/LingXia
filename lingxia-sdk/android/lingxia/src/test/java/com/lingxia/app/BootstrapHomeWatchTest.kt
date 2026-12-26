package com.lingxia.app

import android.os.Looper
import androidx.appcompat.app.AppCompatActivity
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.controller.ActivityController
import org.robolectric.annotation.Config
import org.robolectric.annotation.LooperMode
import java.time.Duration

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
@LooperMode(LooperMode.Mode.PAUSED)
class BootstrapHomeWatchTest {
    class Bootstrap : AppCompatActivity() {
        override fun onCreate(savedInstanceState: android.os.Bundle?) {
            setTheme(androidx.appcompat.R.style.Theme_AppCompat)
            super.onCreate(savedInstanceState)
        }
    }

    private lateinit var bootstrap: ActivityController<Bootstrap>
    private var homePresent = false
    private var pendingMs = 0L
    private var reopened = 0

    @Before
    fun coldStart() {
        bootstrap = Robolectric.buildActivity(Bootstrap::class.java).setup()
        bootstrap.get().lifecycle.addObserver(
            BootstrapHomeWatch({ homePresent }, { pendingMs }, { reopened += 1 })
        )
    }

    @After
    fun tearDown() {
        bootstrap.close()
    }

    private fun pass(ms: Long) = shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(ms))

    @Test
    fun homeThatOpensIsLeftAlone() {
        bootstrap.pause()
        homePresent = true
        bootstrap.stop()
        pass(60_000)
        assertEquals(0, reopened)
    }

    @Test
    fun aStartLostBehindTheLockScreenIsMadeAgainOnUnlock() {
        bootstrap.pause().stop()
        pass(60_000)
        assertEquals("nothing opens while the app is not in front", 0, reopened)
        bootstrap.start().resume()
        assertEquals(1, reopened)
    }

    @Test
    fun aStartLostInFrontIsMadeAgainUntilHomeIsThere() {
        pass(4_900)
        assertEquals("the first start still has its time", 0, reopened)
        pass(200)
        assertEquals(1, reopened)
        pass(5_000)
        assertEquals(2, reopened)
        homePresent = true
        pass(60_000)
        assertEquals(2, reopened)
    }

    @Test
    fun aStartUnderWayIsNotOvertaken() {
        bootstrap.pause().stop()
        pass(60_000)
        pendingMs = 3_000
        bootstrap.start().resume()
        pass(2_900)
        assertEquals(0, reopened)
        pendingMs = 0
        pass(200)
        assertEquals(1, reopened)
    }

    @Test
    fun aHomeThatFailsAtOnceIsNotReopenedInATightLoop() {
        bootstrap.pause().stop()
        pass(60_000)
        repeat(5) {
            bootstrap.start().resume()
            pass(100)
            bootstrap.pause().stop()
        }
        assertEquals(1, reopened)
    }
}
