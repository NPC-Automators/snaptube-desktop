package com.snaptube.desktop.extractor.onesie

/**
 * Wave K5c - port of the original `o.urb` in-memory UMP reader
 * (EXTRACTOR-RE.md s8.3), used for Onesie responses (the SABR path
 * uses the streaming `sqb` reader instead - see `UmpStreamReader`).
 *
 * Framing is `varint type, varint length, payload` over a list of
 * byte-array chunks, consumed through a split/consume cursor: a part
 * may straddle chunk boundaries and is reassembled byte by byte.
 *
 * The varint agrees with `sqb`'s for the 1-4 byte forms (same
 * masks/multipliers), but the 5-byte branch DIVERGES, as decompiled:
 * `sqb` runs a big-endian shift loop over all 5 bytes, while `urb`
 * SKIPS the marker byte and reads a little-endian int32 from the
 * following 4 bytes. The divergence is reproduced here, not
 * harmonised - do not "fix" this to match `UmpVarint`.
 */
class UrbUmpReader(chunks: List<ByteArray>) {

    /** One framed UMP part: [type] plus its raw [payload] bytes. */
    class Part(val type: Int, val payload: ByteArray) {
        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is Part) return false
            return type == other.type && payload.contentEquals(other.payload)
        }

        override fun hashCode(): Int = 31 * type + payload.contentHashCode()
    }

    private val chunks: List<ByteArray> = chunks.filter { it.isNotEmpty() }

    /** Split/consume cursor over the chunk list. */
    private inner class Cursor {
        private var chunkIndex = 0
        private var offsetInChunk = 0

        /** Next unsigned byte, or -1 at end of input. */
        fun readByte(): Int {
            while (chunkIndex < chunks.size && offsetInChunk >= chunks[chunkIndex].size) {
                chunkIndex++
                offsetInChunk = 0
            }
            if (chunkIndex >= chunks.size) return -1
            return chunks[chunkIndex][offsetInChunk++].toInt() and 0xFF
        }

        /** Exactly [count] bytes across chunk boundaries, or null if the input ends early. */
        fun readBytes(count: Int): ByteArray? {
            val out = ByteArray(count)
            for (i in 0 until count) {
                val b = readByte()
                if (b < 0) return null
                out[i] = b.toByte()
            }
            return out
        }

        /**
         * One urb varint, or null when the input ends before the
         * selected branch is complete.
         */
        fun readVarint(): Long? {
            val b0 = readByte()
            if (b0 < 0) return null
            return when {
                b0 < 128 -> b0.toLong()
                b0 < 192 -> {
                    val b1 = readByte(); if (b1 < 0) return null
                    ((b0 and 63) + b1 * 64).toLong()
                }
                b0 < 224 -> {
                    val b1 = readByte(); if (b1 < 0) return null
                    val b2 = readByte(); if (b2 < 0) return null
                    ((b0 and 31) + b1 * 32 + b2 * 8192).toLong()
                }
                b0 < 240 -> {
                    val b1 = readByte(); if (b1 < 0) return null
                    val b2 = readByte(); if (b2 < 0) return null
                    val b3 = readByte(); if (b3 < 0) return null
                    ((b0 and 15) + b1 * 16 + b2 * 4096 + b3 * 1048576).toLong()
                }
                else -> {
                    // urb 5-byte branch (DIVERGES from sqb): the marker
                    // byte b0 is skipped and the value is a
                    // little-endian int32 from the next 4 bytes.
                    val b1 = readByte(); if (b1 < 0) return null
                    val b2 = readByte(); if (b2 < 0) return null
                    val b3 = readByte(); if (b3 < 0) return null
                    val b4 = readByte(); if (b4 < 0) return null
                    (b1 + b2 * 256 + b3 * 65536 + b4 * 16777216).toLong()
                }
            }
        }
    }

    /**
     * Reads all complete parts. Parsing stops at the first truncated
     * varint or payload (the original ends its loop the same way).
     */
    fun readParts(): List<Part> {
        val cursor = Cursor()
        val parts = mutableListOf<Part>()
        while (true) {
            val type = cursor.readVarint() ?: break
            val length = cursor.readVarint() ?: break
            if (length < 0 || length > Int.MAX_VALUE) break
            val payload = cursor.readBytes(length.toInt()) ?: break
            parts.add(Part(type.toInt(), payload))
        }
        return parts
    }
}
