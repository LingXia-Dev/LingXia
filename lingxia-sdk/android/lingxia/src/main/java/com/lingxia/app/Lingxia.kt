package com.lingxia.app

import android.app.Activity
import android.app.ActivityManager
import android.app.Application
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.util.Log
import androidx.annotation.StringRes
import androidx.appcompat.app.AppCompatActivity
import com.lingxia.lxapp.LxAppActivity
import com.lingxia.lxapp.LxApp
import com.lingxia.lxapp.LxAppBrowser
import com.lingxia.lxapp.SplashOverlay
import com.lingxia.app.media.UrlPlayerEngineFactory
import java.net.URISyntaxException
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Top-level entry point for the LingXia host SDK. Operations scoped to the
 * host application (process, window, external URL handoff, lifecycle) live
 * here. LxApp-scope bridge APIs live in [com.lingxia.lxapp.LxApp].
 */
object Lingxia {
    private const val TAG = "LingXia.Lingxia"
    // Delay killProcess on exit until ATM has processed the task removal — killing
    // in the same tick races with ATM and the system relaunches the LAUNCHER.
    private const val EXIT_KILL_DELAY_MS = 150L

    const val CAP_BROWSER: Int = 0x1
    const val CAP_NOTIFICATIONS: Int = 0x2
    const val CAP_TERMINAL: Int = 0x4
    const val CAP_PROXY: Int = 0x8

    @JvmField var capabilities: Int = 0

    @Volatile
    private var urlPlayerEngineFactoryRef: UrlPlayerEngineFactory? = null

    /**
     * 注册 URL 播放引擎工厂。传 `null` 恢复默认 ExoPlayer。
     *
     * 必须在主线程调用。Last-write-wins，可重复调用（幂等覆盖）。
     * 这是字段写入，允许紧挨 [quickStart] 之前，或放在其 trailing lambda 里。
     * 不要在这一行 `loadLibrary`。
     * 每个 LxMediaPlayer 在构造时 snapshot 当前值；已构造实例不会热切换。
     */
    @JvmStatic
    fun setUrlPlayerEngineFactory(factory: UrlPlayerEngineFactory?) {
        check(Looper.myLooper() == Looper.getMainLooper()) {
            "setUrlPlayerEngineFactory must be called on the main thread"
        }
        urlPlayerEngineFactoryRef = factory
        Log.i(TAG, "urlPlayerEngineFactory=${factory?.javaClass?.name ?: "null (ExoPlayer)"}")
    }

    @JvmStatic
    internal fun urlPlayerEngineFactory(): UrlPlayerEngineFactory? = urlPlayerEngineFactoryRef

    /**
     * Runs [gate] each time an lx API needs a permission it lacks; `null`
     * prompts directly. Last write wins.
     */
    @JvmStatic
    fun setPermissionGate(gate: PermissionGate?) {
        PermissionGates.gate = gate
    }

    // Marks an Intent the runtime accepted, so the cold-start dispatch and the
    // lifecycle callback cannot deliver the same tap twice.
    private const val APPLINK_CONSUMED_EXTRA = "com.lingxia.app.APPLINK_CONSUMED"
    /** Set by the notification tap activity on a cold-start entry Intent. */
    const val NOTIFICATION_TOKEN_EXTRA = "com.lingxia.app.NOTIFICATION_TOKEN"
    private const val NOTIFICATION_CONSUMED_EXTRA = "com.lingxia.app.NOTIFICATION_CONSUMED"
    private const val HIGH_TEXT_CONTRAST_ENABLED = "high_text_contrast_enabled"

    @Volatile
    private var appLinkDeliveryEnabled: Boolean = true

    private val hostAddonInstalled = AtomicBoolean(false)
    private var appContext: Context? = null
    private var lastResumedActivity: Activity? = null
    @Volatile
    private var lifecycleCallbacksRegistered: Boolean = false
    // Main-thread only, like every ActivityLifecycleCallbacks method.
    private val startedActivities = mutableSetOf<Activity>()
    /** No activity is on screen, so none can show a prompt. False until one has been. */
    @Volatile
    internal var inBackground: Boolean = false
        private set

