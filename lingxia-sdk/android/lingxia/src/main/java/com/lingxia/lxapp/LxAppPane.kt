package com.lingxia.lxapp

import com.lingxia.app.CurrentLxApp
import com.lingxia.lxapp.chrome.NavigationBarState
import com.lingxia.lxapp.chrome.NavigationBar
import com.lingxia.lxapp.chrome.TabBarState
import com.lingxia.lxapp.chrome.TabBar
import com.lingxia.lxapp.chrome.TabBarShape
import com.lingxia.lxapp.chrome.TabBarInsets
import com.lingxia.lxapp.chrome.TabBarOverflowSheet
import com.lingxia.lxapp.chrome.CapsuleButton
import com.lingxia.lxapp.chrome.CapsuleMenuBottomSheet
import com.lingxia.lxapp.chrome.LxAppTheme
import android.app.Activity
import android.app.UiModeManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Looper
import android.util.Log
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import org.json.JSONObject
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import android.content.pm.ActivityInfo
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import android.view.animation.AccelerateDecelerateInterpolator
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import com.lingxia.app.LxLog
import androidx.lifecycle.Lifecycle
import com.lingxia.app.NativeApi
import com.lingxia.app.PageViewCallback
import com.lingxia.app.Lingxia
import com.lingxia.app.PermissionManager
import com.lingxia.app.UpdateManager
import com.lingxia.lxapp.APIs.LxAppSurface
import com.lingxia.lxapp.NativeComponents.NativeBridge

/**
 * One lxapp shown in a region of [LxAppActivity]: its page stack, navigation bar, tab bar,
 * and the transitions between its pages. The window itself (insets, orientation, system
 * bars, input) stays with the activity.
 */
