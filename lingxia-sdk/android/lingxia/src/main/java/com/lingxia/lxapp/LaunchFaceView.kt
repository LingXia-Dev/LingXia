package com.lingxia.lxapp

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.Resources
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.Drawable
import android.widget.ImageView
import androidx.core.content.ContextCompat
import java.lang.ref.WeakReference

/** The launch art the CLI put into the app's resources, by the names it generates. */
internal class LaunchArt(
    private val context: Context,
    private val image: Int,
    private val landscape: Int,
    private val mark: Int,
) {
    private val imageSize = BitmapFactory.Options().apply {
        inJustDecodeBounds = true
        inScaled = false
        if (image != 0) BitmapFactory.decodeResource(context.resources, image, this)
    }

    // One at a time: each is a full-screen bitmap.
    private var loaded: Pair<LaunchFace, Drawable?>? = null
    private val views = mutableListOf<WeakReference<LaunchFaceView>>()
    private var released = false

    /** The face of a window this large, in px. */
    fun faceFor(width: Int, height: Int): LaunchFace = LaunchFace.choose(
        width, height, context.resources.displayMetrics.density,
        imageSize.outWidth, imageSize.outHeight, landscape != 0
    )

    fun drawable(face: LaunchFace): Drawable? {
        if (released) return null
        loaded?.let { (kept, drawable) -> if (kept == face) return drawable }
        val drawable = when (face) {
            LaunchFace.IMAGE -> ContextCompat.getDrawable(context, image)
            LaunchFace.LANDSCAPE -> ContextCompat.getDrawable(context, landscape)
            LaunchFace.ICON ->
                if (mark != 0) ContextCompat.getDrawable(context, mark) else appIcon()
        }
        loaded = face to drawable
        return drawable
    }

    fun watch(view: LaunchFaceView) {
        views += WeakReference(view)
    }

    /** The launch is over: the bootstrap activity stays under the app and would keep its bitmap. */
    fun release() {
        released = true
        loaded = null
        views.forEach { it.get()?.setImageDrawable(null) }
        views.clear()
    }

    /** Drawn into a bitmap, for the launcher's own size is not ours. */
    private fun appIcon(): Drawable? = runCatching {
        val icon = context.packageManager.getApplicationIcon(context.packageName)
        val resources: Resources = context.resources
        val side = Math.round(APP_ICON_DP * resources.displayMetrics.density)
        val bitmap = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
        icon.setBounds(0, 0, side, side)
        icon.draw(Canvas(bitmap))
        BitmapDrawable(resources, bitmap)
    }.getOrNull()

    companion object {
        /** As on iOS and HarmonyOS. */
        private const val APP_ICON_DP = 96

        /** Null for a host without launch art. */
        fun find(context: Context): LaunchArt? {
            fun id(name: String) =
                context.resources.getIdentifier(name, "drawable", context.packageName)
            val image = id("lingxia_splash_image")
            val landscape = id("lingxia_splash_landscape")
            if (image == 0 && landscape == 0) return null
            return LaunchArt(
                context.applicationContext, image, landscape, id("lingxia_splash_mark")
            )
        }
    }
}

/** Shows the face that suits its size, and chooses again when the window turns. */
@SuppressLint("ViewConstructor", "AppCompatCustomView")
internal class LaunchFaceView(context: Context, private val art: LaunchArt) : ImageView(context) {
    private var face: LaunchFace? = null

    init {
        art.watch(this)
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val width = MeasureSpec.getSize(widthMeasureSpec)
        val height = MeasureSpec.getSize(heightMeasureSpec)
        if (width > 0 && height > 0) show(art.faceFor(width, height))
        super.onMeasure(widthMeasureSpec, heightMeasureSpec)
    }

    private fun show(next: LaunchFace) {
        if (face == next) return
        face = next
        scaleType = if (next == LaunchFace.ICON) ScaleType.CENTER else ScaleType.CENTER_CROP
        setImageDrawable(art.drawable(next))
    }
}
