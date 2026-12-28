package com.lingxia.lxapp

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.view.View
import android.widget.FrameLayout
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(manifest = Config.NONE, sdk = [31])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SurfaceLineTest {
    @Test fun anOpaquePageKeepsTheExposedEdgesAsTheCardMovesAndChangesColor() {
        val context = RuntimeEnvironment.getApplication()
        val host = FrameLayout(context)
        val card = FrameLayout(context)
        val line = SurfaceLine(card, 8f, seated = true)
        card.foreground = line
        card.addView(View(context).apply { setBackgroundColor(Color.BLACK) })
        host.addView(card, FrameLayout.LayoutParams(80, 80))
        val size = View.MeasureSpec.makeMeasureSpec(100, View.MeasureSpec.EXACTLY)
        host.measure(size, size)
        host.layout(0, 0, 100, 100)
        val bitmap = Bitmap.createBitmap(80, 80, Bitmap.Config.ARGB_8888)
        fun edges(): List<Int> {
            card.draw(Canvas(bitmap))
            return listOf(bitmap.getPixel(40, 0), bitmap.getPixel(79, 40),
                bitmap.getPixel(40, 79), bitmap.getPixel(0, 40))
        }
        line.setStroke(1, Color.WHITE)
        card.layout(10, 10, 90, 90)
        assertEquals(List(4) { Color.WHITE }, edges())
        assertEquals(Color.BLACK, bitmap.getPixel(40, 1))
        line.setStroke(1, Color.RED)
        card.layout(0, 20, 80, 100)
        assertEquals(listOf(Color.RED, Color.RED, Color.BLACK, Color.BLACK), edges())
    }
}
