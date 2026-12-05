package com.snaptube.desktop.extractor.sabr.wire

/**
 * Wave K4a - hand-written Square Wire codecs for the SABR proto schema
 * (EXTRACTOR-RE.md s5.1). See docs/EXTRACTOR-IMPL.md "Wave K4a" for the
 * design decisions. Rules that apply to every message in this package:
 *
 *  - PROTO_2 semantics: every singular field is nullable so presence is
 *    preserved; encode omits null fields. Repeated fields default to an
 *    empty list.
 *  - Unknown fields are preserved verbatim in [unknownFields] (raw tag +
 *    value bytes) and appended on encode, mirroring Square Wire, so a
 *    decode -> encode round trip is byte-exact for data this codec does
 *    not model.
 *  - Unknown ENUM values decode to null but are PRESERVED via unknownFields (K7-A2)
 *    (documented divergence; see SabrEnums.kt).
 *  - Repeated numeric fields are encoded unpacked (the decompiled
 *    adapters use ProtoAdapter.asRepeated() everywhere - no packed
 *    adapter exists in the proto set) and decoded from BOTH unpacked and
 *    packed forms.
 *  - Fields are encoded in ascending tag order, as the Square Wire
 *    adapters do.
 *  - equals/hashCode compare ByteArray fields (and unknownFields) by
 *    content, unlike a plain Kotlin data class.
 */


