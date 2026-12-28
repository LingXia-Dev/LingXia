package com.lingxia.lxapp.APIs

import android.app.Activity
import android.graphics.Color
import android.graphics.Outline
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.InsetDrawable
import android.graphics.drawable.RippleDrawable
import android.content.res.ColorStateList
import android.net.Uri
import android.os.Build
import android.util.Log
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewOutlineProvider
import android.view.ViewGroup
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebViewClient
import android.widget.FrameLayout
import android.widget.ImageView
import com.lingxia.app.Lingxia
import com.lingxia.app.LxLog
import com.lingxia.lxapp.CoverLayout
import com.lingxia.lxapp.SurfaceLine
import com.lingxia.lxapp.DevServiceMark
import com.lingxia.lxapp.LxApp
import com.lingxia.lxapp.GpuPage
import com.lingxia.lxapp.pause
import com.lingxia.lxapp.resume
import com.lingxia.lxapp.LxAppActivity
import com.lingxia.lxapp.WebViews
import com.lingxia.lxapp.R
import com.lingxia.lxapp.nameWhenAsked
import com.lingxia.lxapp.updateFrameLayoutParamsIfChanged
import com.lingxia.app.NativeApi
import com.lingxia.lxapp.NativeComponents.NativeBridge
import com.lingxia.lxapp.APIs.media.ImmersiveWindowUi
import com.lingxia.lxapp.chrome.OverlayPalette
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import kotlin.math.abs
import kotlin.math.roundToInt
import org.json.JSONObject

internal enum class SurfacePosition(val value: Int) {
    CENTER(0),
    BOTTOM(1),
    LEFT(2),
    RIGHT(3),
    TOP(4);

    companion object {
        fun fromInt(value: Int): SurfacePosition = when (value) {
            BOTTOM.value -> BOTTOM
            LEFT.value -> LEFT
            RIGHT.value -> RIGHT
            TOP.value -> TOP
            else -> CENTER
        }
    }
}

internal object LxAppSurface {
    private const val TAG = "LingXia.Surface"
    private const val CONTENT_PAGE = 0
    private const val CONTENT_URL = 1
    private const val KIND_WINDOW = 0
    private const val KIND_POPUP = 1
    private const val ROLE_MAIN = 0
    private const val ROLE_ASIDE = 1
    private const val ROLE_FLOAT = 2
    private const val MOUNT_RETRY_COUNT = 40
    private const val MOUNT_RETRY_DELAY_MS = 50L

    // Entry is mutable so window snapshot can be re-captured if show() is
    // called after a hide() that already restored the window (defensive: the
    // first snapshot is taken at open time and we hold onto it across the
    // surface's lifetime, but we lazily re-capture if it's ever been nulled).
    private class Entry(
        val id: String,
        val appId: String,
        val pageInstanceId: String?,
        val overlay: FrameLayout,
        /** A browser tab gets a new one after a crash. */
        var contentView: View,
        val browserTabId: String?,
        val fullScreen: Boolean,
        val modal: Boolean,
        /**
         * True only for explicitly immersive full-screen floats. Adaptive asides
         * use full-screen layout too, but keep Android system chrome visible and
         * present as a page-like drill-in.
         */
        val immersive: Boolean,
        /** Hosted as a tab of the activity's side panel, which owns its visibility. */
        val inAside: Boolean = false,
        /** The card, in the colour of what it holds. */
        val ground: GradientDrawable? = null,
        val line: SurfaceLine? = null,
        var windowSnapshot: ImmersiveWindowUi.Snapshot? = null,
    )

    private data class Request(
        val id: String,
        val appId: String,
        /** The lxapp session opening the surface; a URL surface's browser tab is owned by it. */
        val ownerSessionId: Long,
        val content: Int,
        /** Page content: the instance's webview tag, and the id its lifecycle reports take. */
        val webtag: String,
        val pageInstanceId: String,
        /** URL content: the document to load. */
        val url: String,
        val kind: Int,
        val width: Double,
        val height: Double,
        val widthRatio: Double,
        val heightRatio: Double,
        val position: SurfacePosition,
        val role: Int,
        val closeButton: Boolean,
        val dismissOnOutside: Boolean,
        val modal: Boolean,
        val ephemeralWebData: Boolean,
        val urlCallback: Boolean,
        val browserTabId: String? = null
    ) {
        /** What the surface shows, as log context. */
        val logPath: String get() = when {
            urlCallback -> "(a sign-in)"
            content == CONTENT_URL -> Lingxia.loggableUrl(url)
            else -> webtag
        }

        val hasStrip: Boolean get() = urlCallback
    }

    private enum class PendingVisibility {
        SHOW,
        HIDE
    }

    private val entries = LinkedHashMap<String, Entry>()
    private val pendingRequests = LinkedHashMap<String, Request>()
    private val pendingVisibility = LinkedHashMap<String, PendingVisibility>()
    // JNI entrypoints run on Rust worker threads while mount retries and layout
    // reconciliation run on the UI thread, so all three maps share one lock.
    private val stateLock = Any()
    @JvmStatic
    fun present(
        id: String,
        appId: String,
        ownerSessionId: Long,
        content: Int,
        webtag: String,
        pageInstanceId: String,
        url: String,
        kind: Int,
        width: Double,
        height: Double,
        widthRatio: Double,
        heightRatio: Double,
        position: Int,
        role: Int,
        closeButton: Boolean,
        dismissOnOutside: Boolean,
        modal: Boolean,
        ephemeralWebData: Boolean,
        urlCallback: Boolean
    ): Boolean {
        if (id.isBlank() || appId.isBlank() || ownerSessionId <= 0L) return false
        if (kind != KIND_POPUP && kind != KIND_WINDOW) return false
        if (content == CONTENT_PAGE && (webtag.isBlank() || pageInstanceId.isBlank())) return false
        if (content == CONTENT_URL && !isSupportedUrl(url, urlCallback)) return false
        if (content != CONTENT_PAGE && content != CONTENT_URL) return false
        val activity = LxApp.getCurrentActivity()
        // At a cold start Logic runs before the first activity: a sign-in waits for it.
        if (activity == null && !urlCallback) return false
        // Home owns what the host opens over any lxapp, as a sign-in's cover: it need not be on screen.
        if (activity != null && activity.paneOf(appId) == null && appId != LxApp.homeAppId) {
            LxLog.w(TAG, "present: active appId=${activity.getAppId()} does not match $appId", appId = appId)
            return false
        }

        val request = Request(
            id = id,
            appId = appId,
            ownerSessionId = ownerSessionId,
            content = content,
            webtag = webtag,
            pageInstanceId = pageInstanceId,
            url = url,
            kind = kind,
            width = width,
            height = height,
            widthRatio = widthRatio,
            heightRatio = heightRatio,
            position = SurfacePosition.fromInt(position),
            role = role,
            closeButton = closeButton,
            dismissOnOutside = dismissOnOutside,
            modal = modal,
            ephemeralWebData = ephemeralWebData,
            urlCallback = urlCallback
        )
        synchronized(stateLock) {
            pendingRequests[request.id] = request
        }
        if (activity != null) {
            showIn(activity, request)
            return true
        }
        LxApp.withCurrentActivity { first ->
            val waits = synchronized(stateLock) { pendingRequests.containsKey(id) }
            when {
                !waits -> Unit
                first != null && (first.paneOf(appId) != null || appId == LxApp.homeAppId) ->
                    showIn(first, request)
                else -> closePendingRequest(id, appId, "failed")
            }
        }
        return true
    }

