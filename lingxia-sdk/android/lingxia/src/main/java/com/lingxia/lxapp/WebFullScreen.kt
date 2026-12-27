package com.lingxia.lxapp

import android.app.Activity
import android.content.pm.ActivityInfo
import android.graphics.Color
import android.os.Handler
import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import com.lingxia.lxapp.APIs.media.ImmersiveWindowUi

/** A page's element or video over the whole window. There is one at most. Main thread only. */
internal object WebFullScreen {
    private const val COVER_ELEVATION = 2000f

    private class Shown(
        val activity: Activity,
        val page: View,
        val cover: FrameLayout,
        val bars: ImmersiveWindowUi.Snapshot,
        val orientation: Int,
        val ended: Runnable,
    )

    private val handler = Handler(Looper.getMainLooper())
    private var shown: Shown? = null

    private val pageGone = object : View.OnAttachStateChangeListener {
        override fun onViewAttachedToWindow(view: View) = Unit

        // Posted: the window's children cannot change while it takes them down.
        override fun onViewDetachedFromWindow(view: View) {
            handler.post { end(view) }
        }
    }

    fun isShown(): Boolean = shown != null

    /** [ended] runs once, however it ends; false, and it never runs, for a page not on the screen. */
    fun show(page: View, content: View, ended: Runnable): Boolean {
        val decor = page.rootView as? ViewGroup ?: return false
        val activity = WebViews.activityOf(page) ?: return false
        if (!page.isAttachedToWindow || activity.isFinishing || activity.isDestroyed ||
            activity.window.decorView !== decor
        ) return false
        end()
        (content.parent as? ViewGroup)?.removeView(content)
        val whole = { FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT) }
        val cover = FrameLayout(activity).apply {
            setBackgroundColor(Color.BLACK)
            isClickable = true
            // Over what the window raises; without the shadow of it.
            elevation = COVER_ELEVATION
            outlineProvider = null
            addView(content, whole())
        }
        shown = Shown(
            activity, page, cover, ImmersiveWindowUi.capture(activity.window), activity.requestedOrientation, ended
        )
        page.addOnAttachStateChangeListener(pageGone)
        decor.addView(cover, whole())
        content.requestFocus()
        ImmersiveWindowUi.apply(activity.window, keepScreenOn = false)
        if (activity is LxAppActivity) activity.turnFreely(true)
        else activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_FULL_USER
        LxAppBrowser.coverNotices()
        return true
    }

    /** Ends what [page] shows, or what any page shows; false when there was nothing. */
    fun end(page: View? = null): Boolean {
        val was = shown?.takeIf { page == null || it.page === page } ?: return false
        shown = null
        was.page.removeOnAttachStateChangeListener(pageGone)
        was.cover.removeAllViews()
        (was.cover.parent as? ViewGroup)?.removeView(was.cover)
        ImmersiveWindowUi.restore(was.activity.window, was.bars)
        if (was.activity is LxAppActivity) was.activity.turnFreely(false)
        else was.activity.requestedOrientation = was.orientation
        // The scheme may have changed meanwhile.
        LxAppBrowser.onAppearanceChanged()
        LxAppBrowser.coverNotices()
        was.ended.run()
        return true
    }
}
