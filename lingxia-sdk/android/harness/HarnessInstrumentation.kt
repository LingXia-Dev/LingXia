package dev.lingxia.harness

import android.content.Intent
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStreamReader
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket

/**
 * Minimal persistent Android UIAutomator companion harness for cross-process
 * system UI smoke tests (`DocumentsUI`, photo picker, permission alerts, app
 * focus). Installed once independently of the app under test; `lxdev` reaches
 * it over `adb forward tcp:8101 tcp:8101`.
 */
class HarnessServer(private val port: Int = 8101) {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device: UiDevice = UiDevice.getInstance(instrumentation)

    fun serveForever() {
        val server = ServerSocket(port, 8, InetAddress.getByName("127.0.0.1"))
        while (true) {
            val socket = server.accept()
            handle(socket)
        }
    }

    private fun handle(socket: Socket) {
        socket.use { conn ->
            val reader = BufferedReader(InputStreamReader(conn.getInputStream()))
            val requestLine = reader.readLine() ?: return
            val tokens = requestLine.split(" ")
            if (tokens.size < 2) return
            val method = tokens[0]
            val path = tokens[1]

            var contentLength = 0
            while (true) {
                val header = reader.readLine() ?: break
                if (header.isEmpty()) break
                if (header.startsWith("Content-Length:", ignoreCase = true)) {
                    contentLength = header.substringAfter(":").trim().toIntOrNull() ?: 0
                }
            }
            val bodyChars = CharArray(contentLength)
            if (contentLength > 0) reader.read(bodyChars, 0, contentLength)
            val payload = if (contentLength > 0) JSONObject(String(bodyChars)) else JSONObject()

            val (status, json) = dispatch(method, path, payload)
            val bodyBytes = json.toString().toByteArray(Charsets.UTF_8)
            val response = buildString {
                append("HTTP/1.1 $status\r\n")
                append("Content-Type: application/json\r\n")
                append("Content-Length: ${bodyBytes.size}\r\n")
                append("Connection: close\r\n\r\n")
            }
            conn.getOutputStream().apply {
                write(response.toByteArray(Charsets.UTF_8))
                write(bodyBytes)
                flush()
            }
        }
    }

    private fun dispatch(method: String, path: String, payload: JSONObject): Pair<String, JSONObject> {
        if (method == "GET" && path == "/health") {
            return "200 OK" to JSONObject().put("ok", true).put("harness", "uiautomator")
        }
        if (method != "POST") {
            return "405 Method Not Allowed" to JSONObject().put("ok", false).put("error", "method not allowed")
        }
        return try {
            when (path) {
                "/tap" -> {
                    val x = payload.getInt("x")
                    val y = payload.getInt("y")
                    device.click(x, y)
                    "200 OK" to JSONObject().put("ok", true)
                }
                "/swipe" -> {
                    val from = payload.getJSONArray("from")
                    val to = payload.getJSONArray("to")
                    val steps = payload.optInt("steps", 20)
                    device.swipe(from.getInt(0), from.getInt(1), to.getInt(0), to.getInt(1), steps)
                    "200 OK" to JSONObject().put("ok", true)
                }
                "/tapText" -> {
                    val text = payload.getString("text")
                    val timeoutMs = payload.optLong("timeoutMs", 3000L)
                    val target = device.wait(Until.findObject(By.text(text)), timeoutMs)
                        ?: return "404 Not Found" to JSONObject().put("ok", false).put("error", "text '$text' not found")
                    target.click()
                    "200 OK" to JSONObject().put("ok", true)
                }
                "/selectFile" -> {
                    val fileName = payload.getString("name")
                    val timeoutMs = payload.optLong("timeoutMs", 5000L)
                    val target = device.wait(Until.findObject(By.text(fileName)), timeoutMs)
                        ?: return "404 Not Found" to JSONObject().put("ok", false).put("error", "file '$fileName' not found")
                    target.click()
                    "200 OK" to JSONObject().put("ok", true)
                }
                "/dismissAlert" -> {
                    val label = payload.optString("button", "OK")
                    val btn = device.wait(Until.findObject(By.text(label)), 2000L)
                        ?: return "404 Not Found" to JSONObject().put("ok", false).put("error", "button '$label' not found")
                    btn.click()
                    "200 OK" to JSONObject().put("ok", true)
                }
                "/focusApp" -> {
                    val pkg = payload.getString("packageName")
                    val ctx = instrumentation.targetContext
                    val intent = ctx.packageManager.getLaunchIntentForPackage(pkg)
                        ?: return "404 Not Found" to JSONObject().put("ok", false).put("error", "package '$pkg' not found")
                    intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                    ctx.startActivity(intent)
                    "200 OK" to JSONObject().put("ok", true)
                }
                else -> "404 Not Found" to JSONObject().put("ok", false).put("error", "unknown path: $path")
            }
        } catch (e: Exception) {
            "400 Bad Request" to JSONObject().put("ok", false).put("error", e.message ?: e.toString())
        }
    }
}
