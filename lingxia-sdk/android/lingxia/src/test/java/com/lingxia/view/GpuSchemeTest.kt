package com.lingxia.view

import android.app.Activity
import android.content.res.Configuration
import android.os.Looper
import android.view.ViewGroup
import android.widget.FrameLayout
import com.lingxia.app.Lingxia
import com.lingxia.app.NativeApi
import com.lingxia.lxapp.GpuOverlays
import com.lingxia.lxapp.GpuPage
import com.lingxia.lxapp.LxApp
import com.lingxia.lxapp.LxAppActivity
import com.lingxia.lxapp.LxAppPane
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.util.ReflectionHelpers
import org.robolectric.util.ReflectionHelpers.ClassParameter.from

/** What a GPU page reports as its scheme, wherever it shows; the system is light throughout. */
@RunWith(RobolectricTestRunner::class)
@Config(
    sdk = [29],
    qualifiers = "notnight",
    shadows = [GpuSchemeTest.Core::class],
    // Their native methods do nothing here.
    instrumentedPackages = ["com.lingxia.app", "com.lingxia.lxapp"],
)
class GpuSchemeTest {
    @Implements(NativeApi::class)
    class Core {
        companion object {
            @JvmStatic @Implementation fun themeRole(appId: String, role: String, dark: Boolean) = ""
            @JvmStatic @Implementation fun floorOf(appId: String, shown: String) = ""
        }
    }

    private val context = RuntimeEnvironment.getApplication()
    private val views = mutableListOf<GpuView>()

    @Before
    fun load() {
        GpuNative.load()
        ReflectionHelpers.setStaticField(Lingxia::class.java, "appContext", context)
    }

    @After
    fun clear() {
        GpuOverlays.close(OVERLAY)
        idle()
        views.forEach { it.dispose() }
        present(null)
        listOf("main", "other").forEach(LxApp::clearAppearance)
        ReflectionHelpers.setStaticField(Lingxia::class.java, "appContext", null)
    }

    @Test
    fun aPageIsInItsAppsSchemeFromTheTreeItJoinsOn() {
        LxApp.applyAppearance("other", true)
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val holder = FrameLayout(activity)
        activity.setContentView(holder)
        val page = page("other")
        holder.addView(page)
        assertEquals("before it is resumed or staged", true, page.dark)

        holder.dispatchConfigurationChanged(Configuration(activity.resources.configuration).apply { fontScale = 1.5f })
        assertEquals("a light activity's change", true, page.dark)
    }

    @Test
    fun aPageBesideTheMainAppFollowsItsOwnAppLive() {
        val activity = activity("main")
        present(activity)
        LxApp.applyAppearance("main", false)
        val page = page("other")
        (activity.window.decorView as ViewGroup).addView(FrameLayout(activity).apply { addView(page) })

        LxApp.applyAppearance("other", true)
        assertEquals(true, page.dark)
        assertEquals("the activity stays the main app's", false, activity.resources.configuration.dark)

        LxApp.applyAppearance("other", false)
        LxApp.applyAppearance("main", true)
        assertEquals(false, page.dark)
        assertEquals(true, activity.resources.configuration.dark)
    }

    @Test
    fun theActivityTakesTheSchemeOfTheAppItSwitchesTo() {
        val activity = activity("main")
        present(activity)
        LxApp.applyAppearance("main", true)
        LxApp.applyAppearance("other", false)
        assertEquals(true, activity.resources.configuration.dark)

        activity.openLxApp("other", 2)
        assertEquals(false, activity.resources.configuration.dark)
    }

    @Test
    fun anOverlayIsInTheSchemeOfTheAppThatRaisedIt() {
        LxApp.applyAppearance("main", false)
        LxApp.applyAppearance("other", true)
        present(shownActivity("main"))

        GpuOverlays.open(OVERLAY, 1)
        GpuOverlays.raisedBy(OVERLAY, "other")
        assertEquals(true, overlayDark())

        GpuOverlays.hide(OVERLAY)
        GpuOverlays.raisedBy(OVERLAY, "main")
        GpuOverlays.show(OVERLAY)
        assertEquals("kept for another app's item", false, overlayDark())

        GpuOverlays.raisedBy(OVERLAY, "other")
        idle()
        present(shownActivity("main"))
        GpuOverlays.restack()
        assertEquals("over another activity", true, overlayDark())

        LxApp.applyAppearance("other", false)
        assertEquals("live", false, overlayDark())
    }

    private fun page(appId: String): GpuPage = ReflectionHelpers.callConstructor(
        GpuPage::class.java,
        from(android.content.Context::class.java, context),
        from(Long::class.javaPrimitiveType, 1L),
        from(String::class.java, appId),
        from(String::class.java, "test:scheme"),
        from(String::class.java, "index"),
        from(String::class.java, "$appId:index#1"),
        from(String::class.java, "1"),
        from(String::class.java, ""),
        from(Boolean::class.javaPrimitiveType, false),
    ).also { views += it.getChildAt(0) as GpuView }

    private fun activity(appId: String): LxAppActivity = mainOf(Robolectric.buildActivity(LxAppActivity::class.java).get(), appId)

    /** As [activity], with a window for overlays to lie over. */
    private fun shownActivity(appId: String): LxAppActivity {
        val controller = Robolectric.buildActivity(LxAppActivity::class.java)
        return mainOf(controller.get(), appId).also { controller.visible() }
    }

    private fun mainOf(activity: LxAppActivity, appId: String): LxAppActivity {
        activity.setTheme(androidx.appcompat.R.style.Theme_AppCompat_DayNight_NoActionBar)
        val root = FrameLayout(activity)
        ReflectionHelpers.setField(activity, "rootContainer", root)
        ReflectionHelpers.setField(activity, "presenterReady", true)
        activity.mainPane = LxAppPane(activity, root).apply {
            this.appId = appId
            webViewContainer = FrameLayout(activity)
            root.addView(webViewContainer)
        }
        return activity
    }

    private fun present(activity: LxAppActivity?) =
        ReflectionHelpers.setStaticField(LxApp::class.java, "currentActivity", activity)

    private fun overlayDark(): Boolean {
        idle()
        val overlays = ReflectionHelpers.getStaticField<Map<Long, Any>>(GpuOverlays::class.java, "OVERLAYS")
        return ReflectionHelpers.getField<GpuView>(overlays.getValue(OVERLAY), "page").dark
    }

    private fun idle() = shadowOf(Looper.getMainLooper()).idle()

    private val GpuPage.dark get() = (getChildAt(0) as GpuView).dark

    private val GpuView.dark
        get() = JSONObject(ReflectionHelpers.callInstanceMethod<String>(this, "measureFacts")).getBoolean("dark")

    private val Configuration.dark
        get() = (uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES

    private companion object {
        const val OVERLAY = -1L
    }
}
