package com.lingxia.lxapp

import android.app.Activity
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.util.Log
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.TextView
import com.lingxia.app.LxLog
import com.lingxia.app.NativeApi
import java.util.WeakHashMap

/**
 * Touch-through dev mark. Auth sheets and guest lxapps are views in the
 * current activity, so a chip inside the page paints underneath the next one
 * added. This is its own sub-window, above those, and it does not take
 * touches. A new activity gets its own; the previous one hides with its parent.
 */
internal object DevServiceMark {
    private const val TAG = "LingXia.DevMark"
    private val shown = WeakHashMap<Activity, View>()
    private val shownStatus = WeakHashMap<Activity, Int>()
    private val mainHandler = android.os.Handler(android.os.Looper.getMainLooper())
    private val watchers = WeakHashMap<Activity, Runnable>()

    fun attach(activity: Activity) {
        if (activity.isFinishing || activity.isDestroyed) return
        if (!NativeApi.ensureLoaded()) return
        val pairingStatus = runCatching { NativeApi.devPairingStatus() }.getOrDefault(0)
        val label = NativeApi.devMark(true)
        if (label.isEmpty() && pairingStatus == 0) return
        shown[activity]?.let { existing ->
            if (existing.isAttachedToWindow) return
            shown.remove(activity)
        }
        val decor = activity.window?.decorView ?: return
        if (!decor.isAttachedToWindow) {
            decor.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
                override fun onViewAttachedToWindow(v: View) {
                    v.removeOnAttachStateChangeListener(this)
                    attach(activity)
                }

                override fun onViewDetachedFromWindow(v: View) = Unit
            })
            return
        }
        val interactive = pairingStatus > 0 && DevPairingManager.isAvailable()
        val mark = chip(activity, label, pairingStatus, interactive)
        var flags = WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
            WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN
        if (!interactive) {
            flags = flags or WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE
        }
        val params = WindowManager.LayoutParams(
            dp(activity, 24),
            dp(activity, mark.heightDp),
            WindowManager.LayoutParams.TYPE_APPLICATION_SUB_PANEL,
            flags,
            PixelFormat.TRANSLUCENT,
        ).apply {
            token = decor.windowToken
            gravity = Gravity.LEFT or Gravity.CENTER_VERTICAL
            x = 0
            y = 0
        }
        val wm = activity.getSystemService(Activity.WINDOW_SERVICE) as WindowManager
        try {
            wm.addView(mark.view, params)
        } catch (error: RuntimeException) {
            LxLog.e(TAG, "open failed: $error")
            return
        }
        shown[activity] = mark.view
        shownStatus[activity] = pairingStatus
        if (interactive) {
            scheduleStatusWatch(activity)
        }
        Log.i(TAG, "dev service mark shown")
    }

    private fun scheduleStatusWatch(activity: Activity) {
        watchers.remove(activity)?.let { mainHandler.removeCallbacks(it) }
        val tick = object : Runnable {
            override fun run() {
                if (activity.isFinishing || activity.isDestroyed || shown[activity] == null) {
                    watchers.remove(activity)
                    return
                }
                val current = runCatching { NativeApi.devPairingStatus() }.getOrDefault(0)
                if (shownStatus[activity] != current) {
                    refresh(activity)
                    return
                }
                mainHandler.postDelayed(this, 500L)
            }
        }
        watchers[activity] = tick
        mainHandler.postDelayed(tick, 500L)
    }

    fun refresh(activity: Activity) {
        detach(activity)
        attach(activity)
    }

    /** Re-stack the chip above a surface webview added since it was attached. */
    fun bringToFront(activity: Activity) {
        val chip = shown[activity] ?: return
        val params = chip.layoutParams as? WindowManager.LayoutParams ?: return
        if (!chip.isAttachedToWindow || activity.isFinishing || activity.isDestroyed) return
        val wm = activity.getSystemService(Activity.WINDOW_SERVICE) as? WindowManager ?: return
        try {
            // removeView is posted. addView then throws because the view is still
            // attached, and the pending removal leaves the chip gone.
            wm.removeViewImmediate(chip)
            wm.addView(chip, params)
        } catch (error: RuntimeException) {
            LxLog.e(TAG, "raise failed: $error")
            if (!chip.isAttachedToWindow) {
                shown.remove(activity)
                attach(activity)
            }
        }
    }

    fun detach(activity: Activity) {
        watchers.remove(activity)?.let { mainHandler.removeCallbacks(it) }
        shownStatus.remove(activity)
        val chip = shown.remove(activity) ?: return
        val wm = activity.getSystemService(Activity.WINDOW_SERVICE) as? WindowManager ?: return
        try {
            wm.removeView(chip)
        } catch (_: RuntimeException) {
        }
    }

    private class MarkChip(val view: View, val heightDp: Int)

    private fun chip(
        activity: Activity,
        label: String,
        pairingStatus: Int,
        interactive: Boolean,
    ): MarkChip {
        val bgColor = when (pairingStatus) {
            1 -> Color.parseColor("#D97706") // Unpaired: PAIR
            2, 3 -> Color.parseColor("#D91F1F1F") // Connected/Disconnected: dark dot pill
            else -> Color.parseColor("#C62828") // DEV / port
        }
        val displayLabel = when (pairingStatus) {
            1 -> "PAIR"
            2, 3 -> ""
            else -> label
        }
        val dotOnly = pairingStatus == 2 || pairingStatus == 3
        val word = displayLabel.length <= 3
        val textWidthDp = if (word) 36 else displayLabel.length * 8 + 4
        val tabHeightDp = if (dotOnly) 24 else if (word) 60 else textWidthDp + 28
        val tab = FrameLayout(activity).apply {
            background = GradientDrawable().apply {
                setColor(bgColor)
                val radius = dp(activity, 12).toFloat()
                cornerRadii = floatArrayOf(0f, 0f, radius, radius, radius, radius, 0f, 0f)
            }
            isClickable = interactive
            isFocusable = false
            importantForAccessibility = if (interactive) {
                View.IMPORTANT_FOR_ACCESSIBILITY_YES
            } else {
                View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }
            if (interactive) {
                setOnClickListener { DevPairingManager.showPairingPanel(activity) }
            }
        }
        val dotColor = when (pairingStatus) {
            2 -> Color.parseColor("#EF4444") // Disconnected: red dot
            3 -> Color.parseColor("#22C55E") // Connected: green dot
            else -> Color.WHITE
        }
        val dotGravity = if (dotOnly) Gravity.CENTER else Gravity.TOP or Gravity.CENTER_HORIZONTAL
        tab.addView(View(activity).apply {
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(dotColor)
            }
            isClickable = false
        }, FrameLayout.LayoutParams(dp(activity, 7), dp(activity, 7), dotGravity).apply {
            if (!dotOnly) topMargin = dp(activity, 8)
        })
        if (!dotOnly) {
            tab.addView(TextView(activity).apply {
                text = displayLabel
                gravity = Gravity.CENTER
                rotation = -90f
                translationY = dp(activity, if (word) 7 else 8).toFloat()
                setTextColor(Color.WHITE)
                setTextSize(TypedValue.COMPLEX_UNIT_DIP, 11f)
                typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
                includeFontPadding = false
                isClickable = false
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }, FrameLayout.LayoutParams(dp(activity, textWidthDp), dp(activity, 16), Gravity.CENTER))
        }
        return MarkChip(tab, tabHeightDp)
    }

    private fun dp(activity: Activity, value: Int): Int {
        val density = activity.resources.displayMetrics.density
        return (value * density).toInt()
    }
}
