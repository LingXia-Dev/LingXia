package com.lingxia.app

import android.Manifest
import android.app.Activity
import android.app.Application
import android.content.pm.PackageManager
import android.os.Looper
import com.lingxia.lxapp.APIs.LxAppNotification
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.LooperMode
import org.robolectric.util.ReflectionHelpers

/** The native side asks on a thread of its own, held until the prompt is gone. */
@RunWith(RobolectricTestRunner::class)
@LooperMode(LooperMode.Mode.PAUSED)
class PermissionRequestThreadTest {
    private val app: Application = RuntimeEnvironment.getApplication()
    private val controller = Robolectric.buildActivity(Activity::class.java).setup()
    private val activity: Activity = controller.get()

    @Before
    fun setUp() {
        ReflectionHelpers.setStaticField(Lingxia::class.java, "appContext", app)
        ReflectionHelpers.setStaticField(Lingxia::class.java, "lastResumedActivity", activity)
    }

    @After
    fun tearDown() {
        if (!activity.isDestroyed) controller.pause().stop().destroy()
        idle()
        PermissionManager.answeredAt.clear()
        ReflectionHelpers.setStaticField(Lingxia::class.java, "appContext", null)
        ReflectionHelpers.setStaticField(Lingxia::class.java, "lastResumedActivity", null)
        inBackground(false)
    }

    private fun inBackground(value: Boolean) =
        ReflectionHelpers.setStaticField(Lingxia::class.java, "inBackground", value)

    private fun show(mayPrompt: Boolean = true): String =
        LxAppNotification.show("id", "Title", "Body", "token", 0, true, true, mayPrompt)

    private fun idle() = shadowOf(Looper.getMainLooper()).idle()

    private inner class Request(ask: () -> String) {
        private var answer: String? = null
        private val thread = Thread { answer = ask() }.apply { start() }

        /** Returns once the prompt is up and the thread waits on it, with no deadline. */
        fun waits() = apply {
            val deadline = System.nanoTime() + 10_000_000_000
            while (shadowOf(activity).lastRequestedPermission == null || thread.state != Thread.State.WAITING) {
                check(System.nanoTime() < deadline) { "not waiting: ${thread.state}, answer $answer" }
                idle()
                Thread.sleep(5)
            }
            assertNull(answer)
        }

        fun answer(): String? {
            idle()
            thread.join(20_000)
            return answer
        }
    }

    private fun answerPrompt(result: Int) {
        val shown = shadowOf(activity).lastRequestedPermission
        PermissionManager.handleRequestPermissionsResult(
            shown.requestCode, shown.requestedPermissions, intArrayOf(result)
        )
    }

    private fun microphone() = Request { LxAppNotification.deviceRequestPermission("microphone") }.waits()

    private fun notifications() = Request { LxAppNotification.requestPermission() }.waits()

    @Test
    fun aDevicePermissionWaitsForItsAnswer() {
        val request = microphone()
        shadowOf(app).grantPermissions(Manifest.permission.RECORD_AUDIO)
        answerPrompt(PackageManager.PERMISSION_GRANTED)
        assertEquals("granted", request.answer())
    }

    @Test
    fun aDevicePermissionNobodyAnsweredCanBeAskedAgain() {
        val request = microphone()
        controller.pause().resume()
        assertEquals("default", request.answer())
    }

    @Test
    fun notificationsWaitForTheirAnswer() {
        val request = notifications()
        shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)
        answerPrompt(PackageManager.PERMISSION_GRANTED)
        assertEquals("granted", request.answer())
        assertEquals("granted", LxAppNotification.permission())
    }

    @Test
    fun refusedNotificationsStayRefused() {
        val request = notifications()
        shadowOf(app.packageManager).setShouldShowRequestPermissionRationale(
            Manifest.permission.POST_NOTIFICATIONS, true
        )
        answerPrompt(PackageManager.PERMISSION_DENIED)
        assertEquals("denied", request.answer())
        assertEquals("denied", LxAppNotification.permission())

        val asked = shadowOf(activity).lastRequestedPermission.requestCode
        assertEquals("posting does not ask again", "", Request { show() }.answer())
        assertEquals(asked, shadowOf(activity).lastRequestedPermission.requestCode)
    }

    @Test
    fun inTheBackgroundNobodyIsAsked() {
        inBackground(true)
        assertEquals("default", Request { LxAppNotification.deviceRequestPermission("microphone") }.answer())
        assertEquals("default", Request { LxAppNotification.requestPermission() }.answer())
        assertEquals("", Request { show() }.answer())
        assertNull(shadowOf(activity).lastRequestedPermission)
    }

    @Test
    fun aPostThatMayNotPromptAsksNobody() {
        assertEquals("unasked", Request { show(mayPrompt = false) }.answer())
        assertNull(shadowOf(activity).lastRequestedPermission)
        shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)
        assertEquals("posted", Request { show(mayPrompt = false) }.answer())
    }

    @Test
    fun notificationsNobodyAnsweredCanBeAskedAgain() {
        val request = notifications()
        controller.pause().stop().destroy()
        assertEquals("default", request.answer())
        assertEquals("default", LxAppNotification.permission())
    }

    @Test
    fun withNoActivityToPromptNobodyIsAsked() {
        activity.finish()
        assertEquals("default", Request { LxAppNotification.deviceRequestPermission("microphone") }.answer())
        assertNull(shadowOf(activity).lastRequestedPermission)
    }

    @Test
    fun theMainThreadIsNeverHeld() {
        assertEquals("default", LxAppNotification.requestPermission())
        assertNull(shadowOf(activity).lastRequestedPermission)
    }
}
