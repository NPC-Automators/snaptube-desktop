package com.snaptube.desktop.extractor.sabr.wire

import java.io.ByteArrayOutputStream

/**
 * Wave K4a - minimal protobuf wire runtime (the encoding Square Wire
 * implements), hand-written so the SABR schema needs no Square Wire
 * runtime dependency. See docs/EXTRACTOR-IMPL.md "Wave K4a".
 *
 * Wire types: VARINT = 0, FIXED64 = 1, LENGTH_DELIMITED = 2, FIXED32 = 5.
 * (Start/end-group types 3/4 are legacy and never produced by this
 * schema; [WireReader.skip] rejects them.)
 *
 * Signedness rules, matching ProtoAdapter semantics in the original:
 *  - INT32 / INT64 encode as plain varints of the sign-extended value
 *    (a negative INT32 therefore takes 10 bytes, as in protobuf).
 *  - UINT32 masks to 32 bits; UINT64 uses the raw 64-bit pattern.
 *  - SINT32 / SINT64 use zigzag.
 *  - FLOAT / DOUBLE are little-endian fixed32 / fixed64 of the raw bits.
 */
object WireCodec {
    const val WIRETYPE_VARINT = 0
    const val WIRETYPE_FIXED64 = 1
    const val WIRETYPE_LENGTH_DELIMITED = 2
    const val WIRETYPE_FIXED32 = 5

    /** Zigzag encode for SINT32: (v shl 1) xor (v shr 31), as an unsigned 32-bit pattern in a Long. */
    fun zigzagEncode32(value: Int): Long =
        (((value shl 1) xor (value shr 31)).toLong() and 0xFFFFFFFFL)

    /** Zigzag decode for SINT32 from a raw varint value. */
    fun zigzagDecode32(raw: Long): Int {
        val v = raw.toInt()
        return (v ushr 1) xor -(v and 1)
    }

    /** Zigzag encode for SINT64. */
    fun zigzagEncode64(value: Long): Long = (value shl 1) xor (value shr 63)

    /** Zigzag decode for SINT64 from a raw varint value. */
    fun zigzagDecode64(raw: Long): Long = (raw ushr 1) xor -(raw and 1L)

    /** Content equality for nullable byte arrays (data-class equals cannot do this for ByteArray). */
    fun bytesEquals(a: ByteArray?, b: ByteArray?): Boolean =
        if (a == null) b == null else b != null && a.contentEquals(b)

    /** Content hash for nullable byte arrays, consistent with [bytesEquals]. */
    fun bytesHash(a: ByteArray?): Int = a?.contentHashCode() ?: 0
}

/** Sequential protobuf writer over an in-memory buffer. */
class WireWriter {
    private val out = ByteArrayOutputStream()

    fun toByteArray(): ByteArray = out.toByteArray()

    /** Appends already-encoded bytes verbatim (used for preserved unknown fields). */
    fun writeRaw(bytes: ByteArray) {
        out.write(bytes)
    }

    fun writeTag(fieldNumber: Int, wireType: Int) {
        writeVarint(((fieldNumber shl 3) or wireType).toLong())
    }

    /** Unsigned 64-bit varint of the raw bit pattern of [value]. */
    fun writeVarint(value: Long) {
        var v = value
        while (true) {
            if ((v and 0x7FL.inv()) == 0L) {
                out.write(v.toInt())
                return
            }
            out.write((v.toInt() and 0x7F) or 0x80)
            v = v ushr 7
        }
    }

    fun writeInt32(value: Int) = writeVarint(value.toLong())

    fun writeInt64(value: Long) = writeVarint(value)

    fun writeUInt32(value: Int) = writeVarint(value.toLong() and 0xFFFFFFFFL)

    fun writeUInt64(value: Long) = writeVarint(value)

    fun writeSInt32(value: Int) = writeVarint(WireCodec.zigzagEncode32(value))

    fun writeSInt64(value: Long) = writeVarint(WireCodec.zigzagEncode64(value))

    fun writeBool(value: Boolean) = writeVarint(if (value) 1L else 0L)

    fun writeEnum(value: SabrEnum) = writeVarint(value.value.toLong())

