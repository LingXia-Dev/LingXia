package com.lingxia.dialogoperator

import java.util.concurrent.TimeUnit

/** Shell tools the operator reads the system through, as the shell user it runs as. */
object Shell {
    /** The command's whole output; a timeout, a cut-off read or a non-zero exit throws. */
    fun run(vararg command: String, timeoutMs: Long = 3000): String {
        val deadline = System.nanoTime() + timeoutMs * 1_000_000
        val process = ProcessBuilder(*command).redirectErrorStream(true).start()
        process.outputStream.close()
        val output = StringBuilder()
        val reader = Thread {
            val text = process.inputStream.bufferedReader().readText()
            synchronized(output) { output.append(text) }
        }
        reader.start()
        val name = command.joinToString(" ")
        if (!process.waitFor(timeoutMs, TimeUnit.MILLISECONDS)) {
            process.destroyForcibly()
            throw OperatorError("timeout", "`$name` took over $timeoutMs ms")
        }
        reader.join(maxOf(1, (deadline - System.nanoTime()) / 1_000_000))
        if (reader.isAlive) {
            process.destroyForcibly()
            throw OperatorError("timeout", "`$name` did not finish its output within $timeoutMs ms")
        }
        val exit = process.exitValue()
        if (exit != 0) throw OperatorError("failed", "`$name` exited $exit")
        synchronized(output) { return output.toString() }
    }

    /** `pkg/cls` the system resolves an intent to, or null. */
    fun resolveActivity(vararg intent: String): String? = try {
        run("cmd", "package", "resolve-activity", "--brief", *intent)
    } catch (error: OperatorError) {
        if (error.code == "failed") "" else throw error
    }
        .lines()
        .map(String::trim)
        .lastOrNull { it.contains('/') && !it.contains(' ') }
        ?.let(Ownership::expand)

    fun packageUid(packageName: String): Int? = run("cmd", "package", "list", "packages", "-U", packageName)
        .lines()
        .firstOrNull { it.trim().startsWith("package:$packageName ") }
        ?.substringAfter("uid:")
        ?.trim()
        ?.substringBefore(',')
        ?.toIntOrNull()

    fun touchExploration(): Boolean = run("settings", "get", "secure", "touch_exploration_enabled").trim() == "1"
}

class OperatorError(val code: String, message: String) : Exception(message)
