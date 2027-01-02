package com.lingxia.app

import android.content.res.AssetManager
import android.util.Log
import com.lingxia.lxapp.LxAppInfo
import com.lingxia.lxapp.chrome.NavigationBarState
import com.lingxia.lxapp.chrome.TabBarState
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Centralized Native API declarations — the single JNI/FFI surface to the Rust layer.
 *
 * Scope note: this object is deliberately cross-cutting. A few methods are
 * host-scope (process init, capabilities, applink) while the majority are
 * lxapp-scope (tab bar, nav bar, page-instance lifecycle, native components,
 * surfaces, webview lookup), so `com.lingxia.lxapp` code imports it freely.
 *
 * It cannot move out of `com.lingxia.app`: the package is pinned by the JNI
 * ABI. The Rust side exports symbols mangled from this fully-qualified name
 * (`Java_com_lingxia_app_NativeApi_*` in `crates/lingxia/src/ffi/android.rs`),
 * so renaming the package would require renaming every native symbol there in
 * lockstep. Treat the package as part of the native contract, not a
 * boundary statement.
 */
internal object NativeApi {
    private const val TAG = "NativeApi"
    private val libraryLoaded = AtomicBoolean(false)
    private val loadAttempted = AtomicBoolean(false)

    @JvmStatic
    fun ensureLoaded(): Boolean {
        if (libraryLoaded.get()) return true
        if (loadAttempted.compareAndSet(false, true)) {
            try {
                System.loadLibrary("lingxia")
                libraryLoaded.set(true)
                Log.d(TAG, "Native library 'lingxia' loaded")
            } catch (error: Throwable) {
                // Stays on android.util.Log on purpose: LxLog routes through this
                // very native library via forwardHostLog, so it can't report its
                // own load failure.
                Log.e(TAG, "Failed to load native library 'lingxia'", error)
            }
        }
        return libraryLoaded.get()
    }

    init {
        ensureLoaded()
    }

    // UI Event Type Constants
    const val UI_EVENT_TABBAR_CLICK = 0
    const val UI_EVENT_CAPSULE_CLICK = 1
    const val UI_EVENT_NAVIGATION_CLICK = 2
    const val UI_EVENT_BACK_PRESS = 3
    const val UI_EVENT_PULL_DOWN_REFRESH = 4

    // Matches LxAppUiEventResult in the Rust UI delegate.
    const val UI_EVENT_RESULT_UNHANDLED = 0
    const val UI_EVENT_RESULT_HANDLED = 1
    const val UI_EVENT_RESULT_BACKGROUND_HOST = 2

    const val CLOSE_ACCEPTED = 1
    const val CLOSE_GONE = 2

    // UI Event Data Constants
    const val CAPSULE_ACTION_CLOSE = "close"
    const val CAPSULE_ACTION_CLEAN_CACHE_RESTART = "clean_cache_restart"
    const val CAPSULE_ACTION_RESTART = "restart"
    const val CAPSULE_ACTION_UNINSTALL = "uninstall"
    const val NAVIGATION_ACTION_BACK = "back"
    const val NAVIGATION_ACTION_HOME = "home"

    /**
     * Initialize the Lingxia SDK with data and cache directories
     * @param dataDir Application data directory path
     * @param cacheDir Application cache directory path
     * @param assetManager Android AssetManager for accessing bundled assets
     * @param applicationContext The host application's Context, registered
     *   once with the platform crate so device/display APIs do not depend on
     *   any Activity lifecycle.
     * @param languages The user's preferred languages, `,`-joined, most preferred first
     * @return Home app ID if successful, null otherwise
     */
    /**
     * Dev sessions: pull the home lxapp's dev bundle before [lingxiaInit]. Network I/O;
     * call it off the main thread. A no-op in builds without devtools.
     */
    @JvmStatic
    external fun prepareDevBundles(
        dataDir: String,
        cacheDir: String,
        assetManager: AssetManager,
        applicationContext: android.content.Context,
        languages: String
    )

    @JvmStatic
    external fun lingxiaInit(
        dataDir: String,
        cacheDir: String,
        assetManager: AssetManager,
        applicationContext: android.content.Context,
        languages: String
    ): String?

    /**
     * Widen the compact tab strip to the declaration cap (ten). Tablets stay
     * mobile for `showOn`; this only changes how many strip slots fit.
     */
    @JvmStatic
    external fun setPad(pad: Boolean)

    /** Registers the host crate's addon and routes; exported by its `lingxia::host!`. */
    @JvmStatic
    external fun registerHostAddon()

