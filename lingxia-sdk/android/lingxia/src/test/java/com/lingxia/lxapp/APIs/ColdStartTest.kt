package com.lingxia.lxapp.APIs

import android.os.Looper
import android.widget.FrameLayout
import com.lingxia.app.NativeApi
import com.lingxia.lxapp.APIs.media.PreviewMediaPayload
import com.lingxia.lxapp.LxApp
import com.lingxia.lxapp.LxAppActivity
import com.lingxia.lxapp.LxAppPane
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.annotation.LooperMode
import org.robolectric.util.ReflectionHelpers
import java.time.Duration

@Implements(NativeApi::class)
class RuntimeStandIn {
    companion object {
        val callbacks = mutableListOf<String>()

        @JvmStatic
        @Implementation
        fun onCallback(id: Long, success: Boolean, data: String): Boolean =
            callbacks.add("$id $success $data")

        @JvmStatic
        @Implementation
        fun getDisplayLanguage(): String = "en"
    }
}

@RunWith(RobolectricTestRunner::class)
@Config(shadows = [RuntimeStandIn::class], instrumentedPackages = ["com.lingxia.app"])
@LooperMode(LooperMode.Mode.PAUSED)
class ColdStartTest {
    @Before
    fun noActivityYet() {
        LxApp.setCurrentActivity(null)
        RuntimeStandIn.callbacks.clear()
    }

    @After
    fun closeIt() {
        idle()
        LxApp.setCurrentActivity(null)
        LxApp.homeAppId = null
    }

    private fun idle(seconds: Long = 0) =
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofSeconds(seconds))

    /** The activity as it is at the end of its `onCreate`, with `appId` in its main. */
    private fun comesUp(appId: String) {
        val activity = Robolectric.buildActivity(LxAppActivity::class.java).get()
        activity.mainPane = LxAppPane(activity, FrameLayout(activity))
        activity.appId = appId
        ReflectionHelpers.setField(activity, "presenterReady", true)
        LxApp.setCurrentActivity(activity)
        idle()
    }

    @Test
    fun aSheetWithoutAnActivityRefusesTheOpen() {
        assertFalse(LxApp.show("guest", "tag", 1L, 2, ""))
    }

    @Test
    fun aPickerWaitsForTheActivityBeforeReportingAnUnsupportedFolder() {
        assertTrue(LxAppFile.chooseDirectory(null, null, 42L))
        idle(1)
        assertTrue(RuntimeStandIn.callbacks.isEmpty())
        comesUp("home")
        idle(11)
        assertEquals(listOf("42 false 6000"), RuntimeStandIn.callbacks)
    }

    @Test
    fun aPickerTimesOutOnceIfNoActivityComes() {
        assertTrue(LxAppFile.chooseDirectory(null, null, 42L))
        idle(11)
        assertEquals(listOf("42 false 1000"), RuntimeStandIn.callbacks)
        comesUp("home")
        assertEquals(1, RuntimeStandIn.callbacks.size)
    }

    @Test
    fun closingAPreviewWhileItWaitsAnswersOnce() {
        val image = PreviewMediaPayload("image.jpg", 0, null, null, null)
        LxAppMedia.previewMedia(arrayOf(image), 0, "manual", false, 42L)
        idle(1)
        assertTrue(RuntimeStandIn.callbacks.isEmpty())
        LxAppMedia.closePreview(42L)
        assertTrue(RuntimeStandIn.callbacks.single().contains("interrupted"))
        comesUp("home")
        idle(11)
        assertEquals(1, RuntimeStandIn.callbacks.size)
    }

    @Test
    fun aUrlSurfaceRequiresAnActivity() {
        assertFalse(LxAppSurface.present(
            id = "web", appId = "home", ownerSessionId = 1L, content = 1, webtag = "",
            pageInstanceId = "", url = "https://example.org/", kind = 1, width = Double.NaN,
            height = Double.NaN, widthRatio = 1.0, heightRatio = 0.9, position = 1, role = 2,
            closeButton = true, dismissOnOutside = false, modal = true, ephemeralWebData = false
        ))
    }
}
