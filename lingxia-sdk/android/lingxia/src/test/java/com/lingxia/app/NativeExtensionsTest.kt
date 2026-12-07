package com.lingxia.app

import android.os.Looper
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.LooperMode

@RunWith(RobolectricTestRunner::class)
@LooperMode(LooperMode.Mode.PAUSED)
class NativeExtensionsTest {
    private val answers = mutableListOf<String>()

    private class Echo(override val id: String, private val loud: Boolean) : NativeExtensionModule {
        override fun call(method: String, payload: String, reply: NativeExtensionReply) {
            when (method) {
                "where" -> reply.resolve("${Looper.myLooper() == Looper.getMainLooper()}")
                "refuse" -> reply.reject("EMPTY", "nothing to shout")
                "throw" -> throw IllegalStateException("module failed")
                else -> {
                    reply.resolve(if (loud) payload.uppercase() else payload)
                    reply.resolve("again")
                }
            }
        }
    }

    @Before
    fun answerHere() {
        NativeExtensions.resolveCall = { id, json -> answers += "$id:$json" }
        NativeExtensions.rejectCall = { id, code, message -> answers += "$id:$code:$message" }
    }

    @After
    fun answerThroughJni() {
        NativeExtensions.resolveCall = { id, json -> NativeExtensions.nativeResolve(id, json) }
        NativeExtensions.rejectCall = { id, code, message -> NativeExtensions.nativeReject(id, code, message) }
    }

    private fun call(extension: String, method: String, callId: Long) {
        NativeExtensions.call(extension, method, "\"hi\"", callId)
        shadowOf(Looper.getMainLooper()).idle()
    }

    @Test
    fun a_registered_module_answers_each_call_once_on_the_main_thread() {
        NativeExtensions.register(Echo("com.test.echo", loud = false))
        NativeExtensions.register(Echo("com.test.echo", loud = true))
        call("com.test.echo", "shout", 1)
        call("com.test.echo", "where", 2)
        call("com.test.echo", "refuse", 3)
        call("com.test.echo", "throw", 4)
        call("com.test.absent", "shout", 5)
        assertEquals(
            listOf(
                "1:\"HI\"",
                "2:true",
                "3:EMPTY:nothing to shout",
                "4:E_INTERNAL:com.test.echo.throw threw: java.lang.IllegalStateException: module failed",
                "5:E_NOT_SUPPORTED:no platform module for native extension com.test.absent",
            ),
            answers,
        )
    }
}
