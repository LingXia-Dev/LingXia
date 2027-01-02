package com.lingxia.lxapp

import android.content.ComponentName
import android.content.pm.ActivityInfo
import android.content.res.Configuration
import android.os.Bundle
import android.util.TypedValue
import androidx.appcompat.app.AppCompatActivity
import androidx.appcompat.app.AppCompatDelegate
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** The system is light throughout; the apps are not. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29], qualifiers = "notnight")
class LxAppSchemeTest {
    class Host : AppCompatActivity() {
        override fun onCreate(savedInstanceState: Bundle?) {
            setTheme(androidx.appcompat.R.style.Theme_AppCompat_DayNight)
            super.onCreate(savedInstanceState)
        }
    }

    private val context = RuntimeEnvironment.getApplication()

    @After
    fun forget() = LxApp.clearAppearance("app")

    @Test
    fun anAppIsInItsOwnSchemeAndTheSystemsBeforeOneIsApplied() {
        val system = context.resources.configuration
        assertFalse(LxApp.isDark("app", context))
        assertSame(system, LxApp.inSchemeOf("app", system))

        LxApp.applyAppearance("app", true)
        assertTrue(LxApp.isDark("app", context))
        assertFalse(LxApp.isDark("another", context))
        val page = LxApp.inSchemeOf("app", system)
        assertEquals(ActivityInfo.CONFIG_UI_MODE, system.diff(page))
        assertTrue(page.night)
        assertFalse("the system's own stays as it was", system.night)

        LxApp.applyAppearance("app", false)
        assertFalse(LxApp.inSchemeOf("app", page).night)
    }

    @Test
    fun anActivityWhoseResourcesWereReplacedIsDarkAgain() {
        shadowOf(context.packageManager).addOrUpdateActivity(ActivityInfo().apply {
            val host = ComponentName(context, Host::class.java)
            name = host.className
            packageName = host.packageName
            applicationInfo = context.applicationInfo
            configChanges = ActivityInfo.CONFIG_UI_MODE
        })
        val activity = Robolectric.buildActivity(Host::class.java).create().get()
        activity.delegate.localNightMode = AppCompatDelegate.MODE_NIGHT_YES
        assertTrue(activity.resources.configuration.night)

        @Suppress("DEPRECATION")
        activity.resources.updateConfiguration(activity.resources.configuration.inScheme(false), null)
        assertFalse(activity.resources.configuration.night)

        activity.restoreNightMode()
        assertTrue(activity.resources.configuration.night)
        val light = TypedValue()
        activity.theme.resolveAttribute(androidx.appcompat.R.attr.isLightTheme, light, true)
        assertEquals("the theme follows", 0, light.data)
    }

    private val Configuration.night
        get() = (uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
}
