package com.lingxia.dialogoperator

import android.net.LocalServerSocket
import android.net.LocalSocket
import android.os.Build
import org.json.JSONObject
import java.io.InputStream
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.system.exitProcess

/**
 * `CLASSPATH=<apk> app_process /system/bin com.lingxia.dialogoperator.Main <digest12>`, started by the
 * dev session over `adb shell`. Stdin line 1 carries the start parameters (never argv); the
 * operator prints one `ready` or `error` line, serves one authenticated connection at a time on
 * an abstract socket, and exits when stdin ends.
 */
object Main {
    private const val START_LINE_MAX = 1024
    private const val QUEUE_MAX = 8
    private const val SHELL_UID = 2000

    private class Request(val id: Long, val op: String, val args: JSONObject)

    /** MediaStore, acquired at the first document op; a ROM without the hidden API stays refused. */
    private var documents: Documents? = null
    private var documentsRefused: OperatorError? = null
    private var documentsUser = 0

    private fun documents(): Documents {
        documents?.let { return it }
        documentsRefused?.let { throw it }
        return try {
            Documents(MediaStoreProvider.connect(documentsUser)).also { documents = it }
        } catch (error: OperatorError) {
            if (error.code == "unsupported_api") documentsRefused = error
            throw error
        }
    }

    @JvmStatic
    fun main(args: Array<String>) {
        // `args[0]` is the APK's digest prefix: it only marks this process in `ps` for pruning.
        val start = try {
            JSONObject(readStartLine(System.`in`))
        } catch (_: Exception) {
            // Never echo the line: it carries the secret.
            fail("usage", "the start line is not the expected JSON")
        }
        if (start.optInt("protocol") != PROTOCOL) {
            fail("protocol_mismatch", "the CLI speaks protocol ${start.optInt("protocol")}, this operator $PROTOCOL")
        }
        val key = runCatching { Frames.unhex(start.getString("secret")) }.getOrNull()
            ?.takeIf { it.size == 32 } ?: fail("usage", "the secret must be 64 hex digits")
        val socketName = start.optString("socket").takeIf { it.startsWith("lingxia-op-") }
            ?: fail("usage", "the socket name must start with lingxia-op-")
        val appPackage = start.optString("package").takeIf { it.isNotEmpty() } ?: fail("usage", "no package")
        val user = start.optInt("user", -1).takeIf { it >= 0 } ?: fail("usage", "no user")
        documentsUser = user

        val automation = try {
            Automation.connect()
        } catch (error: OperatorError) {
            fail(error.code, error.message.orEmpty())
        }
        // Stdin EOF is the dev session going away, however it went.
        Thread({
            try {
                while (System.`in`.read() != -1) {}
            } catch (_: Exception) {}
            automation.disconnect()
            exitProcess(0)
        }, "lingxia-operator-stdin").apply { isDaemon = true }.start()

        // Bound before `ready`, so the CLI's first connect finds it.
        val server = try {
            LocalServerSocket(socketName)
        } catch (error: Exception) {
            automation.disconnect()
            fail("failed", "binding @$socketName: ${error.message}")
        }
        val dialogs = try {
            val uid = Shell.packageUid(appPackage) ?: fail("not_found", "$appPackage is not installed")
            val picker = Shell.resolveActivity("-a", Ownership.CREATE_DOCUMENT, "-c", "android.intent.category.OPENABLE", "-t", "*/*")
                ?: fail("unavailable", "no activity handles CREATE_DOCUMENT")
            val components = DialogComponents(
                picker = picker,
                permission = Shell.resolveActivity("-a", "android.content.pm.action.REQUEST_PERMISSIONS"),
                chooser = Shell.resolveActivity("-a", "android.intent.action.CHOOSER"),
            )
            Dialogs(automation, components, appPackage, uid, user).also {
                emit(JSONObject().put("ready", JSONObject().apply {
                    put("protocol", PROTOCOL)
                    put("build", BuildConfig.OPERATOR_BUILD)
                    put("sdk", Build.VERSION.SDK_INT)
                    put("documentsUi", picker.substringBefore('/'))
                    put("labels", JSONObject().apply {
                        Labels.picker(picker.substringBefore('/')).forEach { (key, text) -> if (text != null) put(key, text) }
                    })
                    put("touchExploration", Shell.touchExploration())
                }))
            }
        } catch (error: OperatorError) {
            automation.disconnect()
            fail(error.code, error.message.orEmpty())
        }

        while (true) {
            val socket = server.accept()
            try {
                serve(socket, key, dialogs, automation)
            } catch (_: Exception) {
            } finally {
                runCatching { socket.close() }
            }
        }
    }