    fun writeFixed32(value: Int) {
        for (i in 0 until 4) out.write((value ushr (8 * i)) and 0xFF)
    }

    fun writeFixed64(value: Long) {
        for (i in 0 until 8) out.write(((value ushr (8 * i)) and 0xFFL).toInt())
    }

    fun writeFloat(value: Float) = writeFixed32(value.toRawBits())

    fun writeDouble(value: Double) = writeFixed64(value.toRawBits())

    /** Length-delimited raw bytes (BYTES fields and embedded messages). */
    fun writeBytes(value: ByteArray) {
        writeVarint(value.size.toLong())
        out.write(value)
    }

    fun writeString(value: String) = writeBytes(value.toByteArray(Charsets.UTF_8))

    /** An embedded message, given its already-encoded bytes. */
    fun writeMessage(encoded: ByteArray) = writeBytes(encoded)
}

/**
 * Sequential protobuf reader. Malformed input (truncation, overlong
 * varints, negative lengths, group wire types) throws
 * [IllegalArgumentException] - decode never guesses.
 */
class WireReader(val bytes: ByteArray) {
    var pos: Int = 0
        internal set

    val exhausted: Boolean get() = pos >= bytes.size

    /** Reads a field tag (field number + wire type, still packed). Returns -1 at end of input. */
    fun readTag(): Int {
        if (exhausted) return -1
        return readVarint().toInt()
    }

    /** Unsigned 64-bit varint; at most 10 bytes. */
    fun readVarint(): Long {
        var result = 0L
        var shift = 0
        while (shift < 70) {
            if (pos >= bytes.size) throw IllegalArgumentException("truncated varint at $pos")
            val b = bytes[pos++].toInt() and 0xFF
            result = result or ((b and 0x7F).toLong() shl shift)
            if ((b and 0x80) == 0) return result
            shift += 7
        }
        throw IllegalArgumentException("varint longer than 10 bytes")
    }

    fun readFixed32(): Int {
        if (pos + 4 > bytes.size) throw IllegalArgumentException("truncated fixed32 at $pos")
        var result = 0
        for (i in 0 until 4) result = result or ((bytes[pos++].toInt() and 0xFF) shl (8 * i))
        return result
    }

    fun readFixed64(): Long {
        if (pos + 8 > bytes.size) throw IllegalArgumentException("truncated fixed64 at $pos")
        var result = 0L
        for (i in 0 until 8) result = result or ((bytes[pos++].toInt() and 0xFF).toLong() shl (8 * i))
        return result
    }

    fun readFloat(): Float = Float.fromBits(readFixed32())

    fun readDouble(): Double = Double.fromBits(readFixed64())

    /** Reads a length-delimited value (BYTES / STRING / embedded message / packed repeated). */
    fun readBytes(): ByteArray {
        val len = readVarint()
        if (len < 0 || len > (bytes.size - pos)) {
            throw IllegalArgumentException("length-delimited field of $len bytes overruns input at $pos")
        }
        val result = bytes.copyOfRange(pos, pos + len.toInt())
        pos += len.toInt()
        return result
    }

    fun readString(): String = readBytes().toString(Charsets.UTF_8)

    /**
     * Skips one field value of the given wire type. Callers capture the
     * skipped range (from the position before the tag was read) as the
     * raw unknown-field bytes.
     */
    fun skip(wireType: Int) {
        when (wireType) {
            WireCodec.WIRETYPE_VARINT -> readVarint()
            WireCodec.WIRETYPE_FIXED64 -> {
                if (pos + 8 > bytes.size) throw IllegalArgumentException("truncated fixed64 skip at $pos")
                pos += 8
            }
            WireCodec.WIRETYPE_LENGTH_DELIMITED -> {
                val len = readVarint()
                if (len < 0 || len > (bytes.size - pos)) {
                    throw IllegalArgumentException("unknown-field length $len overruns input at $pos")
                }
                pos += len.toInt()
            }
            WireCodec.WIRETYPE_FIXED32 -> {
                if (pos + 4 > bytes.size) throw IllegalArgumentException("truncated fixed32 skip at $pos")
                pos += 4
            }
            else -> throw IllegalArgumentException("unsupported wire type $wireType")
        }
    }
}