    /** Effective display language selected by the initialized runtime. */
    @JvmStatic
    external fun getDisplayLanguage(): String

    /**
     * Tell the runtime this launch has a face, and which appearance the OS
     * frame resolved to, so a campaign can match it.
     */
    @JvmStatic
    external fun splashMarkLaunchFace(dark: Boolean)

    /**
     * The configured minimum time the launch cover must stay on screen, in
     * milliseconds. Resolves from the loaded app config, so it is only
     * meaningful once the runtime is up — the overlay reads it at dismissal,
     * not at attach.
     */
    @JvmStatic
    external fun splashMinDurationMs(): Long

    /**
     * Dev mark state: 0=hidden, 1=DEV, 2=PAIR, 3=disconnected, 4=connected.
     */
    @JvmStatic
    external fun devMark(): Int

    /**
     * A theme role as `#RRGGBB` or `#AARRGGBB`: [appId]'s theme, or the host's for an empty id; empty
     * without a host theme or for an unknown role.
     */
    @JvmStatic
    external fun themeRole(appId: String, role: String, dark: Boolean): String

    /** [themeRole] as a colour; null when it has none. */
    fun themeColor(appId: String, role: String, dark: Boolean): Int? =
        colorOf { themeRole(appId, role, dark) }

    /**
     * What lies under a page ([shown] is its instance id or webtag, or empty for the page [appId]
     * shows) or a float (its surface id), as `#RRGGBB`; empty once it is gone.
     */
    @JvmStatic
    external fun floorOf(appId: String, shown: String): String

    /** The look a page ([shown] is its instance id or webtag) pins, `light` or `dark`; empty for its lxapp's. */
    @JvmStatic
    external fun pinOf(appId: String, shown: String): String

    /** [floorOf] as a colour; null when there is none. */
    fun floorColor(appId: String, shown: String): Int? = colorOf { floorOf(appId, shown) }

    private fun colorOf(read: () -> String): Int? =
        runCatching(read).getOrNull()
            ?.takeIf { it.isNotEmpty() }
            ?.let { runCatching { android.graphics.Color.parseColor(it) }.getOrNull() }

    @JvmStatic
    external fun openInitialHome(): Boolean

    /**
     * Notify native layer that an LxApp has been opened
     * @param appId The ID of the opened app
     * @param path The initial path/route of the app
     * @param sessionId Runtime session id
     * @return The resolved path that should be used
     */
    @JvmStatic
    external fun onLxAppOpened(appId: String, path: String, sessionId: Long): String

    /**
     * [onLxAppOpened] for an open the runtime asked for: [webtag] names the
     * page instance to present, so the route comes from it.
     * @return The resolved path, blank when the open is rejected
     */
    @JvmStatic
    external fun onLxAppPageOpened(appId: String, webtag: String, sessionId: Long): String

    /**
     * Notify native layer that an LxApp has been closed
     * @param appId The ID of the closed app
     * @param sessionId Runtime session id
     * @return 0 for a stale callback, 1 for the current session, 2 when the app is gone
     */
    @JvmStatic
    external fun onLxAppClosed(appId: String, sessionId: Long): Int

    /** The app sheet of [sessionId] is laid out and done rising. */
    @JvmStatic
    external fun onLxAppSheetPresented(appId: String, sessionId: Long)

    /**
     * Handle UI events from the UI layer
     * @param appId The ID of the app
     * @param eventType The type of UI event (use UI_EVENT_* constants)
     * @param data Event-specific data (e.g., tab index, button name; for Back the float it was pressed in)
     * @return UI_EVENT_RESULT_*; only system Back at the home root or in a cover requests BACKGROUND_HOST
     */
    @JvmStatic
    external fun onLxappEvent(appId: String, eventType: Int, data: String): Int

    /**
     * Dispatch device orientation change event to native layer.
     * @param appId The ID of the app
     * @param sessionId Runtime session id
     * @param value "portrait" or "landscape"
     * @return true if event was dispatched, false otherwise
     */
    @JvmStatic
    external fun onDeviceOrientationChanged(appId: String, sessionId: Long, value: String): Boolean

    @JvmStatic
    external fun onHostAppearanceChanged()

    @JvmStatic
    external fun onHostHighContrastChanged(highContrast: Boolean)

    /** The system asked the process to trim memory; hidden GPU pages give up their surfaces. */
    @JvmStatic
    external fun onMemoryPressure()