    private fun showIn(activity: LxAppActivity, request: Request) {
        activity.runOnUiThread {
            if (request.content == CONTENT_URL) {
                val tabId = NativeApi.openStandaloneBrowserTab(
                    request.appId,
                    request.ownerSessionId,
                    request.url,
                    request.ephemeralWebData,
                    request.id
                )
                if (tabId.isNullOrBlank()) {
                    mount(
                        activity,
                        request,
                        createExternalWebView(
                            activity,
                            request.id,
                            request.url,
                            request.ephemeralWebData,
                            request.urlCallback
                        )
                    )
                } else {
                    val managedRequest = request.copy(browserTabId = tabId)
                    synchronized(stateLock) {
                        pendingRequests[request.id] = managedRequest
                    }
                    mountManagedUrlWhenReady(activity, managedRequest, 0)
                }
            } else {
                mountWhenReady(activity, request, 0)
            }
        }
    }

    private var lastPlanSequence = 0L

    private class QueuedPlan(val plan: JSONObject, val desiredIds: Set<String>, val sequence: Long)

    /** UI thread only: plans the core commits while one is being applied wait for it to finish. */
    private val queuedPlans = ArrayDeque<QueuedPlan>()
    private var applyingPlan = false

    /** Declared lxapp panels: surface id to the lxapp the side panel hosts for it. */
    private val declaredPanels = java.util.concurrent.ConcurrentHashMap<String, String>()

    /** The side panel's key for plan child [id]. */
    internal fun paneKey(id: String): String = declaredPanels[id] ?: id

    /** The plan child the side panel's pane [key] stands for. */
    internal fun planId(key: String): String =
        declaredPanels.entries.firstOrNull { it.value == key }?.key ?: key

    /**
     * Shows `lingxia.yaml` panel [surfaceId], whose content is lxapp [appId], in the side
     * panel: the runtime puts it in the graph and opens the lxapp as that panel.
     */
    @JvmStatic
    fun openManagedPanel(surfaceId: String, appId: String, edge: String): Boolean {
        if (surfaceId.isBlank() || appId.isBlank()) return false
        val previous = declaredPanels.put(surfaceId, appId)
        if (NativeApi.openDeclaredPanel(surfaceId, edge)) return true
        if (previous == null) declaredPanels.remove(surfaceId, appId) else declaredPanels[surfaceId] = previous
        return false
    }

    /** Ends declared panel [surfaceId]'s lxapp; the plan already dropped the panel. */
    @JvmStatic
    fun closeManagedPanel(surfaceId: String): Boolean {
        val appId = declaredPanels.remove(surfaceId) ?: return false
        return NativeApi.closeDeclaredPanel(appId)
    }

    @JvmStatic
    fun presentLayout(windowId: String, layoutJson: String): Boolean {
        if (windowId.isBlank() || layoutJson.isBlank()) return false
        val plan = try {
            JSONObject(layoutJson)
        } catch (error: Throwable) {
            LxLog.e(TAG, "presentLayout failed to parse windowId=$windowId", error)
            return false
        }

        val desiredIds = LinkedHashSet<String>()
        collectStringIds(plan, "mains", desiredIds)
        collectObjectIds(plan, "asides", desiredIds)
        collectObjectIds(plan, "floats", desiredIds)

        val activity = LxApp.getCurrentActivity() ?: return false
        val sequence = plan.optLong("sequence", 0L)
        activity.runOnUiThread {
            // Plans hop to the UI thread; one committed earlier on another thread can land late.
            if (sequence > 0L) {
                if (sequence < lastPlanSequence) return@runOnUiThread
                lastPlanSequence = sequence
            }
            queuedPlans.addLast(QueuedPlan(plan, desiredIds, sequence))
            // runOnUiThread runs inline here, so a plan committed in answer to this pass lands
            // inside it; it applies after, and the last plan applied is the newest.
            if (applyingPlan) return@runOnUiThread
            applyingPlan = true
            try {
                while (queuedPlans.isNotEmpty()) {
                    val next = queuedPlans.removeFirst()
                    if (next.sequence in 1 until lastPlanSequence) continue
                    applyQueuedPlan(activity, next)
                }
            } finally {
                applyingPlan = false
            }
        }
        return true
    }

    private fun applyQueuedPlan(activity: LxAppActivity, queued: QueuedPlan) {
        val desiredIds = queued.desiredIds
        activity.applyLayoutPlan(queued.plan)
        val (entriesToClose, pendingToClose) = synchronized(stateLock) {
            val mounted = entries.values
                .filter { entry ->
                    (entry.inAside || entry.fullScreen && entry.overlay.visibility == View.VISIBLE) &&
                        !desiredIds.contains(entry.id)
                }
                .map { it.id to it.appId }
            val pending = pendingRequests.values
                .filter { request ->
                    isFullScreenRequest(request) &&
                        !desiredIds.contains(request.id)
                }
                .map { it.id to it.appId }
            mounted to pending
        }
        entriesToClose.forEach { (id, ownerAppId) ->
            closeEntry(id, ownerAppId, "programmatic")
        }
        pendingToClose.forEach { (id, ownerAppId) ->
            closePendingRequest(id, ownerAppId, "programmatic")
        }
    }