internal class LxAppPane(
    val activity: LxAppActivity,
    val root: FrameLayout,
    /** The main region's pane owns the window: its bars, orientation and background. */
    val isMain: Boolean = true,
    /** A sheet carries its own capsule; an aside's chrome belongs to the browser. */
    val hasCapsule: Boolean = isMain,
) {
    companion object {
        private const val TAG = "LingXia.WebView"
        /** GPU navigation stages, at debug level: transitions are timing-sensitive. */
        private const val NAV_TAG = "LingXia.Nav"
        /** Above the navigation and tab bars, whatever their elevation. */
        private const val TOP_LAYER_Z = 10_000f
        /** A first screen retired while awaited is looked up again, this many times. */
        private const val FIRST_SCREEN_RESOLVE_LIMIT = 3
        private const val RETIRED_GPU_CONTAINER = "retired_gpu_container"
        /** Max wait for an outgoing resized surface preview before falling back to a window cover. */
        private const val OUTGOING_CAPTURE_TIMEOUT_MS = 300L
    }

    lateinit var appId: String
    var currentSessionId: Long = 0L
    lateinit var webViewContainer: FrameLayout
    var pullToRefreshHelper: PullToRefreshHelper? = null
    var tabBar: TabBar? = null
    /** Keep the declaration intact so enlarging the window can unfold every tab. */
    var declaredTabBar: TabBarState? = null
    var navigationBar: NavigationBar? = null

    val hasAppId: Boolean get() = ::appId.isInitialized

    /** The status bar over this pane's top; an aside's region already starts below it. */
    fun statusInset(): Int = if (isMain) LxAppActivity.getStatusBarHeight(activity) else 0

    /** Takes the pane's pages off screen without closing them: the runtime keeps them alive. */
    fun detach() {
        ++gpuTransitionVersion
        clearGpuTransitionCover()
        dropStagedIncoming()
        NativeBridge.notifyPageInactive(currentWebView)
        currentWebView?.pause()
        currentWebView = null
        if (hasWebViewContainer) webViewContainer.removeAllViews()
        pullToRefreshHelper?.detach()
        (root.parent as? ViewGroup)?.removeView(root)
    }
    val hasWebViewContainer: Boolean get() = ::webViewContainer.isInitialized

    fun destroy() {
        pendingGpuDisposals.toList().forEach { it.run() }
        ++gpuTransitionVersion
        clearGpuTransitionCover()
        dropStagedIncoming()
        pullToRefreshHelper?.detach()
        // The replacement activity can already have reparented the runtime's page.
        if (currentWebView == null || currentWebView?.parent?.parent !== webViewContainer) return
        // Destroy native components before pausing WebView
        NativeBridge.notifyPageDestroyed(currentWebView)
        // Pause current WebView but don't destroy it: WebView destruction is managed by native.
        currentWebView?.pause()
    }

    // Tracks the currently visible WebView instance
    internal var currentWebView: View? = null
        set(value) {
            field = value
            (value as? GpuPage)?.setChromeListener(gpuChromeListener)
            (value as? GpuPage)?.setTopLayerListener(gpuTopLayerListener)
            (value as? GpuPage)?.setChromeSnapshotListener(gpuChromeSnapshotListener)
            (value as? GpuPage)?.setVideoFullscreenListener(gpuVideoFullscreenListener)
            // A GPU page reports its chrome before its first frame shows: until then the bars keep
            // theirs, or the tab bar loses its material shape and every kept page redraws twice.
            if (value !is GpuPage || value.chrome != null) applyGpuChrome((value as? GpuPage)?.chrome)
            awaitFirstFrame(value as? GpuPage)
            applyGpuTopLayer((value as? GpuPage)?.hasTopLayer() == true)
            if (isMain) activity.presentVideoFullscreen((value as? GpuPage)?.hasVideoFullscreen() == true)
        }

    /** A GPU page with no frame on screen yet, whose bar keeps a solid plate until one shows. */
    private var awaitingFramePage: GpuPage? = null

    private fun awaitFirstFrame(page: GpuPage?) {
        awaitingFramePage = page
        if (page == null) { tabBar?.setAwaitingFrame(false); return }
        tabBar?.setAwaitingFrame(true)
        page.whenPresented {
            if (awaitingFramePage !== page) return@whenPresented
            awaitingFramePage = null
            tabBar?.setAwaitingFrame(false)
        }
    }

    internal val gpuVideoFullscreenListener = GpuPage.Listener<Boolean> { page, on ->
        if (page === currentWebView && isMain) activity.presentVideoFullscreen(on)
    }

    internal val gpuTopLayerListener = GpuPage.Listener<Boolean> { page, modal ->
        if (page === currentWebView) applyGpuTopLayer(modal)
    }

    /** An open dialog of the GPU page on screen lifts the pages above the bars, which then take no touches. */
    internal fun applyGpuTopLayer(modal: Boolean) {
        if (!hasWebViewContainer) return
        // Under the dialog the bars are out of reach for assistive tech too.
        val hidden = if (modal) View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS else View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
        navigationBar?.importantForAccessibility = hidden
        tabBar?.importantForAccessibility = hidden
        cancelGpuRaise()
        if (modal) {
            topLayerOpen = true
            barSnapshots.clear()
            // The page comes over the bars once a frame draws them under its dialog, so no frame
            // shows neither; a page that never does is raised anyway.
            if (gpuBarsLaidOut()) {
                if (captureGpuBars()) scheduleGpuRaise() else raiseGpuPage(true)
            } else {
                scheduleGpuRaise()
                recaptureGpuBars()
            }
        } else {
            if (barSnapshots.isNotEmpty()) (currentWebView as? GpuPage)?.declineChromeSnapshot()
            barSnapshots.clear()
            topLayerOpen = false
            raiseGpuPage(false)
        }
    }

    internal val gpuChromeSnapshotListener = GpuPage.Listener<Long> { page, generation ->
        if (page === currentWebView) gpuChromeSnapshot(generation)
    }
    internal var topLayerOpen = false
    /** The generation of the bar snapshot handed to the page, by edge. */
    internal val barSnapshots = mutableMapOf<Int, Long>()
    /** Raises the page when no frame shows its bar snapshots in time. */
    internal var gpuRaise: Runnable? = null

    @android.annotation.SuppressLint("ClickableViewAccessibility")
    internal fun raiseGpuPage(up: Boolean) {
        webViewContainer.translationZ = if (up) TOP_LAYER_Z else 0f
        // Catch unhandled touches before they reach the tabs under the scrim.
        webViewContainer.setOnTouchListener(if (up) View.OnTouchListener { _, _ -> true } else null)
    }

    internal fun scheduleGpuRaise() {
        cancelGpuRaise()
        val raise = Runnable {
            gpuRaise = null
            if (topLayerOpen) raiseGpuPage(true)
        }
        gpuRaise = raise
        webViewContainer.postDelayed(raise, 250)
    }

    internal fun cancelGpuRaise() {
        gpuRaise?.let { webViewContainer.removeCallbacks(it) }
        gpuRaise = null
    }

    /** A frame on screen draws the bar snapshots up to `generation`; 0 when it draws none. */
    internal fun gpuChromeSnapshot(generation: Long) {
        if (!topLayerOpen || barSnapshots.isEmpty()) return
        if (generation == 0L) {
            // The page dropped them (its surface changed): the real bars show until it has new ones.
            barSnapshots.clear()
            cancelGpuRaise()
            raiseGpuPage(false)
            recaptureGpuBars()
        } else if (generation >= (barSnapshots.values.maxOrNull() ?: Long.MAX_VALUE)) {
            cancelGpuRaise()
            raiseGpuPage(true)
        }
    }

    /** A bar under the dialog changed: hand the page a fresh copy once the change has drawn. */
    internal fun recaptureGpuBars() {
        if (!topLayerOpen || !hasWebViewContainer || recaptureQueued) return
        recaptureQueued = true
        // Before the next draw, after layout: a bar drawn before its layout shows a new title
        // broken to the old title's width.
        val observer = webViewContainer.viewTreeObserver
        observer.addOnPreDrawListener(object : android.view.ViewTreeObserver.OnPreDrawListener {
            override fun onPreDraw(): Boolean {
                if (webViewContainer.viewTreeObserver.isAlive) {
                    webViewContainer.viewTreeObserver.removeOnPreDrawListener(this)
                }
                recaptureQueued = false
                if (topLayerOpen && captureGpuBars() && webViewContainer.translationZ == 0f && gpuRaise == null) {
                    scheduleGpuRaise()
                }
                return true
            }
        })
        webViewContainer.invalidate()
    }
    internal var recaptureQueued = false

    internal fun gpuBarsLaidOut(): Boolean =
        listOfNotNull<View>(navigationBar, tabBar).none { it.isLayoutRequested }

    /** Copies each bar on an edge of the page into it, to draw under its top layer. */
    internal fun captureGpuBars(): Boolean {
        val page = currentWebView as? GpuPage ?: return false
        if (page.width <= 0 || page.height <= 0) return false
        val pageAt = IntArray(2).also { page.getLocationInWindow(it) }
        var handed = false
        for (bar in listOfNotNull<View>(navigationBar, tabBar)) {
            if (!bar.isShown || bar.alpha <= 0.01f || bar.width <= 0 || bar.height <= 0) continue
            val at = IntArray(2).also { bar.getLocationInWindow(it) }
            val x = at[0] - pageAt[0]
            val y = at[1] - pageAt[1]
            val rect = android.graphics.Rect(x, y, x + bar.width, y + bar.height)
            if (!rect.intersect(0, 0, page.width, page.height)) continue
            val edge = when {
                // The tab snapshot has its own slot, independent of its physical bounds.
                bar === tabBar -> com.lingxia.view.GpuView.EDGE_BOTTOM
                rect.top <= 0 -> com.lingxia.view.GpuView.EDGE_TOP
                rect.bottom >= page.height -> com.lingxia.view.GpuView.EDGE_BOTTOM
                else -> continue
            }
            val bitmap = android.graphics.Bitmap.createBitmap(bar.width, bar.height, android.graphics.Bitmap.Config.ARGB_8888)
            bar.draw(android.graphics.Canvas(bitmap))
            val generation = page.chromeSnapshot(edge, bitmap, x.toFloat(), y.toFloat())
            bitmap.recycle()
            if (generation > 0) {
                barSnapshots[edge] = generation
                handed = true
            }
        }
        return handed
    }

    /** The host chrome of the GPU page on screen; null on WebView pages, which keep their config. */
    internal var gpuChrome: com.lingxia.view.GpuView.Chrome? = null
    internal val gpuChromeListener = GpuPage.Listener<com.lingxia.view.GpuView.Chrome> { page, chrome ->
        if (page === currentWebView) applyGpuChrome(chrome)
    }

    /** Chrome around a GPU page takes the colours its palette resolves to; only the page on screen paints it. */
    internal fun applyGpuChrome(chrome: com.lingxia.view.GpuView.Chrome?) {
        if (chrome === gpuChrome) return
        gpuChrome = chrome
        tabBar?.let(::applyWebInk)
        tabBar?.setTheme(chrome?.let { TabBar.Theme(it.bar, it.contentMuted, it.accent, it.barLine, it.content) })
        navigationBar?.setTheme(chrome?.let { NavigationBar.Theme(it.bar, it.content, it.barLine) })
        // The bars take the page's colours: the snapshots under a dialog follow.
        recaptureGpuBars()
        restyle()
        if (chrome != null && isMain) {
            syncNavigationBarToTabBar(tabBar?.visibility == View.VISIBLE)
            val controller = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
            applyStatusBarGlyphs(null)
            val light = SplashOverlay.lightBars(activity) ?: !chrome.dark
            if (controller.isAppearanceLightNavigationBars != light) controller.isAppearanceLightNavigationBars = light
        }
    }

    internal fun refreshChrome() {
        if (!hasAppId || appId.isBlank()) return
        pullToRefreshHelper?.refreshMetrics()
        navigationBar?.let { root.removeView(it) }
        navigationBar = null
        createNavBar()
        root.findViewWithTag<View>("capsule_button")?.let { root.removeView(it) }
        tabBar?.invalidateLayout()
        setupTabBar(NativeApi.getTabBarState(appId), preserveGpuFrame = false)
        updateNavigationBar(null, false, disableAnimation = true)
        if (topLayerOpen) {
            navigationBar?.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
            recaptureGpuBars()
        }
        root.post {
            if (!activity.destroyed) {
                reportSurfaceWidthIfNeeded()
                NativeApi.syncLxAppHostUI(appId)
            }
        }
    }

    fun restyle() {
        if (!hasAppId || appId.isBlank()) return
        applyCanvasBackground()
        pullToRefreshHelper?.restyle()
        if (isMain) {
            activity.statusBand?.setBackgroundColor(statusBandColor())
            if (activity.hasAsideRegion()) activity.aside.restyleMainColors()
        }
    }

    internal var gpuTransitionVersion = 0L
    /** The show a running push slide delivers at its end; null when none is running. */
    internal var slideShow: Runnable? = null
    /** Ends the running slide at once; null when none runs. */
    internal var slideFinish: Runnable? = null

    internal var gpuTransitionCover: android.widget.ImageView? = null
    internal var gpuOutgoingCover: android.widget.ImageView? = null
    private var navigationCoverFor: Long? = null
    /** The outgoing page's copy in flight and the transitions waiting on it, in arrival order. */
    internal var outgoingCapture: Pair<GpuPage, MutableList<Pair<Long, Runnable>>>? = null
    /** The container of a covered navigation's incoming page, drawing off screen until the navigation shows it. */
    internal var stagedIncoming: FrameLayout? = null
    /** The navigation whose bars already changed while its page has not switched yet; 0 when none. */
    internal var chromeInTransitFor = 0L
    /** The navigation whose incoming page may still be staged; 0 once it ran. */
    internal var stagingFor = 0L
    internal val pendingGpuDisposals = mutableSetOf<Runnable>()

    internal var lastReportedShellWidthDp: Int = -1
    internal var lastReportedSurfaceWidthDp: Int = -1
    internal var lastReportedSurfaceHeightDp: Int = -1


    internal fun shouldShowCapsuleButton(targetAppId: String, targetSessionId: Long): Boolean {
        if (!hasCapsule || activity.isMediaFullscreen) return false
        if (targetAppId.isBlank() || targetSessionId <= 0L) return false

        val homeAppId = LxApp.homeAppId ?: return false
        if (targetAppId == homeAppId) return false
        // The opener stays current under its sheet; a sheet pane holds only its own session.
        if (!isMain) return targetAppId == appId && targetSessionId == currentSessionId

        val current = NativeApi.getCurrentLxApp() ?: return false
        if (!current.isValid()) return false

        return current.appId == targetAppId && current.sessionId == targetSessionId
    }

    /**
     * Set while a sheet's height follows a drag or a settle: the size the app reads is
     * reported once it comes to rest, not on every frame.
     */
    internal var holdsSurfaceReports = false
        set(value) {
            val released = field && !value
            field = value
            if (released) reportSurfaceWidthIfNeeded()
        }

    internal fun reportSurfaceWidthIfNeeded() {
        if (holdsSurfaceReports) return
        if (!hasWebViewContainer ||
            !hasAppId || appId.isBlank()
        ) return
        val density = activity.resources.displayMetrics.density
        val window = activity.contentRoot()
        val shellWidthPx = (window.width - window.paddingLeft - window.paddingRight)
            .coerceAtLeast(0)
        // Tab and detail pages share the pane's size class, even when a WebView has margins.
        val viewportWidthPx = (root.width - root.paddingLeft - root.paddingRight).coerceAtLeast(0)
        val viewportHeightPx = (root.height - root.paddingTop - root.paddingBottom).coerceAtLeast(0)
        val shellWidthDp = (shellWidthPx / density).toInt()
        val viewportWidthDp = (viewportWidthPx / density).toInt()
        val viewportHeightDp = (viewportHeightPx / density).toInt()
        runCatching {
            if (isMain && shellWidthDp > 0 && shellWidthDp != lastReportedShellWidthDp) {
                lastReportedShellWidthDp = shellWidthDp
                NativeApi.setSurfaceWidth(appId, shellWidthDp.toDouble())
            }
            if (viewportWidthDp > 0 && viewportHeightDp > 0 &&
                (viewportWidthDp != lastReportedSurfaceWidthDp ||
                    viewportHeightDp != lastReportedSurfaceHeightDp)
            ) {
                lastReportedSurfaceWidthDp = viewportWidthDp
                lastReportedSurfaceHeightDp = viewportHeightDp
                NativeApi.setSurfaceViewport(
                    appId,
                    viewportWidthDp.toDouble(),
                    viewportHeightDp.toDouble()
                )
            }
        }.onFailure { error ->
            Log.w(TAG, "Failed to report surface layout: ${error.message}")
        }
    }


    internal fun observeGpuChromeInsets() {
        val pageBounds = android.graphics.Rect()
        val barBounds = android.graphics.Rect()
        root.viewTreeObserver.addOnPreDrawListener {
            val page = currentWebView as? GpuPage
            if (page != null) {
                var left = 0
                var top = 0
                var right = 0
                var bottom = 0
                var tabBarShape: FloatArray? = null
                // The navigation bar overlaps the top of the GPU page too.
                val frame = laidOutBox(page)
                val navigation = navigationBar
                if (page.getGlobalVisibleRect(pageBounds) && navigation != null && navigation.isShown &&
                    navigation.getGlobalVisibleRect(barBounds) &&
                    barBounds.left < pageBounds.right && pageBounds.left < barBounds.right) {
                    laidOutBox(navigation).let {
                        if (it.top <= frame.top) top = (it.bottom - frame.top).coerceAtLeast(0)
                    }
                }
                val bar = tabBar
                // The outgoing bar may still be visible on the incoming page's first pre-draw.
                if (bar != null && !activity.isMediaFullscreen &&
                    (bar.standing || !bar.capsuleHidden()) && tabBarOver(page)) {
                    val box = laidOutBox(bar)
                    val overlap = KeptPageGeometry.overlap(
                        frame, box,
                        KeptPageGeometry.Chrome(navigationBar = false, tabBar = true, fullscreen = false, gpu = true),
                        bar.config.position,
                    )
                    left = overlap.left
                    right = overlap.right
                    bottom = overlap.bottom
                    if (!bar.capsuleHidden()) tabBarShape = onPage(bar, box, frame.left, frame.top)
                }
                page.setChromeInsets(left, top, right, bottom)
                page.setTabBarShape(tabBarShape, bar?.solid == true)
            }
            reportKeptChromeInsets()
            republishTabBarInsetIfChanged()
            true
        }
    }

    /**
     * A kept page's insets are those it will be shown with, from its own chrome under the
     * current bars; measured on screen they would be the shown page's, and its last frame
     * would no longer be current when it returns.
     */
    internal fun reportKeptChromeInsets() {
        val bar = tabBar ?: return
        if (!com.lingxia.view.GpuView.keepsSurfaces() || !hasWebViewContainer) return
        val barBox = laidOutBox(bar)
        val root = IntArray(2).also { root.getLocationInWindow(it) }
        val at = IntArray(2)
        for (index in 0 until webViewContainer.childCount) {
            val child = webViewContainer.getChildAt(index) as? ViewGroup ?: continue
            val page = child.getChildAt(0) as? GpuPage ?: continue
            if (page === currentWebView || child.visibility != View.VISIBLE) continue
            val chrome = ownChrome[child] ?: continue
            page.getLocationInWindow(at)
            val left = at[0] - root[0]
            val top = at[1] - root[1]
            val overlap = KeptPageGeometry.overlap(
                KeptPageGeometry.Box(left, top, left + page.width, top + page.height),
                barBox, chrome, bar.config.position,
            )
            val navigation = if (chrome.gpu && chrome.navigationBar) currentBars().navigationBar else 0
            page.setChromeInsets(overlap.left, navigation, overlap.right, overlap.bottom)
            val covered = overlap.left > 0 || overlap.right > 0 || overlap.bottom > 0
            page.setTabBarShape(if (covered) onPage(bar, barBox, left, top, kept = true) else null, bar.solid)
        }
    }

    /** Whether the tab bar shows over [page], by the core's rule for its path. */
    internal fun tabBarOver(page: GpuPage): Boolean {
        val path = normalizePath(page.getCurrentPath())
        if (path.isEmpty()) return tabBar?.visibility == View.VISIBLE
        return NativeApi.tabBarVisibleOn(appId, path)
    }

    /** The bar's material shape on a page whose top left is at ([x], [y]) in the root, as [box] places the bar. */
    private fun onPage(bar: TabBar, box: KeptPageGeometry.Box, x: Int, y: Int, kept: Boolean = false): FloatArray? =
        bar.materialShape(kept)?.let { shape ->
            shape[0] += (box.left - x).toFloat()
            shape[1] += (box.top - y).toFloat()
            shape
        }

    // Pulls and page transitions change translations without changing the chrome at rest.
    private fun laidOutBox(view: View): KeptPageGeometry.Box {
        var left = 0
        var top = 0
        var at: View? = view
        while (at != null && at !== root) {
            left += at.left
            top += at.top
            at = at.parent as? View
        }
        return KeptPageGeometry.Box(left, top, left + view.width, top + view.height)
    }


    internal fun setupTabBar(declared: TabBarState?, preserveGpuFrame: Boolean = true) {
        val page = currentWebView as? GpuPage
        if (preserveGpuFrame && page != null && gpuTransitionCover == null &&
            (declared?.visible == true) != (tabBar?.visibility == View.VISIBLE)) {
            val version = gpuTransitionVersion
            // Runtime chrome events precede navigation. Cover the old geometry
            // before changing it; navigation will own the cover if it follows.
            prepareGpuTransition(version, Runnable {
                // A navigation and a tab update can share this version and preview.
                // Pausing the outgoing page fails its presentation waiters synchronously
                // before currentWebView changes. Only navigation may remove its cover.
                if (version != gpuTransitionVersion) return@Runnable
                if (navigationCoverFor == version) {
                    setupTabBar(declared, false)
                    return@Runnable
                }
                val owned = { version == gpuTransitionVersion && currentWebView === page }
                page.afterNextPresentation { success ->
                    if (owned()) {
                        if (!success) clearGpuTransitionCover()
                        else page.capturePreview { frame ->
                            if (!owned() || activity.isFinishing || activity.destroyed) frame?.recycle()
                            else if (frame == null) clearGpuTransitionCover()
                            else {
                                showGpuTransitionFrame(frame, page)
                                val committed = Runnable { root.postOnAnimation {
                                    if (owned()) clearGpuTransitionCover()
                                } }
                                if (Build.VERSION.SDK_INT >= 29 && root.isHardwareAccelerated) {
                                    root.viewTreeObserver.registerFrameCommitCallback(committed)
                                    root.invalidate()
                                } else root.postOnAnimation(committed)
                            }
                        }
                    }
                }
                setupTabBar(declared, false)
                // A navigation that followed the chrome change has already paused this page.
                if (currentWebView === page) page.resume()
            })
            return
        }
        declaredTabBar = declared
        if (declared == null) {
            tabBar?.let { bar ->
                (bar.parent as? ViewGroup)?.removeView(bar)
            }
            tabBar = null
            if (isMain && activity.hasAsideRegion()) activity.aside.restyleMainColors()
            syncNavigationBarToTabBar(visible = false)
            updateLayoutMargins()
            return
        }

        tabDirection = android.text.TextUtils.getLayoutDirectionFromLocale(Lingxia.displayLocale())
        val fit = tabFit(declared)
        val config = declared.copy(position = fit.position, overflowStartIndex = fit.overflowStart)
        if (tabBar == null) {
            tabBar = TabBar(activity).apply {
                gpuChrome?.let { setTheme(TabBar.Theme(it.bar, it.contentMuted, it.accent, it.barLine, it.content)) }
                applyWebInk(this)
                setAwaitingFrame(awaitingFramePage != null)
                setConfig(config, fit.shape, fit.cellDp)
                setOnTabSelectedListener { index, _ ->
                    dispatchTabClick(index)
                }
                setOnMoreRequestedListener { indices ->
                    val bar = this@apply
                    TabBarOverflowSheet.show(
                        activity,
                        appId,
                        bar,
                        bar.themedConfig,
                        indices,
                        onPick = { index ->
                            bar.setSelectedIndex(index, notifyListener = false)
                            dispatchTabClick(index)
                        },
                        onDismiss = { bar.setMoreOpen(false) },
                        popover = bar.popover(activity.window.decorView),
                    )
                }
                setKeyboardUp(activity.keyboardUp)
                applyTabBarLayoutParams(this)
            }

            root.addView(tabBar)
        } else {
            tabBar?.let(::applyWebInk)
            tabBar?.setConfig(config, fit.shape, fit.cellDp)
            tabBar?.let(::applyTabBarLayoutParams)
            syncNavigationBarToTabBar(visible = tabBar?.visibility == View.VISIBLE)
        }

        tabBar?.layoutDirection = tabDirection
        if (isMain && activity.hasAsideRegion()) activity.aside.restyleMainColors()
        updateLayoutMargins()
    }

    /** Room for both top bars even where a page hides them, so the capsule stays put between tabs. */
    private fun standingTopPx(): Int {
        val navigation = (LxAppActivity.DEFAULT_NAV_BAR_HEIGHT_DP * root.resources.displayMetrics.density).toInt()
        return maxOf(activity.systemEdges.top, statusInset() + navigation)
    }

    private var tabDirection = View.LAYOUT_DIRECTION_LTR
    private var regularWindow = false

    private fun tabFit(declared: TabBarState): TabBarInsets.Fit {
        val density = root.resources.displayMetrics.density
        val config = root.resources.configuration
        val margins = root.layoutParams as? ViewGroup.MarginLayoutParams
        val width = activity.windowWidthPx
        val height = activity.windowHeightPx
        val mainWidth = width -
            (margins?.leftMargin ?: 0) - (margins?.rightMargin ?: 0)
        return TabBarInsets.fit(
            windowWidthDp = width / density,
            windowHeightDp = height / density,
            smallestWidthDp = if (isMain) config.smallestScreenWidthDp else 0,
            previousRegular = regularWindow,
            items = declared.list.size,
            fontScale = config.fontScale,
            rtl = tabDirection == View.LAYOUT_DIRECTION_RTL,
            mainWidthDp = (mainWidth / density).toInt(),
            freeHeightDp = ((height - standingTopPx() - activity.systemBottomInset) / density).toInt(),
            immersive = isMain && declared.isBackgroundTransparent(),
            overflowStart = declared.overflowStartIndex,
        )
    }

    /** Fit before either sibling measures so the page and its chrome turn together. */
    internal fun measureTabBar(): Boolean {
        val declared = declaredTabBar ?: return false
        val bar = tabBar ?: return false
        val fit = tabFit(declared)
        regularWindow = fit.regularWindow
        if (bar.shape != fit.shape || bar.config.position != fit.position ||
            bar.cellDp != fit.cellDp || bar.config.overflowStartIndex != fit.overflowStart) {
            val visible = bar.visibility == View.VISIBLE
            val config = declared.copy(
                position = fit.position, overflowStartIndex = fit.overflowStart,
                visible = visible, selectedIndex = bar.config.selectedIndex,
            )
            bar.setConfig(config, fit.shape, fit.cellDp)
            syncNavigationBarToTabBar(visible)
            recaptureGpuBars()
        }
        return applyTabBarLayoutParams(bar)
    }

    /** The page theme's roles a capsule shows on its solid plate over a WebView page. */
    private fun applyWebInk(bar: TabBar) {
        bar.webPlate = themeRole("surface")
        bar.webEdge = themeRole("line")
        bar.webInk = themeRole("text")
        bar.webAccent = themeRole("accent")
    }

    private fun themeRole(role: String): Int? {
        val dark = gpuChrome?.dark ?: LxApp.isDark(appId, activity)
        return NativeApi.themeColor(appId, role, dark)
    }

    private fun layoutStatusBand() {
        if (!isMain) return
        if (!activity.asideDocked()) {
            val band = activity.statusBand?.takeIf { it.visibility == View.VISIBLE } ?: return
            band.visibility = View.GONE
            applyStatusBarGlyphs(NativeApi.getNavigationBarState(appId, currentWebView?.getCurrentPath() ?: ""))
        } else {
            val band = activity.statusBand ?: View(activity).also {
                activity.statusBand = it
                root.addView(it, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0))
            }
            val height = statusInset()
            (band.layoutParams as FrameLayout.LayoutParams).let { lp ->
                if (lp.height != height) {
                    lp.height = height
                    band.layoutParams = lp
                }
            }
            band.setBackgroundColor(statusBandColor())
            if (band.visibility != View.VISIBLE) {
                band.visibility = View.VISIBLE
                root.bringChildToFront(band)
            }
            applyStatusBarGlyphs(null)
        }
    }

    fun statusBandColor(): Int = gpuChrome?.bar
        ?: (navigationBar?.takeIf { it.visibility == View.VISIBLE }?.background as? android.graphics.drawable.ColorDrawable)?.color
        ?: Color.WHITE

    private fun applyTabBarLayoutParams(bar: TabBar): Boolean {
        val params = FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, Gravity.BOTTOM)
        when {
            bar.standing -> {
                val density = root.resources.displayMetrics.density
                val left = bar.config.position == TabBarState.Position.LEFT
                val edges = activity.systemEdges
                val inset = when {
                    left -> edges.left
                    activity.asideDocked() -> 0
                    else -> edges.right
                }
                val gap = (TabBarInsets.STANDING_GAP_DP * density).toInt()
                params.width = (TabBarInsets.STANDING_STRIP_DP * density).toInt() + inset
                params.height = ViewGroup.LayoutParams.MATCH_PARENT
                params.gravity = if (left) Gravity.LEFT else Gravity.RIGHT
                val (top, bottom) = TabBarInsets.standingEndsPx(activity.windowHeightPx, bar.standingLengthPx(),
                    standingTopPx() + gap, activity.systemBottomInset + gap)
                bar.setPadding(gap + if (left) inset else 0, top, gap + if (left) 0 else inset, bottom)
            }
            bar.floating -> applyFloatingTabBarInsets(bar, params)
            else -> applyHorizontalTabBarInsets(bar, params, bar.calculatedThicknessPx(), bar.config.isBackgroundTransparent())
        }
        return bar.updateFrameLayoutParamsIfChanged(params)
    }

    /**
     * A floating bar's strip reaches the screen's bottom edge; the capsule sits above the
     * navigation bar or gesture zone. The strip itself is see-through, so the page shows
     * around the capsule.
     */
    internal fun applyFloatingTabBarInsets(tabBar: TabBar, params: FrameLayout.LayoutParams) {
        params.bottomMargin = 0
        val density = activity.resources.displayMetrics.density
        val gap = TabBarInsets.capsuleBottomGapPx(
            activity.systemBottomInset, activity.tappableBottomInset,
            (TabBar.CAPSULE_SIDE_MARGIN_DP * density).toInt(), density,
        )
        val top = tabBar.floatingMarginPx()
        params.height = top + (TabBar.CAPSULE_HEIGHT_DP * density).toInt() + gap
        tabBar.setPadding(0, top, 0, gap)
    }

    internal fun applyHorizontalTabBarInsets(
        tabBar: TabBar,
        params: FrameLayout.LayoutParams,
        tabBarSizePx: Int,
        transparent: Boolean,
    ) {
        val extra = TabBarInsets.extraBottomPx(
            activity.systemBottomInset,
            activity.navBarHasBottomInset,
            activity.resources.displayMetrics.density,
            transparent = transparent,
        )
        // The bar's plate, translucent ones included, reaches the screen's bottom edge under the
        // navigation bar or gesture zone; the tabs keep their height above it.
        // When transparent, rootContainer has zero side padding so the horizontal bar clears
        // landscape side navigation bars and display cutouts itself.
        val sideInsets = if (transparent) {
            val root = activity.contentRoot()
            androidx.core.view.ViewCompat.getRootWindowInsets(root)?.let { insets ->
                insets.getInsets(
                    androidx.core.view.WindowInsetsCompat.Type.systemBars() or
                        androidx.core.view.WindowInsetsCompat.Type.displayCutout()
                )
            }
        } else {
            null
        }
        val padLeft = sideInsets?.left ?: 0
        val padRight = sideInsets?.right ?: 0
        params.height = tabBarSizePx + extra
        params.bottomMargin = 0
        tabBar.setPadding(padLeft, 0, padRight, extra)
    }

    /** [incoming]: the page a transition is about to make current, framed in its place. */
    internal fun updateLayoutMargins(incoming: View? = null) {
        if (activity.isMediaFullscreen) {
            navigationBar?.visibility = View.GONE
            tabBar?.visibility = View.GONE
            activity.statusBand?.visibility = View.GONE
            FrameLayout.LayoutParams(webViewContainer.layoutParams as FrameLayout.LayoutParams).apply {
                topMargin = 0
                bottomMargin = 0
                leftMargin = 0
                rightMargin = 0
                webViewContainer.updateFrameLayoutParamsIfChanged(this)
            }
            val container = webViewContainer.findViewWithTag<ViewGroup>("current_webview_container")
            container?.translationY = 0f
            return
        }
        val bars = currentBars()
        val chrome = KeptPageGeometry.Chrome(
            navigationBar = navigationBar?.visibility == View.VISIBLE,
            tabBar = tabBar?.let { it.visibility == View.VISIBLE && (it.standing || !it.capsuleHidden()) } == true,
            fullscreen = activity.isPageFullscreen,
            gpu = KeptPageGeometry.framedPage(currentWebView, incoming) is GpuPage,
        )
        val margins = KeptPageGeometry.margins(chrome, bars, activity.imeContentBottomInset)
        FrameLayout.LayoutParams(webViewContainer.layoutParams as FrameLayout.LayoutParams).apply {
            topMargin = margins.top
            bottomMargin = margins.bottom
            leftMargin = margins.left
            rightMargin = margins.right
            webViewContainer.updateFrameLayoutParamsIfChanged(this)
        }
        val isTabBarTransparent = bars.tabBarTransparent

        val container = webViewContainer.findViewWithTag<ViewGroup>("current_webview_container")
        container?.translationY = if (!isTabBarTransparent) calculateWebViewTranslationY() else 0f
        // Between a navigation's bar changes and its page switch, the bars are the incoming
        // page's while the tag still names the outgoing one: its own chrome stays as it was.
        // The tab bar can change before the navigation even arrives, so a GPU page's is its own
        // path's rule, not the bar on screen.
        if (container != null && chromeInTransitFor != gpuTransitionVersion) {
            val page = container.getChildAt(0) as? GpuPage
            ownChrome[container] = if (page == null || tabBar == null) chrome else chrome.copy(tabBar = tabBarOver(page))
        }
        layoutCapsuleButton()
        layoutStatusBand()
        layoutKeptPages()
        pullToRefreshHelper?.restorePageOffset()
    }

    /** The chrome each page container had while it was the current one. */
    internal val ownChrome = java.util.WeakHashMap<ViewGroup, KeptPageGeometry.Chrome>()

    internal fun currentBars(): KeptPageGeometry.Bars {
        val background = tabBar?.config?.backgroundColor
        val navigation = navigationBar
        return KeptPageGeometry.Bars(
            // The page starts below the navbar content and the status bar.
            navigationBar = if (navigation != null)
                navigation.getCalculatedContentHeightPx() + statusInset() else 0,
            tabBarHeight = tabBar?.layoutParams?.height ?: 0,
            tabBarWidth = tabBar?.layoutParams?.width ?: 0,
            tabBarTransparent = background == Color.TRANSPARENT ||
                (background?.let { Color.alpha(it) < 255 } == true),
            position = tabBar?.config?.position,
            systemBottom = activity.systemBottomInset,
        )
    }

    /** Frames every kept GPU page container under its own chrome; see [KeptPageGeometry]. */
    internal fun layoutKeptPages() {
        if (!com.lingxia.view.GpuView.keepsSurfaces()) return
        val parent = webViewContainer.parent as? View ?: return
        val bounds = parent.layoutParams as? ViewGroup.MarginLayoutParams
        val width = if (isMain && bounds != null) {
            val window = activity.contentRoot()
            activity.windowWidthPx - window.paddingLeft - window.paddingRight - bounds.leftMargin - bounds.rightMargin
        } else parent.width - parent.paddingLeft - parent.paddingRight
        val height = if (isMain) activity.windowHeightPx - activity.contentRoot().paddingBottom
            else parent.height - parent.paddingTop - parent.paddingBottom
        if (width <= 0 || height <= 0) return
        val params = webViewContainer.layoutParams as? ViewGroup.MarginLayoutParams ?: return
        val current = KeptPageGeometry.Margins(params.topMargin, params.bottomMargin, params.leftMargin, params.rightMargin)
        val bars = currentBars()
        for (index in 0 until webViewContainer.childCount) {
            val child = webViewContainer.getChildAt(index) as? ViewGroup ?: continue
            if (child.tag == "current_webview_container" || child.getChildAt(0) !is GpuPage) continue
            val own = KeptPageGeometry.margins(ownChrome[child] ?: continue, bars)
            val frame = KeptPageGeometry.frame(width, height, own, current)
            child.translationX = frame.translationX
            child.translationY = frame.translationY
            val size = child.layoutParams
            if (size?.width != frame.width || size.height != frame.height)
                child.layoutParams = FrameLayout.LayoutParams(frame.width, frame.height)
        }
    }



    // Get navbar state
    internal fun getNavBarState(appId: String, path: String): NavigationBarState? {
        return NativeApi.getNavigationBarState(appId, path)
    }

    // Helper function to attach a WebView to the container and resume it
    internal fun attachWebViewToUI(view: View?) {
        if (view == null) {
            LxLog.e(TAG, "attachWebViewToUI called with null view!")
            return
        }
        if (!activity.destroyed) {

            // Ensure view is visible
            view.visibility = View.VISIBLE

            val existingWrapper = (view.parent as? ViewGroup)?.takeIf { it.parent == webViewContainer }

            val container = existingWrapper ?: FrameLayout(activity).apply {
                layoutParams = FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT
                )
                tag = "current_webview_container"

                if (view.parent != null && view.parent != this) {
                    (view.parent as? ViewGroup)?.removeView(view)
                }
                view.layoutParams = FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT
                )
                addView(view)
            }

            if (existingWrapper == null) {
                webViewContainer.addView(container)
            } else {
                webViewContainer.bringChildToFront(container)
                container.tag = "current_webview_container"
            }

            // WebViews are created on the application context, so the lxapp's
            // localNightMode override never reaches their theme resolution;
            // feed them the activity configuration once they join the tree so
            // prefers-color-scheme matches the resolved appearance.
            view.dispatchConfigurationChanged(activity.resources.configuration)

            // Attach native bridge for component overlay
            NativeBridge.attachIfNeeded(view)

            ensurePullToRefreshHelper().attachToWebView(view)
            updatePullToRefreshEnabledForPath(view.getCurrentPath())

            // Resume the WebView's activities
            view.resume()
        } else {
            Log.w(TAG, "attachWebViewToUI: Activity is destroyed, skipping WebView attachment")
        }
    }

    /** How a container was asked to show a page, kept while its WebView is not ready. */
    internal class Presentation(
        val isReplace: Boolean,
        val isBackNavigation: Boolean,
        val firstScreen: Boolean
    )

    /** Ticket of the latest [present]; an older wait that resolves later is dropped. */
    internal var presentTicket = 0

    /**
     * Show the first page: the app's current one. A navigation issued before
     * this activity existed had nobody to present it, so the page the open
     * named may no longer be the one to show.
     */
    internal fun presentFirstScreen(resolvesLeft: Int = FIRST_SCREEN_RESOLVE_LIMIT) {
        present(null, Presentation(isReplace = true, isBackNavigation = false, firstScreen = true), resolvesLeft)
    }

    /**
     * Show the page the runtime named. [webtag] names one page instance exactly
     * (null: the app's current page). A page's WebView is created
     * asynchronously, so it may not exist yet; the runtime then calls back once
     * it does, and a newer request supersedes the older one.
     */
    internal fun present(webtag: String?, request: Presentation, resolvesLeft: Int = FIRST_SCREEN_RESOLVE_LIMIT) {
        val ticket = ++presentTicket
        val ready = NativeApi.awaitPageView(appId, currentSessionId, webtag) { webView, status ->
            activity.runOnUiThread { onPresentResult(ticket, webtag, request, webView, status, resolvesLeft) }
        }
        if (ready != null) showPresentation(ready, request)
    }

    internal fun onPresentResult(
        ticket: Int,
        webtag: String?,
        request: Presentation,
        webView: View?,
        status: Int,
        resolvesLeft: Int
    ) {
        if (ticket != presentTicket || activity.isFinishing || activity.destroyed) {
            LxLog.d(NAV_TAG, "present $webtag superseded (ticket $ticket, now $presentTicket)")
            return
        }
        if (webView != null) {
            showPresentation(webView, request)
            return
        }
        when {
            // The awaited page was retired; the first screen follows the app's
            // current page, a navigation has its own newer request.
            status == PageViewCallback.GONE && request.firstScreen && resolvesLeft > 0 -> {
                presentFirstScreen(resolvesLeft - 1)
                return
            }
            status == PageViewCallback.GONE && !request.firstScreen -> {
                Log.d(TAG, "Page ${webtag ?: "current"} is gone; a newer navigation supersedes it")
                return
            }
        }
        chromeInTransitFor = 0L
        clearGpuTransitionCover()
        dropStagedIncoming()
        // The switch did not happen: the page frozen for it stays the current one.
        (currentWebView as? GpuPage)?.resume()
        LxLog.e(TAG, "WebView not available for appId=$appId, page=${webtag ?: "current"} (status=$status)")
        if (currentWebView == null) finishWithSessionClose("initial_webview_missing")
    }

    internal fun showPresentation(webView: View, request: Presentation) {
        if (request.firstScreen) {
            setupWebViewContentWithExisting(webView)
            // Resumed while it had no page: the resume-time notification found
            // nobody to tell.
            if (activity.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) {
                NativeBridge.notifyPageActive(webView)
            }
        } else {
            navigateToPage(webView, request.isReplace, request.isBackNavigation)
        }
    }

    internal fun finishWithSessionClose(reason: String) {
        if (hasAppId && appId.isNotBlank() && currentSessionId > 0L) {
            val closed = runCatching { notifyLxAppClosed(currentSessionId) }.getOrElse { error ->
                Log.w(TAG, "finishWithSessionClose notify failed (reason=$reason): ${error.message}")
                false
            }
            if (!closed) {
                Log.w(TAG, "finishWithSessionClose stale/ignored close (reason=$reason, appId=$appId, sessionId=$currentSessionId)")
            }
        }
        // Prevent onStop() from dispatching onAppHide for a session that is already closed.
        if (!isMain) {
            activity.dropAside(appId)
            return
        }
        appId = ""
        currentSessionId = 0L
        activity.finish()
    }

    // New method to setup WebView content with an existing WebView
    internal fun setupWebViewContentWithExisting(webView: View) {
        // Set the current WebView first
        this.currentWebView = webView

        // Attach and resume immediately
        attachWebViewToUI(webView)

        // Update navbar and statusbar for initial page
        val currentPath = webView.getCurrentPath() ?: ""
        val navbarState = NativeApi.getNavigationBarState(appId, currentPath)
        if (navbarState != null) {
            updateNavigationBar(navbarState, false, true, currentPath)
        } else {
            updateLayoutMargins()
        }
        updatePullToRefreshEnabledForPath(currentPath)

        // Apply page orientation
        if (isMain) activity.applyPageOrientation(currentPath)

        // Trigger onPageShow for initial WebView (this is the single place for initial page show)
        val shown = webView.pageIdentity()
        if (webView.getAppId() != null && shown != null) {
            NativeApi.onPageShow(webView.getAppId()!!, shown)
        }
    }

    // Function to setup the FrameLayout that holds the WebViews
    internal fun setupWebViewContainer() {
        webViewContainer = FrameLayout(activity).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
            // Use transparent background to respect page configuration
            setBackgroundColor(Color.TRANSPARENT)
        }
        root.addOnLayoutChangeListener { _, left, top, right, bottom, oldLeft, oldTop, oldRight, oldBottom ->
            if (right - left != oldRight - oldLeft || bottom - top != oldBottom - oldTop) {
                reportSurfaceWidthIfNeeded()
            }
        }

        if (webViewContainer.parent == null) {
            root.addView(webViewContainer)
        }

        ensurePullToRefreshHelper()
    }

    /**
     * The part of the revealed strip the status bar covers: its height when no
     * navigation bar sits above the page (`navigationBar: 'none'`), nothing
     * otherwise.
     */
    internal fun pullToRefreshTopInset(): Int {
        if (activity.isMediaFullscreen || activity.isPageFullscreen) return 0
        if (navigationBar?.visibility == View.VISIBLE) return 0
        return statusInset()
    }

    internal fun ensurePullToRefreshHelper(): PullToRefreshHelper {
        if (pullToRefreshHelper == null) {
            pullToRefreshHelper = PullToRefreshHelper(
                activity,
                webViewContainer,
                topInset = ::pullToRefreshTopInset,
                barBottom = {
                    if (currentWebView is GpuPage && navigationBar?.visibility == View.VISIBLE)
                        currentBars().navigationBar else 0
                },
                spinnerColor = ::resolveRefreshSpinnerColor,
            ) { handlePullToRefresh() }
        }
        return pullToRefreshHelper!!
    }

    /**
     * The refresh spinner colour for the current scheme: the theme's `accent`. Without a theme
     * it is LingXia's chrome palette, not the activity theme's AppCompat default.
     */
    internal fun resolveRefreshSpinnerColor(): Int {
        return gpuChrome?.accent ?: themeRole("accent")
            ?: com.lingxia.lxapp.chrome.OverlayPalette.of(activity, appId).body
    }

    internal fun normalizePath(rawPath: String?): String {
        if (rawPath.isNullOrEmpty()) return ""
        return rawPath.substringBefore('?').substringBefore('#')
    }

    internal fun updatePullToRefreshEnabledForPath(path: String?) {
        val helper = pullToRefreshHelper ?: return

        // A page whose config cannot be read has not opted in.
        val normalized = normalizePath(path)
        if (normalized.isEmpty()) {
            helper.setEnabled(false)
            return
        }

        val enabled = try {
            NativeApi.isPullDownRefreshEnabled(appId, normalized)
        } catch (e: Exception) {
            LxLog.e(TAG, "Failed to read pull-to-refresh config for $path: ${e.message}")
            false
        }
        helper.setEnabled(enabled)
    }

    internal fun handlePullToRefresh() {
        val helper = pullToRefreshHelper ?: return
        if (!helper.isEnabled()) {
            helper.endRefreshing()
            return
        }

        val webtag = currentWebView?.getWebTag()
        if (webtag.isNullOrEmpty()) {
            helper.endRefreshing()
            return
        }

        // The runtime is told which page instance was pulled, by its webtag.
        try {
            NativeApi.onLxappEvent(appId, NativeApi.UI_EVENT_PULL_DOWN_REFRESH, webtag)
        } catch (e: Exception) {
            LxLog.e(TAG, "onLxappEvent pull-to-refresh failed: ${e.message}")
            helper.endRefreshing()
        }
    }

    internal fun addCapsuleButton(navbarState: NavigationBarState? = null) {
        if (!shouldShowCapsuleButton(appId, currentSessionId)) return

        val density = activity.resources.displayMetrics.density
        val statusBarHeight = statusInset()
        val capsuleHeightPx = (LxAppTheme.Metrics.CAPSULE_HEIGHT_DP * density).toInt()
        val capsuleTopMarginPx = LxAppTheme.Metrics.calculateCapsuleTopMargin(statusBarHeight, density)

        val state = navbarState ?: NativeApi.getNavigationBarState(
            appId,
            currentWebView?.getCurrentPath() ?: ""
        )
        val capsule = CapsuleButton(
            activity,
            state?.capsuleBackgroundColor ?: NavigationBarState.DEFAULT_CAPSULE_BACKGROUND_COLOR,
            state?.capsuleForegroundColor ?: NavigationBarState.DEFAULT_CAPSULE_FOREGROUND_COLOR,
            state?.capsuleDividerColor ?: NavigationBarState.DEFAULT_CAPSULE_DIVIDER_COLOR,
            state?.capsuleInteractionColor ?: NavigationBarState.DEFAULT_CAPSULE_INTERACTION_COLOR
        ).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                capsuleHeightPx
            ).apply {
                gravity = Gravity.TOP or Gravity.END
                topMargin = capsuleTopMarginPx
                marginEnd = capsuleEndMargin(density)
            }
            setOnMenuClickListener {
                CapsuleMenuBottomSheet.show(activity, appId)
            }
            setOnCloseClickListener {
                NativeApi.onLxappEvent(appId, NativeApi.UI_EVENT_CAPSULE_CLICK, NativeApi.CAPSULE_ACTION_CLOSE)
            }
        }

        root.post {
            root.removeView(root.findViewWithTag("capsule_button"))
            root.addView(capsule)
            capsule.addOnLayoutChangeListener { _, left, top, right, bottom, oldL, oldT, oldR, oldB ->
                if (left != oldL || top != oldT || right != oldR || bottom != oldB) {
                    capsule.post { if (capsule.isAttachedToWindow) NativeApi.syncLxAppHostUI(appId) }
                }
            }
        }
    }

    private fun capsuleEndMargin(density: Float): Int =
        (LxAppTheme.Metrics.CAPSULE_TRAILING_MARGIN_DP * density).toInt()

    internal fun layoutCapsuleButton() {
        val capsule = root.findViewWithTag<View>("capsule_button") ?: return
        val lp = capsule.layoutParams as? FrameLayout.LayoutParams ?: return
        val density = activity.resources.displayMetrics.density
        val top = LxAppTheme.Metrics.calculateCapsuleTopMargin(statusInset(), density)
        val trailing = capsuleEndMargin(density)
        if (lp.topMargin != top || lp.marginEnd != trailing) {
            lp.topMargin = top
            lp.marginEnd = trailing
            capsule.layoutParams = lp
        }
    }

    fun getImmersiveTabBarInsetDp(requestingAppId: String): String {
        if (requestingAppId != appId) {
            return "null"
        }
        val bar = tabBar ?: return "null"
        // A missing measurement asks the runtime for its default bottom reservation.
        if (bar.standing) return "0"
        if (!bar.isShown || bar.height <= 0) return "null"
        val density = activity.resources.displayMetrics.density
        if (density <= 0f) return "null"
        return String.format(java.util.Locale.US, "%.2f", occludedBottomPx(bar) / density.toDouble())
    }

    /**
     * How much of a WebView page's bottom the bar covers, from the window bottom: the capsule's
     * top edge (not the page margin above it), or the whole strip; nothing while the keyboard
     * hides the capsule.
     */
    private fun occludedBottomPx(bar: TabBar): Int {
        if (bar.standing || bar.capsuleHidden()) return 0
        val rootAt = IntArray(2).also { root.getLocationInWindow(it) }
        val barAt = IntArray(2).also { bar.getLocationInWindow(it) }
        return (rootAt[1] + root.height - barAt[1] - bar.floatingMarginPx()).coerceAtLeast(0)
    }

    private var publishedTabBarInset = -1

    /** WebView pages pad by the bar's measure: republish it when the bar's cover changes. */
    internal fun republishTabBarInsetIfChanged() {
        val bar = tabBar ?: return
        if (bar.width <= 0 || !hasAppId) return
        val inset = if (bar.visibility == View.VISIBLE) occludedBottomPx(bar) else 0
        if (inset == publishedTabBarInset) return
        publishedTabBarInset = inset
        root.post { NativeApi.syncLxAppHostUI(appId) }
    }

    fun getCapsuleRectJSON(requestingAppId: String): String {
        if (requestingAppId != appId) {
            return "null"
        }

        val capsuleView = root.findViewWithTag<View>("capsule_button") ?: return "null"
        if (!capsuleView.isShown) {
            return "null"
        }

        val widthPx = capsuleView.width
        val heightPx = capsuleView.height
        if (widthPx <= 0 || heightPx <= 0) {
            return "null"
        }

        val page = currentWebView ?: return "null"
        if (page.width <= 0 || page.height <= 0) {
            return "null"
        }

        val density = activity.resources.displayMetrics.density
        val cap = IntArray(2)
        val origin = IntArray(2)
        capsuleView.getLocationInWindow(cap)
        page.getLocationInWindow(origin)
        val left = (cap[0] - origin[0]) / density.toDouble()
        val top = (cap[1] - origin[1]) / density.toDouble()
        val width = widthPx / density.toDouble()
        val height = heightPx / density.toDouble()

        Log.i(
            TAG,
            "Capsule rect: left=${String.format("%.1f", left)} top=${String.format("%.1f", top)} " +
                "width=${String.format("%.1f", width)} height=${String.format("%.1f", height)}"
        )

        return JSONObject().apply {
            put("width", width)
            put("height", height)
            put("top", top)
            put("right", left + width)
            put("bottom", top + height)
            put("left", left)
        }.toString()
    }


    internal fun notifyLxAppClosed(sessionId: Long = currentSessionId): Boolean {
        if (!hasAppId || appId.isBlank() || sessionId <= 0L || sessionId != currentSessionId) return false
        return when (NativeApi.onLxAppClosed(appId, sessionId)) {
            NativeApi.CLOSE_ACCEPTED, NativeApi.CLOSE_GONE -> true
            else -> false
        }
    }


    /** [webtag] names the page instance to show; null: the app's current page. */
    internal fun navigate(webtag: String?, animationType: AnimationType): Boolean {
        if (!hasAppId) return false
        val version = ++gpuTransitionVersion
        LxLog.d(NAV_TAG, "navigate $webtag $animationType v$version cover=${gpuTransitionCover != null}")
        ++presentTicket
        if (animationType == AnimationType.BACKWARD) activity.beginBackHold(version)
        else activity.releaseBackHold()
        if (gpuOutgoingCover != null) clearGpuTransitionCover()
        // A replace between kept surfaces needs no cover; see navigateToPage.
        val covered = !(animationType == AnimationType.NONE && com.lingxia.view.GpuView.keepsSurfaces())
        navigationCoverFor = if (gpuTransitionCover != null || (currentWebView is GpuPage && covered)) version else null
        val navigate = Runnable {
            if (version != gpuTransitionVersion || activity.isFinishing || activity.destroyed) return@Runnable
            stagingFor = 0L
            chromeInTransitFor = version
            // Frozen before the chrome changes: re-laid out under the next page's bars, the
            // outgoing page would repaint shifted and its last frame would no longer be its own.
            val outgoing = (currentWebView as? GpuPage)?.takeIf { !covered }
            outgoing?.freeze()
            try {
                syncTabBarFromRuntime()
                present(webtag, Presentation(
                    isReplace = animationType == AnimationType.NONE,
                    isBackNavigation = animationType == AnimationType.BACKWARD,
                    firstScreen = false
                ))
            } catch (error: Exception) {
                chromeInTransitFor = 0L
                clearGpuTransitionCover()
                activity.releaseBackHold(version)
                if (currentWebView === outgoing) outgoing?.resume()
                LxLog.e(TAG, "Navigation failed: ${error.message}", error)
            }
        }
        dropStagedIncoming()
        if (currentWebView is GpuPage && gpuTransitionCover == null && covered) {
            stageIncoming(webtag, version)
            prepareGpuTransition(version, navigate)
        } else {
            navigate.run()
        }
        return true
    }

    internal fun dispatchTabClick(index: Int) {
        val target = tabBar?.config?.list?.getOrNull(index)?.pagePath
        val previous = currentWebView
        if (target == previous?.getCurrentPath()) {
            NativeApi.onLxappEvent(appId, NativeApi.UI_EVENT_TABBAR_CLICK, index.toString())
            return
        }
        val version = ++gpuTransitionVersion
        LxLog.d(NAV_TAG, "tab click $index v$version")
        dropStagedIncoming()
        val dispatch = Runnable {
            if (version != gpuTransitionVersion || activity.isFinishing || activity.destroyed) return@Runnable
            val handled = NativeApi.onLxappEvent(appId, NativeApi.UI_EVENT_TABBAR_CLICK, index.toString())
            if (handled == 0 && version == gpuTransitionVersion) clearGpuTransitionCover()
        }
        if (previous is GpuPage && target != previous.getCurrentPath() && gpuTransitionCover == null &&
            !com.lingxia.view.GpuView.keepsSurfaces())
            prepareGpuTransition(version, dispatch)
        else dispatch.run()
    }

    internal fun prepareGpuTransition(version: Long, navigate: Runnable) {
        val previous = currentWebView as? GpuPage ?: return navigate.run()
        // A chrome change and the navigation after it cover the same frame: one copy serves both.
        outgoingCapture?.takeIf { it.first === previous }?.let {
            it.second.add(version to navigate)
            return
        }
        val waiters = mutableListOf(version to navigate)
        outgoingCapture = previous to waiters
        var settled = false
        fun finishCapture(preview: android.graphics.Bitmap?) {
            if (settled) {
                preview?.recycle()
                return
            }
            settled = true
            if (outgoingCapture?.second === waiters) outgoingCapture = null
            val current = waiters.filter { it.first == gpuTransitionVersion }
            LxLog.d(NAV_TAG, "outgoing preview ${previous.getWebTag()} ready=${preview != null} for ${waiters.map { "v${it.first}" }} now v$gpuTransitionVersion")
            if (current.isEmpty() || activity.isFinishing || activity.destroyed) {
                preview?.recycle()
                return
            }
            // A page that never drew still gets a cover: without one the incoming page slides
            // in on its own, a surface with no frame yet, which shows as a black card.
            showGpuTransitionFrame(preview, previous)
            val committed = Runnable {
                webViewContainer.postOnAnimation { current.forEach { it.second.run() } }
            }
            if (Build.VERSION.SDK_INT >= 29 && webViewContainer.isHardwareAccelerated && gpuTransitionCover != null) {
                webViewContainer.viewTreeObserver.registerFrameCommitCallback(committed)
                webViewContainer.invalidate()
            } else webViewContainer.postOnAnimation(committed)
        }
        val fallback = Runnable { finishCapture(null) }
        webViewContainer.postDelayed(fallback, OUTGOING_CAPTURE_TIMEOUT_MS)
        previous.captureReadyPreview { preview ->
            webViewContainer.removeCallbacks(fallback)
            finishCapture(preview)
        }
    }

    /**
     * Draw [webtag]'s page hidden behind the one shown while that one is captured for the cover:
     * its layout, surface and first frame then overlap the capture instead of following it.
     */
    internal fun stageIncoming(webtag: String?, version: Long) {
        if (webtag == null || !com.lingxia.view.GpuView.keepsSurfaces()) return
        stagingFor = version
        val stage = stage@{ view: View? ->
            val page = view as? GpuPage ?: return@stage
            if (version != stagingFor || version != gpuTransitionVersion || page === currentWebView ||
                activity.isFinishing || activity.destroyed) return@stage
            val parent = page.parent as? ViewGroup
            val container = when {
                // A kept page stays where it is, framed as it will be shown.
                parent?.parent === webViewContainer && parent.tag == RETIRED_GPU_CONTAINER -> parent as FrameLayout
                parent?.parent != null -> return@stage
                else -> FrameLayout(activity).apply {
                    parent?.removeView(page)
                    layoutParams = FrameLayout.LayoutParams(
                        FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT)
                    addView(page)
                    // Under the page shown, whose surface hole hides this one's window content.
                    webViewContainer.addView(this, 0)
                }
            }
            stagedIncoming = container
            page.visibility = View.VISIBLE
            page.stage()
        }
        NativeApi.awaitPageView(appId, currentSessionId, webtag) { view, _ ->
            activity.runOnUiThread { stage(view) }
        }?.let(stage)
    }

    /** Take a staged page that no navigation showed out of the window again. */
    internal fun dropStagedIncoming() {
        val container = stagedIncoming ?: return
        stagedIncoming = null
        val page = container.getChildAt(0)
        if (container.tag == "current_webview_container" || page === currentWebView) return
        (page as? GpuPage)?.pause()
        if (container.tag != RETIRED_GPU_CONTAINER) webViewContainer.removeView(container)
    }

    fun preserveGpuPageBeforeDisposal(page: GpuPage, release: Runnable) {
        if (currentWebView !== page || !page.isShown || activity.isFinishing || activity.destroyed || gpuTransitionCover != null) {
            release.run()
            return
        }
        val releaseOnce = object : Runnable {
            override fun run() {
                if (pendingGpuDisposals.remove(this)) release.run()
            }
        }
        pendingGpuDisposals.add(releaseOnce)
        // Pop/replace removes the runtime page before the host navigation event.
        // Detach its registry identity immediately, but retain pixels until the
        // replacement window buffer covers its SurfaceView.
        page.capturePreview { frame ->
            if (frame != null && currentWebView === page && !activity.isFinishing && !activity.destroyed && gpuTransitionCover == null)
                showGpuTransitionFrame(frame, page)
            else frame?.recycle()
            if (gpuTransitionCover != null && Build.VERSION.SDK_INT >= 29 && root.isHardwareAccelerated) {
                root.viewTreeObserver.registerFrameCommitCallback { root.post(releaseOnce) }
                root.invalidate()
            } else root.postOnAnimation(releaseOnce)
        }
    }

    internal fun clearGpuTransitionCover() {
        navigationCoverFor = null
        slideFinish = null
        // Cancelling the slide skips its end action; the show it carried is still owed.
        slideShow?.let { show ->
            slideShow = null
            LxLog.d(NAV_TAG, "slide cut short; showing now")
            show.run()
        }
        listOfNotNull(gpuTransitionCover, gpuOutgoingCover).forEach {
            it.animate().cancel()
            (it.parent as? ViewGroup)?.removeView(it)
            it.setImageDrawable(null)
        }
        gpuTransitionCover = null
        gpuOutgoingCover = null
        if (tabBarUnderCover) {
            tabBarUnderCover = false
            tabBar?.let { root.bringChildToFront(it) }
            activity.statusBand?.let { root.bringChildToFront(it) }
            root.findViewWithTag<View>("capsule_button")?.let { root.bringChildToFront(it) }
        }
    }

    internal fun animateGpuTransition(outgoing: android.graphics.drawable.Drawable,
                                     backwards: Boolean, version: Long, page: View) {
        val incoming = gpuTransitionCover ?: return
        val previous = android.widget.ImageView(activity).apply {
            scaleType = android.widget.ImageView.ScaleType.MATRIX
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            setBackgroundColor(android.graphics.Color.BLACK)
            setImageDrawable(outgoing)
            layoutParams = FrameLayout.LayoutParams(incoming.layoutParams as FrameLayout.LayoutParams)
        }
        gpuOutgoingCover = previous
        root.addView(previous, root.indexOfChild(incoming))
        val distance = root.width.toFloat() * if (backwards) -1f else 1f
        incoming.translationX = distance
        val interpolator = android.view.animation.DecelerateInterpolator()
        // Equal progress keeps the opaque edges touching throughout the slide.
        previous.animate().translationX(-distance).setDuration(300L).setInterpolator(interpolator).start()
        val show = Runnable { (page.parent as? FrameLayout)?.let { triggerOnPageShow(it) } }
        slideShow = show
        val gpu = page as? GpuPage
        gpu?.transition(if (backwards) com.lingxia.view.GpuView.TRANSITION_POP else com.lingxia.view.GpuView.TRANSITION_PUSH, 0f)
        var finished = false
        lateinit var finish: Runnable
        finish = Runnable {
            if (finished) return@Runnable
            finished = true
            if (slideFinish === finish) slideFinish = null
            incoming.setOnTouchListener(null)
            // The view's animator keeps listeners for its next animation.
            incoming.animate().setUpdateListener(null)
            gpu?.transition(com.lingxia.view.GpuView.TRANSITION_END, 0f)
            LxLog.d(NAV_TAG, "slide ${page.getWebTag()} done v$version now v$gpuTransitionVersion")
            if (slideShow === show) slideShow = null
            if (version == gpuTransitionVersion) {
                clearGpuTransitionCover()
                show.run()
            }
        }
        // The live page already sits under the slide: a touch falls through to it, and the
        // slide jumps to its end so what is shown is what was touched.
        incoming.isClickable = false
        incoming.setOnTouchListener { _, event ->
            if (event.actionMasked == android.view.MotionEvent.ACTION_DOWN) {
                LxLog.d(NAV_TAG, "touch during slide ${page.getWebTag()}; ending it")
                incoming.post(finish)
            }
            false
        }
        slideFinish = finish
        incoming.animate().translationX(0f).setDuration(300L).setInterpolator(interpolator)
            .setUpdateListener { gpu?.transition(com.lingxia.view.GpuView.TRANSITION_FRAME, incoming.translationX) }
            .withEndAction(finish).start()
    }

    /**
     * [passThrough]: the frame is of the live page under the cover, so touches go to it.
     * A null [frame]: the page has none, and shows the window through its surface.
     */
    internal fun showGpuTransitionFrame(frame: android.graphics.Bitmap?, source: View, passThrough: Boolean = false) {
        if (root.width <= 0 || root.height <= 0) {
            frame?.recycle()
            return
        }
        val origin = IntArray(2)
        val rootOrigin = IntArray(2)
        source.getLocationInWindow(origin)
        root.getLocationInWindow(rootOrigin)
        val snapshot = android.graphics.Bitmap.createBitmap(
            root.width, root.height, android.graphics.Bitmap.Config.ARGB_8888
        )
        val canvas = android.graphics.Canvas(snapshot)
        val previousCover = gpuTransitionCover
        val previousAlpha = previousCover?.alpha
        previousCover?.alpha = 0f
        try {
            root.draw(canvas)
        } finally {
            if (previousAlpha != null) previousCover.alpha = previousAlpha
        }
        val left = origin[0] - rootOrigin[0]
        val top = origin[1] - rootOrigin[1]
        // Only into the surface's hole, as on screen: chrome drawn over the page (a navigation
        // bar the page extends under) stays on top of it.
        val under = android.graphics.Paint().apply {
            xfermode = android.graphics.PorterDuffXfermode(android.graphics.PorterDuff.Mode.DST_OVER)
        }
        if (frame != null) {
            canvas.drawBitmap(frame, left.toFloat(), top.toFloat(), under)
            // This PixelCopy buffer was only read by the synchronous software canvas;
            // it never enters a display list. Do not retain it until the next GC.
            frame.recycle()
        } else {
            // The software draw clears a surface's hole; on screen the window shows through it.
            activity.window.decorView.background?.constantState?.newDrawable()?.mutate()?.let { background ->
                background.setBounds(left, top, left + source.width, top + source.height)
                canvas.saveLayer(null, under)
                background.draw(canvas)
                canvas.restore()
            }
        }
        snapshot.setHasAlpha(false)
        val cover = gpuTransitionCover ?: android.widget.ImageView(activity).apply {
            setBackgroundColor(android.graphics.Color.BLACK)
            scaleType = android.widget.ImageView.ScaleType.MATRIX
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            isClickable = true
            setOnTouchListener { view, event ->
                if (view.isClickable && event.actionMasked == android.view.MotionEvent.ACTION_DOWN)
                    LxLog.i(NAV_TAG, "touch at ${event.x.toInt()},${event.y.toInt()} held by the cover: the incoming page is not shown yet")
                false
            }
            root.addView(this)
            gpuTransitionCover = this
        }
        // Preserve the outgoing chrome too: hiding the navbar exposes an area
        // outside the GPU buffer. Keep the snapshot at its original pixel size.
        cover.layoutParams = FrameLayout.LayoutParams(snapshot.width, snapshot.height).apply {
            leftMargin = -root.paddingLeft
            topMargin = -root.paddingTop
        }
        cover.setImageBitmap(snapshot)
        cover.isClickable = !passThrough
        bringGpuTransitionCoverToFront()
    }

    internal fun bringGpuTransitionCoverToFront() {
        navigationBar?.let { root.bringChildToFront(it) }
        // A tab bar the navigation brought stays under the cover: the incoming snapshot carries it in.
        if (tabBarUnderCover) tabBar?.let { root.bringChildToFront(it) }
        // The snapshot owns navbar pixels until incoming content is presented.
        // Keep tabs interactive so a newer selection can supersede this transition.
        gpuTransitionCover?.let { root.bringChildToFront(it) }
        if (!tabBarUnderCover) tabBar?.let { root.bringChildToFront(it) }
        activity.statusBand?.let { root.bringChildToFront(it) }
        root.findViewWithTag<View>("capsule_button")?.let { root.bringChildToFront(it) }
    }

    internal fun syncTabBarFromRuntime() {
        // Reflect visibility from Rust TabBarState only
        val tabBarConfig = NativeApi.getTabBarState(appId)
        val visible = tabBarConfig?.visible ?: false
        showTabBar(visible)
        tabBarConfig?.let {
            tabBar?.setSelectedIndex(it.selectedIndex, notifyListener = false)
        }
    }

    /** A tab bar shown under the transition cover; raised when the cover goes. */
    internal var tabBarUnderCover = false

    /** Set while the launch cover holds the system bars on our behalf. */
    internal var navBarSyncDeferred = false

    internal fun showTabBar(show: Boolean) {
        if (activity.isMediaFullscreen) {
            activity.pendingTabBarVisibility = if (show) View.VISIBLE else View.INVISIBLE
            tabBar?.visibility = View.GONE
            syncNavigationBarToTabBar(visible = false)
            return
        }
        // Shown by a navigation under its cover, the bar would sit on the outgoing page.
        val arriving = show && tabBar?.visibility != View.VISIBLE && gpuTransitionCover != null
        tabBar?.visibility = if (show) View.VISIBLE else View.INVISIBLE
        if (arriving) {
            tabBarUnderCover = true
            bringGpuTransitionCoverToFront()
        }
        syncNavigationBarToTabBar(visible = show)
        updateLayoutMargins()
    }

    /** Only a visible, full-width strip owns the colour under the system buttons. */
    internal fun syncNavigationBarToTabBar(visible: Boolean) {
        if (!isMain) return
        // The launch cover owns the system bars until it lifts.
        if (!navBarSyncDeferred) {
            navBarSyncDeferred = SplashOverlay.doOnCoverGone {
                navBarSyncDeferred = false
                syncNavigationBarToTabBar(tabBar?.visibility == View.VISIBLE)
            }
        }
        if (navBarSyncDeferred) {
            LxAppActivity.updateNavigationBarTransparency(activity, isTabBarTransparent = true)
            return
        }
        val config = tabBar?.config
        // Page content runs under the buttons: they keep the system scrim. A transparent bar's
        // own strip under them does not, nor does the launch cover above.
        if (!visible || config == null) {
            LxAppActivity.updateNavigationBarTransparency(activity, isTabBarTransparent = true, scrim = true)
            return
        }
        val background = config.backgroundColor
        val isTransparent = Color.alpha(background) < 255
        if (tabBar?.shape == TabBarShape.FLOATING) {
            LxAppActivity.updateNavigationBarTransparency(activity, isTabBarTransparent = true, scrim = true)
            return
        }
        LxAppActivity.updateNavigationBarTransparency(activity, isTransparent, background)
    }


    /**
     * Show WebView with appropriate animation and trigger onPageShow
     */
    /**
     * Animate old container out with cleanup
     */
    internal fun animateOldContainerOut(
        oldContainer: ViewGroup,
        oldWebView: View,
        endX: Float,
        duration: Long,
        interpolator: AccelerateDecelerateInterpolator
    ) {
        oldContainer.animate()
            .translationX(endX)
            .setDuration(duration)
            .setInterpolator(interpolator)
            .withEndAction {
                try {
                    // Pause and clean up old WebView
                    oldWebView.pause()
                    oldWebView.visibility = View.GONE

                    // Remove old container from parent
                    (oldContainer.parent as? ViewGroup)?.removeView(oldContainer)

                } catch (e: Exception) {
                    LxLog.e(TAG, "Error cleaning up old container: ${e.message}")
                }
            }
            .start()
    }

    /**
     * Perform WebView transition animation with synchronized navbar animation
     *
     * Extracted from navigateToPage for reuse in coordinated navigation
     */
    internal fun performWebViewTransition(oldWebView: View?, newContainer: FrameLayout, isBackNavigation: Boolean, shouldAnimate: Boolean = true, navbarState: NavigationBarState? = null, deferPageShow: Boolean = false, retireAfter: GpuPage? = null) {
        // Get reference to old container BEFORE adding new one. A reused
        // container is already a child and can still carry the current tag, so
        // exclude it here or the page would be mistaken for its own predecessor.
        val oldContainer = webViewContainer.findViewWithTag<ViewGroup>("current_webview_container")
            ?.takeIf { it !== newContainer }
        oldContainer?.tag = "previous_webview_container" // Re-tag old container
        newContainer.tag = "current_webview_container"
        // The incoming page fills the parent again; kept ones are framed by layoutKeptPages.
        if (com.lingxia.view.GpuView.keepsSurfaces() && newContainer.layoutParams?.width != FrameLayout.LayoutParams.MATCH_PARENT) {
            newContainer.layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT)
            newContainer.translationX = 0f
            newContainer.translationY = 0f
        }

        try {
            if (newContainer.parent == null) {
                webViewContainer.addView(newContainer)
            } else {
                // Retired earlier but never detached, so its surface is intact:
                // showing it is the whole switch.
                newContainer.visibility = View.VISIBLE
                webViewContainer.bringChildToFront(newContainer)
            }
        } catch (e: Exception) {
            LxLog.e(TAG, "Error adding new container to webViewContainer: ${e.message}")
            return
        }
        pruneRetiredDuplicates(newContainer)
        if (gpuTransitionCover != null) bringGpuTransitionCoverToFront()
        // App-context webviews miss the activity's night override; sync the
        // freshly attached tree (see setupWebViewContentWithExisting).
        newContainer.dispatchConfigurationChanged(activity.resources.configuration)
        // Margins are measured before the caller makes it current.
        val incoming = newContainer.getChildAt(0)

        if (shouldAnimate) {
            // Set up animation based on navigation direction
            val slideInTranslation = if (isBackNavigation) -webViewContainer.width.toFloat() else webViewContainer.width.toFloat()
            val slideOutTranslation = if (isBackNavigation) webViewContainer.width.toFloat() else -webViewContainer.width.toFloat()

            // Set initial position for new container
            newContainer.translationX = slideInTranslation

            // Animate the transition
            val animationDuration = 300L

            // Animate navbar and webview together
            if (navbarState != null && navigationBar != null) {
                animateNavBar(navbarState, isBackNavigation)
            }

            // Update layout margins after navbar state change
            updateLayoutMargins(incoming)

            // Animate new container sliding in - SAME TIME AS NAVBAR
            newContainer.animate()
                .translationX(0f)
                .setDuration(animationDuration)
                .setInterpolator(android.view.animation.DecelerateInterpolator())
                .withEndAction {
                    // Trigger onPageShow after animation completes
                    triggerOnPageShow(newContainer)
                }
                .start()

            // Animate old container sliding out (if exists)
            oldContainer?.let { container ->
                container.animate()
                    .translationX(slideOutTranslation)
                    .setDuration(animationDuration)
                    .setInterpolator(android.view.animation.AccelerateInterpolator())
                    .withEndAction {
                        retireContainer(container)
                    }
                    .start()
            }
        } else {
            // No animation - update navbar immediately
            if (navbarState != null && navigationBar != null) {
                updateNavBar(navbarState)
            }

            // Update layout margins after navbar state change
            updateLayoutMargins(incoming)

            newContainer.translationX = 0f

            // Take the old container off screen — retired, not necessarily
            // removed; see retireContainer. Under an unpresented GPU page it
            // stays up until that page's first frame, then both swap at once.
            oldContainer?.let { container ->
                if (retireAfter == null) retireContainer(container)
                else retireAfter.revealOnFirstFrame {
                    if (container.tag != "current_webview_container") retireContainer(container)
                }
            }

            // Trigger onPageShow immediately
            if (!deferPageShow) triggerOnPageShow(newContainer)
        }
    }

    /**
     * Trigger onPageShow for WebView container
     *
     * IMPORTANT: Post to next frame to ensure all UI components (including pullToRefreshHelper)
     * are fully initialized before JS onShow is triggered
     */
    internal fun triggerOnPageShow(container: FrameLayout) {
        container.post {
            try {
                val webView = container.getChildAt(0) as? View
                if (webView == null) LxLog.d(NAV_TAG, "onPageShow skipped: empty container")
                if (webView?.getAppId() != null && webView.getCurrentPath() != null) {
                    val pagePath = webView.getCurrentPath()!!
                    LxLog.d(NAV_TAG, "onPageShow ${webView.getWebTag()}")
                    NativeApi.onPageShow(webView.getAppId()!!, webView.pageIdentity() ?: pagePath)
                    if (isMain) activity.applyPageOrientation(pagePath)
                }
            } catch (e: Exception) {
                LxLog.e(TAG, "Failed to call nativeOnPageShow in performWebViewTransition: ${e.message}")
            }
        }
    }

    /**
     * Clean up old container after animation
     */
    /**
     * Paths the TabBar owns. The runtime keeps a tab page alive as a warm
     * singleton, so its view stays in the window between visits rather than
     * being torn down and rebuilt on every switch.
     */
    internal fun isTabPath(path: String?): Boolean {
        if (path.isNullOrEmpty()) return false
        val normalized = path.substringBefore('?').substringBefore('#')
        return tabBar?.config?.list?.any {
            it.pagePath.substringBefore('?').substringBefore('#') == normalized
        } == true
    }

    /**
     * Take [container] off screen.
     *
     * A tab page stays attached and hidden: detaching its WebView from the
     * window destroys the compositor surface, and the blank fill while the
     * surface is rebuilt is exactly what a tab switch would show. Hidden costs
     * no drawing, and the count is bounded by the tab list.
     *
     * Everything else is removed as before — a pushed page is not coming back.
     */
    internal fun retireContainer(container: ViewGroup) {
        val gpu = container.getChildAt(0) as? GpuPage
        gpu?.pause()
        val path = (container.getChildAt(0) as? View)?.getCurrentPath()
        if (gpu != null && isTabPath(path) && com.lingxia.view.GpuView.keepsSurfaces()) {
            // Stays attached behind the current page: the page fades its layer and the
            // runtime decides whether its surface is kept (surface_retention).
            container.translationX = 0f
            container.tag = RETIRED_GPU_CONTAINER
        } else if (isTabPath(path)) {
            container.translationX = 0f
            container.visibility = View.GONE
        } else {
            cleanupOldContainer(container)
        }
    }

    /**
     * Drop a retired container left over from an earlier instance of the page
     * now on screen — a tab page rebuilt by `reLaunch`/`redirectTo` gets a new
     * WebView, and the old one must not linger behind it. Only hidden
     * containers qualify: a visible one is still mid-transition.
     */
    internal fun pruneRetiredDuplicates(keep: ViewGroup) {
        val keepPath = (keep.getChildAt(0) as? View)?.getCurrentPath() ?: return
        val normalized = keepPath.substringBefore('?').substringBefore('#')
        for (index in webViewContainer.childCount - 1 downTo 0) {
            val child = webViewContainer.getChildAt(index) as? ViewGroup ?: continue
            if (child === keep || (child.visibility != View.GONE && child.tag != RETIRED_GPU_CONTAINER)) continue
            val childPath = (child.getChildAt(0) as? View)?.getCurrentPath() ?: continue
            if (childPath.substringBefore('?').substringBefore('#') == normalized) {
                cleanupOldContainer(child)
            }
        }
    }

    internal fun cleanupOldContainer(container: ViewGroup) {
        try {
            webViewContainer.removeView(container)
        } catch (e: Exception) {
            LxLog.e(TAG, "Error cleaning up old container: ${e.message}")
        }
    }

    /**
     * Navigate to a page with coordinated navbar and webview updates
     *
     * IMPROVEMENT: Coordinates navbar and webview updates in the same step
     * @param isReplace Whether this is a replace navigation
     * @param isBackNavigation Whether this is a back navigation
     */
    internal fun navigateToPage(
        newWebView: View,
        isReplace: Boolean = false,
        isBackNavigation: Boolean = false
    ) {
        val version = gpuTransitionVersion
        val animateGpu = newWebView is GpuPage && gpuTransitionCover != null && !isReplace
        fun failedGpuPresentation() {
            LxLog.d(NAV_TAG, "reveal ${newWebView.getWebTag()} failed v$version parent=${newWebView.parent != null}")
            clearGpuTransitionCover()
            activity.releaseBackHold(version)
            if (animateGpu) (newWebView.parent as? FrameLayout)?.let { triggerOnPageShow(it) }
        }
        if (newWebView is GpuPage && gpuTransitionCover != null) {
            var copyRetries = 0
            fun revealPresentedFrame() {
                fun reveal(frame: android.graphics.Bitmap?) {
                    if (version != gpuTransitionVersion || activity.isFinishing || activity.destroyed) {
                        LxLog.d(NAV_TAG, "reveal ${newWebView.getWebTag()} stale v$version now v$gpuTransitionVersion")
                        frame?.recycle()
                        return
                    }
                    if (frame == null) {
                        LxLog.d(NAV_TAG, "reveal ${newWebView.getWebTag()} copy missed v$version retry=$copyRetries")
                        if (++copyRetries > 1) { failedGpuPresentation(); return }
                        newWebView.resume()
                        // A page with nothing new to draw presents nothing by itself; waiting for
                        // its next frame stalled the push. This asks for one, then copies it.
                        newWebView.captureReadyPreview { retried -> reveal(retried) }
                        return
                    }
                    // PixelCopy waits for the submitted GPU buffer, unlike the
                    // presentation callback. Commit those pixels before uncovering.
                    val outgoing = gpuTransitionCover?.drawable
                    if (gpuTransitionCover != null) showGpuTransitionFrame(frame, newWebView, passThrough = !animateGpu)
                    if (animateGpu && outgoing != null) {
                        animateGpuTransition(outgoing, isBackNavigation, version, newWebView)
                        activity.releaseBackHold(version)
                        return
                    }
                    activity.releaseBackHold(version)
                    // The show waited for a slide; another cover owner (a tab bar change) took
                    // the outgoing cover, so no slide runs and the show is due now.
                    if (animateGpu) LxLog.d(NAV_TAG, "reveal ${newWebView.getWebTag()} without slide v$version")
                    val committed = Runnable {
                        webViewContainer.postOnAnimation {
                            if (version == gpuTransitionVersion) clearGpuTransitionCover()
                            if (animateGpu && version == gpuTransitionVersion)
                                (newWebView.parent as? FrameLayout)?.let { triggerOnPageShow(it) }
                        }
                    }
                    if (Build.VERSION.SDK_INT >= 29 && webViewContainer.isHardwareAccelerated) {
                        webViewContainer.viewTreeObserver.registerFrameCommitCallback(committed)
                        webViewContainer.invalidate()
                    } else webViewContainer.postOnAnimation(committed)
                }
                newWebView.capturePreview { frame -> reveal(frame) }
            }
            // A re-pushed page's surface still holds its previous instance's frame; the slide
            // copies the surface, so it waits for the core to reveal a frame of this instance.
            newWebView.afterCurrentFrame { success ->
                LxLog.d(NAV_TAG, "presented ${newWebView.getWebTag()} ok=$success v$version now v$gpuTransitionVersion")
                if (version == gpuTransitionVersion) {
                    if (success) revealPresentedFrame() else failedGpuPresentation()
                }
            }
        } else {
            clearGpuTransitionCover()
            activity.releaseBackHold(version)
        }
        try {
            val targetPath = normalizePath(newWebView.getCurrentPath())
            // Get current WebView before changes
            val oldWebView = currentWebView

            if (oldWebView != null && oldWebView != newWebView) {
                NativeBridge.notifyPageInactive(oldWebView)
            }

            val navbarState = getNavBarState(appId, targetPath)

            // Keep the container this WebView already lives in when it is
            // still attached. Taking a WebView out of the window destroys its
            // compositor surface, and rebuilding one costs frames the switch
            // cannot hide: the page lands on a blank fill until it composites
            // again — measured at ~8 frames on a mid-range device, which is the
            // flash a tab switch shows. `attachWebViewToUI` already reuses an
            // attached wrapper for the same reason.
            val liveContainer = (newWebView.parent as? FrameLayout)
                ?.takeIf { it.parent === webViewContainer }
            if (stagedIncoming === liveContainer) stagedIncoming = null else dropStagedIncoming()

            if (liveContainer == null && newWebView.parent != null) {
                (newWebView.parent as? ViewGroup)?.removeView(newWebView)
            }

            // Kept surfaces switch GPU pages without a cover: the incoming page stays off screen
            // over the outgoing one until, after layout, it holds a current frame or presents one.
            val keepSwitch = com.lingxia.view.GpuView.keepsSurfaces() && isReplace &&
                newWebView is GpuPage && oldWebView is GpuPage && oldWebView !== newWebView &&
                gpuTransitionCover == null

            // IMPORTANT: Make sure the new WebView is fully prepared before animation
            newWebView.visibility = View.VISIBLE
            newWebView.resume()

            // Reuse the attached container, or build one for a page arriving
            // fresh. The current-page tag is stamped by the transition, once it
            // has told the incoming container apart from the outgoing one.
            val newContainer = liveContainer ?: FrameLayout(activity).apply {
                layoutParams = FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.MATCH_PARENT,
                    FrameLayout.LayoutParams.MATCH_PARENT
                )

                try {
                    addView(newWebView)
                } catch (e: Exception) {
                    LxLog.e(TAG, "Error adding WebView to container: ${e.message}")
                    return@apply
                }
            }

            NativeBridge.attachIfNeeded(newWebView)

            ensurePullToRefreshHelper().attachToWebView(newWebView)
            updatePullToRefreshEnabledForPath(targetPath)

            if (oldWebView != newWebView) {
                NativeBridge.notifyPageActive(newWebView)
            }

            // Use coordinated WebView transition (handles all animation and onPageShow)
            // Only animate for forward/backward navigation, not for replace operations (tab switch, launch, replace)
            val shouldAnimate = !isReplace && !animateGpu
            chromeInTransitFor = 0L
            performWebViewTransition(oldWebView, newContainer, isBackNavigation, shouldAnimate, navbarState, animateGpu,
                retireAfter = if (keepSwitch) newWebView as GpuPage else null)

            // Update the current WebView reference
            currentWebView = newWebView
            // The outgoing page's frame, or the cover of it, still shows the material meanwhile.
            if (keepSwitch || gpuTransitionCover != null) awaitFirstFrame(null)

        } catch (e: Exception) {
            if (version == gpuTransitionVersion) {
                clearGpuTransitionCover()
                activity.releaseBackHold(version)
            }
            LxLog.e(TAG, "Error in coordinated navigation: ${e.message}", e)
        }
    }

    private var barGlyphsUnderCover: NavigationBarState? = null

    /** The bar icons suit the launch cover until it lifts, then the page. */
    internal fun holdBarGlyphs() {
        if (!SplashOverlay.doOnCoverGone(::restoreBarGlyphs)) restoreBarGlyphs()
    }

    private fun restoreBarGlyphs() {
        applyStatusBarGlyphs(barGlyphsUnderCover)
        barGlyphsUnderCover = null
        val dark = gpuChrome?.dark ?: ((activity.resources.configuration.uiMode and
            Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES)
        WindowCompat.getInsetsController(activity.window, activity.window.decorView)
            .isAppearanceLightNavigationBars = !dark
    }

    /** Keep status bar glyphs legible against native chrome or custom content. */
    internal fun applyStatusBarGlyphs(navbarState: NavigationBarState?) {
        if (!isMain) return
        if (SplashOverlay.lightBars(activity) != null) {
            barGlyphsUnderCover = navbarState
            return
        }
        val band = activity.statusBand?.takeIf { it.visibility == View.VISIBLE }
        val bandColor = (band?.background as? android.graphics.drawable.ColorDrawable)?.color
        val lightGlyphs = bandColor?.let { NavigationBar.ColorUtils.isColorDark(it) } ?: gpuChrome?.dark ?: if (navbarState != null) {
            // The bar's text colour follows the page's appearance pin even while the bar is hidden.
            !NavigationBar.ColorUtils.isColorDark(navbarState.navigationBarForegroundColor)
        } else {
            (activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
                Configuration.UI_MODE_NIGHT_YES
        }
        // Only on a change: an appearance write marks the window attributes changed, and
        // the next traversal pays a window relayout for it even when the value is the same.
        val controller = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
        if (controller.isAppearanceLightStatusBars != !lightGlyphs) {
            controller.isAppearanceLightStatusBars = !lightGlyphs
        }
    }

    internal fun animateNavBar(navbarState: NavigationBarState, isBackNavigation: Boolean) {
        applyStatusBarGlyphs(navbarState)
        if (!navbarState.showNavbar) {
            navigationBar?.visibility = View.GONE
            if (activity.isMediaFullscreen) {
                activity.pendingNavBarVisibility = View.GONE
            }
            return
        }

        navigationBar?.apply {
            visibility = View.VISIBLE
            translationX = if (isBackNavigation) -width.toFloat() else width.toFloat()

            configure(
                navbarState = navbarState,
                onBackClickListener = { handleBackButtonClick() },
                onHomeClickListener = { handleHomeButtonClick() },
                disableAnimation = false
            )
        }
        if (activity.isMediaFullscreen) {
            activity.pendingNavBarVisibility = View.VISIBLE
            navigationBar?.visibility = View.GONE
        }
    }

    internal fun updateNavBar(navbarState: NavigationBarState) {
        applyStatusBarGlyphs(navbarState)
        if (!navbarState.showNavbar) {
            navigationBar?.visibility = View.GONE
            if (activity.isMediaFullscreen) {
                activity.pendingNavBarVisibility = View.GONE
            }
            return
        }

        navigationBar?.apply {
            visibility = View.VISIBLE
            configure(
                navbarState = navbarState,
                onBackClickListener = { handleBackButtonClick() },
                onHomeClickListener = { handleHomeButtonClick() },
                disableAnimation = true
            )
        }
        if (activity.isMediaFullscreen) {
            activity.pendingNavBarVisibility = View.VISIBLE
            navigationBar?.visibility = View.GONE
        }
    }

    /**
     * Navigation transitions pre-apply the target page's top offset, and the
     * webview/navbar layers animate independently; whatever strip of this
     * container they expose must carry the resolved scheme, not white.
     */
    internal fun applyCanvasBackground() {
        val themed = resolveCanvasColor() ?: return
        if (!isMain) {
            root.setBackgroundColor(themed)
            return
        }
        // While the launch cover is up, the canvas behind it belongs to the
        // launch, not to the app theme. It is not idle scenery either: a home
        // page that redirects on boot tears its WebView down and builds
        // another, and for those frames the canvas is all there is. Painted
        // the theme's colorBackground that reads as a white flash punched
        // through the cover; painted the launch background it is the colour
        // the launch started from.
        val launch = SplashOverlay.backgroundColor(activity)
        val deferred = launch != null && SplashOverlay.doAfterCoverRemoved {
            root.setBackgroundColor(themed)
            activity.window.setBackgroundDrawable(android.graphics.drawable.ColorDrawable(themed))
        }
        if (deferred) {
            root.setBackgroundColor(launch!!)
            // The window background too: the frame the cover is detached on is
            // one the WebView may not have composited into yet, and the window
            // is what shows through then — the theme's is a light flash
            // punched through the end of the launch.
            activity.window.setBackgroundDrawable(android.graphics.drawable.ColorDrawable(launch))
        } else {
            root.setBackgroundColor(themed)
            // The window as well: a deferred pass may have painted it the
            // launch colour, and an appearance change repaints through here —
            // the two surfaces must not part ways, or the stale one shows
            // through wherever the bars and containers move during navigation.
            activity.window.setBackgroundDrawable(android.graphics.drawable.ColorDrawable(themed))
        }
    }

    /**
     * The colour the canvas behind the page should be.
     *
     * The page's floor first, which the core answers for: it is the
     * colour the lxapp paints its own page with, so every strip of canvas the page does not cover —
     * the one a pull-to-refresh opens above it, the one a navigation
     * transition slides views across — reads as part of the page rather than
     * as a seam. The activity theme is the fallback, and a poor one on its
     * own: the generated host manifest asks for a light-only AppCompat theme,
     * so `colorBackground` stays white even in dark mode.
     *
     * Null only when neither source resolves, which leaves the canvas alone
     * rather than painting it a colour we do not believe in.
     */
    internal fun resolveCanvasColor(): Int? {
        gpuChrome?.let { return it.canvas }
        NativeApi.floorColor(appId, getCurrentPageWebTag().orEmpty())?.let { return it }

        val value = android.util.TypedValue()
        if (!activity.theme.resolveAttribute(android.R.attr.colorBackground, value, true)) return null
        return if (value.resourceId != 0) {
            androidx.core.content.ContextCompat.getColor(activity, value.resourceId)
        } else {
            value.data
        }
    }

    internal fun createNavBar() {
        if (navigationBar != null) return

        try {
            val statusBarHeight = statusInset()
            navigationBar = NavigationBar(activity).apply {
                gpuChrome?.let { setTheme(NavigationBar.Theme(it.bar, it.content, it.barLine)) }
                layoutParams = FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    getCalculatedContentHeightPx()
                ).apply {
                    gravity = Gravity.TOP
                    topMargin = 0  // Start from very top
                }

                fitStatusInset(statusBarHeight)
                setOnBackButtonClickListener { handleBackButtonClick() }
                setOnHomeButtonClickListener { handleHomeButtonClick() }
                // A page drawing this bar under its dialog needs the new title, not the old one.
                onTitleChanged = Runnable { if (topLayerOpen) recaptureGpuBars() }
                visibility = View.GONE
            }

            root.addView(navigationBar)
        } catch (e: Exception) {
            navigationBar = null
        }
    }

    internal fun updateNavigationBar(config: NavigationBarState?, isBackNavigation: Boolean, disableAnimation: Boolean = false, targetPath: String? = null) {
        val pathForNavbar = targetPath ?: currentWebView?.getCurrentPath() ?: ""
        val navbarState = config ?: NativeApi.getNavigationBarState(appId, pathForNavbar)

        applyStatusBarGlyphs(navbarState)
        if (navbarState != null) {
            // Create navbar if needed
            if (navigationBar == null) {
                createNavBar()
            }

            navigationBar?.configure(
                navbarState = navbarState,
                onBackClickListener = { handleBackButtonClick() },
                onHomeClickListener = { handleHomeButtonClick() },
                disableAnimation = disableAnimation
            )
            if (activity.isMediaFullscreen) {
                val shouldShow = navbarState.showNavbar ||
                    navbarState.showBackButton ||
                    navbarState.showHomeButton
                activity.pendingNavBarVisibility = if (shouldShow) View.VISIBLE else View.GONE
                navigationBar?.visibility = View.GONE
            }
        } else {
            // Hide navbar completely
            navigationBar?.visibility = View.GONE
            if (activity.isMediaFullscreen) {
                activity.pendingNavBarVisibility = View.GONE
            }
        }

        updateLayoutMargins()
        updateCapsuleButton(navbarState)
    }

    /**
     * Handles the click event from the NavigationBar's back button.
     */
    internal fun handleBackButtonClick() {
        NativeApi.onLxappEvent(appId, NativeApi.UI_EVENT_NAVIGATION_CLICK, NativeApi.NAVIGATION_ACTION_BACK)
    }

    /**
     * Handles the click event from the NavigationBar's home button.
     */
    internal fun handleHomeButtonClick() {
        NativeApi.onLxappEvent(appId, NativeApi.UI_EVENT_NAVIGATION_CLICK, NativeApi.NAVIGATION_ACTION_HOME)
    }


    // Helper to calculate the Y translation based on visible bars
    internal fun calculateWebViewTranslationY(): Float {
        // Since topMargin in updateLayoutMargins() already handles NavigationBar positioning,
        // and we no longer support TOP positioned TabBars, no additional offset is needed
        val tabBarOffset = 0
        // Return only TabBar offset, NavigationBar is handled by topMargin
        return tabBarOffset.toFloat()
    }

    // Close the current LxApp
    fun closeLxApp(sessionId: Long = currentSessionId) {
        // Notify native layer first
        if (!notifyLxAppClosed(sessionId)) {
            Log.w(TAG, "Ignoring stale close callback for appId=$appId sessionId=$sessionId")
            return
        }
        ++gpuTransitionVersion
        clearGpuTransitionCover()

        // Pause and clean up current WebView
        currentWebView?.let { webView ->
            webView.pause()
            webView.visibility = View.GONE
        }
        webViewContainer.removeAllViews()
        currentWebView = null

        // Hide tab bar with animation (capsule and navbar remain)
        showTabBar(false)

        // Clear current app state
        appId = ""

        // Get next LxApp from Rust stack and open it
        val currentLxApp = NativeApi.getCurrentLxApp()
        if (currentLxApp != null && currentLxApp.isValid()) {
            // Switching within this Activity never calls onStart. Re-enter the
            // retained route through the session-checked open lifecycle so the
            // caller receives App.onShow without another App.onLaunch.
            val path = NativeApi.onLxAppPageOpened(
                currentLxApp.appId, "", currentLxApp.sessionId
            )
            if (path.isNotBlank()) openLxApp(currentLxApp.appId, currentLxApp.sessionId)
        }
    }

    /** Switch to a different LxApp in the current activity, on its current page. */
    fun openLxApp(appId: String, sessionId: Long) {
        if (sessionId <= 0L) {
            LxLog.e(TAG, "Refusing to open app without valid sessionId: appId=$appId")
            return
        }

        // Ensure all UI operations are on the main thread
        activity.runOnUiThread {
            ++gpuTransitionVersion
            clearGpuTransitionCover()
            // Update app state (no intent extras needed - we're not switching activities)
            this.appId = appId
            this.currentSessionId = sessionId
            if (isMain) LxApp.takeMainScheme(activity)

            // 1. Necessary preparation (build tabbar, etc.)
            prepareLxApp(appId)

            // 2. Check whether to show capsule button (home=hide, others=show)
            updateCapsuleButtonVisibility(appId)

            // 3. Call navigate as entry point
            navigate(null, AnimationType.NONE)
            if (isMain) activity.restyleOverlays()
        }
    }

    /**
     *  Necessary preparation for LxApp (build tabbar, etc.)
     */
    internal fun prepareLxApp(appId: String) {
        // Pause current WebView
        currentWebView?.let { webView ->
            webView.pause()
            webView.visibility = View.GONE
        }

        // Clear WebView container for new app
        webViewContainer.removeAllViews()
        currentWebView = null
        pullToRefreshHelper?.setEnabled(false)

        // Build tab bar configuration for new app (tabbar is dynamic).
        //
        // The same setup the first lxapp gets, not just a new config: this app
        // may be the first to declare a strip at all, and the strip's height
        // and the page's bottom margin are both derived here. Setting only the
        // config left the second lxapp laid out for the first one's strip until
        // some later window-insets pass corrected it — and adding the "more"
        // panel to the decor view is exactly such a pass, so the page jumped
        // under the panel the moment it opened.
        val tabBarConfig = NativeApi.getTabBarState(appId)
        setupTabBar(tabBarConfig)
        // Reflect visibility from Rust state, not inferred by presence
        showTabBar(tabBarConfig?.visible == true)
        // Re-measure with the visibility this app actually asked for: the
        // margins above were computed while the previous app's strip was still
        // the one on screen.
        updateLayoutMargins()
        root.requestApplyInsets()
    }

    /**
     * Check whether to show capsule button (home=hide, others=show)
     */
    internal fun updateCapsuleButtonVisibility(appId: String) {
        if (!shouldShowCapsuleButton(appId, currentSessionId)) {
            val capsuleButton = root.findViewWithTag<View>("capsule_button")
            capsuleButton?.visibility = View.GONE
        } else {
            updateCapsuleButton()
        }
    }

    // Update capsule button visibility
    internal fun updateCapsuleButton(navbarState: NavigationBarState? = null) {
        root.post {
            val capsule = root.findViewWithTag<CapsuleButton>("capsule_button")
            if (!shouldShowCapsuleButton(appId, currentSessionId)) {
                capsule?.visibility = View.GONE
            } else {
                if (capsule == null) {
                    addCapsuleButton(navbarState)
                } else {
                    val state = navbarState ?: NativeApi.getNavigationBarState(
                        appId,
                        currentWebView?.getCurrentPath() ?: ""
                    )
                    capsule.applyStyle(
                        state?.capsuleBackgroundColor ?: NavigationBarState.DEFAULT_CAPSULE_BACKGROUND_COLOR,
                        state?.capsuleForegroundColor ?: NavigationBarState.DEFAULT_CAPSULE_FOREGROUND_COLOR,
                        state?.capsuleDividerColor ?: NavigationBarState.DEFAULT_CAPSULE_DIVIDER_COLOR,
                        state?.capsuleInteractionColor ?: NavigationBarState.DEFAULT_CAPSULE_INTERACTION_COLOR
                    )
                    capsule.visibility = View.VISIBLE
                    layoutCapsuleButton()
                }
            }
        }
    }

    // Get current app ID

    internal fun getCurrentPageWebTag(): String? = currentWebView?.getWebTag()

}
