package com.lingxia.app

import android.app.Activity
import android.content.pm.PackageManager
import android.os.Looper
import java.util.concurrent.TimeUnit
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.LooperMode

/** A prompt is waited for as long as it is up, and its caller hears once when it is gone. */
@RunWith(RobolectricTestRunner::class)
@LooperMode(LooperMode.Mode.PAUSED)
class PermissionPromptWaitTest {
    private val microphone = "android.permission.RECORD_AUDIO"
    private val camera = "android.permission.CAMERA"
    private val controller = Robolectric.buildActivity(Activity::class.java).setup()
    private val activity: Activity = controller.get()
    private val answers = mutableListOf<String>()

    @After
    fun tearDown() {
        // Ends any prompt a test left up in the shared queue.
        if (!controller.get().isDestroyed) controller.pause().stop().destroy()
        idle()
        // The clock starts over for the next test.
        PermissionManager.answeredAt.clear()
    }

    private fun ask(permission: String) {
        PermissionManager.ensurePermissions(activity, PermissionFeature.MICROPHONE, arrayOf(permission)) {
            answers += "$permission:$it"
        }
        idle()
    }

    private fun idle() = shadowOf(Looper.getMainLooper()).idle()

    private fun shown() = shadowOf(activity).lastRequestedPermission

    private fun answer(result: Int): Boolean {
        val shown = shown()
        return PermissionManager.handleRequestPermissionsResult(
            shown.requestCode, shown.requestedPermissions, intArrayOf(result)
        ).also { idle() }
    }

    @Test
    fun anAnswerIsWaitedForHoweverLongItTakes() {
        ask(microphone)
        controller.pause()
        shadowOf(Looper.getMainLooper()).idleFor(1, TimeUnit.HOURS)
        assertEquals(emptyList<String>(), answers)

        assertTrue(answer(PackageManager.PERMISSION_GRANTED))
        controller.resume()
        idle()
        assertEquals(listOf("$microphone:true"), answers)
    }

    @Test
    fun aPromptThatLeavesWithoutAnAnswerEndsTheWait() {
        ask(microphone)
        controller.pause().resume()
        idle()
        assertEquals(listOf("$microphone:false"), answers)
        assertFalse(answer(PackageManager.PERMISSION_GRANTED))
        assertEquals(listOf("$microphone:false"), answers)
    }

    /** As from a host activity that keeps the result to itself. */
    @Test
    fun anAnswerNobodyForwardedIsReadFromTheSystem() {
        ask(microphone)
        controller.pause()
        shadowOf(activity.application).grantPermissions(microphone)
        controller.resume()
        idle()
        assertEquals(listOf("$microphone:true"), answers)
    }

    @Test
    fun anActivityStillComingToTheFrontHasNotLostItsPrompt() {
        controller.pause()
        ask(microphone)
        controller.resume()
        idle()
        assertEquals(emptyList<String>(), answers)
    }

    @Test
    fun destroyingTheActivityEndsTheWaitAndTheNextPromptGoesOn() {
        ask(microphone)
        val next = Robolectric.buildActivity(Activity::class.java).setup()
        PermissionManager.ensurePermissions(next.get(), PermissionFeature.CAMERA, arrayOf(camera)) {
            answers += "$camera:$it"
        }
        idle()
        controller.pause().stop().destroy()
        idle()
        assertEquals(listOf("$microphone:false"), answers)
        assertEquals(listOf(camera), shadowOf(next.get()).lastRequestedPermission.requestedPermissions.toList())

        next.pause().stop().destroy()
        idle()
        assertEquals(listOf("$microphone:false", "$camera:false"), answers)
    }

    @Test
    fun aRecreatedActivityTakesOverTheWait() {
        ask(microphone)
        controller.pause().recreate()
        idle()
        val recreated = controller.get()
        PermissionManager.ensurePermissions(recreated, PermissionFeature.CAMERA, arrayOf(camera)) {
            answers += "$camera:$it"
        }
        idle()
        assertEquals(emptyList<String>(), answers)
        assertEquals("one prompt at a time", null, shadowOf(recreated).lastRequestedPermission)

        controller.pause().resume()
        idle()
        assertEquals(listOf("$microphone:false"), answers)
        assertEquals(listOf(camera), shadowOf(recreated).lastRequestedPermission.requestedPermissions.toList())
        controller.pause().stop().destroy()
    }
}
