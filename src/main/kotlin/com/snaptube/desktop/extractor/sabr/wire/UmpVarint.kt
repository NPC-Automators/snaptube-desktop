package com.snaptube.desktop.extractor.sabr.wire

/**
 * Wave K4a - the custom UMP varint (EXTRACTOR-RE.md s7.1, decompiled
 * `o.sqb.b`). This is NOT the protobuf varint: the branch is chosen by
 * the leading bits of the first byte and the payload bits accumulate
 * little-endian-style for the 1-4 byte forms:
 *
 *  - b0 < 128:  1 byte,  value = b0
 *  - b0 < 192:  2 bytes, value = (b0 and 63) + b1 * 64
 *  - b0 < 224:  3 bytes, value = (b0 and 31) + b1 * 32 + b2 * 8192
 *  - b0 < 240:  4 bytes, value = (b0 and 15) + b1 * 16 + b2 * 4096 + b3 * 1048576
 *  - else:      5 bytes, big-endian shift loop `v = (v shl 8) or b[i]`
 *               over all 5 bytes, with Java/Kotlin Int wrap semantics.
 *
 * All byte reads are unsigned. Insufficient bytes at any stage make the
 * original return -1 (which ends its parse loop); [decode] returns null
 * instead, so callers can distinguish "no value" from a decoded -1.
 *
 * ENCODER ASYMMETRY (documented, deliberate): [encode] produces the
 * minimal branch encoding consistent with the decoder for values
 * 0..268435455 (the 4-byte maximum). The 5-byte branch is only reachable
 * for values whose first byte is >= 240; following the decoder's shift
 * loop, the encoder emits it for negative Ints down to -268435456
 * (unsigned pattern >= 0xF0000000): a 0xF0 lead byte followed by the
 * value's 32-bit big-endian pattern (the lead byte is shifted out of the
 * 32-bit result by the loop, exactly as in the original). Values in
 * [268435456, 0xF0000000) - i.e. positive values above the 4-byte max
 * whose top byte would be < 240 - cannot be represented in this scheme
 * and [encode] throws [IllegalArgumentException] for them. In practice
 * the original only ever frames part types and payload lengths (small
 * non-negative values), and this port only DECODES server streams; the
 * encoder exists for tests/fixtures.
 */
object UmpVarint {

    /** Largest value the 2-byte form holds: 63 + 255 * 64. */
    const val MAX_2_BYTE = 16383

    /** Largest value the 3-byte form holds: 31 + 255 * 32 + 255 * 8192. */
    const val MAX_3_BYTE = 2097151

    /** Largest value the 4-byte form holds: 15 + 255 * 16 + 255 * 4096 + 255 * 1048576. */
    const val MAX_4_BYTE = 268435455

    /** Smallest (most negative) Int encodable via the 5-byte form: unsigned 0xF0000000. */
    const val MIN_5_BYTE = -268435456

    private fun u(bytes: ByteArray, index: Int): Int = bytes[index].toInt() and 0xFF

    /**
     * Decodes one UMP varint at [offset]. Returns (value, bytesConsumed),
     * or null when the input ends before the selected branch is complete
     * (the original's -1 case).
     */
    fun decode(bytes: ByteArray, offset: Int = 0): Pair<Int, Int>? {
        if (offset < 0 || offset >= bytes.size) return null
        val b0 = u(bytes, offset)
        return when {
            b0 < 128 -> b0 to 1
            b0 < 192 -> {
                if (offset + 2 > bytes.size) return null
                ((b0 and 63) + u(bytes, offset + 1) * 64) to 2
            }
            b0 < 224 -> {
                if (offset + 3 > bytes.size) return null
                ((b0 and 31) + u(bytes, offset + 1) * 32 + u(bytes, offset + 2) * 8192) to 3
            }
            b0 < 240 -> {
                if (offset + 4 > bytes.size) return null
                ((b0 and 15) + u(bytes, offset + 1) * 16 + u(bytes, offset + 2) * 4096 +
                    u(bytes, offset + 3) * 1048576) to 4
            }
            else -> {
                if (offset + 5 > bytes.size) return null
                var v = 0
                for (i in 0 until 5) v = (v shl 8) or u(bytes, offset + i)
                v to 5
            }
        }
    }

    /**
     * Encodes [value] in the minimal branch form. Throws
     * [IllegalArgumentException] for values in (MAX_4_BYTE, MIN_5_BYTE)
     * unsigned terms - see the asymmetry note above.
     */
    fun encode(value: Int): ByteArray = when {
        value in 0..127 -> byteArrayOf(value.toByte())
        value in 128..MAX_2_BYTE -> byteArrayOf(
            (128 or (value and 63)).toByte(),
            (value ushr 6).toByte()
        )
        value in (MAX_2_BYTE + 1)..MAX_3_BYTE -> byteArrayOf(
            (192 or (value and 31)).toByte(),
            ((value ushr 5) and 0xFF).toByte(),
            (value ushr 13).toByte()
        )
        value in (MAX_3_BYTE + 1)..MAX_4_BYTE -> byteArrayOf(
            (224 or (value and 15)).toByte(),
            ((value ushr 4) and 0xFF).toByte(),
            ((value ushr 12) and 0xFF).toByte(),
            (value ushr 20).toByte()
        )
        value in MIN_5_BYTE..-1 -> byteArrayOf(
            0xF0.toByte(),
            (value ushr 24).toByte(),
            (value ushr 16).toByte(),
            (value ushr 8).toByte(),
            value.toByte()
        )
        else -> throw IllegalArgumentException(
            "UMP varint cannot represent $value: above the 4-byte maximum $MAX_4_BYTE " +
                "and below the 5-byte floor 0xF0000000 (see UmpVarint docs)"
        )
    }
}