    /**
     * Product-app entry point. Loads liblingxia, registers the host crate's addon and routes
     * (its `lingxia::host!`), initializes the runtime and opens the home LxApp.
     *
     * Pass `deliverAppLinks = false` to take inbound links over natively: the SDK then hands no
     * https Intent to the runtime and leaves the Intent untouched for the host to read.
     */
    @JvmStatic
    @JvmOverloads
    fun quickStart(
        activity: AppCompatActivity,
        deliverAppLinks: Boolean = true,
    ) {
        appLinkDeliveryEnabled = deliverAppLinks
        activity.addOnNewIntentListener { intent ->
            // A link can arrive while startup still waits for the native handler.
            if (deliverAppLinks && LxApp.homeAppId == null &&
                intent.action == Intent.ACTION_VIEW && intent.data?.scheme == "https"
            ) {
                activity.setIntent(intent)
            }
            handleAppLink(intent)
        }
        if (LxApp.homeAppId != null) {
            // Warm relaunch: the runtime is up; resume the live app, else open home.
            openHomeFrom(activity)
            return
        }
        // Cold start: put the cover on screen first — as this activity's own
        // content, built from resources alone, so the system splash exits
        // onto it. Everything else is deferred two frames and runs under the
        // cover: even loading the native library belongs there, because all
        // of it blocks the main thread, and every blocked millisecond before
        // the first frame is the system splash lingering on screen.
        SplashOverlay.attachBootstrap(activity)
        activity.window.decorView.postDelayed({
            if (!NativeApi.ensureLoaded()) {
                throw IllegalStateException("Failed to load native library 'lingxia'")
            }
            if (hostAddonInstalled.compareAndSet(false, true)) {
                try {
                    NativeApi.registerHostAddon()
                } catch (error: Throwable) {
                    hostAddonInstalled.set(false)
                    throw error
                }
            }
            SplashOverlay.markLaunchFace(activity)
            // A dev session's bundle comes over the network; fetch it off the main
            // thread so the cover keeps drawing and input is never held.
            val ctx = activity.applicationContext
            com.lingxia.lxapp.DevPairingManager.bootstrapBeforePrefetch(ctx, activity.intent)
            Thread({
                try {
                    NativeApi.prepareDevBundles(ctx.filesDir.absolutePath, ctx.cacheDir.absolutePath, ctx.assets, ctx, getPreferredLanguages())
                } catch (error: Throwable) {
                    Log.w(TAG, "Dev bundle prefetch failed; init pulls it", error)
                }
                android.os.Handler(android.os.Looper.getMainLooper()).post {
                    initializeRuntime(activity)
                    com.lingxia.lxapp.DevPairingManager.startBrowsing(ctx)
                    openHomeFrom(activity)
                }
            }, "lingxia-dev-bundles").start()
        }, 32L)
    }

    internal fun restartFromLauncher(activity: Activity) {
        val launchIntent = activity.packageManager.getLaunchIntentForPackage(activity.packageName)
        if (launchIntent == null) {
            Log.e(TAG, "Cannot restore LxApp: host has no launcher activity")
        } else {
            // The retained activity intents contain sessions from the dead process.
            // Start through the host hook instead of initializing a runtime without its addon.
            launchIntent.flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK
            Log.i(TAG, "Restoring LxApp through host launcher after process death")
            activity.startActivity(launchIntent)
        }
        activity.finish()
    }

