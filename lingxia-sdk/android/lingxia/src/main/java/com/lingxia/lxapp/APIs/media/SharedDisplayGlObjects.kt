package com.lingxia.lxapp.APIs.media

import android.opengl.EGL14
import android.opengl.EGLContext
import android.opengl.EGLDisplay
import android.opengl.EGLSurface
import androidx.media3.common.GlObjectsProvider
import androidx.media3.common.GlTextureInfo
import androidx.media3.common.util.UnstableApi
import androidx.media3.effect.DefaultGlObjectsProvider

/**
 * media3's default provider terminates the EGL display on release. The display is the process's
 * one, which the UI renderer also draws with: on Android 9 TVs the next UI frame then aborts.
 * This one destroys only the contexts it made.
 */
@UnstableApi
internal class SharedDisplayGlObjects : GlObjectsProvider {
    private val inner = DefaultGlObjectsProvider()
    private val contexts = mutableListOf<EGLContext>()

    override fun createEglContext(display: EGLDisplay, version: Int, attributes: IntArray): EGLContext =
        inner.createEglContext(display, version, attributes).also { synchronized(contexts) { contexts += it } }

    override fun createEglSurface(display: EGLDisplay, surface: Any, colorTransfer: Int, isEncoderInputSurface: Boolean): EGLSurface =
        inner.createEglSurface(display, surface, colorTransfer, isEncoderInputSurface)

    override fun createFocusedPlaceholderEglSurface(context: EGLContext, display: EGLDisplay): EGLSurface =
        inner.createFocusedPlaceholderEglSurface(context, display)

    override fun createBuffersForTexture(texId: Int, width: Int, height: Int): GlTextureInfo =
        inner.createBuffersForTexture(texId, width, height)

    override fun release(display: EGLDisplay) {
        val made = synchronized(contexts) { contexts.toList().also { contexts.clear() } }
        EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT)
        for (context in made) EGL14.eglDestroyContext(display, context)
        EGL14.eglReleaseThread()
    }
}
