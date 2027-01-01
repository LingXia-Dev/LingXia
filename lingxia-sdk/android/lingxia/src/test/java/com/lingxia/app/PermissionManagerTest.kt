package com.lingxia.app

import android.content.pm.PackageManager
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PermissionManagerTest {
    private val camera = "android.permission.CAMERA"
    private val microphone = "android.permission.RECORD_AUDIO"
    private val expected = setOf(camera, microphone)

    @Test
    fun emptyPermissionResultIsDenied() {
        assertFalse(allExpectedPermissionsGranted(expected, emptyArray(), intArrayOf()))
    }

    @Test
    fun missingExpectedPermissionIsDenied() {
        assertFalse(
            allExpectedPermissionsGranted(
                expected,
                arrayOf(camera),
                intArrayOf(PackageManager.PERMISSION_GRANTED)
            )
        )
    }

    @Test
    fun missingGrantResultIsDenied() {
        assertFalse(
            allExpectedPermissionsGranted(
                expected,
                arrayOf(camera, microphone),
                intArrayOf(PackageManager.PERMISSION_GRANTED)
            )
        )
    }

    @Test
    fun everyExpectedPermissionMustBeGranted() {
        assertFalse(
            allExpectedPermissionsGranted(
                expected,
                arrayOf(camera, microphone),
                intArrayOf(
                    PackageManager.PERMISSION_GRANTED,
                    PackageManager.PERMISSION_DENIED
                )
            )
        )
        assertTrue(
            allExpectedPermissionsGranted(
                expected,
                arrayOf(camera, microphone),
                intArrayOf(
                    PackageManager.PERMISSION_GRANTED,
                    PackageManager.PERMISSION_GRANTED
                )
            )
        )
    }

    @Test
    fun onlyAPromptTheSystemWithheldStopsThePrompting() {
        val stopped = { granted: Boolean, before: Boolean, rationaleBefore: Boolean, rationale: Boolean, ms: Long ->
            stoppedPrompting(granted, before, rationaleBefore, rationale, ms)
        }
        // A first refusal, and one dismissed twice: the system prompts again.
        assertFalse(stopped(false, false, false, true, 2_000))
        assertFalse(stopped(false, false, false, false, 2_000))
        // Refused for good, switched off in Settings, and refused for good before.
        assertTrue(stopped(false, false, true, false, 2_000))
        assertTrue(stopped(false, false, false, false, 30))
        assertTrue(stopped(false, true, false, false, 2_000))
        // Granted, or asked about afresh.
        assertFalse(stopped(true, true, true, false, 30))
        assertFalse(stopped(false, true, false, true, 2_000))
    }
}
