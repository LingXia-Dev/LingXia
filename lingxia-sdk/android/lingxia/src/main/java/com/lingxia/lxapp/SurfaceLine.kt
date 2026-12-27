package com.lingxia.lxapp

import android.graphics.Canvas
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.view.View

/** A foreground so even a page painted up to the clip cannot hide the line. */
internal class SurfaceLine(private val card: View, radius: Float, seated: Boolean) : GradientDrawable() {
    init {
        setColor(Color.TRANSPARENT)
        if (seated) {
            cornerRadii = floatArrayOf(radius, radius, radius, radius, 0f, 0f, 0f, 0f)
        } else {
            cornerRadius = radius
        }
    }

    override fun draw(canvas: Canvas) {
        val host = card.parent as? View ?: return
        val saved = canvas.save()
        canvas.clipRect(
            if (card.left <= 0) 1 else 0,
            if (card.top <= 0) 1 else 0,
            if (card.right >= host.width) card.width - 1 else card.width,
            if (card.bottom >= host.height) card.height - 1 else card.height,
        )
        super.draw(canvas)
        canvas.restoreToCount(saved)
    }
}
