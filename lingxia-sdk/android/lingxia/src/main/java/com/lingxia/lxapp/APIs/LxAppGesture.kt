package com.lingxia.lxapp.APIs

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import com.lingxia.lxapp.LxApp
import com.lingxia.lxapp.LxAppActivity
import com.lingxia.lxapp.accessibleName
import com.lingxia.lxapp.getWebTag
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference

/**
 * Real touch gestures for test automation (JNI). Events reach the presenting
 * activity's window at their planned times, so every interceptor on the way
 * sees them.
 */
internal object LxAppGesture {
    private class Finger(
        val pointerId: Int,
        val origin: Triple<Float, Float, Float>,
        var x: Float,
        var y: Float,
    )

    private val fingers = ConcurrentHashMap<Long, Finger>()
    private val nextFinger = AtomicLong(1)
    // Every finger down forms one multi-pointer stream, as on a touchscreen; guarded by [stream].
    private val stream = Any()
    private val active = java.util.TreeMap<Int, Finger>()
    private var streamDown = 0L
    private val main = Handler(Looper.getMainLooper())

    /**
     * Runs one gesture segment on the calling (non-main) thread and returns
     * `{delivered, events, durationMs, finger}` or `{error}`. Points are
     * `[x, y, atMs]`: page CSS pixels of [webtag]'s page, or window points
     * when [webtag] is empty.
     */
    @JvmStatic
    fun perform(appId: String, webtag: String, request: String): String = try {
        performChecked(appId, webtag, JSONObject(request)).toString()
    } catch (e: Throwable) {
        JSONObject().put("error", e.message ?: e.toString()).toString()
    }

    /** Where [webtag]'s page sits in the window, `{x, y}` in window points; the window itself is at 0, 0. */
    @JvmStatic
    fun windowFrame(appId: String, webtag: String): String = try {
        onMain {
            val activity = presenting(appId)
            val (x, y, density) = origin(appId, webtag)
            val window = IntArray(2).also { activity.window.decorView.getLocationOnScreen(it) }
            JSONObject().put("x", ((x - window[0]) / density).toDouble()).put("y", ((y - window[1]) / density).toDouble())
        }.toString()
    } catch (e: Throwable) {
        JSONObject().put("error", e.message ?: e.toString()).toString()
    }

    /**
     * Who takes a touch at `{x, y}` (page CSS pixels of [webtag]'s page, or window points), chosen
     * as [dispatch] sends it: the blocking overlay's window if one is up, else the activity's, down
     * the topmost shown child under the point that handles touches. `{windowPoint, receiver,
     * localPoint?}`, receiver tagged by `kind`.
     */
    @JvmStatic
    fun receiver(appId: String, webtag: String, request: String): String = try {
        val at = JSONObject(request)
        onMain {
            val activity = presenting(appId)
            val (originX, originY, density) = origin(appId, webtag)
            val sx = originX + at.getDouble("x").toFloat() * density
            val sy = originY + at.getDouble("y").toFloat() * density
            val decor = activity.window.decorView
            val window = IntArray(2).also { decor.getLocationOnScreen(it) }
            val out = JSONObject().put("windowPoint", JSONArray()
                .put(((sx - window[0]) / density).toDouble()).put(((sy - window[1]) / density).toDouble()))
            fun local(view: View): JSONArray {
                val o = IntArray(2).also { view.getLocationOnScreen(it) }
                return JSONArray().put(((sx - o[0]) / density).toDouble()).put(((sy - o[1]) / density).toDouble())
            }
            val overlay = com.lingxia.lxapp.GpuOverlays.touchTarget(activity)
            if (overlay != null) {
                if (!within(overlay, sx, sy)) throw IllegalStateException("the point is outside the app's window")
                return@onMain out.put("receiver", JSONObject().put("kind", "feedback").put("label", "feedback layer"))
                    .put("localPoint", local(overlay))
            }
            // A system window (a permission sheet, an alert) holds focus over ours and takes the touch.
            if (!activity.hasWindowFocus()) {
                return@onMain out.put("receiver", JSONObject().put("kind", "system").put("label", "a window over the app"))
            }
            val hit = hit(decor, sx, sy)
                ?: return@onMain out.put("receiver", JSONObject().put("kind", "other").put("label", "nothing takes the touch"))
            var view: View? = hit
            while (view != null) {
                when {
                    view is com.lingxia.lxapp.GpuPage -> return@onMain out.put("receiver", JSONObject()
                        .put("kind", "page").put("app_id", view.getAppId())
                        .put("page_instance_id", view.getPageInstanceId()).put("label", "GPU page"))
                        .put("localPoint", local(view))
                    view is com.lingxia.lxapp.WebPage ->
                        return@onMain out.put("receiver", JSONObject().put("kind", "webview").put("webtag", view.getWebTag().orEmpty()))
                    view.javaClass.simpleName in CHROME ->
                        return@onMain out.put("receiver", JSONObject().put("kind", "chrome").put("label", view.javaClass.simpleName))
                }
                view = view.parent as? View
            }
            out.put("receiver", JSONObject().put("kind", "other").put("label", "${hit.javaClass.simpleName} in the window"))
        }.toString()
    } catch (e: Throwable) {
        JSONObject().put("error", e.message ?: e.toString()).toString()
    }

