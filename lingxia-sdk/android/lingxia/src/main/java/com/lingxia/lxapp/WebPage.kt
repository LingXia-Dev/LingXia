package com.lingxia.lxapp

import android.content.Context
import android.util.Log
import android.view.MotionEvent
import android.view.View
import android.webkit.WebView
import com.lingxia.lxapp.NativeComponents.NativeBridge
import com.lingxia.view.GpuView
import com.lingxia.view.GpuWebLayer

/** A WebView page as the runtime sees it; the `lingxia-webview` module implements it. */
interface WebPage {
    fun getAppId(): String?
    fun getCurrentPath(): String?
    fun getWebTag(): String?
    fun allowsNativeComponentBridge(): Boolean
    fun pause()
    fun resume()
    var pullToRefreshCallback: ((MotionEvent) -> Boolean)?
}

/** What the `lingxia-webview` module provides besides its page class. */
interface WebViewModule {
    /** [permissions] gates a page's permission prompt; its callback takes the grant. */
    fun initialize(context: Context, permissions: (Array<String>, (Boolean) -> Unit) -> Unit)
    fun enableDebugging()
    fun createGpuWebLayer(context: Context, owner: GpuView): GpuWebLayer
    fun recaptureGpuWeb(key: String)

    /**
     * Gives [view] website data of its own, before anything else uses it. The answer deletes them
     * once the view is destroyed; null where the engine has one store for the whole app.
     */
    fun giveOwnStore(view: WebView): (() -> Unit)?

    /** Calls [acted] whenever the person taps or hits a key in [view]. */
    fun reportPersonActs(view: WebView, acted: () -> Unit)
}

/**
 * WebView support, present only when the app includes `lingxia-webview`. Without it a WebView
 * page or a View page's `<webview>` is unsupported; the runtime refuses them by name.
 * Public for that module only.
 */
object WebViews {
    private const val TAG = "LingXia.WebViews"
    private const val MODULE_CLASS = "com.lingxia.webview.AndroidWebViewModule"

    private val module: WebViewModule? by lazy {
        try {
            Class.forName(MODULE_CLASS).getField("INSTANCE").get(null) as WebViewModule
        } catch (_: ClassNotFoundException) {
            null
        } catch (e: ReflectiveOperationException) {
            Log.e(TAG, "WebView module present but unusable", e)
            null
        }
    }

    @JvmStatic
    fun module(): WebViewModule? = module

    /** The canvas a new page shows before its first paint. */
    @JvmStatic
    fun pageBackground(context: Context): Int? {
        // Under a cold-start launch cover the launch background is what the user already sees.
        val launch = SplashOverlay.backgroundColor(context)
        if (launch != null && SplashOverlay.coverOnScreen()) return launch
        val background = android.util.TypedValue()
        return if (context.theme.resolveAttribute(android.R.attr.colorBackground, background, true)) {
            background.data
        } else {
            null
        }
    }

    @JvmStatic
    fun registerNativeComponents(page: View) = NativeBridge.registerJsInterface(page)

    @JvmStatic
    fun pageInactive(page: View) = NativeBridge.notifyPageInactive(page)

    @JvmStatic
    fun pageDestroyed(page: View) = NativeBridge.notifyPageDestroyed(page)
}