    /** Process-level foreground: whether any activity is started. */
    @JvmStatic
    external fun onHostForegroundChanged(foreground: Boolean)

    @JvmStatic
    external fun onHostLocaleChanged(languages: String)

    @JvmStatic
    external fun onHostRegionChanged(timeZone: String, hourCycle: String, firstWeekday: Int)

    /**
     * Get LxApp information using typed API
     * @param appId The ID of the app
     * @return LxApp information or null if not found
     */
    @JvmStatic
    external fun getLxAppInfo(appId: String): LxAppInfo?

    /** App-declared More actions as a generation-scoped JSON snapshot. */
    @JvmStatic
    external fun getLxAppMoreActions(appId: String): String

    /**
     * Resolve a lx:// URI or sandbox path to a native-consumable filesystem path.
     *
     * Returns null if the input is not accessible inside the app sandbox.
     */
    @JvmStatic
    external fun resolveLxUri(appId: String, input: String): String?

    /**
     * Forward a host-side log entry into the Rust log pipeline.
     *
     * level: 0=verbose, 1=debug, 2=info, 3=warn, 4=error.
     * Returns false when the native log pipeline is not initialized or level is invalid.
     */
    @JvmStatic
    external fun forwardHostLog(
        level: Int,
        category: String,
        appId: String,
        path: String,
        message: String
    ): Boolean

    /** Set the runtime log threshold (0=verbose … 4=error). */
    @JvmStatic
    external fun setLogLevel(level: Int)

    /** Whether a host log at `level` (0=verbose … 4=error) would be recorded. */
    @JvmStatic
    external fun hostLogEnabled(level: Int): Boolean

    /**
     * Run the shared browser navigation policy classifier.
     *
     * Returns JSON with decision: in_webview | open_external | deny.
     */
    @JvmStatic
    external fun handleBrowserNavigationPolicy(requestJson: String): String?

    /**
     * Whether the URL surface's own WebView loads `url`. The runtime has already acted when it
     * does not: it took a callback, or asked the system to open the address elsewhere.
     */
    @JvmStatic
    external fun urlSurfaceLoads(
        surfaceId: String,
        url: String,
        mainFrame: Boolean,
        newWindow: Boolean
    ): Boolean

    /** The person tapped or hit a key in the URL surface's own WebView. */
    @JvmStatic
    external fun urlSurfacePersonActed(surfaceId: String, byEngine: Boolean)

    /**
     * Render the shared WebView load-error document for a failed URL.
     */
    @JvmStatic
    external fun webviewLoadErrorDocument(url: String): String

    /**
     * Open a managed internal browser tab and return tabId.
     * Returns null when owner/session is invalid or creation fails.
     */
    @JvmStatic
    external fun openBrowserTab(appId: String, sessionId: Long, url: String): String?

    /** The user's New Tab: the start page over it is owed focus. Null on failure. */
    @JvmStatic
    external fun openUserNewBrowserTab(appId: String, sessionId: Long): String?

    /** Whether the tab is at its start, where the start page shows over it. */
    @JvmStatic
    external fun browserTabAtStart(tabId: String): Boolean

    /** The address that failed or crashed, while the error page stands for it. */
    @JvmStatic
    external fun browserTabFailedUrl(tabId: String): String?

    /** True once after the user's New Tab: the start page takes focus. */
    @JvmStatic
    external fun browserTakeStartFocus(tabId: String): Boolean

    /** The address field took focus; a later start-page focus claim is refused. */
    @JvmStatic
    external fun browserAddressBarFocused()

    /** A new start page as JSON `{appId, sessionId, pageInstanceId, iconPath}`, or null. */
    @JvmStatic
    external fun createBrowserStartPage(): String?

    /** The start page's title; empty once the instance is gone. */
    @JvmStatic
    external fun browserStartPageTitle(appId: String, pageInstanceId: String): String

    /** Whether the start page instance still lives; untitled is still alive. */
    @JvmStatic
    external fun browserStartPageAlive(appId: String, pageInstanceId: String): Boolean

    /** The address bar's submit as JSON `{action, url?}`; empty when the host resolves it itself. */
    @JvmStatic
    external fun browserSubmitAddress(raw: String, currentUrl: String, tabId: String): String

    /** Whether the host bundles the browser's system pages; chrome hides their entries otherwise. */
    @JvmStatic
    external fun browserSystemPagesEnabled(): Boolean

    /**
     * Browser chrome only: open a browser system page (`settings`, `downloads`)
     * with a JSON object query, or empty for none.
     */
    @JvmStatic
    external fun openBrowserSystemPage(page: String, queryJson: String): Boolean

