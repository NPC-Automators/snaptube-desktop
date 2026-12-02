package com.snaptube.desktop.extractor.sabr

import com.snaptube.desktop.extractor.sabr.wire.UmpVarint
import java.io.EOFException
import java.io.InputStream

/**
 * Wave K4b - one UMP part (port of `o.j28`): [type] is the part-type id,
 * [payload] the raw part bytes. The original also carries the length as a
 * separate field; here it is simply `payload.size`, as the task specifies.
 * Equality compares the payload by content.
 */
class UmpPart(val type: Int, val payload: ByteArray) {
    val length: Int get() = payload.size

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is UmpPart) return false
        return type == other.type && payload.contentEquals(other.payload)
    }

    override fun hashCode(): Int = 31 * type + payload.contentHashCode()

    override fun toString(): String = "UmpPart(type=$type, length=${payload.size})"
}

/**
 * Wave K4b - UMP stream reader (port of `o.sqb` over `o.bqa`,
 * EXTRACTOR-RE.md sections 7.1 and 8.1).
 *
 * Framing: parts are (varint type, varint length, payload) repeated until
 * EOF or truncation. The varint is the custom UMP varint (see
 * [UmpVarint]); this reader reproduces `sqb.b()` semantics on top of the
 * buffered reader instead of re-decoding from a byte array, because the
 * original reads it incrementally from the stream.
 */
class UmpStreamReader(input: InputStream) {

    /**
     * Port of `o.bqa`: an internal buffered reader over the stream.
     * Initial buffer 65536 (`C.DEFAULT_BUFFER_SEGMENT_SIZE` in the
     * decompile); fill compacts the unconsumed tail to offset 0 and grows
     * the buffer to max(2x current, used + need) when free space is short.
     */
    internal class BufferedReader(private val input: InputStream) {
        private var buffer = ByteArray(65536)
        private var start = 0 // bqa.c - read position
        private var end = 0   // bqa.d - write position

        fun available(): Int = end - start

        /** bqa.a(n): ensure at least [n] buffered bytes; false at EOF. */
        fun ensure(n: Int): Boolean {
            if (available() < n) fill(n - available())
            return available() >= n
        }

        /** bqa.b(off): peek the unsigned byte at [offset]. */
        fun peek(offset: Int): Int {
            if (!ensure(offset + 1)) {
                throw EOFException("End of stream reached while peeking.")
            }
            return buffer[start + offset].toInt() and 0xFF
        }

        /** bqa.c(n): consume and return [n] bytes. */
        fun consume(n: Int): ByteArray {
            require(n >= 0) { "Length cannot be negative" }
            if (n == 0) return ByteArray(0)
            if (ensure(n)) {
                val out = buffer.copyOfRange(start, start + n)
                start += n
                return out
            }
            throw EOFException("Expected $n bytes, but reached end of stream.")
        }

        /** bqa.d(need): compact, grow if needed, then read until [need] bytes arrive or EOF. */
        private fun fill(need: Int) {
            if (start > 0) {
                val used = end - start
                if (used > 0) buffer.copyInto(buffer, 0, start, end)
                end = used
                start = 0
            }
            if (buffer.size - end < need) {
                buffer = buffer.copyOf(maxOf(buffer.size * 2, end + need))
            }
            var got = 0
            while (got < need) {
                val read = input.read(buffer, end, buffer.size - end)
                if (read == -1) return
                end += read
                got += read
            }
        }
    }

    internal val reader = BufferedReader(input)

    /**
     * Port of `sqb.b()`: decode one UMP varint from the buffered reader.
     * Returns -1 on EOF or insufficient bytes at any stage (which ends
     * the parse loop in the original). The branch is chosen by the first
     * byte exactly as in [UmpVarint]; the bytes are consumed via the
     * buffered reader and decoded by [UmpVarint.decode] so the two
     * implementations cannot drift.
     */
    fun readVarint(): Int {
        if (!reader.ensure(1)) return -1
        val first = reader.peek(0)
        val count = when {
            first < 128 -> 1
            first < 192 -> 2
            first < 224 -> 3
            first < 240 -> 4
            else -> 5
        }
        if (!reader.ensure(count)) return -1
        val bytes = try {
            reader.consume(count)
        } catch (e: EOFException) {
            return -1
        }
        return UmpVarint.decode(bytes)?.first ?: -1
    }

    /**
     * Port of `sqb.a(callback)`: emit parts until EOF/truncation.
     * Either varint returning -1 stops the loop; a length of 0 emits an
     * empty part; if the buffered reader cannot supply `length` bytes the
     * loop returns silently (the truncated tail is dropped, no exception).
     * A negative decoded length also stops the loop, matching the
     * original's `iB2 >= 0` loop condition (a negative value there is
     * indistinguishable from the -1 EOF case).
     */
    fun readParts(onPart: (UmpPart) -> Unit) {
        while (true) {
            if (!reader.ensure(1)) return
            val type = readVarint()
            if (type < 0) return
            if (!reader.ensure(1)) return
            val length = readVarint()
            if (length < 0) return
            if (length == 0) {
                onPart(UmpPart(type, ByteArray(0)))
            } else if (!reader.ensure(length)) {
                return
            } else {
                onPart(UmpPart(type, reader.consume(length)))
            }
        }
    }
}
