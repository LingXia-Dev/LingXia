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
 * not answered within its deadline fails `E_TIMEOUT`. Once the Rust side abandons the call,
 * answering is a no-op.
 */
class NativeExtensionReply internal constructor(private val callId: Long) {
    private val answered = AtomicBoolean(false)
    private var cancelled = false
    private var cancelHandler: (() -> Unit)? = null

    /** Answers with a JSON value. */
    fun resolve(json: String) {
        if (claim()) NativeExtensions.resolveCall(callId, json)
    }

    /** Refuses with a [code] the Rust side matches on. */
    fun reject(code: String, message: String) {
        if (claim()) NativeExtensions.rejectCall(callId, code, message)
    }

    /**
     * Runs [handler] on the main thread, at most once, if the Rust side abandons this call
     * unanswered (its caller gone or past its deadline): dismiss what the call put up. A later
     * handler replaces an earlier one.
     */
    fun onCancel(handler: () -> Unit) {
        val late = synchronized(this) {
            if (!cancelled && !answered.get()) cancelHandler = handler
            cancelled
        }
        if (late) NativeExtensions.onMain { runHandler(handler) }
    }

    private fun claim(): Boolean {
        val first = answered.compareAndSet(false, true)
        if (first) NativeExtensions.forget(callId)
        return first
    }

    /** On the main thread. */
    internal fun cancel() {
        // Under the lock onCancel takes, so a handler registered meanwhile is either run here
        // or sees the cancel.
        val handler = synchronized(this) {
            if (!answered.compareAndSet(false, true)) return
            cancelled = true
            cancelHandler.also { cancelHandler = null }
        }
        handler?.let { runHandler(it) }
    }

    private fun runHandler(handler: () -> Unit) {
        try {
            handler()
        } catch (error: Throwable) {
            Log.e("LingXia.NativeExtensions", "cancel handler of call $callId threw", error)
        }
    }
}

/** Routes calls from native extensions' Rust sides to their modules. */
object NativeExtensions {
    private const val TAG = "LingXia.NativeExtensions"
    private val main = Handler(Looper.getMainLooper())
    private val modules = ConcurrentHashMap<String, NativeExtensionModule>()
    /** The reply of every delivered call neither answered nor cancelled. */
    private val open = ConcurrentHashMap<Long, NativeExtensionReply>()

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
            open[callId] = reply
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

    /** The call's Rust side is gone. Posted, so it runs after the call it cancels. */
    @JvmStatic
    fun cancel(callId: Long) {
        main.post { open.remove(callId)?.cancel() }
    }

    internal fun forget(callId: Long) {
        open.remove(callId)
    }

    internal fun onMain(task: () -> Unit) {
        main.post(task)
    }

    internal fun isOpen(callId: Long): Boolean = open.containsKey(callId)

    @JvmStatic
    external fun nativeResolve(callId: Long, json: String): Boolean

    @JvmStatic
    external fun nativeReject(callId: Long, code: String, message: String): Boolean
}
