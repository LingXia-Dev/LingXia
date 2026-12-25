package com.lingxia.lxapp.APIs.media

import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.MediaStore
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.PickMultipleVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.annotation.ChecksSdkIntAtLeast
import androidx.annotation.RequiresApi
import androidx.appcompat.app.AppCompatActivity
import androidx.fragment.app.Fragment
import com.lingxia.app.LxLog
import com.lingxia.app.NativeApi
import com.lingxia.lxapp.LxAppDismissal

/** Whether every pick goes through the system picker, so that photos need no permission. */
internal fun photosNeedNoPermission(context: Context): Boolean =
    systemPickerReplacesGallery(context, "images") && systemPickerReplacesGallery(context, "videos")

/** Whether [mode]'s gallery lacks a permission the manifest would have to declare. */
@ChecksSdkIntAtLeast(api = 33)
internal fun systemPickerReplacesGallery(context: Context, mode: String): Boolean {
    if (Build.VERSION.SDK_INT < 33) return false
    val needed = when (mode) {
        "images" -> listOf("android.permission.READ_MEDIA_IMAGES")
        "videos" -> listOf("android.permission.READ_MEDIA_VIDEO")
        else -> listOf("android.permission.READ_MEDIA_IMAGES", "android.permission.READ_MEDIA_VIDEO")
    }
    val declared = context.packageManager
        .getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS)
        .requestedPermissions.orEmpty()
    return needed.any { it !in declared }
}

/**
 * The system photo picker, which needs no permission. It stands in for [MediaPickerFragment]'s
 * gallery in an app whose manifest leaves out the media read permissions that gallery needs, as
 * Google Play asks of an app that only picks.
 */
@RequiresApi(33)
internal class SystemMediaPickerFragment : Fragment() {
    companion object {
        private const val TAG = "LingXia.SystemMediaPicker"
        private const val ARG_MAX_COUNT = "arg_max_count"
        private const val ARG_CALLBACK_ID = "arg_callback_id"
        private const val ARG_MODE = "arg_mode" // images | videos | mix

        /** Answers [onPicked], or the native [callbackId] when there is none. */
        fun start(
            activity: AppCompatActivity,
            maxCount: Int,
            mode: String,
            callbackId: Long,
            onPicked: ((List<Uri>, Boolean) -> Unit)? = null,
        ) {
            val fragment = SystemMediaPickerFragment().apply {
                arguments = Bundle().apply {
                    putInt(ARG_MAX_COUNT, maxCount)
                    putString(ARG_MODE, mode)
                    putLong(ARG_CALLBACK_ID, callbackId)
                }
                listener = onPicked
            }
            val manager = activity.supportFragmentManager
            manager.beginTransaction().add(fragment, TAG).commitAllowingStateLoss()
            manager.executePendingTransactions()
        }
    }

    private var listener: ((List<Uri>, Boolean) -> Unit)? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val args = requireArguments()
        val max = args.getInt(ARG_MAX_COUNT).coerceAtMost(MediaStore.getPickImagesMaxLimit())
        val launcher = if (max > 1) {
            registerForActivityResult(PickMultipleVisualMedia(max), ::finish)
        } else {
            registerForActivityResult(PickVisualMedia()) { finish(listOfNotNull(it)) }
        }
        // Recreated under an open picker: its answer is still to come.
        if (savedInstanceState != null) return
        val kind = when (args.getString(ARG_MODE)) {
            "images" -> PickVisualMedia.ImageOnly
            "videos" -> PickVisualMedia.VideoOnly
            else -> PickVisualMedia.ImageAndVideo
        }
        try {
            launcher.launch(PickVisualMediaRequest(kind))
        } catch (error: RuntimeException) {
            LxLog.e(TAG, "the system photo picker did not open: ${error.message}", error)
            if (listener == null) {
                NativeApi.onCallback(args.getLong(ARG_CALLBACK_ID), false, LxAppDismissal.FAILURE)
            }
            remove()
        }
    }

    private fun finish(uris: List<Uri>) {
        val picked = listener
        val callbackId = requireArguments().getLong(ARG_CALLBACK_ID)
        when {
            picked != null -> if (uris.isNotEmpty()) picked(uris, true)
            uris.isEmpty() -> NativeApi.onCallback(callbackId, false, LxAppDismissal.USER_DISMISSED)
            else -> {
                val resolver = requireContext().applicationContext.contentResolver
                sendPickedMedia(resolver, callbackId, uris, isOriginal = true) {
                    if (resolver.getType(it)?.startsWith("video/") == true) "video" else "image"
                }
            }
        }
        remove()
    }

    private fun remove() {
        parentFragmentManager.beginTransaction().remove(this).commitAllowingStateLoss()
    }
}
