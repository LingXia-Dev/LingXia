package com.lingxia.lxapp.APIs

import android.app.Activity
import android.Manifest
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.util.DisplayMetrics
import android.view.HapticFeedbackConstants
import android.view.View
import org.json.JSONObject
import com.lingxia.app.Lingxia
import com.lingxia.app.LxLog
import com.lingxia.lxapp.LxApp
import androidx.core.content.ContextCompat
import java.io.File

/**
 * Device-related APIs shared by LxApp JNI surface on Android.
 */
internal object LxAppDevice {
    private const val TAG = "LingXia.Device"

    /** Resource metrics can shrink to a split window. The display is also available before launch. */
    @JvmStatic
    @Suppress("DEPRECATION")
    fun screenMetrics(context: Context): DisplayMetrics {
        val activity = LxApp.getCurrentActivity()
        val metrics = DisplayMetrics()
        if (Build.VERSION.SDK_INT >= 30 && activity != null) {
            val bounds = activity.windowManager.maximumWindowMetrics.bounds
            metrics.setTo(activity.resources.displayMetrics)
            metrics.widthPixels = bounds.width()
            metrics.heightPixels = bounds.height()
        } else {
            val manager = context.getSystemService(Context.WINDOW_SERVICE) as android.view.WindowManager
            manager.defaultDisplay.getRealMetrics(metrics)
        }
        return metrics
    }

    @JvmStatic
    @Suppress("DEPRECATION")
    fun sensorDisplayRotation(): Int {
        val activity = LxApp.getCurrentActivity() ?: return -1
        return if (Build.VERSION.SDK_INT >= 30) activity.display?.rotation ?: -1
        else activity.windowManager.defaultDisplay.rotation
    }

    @JvmStatic
    fun getScreenInfo(callbackId: Long) {
        val activity = LxApp.getCurrentActivity()
        if (activity == null) {
            LxLog.e(TAG, "getScreenInfo: current activity is null")
            val errorData = JSONObject().apply {
                put("width", 0)
                put("height", 0)
                put("scale", 1.0)
                put("error", "No active activity")
            }
            com.lingxia.app.NativeApi.onCallback(callbackId, false, errorData.toString())
            return
        }
        activity.runOnUiThread {
            getScreenInfo(activity, callbackId)
        }
    }