    @JvmStatic
    fun close(id: String, appId: String, reason: String): Boolean {
        if (id.isBlank() || appId.isBlank()) return false
        val normalizedReason = normalizeReason(reason)
        val closing = Runnable {
            if (!closeEntry(id, appId, normalizedReason)) {
                if (!closePendingRequest(id, appId, normalizedReason)) {
                    NativeApi.onSurfaceClosed(appId, id, normalizedReason)
                }
            }
        }
        val activity = LxApp.getCurrentActivity()
        if (activity != null) {
            activity.runOnUiThread(closing)
            return true
        }
        if (synchronized(stateLock) { pendingRequests[id]?.appId != appId }) return false
        // The first activity may come at this moment and show it: the main thread puts them in order.
        return android.os.Handler(android.os.Looper.getMainLooper()).post(closing)
    }

    /**
     * Toggle the surface to visible without tearing it down. Leaves the page View
     * attached so the page state survives — a subsequent hide() then show()
     * round-trip restores the same scroll position, form input, and JS state.
     *
     * Also routes a page.lifecycle/state:active message through NativeBridge so
     * any native overlay components (video player, media swiper, ...) come back
     * online: their views are re-shown, blur is cleared, and components that
     * were playing before the matching hide() auto-resume. WebView.resume()
     * doesn't do this on its own (only pause() emits the inactive event).
     */
    @JvmStatic
    fun show(id: String, appId: String): Boolean {
        if (id.isBlank() || appId.isBlank()) return false
        val entry = synchronized(stateLock) { entries[id] }
        if (entry == null) {
            return setPendingVisibility(id, appId, PendingVisibility.SHOW)
        }
        if (entry.appId != appId) return false
        val activity = LxApp.getCurrentActivity() ?: return false
        activity.runOnUiThread {
            applyEntryVisibility(activity, entry, true)
        }
        return true
    }

    /**
     * Toggle the surface to hidden without tearing it down. The overlay is
     * collapsed visually but the WebView and page instance stay alive, so a
     * subsequent show() restores the same state instead of remounting.
     */
    @JvmStatic
    fun hide(id: String, appId: String): Boolean {
        if (id.isBlank() || appId.isBlank()) return false
        val entry = synchronized(stateLock) { entries[id] }
        if (entry == null) {
            return setPendingVisibility(id, appId, PendingVisibility.HIDE)
        }
        if (entry.appId != appId) return false
        val activity = LxApp.getCurrentActivity() ?: return false
        activity.runOnUiThread {
            applyEntryVisibility(activity, entry, false)
        }
        return true
    }

    private fun mountWhenReady(activity: Activity, request: Request, attempt: Int) {
        if (synchronized(stateLock) { !pendingRequests.containsKey(request.id) }) {
            return
        }
        val contentView = NativeApi.findPageViewByPageInstanceId(request.pageInstanceId)
        if (contentView == null) {
            if (attempt < MOUNT_RETRY_COUNT) {
                activity.window?.decorView?.postDelayed({ mountWhenReady(activity, request, attempt + 1) }, MOUNT_RETRY_DELAY_MS)
            } else {
                synchronized(stateLock) {
                    pendingRequests.remove(request.id)
                    pendingVisibility.remove(request.id)
                }
                LxLog.e(TAG, "present failed: page View not ready for ${request.webtag}", appId = request.appId, path = request.logPath)
                NativeApi.disposePageInstance(request.pageInstanceId, "failed")
                NativeApi.onSurfaceClosed(request.appId, request.id, "failed")
            }
            return
        }
        mount(activity, request, contentView)
    }

    private fun mountManagedUrlWhenReady(activity: Activity, request: Request, attempt: Int) {
        if (synchronized(stateLock) { !pendingRequests.containsKey(request.id) }) return
        val tabId = request.browserTabId ?: return
        val webView = NativeApi.findBrowserTabWebView(tabId)
        if (webView == null) {
            if (attempt < MOUNT_RETRY_COUNT) {
                activity.window?.decorView?.postDelayed(
                    { mountManagedUrlWhenReady(activity, request, attempt + 1) },
                    MOUNT_RETRY_DELAY_MS
                )
            } else {
                synchronized(stateLock) {
                    pendingRequests.remove(request.id)
                    pendingVisibility.remove(request.id)
                }
                NativeApi.browserTabClose(tabId)
                LxLog.e(TAG, "present failed: managed URL WebView not ready for tabId=$tabId", appId = request.appId, path = request.logPath)
                NativeApi.onSurfaceClosed(request.appId, request.id, "failed")
            }
            return
        }
        mount(activity, request, webView)
    }

    private fun mount(activity: Activity, request: Request, contentView: View) {
        closeEntry(request.id, request.appId, "programmatic", notifyNative = false)
        val requestedVisibility = synchronized(stateLock) {
            pendingRequests.remove(request.id)
            pendingVisibility.remove(request.id)
        }

        val rootView = activity.findViewById<ViewGroup>(android.R.id.content)
        if (rootView == null) {
            if (request.content == CONTENT_PAGE) {
                NativeApi.disposePageInstance(request.pageInstanceId, "failed")
            } else if (request.browserTabId != null) {
                NativeApi.browserTabClose(request.browserTabId)
            } else {
                (contentView as? android.webkit.WebView)?.let { it.stopLoading(); it.destroy() }
            }
            NativeApi.onSurfaceClosed(request.appId, request.id, "failed")
            return
        }
        (contentView.parent as? ViewGroup)?.removeView(contentView)

        if (request.role == ROLE_ASIDE && activity is LxAppActivity && activity.hasAsideRegion()) {
            mountInAside(activity, request, contentView)
            return
        }

        val fillsScreen = isFullScreenRequest(request)
        val usesDrillInChrome = usesDrillInChrome(request)
        val immersive = fillsScreen && !usesDrillInChrome
        val cornerRadiusPx = if (fillsScreen) 0f else dp(activity, 12).toFloat()

        val overlay = CoverLayout(activity).apply {
            covers = request.modal || fillsScreen
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
            isFocusable = false
            // No backdrop for full-screen surfaces: drill-in asides should feel
            // like a page, and immersive floats cover every edge by definition.
            setBackgroundColor(
                if (fillsScreen || !request.modal) Color.TRANSPARENT
                else Color.parseColor("#80000000")
            )
        }
        if (request.dismissOnOutside) {
            overlay.setOnClickListener { close(request.id, request.appId, "user") }
        }

        val seatedSheet = request.position == SurfacePosition.BOTTOM && !fillsScreen
        val ground = GradientDrawable()
        val surface = FrameLayout(activity).apply {
            background = ground.apply {
                setColor(floorColor(activity, request.appId, request.id))
                if (seatedSheet) {
                    // A bottom sheet sits on the screen edge (its background
                    // runs under the navigation bar), so only the top corners
                    // are cards' — rounded bottom corners would read as the
                    // sheet floating above a seam.
                    cornerRadii = floatArrayOf(
                        cornerRadiusPx, cornerRadiusPx, cornerRadiusPx, cornerRadiusPx,
                        0f, 0f, 0f, 0f
                    )
                } else {
                    cornerRadius = cornerRadiusPx
                }
            }
            if (seatedSheet) {
                // The drawable paints its per-corner radii correctly, but its
                // outline for them is a path — and clipToOutline silently
                // refuses to clip a path outline, which would let the WebView
                // paint the rounded top corners square. Provide the clip shape
                // explicitly: a round rect run one radius past the bottom
                // edge, so its bottom curvature never falls inside the view.
                outlineProvider = object : ViewOutlineProvider() {
                    override fun getOutline(view: View, outline: Outline) {
                        outline.setRoundRect(
                            0,
                            0,
                            view.width,
                            view.height + cornerRadiusPx.toInt(),
                            cornerRadiusPx
                        )
                    }
                }
            }
            if (!fillsScreen) {
                foreground = SurfaceLine(this, cornerRadiusPx, seatedSheet).apply {
                    setStroke(1, OverlayPalette.of(activity).separator)
                }
            }
            clipToOutline = Build.VERSION.SDK_INT >= Build.VERSION_CODES.LOLLIPOP
            // Full-screen drill-in surfaces are page-like, not cards. Keeping a
            // card elevation here can place the WebView above the back affordance
            // in Android's z ordering even when the button is added later.
            elevation = if (fillsScreen) 0f else dp(activity, 12).toFloat()
            isClickable = true
        }

        surface.addView(contentView, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.MATCH_PARENT
        ))
        val closeButton = if (request.closeButton) createSurfaceCloseButton(activity, request) else null
        closeButton?.let { surface.addView(it) }
        val layOut = {
            val shown = synchronized(stateLock) { entries[request.id] }?.contentView ?: contentView
            applySafeLayout(activity, rootView, overlay, surface, shown, closeButton, request)
        }

