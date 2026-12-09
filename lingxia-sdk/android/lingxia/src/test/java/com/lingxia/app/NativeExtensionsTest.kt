package com.lingxia.app

import android.os.Looper
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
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
    private val kept = mutableMapOf<String, NativeExtensionReply>()
    private val cancels = mutableListOf<String>()

    private fun onMain() = Looper.myLooper() == Looper.getMainLooper()

    /** Keeps each reply unanswered; `watch` also asks to hear of a cancel. */
    private inner class Keeper(override val id: String) : NativeExtensionModule {
        override fun call(method: String, payload: String, reply: NativeExtensionReply) {
            if (method == "watch") reply.onCancel { cancels += "$method:${onMain()}" }
            kept[method] = reply
        }
    }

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

    @Test
    fun an_abandoned_call_runs_its_cancel_handler_once_on_the_main_thread() {
        NativeExtensions.register(Keeper("com.test.keep"))
        call("com.test.keep", "watch", 10)
        assertTrue(NativeExtensions.isOpen(10))
        Thread { NativeExtensions.cancel(10) }.apply { start(); join() }
        NativeExtensions.cancel(10)
        shadowOf(Looper.getMainLooper()).idle()
        assertEquals(listOf("watch:true"), cancels)
        assertFalse(NativeExtensions.isOpen(10))
        kept.getValue("watch").resolve("\"late\"")
        assertEquals(emptyList<String>(), answers)
    }

    @Test
    fun a_cancel_handler_registered_after_the_cancel_still_runs_on_the_main_thread() {
        NativeExtensions.register(Keeper("com.test.keep-late"))
        call("com.test.keep-late", "keep", 11)
        NativeExtensions.cancel(11)
        shadowOf(Looper.getMainLooper()).idle()
        Thread { kept.getValue("keep").onCancel { cancels += "late:${onMain()}" } }
            .apply { start(); join() }
        shadowOf(Looper.getMainLooper()).idle()
        assertEquals(listOf("late:true"), cancels)
        kept.getValue("keep").reject("LATE", "too late")
        assertEquals(emptyList<String>(), answers)
    }

    @Test
    fun an_answered_call_is_not_kept_open() {
        NativeExtensions.register(Echo("com.test.echo-open", loud = false))
        call("com.test.echo-open", "shout", 12)
        call("com.test.echo-open", "throw", 13)
        assertFalse(NativeExtensions.isOpen(12))
        assertFalse(NativeExtensions.isOpen(13))
        NativeExtensions.cancel(12)
        shadowOf(Looper.getMainLooper()).idle()
        assertEquals(2, answers.size)
    }
}
