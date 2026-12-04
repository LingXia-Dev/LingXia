package com.lingxia.webview

import android.content.Context
import android.util.Log
import com.lingxia.lxapp.WebViewModule
import com.lingxia.view.GpuView
import com.lingxia.view.GpuWebLayer
import com.lingxia.view.GpuWebView

/** Found by name from the runtime core; see `WebViews` there. */
object AndroidWebViewModule : WebViewModule {
    private const val TAG = "LingXia.WebView"

    override fun initialize(context: Context, permissions: (Array<String>, (Boolean) -> Unit) -> Unit) {
        LingXiaWebView.setApplicationContext(context)
        LingXiaWebView.setWebPermissionDelegate { requested, callback ->
            permissions(requested) { granted -> callback.onReceiveValue(granted) }
        }
    }

    override fun enableDebugging() {
        // Affects every WebView created after this call.
        android.webkit.WebView.setWebContentsDebuggingEnabled(true)
        Log.d(TAG, "WebView debugging enabled globally")
    }

    override fun createGpuWebLayer(context: Context, owner: GpuView): GpuWebLayer =
        GpuWebView(context, owner)

    override fun recaptureGpuWeb(key: String) = GpuWebView.recapture(key)
}