    /**
     * Plays `kind` ("selection", "short" or "long") from [view], else the current window: selection is
     * the lightest tick, short a crisp click, long a long buzz.
     */
    @JvmStatic
    @JvmOverloads
    fun haptics(kind: String, view: View? = null) {
        val target = view ?: LxApp.getCurrentActivity()?.window?.peekDecorView()
        if (target == null) {
            LxLog.w(TAG, "haptics: no view to play from")
            return
        }
        target.post {
            try {
                when (kind) {
                    // Touch feedback goes through the view so the person's touch-feedback setting holds.
                    "selection" -> target.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                    "short" -> target.performHapticFeedback(
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) HapticFeedbackConstants.CONFIRM
                        else HapticFeedbackConstants.VIRTUAL_KEY
                    )
                    else -> vibrateLong(target.context)
                }
            } catch (e: Exception) {
                LxLog.e(TAG, "Failed to play haptics", e)
            }
        }
    }

    @JvmStatic
    fun makePhoneCall(phoneNumber: String) {
        val activity = LxApp.getCurrentActivity()
        if (activity == null) {
            LxLog.w(TAG, "makePhoneCall: current activity is null")
            return
        }
        activity.runOnUiThread {
            try {
                makePhoneCall(activity, phoneNumber)
            } catch (e: Exception) {
                LxLog.e(TAG, "Failed to make phone call", e)
            }
        }
    }

    @JvmStatic
    fun readExternalStorageText(storageKey: String): String? {
        val file = resolveExternalFile(storageKey) ?: return null
        if (!ensureExternalStorageAccess()) return null

        return try {
            if (!file.exists() || !file.isFile) {
                null
            } else {
                file.readText(Charsets.UTF_8)
            }
        } catch (e: Exception) {
            LxLog.w(TAG, "readExternalStorageText failed: ${file.absolutePath}", e)
            null
        }
    }

    @JvmStatic
    fun writeExternalStorageText(storageKey: String, value: String): Boolean {
        val file = resolveExternalFile(storageKey) ?: return false
        if (!ensureExternalStorageAccess()) return false

        return try {
            file.parentFile?.mkdirs()
            file.writeText(value, Charsets.UTF_8)
            true
        } catch (e: Exception) {
            LxLog.w(TAG, "writeExternalStorageText failed: ${file.absolutePath}", e)
            false
        }
    }

    @JvmStatic
    fun readSecureStoreValueBase64(storageKey: String): String? {
        return AndroidSecureStore.readValueBase64(storageKey)
    }

    @JvmStatic
    fun writeSecureStoreValueBase64(storageKey: String, valueBase64: String) {
        AndroidSecureStore.writeValueBase64(storageKey, valueBase64)
    }

    @JvmStatic
    fun deleteSecureStoreValue(storageKey: String) {
        AndroidSecureStore.deleteValue(storageKey)
    }

    fun getScreenInfo(activity: Activity, callbackId: Long) {
        try {
            val displayMetrics = activity.resources.displayMetrics

            val widthDp = kotlin.math.round(displayMetrics.widthPixels / displayMetrics.density).toInt()
            val heightDp = kotlin.math.round(displayMetrics.heightPixels / displayMetrics.density).toInt()
            val scale = kotlin.math.round(displayMetrics.density * 10.0) / 10.0

            val screenInfo = JSONObject().apply {
                put("width", widthDp)
                put("height", heightDp)
                put("scale", scale)
            }

            val success = com.lingxia.app.NativeApi.onCallback(callbackId, true, screenInfo.toString())
            if (!success) {
                LxLog.e(TAG, "Failed to send screen info callback for ID: $callbackId")
            }
        } catch (e: Exception) {
            LxLog.e(TAG, "Failed to get screen info", e)
            val errorData = JSONObject().apply {
                put("width", 0)
                put("height", 0)
                put("scale", 1.0)
            }
            com.lingxia.app.NativeApi.onCallback(callbackId, false, errorData.toString())
        }
    }

    private const val LONG_VIBRATION_MS = 400L

    private fun vibrateLong(context: Context) {
        val vibrator: Vibrator? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            context.getSystemService(VibratorManager::class.java)?.defaultVibrator
        } else {
            @Suppress("DEPRECATION")
            context.getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
        }
        if (vibrator == null || !vibrator.hasVibrator()) {
            LxLog.w(TAG, "Device does not support vibration")
            return
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            vibrator.vibrate(VibrationEffect.createOneShot(LONG_VIBRATION_MS, VibrationEffect.DEFAULT_AMPLITUDE))
        } else {
            @Suppress("DEPRECATION")
            vibrator.vibrate(LONG_VIBRATION_MS)
        }
    }

    fun makePhoneCall(activity: Activity, phoneNumber: String) {
        try {
            val intent = Intent(Intent.ACTION_DIAL).apply {
                data = Uri.parse("tel:$phoneNumber")
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            activity.startActivity(intent)
        } catch (e: Exception) {
            LxLog.e(TAG, "Failed to make phone call", e)
            throw e
        }
    }

    private fun resolveExternalFile(storageKey: String): File? {
        val key = storageKey.trim()
        if (key.isEmpty() || key.contains('/') || key.contains('\\') || key.contains("..")) {
            LxLog.w(TAG, "Invalid external storage key: $storageKey")
            return null
        }

        @Suppress("DEPRECATION")
        val root = Environment.getExternalStorageDirectory()
        if (root == null) {
            LxLog.w(TAG, "External storage directory unavailable")
            return null
        }

        val appId = resolveStorageAppId() ?: return null
        return File(root, ".lingxia/$appId/$key")
    }

    private fun resolveStorageAppId(): String? {
        val packageName = Lingxia.applicationContext()?.packageName?.trim().orEmpty()
        if (packageName.isNotEmpty()) {
            return packageName
        }

        LxLog.w(TAG, "External storage appId unavailable")
        return null
    }

    private fun ensureExternalStorageAccess(): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            // Android 11+: fingerprint path should use ANDROID_ID instead.
            LxLog.w(TAG, "External storage access disabled on API ${Build.VERSION.SDK_INT} (use ANDROID_ID path)")
            return false
        }

        // Android 5.x-6.x install-time permissions.
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) {
            return true
        }

        val permissions = buildStoragePermissions()
        val context = Lingxia.applicationContext() ?: LxApp.getCurrentActivity()
        if (context == null) {
            LxLog.w(TAG, "External storage access denied: context unavailable")
            return false
        }
        return hasAllPermissions(context, permissions)
    }

    private fun buildStoragePermissions(): Array<String> {
        return buildList {
            add(Manifest.permission.READ_EXTERNAL_STORAGE)
            if (Build.VERSION.SDK_INT <= Build.VERSION_CODES.Q) {
                add(Manifest.permission.WRITE_EXTERNAL_STORAGE)
            }
        }.toTypedArray()
    }

    private fun hasAllPermissions(context: Context, permissions: Array<String>): Boolean {
        return permissions.all { permission ->
            ContextCompat.checkSelfPermission(context, permission) == android.content.pm.PackageManager.PERMISSION_GRANTED
        }
    }

}
