package com.lingxia.lxapp

import android.app.Activity
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.LooperMode
import org.robolectric.util.ReflectionHelpers
import java.time.Duration

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [21, 22, 31, 35])
@LooperMode(LooperMode.Mode.PAUSED)
class SplashOverlayTest {
    @Before
    fun freshProcess() {
        for (field in listOf("shownThisProcess", "homeReadySeen", "launchResolved",
            "launchFaceMarked", "placeholderActive")) {
            ReflectionHelpers.setStaticField(SplashOverlay::class.java, field, false)
        }
        ReflectionHelpers.setStaticField(SplashOverlay::class.java, "launchBackground", null)
        ReflectionHelpers.setStaticField(SplashOverlay::class.java, "launchArt", null)
        ReflectionHelpers.setStaticField(SplashOverlay::class.java, "firstDrawHolds", 0)
        ReflectionHelpers.setStaticField(SplashOverlay::class.java, "deadline", -1L)
        ReflectionHelpers.setStaticField(SplashOverlay::class.java, "overlay", null)
        LxApp.homeAppId = "home"
    }

    @After
    fun closeHome() {
        LxApp.homeAppId = null
    }

    @Test
    fun unconfiguredLaunchHoldsBothActivitiesUntilHomeIsReadyWithoutAnExtraDelay() {
        val bootstrap = Robolectric.buildActivity(Activity::class.java).setup()
        val home = Robolectric.buildActivity(Activity::class.java).setup()
        try {
            home.get().setContentView(FrameLayout(home.get()))
            assertNull(SplashOverlay.backgroundColor(bootstrap.get()))
            assertFalse(SplashOverlay.attachBootstrap(bootstrap.get()))
            SplashOverlay.attachIfNeeded(home.get(), "home")
            assertTrue(content(bootstrap.get()).viewTreeObserver.dispatchOnPreDraw())
            assertTrue(content(home.get()).viewTreeObserver.dispatchOnPreDraw())
            assertFalse(SplashOverlay.coverOnScreen())
            assertTrue(SplashOverlay.launchActive())
            SplashOverlay.markLaunchFace(bootstrap.get())
            assertFalse(ReflectionHelpers.getStaticField<Boolean>(
                SplashOverlay::class.java, "launchFaceMarked"))

            SplashOverlay.notifyHomeReady()
            assertFalse(SplashOverlay.launchActive())
            // No clock advance: unconfigured launches do not inherit the 600ms hold.
            assertFalse(content(bootstrap.get()).viewTreeObserver.dispatchOnPreDraw())
            assertFalse(content(home.get()).viewTreeObserver.dispatchOnPreDraw())
        } finally {
            home.pause().stop().destroy()
            bootstrap.pause().stop().destroy()
        }
    }

