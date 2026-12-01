package com.lingxia.lxapp.APIs

import android.util.Log
import com.lingxia.app.Lingxia
import com.lingxia.app.LxLog
import com.lingxia.lxapp.LxApp
import com.lingxia.app.NativeApi

internal object LxAppCapsule {
    private const val TAG = "LingXia.Capsule"

    @JvmStatic
    fun getCapsuleRect(callbackId: Long, appId: String) {
        val activity = LxApp.getCurrentActivity()
        if (activity == null) {
            // Before an activity mounts: Rust publishes again once one does.
            NativeApi.onCallback(callbackId, false, LxApp.PRESENTER_UNAVAILABLE)
            return
        }

        activity.runOnUiThread {
            try {
                Log.i(TAG, "Running getCapsuleRect on UI thread")
                fun send(jsonString: String) {
                    if (jsonString.isEmpty() || jsonString == "{}") {
                        LxLog.e(TAG, "Invalid capsule rect payload")
                        NativeApi.onCallback(callbackId, false, "2001")
                        return
                    }
                    Log.i(TAG, "Capsule rect (dp): $jsonString")
                    NativeApi.onCallback(callbackId, true, jsonString)
                }
                val jsonString = activity.getCapsuleRectJSON(appId)
                if (jsonString == "null") {
                    // One frame later the pill and page have usually been measured.
                    activity.window?.decorView?.post { send(activity.getCapsuleRectJSON(appId)) }
                        ?: send(jsonString)
                } else {
                    send(jsonString)
                }
            } catch (e: Exception) {
                LxLog.e(TAG, "getCapsuleRect error", e)
                NativeApi.onCallback(callbackId, false, "2001") // System error
            }
        }
    }

    @JvmStatic
    fun getImmersiveTabBarInset(callbackId: Long, appId: String) {
        val activity = LxApp.getCurrentActivity()
        if (activity == null) {
            NativeApi.onCallback(callbackId, false, LxApp.PRESENTER_UNAVAILABLE)
            return
        }
        activity.runOnUiThread {
            try {
                val inset = activity.getImmersiveTabBarInsetDp(appId)
                if (inset == "null") {
                    activity.window?.decorView?.post {
                        NativeApi.onCallback(callbackId, true, activity.getImmersiveTabBarInsetDp(appId))
                    } ?: NativeApi.onCallback(callbackId, true, "null")
                } else {
                    NativeApi.onCallback(callbackId, true, inset)
                }
            } catch (e: Exception) {
                LxLog.e(TAG, "getImmersiveTabBarInset error", e)
                NativeApi.onCallback(callbackId, false, "2001")
            }
        }
    }

}
