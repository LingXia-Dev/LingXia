package com.lingxia.lxapp

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.content.res.Configuration
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.webkit.WebBackForwardList
import android.webkit.WebView
import com.lingxia.app.NativeApi
import com.lingxia.app.PermissionManager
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
    /** The person goes back or forward by the browser's own buttons: no act in the page. */
    fun personGoes()
    fun resume()
    /** Lays the page's floor under it, as it is now: a page without a background shows it. */
    fun layFloor()
    /** Its `prefers-color-scheme`, live. */
    fun applyAppearance(dark: Boolean)
    /** How far its `goBack` goes; 0 without a page before. */
    fun stepBack(): Int
    /** As a link of the page that asks for a new window. */
    fun openInNewWindow(url: String)
    /** As a link of the page to a file. */
    fun download(url: String)
    var pullToRefreshCallback: ((MotionEvent) -> Boolean)?
}

/** What the `lingxia-webview` module provides besides its page class. */
interface WebViewModule {
    /** [permissions] gates a page's permission prompt; its callback takes the grant. */
    fun initialize(context: Context, permissions: (Array<String>, (Boolean) -> Unit) -> Unit)
    fun enableDebugging()
    fun createGpuWebLayer(context: Context, owner: GpuView): GpuWebLayer
    fun recaptureGpuWeb(key: String)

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

    /**
     * The module made a WebView or used the engine without one. Never throws: it runs inside the
     * page's constructor, whose failure leaves the page a plain view.
     */
    @JvmStatic
    fun created() {
        if (Looper.myLooper() != Looper.getMainLooper()) {
            Handler(Looper.getMainLooper()).post { created() }
            return
        }
        try {
            LxApp.getCurrentActivity()?.restoreNightMode()
        } catch (e: Exception) {
            Log.e(TAG, "Night mode not restored after WebView start", e)
        }
    }

    /** [config] in the scheme [dark] names, else in the one of the page's app. */
    @JvmStatic
    fun inSchemeOf(page: WebPage, dark: Boolean?, config: Configuration): Configuration =
        if (dark != null) config.inScheme(dark) else LxApp.inSchemeOf(page.getAppId(), config)

    /** See [WebPage.layFloor]. */
    @JvmStatic
    fun layFloor(view: View, page: WebPage) {
        val context = view.context
        // Under a cold-start launch cover the launch background is what the user already sees.
        val launch = SplashOverlay.backgroundColor(context)
        if (launch != null && SplashOverlay.doAfterCoverRemoved { page.layFloor() }) {
            view.setBackgroundColor(launch)
            return
        }
        val floor = page.getWebTag()?.takeIf { it.isNotEmpty() }
            ?.let { NativeApi.floorColor(page.getAppId().orEmpty(), it) }
        (floor ?: windowBackground(context))?.let(view::setBackgroundColor)
    }

    /** Every WebView page in [root] takes its floor again. */
    internal fun layFloors(root: View) {
        if (root is WebPage) root.layFloor()
        else if (root is ViewGroup) for (at in 0 until root.childCount) layFloors(root.getChildAt(at))
    }

    /** The lxapp's own pages in [root]; a `<webview>` follows the page around it, a browser tab the browser. */
    internal fun applyAppearance(root: View, appId: String, dark: Boolean) {
        if (root is WebPage) {
            if (root.allowsNativeComponentBridge() && root.getAppId() == appId) root.applyAppearance(pin(root) ?: dark)
        } else if (root is ViewGroup) {
            for (at in 0 until root.childCount) applyAppearance(root.getChildAt(at), appId, dark)
        }
    }

    /** Whether [page], an lxapp's own, is dark: as it pins itself, else as its lxapp is; null before that resolves. */
    fun isDark(page: WebPage): Boolean? = pin(page) ?: page.getAppId()?.let(LxApp::appearanceDarkFor)

    private fun pin(page: WebPage): Boolean? {
        val tag = page.getWebTag()?.takeIf { it.isNotEmpty() } ?: return null
        return when (runCatching { NativeApi.pinOf(page.getAppId().orEmpty(), tag) }.getOrNull()) {
            "dark" -> true
            "light" -> false
            else -> null
        }
    }

    private fun windowBackground(context: Context): Int? {
        val background = android.util.TypedValue()
        return if (context.theme.resolveAttribute(android.R.attr.colorBackground, background, true)) {
            background.data
        } else {
            null
        }
    }

    /** The activity a view is in: a page's own context is the application's, its parents' are not. */
    @JvmStatic
    fun activityOf(view: View): Activity? =
        generateSequence(view) { it.parent as? View }
            .flatMap { generateSequence(it.context) { context -> (context as? ContextWrapper)?.baseContext } }
            .firstNotNullOfOrNull { it as? Activity }

    /**
     * Puts an element of [page] over the whole window. [ended] runs once, however it ends;
     * false, and it never runs, where the page is not on the screen.
     */
    @JvmStatic
    fun showFullScreen(page: View, content: View, ended: Runnable): Boolean =
        WebFullScreen.show(page, content, ended)

    @JvmStatic
    fun endFullScreen(page: View) {
        WebFullScreen.end(page)
    }

    /** See [BrowserHistory.stepBack]. */
    @JvmStatic
    fun stepBack(history: WebBackForwardList, dead: Set<String>): Int = BrowserHistory.stepBack(
        List(history.size) { history.getItemAtIndex(it).url.orEmpty() }, history.currentIndex, dead
    )

    /** The permissions the app declares; the system refuses any other. */
    @JvmStatic
    fun declaredPermissions(context: Context): Set<String> = PermissionManager.declaredPermissions(context)

    @JvmStatic
    fun registerNativeComponents(page: View) = NativeBridge.registerJsInterface(page)

    @JvmStatic
    fun pageInactive(page: View) = NativeBridge.notifyPageInactive(page)

    @JvmStatic
    fun pageDestroyed(page: View) = NativeBridge.notifyPageDestroyed(page)
}
