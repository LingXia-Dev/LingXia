package com.lingxia.app.media.modules

import android.content.Context
import android.net.Uri
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.annotation.StringRes
import androidx.appcompat.app.AppCompatActivity
import com.lingxia.app.Lingxia
import com.lingxia.app.LxLog
import com.lingxia.app.NativeApi
import com.lingxia.lxapp.ActivityInsets
import com.lingxia.lxapp.CoverLayout
import com.lingxia.lxapp.APIs.media.MediaPickerFragment
import java.util.Locale

/** SDK module support; keeps JNI and internal UI helpers inside the core AAR. */
object MediaModuleHost {
    fun onCallback(id: Long, success: Boolean, payload: String) = NativeApi.onCallback(id, success, payload)
    fun cacheDirectory(appId: String): String? =
        NativeApi.getLxAppInfo(appId)?.cacheDir?.trim()?.takeIf { it.isNotEmpty() }

    fun localizedString(context: Context, @StringRes id: Int): String = Lingxia.localizedString(context, id)
    fun displayLocale(): Locale = Lingxia.displayLocale()

    /** The root of a screen laid over the page, which keeps the page behind it out of reach. */
    fun coverLayout(context: Context): FrameLayout = CoverLayout(context)

    fun contentBottomInset(): Int = ActivityInsets.contentBottomInset()
    fun applyBottomMargin(root: ViewGroup, target: View, extra: Int) =
        ActivityInsets.applyBottomMargin(root, target, extra)

    fun pick(activity: AppCompatActivity, maxCount: Int, mode: String, allowCamera: Boolean,
             onPicked: (List<Uri>, Boolean) -> Unit) =
        MediaPickerFragment.pick(activity, maxCount, mode, allowCamera, onPicked)

    fun w(tag: String, message: String, error: Throwable? = null) { LxLog.w(tag, message, error) }
    fun e(tag: String, message: String, error: Throwable? = null) { LxLog.e(tag, message, error) }
}
