package com.lingxia.lxapp.APIs

import android.view.Gravity
import android.widget.FrameLayout

/** The height of a float and where it lies between the top and the bottom of its window, in pixels. */
internal data class FloatVertical(val gravity: Int, val height: Int, val topMargin: Int, val bottomMargin: Int) {
    /** Where the float starts in a window [windowHeight] high. */
    fun top(windowHeight: Int): Int =
        if (gravity == Gravity.BOTTOM && height != FrameLayout.LayoutParams.MATCH_PARENT) {
            windowHeight - bottomMargin - height
        } else {
            topMargin
        }

    companion object {
        /**
         * A float [height] high in [room], which is the window without what covers its lower edge;
         * null fills the window down to the keyboard. The activity does not resize for the keyboard,
         * so a document left under it never relayouts into sight.
         */
        fun of(position: SurfacePosition, height: Int?, room: Int, keyboard: Int, margin: Int): FloatVertical {
            val bottom = position == SurfacePosition.BOTTOM
            return FloatVertical(
                gravity = if (bottom) Gravity.BOTTOM else Gravity.TOP,
                height = height ?: FrameLayout.LayoutParams.MATCH_PARENT,
                topMargin = when {
                    bottom || height == null -> 0
                    position == SurfacePosition.TOP -> margin
                    // `Gravity.CENTER` would count unequal margins twice.
                    else -> ((room - height) / 2).coerceAtLeast(0)
                },
                bottomMargin = if (bottom || height == null) keyboard else 0,
            )
        }
    }
}
