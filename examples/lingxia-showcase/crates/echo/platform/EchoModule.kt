package com.example.echo

import android.os.Looper
import com.lingxia.app.NativeExtensionModule
import com.lingxia.app.NativeExtensionReply
import org.json.JSONObject

/**
 * The echo extension's Android side. Register it before the first lxapp opens:
 * `NativeExtensions.register(EchoModule())` in `Application.onCreate`.
 */
class EchoModule : NativeExtensionModule {
    override val id = "com.example.echo"
    private val kept = mutableListOf<NativeExtensionReply>()

    override fun call(method: String, payload: String, reply: NativeExtensionReply) {
        val main = Looper.myLooper() == Looper.getMainLooper()
        when (val text = JSONObject(payload).optString("text")) {
            "" -> reply.reject("EMPTY", "nothing to shout")
            "throw" -> throw IllegalStateException("module failed")
            "bad" -> reply.resolve("not json")
            "drop" -> return
            "never" -> {
                kept += reply
                // The Rust side gave up: forget the reply, as a screen would dismiss itself.
                reply.onCancel { kept -= reply }
            }
            "later" -> Thread {
                reply.resolve(message("LATER main=${Looper.myLooper() == Looper.getMainLooper()}"))
            }.start()
            else -> reply.resolve(message("${text.uppercase()} method=$method main=$main"))
        }
    }

    private fun message(text: String) = JSONObject().put("text", text).toString()
}
