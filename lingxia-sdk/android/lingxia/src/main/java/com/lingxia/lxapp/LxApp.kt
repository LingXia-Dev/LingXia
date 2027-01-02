package com.lingxia.lxapp

import com.lingxia.app.CurrentLxApp

import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.appcompat.app.AppCompatActivity
import androidx.appcompat.app.AppCompatDelegate
import com.lingxia.app.Lingxia
import com.lingxia.app.LxLog
import com.lingxia.app.NativeApi
import com.lingxia.app.UpdateManager
import java.util.concurrent.CountDownLatch
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

private fun Configuration.night(): Int = uiMode and Configuration.UI_MODE_NIGHT_MASK

internal fun Configuration.inScheme(dark: Boolean): Configuration = Configuration(this).apply {
    uiMode = (uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or
        if (dark) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
}

/**
 * The process's first WebView gives the activity new resources without the night mode AppCompat
 * put in them, and AppCompat looks again only when told of a configuration.
 */
internal fun AppCompatActivity.restoreNightMode() {
    val night = when (delegate.localNightMode) {
        AppCompatDelegate.MODE_NIGHT_YES -> Configuration.UI_MODE_NIGHT_YES
        AppCompatDelegate.MODE_NIGHT_NO -> Configuration.UI_MODE_NIGHT_NO
        else -> return
    }
    val current = resources.configuration
    if (current.night() != night) delegate.onConfigurationChanged(current)
}

/**
 * JNI bridge / static facade for LxApp-scope operations. Host-scope SDK APIs
 * live in [com.lingxia.app.Lingxia].
 */
object LxApp {
    private const val TAG = "LingXia.LxApp"

    /**
     * Chrome update arrived before an activity was hosting the lxapp. Rust keeps
     * the patch and the first presenter reads it, so this must stay separable
     * from the generic failure code (mirrors PRESENTER_UNAVAILABLE_CODE in rust).
     */
    internal const val PRESENTER_UNAVAILABLE = "1001"

    /** App id of the home LxApp, populated by the native layer during [Lingxia.initializeRuntime]. */
    @JvmStatic
    var homeAppId: String? = null
        internal set

    @Volatile private var currentActivity: LxAppActivity? = null
    private const val ACTIVITY_WAIT_MS = 10_000L
    /** Prompts raised before an activity could present them. Main thread only. */
    private val activityWaiters = ArrayList<(LxAppActivity?) -> Unit>()
    private val appearanceByApp = ConcurrentHashMap<String, Boolean>()
    private val activityStart = LxAppActivityStartGate()

    @JvmStatic
    internal fun setCurrentActivity(activity: LxAppActivity?) {
        // Application.onActivityCreated can run from super.onCreate, before
        // runtime validation or any presenter views have been constructed.
        if (activity != null && !activity.canPresentLxApp) return
        currentActivity = activity
        UpdateManager.init(activity)
        if (activity == null) return
        activity.restoreNightMode()
        GpuOverlays.restack()
        if (activityWaiters.isNotEmpty()) {
            val prompts = activityWaiters.toList()
            activityWaiters.clear()
            // After onCreate returns, so the content view exists.
            Handler(Looper.getMainLooper()).post {
                prompts.forEach { it(getCurrentActivity()) }
            }
        }
        val waiting = activityStart.activityReady()
        if (waiting.isEmpty()) return
        // Finish the initial page attachment before replaying queued navigation.
        // The runtime already took each held open; the activity only presents it.
        Handler(Looper.getMainLooper()).post {
            for (open in waiting) present(open)
        }
    }

    /**
     * Replay the stored scheme for a (re)created activity. Must run after the
     * activity's chrome views exist: applying runs synchronously on the main
     * thread and drives navbar/tabbar updates.
     */
    @JvmStatic
    internal fun replayStoredAppearance(activity: LxAppActivity) {
        appearanceByApp[activity.appId]?.let { dark -> applyAppearance(activity.appId, dark) }
    }

    @JvmStatic
    fun getCurrentActivity(): LxAppActivity? = currentActivity?.takeIf { it.canPresentLxApp }

    /**
     * Runs [block] on the main thread with the presenting activity. A prompt
     * raised during a cold start, such as an update-ready handler, arrives
     * before that activity exists, so wait for it; null after the timeout.
     */
    @JvmStatic
    internal fun withCurrentActivity(block: (LxAppActivity?) -> Unit) {
        val main = Handler(Looper.getMainLooper())
        main.post {
            val activity = getCurrentActivity()
            if (activity != null) {
                block(activity)
                return@post
            }
            activityWaiters.add(block)
            main.postDelayed({
                if (activityWaiters.remove(block)) block(null)
            }, ACTIVITY_WAIT_MS)
        }
    }

    // Document viewers report success synchronously from a blocking worker.
    internal fun awaitCurrentActivity(): LxAppActivity? {
        getCurrentActivity()?.let { return it }
        if (Looper.myLooper() == Looper.getMainLooper()) return null
        val ready = CountDownLatch(1)
        var result: LxAppActivity? = null
        withCurrentActivity {
            result = it
            ready.countDown()
        }
        return try {
            if (ready.await(ACTIVITY_WAIT_MS, TimeUnit.MILLISECONDS)) result else null
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            null
        }
    }

    internal fun clearCurrentActivity(activity: LxAppActivity) {
        if (currentActivity === activity) setCurrentActivity(null)
    }

    /** The lxapp's applied scheme, or null before one resolves. */
    @JvmStatic
    fun appearanceDarkFor(appId: String): Boolean? = appearanceByApp[appId]

    /** Whether what the host shows for [appId] is dark: in the app's scheme, else in [context]'s. */
    internal fun isDark(appId: String?, context: Context): Boolean =
        appId?.let(::appearanceDarkFor)
            ?: (context.resources.configuration.night() == Configuration.UI_MODE_NIGHT_YES)

    /** [config] in [appId]'s scheme, for a page: its own resources carry only the system's. */
    @JvmStatic
    @JvmName("inSchemeOf")
    internal fun inSchemeOf(appId: String?, config: Configuration): Configuration =
        appId?.let(::appearanceDarkFor)?.let(config::inScheme) ?: config

    @JvmStatic
    fun hostAppearanceDark(): Boolean {
        // Activity resources may already carry an lxapp-local night override.
        val resources = Lingxia.applicationContext()?.resources ?: return false
        return resources.configuration.night() == Configuration.UI_MODE_NIGHT_YES
    }

    @JvmStatic
    fun applyAppearance(appId: String, dark: Boolean): Boolean {
        val changed = appearanceByApp.put(appId, dark) != dark
        getCurrentActivity()?.let { activity ->
            activity.runOnUiThread {
                if (!activity.canPresentLxApp) return@runOnUiThread
                if (activity.getAppId() == appId) {
                    restyle(activity, appId, dark)
                } else if (changed) {
                    refreshLook(activity, appId, dark)
                    // Its page may still be in a pane beside another app's.
                    WebViews.applyAppearance(activity.window.decorView, appId, dark)
                }
            }
        }
        // Queued after the host restyle: the browser overlay sits over every
        // activity, follows its own built-in app, and must win the bars.
        LxAppBrowser.onAppearanceChanged()
        return true
    }

    /** The host's theme or the contrast changed: chrome on screen reads its colors again. */
    @JvmStatic
    fun hostRolesChanged() {
        Handler(Looper.getMainLooper()).post {
            getCurrentActivity()?.restyleOverlays()
            LxAppBrowser.onAppearanceChanged()
        }
    }

    /** Forget an app whose session ended; its next session applies afresh. */
    @JvmStatic
    fun clearAppearance(appId: String) {
        appearanceByApp.remove(appId)
    }

    private fun restyle(activity: LxAppActivity, appId: String, dark: Boolean) {
        if (activity.delegate.localNightMode == nightMode(dark)) {
            refreshLook(activity, appId, dark)
            return
        }
        SchemeFade.begin(activity) {
            val now = appearanceDarkFor(appId) ?: dark
            activity.delegate.localNightMode = nightMode(now)
            refreshLook(activity, appId, now)
        }
    }

    private fun nightMode(dark: Boolean): Int =
        if (dark) AppCompatDelegate.MODE_NIGHT_YES else AppCompatDelegate.MODE_NIGHT_NO

    /**
     * Main thread: [activity]'s main region is another app's from now on. The caller restyles
     * the chrome once the outgoing page is gone.
     */
    internal fun takeMainScheme(activity: LxAppActivity) {
        SchemeFade.cancel(activity)
        val mode = nightMode(appearanceDarkFor(activity.getAppId()) ?: return)
        if (activity.delegate.localNightMode == mode) return
        activity.delegate.localNightMode = mode
        activity.window.decorView.dispatchConfigurationChanged(activity.resources.configuration)
    }

    /** Pages, bars and overlays on [activity] take the scheme of their own app; [appId]'s changed. */
    private fun refreshLook(activity: LxAppActivity, appId: String, dark: Boolean) {
        // uiMode is a declared configChange, so nothing re-dispatches the
        // updated configuration to attached views; WebViews re-evaluate
        // prefers-color-scheme only when it reaches them.
        activity.window.decorView.dispatchConfigurationChanged(
            activity.resources.configuration
        )
        WebViews.applyAppearance(activity.window.decorView, appId, dark)
        LxAppActivity.updateNavBarUI(appId)
        LxAppActivity.updateTabBarUI(appId)
        activity.restyleOverlays()
    }

    /** Open [appId] at a route; blank means its initial route. */
    @JvmStatic
    fun open(appId: String, path: String) {
        val sessionId = NativeApi.getLxAppSessionId(appId)
        if (sessionId <= 0L) {
            LxLog.e(TAG, "Missing valid session for appId=$appId")
            return
        }
        openInCurrentActivity(LxAppActivityStartGate.Open(appId, path, sessionId))
    }

    /**
     * Runtime bridge entry (JNI): show [appId]. [webtag] names the page
     * instance the open is for; the activity presents the app's current page.
     */
    @JvmStatic
    fun show(appId: String, webtag: String, sessionId: Long, openMode: Int, panelId: String): Boolean {
        if (openMode == OPEN_MODE_PANEL) {
            val openAside = Runnable {
                val activity = getCurrentActivity()
                if (activity == null || sessionId <= 0L ||
                    NativeApi.onLxAppPageOpened(appId, webtag, sessionId).isBlank()) {
                    openInCurrentActivity(LxAppActivityStartGate.Open(appId, "", sessionId, webtag))
                    return@Runnable
                }
                activity.openAside(appId, sessionId)
            }
            if (Looper.myLooper() == Looper.getMainLooper()) openAside.run()
            else Handler(Looper.getMainLooper()).post(openAside)
            return true
        }
        if (openMode == OPEN_MODE_SHEET) {
            val activity = getCurrentActivity() ?: return false
            if (sessionId <= 0L) return false
            activity.runOnUiThread {
                if (NativeApi.onLxAppPageOpened(appId, webtag, sessionId).isBlank()) return@runOnUiThread
                activity.openSheet(appId, sessionId, panelId)
            }
            return true
        }
        openInCurrentActivity(LxAppActivityStartGate.Open(appId, "", sessionId, webtag))
        return true
    }

    /** `LxAppOpenMode::Panel`: the side panel. */
    private const val OPEN_MODE_PANEL = 1

    /** `LxAppOpenMode::Sheet`: mobile 70% bottom sheet. */
    private const val OPEN_MODE_SHEET = 2

    /** How long an LxAppActivity start already under way may still take. Main thread only. */
    @JvmStatic
    @JvmName("activityStartPendingMs")
    internal fun activityStartPendingMs(): Long = activityStart.pendingMs()

    @JvmStatic
    internal fun openHome() {
        val homeId = homeAppId
        if (homeId == null) {
            LxLog.e(TAG, "Native home app details not available. Cannot open home LxApp.")
            return
        }
        val sessionId = NativeApi.getLxAppSessionId(homeId)
        openInCurrentActivity(LxAppActivityStartGate.Open(homeId, "", sessionId, ""))
    }

    @JvmStatic
    internal fun closeWithSession(appId: String, sessionId: Long) {
        if (sessionId <= 0L) {
            LxLog.e(TAG, "Refusing to close LxApp without valid sessionId: appId=$appId")
            return
        }
        Log.d(TAG, "Closing LxApp with appId: $appId")
        // Resolved on the main thread, behind any open still queued there: a sheet whose
        // open has not run yet would otherwise miss this close and show after it.
        val close = Runnable {
            val activity = getCurrentActivity()?.takeIf { it.paneOf(appId) != null }
            if (activity != null) {
                activity.closeLxApp(appId, sessionId)
            } else {
                Log.w(TAG, "No matching activity for appId: $appId")
            }
        }
        if (Looper.myLooper() == Looper.getMainLooper()) close.run()
        else Handler(Looper.getMainLooper()).post(close)
    }

    @JvmStatic
    fun close(appId: String) {
        val activity = getCurrentActivity()?.takeIf { it.paneOf(appId) != null }
        val sessionId = activity?.paneOf(appId)?.currentSessionId ?: NativeApi.getLxAppSessionId(appId)
        if (sessionId <= 0L) {
            LxLog.e(TAG, "Missing valid session for close appId=$appId")
            return
        }
        closeWithSession(appId, sessionId)
    }

    /** Runtime bridge entry (called from Rust/JNI) with explicit session. */
    @JvmStatic
    fun close(appId: String, sessionId: Long) {
        closeWithSession(appId, sessionId)
    }

    /**
     * Runtime bridge entry (JNI): present the page instance [webtag] names. Without an activity
     * there is nothing to do yet: the runtime has already made it the app's current page, and
     * that is the page a new activity shows first.
     */
    @JvmStatic
    fun navigate(appId: String, webtag: String, animationTypeInt: Int): Boolean {
        val animationType = AnimationType.fromInt(animationTypeInt)
        Log.d(TAG, "navigate called for appId: $appId, page: $webtag, type: $animationType")
        val activity = getCurrentActivity()
        if (activity != null) {
            // The pane is looked up on the UI thread: a close of the app in front, queued just
            // before, is what puts this app back in the main pane.
            activity.runOnUiThread {
                activity.paneOf(appId)?.navigate(webtag, animationType)
                    ?: Log.w(TAG, "No pane shows appId: $appId")
            }
        } else {
            Log.d(TAG, "No activity yet; the next one shows appId: $appId, page: $webtag")
        }
        return true
    }

    /** Runtime signal (JNI): the home page finished its first render. */
    @JvmStatic
    fun onHomeFirstReady() {
        SplashOverlay.notifyHomeReady()
    }

    /**
     * Runtime signal (JNI): the home page is ready and the host has a campaign
     * to show before the launch layer lifts.
     */
    @JvmStatic
    fun showSplashCampaign(imagePath: String, durationMs: Int) {
        SplashOverlay.showCampaign(imagePath, durationMs)
    }

    /**
     * Runtime signal (JNI): the app's own appearance, pinned or following the
     * system (-1). Persisted with the system so the *next* launch — the splash
     * window the OS composes before any code runs included — resolves the same
     * night mode. Below API 31 there is no such lever, and a pinned app keeps
     * one launch frame in the system's appearance.
     */
    @JvmStatic
    fun setHostColorMode(mode: Int) {
        if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.S) return
        // The first call comes from bootstrap, before any activity exists, and it
        // carries the preference the launch starts from — the product's default
        // when the user never chose. The night mode is the application's, so the
        // application context serves when there is no activity yet.
        val context = getCurrentActivity() ?: Lingxia.applicationContext() ?: return
        val manager = context.getSystemService(android.app.UiModeManager::class.java) ?: return
        val nightMode = when (mode) {
            0 -> android.app.UiModeManager.MODE_NIGHT_NO
            1 -> android.app.UiModeManager.MODE_NIGHT_YES
            else -> android.app.UiModeManager.MODE_NIGHT_AUTO
        }
        runCatching { manager.setApplicationNightMode(nightMode) }
    }

    @JvmStatic
    fun updateTabBarUI(appId: String): Boolean {
        val activity = getCurrentActivity()?.takeIf { it.paneOf(appId) != null }
        return if (activity != null) {
            LxAppActivity.updateTabBarUI(appId)
        } else {
            // Normal before the activity mounts; it reads the state then.
            Log.d(TAG, "No matching activity for appId: $appId in updateTabBarUI")
            false
        }
    }

    /**
     * Async TabBar update for callers that await the real result
     * (lx.app.tabBar.update). Runs on the UI thread and reports
     * completion through NativeApi.onCallback — never blocks the caller.
     */
    @JvmStatic
    fun updateTabBarUIAsync(callbackId: Long, appId: String) {
        val activity = getCurrentActivity()?.takeIf { it.paneOf(appId) != null }
        if (activity == null) {
            Log.d(TAG, "No matching activity for appId: $appId in updateTabBarUIAsync")
            NativeApi.onCallback(callbackId, false, PRESENTER_UNAVAILABLE)
            return
        }
        activity.runOnUiThread {
            val updated = LxAppActivity.updateTabBarUI(appId)
            if (updated) {
                NativeApi.onCallback(callbackId, true, "{}")
            } else {
                NativeApi.onCallback(callbackId, false, "1000")
            }
        }
    }

    @JvmStatic
    fun updateNavBarUI(appId: String): Boolean {
        val activity = getCurrentActivity()?.takeIf { it.paneOf(appId) != null }
        return if (activity != null) {
            activity.runOnUiThread { LxAppActivity.updateNavBarUI(appId) }
            true
        } else {
            Log.d(TAG, "No matching activity for appId: $appId in updateNavBarUI")
            false
        }
    }

    @JvmStatic
    fun updateOrientationUI(appId: String): Boolean {
        val activity = getCurrentActivity()?.takeIf { it.paneOf(appId) != null }
        return if (activity != null) {
            activity.runOnUiThread { LxAppActivity.updateOrientationUI(appId) }
            true
        } else {
            Log.d(TAG, "No matching activity for appId: $appId in updateOrientationUI")
            false
        }
    }

    @JvmStatic
    fun getCapsuleRect(): String {
        val activity = getCurrentActivity() ?: return "{}"
        if (Looper.myLooper() == Looper.getMainLooper()) {
            return activity.getCapsuleRectJSON(activity.getAppId())
        }
        val result = AtomicReference("{}")
        val latch = CountDownLatch(1)
        activity.runOnUiThread {
            try {
                result.set(activity.getCapsuleRectJSON(activity.getAppId()))
            } finally {
                latch.countDown()
            }
        }
        try {
            latch.await(300, TimeUnit.MILLISECONDS)
        } catch (e: InterruptedException) {
            Thread.currentThread().interrupt()
        }
        return result.get()
    }

    private fun openInCurrentActivity(request: LxAppActivityStartGate.Open) {
        val appId = request.appId
        val sessionId = request.sessionId
        val webtag = request.webtag
        if (sessionId <= 0L) {
            LxLog.e(TAG, "Refusing to open LxApp without valid sessionId: appId=$appId")
            return
        }
        val openTask = Runnable {
            try {
                val resolvedPath = if (webtag != null) {
                    NativeApi.onLxAppPageOpened(appId, webtag, sessionId)
                } else {
                    NativeApi.onLxAppOpened(appId, request.path, sessionId)
                }
                if (resolvedPath.isBlank()) {
                    Log.w(TAG, "onLxAppOpened rejected open request (stale session?) appId=$appId sessionId=$sessionId")
                    return@Runnable
                }
                present(LxAppActivityStartGate.Open(appId, resolvedPath, sessionId, webtag))
            } catch (e: Exception) {
                LxLog.e(TAG, "Failed to open LxApp: ${e.message}")
            }
        }
        if (Looper.myLooper() == Looper.getMainLooper()) {
            openTask.run()
        } else {
            getCurrentActivity()?.runOnUiThread(openTask)
                ?: Handler(Looper.getMainLooper()).post(openTask)
        }
    }

    /** Shows an open the runtime has taken: in the current activity, else in one started for it. */
    private fun present(open: LxAppActivityStartGate.Open) {
        val activity = getCurrentActivity()
        if (activity != null) {
            activity.openLxApp(open.appId, open.sessionId)
            return
        }
        val ctx = Lingxia.applicationContext()
        if (ctx == null) {
            LxLog.e(TAG, "Lingxia not initialized; cannot start LxAppActivity")
            return
        }
        when (activityStart.request(open)) {
            LxAppActivityStartGate.Decision.START -> Unit
            LxAppActivityStartGate.Decision.COVERED -> return
            LxAppActivityStartGate.Decision.QUEUED -> {
                Log.d(TAG, "LxAppActivity is starting; holding open of appId=${open.appId}")
                return
            }
        }
        val intent = Intent(ctx, LxAppActivity::class.java).apply {
            putExtra(LxAppActivity.EXTRA_APP_ID, open.appId)
            putExtra(LxAppActivity.EXTRA_PATH, open.path)
            putExtra(LxAppActivity.EXTRA_SESSION_ID, open.sessionId)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        ctx.startActivity(intent)
    }
}

/** Snapshot of an LxApp's identity, returned by the native layer. */
data class LxAppInfo(
    val appName: String,
    val version: String,
    val releaseType: String,
    val cacheDir: String,
)
