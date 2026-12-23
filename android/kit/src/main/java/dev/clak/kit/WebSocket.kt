package dev.clak.kit

import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.EOFException
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64

/**
 * The client side of a WebSocket (RFC 6455) on two streams: what the hub's protocol needs, text
 * messages both ways. [receive] belongs to one thread; [send] can be called from any.
 */
internal class WebSocket(input: InputStream, private val output: OutputStream) {
    private val input = DataInputStream(input.buffered())
    private val random = SecureRandom()

    init {
        val key = Base64.getEncoder().encodeToString(ByteArray(16).also(random::nextBytes))
        output.write(
            (
                "GET / HTTP/1.1\r\nHost: clak\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n" +
                    "Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: $key\r\n\r\n"
                ).toByteArray(),
        )
        output.flush()
        val status = line()
        if (!status.startsWith("HTTP/1.1 101")) throw IOException("Not a WebSocket: $status")
        val headers = generateSequence { line().ifEmpty { null } }.associate {
            it.substringBefore(':').trim().lowercase() to it.substringAfter(':').trim()
        }
        val proof = MessageDigest.getInstance("SHA-1").digest((key + GUID).toByteArray())
        if (headers["sec-websocket-accept"] != Base64.getEncoder().encodeToString(proof)) {
            throw IOException("Not the answer to this handshake")
        }
    }

    private fun line(): String {
        val text = StringBuilder()
        while (text.length < 8192) {
            when (val c = input.readUnsignedByte().toChar()) {
                '\n' -> return text.toString()
                '\r' -> {}
                else -> text.append(c)
            }
        }
        throw IOException("The handshake's line is too long")
    }

    fun send(text: String) = frame(TEXT, text.toByteArray())

    fun close() = frame(CLOSE, byteArrayOf(0x03, 0xE8.toByte()))

    /** The next message, or null when the hub closes. Pings are answered here. */
    fun receive(): String? {
        val message = ByteArrayOutputStream()
        while (true) {
            val first = try {
                input.readUnsignedByte()
            } catch (_: EOFException) {
                return null
            }
            val second = input.readUnsignedByte()
            if (second and 0x80 != 0) throw IOException("A server's frame is never masked")
            val length = when (val short = second and 0x7F) {
                126 -> input.readUnsignedShort().toLong()
                127 -> input.readLong()
                else -> short.toLong()
            }
            if (length < 0 || message.size() + length > MOST) throw IOException("The message is too long")
            val body = ByteArray(length.toInt()).also(input::readFully)
            when (first and 0x0F) {
                CONTINUATION, TEXT, BINARY -> {
                    message.write(body)
                    if (first and 0x80 != 0) return message.toString(Charsets.UTF_8.name())
                }
                PING -> frame(PONG, body)
                CLOSE -> {
                    runCatching { frame(CLOSE, body) }
                    return null
                }
            }
        }
    }

    /** A client's frames are masked, each with a mask of its own. */
    @Synchronized
    private fun frame(kind: Int, body: ByteArray) {
        val mask = ByteArray(4).also(random::nextBytes)
        val frame = ByteArrayOutputStream(body.size + 14)
        frame.write(0x80 or kind)
        when {
            body.size < 126 -> frame.write(0x80 or body.size)
            body.size <= 0xFFFF -> {
                frame.write(0x80 or 126)
                for (shift in listOf(8, 0)) frame.write(body.size ushr shift)
            }
            else -> {
                frame.write(0x80 or 127)
                for (shift in 56 downTo 0 step 8) frame.write((body.size.toLong() ushr shift).toInt())
            }
        }
        frame.write(mask)
        frame.write(ByteArray(body.size) { (body[it].toInt() xor mask[it and 3].toInt()).toByte() })
        output.write(frame.toByteArray())
        output.flush()
    }

    private companion object {
        const val GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
        const val CONTINUATION = 0
        const val TEXT = 1
        const val BINARY = 2
        const val CLOSE = 8
        const val PING = 9
        const val PONG = 10

        /** The protocol's limit: 16 MiB. */
        const val MOST = 16L * 1024 * 1024
    }
}