        layOut()
        ViewCompat.setOnApplyWindowInsetsListener(overlay) { _, _ ->
            layOut()
            WindowInsetsCompat.CONSUMED
        }
        // Insets can arrive before the new window dimensions are measured.
        overlay.addOnLayoutChangeListener { _, left, top, right, bottom, oldLeft, oldTop, oldRight, oldBottom ->
            if (right - left != oldRight - oldLeft || bottom - top != oldBottom - oldTop) {
                layOut()
            }
        }
        overlay.addView(surface)
        // Drill-in asides/windows are page-like, so they get a Back affordance.
        if (fillsScreen && usesDrillInChrome) {
            overlay.addView(createFullScreenEdgeSwipeView(activity, request))
            val backButton = createFullScreenBackButton(activity, request)
            overlay.addView(backButton)
            backButton.bringToFront()
        }
        rootView.addView(overlay)
        DevServiceMark.bringToFront(activity)
        ViewCompat.requestApplyInsets(overlay)

        if (contentView is com.lingxia.lxapp.WebPage) {
            NativeBridge.attachIfNeeded(contentView)
        }
        val initiallyVisible = requestedVisibility != PendingVisibility.HIDE
        contentView.visibility = if (initiallyVisible) View.VISIBLE else View.GONE
        if (contentView is com.lingxia.lxapp.WebPage || contentView is GpuPage) {
            if (request.content == CONTENT_PAGE) {
                NativeApi.notifyPageInstanceMounted(request.pageInstanceId)
            }
            if (initiallyVisible) {
                contentView.resume()
                if (request.content == CONTENT_PAGE) {
                    NativeApi.notifyPageInstanceVisible(request.pageInstanceId)
                }
            }
        }

        val entry = Entry(
            id = request.id,
            appId = request.appId,
            pageInstanceId = request.pageInstanceId.takeIf { request.content == CONTENT_PAGE },
            overlay = overlay,
            contentView = contentView,
            browserTabId = request.browserTabId,
            fullScreen = fillsScreen,
            modal = request.modal,
            immersive = immersive,
            ground = ground,
            line = surface.foreground as? SurfaceLine,
        )
        synchronized(stateLock) {
            entries[request.id] = entry
        }
        followTabView(activity, surface, entry)

        if (requestedVisibility == PendingVisibility.HIDE) {
            applyEntryVisibility(activity, entry, false)
        }

        // Switch the host window to immersive (status / nav / cutout hidden,
        // decor extends edge-to-edge) so the surface visually covers the
        // status bar — same approach as MediaPreviewFragment. Snapshot the
        // prior state so we can restore on hide / close.
        if (immersive && requestedVisibility != PendingVisibility.HIDE) {
            entry.windowSnapshot = ImmersiveWindowUi.capture(activity.window)
            ImmersiveWindowUi.apply(activity.window, keepScreenOn = false)
        }