    private val CHROME = setOf("TabBar", "NavigationBar", "CapsuleButton")

    private fun within(view: View, sx: Float, sy: Float): Boolean {
        val o = IntArray(2).also { view.getLocationOnScreen(it) }
        return sx >= o[0] && sy >= o[1] && sx < o[0] + view.width && sy < o[1] + view.height
    }

    /** The view a down at screen point (sx, sy) ends in: the topmost shown child that handles it, else the group. */
    private fun hit(view: View, sx: Float, sy: Float): View? {
        if (!view.isShown || !within(view, sx, sy)) return null
        if (view is com.lingxia.lxapp.GpuPage || view is com.lingxia.lxapp.WebPage) return view
        if (view is ViewGroup) {
            val children = (0 until view.childCount).map { view.getChildAt(it) }
            for (child in children.withIndex().sortedWith(compareBy({ -it.value.z }, { -it.index })).map { it.value }) {
                hit(child, sx, sy)?.let { return it }
            }
        }
        return if (view.isClickable || view.isLongClickable) view else null
    }

    /** The on-screen part of the page (or window) as `{left, top, width, height}` in its own points. */
    @JvmStatic
    fun viewport(appId: String, webtag: String): String = try {
        onMain {
            val activity = presenting(appId)
            val view = if (webtag.isEmpty()) activity.window.decorView else {
                findPage(activity.window.decorView, webtag)
                    ?: throw IllegalStateException("page $webtag is not attached")
            }
            val visible = android.graphics.Rect()
            if (!view.getGlobalVisibleRect(visible)) throw IllegalStateException("page $webtag is not on screen")
            // The visible rect is in window coordinates: a window inset by a cutout starts right of the screen's edge.
            val at = IntArray(2).also { view.getLocationInWindow(it) }
            val density = activity.resources.displayMetrics.density
            JSONObject()
                .put("left", ((visible.left - at[0]) / density).toDouble())
                .put("top", ((visible.top - at[1]) / density).toDouble())
                .put("width", (visible.width() / density).toDouble())
                .put("height", (visible.height() / density).toDouble())
        }.toString()
    } catch (e: Throwable) {
        JSONObject().put("error", e.message ?: e.toString()).toString()
    }