/** misc/common.proto: 1 itag INT32, 2 last_modified UINT64, 3 xtags STRING. */
data class FormatId(
    val itag: Int? = null,
    val last_modified: Long? = null,
    val xtags: String? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        itag?.let { w.writeTag(1, 0); w.writeInt32(it) }
        last_modified?.let { w.writeTag(2, 0); w.writeUInt64(it) }
        xtags?.let { w.writeTag(3, 2); w.writeString(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is FormatId) return false
        return itag == other.itag && last_modified == other.last_modified && xtags == other.xtags && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + itag.hashCode()
        result = 31 * result + last_modified.hashCode()
        result = 31 * result + xtags.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): FormatId {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_itag: Int? = null
            var f_last_modified: Long? = null
            var f_xtags: String? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_itag = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_last_modified = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 2) { f_xtags = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return FormatId(itag = f_itag, last_modified = f_last_modified, xtags = f_xtags).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** misc/common.proto: all INT32. */
data class Range(
    val legacy_start: Int? = null,
    val legacy_end: Int? = null,
    val start: Int? = null,
    val end: Int? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        legacy_start?.let { w.writeTag(1, 0); w.writeInt32(it) }
        legacy_end?.let { w.writeTag(2, 0); w.writeInt32(it) }
        start?.let { w.writeTag(3, 0); w.writeInt32(it) }
        end?.let { w.writeTag(4, 0); w.writeInt32(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is Range) return false
        return legacy_start == other.legacy_start && legacy_end == other.legacy_end && start == other.start && end == other.end && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + legacy_start.hashCode()
        result = 31 * result + legacy_end.hashCode()
        result = 31 * result + start.hashCode()
        result = 31 * result + end.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): Range {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_legacy_start: Int? = null
            var f_legacy_end: Int? = null
            var f_start: Int? = null
            var f_end: Int? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_legacy_start = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_legacy_end = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 0) { f_start = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 0) { f_end = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return Range(legacy_start = f_legacy_start, legacy_end = f_legacy_end, start = f_start, end = f_end).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/time_range.proto. */
data class TimeRange(
    val start: Long? = null,
    val duration: Long? = null,
    val timescale: Int? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        start?.let { w.writeTag(1, 0); w.writeInt64(it) }
        duration?.let { w.writeTag(2, 0); w.writeInt64(it) }
        timescale?.let { w.writeTag(3, 0); w.writeInt32(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is TimeRange) return false
        return start == other.start && duration == other.duration && timescale == other.timescale && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + start.hashCode()
        result = 31 * result + duration.hashCode()
        result = 31 * result + timescale.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): TimeRange {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_start: Long? = null
            var f_duration: Long? = null
            var f_timescale: Int? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_start = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_duration = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 0) { f_timescale = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return TimeRange(start = f_start, duration = f_duration, timescale = f_timescale).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** misc/common.proto. */
data class HttpHeader(
    val name: String? = null,
    val value: String? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        name?.let { w.writeTag(1, 2); w.writeString(it) }
        value?.let { w.writeTag(2, 2); w.writeString(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is HttpHeader) return false
        return name == other.name && value == other.value && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + name.hashCode()
        result = 31 * result + value.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): HttpHeader {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_name: String? = null
            var f_value: String? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_name = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_value = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return HttpHeader(name = f_name, value = f_value).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** misc/common.proto. */
data class KeyValuePair(
    val key: String? = null,
    val value: String? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        key?.let { w.writeTag(1, 2); w.writeString(it) }
        value?.let { w.writeTag(2, 2); w.writeString(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is KeyValuePair) return false
        return key == other.key && value == other.value && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + key.hashCode()
        result = 31 * result + value.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): KeyValuePair {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_key: String? = null
            var f_value: String? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_key = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_value = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return KeyValuePair(key = f_key, value = f_value).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** dywx/media_data.proto: 1 key STRING (required in the original), 2 value STRING, 3 binaryValue BYTES. */
data class KeyValue(
    val key: String? = null,
    val value: String? = null,
    val binaryValue: ByteArray? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        key?.let { w.writeTag(1, 2); w.writeString(it) }
        value?.let { w.writeTag(2, 2); w.writeString(it) }
        binaryValue?.let { w.writeTag(3, 2); w.writeBytes(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is KeyValue) return false
        return key == other.key && value == other.value && WireCodec.bytesEquals(binaryValue, other.binaryValue) && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + key.hashCode()
        result = 31 * result + value.hashCode()
        result = 31 * result + WireCodec.bytesHash(binaryValue)
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): KeyValue {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_key: String? = null
            var f_value: String? = null
            var f_binaryValue: ByteArray? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_key = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_value = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 2) { f_binaryValue = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return KeyValue(key = f_key, value = f_value, binaryValue = f_binaryValue).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** misc/common.proto. */
data class IdentifierToken(
    val request_number: Int? = null,
    val field5: Int? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        request_number?.let { w.writeTag(1, 0); w.writeInt32(it) }
        field5?.let { w.writeTag(5, 0); w.writeInt32(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is IdentifierToken) return false
        return request_number == other.request_number && field5 == other.field5 && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + request_number.hashCode()
        result = 31 * result + field5.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): IdentifierToken {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_request_number: Int? = null
            var f_field5: Int? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_request_number = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 0) { f_field5 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return IdentifierToken(request_number = f_request_number, field5 = f_field5).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** misc/common.proto. */
data class PlaybackAuthorization(
    val authorized_formats: List<AuthorizedFormat> = emptyList(),
    val sabr_license_constraint: ByteArray? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        for (e in authorized_formats) { w.writeTag(1, 2); w.writeMessage(e.encode()) }
        sabr_license_constraint?.let { w.writeTag(2, 2); w.writeBytes(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is PlaybackAuthorization) return false
        return authorized_formats == other.authorized_formats && WireCodec.bytesEquals(sabr_license_constraint, other.sabr_license_constraint) && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + authorized_formats.hashCode()
        result = 31 * result + WireCodec.bytesHash(sabr_license_constraint)
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): PlaybackAuthorization {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            val f_authorized_formats = mutableListOf<AuthorizedFormat>()
            var f_sabr_license_constraint: ByteArray? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_authorized_formats.add(AuthorizedFormat.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_sabr_license_constraint = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return PlaybackAuthorization(authorized_formats = f_authorized_formats, sabr_license_constraint = f_sabr_license_constraint).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** misc/common.proto. */
data class AuthorizedFormat(
    val track_type: Int? = null,
    val is_hdr: Boolean? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        track_type?.let { w.writeTag(1, 0); w.writeInt32(it) }
        is_hdr?.let { w.writeTag(2, 0); w.writeBool(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is AuthorizedFormat) return false
        return track_type == other.track_type && is_hdr == other.is_hdr && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + track_type.hashCode()
        result = 31 * result + is_hdr.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): AuthorizedFormat {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_track_type: Int? = null
            var f_is_hdr: Boolean? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_track_type = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_is_hdr = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return AuthorizedFormat(track_type = f_track_type, is_hdr = f_is_hdr).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** misc/common.proto. */
data class SnackbarMessage(
    val content: Int? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        content?.let { w.writeTag(1, 0); w.writeInt32(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is SnackbarMessage) return false
        return content == other.content && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + content.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): SnackbarMessage {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_content: Int? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_content = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return SnackbarMessage(content = f_content).apply { unknownFields = unk.toByteArray() }
        }
    }
}