    private fun readStartLine(input: InputStream): String {
        val bytes = java.io.ByteArrayOutputStream()
        while (true) {
            val byte = input.read()
            if (byte == -1 || byte == '\n'.code) break
            if (bytes.size() >= START_LINE_MAX) throw IllegalArgumentException("start line over $START_LINE_MAX bytes")
            bytes.write(byte)
        }
        return bytes.toString("UTF-8")
    }

    private fun emit(line: JSONObject) {
        println(line.toString())
        System.out.flush()
    }

    private fun fail(code: String, message: String): Nothing {
        emit(JSONObject().put("error", JSONObject().put("code", code).put("message", message)))
        exitProcess(1)
    }

    private const val HELLO_WITHIN_MS = 2000L

    private fun serve(socket: LocalSocket, key: ByteArray, dialogs: Dialogs, automation: Automation) {
        val uid = socket.peerCredentials.uid
        // adbd forwards as the shell user; the secret is what authenticates.
        if (uid != SHELL_UID && uid != 0) return
        val input = socket.inputStream
        val output = socket.outputStream
        // One deadline for the whole hello: a client trickling bytes cannot hold the accept loop.
        val helloDone = AtomicBoolean(false)
        val watchdog = Thread({
            try {
                Thread.sleep(HELLO_WITHIN_MS)
                if (!helloDone.get()) runCatching { socket.shutdownInput(); socket.close() }
            } catch (_: InterruptedException) {
            }
        }, "lingxia-operator-hello").apply { isDaemon = true; start() }
        val channel = try {
            Channel.accept(input, output, key, BuildConfig.OPERATOR_BUILD, Frames.nonce())
        } finally {
            helloDone.set(true)
            watchdog.interrupt()
        }

        val writeLock = Any()
        fun reply(body: JSONObject) {
            var bytes = body.toString().toByteArray()
            if (bytes.size > Frames.MAX_OUT) {
                bytes = JSONObject().put("id", body.opt("id"))
                    .put("error", JSONObject().put("code", "too_large").put("message", "the reply is over ${Frames.MAX_OUT} bytes"))
                    .toString().toByteArray()
            }
            synchronized(writeLock) { Frames.write(output, channel.seal(bytes), bytes) }
        }

        val canceled = ConcurrentHashMap.newKeySet<Long>()
        // Set when the connection ends: whatever runs stops at its next check.
        val closed = AtomicBoolean(false)
        val queue = ArrayBlockingQueue<Request>(QUEUE_MAX)
        val stop = Request(-1, "", JSONObject())
        val worker = Thread({
            while (true) {
                val request = queue.take()
                if (request === stop) return@Thread
                val check = {
                    if (closed.get() || canceled.contains(request.id)) throw OperatorError("canceled", "canceled")
                }
                val body = JSONObject().put("id", request.id)
                try {
                    check()
                    body.put("result", execute(request, dialogs, automation, check))
                } catch (error: OperatorError) {
                    body.put("error", JSONObject().put("code", error.code).put("message", error.message))
                } catch (error: Throwable) {
                    body.put("error", JSONObject().put("code", "failed").put("message", error.toString()))
                }
                canceled.remove(request.id)
                if (!closed.get()) runCatching { reply(body) }
            }
        }, "lingxia-operator-worker")
        worker.start()
        try {
            while (true) {
                val (mac, body) = Frames.read(input, Frames.MAX_IN)
                val message = JSONObject(String(channel.open(mac, body), Charsets.UTF_8))
                val op = message.getString("op")
                val args = message.optJSONObject("args") ?: JSONObject()
                // `{"op":"cancel","args":{"id":n}}` has no id of its own and is never queued.
                if (op == "cancel") {
                    canceled.add(args.getLong("id"))
                    continue
                }
                val id = message.getLong("id")
                if (!queue.offer(Request(id, op, args))) {
                    reply(JSONObject().put("id", id).put("error", JSONObject().put("code", "busy").put("message", "$QUEUE_MAX ops are already queued")))
                }
            }
        } finally {
            closed.set(true)
            queue.clear()
            queue.put(stop)
            // The next connection must not share Dialogs with a worker still acting.
            worker.join()
        }
    }

    private fun execute(request: Request, dialogs: Dialogs, automation: Automation, check: () -> Unit): Any = when (request.op) {
        "status" -> JSONObject().apply {
            put("uiautomation", true)
            put("sdk", Build.VERSION.SDK_INT)
            put("touchExploration", Shell.touchExploration())
            put("windows", automation.windows().size)
        }
        "dialog.snapshot" -> dialogs.snapshot(request.args)
        "node.setText" -> dialogs.setText(request.args, check)
        "node.click" -> dialogs.click(request.args, check)
        "dialog.back" -> dialogs.back(request.args, check)
        "document.create", "document.publish", "document.write", "document.remove", "document.rows" -> documents().execute(request.op, request.args)
        else -> throw OperatorError("usage", "unknown op `${request.op}`")
    }
}