    private fun openHomeFrom(activity: AppCompatActivity) {
        val existingLxAppActivity = LxApp.getCurrentActivity()?.takeUnless {
            it.isFinishing || it.isDestroyed
        }
        if (LxApp.homeAppId == null) return
        bootstrapHome(existingLxAppActivity?.taskId, NativeApi::openInitialHome, LxApp::openHome) {
            // On a cold start the creation callback ran before the handlers existed.
            handleAppLink(activity.intent)
            handleNotificationActivation(activity.intent)
        }
        if (SplashOverlay.launchActive()) {
            // Keep the bootstrap-to-home handoff still while the launch
            // cover or theme starting window is waiting for content.
            activity.overridePendingTransition(0, 0)
        }
        // A launcher tap or a link that arrives while the app is running can create another
        // bootstrap Activity above the live LxAppActivity — whatever its intent, it has no
        // content of its own. Discard it and reveal the live LxApp surface instead of leaving
        // the launch colour on top of the app.
        when (bootstrapHandoff(activity.isTaskRoot, activity.taskId, existingLxAppActivity?.taskId)) {
            BootstrapHandoff.STAY -> watchForHome(activity)
            BootstrapHandoff.FINISH -> activity.finish()
            BootstrapHandoff.RAISE_APP_TASK_AND_FINISH -> {
                existingLxAppActivity?.let { raiseTask(activity, it.taskId) }
                activity.finish()
            }
        }
    }

    /** [activity] stays under the app: should it come to the front without one, home opens again. */
    private fun watchForHome(activity: AppCompatActivity) {
        activity.lifecycle.addObserver(
            BootstrapHomeWatch(
                homePresent = { activity.isFinishing || LxApp.getCurrentActivity() != null },
                startPendingMs = LxApp::activityStartPendingMs,
                reopenHome = {
                    Log.w(TAG, "Launch screen in front without home; opening home again")
                    bootstrapHome(null, NativeApi::openInitialHome, LxApp::openHome)
                },
            )
        )
    }

