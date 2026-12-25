package com.lingxia.lxapp

import android.annotation.SuppressLint
import android.content.Context
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.InputMethodManager
import android.widget.FrameLayout
import java.lang.ref.WeakReference
import java.util.WeakHashMap

/** A view with fields of its own drawing: it closed the one in use when a cover took its focus. */
internal interface FocusReturn {
    fun returnFocus()
}

/**
 * A layer over the page. While it shows, what lies under it in the same parent is out of reach:
 * presses and scrolls stop here, and TalkBack, the keyboard and focus find nothing there.
 *
 * Not `clickable`: TalkBack would then read the whole layer as one button.
 *
 * @param takesFocus false for a cover a page loads under, which may focus its field meanwhile.
 */
@SuppressLint("ViewConstructor")
internal open class CoverLayout(
    context: Context,
    private val takesFocus: Boolean = true,
) : FrameLayout(context) {
    /** Off, the layer lets everything through, as a layer that is leaving does. */
    var covers = true
        set(value) {
            if (field == value) return
            field = value
            holdSiblings()
        }

    private var attached = false

    private val active get() = attached && covers && visibility == View.VISIBLE

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        attached = true
        holdSiblings()
    }

    override fun onDetachedFromWindow() {
        attached = false
        holdSiblings()
        super.onDetachedFromWindow()
    }

    override fun setVisibility(visibility: Int) {
        super.setVisibility(visibility)
        holdSiblings()
    }

    override fun bringToFront() {
        super.bringToFront()
        holdSiblings()
    }

    override fun setElevation(elevation: Float) {
        super.setElevation(elevation)
        holdSiblings()
    }

    override fun setTranslationZ(translationZ: Float) {
        super.setTranslationZ(translationZ)
        holdSiblings()
    }

    // Children had their turn: what is left would fall through to the page.
    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean = super.onTouchEvent(event) || covers

    override fun onGenericMotionEvent(event: MotionEvent): Boolean =
        super.onGenericMotionEvent(event) || covers

    private fun holdSiblings() {
        val parent = parent as? ViewGroup ?: return
        // As Android draws them and gives them presses: by height, then by order.
        val layers = (0 until parent.childCount).map(parent::getChildAt).sortedBy(View::getZ)
        val top = layers.indexOfLast { it is CoverLayout && it.active }
        val focusTop = layers.indexOfLast { it is CoverLayout && it.active && it.takesFocus }
        val closed = layers.filterIndexed { index, layer ->
            val hold = held.getOrPut(layer) { Held() }
            hold.hideFromAccessibility(layer, index < top)
            hold.keepFocusOut(layer, index < focusTop)
        }
        // Once all are closed: focus taken from one layer goes to the next open one.
        closed.filter(View::hasFocus).forEach { layer ->
            (layer.context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager)
                ?.hideSoftInputFromWindow(layer.windowToken, 0)
            layer.clearFocus()
        }
    }

    /** The values a layer had before a cover came over it; null while none is. */
    private class Held {
        private var accessibility: Int? = null
        private var focusability: Int? = null
        private var focused: WeakReference<View>? = null

        fun hideFromAccessibility(layer: View, hide: Boolean) {
            val before = accessibility
            if (hide && before == null) {
                accessibility = layer.importantForAccessibility
                layer.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
            } else if (!hide && before != null) {
                layer.importantForAccessibility = before
                accessibility = null
            }
        }

        /** True when this closed the layer; its focus is then still to be cleared. */
        fun keepFocusOut(layer: View, keepOut: Boolean): Boolean {
            if (layer !is ViewGroup) return false
            val before = focusability
            if (keepOut && before == null) {
                focusability = layer.descendantFocusability
                focused = layer.findFocus()?.let(::WeakReference)
                layer.descendantFocusability = ViewGroup.FOCUS_BLOCK_DESCENDANTS
                return true
            } else if (!keepOut && before != null) {
                layer.descendantFocusability = before
                focusability = null
                val view = focused?.get()
                focused = null
                // Posted: a cover being removed clears the window's focus after this. By then
                // another cover may be over the view, or the view gone.
                view?.post {
                    if (focusability == null && view.isAttachedToWindow) {
                        if (view is FocusReturn) view.returnFocus() else view.requestFocus()
                    } else if (focusability != null) focused = WeakReference(view)
                }
            }
            return false
        }
    }

    private companion object {
        // Main thread only.
        val held = WeakHashMap<View, Held>()
    }
}
