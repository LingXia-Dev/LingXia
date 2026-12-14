package com.lingxia.app

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Rect
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.view.PixelCopy
import com.lingxia.app.Lingxia
import com.lingxia.app.NativeApi
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import android.view.View
import android.view.ViewGroup
import com.lingxia.view.GpuView
import org.json.JSONArray
import org.json.JSONObject

/**
 * Window-level screenshot for the host app.
 *
 * Captures the current foreground Activity's decor view, including any
 * host-drawn navigation bars, native overlays, and the contents of any
 * WebViews composited inside the window. This is the complement of the
 * per-WebView screenshot exposed by `WebViewController.take_screenshot`.
 *
 * Lives in `com.lingxia.app` (not `com.lingxia.lxapp.APIs`) because the
 * capture is at the host-app scope: an lxapp is one tenant inside the
 * window we're snapshotting, not the unit of capture itself.
 *
 * On API 26+ uses `PixelCopy.request(Window, Rect, Bitmap, Listener, Handler)`
 * with a dedicated background HandlerThread so pixel copy delivery, PNG encoding,
 * and JNI transfer never block the UI thread.
 * When GPU/CPU `GpuView` surfaces are present, raw premultiplied RGBA pixels are
 * sent directly over JNI so native compositing avoids a redundant PNG encode+decode.
 */
object AppScreenshot {
    private const val TAG = "LingXia.AppScreenshot"
    private const val FORMAT_PNG = 0
    private const val FORMAT_RGBA_PREMUL = 1
    private const val FORMAT_JPEG = 2
    private const val QUALITY_LOW = 0
    private const val QUALITY_MEDIUM = 1
    private const val QUALITY_HIGH = 2
    private const val LOW_MAX_EDGE = 1280

    private val mainHandler = Handler(Looper.getMainLooper())
    private val bgHandler: Handler by lazy {
        val thread = HandlerThread("LingXia.Screenshot").apply {
            isDaemon = true
            start()
        }
        Handler(thread.looper)
    }

    @JvmStatic
    fun captureWindow(callbackId: Long) {
        captureWindow(callbackId, QUALITY_HIGH)
    }