    private fun raiseTask(context: Context, taskId: Int) {
        val manager = context.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager ?: return
        manager.appTasks.firstOrNull { task ->
            val info = task.taskInfo
            val id = if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.Q) {
                info.taskId
            } else {
                @Suppress("DEPRECATION")
                info.id
            }
            id == taskId
        }?.moveToFront()
    }

    @JvmStatic
    internal fun initializeRuntime(context: Context) {
        synchronized(this) {
            if (appContext != null && LxApp.homeAppId != null) {
                Log.d(TAG, "Lingxia already successfully initialized, skipping")
                return
            }
            val ctx = context.applicationContext
            if (appContext == null) {
                appContext = ctx
            }

            if (!lifecycleCallbacksRegistered) {
                lifecycleCallbacksRegistered = registerActivityLifecycleCallbacks(ctx)
                // Registration runs from an already-started activity (the
                // bootstrap one); count it, or its stop would read as the
                // process leaving the foreground. initializeRuntime is called
                // from that activity's onCreate, on the main thread, like the
                // lifecycle callbacks that own this set.
                if (android.os.Looper.getMainLooper() != android.os.Looper.myLooper()) {
                    Log.w(TAG, "initializeRuntime off the main thread; foreground state may drift")
                }
                val owner = context as? androidx.lifecycle.LifecycleOwner
                if (lifecycleCallbacksRegistered &&
                    owner?.lifecycle?.currentState?.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED) == true
                ) {
                    (context as? Activity)?.let(startedActivities::add)
                }
            }

            com.lingxia.lxapp.WebViews.module()?.initialize(ctx) { perms, done ->
                val hostActivity = LxApp.getCurrentActivity()?.takeUnless { it.isFinishing || it.isDestroyed }
                    ?: lastResumedActivity?.takeUnless { it.isFinishing || it.isDestroyed }
                if (hostActivity == null) {
                    done(false)
                } else {
                    PermissionManager.ensureWebPermissions(hostActivity, perms, done)
                }
            }

            // Same tablet breakpoint as NavigationBar. Set before init so the
            // first tab-bar snapshot already uses the pad strip capacity.
            NativeApi.setPad(ctx.resources.configuration.smallestScreenWidthDp >= 600)
            pushHostHighContrast(ctx)

            val initResultString = NativeApi.lingxiaInit(
                ctx.filesDir.absolutePath,
                ctx.cacheDir.absolutePath,
                ctx.assets,
                ctx,
                getPreferredLanguages()
            )

            if (initResultString != null) {
                LxApp.homeAppId = initResultString
                // The language may have changed while no process ran, as the phone's can.
                displayLanguageChanged()
                capabilities = NativeApi.getAppCapabilities()
                if (NativeApi.shouldEnableWebViewDebugging()) {
                    enableWebViewDebugging()
                }
                val host = (context as? Activity) ?: lastResumedActivity
                host?.let { com.lingxia.lxapp.DevServiceMark.attach(it) }
            } else {
                LxLog.e(TAG, "Failed to get home app details from native init.")
            }

            if (context is AppCompatActivity) {
                LxAppActivity.configureTransparentSystemBars(context)
            }
        }
    }

    @JvmStatic
    fun enableWebViewDebugging() {
        com.lingxia.lxapp.WebViews.module()?.enableDebugging()
    }

    @JvmStatic
    fun getDisplayLanguage(): String {
        if (LxApp.homeAppId != null && NativeApi.ensureLoaded()) {
            return NativeApi.getDisplayLanguage()
        }
        return getSystemLocale()
    }

    /**
     * The runtime's call, on the thread that changed the language. Posted, so that the change is
     * done before the new names are asked for.
     */
    @JvmStatic
    @JvmName("displayLanguageChanged")
    internal fun displayLanguageChanged() {
        val context = appContext ?: return
        android.os.Handler(android.os.Looper.getMainLooper()).post {
            NotificationChannels.rename(context)
            LxApp.getCurrentActivity()?.refreshShellConfiguration()
        }
    }

    /**
     * SDK string in the product display language, not the process locale.
     * Android resource lookup follows the Activity configuration; display
     * language is a LingXia preference that can disagree with it.
     */
    @JvmStatic
    @JvmName("localizedString")
    internal fun localizedString(context: Context, @StringRes id: Int, vararg args: Any): String {
        val resources = localizedContext(context).resources
        // Without arguments the text is no format: a '%' in it stands for itself.
        return if (args.isEmpty()) resources.getString(id) else resources.getString(id, *args)
    }

    /** [context] in the product display language, for platform formatters that take one. */
    internal fun localizedContext(context: Context): Context {
        val config = Configuration(context.resources.configuration)
        config.setLocale(displayLocale())
        return context.createConfigurationContext(config)
    }

    // The host has narrowed it to a product language; resource lookup picks the nearest values-*.
    internal fun displayLocale(): Locale =
        Locale.forLanguageTag(getDisplayLanguage().replace('_', '-'))

    /** The user's preferred languages, `,`-joined, most preferred first. */
    private fun getPreferredLanguages(): String {
        if (android.os.Build.VERSION.SDK_INT >= 24) {
            val list = android.os.LocaleList.getDefault().toLanguageTags()
            if (list.isNotEmpty()) return list
        }
        return getSystemLocale()
    }

    private fun getSystemLocale(): String {
        return try {
            java.util.Locale.getDefault().toLanguageTag()
        } catch (e: Exception) {
            Log.w(TAG, "Failed to get system locale, using default", e)
            "en-US"
        }
    }

    /** Application context registered during [initializeRuntime]. */
    @JvmStatic
    fun applicationContext(): Context? = appContext

    /** Like [applicationContext] but throws if the SDK is not initialized. */
    @JvmStatic
    fun getApplicationContext(): Context =
        appContext ?: throw IllegalStateException("Lingxia not initialized")

    /**
     * The most recent foreground Activity of any type — surfaces non-LxAppActivity
     * hosts (e.g. an app embedding LingXia inside a custom AppCompatActivity).
     */
    @JvmStatic
    fun getLastResumedActivity(): Activity? = lastResumedActivity

    /** JNI entry: terminate the host process. Called from Rust via lx.control.exit. */
    @JvmStatic
    fun exitApp(): Boolean {
        val activity = LxApp.getCurrentActivity() ?: (appContext as? Activity)
        if (activity == null) {
            Log.w(TAG, "exitApp failed: no active Activity")
            return false
        }
        val doExit = {
            activity.finishAffinity()
            // Drop the task from recents — finishAffinity alone leaves it lingering.
            (activity.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager)
                ?.appTasks?.forEach { it.finishAndRemoveTask() }
            // Kill the process so the native runtime is reset; otherwise the next
            // launch restores the lxapp's previous page instead of opening home.
            Handler(Looper.getMainLooper()).postDelayed(
                { Process.killProcess(Process.myPid()) },
                EXIT_KILL_DELAY_MS,
            )
        }
        if (Looper.myLooper() == Looper.getMainLooper()) {
            doExit()
        } else {
            activity.runOnUiThread { doExit() }
        }
        return true
    }

    /**
     * JNI entry for `lx.openExternal`: answers [callbackId] once the system has taken [uri],
     * or with business code 1006 when no app on this device opens it.
     */
    @JvmStatic
    fun openExternal(uri: String, callbackId: Long) {
        val activity = LxApp.getCurrentActivity()
        val context: Context = activity ?: appContext ?: run {
            NativeApi.onCallback(callbackId, false, "1000")
            return
        }
        val open = {
            val opened = launchExternalUrl(context, uri, 0)
            NativeApi.onCallback(callbackId, opened, if (opened) "" else "1006")
        }
        if (activity != null) activity.runOnUiThread { open() } else open()
    }

    /** JNI entry: open an arbitrary URI. Returns the in-app tab id when one was named. */
    @JvmStatic
    fun launchWithUrl(
        uri: String,
        target: String = "external",
        ownerAppId: String = "",
        ownerSessionId: Long = 0L
    ): String {
        Log.d(TAG, "launchWithUrl called with ${loggableUrl(uri)}, target: $target")
        // Mobile uses a single in-app browser experience: "self",
        // "new_browser_tab" and "aside" all open there; an aside tab carries
        // the aside flag so compact chrome applies its one-row group policy.
        val isAside = target == "aside"
        val inAppBrowserTarget = target == "self" || target == "new_browser_tab" || isAside
        if (inAppBrowserTarget && (capabilities and CAP_BROWSER) != 0) {
            val activity = LxApp.getCurrentActivity()
            if (activity != null) {
                val current = NativeApi.getCurrentLxApp()
                val fallbackOwnerAppId = current?.appId ?: activity.getAppId()
                val resolvedOwnerAppId = ownerAppId.takeIf { it.isNotBlank() } ?: fallbackOwnerAppId
                val resolvedOwnerSessionId = when {
                    ownerSessionId > 0L -> ownerSessionId
                    current != null &&
                        current.appId == resolvedOwnerAppId &&
                        current.sessionId > 0L -> current.sessionId
                    resolvedOwnerAppId.isNotBlank() -> NativeApi.getLxAppSessionId(resolvedOwnerAppId)
                    else -> 0L
                }
                if (resolvedOwnerAppId.isBlank() || resolvedOwnerSessionId <= 0L) {
                    Log.w(
                        TAG,
                        "launchWithUrl target=in_app: invalid owner appId=$resolvedOwnerAppId session=$resolvedOwnerSessionId"
                    )
                    activity.runOnUiThread {
                        if (!launchExternalUrl(activity, uri, 0)) {
                            Log.w(TAG, "No external handler for ${loggableUrl(uri)}")
                        }
                    }
                    return ""
                }
                val tabId = if (isAside) {
                    NativeApi.openAsideBrowserTab(resolvedOwnerAppId, resolvedOwnerSessionId, uri)
                } else {
                    NativeApi.openBrowserTab(resolvedOwnerAppId, resolvedOwnerSessionId, uri)
                }
                if (tabId.isNullOrBlank()) {
                    Log.w(
                        TAG,
                        "launchWithUrl target=in_app: openBrowserTab failed appId=$resolvedOwnerAppId session=$resolvedOwnerSessionId"
                    )
                    activity.runOnUiThread {
                        if (!launchExternalUrl(activity, uri, 0)) {
                            Log.w(TAG, "No external handler for ${loggableUrl(uri)}")
                        }
                    }
                    return ""
                }
                activity.runOnUiThread {
                    LxAppBrowser.show(activity, tabId, uri)
                }
                return tabId
            }
            Log.w(TAG, "launchWithUrl target=in_app: no current activity")
        }
        if (inAppBrowserTarget && (capabilities and CAP_BROWSER) == 0) {
            Log.d(TAG, "launchWithUrl target=in_app: browser capability disabled; opening externally")
        }
        val activity = LxApp.getCurrentActivity()
        if (activity != null) {
            activity.runOnUiThread {
                if (!launchExternalUrl(activity, uri, 0)) {
                    Log.w(TAG, "No external handler for ${loggableUrl(uri)}")
                }
            }
            return ""
        }
        val ctx = appContext ?: run {
            Log.w(TAG, "launchWithUrl: Lingxia not initialized")
            return ""
        }
        if (!launchExternalUrl(ctx, uri, 0)) {
            Log.w(TAG, "No external handler for ${loggableUrl(uri)}")
        }
        return ""
    }

    /** JNI entry: close a tab previously named by [launchWithUrl]. */
    @JvmStatic
    fun closeBrowserTab(tabId: String): Boolean {
        if (tabId.isBlank()) return false
        return NativeApi.browserTabClose(tabId)
    }

    /** JNI entry: present a tab previously named by [launchWithUrl]. */
    @JvmStatic
    fun activateBrowserTab(tabId: String): Boolean {
        if (tabId.isBlank()) return false
        val activity = LxApp.getCurrentActivity() ?: return false
        if (Looper.myLooper() == Looper.getMainLooper()) {
            return LxAppBrowser.show(activity, tabId)
        }
        val shown = AtomicBoolean(false)
        val latch = CountDownLatch(1)
        activity.runOnUiThread {
            try {
                shown.set(LxAppBrowser.show(activity, tabId))
            } finally {
                latch.countDown()
            }
        }
        return try {
            latch.await(1, TimeUnit.SECONDS) && shown.get()
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            false
        }
    }

    internal fun loggableUrl(uri: String): String {
        val address = try {
            java.net.URI(uri)
        } catch (_: URISyntaxException) {
            return "?"
        }
        val scheme = address.scheme?.lowercase() ?: return "?"
        if ((scheme == "lx" || scheme == "lingxia") && uri.startsWith("//", scheme.length + 1)) {
            return uri.substringBefore('?').substringBefore('#')
        }
        val host = address.host
        return if (host != null && (scheme == "http" || scheme == "https")) "$scheme://$host" else "$scheme:"
    }

    private fun launchExternalUrl(context: Context, uri: String, depth: Int): Boolean {
        if (depth > 2) return false
        return try {
            if (uri.startsWith("intent://", ignoreCase = true)) {
                val parsedIntent = Intent.parseUri(uri, Intent.URI_INTENT_SCHEME).apply {
                    val grantFlags = Intent.FLAG_GRANT_READ_URI_PERMISSION or
                        Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
                        Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION or
                        Intent.FLAG_GRANT_PREFIX_URI_PERMISSION
                    addCategory(Intent.CATEGORY_BROWSABLE)
                    component = null
                    selector = null
                    clipData = null
                    flags = (flags and grantFlags.inv()) or Intent.FLAG_ACTIVITY_NEW_TASK
                }
                try {
                    context.startActivity(parsedIntent)
                    true
                } catch (_: ActivityNotFoundException) {
                    val fallbackUrl = parsedIntent.getStringExtra("browser_fallback_url")
                    if (!fallbackUrl.isNullOrBlank()) {
                        return launchExternalUrl(context, fallbackUrl, depth + 1)
                    }
                    false
                }
            } else {
                val intent = Intent(Intent.ACTION_VIEW, android.net.Uri.parse(uri)).apply {
                    addCategory(Intent.CATEGORY_BROWSABLE)
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                try {
                    context.startActivity(intent)
                    true
                } catch (_: ActivityNotFoundException) {
                    false
                }
            }
        } catch (e: URISyntaxException) {
            LxLog.e(TAG, "Invalid intent URI")
            false
        } catch (e: Exception) {
            // Its message may name the whole address.
            LxLog.e(TAG, "Failed to open ${loggableUrl(uri)}: ${e.javaClass.simpleName}")
            false
        }
    }

    /**
     * Hands an inbound https Intent to the runtime.
     *
     * The SDK calls this at activity creation and for new Intents on the launcher. An accepted Intent is
     * not delivered again; one it could not take yet (`-1`) stays deliverable. Nothing is
     * delivered when the host started with `deliverAppLinks = false`.
     */
    @JvmStatic
    fun handleAppLink(intent: Intent?) {
        com.lingxia.lxapp.DevPairingManager.handleIntent(intent)
        if (!appLinkDeliveryEnabled || LxApp.homeAppId == null) return
        val data = intent?.data ?: return
        if (intent.action != Intent.ACTION_VIEW || data.scheme != "https") return
        if (intent.getBooleanExtra(APPLINK_CONSUMED_EXTRA, false)) return
        if (NativeApi.onAppLinkReceived(data.toString()) > 0) {
            intent.putExtra(APPLINK_CONSUMED_EXTRA, true)
        }
    }

    /**
     * Hands a cold-start notification tap to the runtime.
     *
     * The tap activity puts the token on the entry Intent when nothing is running yet. Marked
     * consumed on the Intent so a later lifecycle callback over the same Intent does not replay
     * it; the token itself is single-use in the host store either way.
     */
    @JvmStatic
    fun handleNotificationActivation(intent: Intent?) {
        val token = intent?.getStringExtra(NOTIFICATION_TOKEN_EXTRA)
            ?.takeIf { it.isNotEmpty() } ?: return
        if (intent.getBooleanExtra(NOTIFICATION_CONSUMED_EXTRA, false)) return
        if (LxApp.homeAppId == null) {
            // Runtime is not up yet. Leave the extra so initializeRuntime can
            // deliver the same Intent after lingxiaInit.
            return
        }
        intent.putExtra(NOTIFICATION_CONSUMED_EXTRA, true)
        NativeApi.onNotificationActivated(token)
    }

    /** A notification tap while the runtime is already up. */
    @JvmStatic
    fun deliverNotificationActivation(token: String) {
        if (token.isEmpty()) return
        NativeApi.onNotificationActivated(token)
    }

    private fun registerActivityLifecycleCallbacks(context: Context): Boolean {
        val application = context.applicationContext as? Application
        application?.registerActivityLifecycleCallbacks(object : Application.ActivityLifecycleCallbacks {
            override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) {
                handleAppLink(activity.intent)
                handleNotificationActivation(activity.intent)
                if (activity is LxAppActivity) {
                    LxApp.setCurrentActivity(activity)
                }
            }
            override fun onActivityResumed(activity: Activity) {
                lastResumedActivity = activity
                if (activity is LxAppActivity) {
                    LxApp.setCurrentActivity(activity)
                }
                com.lingxia.lxapp.DevServiceMark.attach(activity)
            }
            override fun onActivityDestroyed(activity: Activity) {
                com.lingxia.lxapp.DevServiceMark.detach(activity)
                if (lastResumedActivity === activity) lastResumedActivity = null
                if (activity is LxAppActivity) {
                    // Overlay panels leave its window before the window goes.
                    com.lingxia.lxapp.GpuOverlays.activityDestroyed(activity)
                    LxApp.clearCurrentActivity(activity)
                }
            }
            // Process-level foreground for lingxia::app::is_foreground. A
            // configuration change stops and restarts the activity; that is
            // not a background. Rust drops repeated values. Activities are the
            // only source: a process started without one (push, JobService)
            // stays at Rust's initial `true` until an activity starts and stops.
            override fun onActivityStarted(activity: Activity) {
                startedActivities += activity
                inBackground = false
                if (startedActivities.size == 1) NativeApi.onHostForegroundChanged(true)
            }
            override fun onActivityPaused(activity: Activity) {}
            override fun onActivityStopped(activity: Activity) {
                // One that started before registration is not in the set.
                startedActivities -= activity
                if (startedActivities.isEmpty() && !activity.isChangingConfigurations) {
                    inBackground = true
                    NativeApi.onHostForegroundChanged(false)
                }
            }
            override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) {}
        }) ?: run {
            Log.w(TAG, "Failed to register ActivityLifecycleCallbacks: Application not found")
            return false
        }
        // Application-level hook: an lxapp's localNightMode override pins the
        // activity's uiMode, so system dark toggles never reach the activity's
        // onConfigurationChanged. The application configuration is unaffected
        // by that override.
        var nightBit = application.resources.configuration.uiMode and
            android.content.res.Configuration.UI_MODE_NIGHT_MASK
        application.registerComponentCallbacks(object : android.content.ComponentCallbacks2 {
            override fun onTrimMemory(level: Int) {
                // UI_HIDDEN only reports that the app went to the background.
                if (level >= android.content.ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW &&
                    level != android.content.ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN) {
                    NativeApi.onMemoryPressure()
                }
            }
            override fun onConfigurationChanged(newConfig: android.content.res.Configuration) {
                NativeApi.onHostLocaleChanged(getPreferredLanguages())
                pushHostRegion(application)
                val newNightBit = newConfig.uiMode and
                    android.content.res.Configuration.UI_MODE_NIGHT_MASK
                if (newNightBit != nightBit) {
                    nightBit = newNightBit
                    NativeApi.onHostAppearanceChanged()
                }
            }
            override fun onLowMemory() { NativeApi.onMemoryPressure() }
        })
        pushHostRegion(application)
        pushHostHighContrast(application)
        runCatching {
            application.contentResolver.registerContentObserver(
                android.provider.Settings.Secure.getUriFor(HIGH_TEXT_CONTRAST_ENABLED),
                false,
                object : android.database.ContentObserver(Handler(Looper.getMainLooper())) {
                    override fun onChange(selfChange: Boolean) {
                        pushHostHighContrast(application)
                    }
                },
            )
        }
        val regionFilter = android.content.IntentFilter().apply {
            addAction(android.content.Intent.ACTION_TIMEZONE_CHANGED)
            addAction(android.content.Intent.ACTION_TIME_CHANGED)
            addAction(android.content.Intent.ACTION_DATE_CHANGED)
            addAction(android.content.Intent.ACTION_LOCALE_CHANGED)
        }
        val regionReceiver = object : android.content.BroadcastReceiver() {
            override fun onReceive(context: Context, intent: android.content.Intent) {
                if (intent.action == android.content.Intent.ACTION_LOCALE_CHANGED) {
                    NativeApi.onHostLocaleChanged(getPreferredLanguages())
                }
                pushHostRegion(application)
            }
        }
        if (android.os.Build.VERSION.SDK_INT >= 33) {
            application.registerReceiver(regionReceiver, regionFilter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            application.registerReceiver(regionReceiver, regionFilter)
        }
        return true
    }

    private fun pushHostRegion(context: Context) {
        val timeZone = java.util.TimeZone.getDefault().id
        val hourCycle = if (android.text.format.DateFormat.is24HourFormat(context)) "h23" else "h12"
        val firstWeekday = java.util.Calendar.getInstance().firstDayOfWeek
        NativeApi.onHostRegionChanged(timeZone, hourCycle, firstWeekday)
    }

    private fun pushHostHighContrast(context: Context) {
        val highContrast = runCatching {
            android.provider.Settings.Secure.getInt(context.contentResolver, HIGH_TEXT_CONTRAST_ENABLED, 0) == 1
        }.getOrDefault(false)
        NativeApi.onHostHighContrastChanged(highContrast)
    }
}
