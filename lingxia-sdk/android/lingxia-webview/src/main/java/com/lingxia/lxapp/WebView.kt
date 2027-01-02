package com.lingxia.lxapp


import android.content.Context
import android.content.res.Configuration
import android.graphics.Color
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.MotionEvent
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewFeature
import com.lingxia.webview.LingXiaWebView
import com.lingxia.webview.WebAppearance

/** The lxapp page WebView; LingXiaWebView creates it by name. */
internal class WebView(context: Context) : LingXiaWebView(context), WebPage {

    companion object {
        private const val TAG = "LingXia.WebView"
    }

    init {
        WebViews.created()
        // No algorithmic darkening: the runtime owns page theming through the
        // data-theme/colorScheme stamp, and Chromium's inversion fights it —
        // a page explicitly rendering light under a dark-created webview gets
        // force-inverted into a fake dark palette. Opt out explicitly on both
        // levers: algorithmic darkening (apps targeting API 33+) and the
        // view's force-dark flag, which older WebView providers and OEM
        // force-dark modes follow when the system is dark.
        if (WebViewFeature.isFeatureSupported(WebViewFeature.ALGORITHMIC_DARKENING)) {
            WebSettingsCompat.setAlgorithmicDarkeningAllowed(settings, false)
        }
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.Q) {
            isForceDarkAllowed = false
        }
        WebAppearance.start(this)
    }

    /** The scheme of the View page it is embedded in, which may differ from the app's. */
    var pageDark: Boolean? = null

    // The tree carries the activity's scheme, which is the main lxapp's.
    override fun dispatchConfigurationChanged(newConfig: Configuration) =
        super.dispatchConfigurationChanged(WebViews.inSchemeOf(this, pageDark, newConfig))

    // Before it can be seen, and again wherever it is shown next.
    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        layFloor()
        if (allowsNativeComponentBridge()) WebViews.isDark(this)?.let(::applyAppearance)
    }

    override fun layFloor() {
        if (hasWhiteGround()) setBackgroundColor(Color.WHITE) else WebViews.layFloor(this, this)
    }

    private var appearance: Boolean? = null

    override fun applyAppearance(dark: Boolean) {
        if (appearance == dark) return
        appearance = dark
        WebAppearance.apply(this, dark)
    }

    override fun openInNewWindow(url: String) {
        handleNewWindowRequest(url)
    }

    override fun download(url: String) =
        requestDownload(url, settings.userAgentString, null, null, -1L)

    override var pullToRefreshCallback: ((MotionEvent) -> Boolean)? = null
    private var pullClaimedGesture = false

    override fun initializeWebView(appId: String, path: String, sessionId: Long) {
        super.initializeWebView(appId, path, sessionId)
        if (allowsNativeComponentBridge()) {
            // Register before app_page content loads; arbitrary browser or embedded
            // pages must never receive the native-component JavaScript interface.
            WebViews.registerNativeComponents(this)
            // LxApp pages are native surfaces; overlay bars would look like a
            // webpage. Browser-tab WebViews keep the system bars.
            isVerticalScrollBarEnabled = false
            isHorizontalScrollBarEnabled = false
        }
        // Disable overscroll glow effect - native components stay fixed at boundaries
        overScrollMode = OVER_SCROLL_NEVER
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) pullClaimedGesture = false
        pullToRefreshCallback?.let { callback ->
            if (callback(event)) {
                // Chromium saw this gesture's DOWN; without a CANCEL it waits for an
                // end that never comes and ignores the next pull.
                if (!pullClaimedGesture) {
                    pullClaimedGesture = true
                    val cancel = MotionEvent.obtain(event)
                    cancel.action = MotionEvent.ACTION_CANCEL
                    super.onTouchEvent(cancel)
                    cancel.recycle()
                }
                return true
            }
        }
        if (pullClaimedGesture) return true
        return super.onTouchEvent(event)
    }

    override fun pause() {
        Log.d(TAG, "Pausing WebView operations")
        WebViews.pageInactive(this)
        onPause()
    }

    override fun resume() {
        Log.d(TAG, "Resuming WebView operations")
        onResume()
    }

    override fun destroy() {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            WebViews.pageDestroyed(this)
        } else {
            Handler(Looper.getMainLooper()).post {
                WebViews.pageDestroyed(this)
            }
        }
        super.destroy()
    }
}
