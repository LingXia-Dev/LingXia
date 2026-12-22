package com.lingxia.dialogoperator

import java.io.DataInputStream
import java.io.InputStream
import java.io.OutputStream
import java.nio.ByteBuffer
import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

class FrameError(message: String) : Exception(message)

/**
 * `u32 length (BE) | 32-byte HMAC-SHA256 | body`. The header is read and the length
 * checked before any body byte is read; the MAC is checked before the body is parsed.
 */
object Frames {
    const val HEADER = 36
    const val MAC_LEN = 32
    /** CLI → device. */
    const val MAX_IN = 64 * 1024
    /** Device → CLI. */
    const val MAX_OUT = 4 * 1024 * 1024

    fun mac(key: ByteArray, vararg parts: ByteArray): ByteArray {
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(key, "HmacSHA256"))
        for (part in parts) mac.update(part)
        return mac.doFinal()
    }

    fun read(input: InputStream, cap: Int): Pair<ByteArray, ByteArray> {
        val data = DataInputStream(input)
        val header = ByteArray(HEADER)
        data.readFully(header)
        val length = ByteBuffer.wrap(header, 0, 4).int.toLong() and 0xffffffffL
        if (length > cap) throw FrameError("frame of $length bytes is over the $cap byte cap")
        val body = ByteArray(length.toInt())
        data.readFully(body)
        return header.copyOfRange(4, HEADER) to body
    }

    fun write(output: OutputStream, mac: ByteArray, body: ByteArray) {
        val header = ByteBuffer.allocate(HEADER).putInt(body.size).put(mac).array()
        output.write(header)
        output.write(body)
        output.flush()
    }

    fun hex(bytes: ByteArray): String = bytes.joinToString("") { "%02x".format(it) }

    fun unhex(text: String): ByteArray {
        require(text.length % 2 == 0 && text.all { it in "0123456789abcdef" }) { "not lowercase hex" }
        return ByteArray(text.length / 2) { text.substring(it * 2, it * 2 + 2).toInt(16).toByte() }
    }

    fun nonce(random: SecureRandom = SecureRandom()): String = hex(ByteArray(16).also(random::nextBytes))

    fun equal(a: ByteArray, b: ByteArray): Boolean = MessageDigest.isEqual(a, b)
}

/** One authenticated connection after the hello: every frame MACs its direction, both nonces and its sequence. */
class Channel(private val key: ByteArray, private val clientNonce: String, private val serverNonce: String) {
    private var received = 0L
    private var sent = 0L

    private fun macFor(direction: String, seq: Long, body: ByteArray): ByteArray = Frames.mac(
        key,
        "$direction|$clientNonce|$serverNonce|".toByteArray(),
        ByteBuffer.allocate(8).putLong(seq).array(),
        "|".toByteArray(),
        body,
    )

    /** A frame from the CLI; a bad MAC, a replay or a reorder all fail here. */
    fun open(mac: ByteArray, body: ByteArray): ByteArray {
        val expected = macFor("c2s", received + 1, body)
        if (!Frames.equal(expected, mac)) throw FrameError("frame MAC does not verify")
        received += 1
        return body
    }

    fun seal(body: ByteArray): ByteArray {
        sent += 1
        return macFor("s2c", sent, body)
    }

    companion object {
        private val CLIENT_NONCE = Regex("""^\{"hello":\{"clientNonce":"([0-9a-f]{32})"\}\}$""")

        /** Server side of the hello; the caller bounds the read with a socket timeout. */
        fun accept(input: InputStream, output: OutputStream, key: ByteArray, build: String, serverNonce: String): Channel {
            val (mac, body) = Frames.read(input, Frames.MAX_IN)
            if (!Frames.equal(Frames.mac(key, "c2s|hello|".toByteArray(), body), mac)) {
                throw FrameError("hello MAC does not verify")
            }
            val clientNonce = CLIENT_NONCE.find(String(body, Charsets.UTF_8))?.groupValues?.get(1)
                ?: throw FrameError("malformed hello")
            val reply = """{"hello":{"serverNonce":"$serverNonce","build":"${jsonEscape(build)}"}}""".toByteArray()
            Frames.write(output, Frames.mac(key, "s2c|hello|".toByteArray(), clientNonce.toByteArray(), reply), reply)
            return Channel(key, clientNonce, serverNonce)
        }

        private fun jsonEscape(text: String): String = text.replace("\\", "\\\\").replace("\"", "\\\"")
    }
}