    /**
     * Host chrome a user can press (tab items, navigation bar buttons, the
     * capsule), found in the activity's own view tree by its label: the
     * accessible description, else its text. Pages are not searched. Each is
     * `{label, role, scope, selected, bounds: [x, y, w, h]}` in window points.
     */
    @JvmStatic
    fun chrome(appId: String, scope: String): String = try {
        onMain {
            val activity = presenting(appId)
            val decor = activity.window.decorView
            val origin = IntArray(2).also { decor.getLocationOnScreen(it) }
            val density = activity.resources.displayMetrics.density
            val out = JSONArray()
            fun visit(view: View, area: String) {
                if (view is com.lingxia.lxapp.GpuPage) {
                    // A GPU page's recovery panel is host chrome drawn inside the page.
                    for (panel in tagged(view, com.lingxia.view.GpuView.RECOVERY_TAG)) {
                        val before = out.length()
                        if (view.isShown) visit(panel, area)
                        if (out.length() == before) {
                            val state = "page shown ${view.isShown}, panel shown ${panel.isShown}, " +
                                "laid out ${panel.isLaidOut}, ${panel.width}x${panel.height}, " +
                                "a11y ${panel.importantForAccessibility}"
                            // Once per panel and state: readers poll.
                            if (unread.put(panel, state) != state) android.util.Log.i("LingXia.Chrome", "recovery panel unread: $state")
                        }
                    }
                    return
                }
                val skipped = when {
                    !view.isShown -> "not shown"
                    // Faded out but still laid out (a player's controls): nobody sees or presses it.
                    view.alpha == 0f -> "transparent"
                    view is com.lingxia.lxapp.WebPage -> "a web page"
                    // Bars under a GPU page's open dialog are out of reach, as for assistive tech.
                    view.importantForAccessibility == View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS -> "hidden from a11y"
                    // An overlay added this frame has no position yet: a tap at its unlaid bounds
                    // lands on the backdrop and dismisses it.
                    !view.isLaidOut || view.width == 0 || view.height == 0 -> "not laid out"
                    else -> null
                }
                if (skipped != null) {
                    if (view is ViewGroup && tagged(view, com.lingxia.view.GpuView.RECOVERY_TAG).isNotEmpty()) {
                        val state = "recovery panel skipped: ${view.javaClass.simpleName} $skipped"
                        if (unread.put(view, state) != state) android.util.Log.i("LingXia.Chrome", state)
                    }
                    return
                }
                val here = when (view.javaClass.simpleName) {
                    "TabBar" -> "tabBar"
                    "NavigationBar" -> "navigationBar"
                    "CapsuleButton" -> "capsule"
                    else -> area
                }
                // The bar itself, so a spec can see how far its plate reaches.
                if (view.javaClass.simpleName == "TabBar" && (scope.isEmpty() || scope == here)) {
                    val at = IntArray(2).also { view.getLocationOnScreen(it) }
                    out.put(JSONObject()
                        .put("label", "")
                        .put("role", "bar")
                        .put("scope", here)
                        .put("selected", false)
                        .put("bounds", JSONArray()
                            .put(((at[0] - origin[0]) / density).toDouble())
                            .put(((at[1] - origin[1]) / density).toDouble())
                            .put((view.width / density).toDouble())
                            .put((view.height / density).toDouble())))
                }
                // A pressable container (a dialog, its backdrop) lists the controls inside it.
                if (view.isClickable && !hasClickableChild(view) && here != "page" && (scope.isEmpty() || scope == here)) {
                    val label = view.accessibleName() ?: texts(view)
                    if (label.isNotBlank()) {
                        val at = IntArray(2).also { view.getLocationOnScreen(it) }
                        out.put(JSONObject()
                            .put("label", label)
                            .put("role", if (here == "tabBar") "tab" else "button")
                            .put("scope", here)
                            .put("selected", view.isSelected)
                            .put("bounds", JSONArray()
                                .put(((at[0] - origin[0]) / density).toDouble())
                                .put(((at[1] - origin[1]) / density).toDouble())
                                .put((view.width / density).toDouble())
                                .put((view.height / density).toDouble())))
                        return
                    }
                }
                // Text the host draws outside pages and bars (a toast, a dialog's
                // title), listed so a spec can see what the user reads.
                if (view is android.widget.TextView && !view.isClickable && here == "window" && (scope.isEmpty() || scope == here)) {
                    val text = view.text?.toString().orEmpty()
                    if (text.isNotBlank()) {
                        val at = IntArray(2).also { view.getLocationOnScreen(it) }
                        out.put(JSONObject()
                            .put("label", text)
                            .put("role", "text")
                            .put("scope", here)
                            .put("selected", false)
                            .put("bounds", JSONArray()
                                .put(((at[0] - origin[0]) / density).toDouble())
                                .put(((at[1] - origin[1]) / density).toDouble())
                                .put((view.width / density).toDouble())
                                .put((view.height / density).toDouble())))
                    }
                }
                if (view is ViewGroup) for (i in 0 until view.childCount) visit(view.getChildAt(i), here)
            }
            visit(decor, "window")
            JSONObject().put("elements", out)
        }.toString()
    } catch (e: Throwable) {
        JSONObject().put("error", e.message ?: e.toString()).toString()
    }

    private val unread = java.util.WeakHashMap<View, String>()