    @Test
    fun openingHomeFromTheHostsOwnScreenDoesNotHoldItsDraw() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup()
        try {
            SplashOverlay.attachIfNeeded(activity.get(), "home")
            assertFalse(SplashOverlay.launchActive())
            assertFalse(content(activity.get()).viewTreeObserver.dispatchOnPreDraw())
        } finally {
            activity.pause().stop().destroy()
        }
    }

    @Test
    fun aStalledLaunchReleasesAtTheDeadlineEvenWithoutAnotherDraw() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup()
        try {
            SplashOverlay.attachBootstrap(activity.get())
            SplashOverlay.attachIfNeeded(activity.get(), "home")
            assertTrue(content(activity.get()).viewTreeObserver.dispatchOnPreDraw())
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(6_000))
            assertFalse(SplashOverlay.launchActive())
            assertFalse(ReflectionHelpers.getStaticField<Boolean>(
                SplashOverlay::class.java, "placeholderActive"))
            assertFalse(content(activity.get()).viewTreeObserver.dispatchOnPreDraw())
        } finally {
            activity.pause().stop().destroy()
        }
    }

    @Test
    fun anUnconfiguredLaunchPreservesTheHostWindowBackground() {
        for (color in listOf(Color.WHITE, Color.BLACK)) {
            val activity = Robolectric.buildActivity(Activity::class.java).setup()
            try {
                val background = ColorDrawable(color)
                activity.get().window.setBackgroundDrawable(background)
                SplashOverlay.attachBootstrap(activity.get())
                assertSame(background, activity.get().window.decorView.background)
                assertTrue(content(activity.get()).viewTreeObserver.dispatchOnPreDraw())
            } finally {
                activity.pause().stop().destroy()
            }
        }
    }

    @Test
    fun detachingTheContentReleasesItsLaunchHold() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().visible()
        try {
            SplashOverlay.attachBootstrap(activity.get())
            SplashOverlay.attachIfNeeded(activity.get(), "home")
            val content = content(activity.get())
            assertTrue(SplashOverlay.launchActive())
            (content.parent as ViewGroup).removeView(content)
            assertFalse(SplashOverlay.launchActive())
            assertFalse(ReflectionHelpers.getStaticField<Boolean>(
                SplashOverlay::class.java, "placeholderActive"))
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(6_000))
            assertEquals(0, ReflectionHelpers.getStaticField<Int>(
                SplashOverlay::class.java, "firstDrawHolds"))
        } finally {
            activity.pause().stop().destroy()
        }
    }

    @Test
    fun launchLinkKeepsTheStartingWindowUntilTheGuestDraws() {
        val bootstrap = Robolectric.buildActivity(Activity::class.java).setup()
        val guest = Robolectric.buildActivity(Activity::class.java).setup()
        try {
            SplashOverlay.attachBootstrap(bootstrap.get())
            SplashOverlay.attachIfNeeded(guest.get(), "guest")
            assertTrue(content(guest.get()).viewTreeObserver.dispatchOnPreDraw())
            SplashOverlay.notifyHomeReady()
            assertFalse(content(guest.get()).viewTreeObserver.dispatchOnPreDraw())
        } finally {
            guest.pause().stop().destroy()
            bootstrap.pause().stop().destroy()
        }
    }

    @Test
    fun warmAndNonHomeActivitiesAreNotHeld() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup()
        try {
            SplashOverlay.attachIfNeeded(activity.get(), "guest")
            assertFalse(content(activity.get()).viewTreeObserver.dispatchOnPreDraw())
            SplashOverlay.notifyHomeReady()
            SplashOverlay.attachBootstrap(activity.get())
            SplashOverlay.attachIfNeeded(activity.get(), "home")
            assertFalse(content(activity.get()).viewTreeObserver.dispatchOnPreDraw())
        } finally {
            activity.pause().stop().destroy()
        }
    }

    @Test
    fun aTurnWhileTheCoverIsUpChoosesAgain() {
        val context = org.robolectric.RuntimeEnvironment.getApplication()
        shadowOf(context.packageManager)
            .setApplicationIcon(context.packageName, ColorDrawable(Color.RED))
        val art = LaunchArt(context, 0, android.R.drawable.ic_delete, 0)
        val view = LaunchFaceView(context, art)
        fun turn(width: Int, height: Int) {
            view.measure(
                View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.EXACTLY),
                View.MeasureSpec.makeMeasureSpec(height, View.MeasureSpec.EXACTLY)
            )
            view.layout(0, 0, width, height)
        }
        turn(1000, 600)
        assertEquals(android.widget.ImageView.ScaleType.CENTER_CROP, view.scaleType)
        turn(600, 1000)
        assertEquals(android.widget.ImageView.ScaleType.CENTER, view.scaleType)
        val side = Math.round(96 * context.resources.displayMetrics.density)
        assertEquals(side, view.drawable.intrinsicWidth)
        turn(1000, 600)
        assertEquals(android.widget.ImageView.ScaleType.CENTER_CROP, view.scaleType)
    }

    private fun withArt(): LaunchArt {
        val context = org.robolectric.RuntimeEnvironment.getApplication()
        // Robolectric's upright window shows the icon.
        shadowOf(context.packageManager)
            .setApplicationIcon(context.packageName, ColorDrawable(Color.RED))
        val art = LaunchArt(context, 0, android.R.drawable.ic_delete, 0)
        ReflectionHelpers.setStaticField(SplashOverlay::class.java, "launchResolved", true)
        ReflectionHelpers.setStaticField(SplashOverlay::class.java, "launchBackground", Color.BLACK)
        ReflectionHelpers.setStaticField(SplashOverlay::class.java, "launchArt", art)
        return art
    }

    private fun faceView(view: View): LaunchFaceView? = when (view) {
        is LaunchFaceView -> view
        is ViewGroup -> (0 until view.childCount).firstNotNullOfOrNull { faceView(view.getChildAt(it)) }
        else -> null
    }

    @Test
    fun bothActivitiesShareOneDeadlineAndTheLaunchKeepsNoPicture() {
        withArt()
        val bootstrap = Robolectric.buildActivity(Activity::class.java).setup().visible()
        val home = Robolectric.buildActivity(Activity::class.java).setup().visible()
        try {
            assertTrue(SplashOverlay.attachBootstrap(bootstrap.get()))
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(4_000))
            SplashOverlay.attachIfNeeded(home.get(), "home")
            assertTrue(SplashOverlay.coverOnScreen())
            val kept = faceView(bootstrap.get().window.decorView)!!
            assertNotNull(kept.drawable)
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(2_500))
            assertFalse(SplashOverlay.coverOnScreen())
            assertNull(kept.drawable)
            assertNull(ReflectionHelpers.getStaticField<Any?>(
                SplashOverlay::class.java, "launchArt"))
        } finally {
            home.pause().stop().destroy()
            bootstrap.pause().stop().destroy()
        }
    }

    @Test
    fun lateHomeGetsTimeToDrawBeforeTheWatchdogLiftsTheCover() {
        withArt()
        val activity = Robolectric.buildActivity(Activity::class.java).setup().visible()
        val clock = shadowOf(Looper.getMainLooper())
        try {
            SplashOverlay.attachBootstrap(activity.get())
            clock.idleFor(Duration.ofMillis(8_000))
            SplashOverlay.attachIfNeeded(activity.get(), "home")
            var lifting = false
            assertTrue(SplashOverlay.doOnCoverGone { lifting = true })
            clock.idleFor(Duration.ofMillis(1_499))
            assertFalse(lifting)
            clock.idleFor(Duration.ofMillis(1))
            assertTrue(lifting)
            clock.idleFor(Duration.ofMillis(500))
            assertFalse(SplashOverlay.coverOnScreen())
        } finally {
            activity.pause().stop().destroy()
        }
    }

    @Test
    fun theBootstrapFrameLiesUnderTheSystemBarsAsHomeDoes() {
        withArt()
        val controller = Robolectric.buildActivity(androidx.appcompat.app.AppCompatActivity::class.java)
        controller.get().setTheme(androidx.appcompat.R.style.Theme_AppCompat_DayNight_NoActionBar)
        val activity = controller.setup().get()
        try {
            SplashOverlay.attachBootstrap(activity)
            if (android.os.Build.VERSION.SDK_INT < 30) {
                @Suppress("DEPRECATION")
                assertTrue(activity.window.decorView.systemUiVisibility and
                    View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN != 0)
            }
            if (android.os.Build.VERSION.SDK_INT < 35) {
                assertEquals(Color.TRANSPARENT, activity.window.statusBarColor)
                assertEquals(Color.TRANSPARENT, activity.window.navigationBarColor)
            }
        } finally {
            controller.pause().stop().destroy()
        }
    }

    @Test
    fun barIconsSuitTheLaunchFaceUntilItLifts() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val generated = object : android.content.ContextWrapper(app) {
            @Suppress("DEPRECATION")
            private val values = object : android.content.res.Resources(
                app.assets, app.resources.displayMetrics, app.resources.configuration
            ) {
                override fun getIdentifier(name: String, type: String?, pkg: String?) =
                    if (name == "lingxia_splash_light_bars") 1 else 0
                override fun getBoolean(id: Int) = true
            }
            override fun getResources() = values
        }
        assertNull(SplashOverlay.lightBars(generated))
        withArt()
        assertEquals(true, SplashOverlay.lightBars(generated))
        val home = Robolectric.buildActivity(Activity::class.java).setup().visible()
        try {
            SplashOverlay.attachIfNeeded(home.get(), "home")
            assertEquals(true, SplashOverlay.lightBars(generated))
            var atLift: Boolean? = true
            assertTrue(SplashOverlay.doOnCoverGone { atLift = SplashOverlay.lightBars(generated) })
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(7_000))
            assertNull(atLift)
        } finally {
            home.pause().stop().destroy()
        }
    }

    private fun content(activity: Activity): View = activity.findViewById(android.R.id.content)
}
