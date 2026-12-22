package com.lingxia.dialogoperator

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer

/** The device side of the frame protocol, driven as the CLI drives it. */
class FramesTest {
    private val key = ByteArray(32) { it.toByte() }
    private val clientNonce = "00112233445566778899aabbccddeeff"
    private val serverNonce = "ffeeddccbbaa99887766554433221100"

    private fun frame(mac: ByteArray, body: ByteArray): ByteArray =
        ByteArrayOutputStream().also { Frames.write(it, mac, body) }.toByteArray()

    private fun clientMac(seq: Long, body: ByteArray, nonce: String = serverNonce): ByteArray = Frames.mac(
        key,
        "c2s|$clientNonce|$nonce|".toByteArray(),
        ByteBuffer.allocate(8).putLong(seq).array(),
        "|".toByteArray(),
        body,
    )

    private fun hello(body: String = """{"hello":{"clientNonce":"$clientNonce"}}""", macKey: ByteArray = key): ByteArray {
        val bytes = body.toByteArray()
        return frame(Frames.mac(macKey, "c2s|hello|".toByteArray(), bytes), bytes)
    }

    @Test
    fun the_hello_answers_with_a_mac_over_the_client_nonce_and_the_build() {
        val out = ByteArrayOutputStream()
        Channel.accept(ByteArrayInputStream(hello()), out, key, "b1", serverNonce)
        val (mac, body) = Frames.read(ByteArrayInputStream(out.toByteArray()), Frames.MAX_OUT)
        assertEquals("""{"hello":{"serverNonce":"$serverNonce","build":"b1"}}""", String(body))
        assertArrayEquals(Frames.mac(key, "s2c|hello|".toByteArray(), clientNonce.toByteArray(), body), mac)
    }

    @Test
    fun a_hello_under_another_key_or_malformed_is_refused() {
        assertThrows(FrameError::class.java) {
            Channel.accept(ByteArrayInputStream(hello(macKey = ByteArray(32))), ByteArrayOutputStream(), key, "b1", serverNonce)
        }
        assertThrows(FrameError::class.java) {
            Channel.accept(ByteArrayInputStream(hello("""{"hello":{"clientNonce":"short"}}""")), ByteArrayOutputStream(), key, "b1", serverNonce)
        }
    }

    @Test
    fun frames_verify_in_sequence_and_a_replay_or_tamper_fails() {
        val channel = Channel(key, clientNonce, serverNonce)
        val first = """{"id":1,"op":"status"}""".toByteArray()
        assertArrayEquals(first, channel.open(clientMac(1, first), first))
        // The same frame again is a replay: the device now expects seq 2.
        assertThrows(FrameError::class.java) { channel.open(clientMac(1, first), first) }
        val second = """{"id":2,"op":"status"}""".toByteArray()
        val tampered = second.copyOf().also { it[it.size - 2] = 'X'.code.toByte() }
        assertThrows(FrameError::class.java) { channel.open(clientMac(2, second), tampered) }
        // A frame MAC'd for another connection's nonces does not verify either.
        assertThrows(FrameError::class.java) { channel.open(clientMac(2, second, nonce = clientNonce), second) }
        assertArrayEquals(second, channel.open(clientMac(2, second), second))
    }

    @Test
    fun replies_count_their_own_sequence() {
        val channel = Channel(key, clientNonce, serverNonce)
        val body = """{"id":1,"result":{}}""".toByteArray()
        val first = channel.seal(body)
        val second = channel.seal(body)
        assertTrue(!first.contentEquals(second))
        val expected = Frames.mac(
            key, "s2c|$clientNonce|$serverNonce|".toByteArray(), ByteBuffer.allocate(8).putLong(2).array(), "|".toByteArray(), body,
        )
        assertArrayEquals(expected, second)
    }

    @Test
    fun an_oversize_header_fails_before_its_body_is_read() {
        val header = ByteBuffer.allocate(Frames.HEADER).putInt(Frames.MAX_IN + 1).array()
        // Only the header is there: a reader that went for the body would hit EOF instead.
        val error = assertThrows(FrameError::class.java) { Frames.read(ByteArrayInputStream(header), Frames.MAX_IN) }
        assertTrue(error.message!!.contains("over the"))
        val huge = ByteBuffer.allocate(Frames.HEADER).putInt(-1).array()
        assertThrows(FrameError::class.java) { Frames.read(ByteArrayInputStream(huge), Frames.MAX_IN) }
    }
}
