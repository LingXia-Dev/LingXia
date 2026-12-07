package com.lingxia.app

import android.os.Handler
import android.os.Looper
import android.util.Log
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean

/**
 * The platform side of a native extension. Register it with [NativeExtensions.register] before
 * the first lxapp opens, for example in `Application.onCreate`.
 */
interface NativeExtensionModule {
    /** The extension id from its `Cargo.toml`. */
    val id: String

    /**
     * Handles [method] with a JSON [payload], on the main thread: hand slow work to another
     * thread. Answer [reply] once, from any thread.
     */
    fun call(method: String, payload: String, reply: NativeExtensionReply)
}

/**
 * The answer to one call from an extension's Rust side; only the first answer counts. A call
 * not answered within its deadline fails `E_TIMEOUT`.
 */
class NativeExtensionReply internal constructor(private val callId: Long) {
    private val answered = AtomicBoolean(false)

    /** Answers with a JSON value. */
    fun resolve(json: String) {
        if (answered.compareAndSet(false, true)) NativeExtensions.resolveCall(callId, json)
    }

    /** Refuses with a [code] the Rust side matches on. */
    fun reject(code: String, message: String) {
        if (answered.compareAndSet(false, true)) NativeExtensions.rejectCall(callId, code, message)
    }
}

/** Routes calls from native extensions' Rust sides to their modules. */
object NativeExtensions {
    private const val TAG = "LingXia.NativeExtensions"
    private val main = Handler(Looper.getMainLooper())
    private val modules = ConcurrentHashMap<String, NativeExtensionModule>()

    // Answers reach the Rust side through JNI; unit tests receive them instead.
    internal var resolveCall: (Long, String) -> Unit = { callId, json -> nativeResolve(callId, json) }
    internal var rejectCall: (Long, String, String) -> Unit =
        { callId, code, message -> nativeReject(callId, code, message) }

    /** Registers [module] for its extension id; a second module for one id replaces the first. */
    @JvmStatic
    fun register(module: NativeExtensionModule) {
        if (modules.put(module.id, module) != null) {
            Log.w(TAG, "native extension ${module.id} registered twice; the last module answers")
        }
    }

    @JvmStatic
    fun call(extension: String, method: String, payload: String, callId: Long) {
        val posted = main.post {
            val reply = NativeExtensionReply(callId)
            try {
                val module = modules[extension]
                if (module == null) {
                    reply.reject("E_NOT_SUPPORTED", "no platform module for native extension $extension")
                } else {
                    module.call(method, payload, reply)
                }
            } catch (error: Throwable) {
                reply.reject("E_INTERNAL", "$extension.$method threw: $error")
            }
        }
        if (!posted) rejectCall(callId, "E_INTERNAL", "$extension.$method could not reach the main thread")
    }

    @JvmStatic
    external fun nativeResolve(callId: Long, json: String): Boolean

    @JvmStatic
    external fun nativeReject(callId: Long, code: String, message: String): Boolean
}