    /**
     * Open a managed browser target without registering it in product browser
     * chrome. URL surfaces use this so devtools can inspect and automate the
     * exact WebView that is mounted in the native overlay.
     */
    @JvmStatic
    external fun openStandaloneBrowserTab(
        appId: String,
        sessionId: Long,
        url: String
    ): String?

    /**
     * Open a tab in the shared browser's compact aside group.
     */
    @JvmStatic
    external fun openAsideBrowserTab(appId: String, sessionId: Long, url: String): String?

    /**
     * Whether the tab belongs to the API-managed aside browser group.
     */
    @JvmStatic
    external fun browserTabIsAside(tabId: String): Boolean

    /**
     * Close a managed internal browser tab.
     */
    @JvmStatic
    external fun browserTabClose(tabId: String): Boolean

    /**
     * Navigate an existing managed internal browser tab.
     */
    @JvmStatic
    external fun browserTabNavigate(tabId: String, url: String): Boolean

    /** The person's Reload. */
    @JvmStatic
    external fun browserTabReload(tabId: String): Boolean

    /** Puts an image of the tab's page on the clipboard; [cookie] is empty without one. */
    @JvmStatic
    external fun browserCopyImage(tabId: String, url: String, userAgent: String, cookie: String)

    /**
     * Sync Rust-side active browser tab after switching native chrome.
     */
    @JvmStatic
    external fun browserTabActivate(tabId: String)

    /**
     * Get built-in browser appId.
     */
    @JvmStatic
    external fun getBuiltinBrowserAppId(): String?

    /** The WebView a managed browser tab shows, or null while it has none. */
    @JvmStatic
    external fun findBrowserTabWebView(tabId: String): android.webkit.WebView?

    /**
     * Get complete TabBar state with items array (unified API)
     * @param appId The ID of the app
     * @return Complete TabBar state or null if not available
     */
    @JvmStatic
    external fun getTabBarState(appId: String): TabBarState?

    /** Whether the tab bar shows over the page at [path], whichever page is current. */
    @JvmStatic
    external fun tabBarVisibleOn(appId: String, path: String): Boolean

    /**
     * Get the navigation bar configuration for a specific page/path
     * @param appId The ID of the app
     * @param path The page path
     * @return Navigation bar configuration or null if not available
     */
    @JvmStatic
    external fun getNavigationBarState(appId: String, path: String): NavigationBarState?

    /**
     * Get page orientation for a specific page
     * @param appId The ID of the app
     * @param path The page path
     * @return Orientation int: 0=auto, 1=portrait, 2=landscape, 3=reverse-portrait, 4=reverse-landscape
     */
    @JvmStatic
    external fun getPageOrientation(appId: String, path: String): Int

    const val ORIENTATION_AUTO = 0
    const val ORIENTATION_PORTRAIT = 1
    const val ORIENTATION_LANDSCAPE = 2
    const val ORIENTATION_REVERSE_PORTRAIT = 3
    const val ORIENTATION_REVERSE_LANDSCAPE = 4

    /**
     * Check whether pull-to-refresh is enabled for a specific page/path
     * @param appId The ID of the app
     * @param path The page path
     * @return true if enabled, false otherwise
     */
    @JvmStatic
    external fun isPullDownRefreshEnabled(appId: String, path: String): Boolean

    /**
     * Notify native layer that a page is being shown
     * @param appId The ID of the app
     * @param path The page shown: `path#instance#session` names the instance, a bare route path the current one
     */
    @JvmStatic
    external fun onPageShow(appId: String, path: String)

    /**
     * The view of the page a container must present. [webtag] names one page
     * instance exactly; null means the app's current page.
     *
     * Returns the view when it is ready now. Otherwise returns null and
     * [callback] is called exactly once, later, on a runtime thread.
     */
    @JvmStatic
    external fun awaitPageView(
        appId: String,
        sessionId: Long,
        webtag: String?,
        callback: PageViewCallback
    ): android.view.View?

    @JvmStatic
    external fun findPageViewByPageInstanceId(pageInstanceId: String): android.view.View?

    @JvmStatic
    external fun notifyPageInstanceMounted(pageInstanceId: String): Boolean

    @JvmStatic
    external fun notifyPageInstanceVisible(pageInstanceId: String): Boolean

    @JvmStatic
    external fun notifyPageInstanceHidden(pageInstanceId: String, reason: String): Boolean

    @JvmStatic
    external fun disposePageInstance(pageInstanceId: String, reason: String): Boolean