    /** Every view under `root` carrying `tag`, outermost first. */
    private fun tagged(root: View, tag: Any): List<View> {
        if (root.tag == tag) return listOf(root)
        if (root !is ViewGroup) return emptyList()
        return (0 until root.childCount).flatMap { tagged(root.getChildAt(it), tag) }
    }

    private fun hasClickableChild(view: View): Boolean = view is ViewGroup &&
        (0 until view.childCount).map { view.getChildAt(it) }.any { it.isShown && (it.isClickable || hasClickableChild(it)) }

    /** The visible text of a view's subtree, in order. */
    private fun texts(view: View): String = when (view) {
        is android.widget.TextView -> view.text?.toString().orEmpty()
        is ViewGroup -> (0 until view.childCount).map { view.getChildAt(it) }
            .filter { it.isShown }.map { texts(it) }.filter { it.isNotBlank() }.joinToString(" ")
        else -> ""
    }

    /** `{phase, offset}` (offset in page CSS pixels), `{}` without an indicator, or `{error}`. */
    @JvmStatic
    fun pullRefreshState(appId: String, webtag: String): String = try {
        onMain {
            val activity = presenting(appId)
            val helper = activity.pullToRefreshHelper
            if (activity.getCurrentPageWebTag() != webtag) {
                throw IllegalStateException("page $webtag is not the presented page")
            }
            if (helper == null || !helper.isEnabled()) {
                JSONObject()
            } else {
                val density = activity.resources.displayMetrics.density
                JSONObject()
                    .put("phase", helper.indicatorPhase())
                    .put("offset", (helper.indicatorOffsetPx() / density).toDouble())
            }
        }.toString()
    } catch (e: Throwable) {
        JSONObject().put("error", e.message ?: e.toString()).toString()
    }

