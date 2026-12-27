package com.lingxia.webview

import android.annotation.SuppressLint
import android.content.Context
import android.util.Log
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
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
        WebView.setWebContentsDebuggingEnabled(true)
        Log.d(TAG, "WebView debugging enabled globally")
    }

    override fun createGpuWebLayer(context: Context, owner: GpuView): GpuWebLayer =
        GpuWebView(context, owner)

    override fun recaptureGpuWeb(key: String) = GpuWebView.recapture(key)

    override fun giveOwnStore(view: WebView): (() -> Unit)? =
        OwnStore.give(view)?.let { store -> { store.delete() } }

    @SuppressLint("ClickableViewAccessibility") // It only looks on: the view handles every event.
    override fun reportPersonActs(view: WebView, acted: () -> Unit) {
        val acts = PersonActs(view)
        view.setOnTouchListener { _, event ->
            if (acts.isTap(event)) acted()
            false
        }
        view.setOnKeyListener { _, _, event ->
            if (PersonActs.isKey(event)) acted()
            false
        }
    }

    override fun refuseUnasked(
        request: WebResourceRequest,
        acted: () -> Unit,
        loads: () -> Boolean
    ): WebResourceResponse? =
        UnaskedNavigations.refusal(request, object : UnaskedNavigations.Judge {
            override fun personActed() = acted()
            override fun loads(sendsForm: Boolean): Boolean = loads()
        })
}