    @JvmStatic
    external fun setSurfaceWidth(appId: String, width: Double): Boolean

    @JvmStatic
    external fun setSurfaceViewport(appId: String, width: Double, height: Double): Boolean

    @JvmStatic
    external fun surfaceDerivedLayout(appId: String): String?

    @JvmStatic
    external fun onSurfaceClosed(appId: String, id: String, reason: String): Boolean

    /**
     * The aside slot's controls and the moves between main and aside: `focus` (arg: surface
     * id), `collapse`/`restore`/`maximize`/`unmaximize` (arg: slot kind), `unregister` (arg:
     * surface id), `promote` (this aside app to main), `demote` (this main app; arg: edge).
     */
    @JvmStatic
    external fun asideCommand(appId: String, command: String, arg: String): Boolean

    /** Shows `lingxia.yaml` panel [surfaceId] (lxapp content) and opens its lxapp as that panel. */
    @JvmStatic
    external fun openDeclaredPanel(surfaceId: String, edge: String): Boolean

    /** Ends the lxapp a declared panel showed. */
    @JvmStatic
    external fun closeDeclaredPanel(appId: String): Boolean

    /**
     * Handle AppLink URL by passing the full URL to native layer.
     * @param applinkUrl The full AppLink URL (e.g., "https://www.lingxia.app/lxapp/shop/pages/detail?id=42")
     * @return 1 = handled, 0 = ignored, -1 = rejected
     */
    @JvmStatic
    external fun onAppLinkReceived(applinkUrl: String): Int

    /**
     * Open what a local-notification tap was carrying.
     * @param activationToken Opaque token from the notification payload
     * @return 1 = dispatched, 0 = the token no longer resolves
     */
    @JvmStatic
    external fun onNotificationActivated(activationToken: String): Int

    /**
     * Get current active LxApp info from Rust stack
     * @return CurrentLxApp with appId, path and sessionId, or empty if no active LxApp
     */
    @JvmStatic
    external fun getCurrentLxApp(): CurrentLxApp?

    /**
     * Get runtime session id for a specific LxApp.
     * @return session id, or 0 if unavailable
     */
    @JvmStatic
    external fun getLxAppSessionId(appId: String): Long

    /**
     * Re-measure host chrome (navbar, tab bar, capsule) and publish the
     * Page Chrome snapshot the View reads.
     */
    @JvmStatic
    external fun syncLxAppHostUI(appId: String): Boolean

    /**
     * Callback function for async operations
     * @param id Callback ID for correlating with pending operation
     * @param success Whether the operation completed successfully
     * @param data When success=true: JSON payload; when success=false: error code string
     * @return true if callback was handled, false otherwise
     */
    @JvmStatic
    external fun onCallback(id: Long, success: Boolean, data: String): Boolean

    @JvmStatic
    external fun onAudioPcm(id: Long, rate: Int, bytes: ByteArray): Boolean

    /**
     * Binary callback for [AppScreenshot.captureWindow]. Avoids Base64 + JSON overhead
     * and lets GPU/CPU surface compositing consume raw RGBA pixels directly.
     * @param format 0 = PNG bytes, 1 = premultiplied RGBA_8888 raw pixels
     */
    @JvmStatic
    external fun onAppScreenshotResult(
        callbackId: Long,
        ok: Boolean,
        format: Int,
        width: Int,
        height: Int,
        bytes: ByteArray,
        surfacesJson: String,
        error: String
    )

    /**
     * Returns a bitmask of host app capabilities.
     * Check against Lingxia.CAP_* constants to determine enabled host capabilities.
     */
    @JvmStatic
    external fun getAppCapabilities(): Int

    @JvmStatic
    external fun shouldEnableWebViewDebugging(): Boolean

    /**
     * Notify native layer that app entered foreground
     * Called from LxAppActivity.onStart
     * @param lxappId The ID of the lxapp
     */
    @JvmStatic
    external fun onAppShow(lxappId: String)

    /**
     * Notify native layer that app entered background
     * Called from LxAppActivity.onStop
     * @param lxappId The ID of the lxapp
     */
    @JvmStatic
    external fun onAppHide(lxappId: String)
}

/** How waiting for a page's view ended. */
internal fun interface PageViewCallback {
    /** [status]: 0 ready ([view] set), 1 failed, 2 the page is gone. */
    fun onResult(view: android.view.View?, status: Int)

    companion object {
        const val READY = 0
        const val FAILED = 1
        const val GONE = 2
    }
}