    @JvmStatic
    fun captureWindow(callbackId: Long, quality: Int) {
        mainHandler.post {
            var bitmap: Bitmap? = null
            try {
                val activity = Lingxia.getLastResumedActivity()
                if (activity == null) {
                    deliverError(callbackId, "no foreground activity")
                    return@post
                }
                val window = activity.window
                val decorView = window?.decorView
                if (decorView == null) {
                    deliverError(callbackId, "activity has no decor view")
                    return@post
                }
                val width = decorView.width
                val height = decorView.height
                if (width <= 0 || height <= 0) {
                    deliverError(callbackId, "decor view has zero size (${width}x${height})")
                    return@post
                }
                val created = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
                bitmap = created
                val surfaces = gpuSurfaces(decorView)

                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    val location = IntArray(2)
                    decorView.getLocationInWindow(location)
                    val srcRect = Rect(
                        location[0],
                        location[1],
                        location[0] + width,
                        location[1] + height,
                    )
                    // Ownership transfers to the PixelCopy listener on bgHandler.
                    bitmap = null
                    try {
                        PixelCopy.request(
                            window,
                            srcRect,
                            created,
                            { result ->
                                try {
                                    if (result == PixelCopy.SUCCESS) {
                                        deliverBitmap(callbackId, created, surfaces, quality)
                                    } else {
                                        if (!created.isRecycled) created.recycle()
                                        deliverError(callbackId, "PixelCopy failed: result=$result")
                                    }
                                } catch (e: Throwable) {
                                    if (!created.isRecycled) created.recycle()
                                    LxLog.e(TAG, "Failed to forward PixelCopy result", e)
                                    deliverError(
                                        callbackId,
                                        "PixelCopy delivery failed: ${e.message ?: e.toString()}",
                                    )
                                }
                            },
                            bgHandler,
                        )
                    } catch (e: Throwable) {
                        if (!created.isRecycled) created.recycle()
                        deliverError(callbackId, "PixelCopy.request threw: ${e.message ?: e.toString()}")
                    }
                } else {
                    val canvas = Canvas(created)
                    decorView.draw(canvas)
                    bitmap = null
                    bgHandler.post { deliverBitmap(callbackId, created, surfaces, quality) }
                }
            } catch (e: Throwable) {
                bitmap?.let { if (!it.isRecycled) it.recycle() }
                deliverError(callbackId, "captureWindow threw: ${e.message ?: e.toString()}")
            }
        }
    }

    /**
     * GPU pages on screen, in the capture's pixels: PixelCopy of a window leaves their
     * SurfaceViews out, so native draws each page's newest frame in beneath the capture.
     * A page kept but hidden (an app behind the one on screen) is not on screen, and its
     * stopped surface is not read.
     */
    private fun gpuSurfaces(decorView: View): JSONArray {
        val surfaces = JSONArray()
        val origin = IntArray(2).also { decorView.getLocationInWindow(it) }
        fun visit(view: View) {
            if (view.visibility != View.VISIBLE || view.alpha <= 0f) return
            if (view is GpuView) {
                val presenter = view.screenshotPresenter()
                if (presenter != 0L && view.width > 0 && view.height > 0) {
                    val at = IntArray(2).also { view.getLocationInWindow(it) }
                    surfaces.put(JSONObject()
                        .put("handle", presenter)
                        .put("x", at[0] - origin[0]).put("y", at[1] - origin[1])
                        .put("width", view.width).put("height", view.height))
                }
                return
            }
            if (view is ViewGroup) for (i in 0 until view.childCount) visit(view.getChildAt(i))
        }
        visit(decorView)
        return surfaces
    }

    private fun deliverBitmap(callbackId: Long, bitmap: Bitmap, surfaces: JSONArray, quality: Int) {
        var scaled: Bitmap? = null
        try {
            val width = bitmap.width
            val height = bitmap.height
            if (surfaces.length() > 0) {
                // Native will composite SurfaceView frames beneath this window; pass raw
                // premultiplied RGBA_8888 pixels to skip a redundant PNG encode + decode.
                val rawBytes = ByteArray(bitmap.byteCount)
                bitmap.copyPixelsToBuffer(ByteBuffer.wrap(rawBytes))
                NativeApi.onAppScreenshotResult(
                    callbackId,
                    true,
                    FORMAT_RGBA_PREMUL,
                    width,
                    height,
                    rawBytes,
                    surfaces.toString(),
                    "",
                )
            } else if (quality == QUALITY_LOW || quality == QUALITY_MEDIUM) {
                // No SurfaceView to composite: encode JPEG directly with Android's libjpeg-turbo.
                val target = if (quality == QUALITY_LOW) {
                    val maxEdge = Math.max(width, height)
                    if (maxEdge > LOW_MAX_EDGE) {
                        val scale = LOW_MAX_EDGE.toFloat() / maxEdge.toFloat()
                        val targetW = Math.max(1, Math.round(width * scale))
                        val targetH = Math.max(1, Math.round(height * scale))
                        Bitmap.createScaledBitmap(bitmap, targetW, targetH, true).also { scaled = it }
                    } else {
                        bitmap
                    }
                } else {
                    bitmap
                }
                val jpegQ = if (quality == QUALITY_LOW) 60 else 82
                val stream = ByteArrayOutputStream(
                    Math.max(32 * 1024, target.width * target.height / 16),
                )
                val ok = target.compress(Bitmap.CompressFormat.JPEG, jpegQ, stream)
                if (!ok) {
                    deliverError(callbackId, "Bitmap.compress(JPEG) returned false")
                    return
                }
                NativeApi.onAppScreenshotResult(
                    callbackId,
                    true,
                    FORMAT_JPEG,
                    target.width,
                    target.height,
                    stream.toByteArray(),
                    "",
                    "",
                )
            } else {
                val stream = ByteArrayOutputStream(
                    Math.max(64 * 1024, width * height / 4),
                )
                val ok = bitmap.compress(Bitmap.CompressFormat.PNG, 100, stream)
                if (!ok) {
                    deliverError(callbackId, "Bitmap.compress(PNG) returned false")
                    return
                }
                NativeApi.onAppScreenshotResult(
                    callbackId,
                    true,
                    FORMAT_PNG,
                    width,
                    height,
                    stream.toByteArray(),
                    "",
                    "",
                )
            }
        } catch (e: Throwable) {
            deliverError(callbackId, "Screenshot encode failed: ${e.message ?: e.toString()}")
        } finally {
            scaled?.let { if (it !== bitmap && !it.isRecycled) it.recycle() }
            if (!bitmap.isRecycled) bitmap.recycle()
        }
    }

    private fun deliverError(callbackId: Long, reason: String) {
        try {
            NativeApi.onAppScreenshotResult(
                callbackId,
                false,
                FORMAT_PNG,
                0,
                0,
                ByteArray(0),
                "",
                reason,
            )
        } catch (callbackError: Throwable) {
            LxLog.e(TAG, "Failed to deliver screenshot error", callbackError)
        }
    }
}