    private fun performChecked(appId: String, webtag: String, request: JSONObject): JSONObject {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            throw IllegalStateException("gestures cannot run on the main thread")
        }
        request.optJSONArray("paths")?.let { return pinch(appId, webtag, it, request.optString("end", "up")) }
        val points = request.getJSONArray("points")
        if (points.length() == 0) throw IllegalArgumentException("gesture has no points")
        if (request.optBoolean("middle")) {
            val origin = onMain { origin(appId, webtag) }
            return synchronized(stream) {
                check(active.isEmpty()) { "a touch stream already owns the window" }
                middleDrag(points, origin, ::send)
            }
        }
        val end = request.optString("end", "up")
        val continued = request.optLong("finger", 0L)
        val resumed = if (continued != 0L) {
            fingers.remove(continued) ?: throw IllegalStateException("finger $continued is not held")
        } else null
        if (resumed != null && synchronized(stream) { active[resumed.pointerId] !== resumed }) {
            throw IllegalStateException("finger $continued was cancelled")
        }
        var finger = resumed
        // Screen origin and scale of the coordinate space, fixed at the down
        // so a pull that moves the page does not move the finger with it.
        val origin = finger?.origin ?: onMain { origin(appId, webtag) }
        val (originX, originY, scale) = origin
        val startedAt = SystemClock.uptimeMillis()
        var events = 0
        // Each event carries its planned time, as a touchscreen stamps its samples: a busy main
        // thread delays delivery, and real-time stamps would slow the gesture velocity sees.
        var stamp = startedAt
        for (i in 0 until points.length()) {
            val point: JSONArray = points.getJSONArray(i)
            val x = originX + point.getDouble(0).toFloat() * scale
            val y = originY + point.getDouble(1).toFloat() * scale
            val due = startedAt + point.getDouble(2).toLong()
            val wait = due - SystemClock.uptimeMillis()
            if (wait > 0) SystemClock.sleep(wait)
            stamp = due
            val current = finger
            if (current == null) {
                finger = synchronized(stream) { Finger(freePointer(), origin, x, y).also { down(it, due) } }
            } else synchronized(stream) {
                current.x = x
                current.y = y
                inject(MotionEvent.ACTION_MOVE, 0, due)
            }
            events++
        }
        val held = finger!!
        val id = when (end) {
            "hold" -> nextFinger.getAndIncrement().also { fingers[it] = held }
            "cancel" -> { synchronized(stream) { cancelAll(stamp) }; events++; 0L }
            else -> { synchronized(stream) { up(held, stamp) }; events++; 0L }
        }
        val result = JSONObject()
            .put("delivered", "window")
            .put("events", events)
            .put("durationMs", (SystemClock.uptimeMillis() - startedAt).toDouble())
        if (id != 0L) result.put("finger", id)
        return result
    }

    internal fun middleDrag(points: JSONArray, origin: Triple<Float, Float, Float>, deliver: (MotionEvent) -> Unit): JSONObject {
        val (left, top, scale) = origin
        val start = SystemClock.uptimeMillis()
        val properties = arrayOf(MotionEvent.PointerProperties().apply { id = 0; toolType = MotionEvent.TOOL_TYPE_MOUSE })
        val point = MotionEvent.PointerCoords()
        var stamp = start
        fun emit(action: Int) {
            val buttons = if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) 0 else MotionEvent.BUTTON_TERTIARY
            deliver(MotionEvent.obtain(start, stamp, action, 1, properties, arrayOf(point), 0, buttons,
                1f, 1f, 0, 0, InputDevice.SOURCE_MOUSE, 0))
        }
        try {
            for (i in 0 until points.length()) {
                val sample = points.getJSONArray(i)
                stamp = start + sample.getDouble(2).toLong()
                val wait = stamp - SystemClock.uptimeMillis()
                if (wait > 0) SystemClock.sleep(wait)
                point.x = left + sample.getDouble(0).toFloat() * scale
                point.y = top + sample.getDouble(1).toFloat() * scale
                emit(if (i == 0) MotionEvent.ACTION_DOWN else MotionEvent.ACTION_MOVE)
            }
            emit(MotionEvent.ACTION_UP)
        } catch (error: Throwable) {
            runCatching { emit(MotionEvent.ACTION_CANCEL) }
            throw error
        }
        return JSONObject().put("delivered", "window").put("events", points.length() + 1)
            .put("durationMs", (SystemClock.uptimeMillis() - start).toDouble())
    }

    /** Two fingers on paths of the same timing: down together, moved together, lifted together. */
    private fun pinch(appId: String, webtag: String, paths: JSONArray, end: String): JSONObject {
        if (paths.length() != 2) throw IllegalArgumentException("a pinch has two paths")
        val a = paths.getJSONArray(0)
        val b = paths.getJSONArray(1)
        if (a.length() == 0 || a.length() != b.length()) throw IllegalArgumentException("pinch paths differ in length")
        val origin = onMain { origin(appId, webtag) }
        val (originX, originY, scale) = origin
        val startedAt = SystemClock.uptimeMillis()
        var stamp = startedAt
        var events = 0
        var pair: Pair<Finger, Finger>? = null
        for (i in 0 until a.length()) {
            val p = a.getJSONArray(i)
            val q = b.getJSONArray(i)
            val due = startedAt + p.getDouble(2).toLong()
            val wait = due - SystemClock.uptimeMillis()
            if (wait > 0) SystemClock.sleep(wait)
            stamp = due
            val (ax, ay) = (originX + p.getDouble(0).toFloat() * scale) to (originY + p.getDouble(1).toFloat() * scale)
            val (bx, by) = (originX + q.getDouble(0).toFloat() * scale) to (originY + q.getDouble(1).toFloat() * scale)
            synchronized(stream) {
                val current = pair
                if (current == null) {
                    val first = Finger(freePointer(), origin, ax, ay).also { down(it, due) }
                    val second = Finger(freePointer(), origin, bx, by).also { down(it, due) }
                    pair = first to second
                    events += 2
                } else {
                    current.first.x = ax; current.first.y = ay
                    current.second.x = bx; current.second.y = by
                    inject(MotionEvent.ACTION_MOVE, 0, due)
                    events++
                }
            }
        }
        val (first, second) = pair!!
        synchronized(stream) {
            if (end == "cancel") { cancelAll(stamp); events++ }
            else { up(second, stamp); up(first, stamp); events += 2 }
        }
        return JSONObject()
            .put("delivered", "window")
            .put("events", events)
            .put("durationMs", (SystemClock.uptimeMillis() - startedAt).toDouble())
    }

    /**
     * Mouse-wheel notches at one point, one every frame. `steps` are `[h, v]` in Android's axis
     * units (`AXIS_VSCROLL` positive scrolls up); `ctrl` holds Control with each.
     */
    @JvmStatic
    fun wheel(appId: String, webtag: String, request: String): String = try {
        if (Looper.myLooper() == Looper.getMainLooper()) throw IllegalStateException("gestures cannot run on the main thread")
        val body = JSONObject(request)
        val at = body.getJSONArray("at")
        val steps = body.getJSONArray("steps")
        val meta = if (body.optBoolean("ctrl")) android.view.KeyEvent.META_CTRL_ON or android.view.KeyEvent.META_CTRL_LEFT_ON else 0
        val (originX, originY, scale) = onMain { origin(appId, webtag) }
        val x = originX + at.getDouble(0).toFloat() * scale
        val y = originY + at.getDouble(1).toFloat() * scale
        val startedAt = SystemClock.uptimeMillis()
        for (i in 0 until steps.length()) {
            val step = steps.getJSONArray(i)
            val due = startedAt + i * 16L
            val wait = due - SystemClock.uptimeMillis()
            if (wait > 0) SystemClock.sleep(wait)
            val properties = arrayOf(MotionEvent.PointerProperties().apply { id = 0; toolType = MotionEvent.TOOL_TYPE_MOUSE })
            val coords = arrayOf(MotionEvent.PointerCoords().apply {
                this.x = x
                this.y = y
                setAxisValue(MotionEvent.AXIS_HSCROLL, step.getDouble(0).toFloat())
                setAxisValue(MotionEvent.AXIS_VSCROLL, step.getDouble(1).toFloat())
            })
            send(MotionEvent.obtain(due, due, MotionEvent.ACTION_SCROLL, 1, properties, coords, meta, 0,
                1f, 1f, 0, 0, InputDevice.SOURCE_MOUSE, 0))
        }
        JSONObject()
            .put("delivered", "window")
            .put("events", steps.length())
            .put("durationMs", (SystemClock.uptimeMillis() - startedAt).toDouble())
            .toString()
    } catch (e: Throwable) {
        JSONObject().put("error", e.message ?: e.toString()).toString()
    }

    private fun freePointer(): Int {
        var id = 0
        while (active.containsKey(id)) id++
        return id
    }

    /** Under [stream]: [finger] joins the stream, as its first pointer or a later one. */
    private fun down(finger: Finger, at: Long) {
        active[finger.pointerId] = finger
        if (active.size == 1) {
            streamDown = at
            inject(MotionEvent.ACTION_DOWN, 0, at)
        } else {
            inject(MotionEvent.ACTION_POINTER_DOWN, active.headMap(finger.pointerId).size, at)
        }
    }

    /** Under [stream]: [finger] lifts; the last one ends the stream. */
    private fun up(finger: Finger, at: Long) {
        if (active[finger.pointerId] !== finger) return
        if (active.size == 1) inject(MotionEvent.ACTION_UP, 0, at)
        else inject(MotionEvent.ACTION_POINTER_UP, active.headMap(finger.pointerId).size, at)
        active.remove(finger.pointerId)
    }

    /** Under [stream]: Android cancels a stream whole, so every held finger ends with it. */
    private fun cancelAll(at: Long) {
        if (active.isEmpty()) return
        inject(MotionEvent.ACTION_CANCEL, 0, at)
        active.clear()
        fingers.clear()
    }

    /**
     * Sends the stream's pointers, stamped with their planned uptime [at] so velocity stays exact, to the
     * topmost window of this app that takes touches (a blocking overlay, else the activity), and returns
     * once it has handled them. The system dispatcher refuses an app's own injection on some phones
     * (Android 12 on Pixel and Huawei finds "no touchable window"), so the window gets it directly.
     */
    private fun inject(action: Int, index: Int, at: Long) {
        val pointers = active.values.toList()
        val properties = Array(pointers.size) { i ->
            MotionEvent.PointerProperties().apply { id = pointers[i].pointerId; toolType = MotionEvent.TOOL_TYPE_FINGER }
        }
        val coords = Array(pointers.size) { i ->
            MotionEvent.PointerCoords().apply { x = pointers[i].x; y = pointers[i].y; pressure = 1f; size = 1f }
        }
        val masked = action or (index shl MotionEvent.ACTION_POINTER_INDEX_SHIFT)
        send(MotionEvent.obtain(streamDown, at, masked, pointers.size, properties, coords, 0, 0,
            1f, 1f, 0, 0, InputDevice.SOURCE_TOUCHSCREEN, 0))
    }

    /** Under [stream]. */
    private fun send(event: MotionEvent) {
        try {
            onMain { dispatch(event) }
        } catch (error: Throwable) {
            // The window did not take the stream whole, so it is over: a pointer left behind
            // would turn every later down into a second finger of a stream with no window.
            active.clear()
            fingers.clear()
            throw error
        } finally {
            event.recycle()
        }
    }

    // The window a touch stream went to at its down; later events of the stream follow it there.
    private var streamWindow: View? = null

    /** Main thread: [event] (screen pixels) to the window under it, in that window's coordinates. */
    private fun dispatch(event: MotionEvent) {
        val activity = LxApp.getCurrentActivity() ?: throw IllegalStateException("no activity presents an lxapp")
        val first = event.actionMasked == MotionEvent.ACTION_DOWN || event.actionMasked == MotionEvent.ACTION_SCROLL
        val window = if (first) {
            val overlay = com.lingxia.lxapp.GpuOverlays.touchTarget(activity)
            val target = overlay ?: activity.window.decorView
            val at = IntArray(2).also { target.getLocationOnScreen(it) }
            val x = event.rawX - at[0]
            val y = event.rawY - at[1]
            if (x < 0 || y < 0 || x >= target.width || y >= target.height) {
                throw IllegalStateException("the point ${event.rawX.toInt()},${event.rawY.toInt()} is outside the app's window")
            }
            target.also { if (event.actionMasked == MotionEvent.ACTION_DOWN) streamWindow = it }
        } else {
            streamWindow ?: throw IllegalStateException("the touch stream has no window")
        }
        if (!window.isAttachedToWindow) throw IllegalStateException("the window the touch went to has closed")
        // Read before dispatch: a view on the way may leave the event's action rewritten.
        val ended = event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL
        val at = IntArray(2).also { window.getLocationOnScreen(it) }
        event.offsetLocation(-at[0].toFloat(), -at[1].toFloat())
        if (window === activity.window.decorView) activity.dispatchTouchOrGeneric(event) else window.dispatchOrGeneric(event)
        if (ended) streamWindow = null
    }

    private fun android.app.Activity.dispatchTouchOrGeneric(event: MotionEvent) {
        if (event.actionMasked == MotionEvent.ACTION_SCROLL) dispatchGenericMotionEvent(event) else dispatchTouchEvent(event)
    }

    private fun View.dispatchOrGeneric(event: MotionEvent) {
        if (event.actionMasked == MotionEvent.ACTION_SCROLL) dispatchGenericMotionEvent(event) else dispatchTouchEvent(event)
    }

    private fun presenting(appId: String): LxAppActivity {
        val activity = LxApp.getCurrentActivity()
            ?: throw IllegalStateException("no activity presents an lxapp")
        if (appId.isNotEmpty() && activity.appId != appId) throw IllegalStateException("$appId is not the presented lxapp")
        return activity
    }

    private fun origin(appId: String, webtag: String): Triple<Float, Float, Float> {
        val activity = presenting(appId)
        val density = activity.resources.displayMetrics.density
        val view = if (webtag.isEmpty()) {
            activity.window.decorView
        } else {
            findPage(activity.window.decorView, webtag)
                ?: throw IllegalStateException("page $webtag is not attached")
        }
        if (!view.isShown) throw IllegalStateException("page $webtag is not shown")
        val at = IntArray(2).also { view.getLocationOnScreen(it) }
        return Triple(at[0].toFloat(), at[1].toFloat(), density)
    }

    private fun findPage(root: View, webtag: String): View? {
        if (root.getWebTag() == webtag) return root
        if (root is ViewGroup) {
            for (i in 0 until root.childCount) {
                findPage(root.getChildAt(i), webtag)?.let { return it }
            }
        }
        return null
    }

    private fun <T> onMain(block: () -> T): T {
        if (Looper.myLooper() == Looper.getMainLooper()) return block()
        val result = AtomicReference<Result<T>>()
        val latch = CountDownLatch(1)
        Handler(Looper.getMainLooper()).post {
            result.set(runCatching(block))
            latch.countDown()
        }
        if (!latch.await(2, TimeUnit.SECONDS)) throw IllegalStateException("main thread did not answer")
        return result.get().getOrThrow()
    }
}