        Log.d(TAG, "presented id=${request.id} appId=${request.appId} content=${request.logPath} fillsScreen=$fillsScreen immersive=$immersive role=${request.role}")
    }

    /** An aside becomes a tab of the side panel, which docks or covers the main by the window's size. */
    private fun mountInAside(activity: LxAppActivity, request: Request, contentView: View) {
        val holder = FrameLayout(activity)
        holder.addView(contentView, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT))
        val entry = Entry(
            id = request.id,
            appId = request.appId,
            pageInstanceId = request.pageInstanceId.takeIf { request.content == CONTENT_PAGE },
            overlay = holder,
            contentView = contentView,
            browserTabId = request.browserTabId,
            fullScreen = false,
            modal = false,
            immersive = false,
            inAside = true,
        )
        synchronized(stateLock) { entries[request.id] = entry }
        followTabView(activity, holder, entry)
        val host = request.url.takeIf { request.content == CONTENT_URL }
            ?.let { Uri.parse(it).host?.removePrefix("www.") }
        activity.aside.adopt(
            request.id,
            holder,
            title = {
                (entry.contentView as? android.webkit.WebView)?.title?.takeIf { it.isNotBlank() && !it.startsWith("http") }
                    ?: host ?: request.id
            },
            close = { close(request.id, request.appId, "user") },
        )
        Log.d(TAG, "presented id=${request.id} appId=${request.appId} content=${request.logPath} in side panel")
    }

    /** The runtime takes a crashed view of a browser tab out of [place] and makes a new one. */
    private fun followTabView(activity: Activity, place: ViewGroup, entry: Entry) {
        if (entry.browserTabId == null) return
        place.setOnHierarchyChangeListener(object : ViewGroup.OnHierarchyChangeListener {
            override fun onChildViewAdded(parent: View, child: View) = Unit

            override fun onChildViewRemoved(parent: View, child: View) {
                if (child === entry.contentView) placeNewTabView(activity, place, entry, 0)
            }
        })
    }

    private fun placeNewTabView(activity: Activity, place: ViewGroup, entry: Entry, attempt: Int) {
        val tabId = entry.browserTabId ?: return
        if (synchronized(stateLock) { entries[entry.id] } !== entry) return
        val view = NativeApi.findBrowserTabWebView(tabId)?.takeIf { it !== entry.contentView }
        if (view == null) {
            if (attempt < MOUNT_RETRY_COUNT) {
                activity.window?.decorView?.postDelayed(
                    { placeNewTabView(activity, place, entry, attempt + 1) },
                    MOUNT_RETRY_DELAY_MS
                )
            } else {
                LxLog.w(TAG, "no new view for crashed tabId=$tabId", appId = entry.appId)
            }
            return
        }
        (view.parent as? ViewGroup)?.removeView(view)
        view.visibility = if (entry.inAside) View.VISIBLE else entry.overlay.visibility
        val params = entry.contentView.layoutParams
        entry.contentView = view
        place.addView(view, 0, params)
    }

    /**
     * A surface counts as "full-screen" when both ratios are essentially 1.0.
     * We accept a small epsilon because JS sometimes sends 99/100 or 100/100
     * percent strings that round-trip with float noise.
     */
    private fun isFullScreenRequest(request: Request): Boolean {
        if (request.kind == KIND_WINDOW || request.role == ROLE_ASIDE) return true
        val w = request.widthRatio
        val h = request.heightRatio
        return w.isFinite() && h.isFinite() && w >= 0.999 && h >= 0.999
    }

    private fun usesDrillInChrome(request: Request): Boolean =
        request.kind == KIND_WINDOW || request.role == ROLE_ASIDE

    private fun collectStringIds(plan: JSONObject, key: String, output: MutableSet<String>) {
        val array = plan.optJSONArray(key) ?: return
        for (index in 0 until array.length()) {
            val id = array.optString(index).trim()
            if (id.isNotEmpty()) {
                output.add(id)
            }
        }
    }

    private fun collectObjectIds(plan: JSONObject, key: String, output: MutableSet<String>) {
        val array = plan.optJSONArray(key) ?: return
        for (index in 0 until array.length()) {
            val id = array.optJSONObject(index)?.optString("id")?.trim().orEmpty()
            if (id.isNotEmpty()) {
                output.add(id)
            }
        }
    }

    private fun createFullScreenBackButton(activity: Activity, request: Request): ImageView {
        val density = activity.resources.displayMetrics.density
        val size = (32 * density).roundToInt()
        val iconInset = (8 * density).roundToInt()
        val top = LxAppActivity.getStatusBarHeight(activity) + (10 * density).roundToInt()
        val left = (12 * density).roundToInt()
        return ImageView(activity).apply {
            layoutParams = FrameLayout.LayoutParams(size, size).apply {
                gravity = Gravity.TOP or Gravity.START
                topMargin = top
                leftMargin = left
            }
            scaleType = ImageView.ScaleType.CENTER
            setPadding(iconInset, iconInset, iconInset, iconInset)
            setImageResource(R.drawable.icon_back)
            setColorFilter(Color.parseColor("#1A1A1A"))
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(Color.parseColor("#E6FFFFFF"))
            }
            elevation = 8f * density
            translationZ = 24f * density
            nameWhenAsked(R.string.lx_common_back)
            isClickable = true
            isFocusable = true
            setOnClickListener { back(request.id) }
        }
    }

    private fun createSurfaceCloseButton(activity: Activity, request: Request): View {
        val touchSize = dp(activity, 48)
        val visualSize = dp(activity, 32)
        val visualInset = (touchSize - visualSize) / 2
        val chip = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            setColor(Color.parseColor("#73000000"))
        }
        val rippleMask = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            setColor(Color.WHITE)
        }
        return FrameLayout(activity).apply {
            layoutParams = FrameLayout.LayoutParams(touchSize, touchSize, Gravity.TOP or Gravity.END).apply {
                // The 32dp visual chip remains 12dp from each content edge, or
                // 8dp from the strip's; the transparent outer area only
                // expands the touch target.
                topMargin = if (request.hasStrip) 0 else dp(activity, 4)
                marginEnd = if (request.hasStrip) 0 else dp(activity, 4)
            }
            background = RippleDrawable(
                ColorStateList.valueOf(Color.parseColor("#33FFFFFF")),
                InsetDrawable(chip, visualInset),
                InsetDrawable(rippleMask, visualInset),
            )
            nameWhenAsked(R.string.lx_common_close)
            isClickable = true
            isFocusable = true
            setOnClickListener { close(request.id, request.appId, "user") }
            addView(ImageView(activity).apply {
                setImageResource(R.drawable.icon_close_x)
                imageTintList = ColorStateList.valueOf(Color.WHITE)
                scaleType = ImageView.ScaleType.CENTER
                isDuplicateParentStateEnabled = true
            }, FrameLayout.LayoutParams(visualSize, visualSize, Gravity.CENTER))
        }
    }

    private fun createFullScreenEdgeSwipeView(activity: Activity, request: Request): View {
        val density = activity.resources.displayMetrics.density
        val edgeWidth = (24 * density).roundToInt()
        val minDistance = (80 * density).roundToInt()
        var downX = 0f
        var downY = 0f
        return View(activity).apply {
            layoutParams = FrameLayout.LayoutParams(edgeWidth, FrameLayout.LayoutParams.MATCH_PARENT).apply {
                gravity = Gravity.START
            }
            setBackgroundColor(Color.TRANSPARENT)
            isClickable = true
            elevation = 20f * density
            translationZ = 20f * density
            setOnTouchListener { _, event ->
                when (event.actionMasked) {
                    MotionEvent.ACTION_DOWN -> {
                        downX = event.rawX
                        downY = event.rawY
                        true
                    }
                    MotionEvent.ACTION_UP -> {
                        val deltaX = event.rawX - downX
                        val deltaY = abs(event.rawY - downY)
                        if (deltaX > minDistance && deltaX > deltaY * 1.5f) {
                            back(request.id)
                        }
                        true
                    }
                    MotionEvent.ACTION_CANCEL -> true
                    else -> true
                }
            }
        }
    }

    /**
     * Back in the top surface: `UI_EVENT_RESULT_*`, or null when none is up. A side panel's tabs
     * collapse with the panel instead.
     */
    @JvmStatic
    fun back(): Int? {
        val entry = synchronized(stateLock) {
            entries.values.lastOrNull { !it.inAside && it.overlay.visibility == View.VISIBLE }
        } ?: return null
        return back(entry)
    }

    private fun back(id: String) {
        val entry = synchronized(stateLock) { entries[id] } ?: return
        back(entry)
    }

    /** The page's open dialog takes it, then the page itself; the runtime knows what follows. */
    private fun back(entry: Entry): Int {
        val page = entry.contentView as? GpuPage
        if (page?.closeRequest() == true) return NativeApi.UI_EVENT_RESULT_HANDLED
        val result = if (entry.pageInstanceId == null) {
            NativeApi.UI_EVENT_RESULT_UNHANDLED
        } else {
            NativeApi.onLxappEvent(entry.appId, NativeApi.UI_EVENT_BACK_PRESS, entry.id)
        }
        if (result != NativeApi.UI_EVENT_RESULT_UNHANDLED) return result
        close(entry.id, entry.appId, "user")
        return NativeApi.UI_EVENT_RESULT_HANDLED
    }

    private fun closeEntry(id: String, appId: String, reason: String, notifyNative: Boolean = true): Boolean {
        val entry = synchronized(stateLock) {
            val current = entries[id]
            if (current == null || current.appId != appId) {
                null
            } else {
                entries.remove(id)
            }
        } ?: return false

        // Hand system bars back to whatever the host page had before the
        // surface opened. Safe even if hide() already restored — restore is
        // idempotent against the same snapshot.
        if (entry.immersive) {
            val activity = LxApp.getCurrentActivity()
            val window = activity?.window
            val snapshot = entry.windowSnapshot
            if (window != null && snapshot != null) {
                ImmersiveWindowUi.restore(window, snapshot)
            }
            entry.windowSnapshot = null
        }

        if (entry.inAside) LxApp.getCurrentActivity()?.takeIf { it.hasAsideRegion() }?.aside?.release(id)
        (entry.contentView.parent as? ViewGroup)?.removeView(entry.contentView)
        (entry.overlay.parent as? ViewGroup)?.removeView(entry.overlay)
        if (entry.browserTabId != null) {
            NativeApi.browserTabClose(entry.browserTabId)
        } else if (entry.pageInstanceId != null) {
            entry.contentView.pause()
        } else {
            (entry.contentView as? android.webkit.WebView)?.let { it.stopLoading(); it.destroy() }
        }

        if (notifyNative) {
            entry.pageInstanceId?.let { pageInstanceId ->
                NativeApi.notifyPageInstanceHidden(pageInstanceId, reason)
            }
            NativeApi.onSurfaceClosed(appId, id, reason)
        }
        return true
    }

    private fun closePendingRequest(id: String, appId: String, reason: String): Boolean {
        val request = synchronized(stateLock) {
            val current = pendingRequests[id]
            if (current == null || current.appId != appId) {
                null
            } else {
                pendingRequests.remove(id)
                pendingVisibility.remove(id)
                current
            }
        } ?: return false
        if (request.content == CONTENT_PAGE) {
            NativeApi.disposePageInstance(request.pageInstanceId, reason)
        } else {
            request.browserTabId?.let { NativeApi.browserTabClose(it) }
        }
        NativeApi.onSurfaceClosed(appId, id, reason)
        return true
    }

    private fun setPendingVisibility(id: String, appId: String, visibility: PendingVisibility): Boolean {
        return synchronized(stateLock) {
            val request = pendingRequests[id] ?: return@synchronized false
            if (request.appId != appId) return@synchronized false
            pendingVisibility[id] = visibility
            true
        }
    }

    private fun applyEntryVisibility(
        activity: Activity,
        entry: Entry,
        visible: Boolean,
        notifyLifecycle: Boolean = true
    ) {
        if (entry.inAside) return
        val target = if (visible) View.VISIBLE else View.GONE
        // Defense in depth: the Rust JS-side closure already short-circuits
        // on no-op transitions, so under normal flow this guard is unreachable.
        // Skip the immersive flip + lifecycle re-notify if a future call path
        // ever forwards a redundant show/hide.
        if (entry.overlay.visibility == target) return
        entry.overlay.visibility = target
        entry.contentView.visibility = target
        if (visible) DevServiceMark.bringToFront(activity)
        if (entry.immersive) {
            if (visible) {
                if (entry.windowSnapshot == null) {
                    entry.windowSnapshot = ImmersiveWindowUi.capture(activity.window)
                }
                ImmersiveWindowUi.apply(activity.window, keepScreenOn = false)
            } else {
                entry.windowSnapshot?.let { ImmersiveWindowUi.restore(activity.window, it) }
            }
        }
        if (notifyLifecycle && entry.pageInstanceId != null) {
            if (visible) {
                entry.contentView.resume()
                NativeBridge.notifyPageActive(entry.contentView)
                entry.pageInstanceId?.let { NativeApi.notifyPageInstanceVisible(it) }
            } else {
                entry.contentView.pause()
                entry.pageInstanceId?.let { NativeApi.notifyPageInstanceHidden(it, "hidden") }
            }
        }
    }

    @Suppress("DEPRECATION")
    private fun createExternalWebView(
        activity: Activity,
        surfaceId: String,
        url: String,
        ephemeralWebData: Boolean,
        urlCallback: Boolean
    ): android.webkit.WebView {
        val webView = object : android.webkit.WebView(activity) {
            var deleteStore: (() -> Unit)? = null

            override fun destroy() {
                super.destroy()
                deleteStore?.invoke()
                deleteStore = null
            }
        }
        val module = WebViews.module()
        if (ephemeralWebData) webView.deleteStore = module?.giveOwnStore(webView)
        module?.reportPersonActs(webView) { NativeApi.urlSurfacePersonActed(surfaceId, false) }
        webView.apply {
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.databaseEnabled = true
            settings.allowFileAccess = !urlCallback
            settings.allowContentAccess = false
            settings.setSupportMultipleWindows(urlCallback)
            settings.javaScriptCanOpenWindowsAutomatically = false
            webViewClient = object : WebViewClient() {
                // Unhandled, it takes the app down.
                override fun onRenderProcessGone(
                    view: android.webkit.WebView?,
                    detail: RenderProcessGoneDetail?
                ): Boolean {
                    NativeApi.urlSurfaceCrashed(surfaceId)
                    return true
                }

                override fun onReceivedError(
                    view: android.webkit.WebView?,
                    request: WebResourceRequest?,
                    error: WebResourceError?
                ) {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M && request?.isForMainFrame == true) {
                        if (isNavigationCancellation(error?.description?.toString())) return
                        view?.let { loadWebSurfaceError(it, request.url?.toString() ?: url) }
                    }
                }

                @Deprecated("Deprecated in Android")
                override fun onReceivedError(
                    view: android.webkit.WebView?,
                    errorCode: Int,
                    description: String?,
                    failingUrl: String?
                ) {
                    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) {
                        if (isNavigationCancellation(description)) return
                        view?.let { loadWebSurfaceError(it, failingUrl ?: url) }
                    }
                }

                override fun shouldOverrideUrlLoading(
                    view: android.webkit.WebView?,
                    request: WebResourceRequest?
                ): Boolean {
                    val navigation = request ?: return true
                    val next = navigation.url ?: return true
                    // A redirect carries the gesture of the act that was reported before it.
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N &&
                        navigation.hasGesture() && !navigation.isRedirect
                    ) {
                        NativeApi.urlSurfacePersonActed(surfaceId, true)
                    }
                    return !NativeApi.urlSurfaceLoads(
                        surfaceId, next.toString(), navigation.isForMainFrame, false
                    )
                }

                @Deprecated("Deprecated in Android")
                override fun shouldOverrideUrlLoading(
                    view: android.webkit.WebView?,
                    nextUrl: String?
                ): Boolean =
                    nextUrl == null || !NativeApi.urlSurfaceLoads(surfaceId, nextUrl, true, false)

                override fun shouldInterceptRequest(
                    view: android.webkit.WebView?,
                    request: WebResourceRequest?
                ): WebResourceResponse? {
                    if (!urlCallback || request?.url == null) return null
                    return module?.refuseUnasked(
                        request,
                        acted = { NativeApi.urlSurfacePersonActed(surfaceId, true) }
                    ) {
                        NativeApi.urlSurfaceLoads(
                            surfaceId, request.url.toString(), request.isForMainFrame, false
                        )
                    }
                }
            }
            webChromeClient = object : WebChromeClient() {
                // target=_blank / window.open: the runtime decides, the login sheet stays.
                override fun onCreateWindow(
                    view: android.webkit.WebView?,
                    isDialog: Boolean,
                    isUserGesture: Boolean,
                    resultMsg: android.os.Message?
                ): Boolean {
                    if (!urlCallback || view == null || resultMsg == null) return false
                    if (isUserGesture) NativeApi.urlSurfacePersonActed(surfaceId, true)
                    val transport = resultMsg.obj as? android.webkit.WebView.WebViewTransport
                        ?: return false
                    // Hit-test data describes the clicked element, not window.open's URL.
                    val popup = android.webkit.WebView(activity)
                    popup.settings.allowFileAccess = false
                    popup.settings.allowContentAccess = false
                    var finished = false
                    fun dispose() {
                        if (finished) return
                        finished = true
                        popup.post { popup.destroy() }
                    }
                    fun capture(href: String): Boolean {
                        if (finished) return true
                        if (href.isBlank() || href == "about:blank") return false
                        dispose()
                        NativeApi.urlSurfaceLoads(surfaceId, href, false, true)
                        return true
                    }
                    popup.webViewClient = object : WebViewClient() {
                        override fun shouldOverrideUrlLoading(child: android.webkit.WebView?, request: WebResourceRequest?): Boolean =
                            request?.url?.toString()?.let(::capture) ?: true

                        @Deprecated("Deprecated in Android")
                        override fun shouldOverrideUrlLoading(child: android.webkit.WebView?, href: String?): Boolean =
                            href?.let(::capture) ?: true

                        override fun onPageStarted(child: android.webkit.WebView?, href: String?, favicon: android.graphics.Bitmap?) {
                            if (href != null && capture(href)) child?.stopLoading()
                        }
                    }
                    popup.postDelayed({ dispose() }, 5000L)
                    transport.webView = popup
                    resultMsg.sendToTarget()
                    return true
                }
            }
        }
        webView.loadUrl(url)
        return webView
    }

    // Only the exact Chromium cancellation code is control flow; similar
    // connection errors still need the application-visible error document.
    private fun isNavigationCancellation(description: String?): Boolean =
        description?.lowercase() == "net::err_aborted"

    private fun loadWebSurfaceError(webView: android.webkit.WebView, failingUrl: String) {
        val html = NativeApi.webviewLoadErrorDocument(failingUrl)
        webView.loadDataWithBaseURL(failingUrl, html, "text/html", "UTF-8", failingUrl)
    }

    /**
     * Full-screen surfaces have no margins, so they reach edge to edge (and into the status / nav /
     * cutout area once ImmersiveWindowUi expands the decor). A bottom surface sits on the screen
     * edge: its background runs under the navigation bar, and [applySafeLayout] pads the content
     * above it. Lifting the card instead bared a band of scrim along the bottom.
     */
    private fun layoutParams(
        activity: Activity,
        request: Request,
        rootWidth: Int,
        isFull: Boolean,
        vertical: FloatVertical
    ): FrameLayout.LayoutParams = FrameLayout.LayoutParams(
        if (isFull) {
            FrameLayout.LayoutParams.MATCH_PARENT
        } else {
            resolveSize(activity, request.width, request.widthRatio, rootWidth, 0.90)
        },
        vertical.height
    ).apply {
        gravity = vertical.gravity or when (request.position) {
            SurfacePosition.LEFT -> Gravity.START
            SurfacePosition.RIGHT -> Gravity.END
            else -> Gravity.CENTER_HORIZONTAL
        }
        topMargin = vertical.topMargin
        bottomMargin = vertical.bottomMargin
        val side = if (isFull) 0 else dp(activity, 16)
        if (request.position != SurfacePosition.RIGHT) leftMargin = side
        if (request.position != SurfacePosition.LEFT) rightMargin = side
    }

    private fun applySafeLayout(
        activity: Activity,
        rootView: ViewGroup,
        overlay: FrameLayout,
        surface: FrameLayout,
        contentView: View,
        closeButton: View?,
        request: Request
    ) {
        val clearance = resolveBottomClearance(activity, rootView, request)
        if (overlay.paddingBottom != 0) overlay.setPadding(0, 0, 0, 0)

        val rootWidth = overlay.width
            .takeIf { it > 0 }
            ?: rootView.width.takeIf { it > 0 }
            ?: activity.resources.displayMetrics.widthPixels
        val rootHeight = overlay.height
            .takeIf { it > 0 }
            ?: rootView.height.takeIf { it > 0 }
            ?: activity.resources.displayMetrics.heightPixels
        val contentHeight = (rootHeight - clearance.reserved()).coerceAtLeast(dp(activity, 160))
        val isFull = isFullScreenRequest(request)
        // How far the card runs past its content to reach the screen edge.
        val seat = seatExtension(request, isFull, clearance)
        val height = resolveSize(activity, request.height, request.heightRatio, contentHeight, 0.55)
        val vertical = FloatVertical.of(
            request.position,
            if (isFull) null else height + seat,
            contentHeight,
            clearance.ime,
            dp(activity, 16)
        )
        surface.updateFrameLayoutParamsIfChanged(layoutParams(activity, request, rootWidth, isFull, vertical))
        if (request.hasStrip) {
            val top = DocumentStrip.top(vertical.top(rootHeight), safeTop(rootView))
            closeButton?.updateTopMargin(top)
            contentView.updateTopMargin(top + dp(activity, DocumentStrip.HEIGHT_DP))
        }

        // The seat is background, not content: the WebView ends where the
        // navigation bar begins, and the card's ground fills the band below.
        if (surface.paddingBottom != seat) {
            surface.setPadding(0, 0, 0, seat)
        }
    }

    private fun View.updateTopMargin(top: Int) {
        val params = layoutParams as FrameLayout.LayoutParams
        if (params.topMargin == top) return
        params.topMargin = top
        layoutParams = params
    }

    /** How far the status bar, while it shows, and the notch reach into [rootView]. */
    private fun safeTop(rootView: ViewGroup): Int {
        val insets = ViewCompat.getRootWindowInsets(rootView) ?: return 0
        val place = IntArray(2).also(rootView::getLocationInWindow)
        return maxOf(
            insets.getInsets(WindowInsetsCompat.Type.statusBars()).top,
            insets.getInsetsIgnoringVisibility(WindowInsetsCompat.Type.displayCutout()).top,
        ) - place[1]
    }

    /**
     * What the float [id] lies on: seen until its page draws, and below it where a sheet runs under
     * the navigation bar. The page's own floor, so the two are one surface.
     */
    private fun floorColor(activity: Activity, appId: String, id: String): Int =
        NativeApi.floorColor(appId, id) ?: OverlayPalette.of(activity).surface

    /** Main thread: the theme or the scheme changed under the floats on screen. */
    fun restyleFloors(activity: Activity) {
        synchronized(stateLock) { entries.values.toList() }.forEach { entry ->
            entry.ground?.setColor(floorColor(activity, entry.appId, entry.id))
            entry.line?.setStroke(1, OverlayPalette.of(activity).separator)
        }
    }

    /**
     * How far a seated bottom sheet extends past its content to reach the
     * screen edge. Zero for everything that is not a resting sub-full bottom
     * surface: full screen already reaches the edge, and a card lifted above
     * the keyboard is off the edge for as long as the keyboard is up.
     */
    private fun seatExtension(request: Request, isFull: Boolean, clearance: BottomClearance): Int =
        if (request.position == SurfacePosition.BOTTOM && !isFull && clearance.ime == 0) {
            clearance.navigation
        } else {
            0
        }

    /**
     * What has to stay clear below a surface, kept apart because the
     * two are owed to different things: the navigation area is chrome a
     * full-screen surface is entitled to draw through, and the keyboard is a
     * hard limit at any size.
     */
    private data class BottomClearance(val navigation: Int, val ime: Int) {
        /** What a sub-full surface must leave free. */
        fun reserved(): Int = maxOf(navigation, ime)
    }

    private fun resolveBottomClearance(
        activity: Activity,
        rootView: ViewGroup,
        request: Request
    ): BottomClearance {
        // Only a sheet rests on the navigation area.
        val navInset = if (request.position == SurfacePosition.BOTTOM) {
            val contentInset = (activity as? LxAppActivity)?.getContentBottomInset()
                ?: ViewCompat.getRootWindowInsets(rootView)
                    ?.getInsets(WindowInsetsCompat.Type.navigationBars())
                    ?.bottom
                ?: 0
            (contentInset - rootView.paddingBottom).coerceAtLeast(0)
        } else {
            0
        }

        // The activity does not resize for the IME, so a WebView renders
        // beneath the keyboard and the page never sees a visualViewport
        // change. Keep the surface above the IME so the web content relayouts
        // into the visible area. A lxapp page handles the keyboard itself.
        val imeInset = if (request.content == CONTENT_URL) {
            val insets = ViewCompat.getRootWindowInsets(rootView)
            if (insets?.isVisible(WindowInsetsCompat.Type.ime()) == true) {
                (insets.getInsets(WindowInsetsCompat.Type.ime()).bottom - rootView.paddingBottom)
                    .coerceAtLeast(0)
            } else {
                0
            }
        } else {
            0
        }
        return BottomClearance(navInset, imeInset)
    }

    private fun resolveSize(activity: Activity, absoluteDp: Double, ratio: Double, basePx: Int, defaultRatio: Double): Int {
        val raw = when {
            absoluteDp.isFinite() && absoluteDp > 0.0 -> dp(activity, absoluteDp).toDouble()
            ratio.isFinite() && ratio > 0.0 -> basePx * ratio.coerceAtMost(1.0)
            else -> basePx * defaultRatio
        }
        val upper = basePx.coerceAtLeast(1)
        val lower = dp(activity, 160).coerceAtMost(upper)
        return raw.roundToInt().coerceIn(lower, upper)
    }

    private fun dp(activity: Activity, value: Int): Int = dp(activity, value.toDouble())

    private fun dp(activity: Activity, value: Double): Int = (value * activity.resources.displayMetrics.density).roundToInt()

    private fun normalizeReason(reason: String): String = when (reason.trim()) {
        "user", "programmatic", "owner_closed", "app_closed", "reclaimed", "failed" -> reason.trim()
        else -> "unknown"
    }

    private fun isSupportedUrl(value: String, urlCallback: Boolean): Boolean =
        value.startsWith("https://", ignoreCase = true) ||
            value.startsWith("http://", ignoreCase = true) ||
            (!urlCallback && value.startsWith("file://", ignoreCase = true))
}
