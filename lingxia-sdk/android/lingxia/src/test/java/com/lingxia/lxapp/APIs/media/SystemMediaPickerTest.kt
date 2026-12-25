package com.lingxia.lxapp.APIs.media

import android.app.Activity
import android.content.ClipData
import android.content.Intent
import android.net.Uri
import android.os.Looper
import android.provider.MediaStore
import androidx.appcompat.app.AppCompatActivity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class SystemMediaPickerTest {
    private fun withActivity(vararg declared: String, test: (AppCompatActivity) -> Unit) {
        val app = RuntimeEnvironment.getApplication()
        shadowOf(app.packageManager).getInternalMutablePackageInfo(app.packageName)
            .requestedPermissions = arrayOf(*declared)
        Robolectric.buildActivity(AppCompatActivity::class.java).use { controller ->
            controller.get().setTheme(androidx.appcompat.R.style.Theme_AppCompat)
            controller.setup()
            test(controller.get())
        }
    }

    private fun answer(activity: AppCompatActivity, request: Intent, result: Int, data: Intent?) {
        shadowOf(activity).receiveResult(request, result, data)
        shadowOf(Looper.getMainLooper()).idle()
        assertTrue(activity.supportFragmentManager.fragments.isEmpty())
    }

    @Test
    fun anAppWithoutMediaPermissionsPicksThroughTheSystem() = withActivity { activity ->
        assertTrue(photosNeedNoPermission(activity))
        var picked: List<Uri>? = null
        MediaPickerFragment.pick(activity, maxCount = 3) { uris, _ -> picked = uris }

        val request = shadowOf(activity).nextStartedActivityForResult.intent
        assertEquals(MediaStore.ACTION_PICK_IMAGES, request.action)
        assertEquals(3, request.getIntExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, 0))

        val uris = listOf(Uri.parse("content://media/picker/0/1"), Uri.parse("content://media/picker/0/2"))
        val clip = ClipData.newRawUri(null, uris[0]).apply { addItem(ClipData.Item(uris[1])) }
        answer(activity, request, Activity.RESULT_OK, Intent().apply { clipData = clip })
        assertEquals(uris, picked)
    }

    @Test
    fun aDismissedPickReportsNothing() = withActivity { activity ->
        var picked: List<Uri>? = null
        MediaPickerFragment.pick(activity, maxCount = 1) { uris, _ -> picked = uris }
        val request = shadowOf(activity).nextStartedActivityForResult.intent
        answer(activity, request, Activity.RESULT_CANCELED, null)
        assertNull(picked)
    }

    @Test
    fun aDeclaredPermissionKeepsTheGalleryForItsKind() =
        withActivity("android.permission.READ_MEDIA_IMAGES") { activity ->
            assertFalse(systemPickerReplacesGallery(activity, "images"))
            assertTrue(systemPickerReplacesGallery(activity, "videos"))
            assertTrue(systemPickerReplacesGallery(activity, "mix"))
            assertFalse(photosNeedNoPermission(activity))
        }

    @Test
    @Config(sdk = [31])
    fun olderSystemsKeepTheGallery() = withActivity { activity ->
        assertFalse(systemPickerReplacesGallery(activity, "images"))
    }
}
